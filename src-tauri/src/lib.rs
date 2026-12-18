//! Thin layer: each command calls into `reclaim_core` or the updater in
//! `updates`, and returns the result.

mod updates;

use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};

use percent_encoding::percent_decode_str;
use reclaim_core::{
    ActionKind, Approved, Icon, IconSource, Item, ItemId, LastScan, Outcome, Plan, PlanError,
    Registry, ScanEvent, execute, plan,
};
use tauri::http::{Response, StatusCode, Uri, header};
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
/// from a scan since, if any, and whether to scan again: whether neither it
/// nor a search happened today.
#[tauri::command(async)]
fn last_scan(registry: State<'_, Registry>) -> LastScan {
    registry.last_scan()
}

/// Whether to scan again, as `last_scan` says, without sending the scan.
#[tauri::command(async)]
fn scan_due(registry: State<'_, Registry>) -> bool {
    registry.scan_due()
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

/// The images inside the item's folder that the user can pick as its icon,
/// as paths relative to that folder, likely icons first.
#[tauri::command(async)]
fn icon_candidates(registry: State<'_, Registry>, id: ItemId) -> Result<Vec<String>, String> {
    registry.icon_candidates(&id)
}

/// Makes `choice`, an image inside the item's folder or the logo of one of
/// its frameworks or languages, the item's icon, or goes back to the icon
/// Reclaim finds with `null`. Returns the new icon.
#[tauri::command(async)]
fn set_icon(
    registry: State<'_, Registry>,
    id: ItemId,
    choice: Option<IconSource>,
) -> Result<Option<IconSource>, String> {
    registry.set_icon(&id, choice.as_ref())
}

/// The item id and the file in the address of an icon,
/// `icon://localhost/<item id>?file=<file>`, each percent-encoded.
fn icon_request(uri: &Uri) -> Option<(ItemId, String)> {
    let decode = |text: &str| {
        percent_decode_str(text)
            .decode_utf8()
            .ok()
            .map(|text| text.into_owned())
    };
    let id = decode(uri.path().strip_prefix('/')?)?;
    let file = uri
        .query()?
        .split('&')
        .find_map(|pair| pair.strip_prefix("file="))?;
    Some((ItemId::from(id), decode(file)?))
}

/// The icon's bytes, or an empty 404 when Reclaim may not show it.
fn icon_response(icon: Option<Icon>) -> Response<Vec<u8>> {
    let Some(icon) = icon else {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Vec::new())
            .expect("a status and no headers make a valid response");
    };
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, icon.content_type)
        .header(header::CACHE_CONTROL, "max-age=3600");
    if icon.is_svg() {
        // An SVG can hold scripts and links. It runs none of them.
        response = response.header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'unsafe-inline'",
        );
    }
    response
        .body(icon.bytes)
        .expect("fixed headers make a valid response")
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

fn bindings() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            list_items,
            last_scan,
            scan_due,
            inspect_items,
            measure_items,
            reveal_item,
            icon_candidates,
            set_icon,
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
        .disable_serde_phases()
}

#[cfg(any(debug_assertions, test))]
const BINDINGS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts");

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = bindings();

    #[cfg(debug_assertions)]
    builder
        .export(specta_typescript::Typescript::default(), BINDINGS)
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
        // The page shows each icon from `icon://localhost/<item id>?file=<file>`,
        // which `convertFileSrc(id, "icon")` builds. Reading a file can wait on
        // the disk, so it runs off the main thread.
        .register_asynchronous_uri_scheme_protocol("icon", |context, request, responder| {
            let app = context.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let icon = icon_request(request.uri())
                    .and_then(|(id, file)| app.state::<Registry>().icon_file(&id, &file));
                responder.respond(icon_response(icon));
            });
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_bindings_match_the_rust_types() {
        let fresh =
            std::env::temp_dir().join(format!("reclaim-bindings-{}.ts", std::process::id()));
        let target = if std::env::var_os("UPDATE_BINDINGS").is_some() {
            std::path::Path::new(BINDINGS)
        } else {
            fresh.as_path()
        };
        bindings()
            .export(specta_typescript::Typescript::default(), target)
            .unwrap();

        let exported = std::fs::read_to_string(target).unwrap();
        let _ = std::fs::remove_file(&fresh);
        assert!(
            exported == std::fs::read_to_string(BINDINGS).unwrap(),
            "src/bindings.ts is stale. Run `UPDATE_BINDINGS=1 cargo test -p reclaim bindings`."
        );
    }

    #[test]
    fn the_page_holds_only_permissions_that_take_no_path_or_url() {
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();

        assert_eq!(
            capability["permissions"],
            serde_json::json!([
                "core:default",
                "core:webview:allow-set-webview-zoom",
                "core:window:allow-set-theme"
            ]),
            "a new permission widens what the page can reach, see docs/adr/0038"
        );
    }

    #[test]
    fn the_release_csp_loads_only_the_app_and_its_icons() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = config["app"]["security"]["csp"].as_object().unwrap();

        assert_eq!(csp["default-src"], "'self'");
        for (directive, sources) in csp {
            let sources = sources.as_str().unwrap();
            for open in ["unsafe-", "data:", "blob:", "https:", "*"] {
                assert!(!sources.contains(open), "{directive} allows {open}");
            }
        }
    }

    #[test]
    fn reads_the_item_and_file_the_page_encoded_in_an_icon_address() {
        // What `convertFileSrc("git-repo:/Users/me/My App", "icon")` and
        // `encodeURIComponent("public/fav icon+1.svg")` make.
        let uri: Uri =
            "icon://localhost/git-repo%3A%2FUsers%2Fme%2FMy%20App?file=public%2Ffav%20icon%2B1.svg"
                .parse()
                .unwrap();

        assert_eq!(
            icon_request(&uri),
            Some((
                ItemId::from("git-repo:/Users/me/My App".to_owned()),
                "public/fav icon+1.svg".to_owned()
            ))
        );
        let no_file: Uri = "icon://localhost/git-repo%3A%2Fa".parse().unwrap();
        assert_eq!(icon_request(&no_file), None);
    }

    #[test]
    fn an_svg_icon_runs_nothing_and_a_missing_one_is_an_empty_404() {
        let svg = icon_response(Some(Icon {
            bytes: b"<svg/>".to_vec(),
            content_type: "image/svg+xml",
        }));
        let missing = icon_response(None);

        assert_eq!(svg.status(), StatusCode::OK);
        assert_eq!(svg.headers()[header::CONTENT_TYPE], "image/svg+xml");
        assert_eq!(
            svg.headers()[header::CONTENT_SECURITY_POLICY],
            "default-src 'none'; style-src 'unsafe-inline'"
        );
        assert_eq!(svg.body(), b"<svg/>");
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert!(missing.body().is_empty());
    }
}
