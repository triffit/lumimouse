mod brightness;
mod hook;
mod tray;
mod ui;

use std::sync::Arc;

use tauri::{Manager, State};

use brightness::Controller;

#[tauri::command]
fn get_brightness(controller: State<'_, Arc<Controller>>) -> Option<u8> {
    controller.current()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_brightness])
        .setup(|app| {
            tray::setup(app)?;

            let app_handle = app.handle().clone();
            let controller =
                Controller::spawn(app_handle.clone(), brightness::default_backend);

            hook::install({
                let controller = Arc::clone(&controller);
                let app = app_handle;
                move |up| controller.adjust(up, &app)
            });

            app.manage(controller);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
