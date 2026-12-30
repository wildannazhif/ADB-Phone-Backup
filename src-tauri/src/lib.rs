pub mod adb;
mod commands;
pub mod db;
pub mod engine;

use tauri::{Emitter, Manager, RunEvent};

use adb::Adb;
use db::AppDatabase;
use engine::Engine;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data = app
                .path()
                .app_data_dir()
                .expect("Failed to resolve Tauri app data directory");

            let db_path = app_data.join("adb_backup.sqlite");
            let db = AppDatabase::new(&db_path).expect("Failed to initialize SQLite database");
            let custom_adb_path = db
                .get_settings()
                .map(|s| s.custom_adb_path)
                .unwrap_or_default();

            let adb = Adb::new(custom_adb_path);
            if let Ok(resource_dir) = app.path().resource_dir() {
                adb.set_resource_dir(resource_dir);
            }

            let engine = Engine::new(adb.clone(), db.clone());
            engine.set_app(app.handle().clone());

            app.manage(db);
            app.manage(engine);

            // Event-driven device tracking (adb track-devices), native.
            let handle = app.handle().clone();
            adb.spawn_tracker(move |payload| {
                let _ = handle.emit("backend://device_status", &payload);
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_backend_state,
            commands::restart_backend,
            commands::get_adb_status,
            commands::set_adb_path,
            commands::list_devices,
            commands::browse_directory,
            commands::resolve_whatsapp_targets,
            commands::inspect_destination,
            commands::prescan_backup,
            commands::start_backup,
            commands::pause_backup,
            commands::resume_backup,
            commands::cancel_backup,
            commands::list_failed_files,
            commands::retry_failed_files,
            commands::clear_failed_files,
            commands::get_settings,
            commands::update_settings,
            commands::get_dashboard_overview,
            commands::list_backup_history,
            commands::clear_backup_history,
            commands::get_log_info,
            commands::export_logs,
            commands::clear_logs,
            commands::open_folder_in_explorer,
            commands::get_app_info,
        ]);

    let app = builder
        .build(tauri::generate_context!())
        .expect("Error while building ADB Phone Backup application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            if let Some(engine) = app_handle.try_state::<Engine>() {
                engine.cancel();
                engine.adb().kill_tracker();
            }
        }
    });
}
