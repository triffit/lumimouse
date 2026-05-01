use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use tauri::AppHandle;

use crate::ui;

#[cfg(windows)]
pub mod wmi;

pub const STEP: u8 = 5;
pub const MIN: u8 = 0;
pub const MAX: u8 = 100;
const FALLBACK_BRIGHTNESS: u8 = 50;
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
    target: Mutex<u8>,
    signal: Arc<Signal>,
}

impl Controller {
    pub fn spawn<F, B>(app: AppHandle, init: F) -> Arc<Self>
    where
        F: FnOnce() -> Result<B, BrightnessError> + Send + 'static,
        B: Backend,
    {
        let controller = Arc::new(Self {
            target: Mutex::new(FALLBACK_BRIGHTNESS),
            signal: Arc::new(Signal::new()),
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
                if let Ok(mut t) = inner.target.lock() {
                    *t = initial;
                }
                ui::show_brightness(&app, initial);
            }
            inner.run(backend);
        });
        controller
    }

    pub fn adjust(&self, up: bool, app: &AppHandle) {
        let next = {
            let Ok(mut target) = self.target.lock() else { return; };
            let cur = *target;
            let next = if up {
                cur.saturating_add(STEP).min(MAX)
            } else {
                cur.saturating_sub(STEP).max(MIN)
            };
            if next == cur {
                return;
            }
            *target = next;
            next
        };
        self.signal.raise();
        ui::show_brightness(app, next);
    }

    fn run(&self, backend: impl Backend) {
        loop {
            if self.signal.wait_and_take() {
                let value = self.target.lock().map(|g| *g).unwrap_or(FALLBACK_BRIGHTNESS);
                if let Err(e) = backend.set(value) {
                    eprintln!("[lumimouse] {e}");
                }
            }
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
