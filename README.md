# LumiMouse

Adjust laptop screen brightness with a mouse gesture: **Shift + Alt + Scroll**.

## What it does

- Lives in the system tray. No window, no taskbar entry.
- Global hotkey: hold `Shift + Alt`, scroll the mouse wheel — brightness goes up/down in 5% steps.
- Shows a brief on-screen display (OSD) with the new brightness level.
- Tray menu: **About** opens an info popup, **Quit** exits.

## Platform

Windows only. Brightness is set via WMI (`WmiMonitorBrightnessMethods.WmiSetBrightness`) called directly through COM — no PowerShell shell-out, so changes apply with near-zero latency.

Works on built-in laptop displays that expose ACPI brightness control. External monitors via DDC/CI are not supported (yet).

## Install

Pick one from `src-tauri/target/release/bundle/`:

- `nsis/LumiMouse_<version>_x64-setup.exe` — NSIS installer (recommended)
- `msi/LumiMouse_<version>_x64_en-US.msi` — MSI installer

Or run the bare binary at `src-tauri/target/release/lumimouse.exe`.

## Build from source

Requirements: Rust (stable), Node.js, Windows 10+.

```bash
npm install
npm run tauri build      # production
npm run tauri dev        # development
```

## Project structure

```
src/                          frontend (single HTML file, no framework)
  index.html                  OSD + About UI

src-tauri/
  Cargo.toml                  Rust deps
  tauri.conf.json             Tauri/window config
  src/
    main.rs                   entry point
    lib.rs                    orchestration: tray + controller + hook wiring
    ui.rs                     OSD/About window helpers + event names
    tray.rs                   tray icon + menu handlers
    hook.rs                   Windows low-level mouse hook (Shift+Alt+Wheel)
    brightness.rs             Backend trait, Controller, error type
    brightness/
      wmi.rs                  Windows WMI COM brightness backend
```

### Architecture

- **`brightness::Backend`** — trait abstracting brightness get/set. WMI implementation on Windows; trivially swappable for DDC/CI or other backends.
- **`brightness::Controller`** — owns target value, runs a worker thread that applies brightness via the backend. Coalesces rapid scroll events.
- **`hook`** — installs `WH_MOUSE_LL` on its own thread. Filters for `Shift+Alt+WheelEvent`, swallows the event, invokes a generic callback.
- **`ui`** — emits Tauri events to the webview and resizes/centers/shows the OSD window.
- **`tray`** — builds the tray icon, menu, and dispatches menu events to `ui`.
- **`lib::run`** — wires everything together in Tauri's `setup` hook.

The hook callback is decoupled from the brightness controller via a closure, so neither module depends on the other.

## License

Copyright © 2026 JOPL. All rights reserved.
