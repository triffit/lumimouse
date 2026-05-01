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
    use windows::core::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Rpc::*;
    use windows::Win32::System::Wmi::*;

    pub struct Wmi {
        services: IWbemServices,
    }

    pub unsafe fn init() -> Result<Wmi> {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED).ok();
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let services = locator.ConnectServer(
            &BSTR::from("ROOT\\WMI"),
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )?;
        CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            None,
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        )?;
        Ok(Wmi { services })
    }

    pub unsafe fn get(wmi: &Wmi) -> Option<u8> {
        let enumerator = wmi
            .services
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;
        let mut row: [Option<IWbemClassObject>; 1] = [None];
        let mut got = 0u32;
        enumerator
            .Next(WBEM_INFINITE, &mut row, &mut got)
            .ok()
            .ok()?;
        if got == 0 {
            return None;
        }
        let obj = row[0].as_ref()?;
        let mut v = VARIANT::default();
        obj.Get(w!("CurrentBrightness"), 0, &mut v, None, None)
            .ok()?;
        let n: u32 = (&v).try_into().ok()?;
        Some(n as u8)
    }

    pub unsafe fn set(wmi: &Wmi, value: u8) -> Option<()> {
        let enumerator = wmi
            .services
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT * FROM WmiMonitorBrightnessMethods"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;

        let mut class_obj: Option<IWbemClassObject> = None;
        wmi.services
            .GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                Some(&mut class_obj),
                None,
            )
            .ok()?;
        let class_obj = class_obj?;
        let mut in_class: Option<IWbemClassObject> = None;
        class_obj
            .GetMethod(
                w!("WmiSetBrightness"),
                0,
                &mut in_class,
                std::ptr::null_mut(),
            )
            .ok()?;
        let in_class = in_class?;

        loop {
            let mut row: [Option<IWbemClassObject>; 1] = [None];
            let mut got = 0u32;
            enumerator
                .Next(WBEM_INFINITE, &mut row, &mut got)
                .ok()
                .ok()?;
            if got == 0 {
                break;
            }
            let obj = row[0].as_ref()?;
            let mut path_v = VARIANT::default();
            obj.Get(w!("__PATH"), 0, &mut path_v, None, None).ok()?;
            let path: BSTR = (&path_v).try_into().ok()?;

            let in_params = in_class.SpawnInstance(0).ok()?;
            let timeout = VARIANT::from(1i32);
            in_params.Put(w!("Timeout"), 0, &timeout, 0).ok()?;
            let bright = VARIANT::from(value);
            in_params.Put(w!("Brightness"), 0, &bright, 0).ok()?;

            let _ = wmi.services.ExecMethod(
                &path,
                &BSTR::from("WmiSetBrightness"),
                WBEM_GENERIC_FLAG_TYPE(0),
                None,
                &in_params,
                None,
                None,
            );
        }
        Some(())
    }
}

#[cfg(windows)]
fn start_brightness_applicator() {
    BRIGHTNESS_SIGNAL.get_or_init(|| (Mutex::new(()), Condvar::new()));
    std::thread::spawn(|| unsafe {
        let wmi = match brightness::init() {
            Ok(w) => w,
            Err(_) => return,
        };
        let initial = brightness::get(&wmi).unwrap_or(50);
        BRIGHTNESS.store(initial, Ordering::Relaxed);
        if let Some(app) = APP.get() {
            let _ = app.emit("brightness-changed", initial);
        }

        let (lock, cvar) = BRIGHTNESS_SIGNAL.get().unwrap();
        loop {
            {
                let guard = lock.lock().unwrap();
                let _ = cvar.wait_timeout(guard, std::time::Duration::from_millis(50));
            }
            if BRIGHTNESS_DIRTY.swap(false, Ordering::Relaxed) {
                let _ = brightness::set(&wmi, BRIGHTNESS.load(Ordering::Relaxed));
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
                                let _ = win.set_size(tauri::LogicalSize::new(340.0, 216.0));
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
