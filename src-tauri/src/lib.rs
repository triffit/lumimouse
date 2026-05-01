use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager};

static APP: OnceLock<AppHandle> = OnceLock::new();
static BRIGHTNESS: AtomicU8 = AtomicU8::new(50);
static BRIGHTNESS_DIRTY: AtomicBool = AtomicBool::new(false);
static BRIGHTNESS_SIGNAL: OnceLock<(Mutex<()>, Condvar)> = OnceLock::new();

const STEP: u8 = 5;

#[cfg(windows)]
mod brightness {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x08000000;

    pub fn get() -> u8 {
        Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "(Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightness).CurrentBrightness",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
            .unwrap_or(50)
    }

    pub fn set(value: u8) {
        let _ = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!(
                    "(Get-WmiObject -Namespace root/WMI -Class WmiMonitorBrightnessMethods).WmiSetBrightness(1,{})",
                    value
                ),
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
}

#[cfg(windows)]
fn start_brightness_applicator() {
    BRIGHTNESS_SIGNAL.get_or_init(|| (Mutex::new(()), Condvar::new()));
    std::thread::spawn(|| {
        let (lock, cvar) = BRIGHTNESS_SIGNAL.get().unwrap();
        loop {
            {
                let guard = lock.lock().unwrap();
                let _ = cvar.wait_timeout(guard, std::time::Duration::from_millis(50));
            }
            if BRIGHTNESS_DIRTY.swap(false, Ordering::Relaxed) {
                brightness::set(BRIGHTNESS.load(Ordering::Relaxed));
            }
        }
    });
}

fn adjust_brightness(up: bool) {
    let current = BRIGHTNESS.load(Ordering::Relaxed);
    let new_val = if up {
        current.saturating_add(STEP).min(100)
    } else {
        current.saturating_sub(STEP)
    };
    BRIGHTNESS.store(new_val, Ordering::Relaxed);
    BRIGHTNESS_DIRTY.store(true, Ordering::Relaxed);
    if let Some((_, cvar)) = BRIGHTNESS_SIGNAL.get() {
        cvar.notify_one();
    }

    if let Some(app) = APP.get() {
        let _ = app.emit("brightness-changed", new_val);
        if let Some(win) = app.get_webview_window("osd") {
            let _ = win.set_size(tauri::LogicalSize::new(340.0, 64.0));
            let _ = win.center();
            let _ = win.show();
        }
    }
}

#[cfg(windows)]
fn start_mouse_hook() {
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::*;

    unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU, VK_SHIFT};
        use windows::Win32::UI::WindowsAndMessaging::*;

        if code >= 0 && wparam.0 as u32 == WM_MOUSEWHEEL {
            let shift = GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000 != 0;
            let alt = GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000 != 0;

            if shift && alt {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                let delta = (info.mouseData >> 16) as i16;
                crate::adjust_brightness(delta > 0);
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    std::thread::spawn(|| unsafe {
        let hook = SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(hook_proc),
            GetModuleHandleW(None).unwrap(),
            0,
        );
        if let Ok(_) = hook {
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).into() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            APP.set(app.handle().clone()).ok();

            #[cfg(windows)]
            {
                let initial = brightness::get();
                BRIGHTNESS.store(initial, Ordering::Relaxed);
            }

            use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
            use tauri::tray::TrayIconBuilder;

            let about = MenuItem::with_id(app, "about", "About LumiMouse", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&about, &sep, &quit])?;

            TrayIconBuilder::new()
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("LumiMouse — Shift+Alt+Scroll to adjust brightness")
                .menu(&menu)
                .on_menu_event(|app, event| {
                    match event.id.as_ref() {
                        "about" => {
                            if let Some(win) = app.get_webview_window("osd") {
                                let _ = win.set_size(tauri::LogicalSize::new(340.0, 200.0));
                                let _ = win.center();
                                let _ = app.emit("show-about", ());
                                let _ = win.show();
                                let _ = win.set_focus();
                            }
                        }
                        "quit" => app.exit(0),
                        _ => {}
                    }
                })
                .build(app)?;

            #[cfg(windows)]
            {
                start_brightness_applicator();
                start_mouse_hook();
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
