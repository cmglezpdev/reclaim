//! Thin layer: each command calls into `reclaim_core` and returns the result.

use reclaim_core::{ActionKind, Item, ItemId, Registry, ScanEvent, scan};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State};
use tauri_specta::{Builder, collect_commands};

/// Every item the engine knows about.
#[tauri::command]
fn list_items(registry: State<'_, Registry>) -> Vec<Item> {
    registry.items()
}

/// Measures every item on a background thread and streams what it finds.
///
/// Returns at once; the last event on `on_event` is `finished`.
#[tauri::command]
fn measure_items(app: AppHandle, on_event: Channel<ScanEvent>) {
    std::thread::spawn(move || {
        let items = app.state::<Registry>().items();
        scan(&items, |event| {
            // Sending fails only when the page that asked has gone away.
            let _ = on_event.send(event);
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = Builder::<tauri::Wry>::new()
        .commands(collect_commands![list_items, measure_items, reveal_item])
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

    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    #[allow(unused_mut)]
    let mut app = tauri::Builder::default();

    // Debug builds started with `RECLAIM_BACKGROUND=1` never take focus:
    // no Dock icon, and the window opens behind the app in front.
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if std::env::var_os("RECLAIM_BACKGROUND").is_some() {
        for window in &mut context.config_mut().app.windows {
            window.focus = false;
        }
        app = app.setup(|app| {
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            Ok(())
        });
    }

    // `reveal_item` calls the opener crate directly, so its plugin is not
    // registered: the plugin would add a link handler the webview may not use.
    app.manage(registry)
        .invoke_handler(builder.invoke_handler())
        .run(context)
        .expect("error while running tauri application");
}
