use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use tauri::AppHandle;

use crate::ui;

#[cfg(windows)]
pub mod wmi;

pub const STEP: u8 = 5;
pub const MIN: u8 = 0;
pub const MAX: u8 = 100;
const SIGNAL_TIMEOUT: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub enum BrightnessError {
    Init(String),
    Get(String),
    Set(String),
    #[allow(dead_code)]
    Unsupported,
}

impl std::fmt::Display for BrightnessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Init(m) => write!(f, "brightness backend init failed: {m}"),
            Self::Get(m) => write!(f, "brightness get failed: {m}"),
            Self::Set(m) => write!(f, "brightness set failed: {m}"),
            Self::Unsupported => write!(f, "brightness control not supported on this platform"),
        }
    }
}

impl std::error::Error for BrightnessError {}

pub trait Backend: 'static {
    fn get(&self) -> Result<u8, BrightnessError>;
    fn set(&self, value: u8) -> Result<(), BrightnessError>;
}

struct Signal {
    dirty: Mutex<bool>,
    cvar: Condvar,
}

impl Signal {
    fn new() -> Self {
        Self {
            dirty: Mutex::new(false),
            cvar: Condvar::new(),
        }
    }

    fn raise(&self) {
        if let Ok(mut d) = self.dirty.lock() {
            *d = true;
            self.cvar.notify_one();
        }
    }

    fn wait_and_take(&self) -> bool {
        let Ok(guard) = self.dirty.lock() else { return false; };
        let Ok((mut guard, _)) = self.cvar.wait_timeout(guard, SIGNAL_TIMEOUT) else {
            return false;
        };
        let was_dirty = *guard;
        *guard = false;
        was_dirty
    }
}

pub struct Controller {
    pending: AtomicI32,
    signal: Arc<Signal>,
    current: Mutex<Option<u8>>,
}

impl Controller {
    pub fn spawn<F, B>(app: AppHandle, init: F) -> Arc<Self>
    where
        F: FnOnce() -> Result<B, BrightnessError> + Send + 'static,
        B: Backend,
    {
        let controller = Arc::new(Self {
            pending: AtomicI32::new(0),
            signal: Arc::new(Signal::new()),
            current: Mutex::new(None),
        });
        let inner = Arc::clone(&controller);
        std::thread::spawn(move || {
            let backend = match init() {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("[lumimouse] {e}");
                    return;
                }
            };
            if let Ok(initial) = backend.get() {
                inner.store_current(initial);
            }
            inner.run(backend, &app);
        });
        controller
    }

    pub fn current(&self) -> Option<u8> {
        self.current.lock().ok().and_then(|g| *g)
    }

    fn store_current(&self, value: u8) {
        if let Ok(mut g) = self.current.lock() {
            *g = Some(value);
        }
    }

    pub fn adjust(&self, up: bool, _app: &AppHandle) {
        self.pending
            .fetch_add(if up { 1 } else { -1 }, Ordering::SeqCst);
        self.signal.raise();
    }

    fn run(&self, backend: impl Backend, app: &AppHandle) {
        loop {
            if !self.signal.wait_and_take() {
                continue;
            }
            let delta = self.pending.swap(0, Ordering::SeqCst);
            if delta == 0 {
                continue;
            }
            // Re-read actual brightness so steps are always relative to truth,
            // even if another app moved the slider or our cache is stale.
            let cur = match backend.get() {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("[lumimouse] {e}");
                    continue;
                }
            };
            self.store_current(cur);
            let next = (cur as i32 + delta * STEP as i32)
                .clamp(MIN as i32, MAX as i32) as u8;
            if next == cur {
                ui::show_brightness(app, cur);
                continue;
            }
            if let Err(e) = backend.set(next) {
                eprintln!("[lumimouse] {e}");
                continue;
            }
            self.store_current(next);
            ui::show_brightness(app, next);
        }
    }
}

#[cfg(windows)]
pub fn default_backend() -> Result<wmi::WmiBackend, BrightnessError> {
    wmi::WmiBackend::new()
}

#[cfg(not(windows))]
pub fn default_backend() -> Result<NoopBackend, BrightnessError> {
    Err(BrightnessError::Unsupported)
}

#[cfg(not(windows))]
pub struct NoopBackend;

#[cfg(not(windows))]
impl Backend for NoopBackend {
    fn get(&self) -> Result<u8, BrightnessError> {
        Err(BrightnessError::Unsupported)
    }
    fn set(&self, _: u8) -> Result<(), BrightnessError> {
        Err(BrightnessError::Unsupported)
    }
}
