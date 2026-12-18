//! Zooms the page in and out from the View menu, and keeps the level for the
//! next launch.
//!
//! Zoom In (Cmd =), Zoom Out (Cmd -) and Actual Size (Cmd 0) are native menu
//! items, so the page needs no permission and sees no shortcut. The level is
//! saved to `zoom.json` in the app's config folder.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::menu::{IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, Runtime};

/// The file in the app's config folder that holds the level.
const FILE_NAME: &str = "zoom.json";

/// A zoom level in percent: a multiple of [`Zoom::STEP`] from [`Zoom::MIN`]
/// to [`Zoom::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zoom(u16);

impl Zoom {
    const MIN: u16 = 50;
    const MAX: u16 = 200;
    const STEP: u16 = 10;

    /// The level of a first launch, and of Actual Size. At 100% the text is
    /// too small to read comfortably.
    const DEFAULT: Zoom = Zoom(120);

    /// Rounds `percent` to the nearest step, then clamps it to the range.
    fn new(percent: u16) -> Self {
        let rounded = percent.saturating_add(Self::STEP / 2) / Self::STEP * Self::STEP;
        Zoom(rounded.clamp(Self::MIN, Self::MAX))
    }

    fn apply(self, action: Action) -> Self {
        match action {
            Action::In => Zoom::new(self.0.saturating_add(Self::STEP)),
            Action::Out => Zoom::new(self.0.saturating_sub(Self::STEP)),
            Action::Reset => Self::DEFAULT,
        }
    }

    /// The scale factor `Webview::set_zoom` takes.
    fn factor(self) -> f64 {
        f64::from(self.0) / 100.0
    }

    /// Reads a saved level. A missing or broken file gives the default.
    fn parse(json: &str) -> Self {
        serde_json::from_str::<Saved>(json).map_or(Self::DEFAULT, |saved| Zoom::new(saved.percent))
    }

    fn to_json(self) -> String {
        serde_json::to_string(&Saved { percent: self.0 }).expect("a number always serializes")
    }
}

/// The shape of `zoom.json`.
#[derive(Serialize, Deserialize)]
struct Saved {
    percent: u16,
}

/// What a View menu item does to the zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Reset,
    In,
    Out,
}

impl Action {
    /// In the order the View menu lists them.
    const ALL: [Action; 3] = [Action::Reset, Action::In, Action::Out];

    fn id(self) -> &'static str {
        match self {
            Action::Reset => "zoom-reset",
            Action::In => "zoom-in",
            Action::Out => "zoom-out",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Action::Reset => "Actual Size",
            Action::In => "Zoom In",
            Action::Out => "Zoom Out",
        }
    }

    /// Tauri takes one accelerator per item and only physical keys, so Zoom
    /// In is the `=` key, which carries `+` on a US keyboard. "Plus" is not a
    /// key name Tauri accepts: it would leave the item without a shortcut.
    fn accelerator(self) -> &'static str {
        match self {
            Action::Reset => "CmdOrCtrl+0",
            Action::In => "CmdOrCtrl+=",
            Action::Out => "CmdOrCtrl+-",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.id() == id)
    }
}

/// The current level, and where it is saved.
pub struct ZoomState {
    level: Mutex<Zoom>,
    file: PathBuf,
}

/// Tauri's default menu, with the zoom items at the top of its View menu.
/// The default keeps the Edit menu, which copy and paste in the page need.
pub fn menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let menu = Menu::default(app)?;
    let view = match find_submenu(&menu, "View")? {
        Some(view) => view,
        None => {
            let view = Submenu::new(app, "View", true)?;
            menu.append(&view)?;
            view
        }
    };
    let items = Action::ALL
        .into_iter()
        .map(|action| {
            MenuItem::with_id(
                app,
                action.id(),
                action.label(),
                true,
                Some(action.accelerator()),
            )
        })
        .collect::<tauri::Result<Vec<_>>>()?;
    let separator = PredefinedMenuItem::separator(app)?;
    let mut entries: Vec<&dyn IsMenuItem<R>> = items
        .iter()
        .map(|item| item as &dyn IsMenuItem<R>)
        .collect();
    entries.push(&separator);
    view.prepend_items(&entries)?;
    Ok(menu)
}

fn find_submenu<R: Runtime>(menu: &Menu<R>, text: &str) -> tauri::Result<Option<Submenu<R>>> {
    for item in menu.items()? {
        if let Some(submenu) = item.as_submenu()
            && submenu.text()? == text
        {
            return Ok(Some(submenu.clone()));
        }
    }
    Ok(None)
}

/// Reads the saved level, zooms the main window to it, and keeps it for the
/// menu items.
pub fn setup<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let file = app.path().app_config_dir()?.join(FILE_NAME);
    let level = std::fs::read_to_string(&file).map_or(Zoom::DEFAULT, |json| Zoom::parse(&json));
    show(app, level);
    app.manage(ZoomState {
        level: Mutex::new(level),
        file,
    });
    Ok(())
}

/// Handles a click on a zoom item, or its shortcut. Ignores other items.
pub fn on_menu_event<R: Runtime>(app: &AppHandle<R>, event: &MenuEvent) {
    let Some(action) = Action::from_id(event.id().as_ref()) else {
        return;
    };
    let state = app.state::<ZoomState>();
    // A panic while the lock was held leaves a valid level behind.
    let mut level = state.level.lock().unwrap_or_else(PoisonError::into_inner);
    *level = level.apply(action);
    show(app, *level);
    save(&state.file, *level);
}

fn show<R: Runtime>(app: &AppHandle<R>, level: Zoom) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Err(error) = window.set_zoom(level.factor()) {
        eprintln!("Could not zoom the window: {error}");
    }
}

/// A failed save only means the next launch starts at the default.
fn save(file: &Path, level: Zoom) {
    let written = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(file, level.to_json()));
    if let Err(error) = written {
        eprintln!(
            "Could not save the zoom level to {}: {error}",
            file.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_120_percent() {
        assert_eq!(Zoom::DEFAULT.factor(), 1.2);
    }

    #[test]
    fn steps_by_ten_percent() {
        assert_eq!(Zoom::DEFAULT.apply(Action::In), Zoom(130));
        assert_eq!(Zoom::DEFAULT.apply(Action::Out), Zoom(110));
    }

    #[test]
    fn stops_at_the_limits() {
        assert_eq!(Zoom(200).apply(Action::In), Zoom(200));
        assert_eq!(Zoom(50).apply(Action::Out), Zoom(50));
    }

    #[test]
    fn actual_size_goes_back_to_the_default() {
        assert_eq!(Zoom(170).apply(Action::Reset), Zoom::DEFAULT);
    }

    #[test]
    fn a_saved_level_survives_a_round_trip() {
        let level = Zoom(150);
        assert_eq!(Zoom::parse(&level.to_json()), level);
    }

    #[test]
    fn a_saved_level_off_the_grid_is_rounded_and_clamped() {
        assert_eq!(Zoom::parse(r#"{"percent":134}"#), Zoom(130));
        assert_eq!(Zoom::parse(r#"{"percent":5}"#), Zoom(50));
        assert_eq!(Zoom::parse(r#"{"percent":65535}"#), Zoom(200));
    }

    #[test]
    fn a_broken_file_gives_the_default() {
        for json in [
            "",
            "not json",
            r#"{"percent":-1}"#,
            r#"{"percent":1.5}"#,
            "{}",
        ] {
            assert_eq!(Zoom::parse(json), Zoom::DEFAULT, "{json:?}");
        }
    }

    #[test]
    fn each_menu_id_maps_back_to_its_action() {
        for action in Action::ALL {
            assert_eq!(Action::from_id(action.id()), Some(action));
        }
        assert_eq!(Action::from_id("quit"), None);
    }
}
