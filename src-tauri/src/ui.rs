use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

use tauri::{AppHandle, Emitter, LogicalSize, Manager};

pub const EVENT_BRIGHTNESS_CHANGED: &str = "brightness-changed";
pub const EVENT_SHOW_ABOUT: &str = "show-about";

pub const OSD_WINDOW: &str = "osd";

const OSD_SIZE: LogicalSize<f64> = LogicalSize::new(340.0, 64.0);
const ABOUT_SIZE: LogicalSize<f64> = LogicalSize::new(340.0, 216.0);
const OSD_AUTO_HIDE: Duration = Duration::from_millis(2000);
const ABOUT_AUTO_HIDE: Duration = Duration::from_millis(5000);

static SHOW_TOKEN: OnceLock<AtomicU64> = OnceLock::new();

fn token() -> &'static AtomicU64 {
    SHOW_TOKEN.get_or_init(|| AtomicU64::new(0))
}

// Backstop hide. JS sets its own hide timer on every show, but on startup the
// webview may not yet have subscribed to the event, so the popup would linger.
fn schedule_hide(app: &AppHandle, after: Duration) {
    let my_token = token().fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(after);
        if token().load(Ordering::SeqCst) == my_token {
            if let Some(win) = app.get_webview_window(OSD_WINDOW) {
                let _ = win.hide();
            }
        }
    });
}

pub fn show_brightness(app: &AppHandle, value: u8) {
    let _ = app.emit(EVENT_BRIGHTNESS_CHANGED, value);
    if let Some(win) = app.get_webview_window(OSD_WINDOW) {
        let _ = win.set_size(OSD_SIZE);
        let _ = win.center();
        let _ = win.show();
    }
    schedule_hide(app, OSD_AUTO_HIDE);
}

pub fn show_about(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(OSD_WINDOW) {
        let _ = win.set_size(ABOUT_SIZE);
        let _ = win.center();
        let _ = app.emit(EVENT_SHOW_ABOUT, ());
        let _ = win.show();
        let _ = win.set_focus();
    }
    schedule_hide(app, ABOUT_AUTO_HIDE);
}
