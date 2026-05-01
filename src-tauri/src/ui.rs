use tauri::{AppHandle, Emitter, LogicalSize, Manager};

pub const EVENT_BRIGHTNESS_CHANGED: &str = "brightness-changed";
pub const EVENT_SHOW_ABOUT: &str = "show-about";

pub const OSD_WINDOW: &str = "osd";

const OSD_SIZE: LogicalSize<f64> = LogicalSize::new(340.0, 64.0);
const ABOUT_SIZE: LogicalSize<f64> = LogicalSize::new(340.0, 216.0);

pub fn show_brightness(app: &AppHandle, value: u8) {
    let _ = app.emit(EVENT_BRIGHTNESS_CHANGED, value);
    if let Some(win) = app.get_webview_window(OSD_WINDOW) {
        let _ = win.set_size(OSD_SIZE);
        let _ = win.center();
        let _ = win.show();
    }
}

pub fn show_about(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(OSD_WINDOW) {
        let _ = win.set_size(ABOUT_SIZE);
        let _ = win.center();
        let _ = app.emit(EVENT_SHOW_ABOUT, ());
        let _ = win.show();
        let _ = win.set_focus();
    }
}
