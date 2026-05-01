mod brightness;
mod hook;
mod tray;
mod ui;

use std::sync::Arc;

use tauri::Manager;

use brightness::Controller;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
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
