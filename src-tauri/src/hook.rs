#[cfg(windows)]
mod platform {
    use std::sync::OnceLock;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU, VK_SHIFT};
    use windows::Win32::UI::WindowsAndMessaging::*;

    type Callback = Box<dyn Fn(bool) + Send + Sync + 'static>;
    static CALLBACK: OnceLock<Callback> = OnceLock::new();

    pub fn install<F>(callback: F)
    where
        F: Fn(bool) + Send + Sync + 'static,
    {
        if CALLBACK.set(Box::new(callback)).is_err() {
            return;
        }
        std::thread::spawn(|| unsafe { run_hook_loop() });
    }

    unsafe fn run_hook_loop() {
        let Ok(hmod) = GetModuleHandleW(None) else { return; };
        if SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), hmod, 0).is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && wparam.0 as u32 == WM_MOUSEWHEEL {
            let shift = GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000 != 0;
            let alt = GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000 != 0;
            if shift && alt {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                let delta = (info.mouseData >> 16) as i16;
                if let Some(cb) = CALLBACK.get() {
                    cb(delta > 0);
                }
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }
}

#[cfg(windows)]
pub use platform::install;

#[cfg(not(windows))]
pub fn install<F>(_callback: F)
where
    F: Fn(bool) + Send + Sync + 'static,
{
}
