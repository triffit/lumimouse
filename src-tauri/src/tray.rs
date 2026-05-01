use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::App;

use crate::ui;

const TOOLTIP: &str = "LumiMouse — Shift+Alt+Scroll to adjust brightness";
const MENU_ID_ABOUT: &str = "about";
const MENU_ID_QUIT: &str = "quit";

pub fn setup(app: &App) -> tauri::Result<()> {
    let about = MenuItem::with_id(app, MENU_ID_ABOUT, "About LumiMouse", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, MENU_ID_QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&about, &separator, &quit])?;

    TrayIconBuilder::new()
        .icon(app.default_window_icon().expect("default window icon").clone())
        .tooltip(TOOLTIP)
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            MENU_ID_ABOUT => ui::show_about(app),
            MENU_ID_QUIT => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}
