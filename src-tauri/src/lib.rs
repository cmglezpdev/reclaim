//! Thin layer: each command calls into `reclaim_core` or the updater in
//! `updates`, and returns the result.

mod updates;

use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};

use reclaim_core::{
    ActionKind, Approved, Item, ItemId, LastScan, Outcome, Plan, PlanError, Registry, ScanEvent,
    execute, plan,
};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State, WindowEvent};
use tauri_specta::{Builder, collect_commands, collect_events};
use updates::{CleanupRefused, Cleanups, UpdateChanged, UpdateSnapshot, Updates};

/// Searches the home folder for repos, worktrees and projects again, then
/// returns every item the engine knows about.
///
/// Runs off the main thread: the search takes a second or more, and the
/// first call asks the user's shell and tools where their caches are.
#[tauri::command(async)]
fn list_items(registry: State<'_, Registry>) -> Vec<Item> {
    registry.discover();
    registry.items()
}

/// The last scan that measured every item, kept from an earlier launch or
/// from a scan since, and whether it is old enough to scan again.
#[tauri::command(async)]
fn last_scan(registry: State<'_, Registry>) -> Option<LastScan> {
    registry.last_scan()
}

/// Numbers each scan. Only the newest scan should run: an older one sees a
/// newer number at its next progress check and stops. That check comes between
/// entries, so a folder that is slow to read delays it. One last event from the
/// older scan can still go out as a newer one starts, so the page also drops
/// events from scans it has replaced.
#[derive(Default)]
struct LatestScan(AtomicU64);

/// Checks whether each worktree of the last search is safe to delete, and
/// returns those worktrees with their verdicts.
///
/// Runs off the main thread and after `list_items`, so the list shows first:
/// it asks GitHub or Azure DevOps about each branch over the network.
#[tauri::command(async)]
fn inspect_items(registry: State<'_, Registry>) -> Vec<Item> {
    registry.inspect()
}

/// Measures every item on a background thread and streams what it finds.
///
/// Returns at once; the last event on `on_event` is `finished`. The scan stops
/// early, without `finished`, when a newer scan starts, and then it keeps
/// nothing. A scan that finishes becomes the last scan before `finished` goes
/// out.
#[tauri::command]
fn measure_items(app: AppHandle, latest: State<'_, LatestScan>, on_event: Channel<ScanEvent>) {
    // `fetch_add` returns the old value, so this scan's number is one more.
    let this_scan = latest.0.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let latest = app.state::<LatestScan>();
        let _ = app.state::<Registry>().scan(|event| {
            if latest.0.load(Ordering::SeqCst) != this_scan {
                return ControlFlow::Break(());
            }
            // Sending fails only once the app is shutting down.
            match on_event.send(event) {
                Ok(()) => ControlFlow::Continue(()),
                Err(_) => ControlFlow::Break(()),
            }
        });
    });
}

/// Shows the item in Finder.
#[tauri::command]
fn reveal_item(registry: State<'_, Registry>, id: ItemId) -> Result<(), String> {
    let item = registry
        .find(&id)
        .ok_or("This item no longer exists. Rescan and try again.")?;
    if !item.actions.contains(&ActionKind::Reveal) {
        return Err(format!("{} cannot be shown in Finder.", item.name));
    }
    tauri_plugin_opener::reveal_item_in_dir(&item.path).map_err(|error| error.to_string())
}

/// Starts the Docker engine of the item and waits until Docker answers.
///
/// Runs only when the user clicks Start: listing never starts an engine.
#[tauri::command(async)]
fn start_engine(registry: State<'_, Registry>, id: ItemId) -> Result<(), String> {
    registry.start(&id)
}

/// Plans cleaning the items: what would go, how much it could free, at what risk.
///
/// Touches nothing. Runs off the main thread because it measures each item.
#[tauri::command(async)]
fn plan_actions(registry: State<'_, Registry>, ids: Vec<ItemId>) -> Result<Plan, PlanError> {
    plan(&registry, &ids)
}

/// Plans the approved items again from their ids, re-checks each one and
/// cleans it.
///
/// Never trusts a plan from the page: it takes only ids, and what each item
/// was when the user reviewed the plan, to skip items that changed since.
///
/// An update that is ready to install waits until the cleanup ends. While an
/// update replaces the app, the cleanup is refused and nothing is cleaned.
#[tauri::command(async)]
fn execute_plan(
    registry: State<'_, Registry>,
    cleanups: State<'_, Cleanups>,
    steps: Vec<Approved>,
) -> Result<Outcome, CleanupRefused> {
    let _running = cleanups.start()?;
    Ok(execute(&registry, &steps))
}

/// What the updater is doing, and the version that is running.
#[tauri::command(async)]
fn get_update(app: AppHandle) -> UpdateSnapshot {
    updates::snapshot(&app)
}

/// Checks the update feed for a newer version. Returns at once; the result
/// comes as an `UpdateChanged` event.
#[tauri::command(async)]
fn check_for_update(app: AppHandle) {
    updates::check(&app);
}

/// Downloads the newer version the last check found, then installs it and
/// restarts Reclaim once no cleanup is running. Returns at once; progress
/// comes as `UpdateChanged` events.
#[tauri::command(async)]
fn install_update(app: AppHandle) {
    updates::install(&app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            list_items,
            last_scan,
            inspect_items,
            measure_items,
            reveal_item,
            start_engine,
            plan_actions,
            execute_plan,
            get_update,
            check_for_update,
            install_update
        ])
        .events(collect_events![UpdateChanged])
        // Sizes stay far below 2^53, so `number` is exact.
        .dangerously_cast_bigints_to_number()
        // Each type has one shape both ways, so one TypeScript type is enough.
        .disable_serde_phases();

    #[cfg(debug_assertions)]
    builder
        .export(
            specta_typescript::Typescript::default(),
            concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts"),
        )
        .expect("failed to export TypeScript bindings");

    let registry = Registry::with_defaults().expect("failed to start the Reclaim engine");
    registry.restore();

    let mut context = tauri::generate_context!();
    updates::allow_insecure_feed_override(&mut context);

    // Debug builds started with `RECLAIM_BACKGROUND=1` never take focus:
    // no Dock icon, and the window opens behind the app in front.
    // The page keeps running while other windows cover it.
    #[cfg(all(debug_assertions, target_os = "macos"))]
    let background = std::env::var_os("RECLAIM_BACKGROUND").is_some();
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if background {
        for window in &mut context.config_mut().app.windows {
            window.focus = false;
            window.background_throttling =
                Some(tauri::utils::config::BackgroundThrottlingPolicy::Disabled);
        }
    }

    // `reveal_item` calls the opener crate directly, so its plugin is not
    // registered: the plugin would add a link handler the webview may not use.
    // The updater plugin is registered for Rust only: the webview has no
    // `updater:*` permission.
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(registry)
        .manage(LatestScan::default())
        .manage(Cleanups::default())
        .manage(Updates::new())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            #[cfg(all(debug_assertions, target_os = "macos"))]
            if background {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }
            builder.mount_events(app)?;
            updates::check(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::Focused(true) = event {
                updates::check_if_stale(window.app_handle());
            }
        })
        .run(context)
        .expect("error while running tauri application");
}
