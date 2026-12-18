mod errors;
mod state;

use std::ffi::OsString;
use std::path::Path;
use std::sync::{
    Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Manager, Url};
use tauri_plugin_updater::{Update, UpdaterExt};
use tauri_specta::Event;

use errors::error_message;
use state::{Release, UnsupportedReason, UpdateEvent, UpdateState, parse_release_notes};

const FEED_OVERRIDE: &str = "RECLAIM_UPDATE_FEED";

const STALL_LIMIT: Duration = Duration::from_secs(60);

const FOCUS_CHECK_INTERVAL: Duration = Duration::from_secs(10 * 60);

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

const CLEANUP_POLL_INTERVAL: Duration = Duration::from_millis(250);

/// The install never queues for the write lock: a queued writer would block
/// the next cleanup until the app restarts.
#[derive(Default)]
pub struct Cleanups(RwLock<()>);

#[derive(Debug, Clone, Serialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CleanupRefused {
    UpdateInstalling,
}

impl Cleanups {
    pub fn start(&self) -> Result<RwLockReadGuard<'_, ()>, CleanupRefused> {
        match self.0.try_read() {
            Ok(guard) => Ok(guard),
            Err(TryLockError::Poisoned(poisoned)) => Ok(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) => Err(CleanupRefused::UpdateInstalling),
        }
    }

    fn wait_until_idle(&self, on_wait: impl FnOnce()) -> RwLockWriteGuard<'_, ()> {
        let mut on_wait = Some(on_wait);
        loop {
            match self.0.try_write() {
                Ok(guard) => return guard,
                Err(TryLockError::Poisoned(poisoned)) => return poisoned.into_inner(),
                Err(TryLockError::WouldBlock) => {
                    if let Some(on_wait) = on_wait.take() {
                        on_wait();
                    }
                    std::thread::sleep(CLEANUP_POLL_INTERVAL);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSnapshot {
    pub state: UpdateState,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Type, tauri_specta::Event)]
pub struct UpdateChanged(pub UpdateState);

pub struct Updates(Mutex<Inner>);

struct Inner {
    state: UpdateState,
    last_check: Option<Instant>,
    update: Option<Update>,
}

impl Updates {
    pub fn new() -> Self {
        Self(Mutex::new(Inner {
            state: support(),
            last_check: None,
            update: None,
        }))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn allow_insecure_feed_override(context: &mut tauri::Context) {
    if feed_override().is_none() {
        return;
    }
    if let Some(serde_json::Value::Object(updater)) =
        context.config_mut().plugins.0.get_mut("updater")
    {
        updater.insert(
            "dangerousInsecureTransportProtocol".to_owned(),
            serde_json::Value::Bool(true),
        );
    }
}

pub fn snapshot(app: &AppHandle) -> UpdateSnapshot {
    UpdateSnapshot {
        state: app.state::<Updates>().lock().state.clone(),
        version: app.package_info().version.to_string(),
    }
}

pub fn check(app: &AppHandle) {
    if !dispatch(app, UpdateEvent::Check) {
        return;
    }
    app.state::<Updates>().lock().last_check = Some(Instant::now());

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let event = match find_update(&app).await {
            Ok(Some(update)) => {
                let release = Release {
                    version: update.version.clone(),
                    notes: parse_release_notes(update.body.as_deref().unwrap_or_default()),
                };
                app.state::<Updates>().lock().update = Some(update);
                UpdateEvent::Available { release }
            }
            // The plugin reports any status but success as `ReleaseNotFound`,
            // so a 404 is as much a failure as a 503 or a rate limit. Every
            // published release has a feed: the release stays a draft until
            // `latest.json` is uploaded.
            Ok(None) => UpdateEvent::NotAvailable {
                checked_at: now_millis(),
            },
            Err(error) => UpdateEvent::Failed {
                message: error_message(&error),
            },
        };
        dispatch(&app, event);
    });
}

pub fn check_if_stale(app: &AppHandle) {
    let stale = app
        .state::<Updates>()
        .lock()
        .last_check
        .is_none_or(|started| started.elapsed() >= FOCUS_CHECK_INTERVAL);
    if stale {
        check(app);
    }
}

pub fn install(app: &AppHandle) {
    let Some(update) = app.state::<Updates>().lock().update.clone() else {
        return;
    };
    if !dispatch(app, UpdateEvent::Install) {
        return;
    }

    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut received = 0;
        let mut last_progress = Instant::now();
        let download = update.download(
            |chunk, total| {
                received += chunk as u64;
                if last_progress.elapsed() >= PROGRESS_INTERVAL {
                    last_progress = Instant::now();
                    dispatch(&app, UpdateEvent::Progress { received, total });
                }
            },
            || {},
        );
        // `download` checks the signature before it returns the bytes.
        match download.await {
            Ok(bytes) => {
                tauri::async_runtime::spawn_blocking(move || {
                    install_when_idle(&app, &update, &bytes);
                });
            }
            Err(error) => {
                dispatch(
                    &app,
                    UpdateEvent::Failed {
                        message: error_message(&error),
                    },
                );
            }
        }
    });
}

fn install_when_idle(app: &AppHandle, update: &Update, bytes: &[u8]) {
    let cleanups = app.state::<Cleanups>();
    let mut waited = false;
    let _no_cleanup = cleanups.wait_until_idle(|| {
        waited = true;
        dispatch(app, UpdateEvent::Downloaded { busy: true });
    });
    dispatch(
        app,
        if waited {
            UpdateEvent::CleanupFinished
        } else {
            UpdateEvent::Downloaded { busy: false }
        },
    );

    match update.install(bytes) {
        Ok(()) => app.restart(),
        Err(error) => {
            dispatch(
                app,
                UpdateEvent::Failed {
                    message: error_message(&error),
                },
            );
        }
    }
}

/// Gated by a feature: any process that can set the app's environment could
/// otherwise point a shipped copy at a feed of its own.
fn feed_override() -> Option<OsString> {
    if cfg!(feature = "update-feed-override") {
        std::env::var_os(FEED_OVERRIDE)
    } else {
        None
    }
}

async fn find_update(app: &AppHandle) -> tauri_plugin_updater::Result<Option<Update>> {
    let mut builder = app
        .updater_builder()
        // `timeout` would limit the whole download, so a slow connection
        // could never finish one. These limit only a stall.
        .configure_client(|client| {
            client
                .connect_timeout(STALL_LIMIT)
                .read_timeout(STALL_LIMIT)
        });
    if let Some(feed) = feed_override() {
        let feed: Url = feed.to_string_lossy().parse()?;
        builder = builder.endpoints(vec![feed])?;
    }
    builder.build()?.check().await
}

fn dispatch(app: &AppHandle, event: UpdateEvent) -> bool {
    let updates = app.state::<Updates>();
    let mut inner = updates.lock();
    let Some(next) = inner.state.transition(event) else {
        return false;
    };
    inner.state = next.clone();
    let _ = UpdateChanged(next).emit(app);
    true
}

fn support() -> UpdateState {
    if cfg!(debug_assertions) {
        return UpdateState::Unsupported {
            reason: UnsupportedReason::Development,
        };
    }
    let bundle = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.ancestors().nth(3).map(Path::to_path_buf));
    match bundle {
        Some(bundle) if !read_only_location(&bundle) => UpdateState::Idle { checked_at: None },
        _ => UpdateState::Unsupported {
            reason: UnsupportedReason::ReadOnlyLocation,
        },
    }
}

/// Whether `bundle` sits where no one can replace it: a copy that macOS
/// translocated because it is quarantined, or a mounted disk image.
///
/// A folder the user cannot write to is fine: the plugin then asks for an
/// administrator password.
fn read_only_location(bundle: &Path) -> bool {
    bundle.to_string_lossy().contains("/AppTranslocation/")
        || rustix::fs::statvfs(bundle).is_ok_and(|volume| {
            volume
                .f_flag
                .contains(rustix::fs::StatVfsMountFlags::RDONLY)
        })
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_cleanup_is_refused_while_an_update_installs() {
        let cleanups = Cleanups::default();
        let _installing = cleanups.wait_until_idle(|| panic!("no cleanup is running"));

        assert!(matches!(
            cleanups.start(),
            Err(CleanupRefused::UpdateInstalling)
        ));
    }

    #[test]
    fn a_waiting_update_lets_new_cleanups_start_and_waits_for_them() {
        let cleanups = Cleanups::default();
        let cleanups = &cleanups;
        let first = cleanups.start().unwrap();
        let (waiting, update_waits) = mpsc::channel();

        std::thread::scope(|scope| {
            let install = scope.spawn(move || {
                let _installing = cleanups.wait_until_idle(|| waiting.send(()).unwrap());
            });
            update_waits.recv().unwrap();

            let second = cleanups
                .start()
                .expect("a cleanup starts while the update waits");
            drop(first);
            std::thread::sleep(CLEANUP_POLL_INTERVAL * 3);
            assert!(
                !install.is_finished(),
                "the update waits for the second cleanup"
            );

            drop(second);
            install.join().unwrap();
        });
    }
}
