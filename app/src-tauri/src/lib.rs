//! Thin layer: each command calls into `reclaim_core` and returns the result.

use reclaim_core::{Item, Registry};
use tauri::State;
use tauri_specta::{Builder, collect_commands};

/// Every item the engine knows about.
#[tauri::command]
fn list_items(registry: State<'_, Registry>) -> Vec<Item> {
    registry.items()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = Builder::<tauri::Wry>::new()
        .commands(collect_commands![list_items])
        // Sizes stay far below 2^53, so `number` is exact.
        .dangerously_cast_bigints_to_number()
        // Items only travel to the UI, so one type per item is enough.
        .disable_serde_phases();

    #[cfg(debug_assertions)]
    builder
        .export(
            specta_typescript::Typescript::default(),
            concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts"),
        )
        .expect("failed to export TypeScript bindings");

    let registry = Registry::with_defaults().expect("failed to start the Reclaim engine");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(registry)
        .invoke_handler(builder.invoke_handler())
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
