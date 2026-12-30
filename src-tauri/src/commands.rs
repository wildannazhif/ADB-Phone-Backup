use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
use tauri::{AppHandle, Manager, State};

use crate::adb::{BrowseDirectoryResult, DeviceStatusPayload};
use crate::db::{
    AppDatabase, AppSettings, BackupSessionRecord, DashboardOverview, FailedFileRecord,
};
use crate::engine::{
    inspect_destination as inspect_dest, BackupRequest, DestinationInspectResult, Engine,
};

#[derive(Debug, serde::Deserialize)]
pub struct BrowseDirParams {
    pub serial: String,
    pub path: String,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
    pub query: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BackendStateSnapshot {
    pub state: String,
    pub engine: String,
    pub adb_available: bool,
    pub adb_path: Option<String>,
    pub adb_version: Option<String>,
    pub custom_adb_path: String,
    pub devices: Vec<crate::adb::DeviceInfo>,
    pub active_job_id: Option<String>,
    pub paused: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub identifier: String,
    pub app_data_dir: String,
    pub db_path: String,
    pub platform: String,
    pub arch: String,
}

fn snapshot(engine: &Engine, with_devices: bool) -> BackendStateSnapshot {
    let status = engine.adb().status_payload(with_devices);
    BackendStateSnapshot {
        state: "ready".to_string(),
        engine: "rust".to_string(),
        adb_available: status.adb_available,
        adb_path: status.adb_path,
        adb_version: status.adb_version,
        custom_adb_path: status.custom_adb_path,
        devices: status.devices,
        active_job_id: engine.active_job_id(),
        paused: engine.is_paused(),
        last_error: status.error,
    }
}

#[tauri::command]
pub async fn get_backend_state(engine: State<'_, Engine>) -> Result<BackendStateSnapshot, String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || snapshot(&engine, true))
        .await
        .map_err(|e| e.to_string())
}

/// The engine is native now — "restart" just restarts the device tracker
/// and refreshes the device list.
#[tauri::command]
pub async fn restart_backend(engine: State<'_, Engine>) -> Result<BackendStateSnapshot, String> {
    engine.adb().kill_tracker();
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || snapshot(&engine, true))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_adb_status(engine: State<'_, Engine>) -> Result<DeviceStatusPayload, String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.adb().status_payload(false))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_adb_path(
    path: String,
    engine: State<'_, Engine>,
    db: State<'_, AppDatabase>,
) -> Result<DeviceStatusPayload, String> {
    let clean = path.trim().to_string();
    engine.adb().set_custom_path(clean.clone());
    if let Ok(mut settings) = db.get_settings() {
        settings.custom_adb_path = clean;
        let _ = db.update_settings(&settings);
    }
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.adb().status_payload(true))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_devices(engine: State<'_, Engine>) -> Result<DeviceStatusPayload, String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || engine.adb().status_payload(true))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn browse_directory(
    params: BrowseDirParams,
    engine: State<'_, Engine>,
) -> Result<BrowseDirectoryResult, String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        engine.adb().browse_directory(
            &params.serial,
            &params.path,
            params.offset.unwrap_or(0),
            params.limit.unwrap_or(200),
            params.query.as_deref().unwrap_or(""),
        )
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn resolve_whatsapp_targets(
    serial: String,
    engine: State<'_, Engine>,
) -> Result<Value, String> {
    let engine = engine.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let targets: Vec<Value> = engine
            .adb()
            .resolve_whatsapp_targets(&serial)
            .into_iter()
            .map(|(remote_path, subfolder)| json!({ "remote_path": remote_path, "subfolder": subfolder }))
            .collect();
        json!({ "targets": targets })
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn inspect_destination(path: String) -> Result<DestinationInspectResult, String> {
    Ok(inspect_dest(&path))
}

#[tauri::command]
pub fn prescan_backup(payload: BackupRequest, engine: State<'_, Engine>) -> Result<Value, String> {
    let job_id = engine.start_prescan(payload)?;
    Ok(json!({ "job_id": job_id, "started": true }))
}

#[tauri::command]
pub fn start_backup(payload: BackupRequest, engine: State<'_, Engine>) -> Result<Value, String> {
    let job_id = engine.start_backup(payload)?;
    Ok(json!({ "job_id": job_id, "started": true }))
}

#[tauri::command]
pub fn pause_backup(engine: State<'_, Engine>) -> Result<Value, String> {
    Ok(json!({ "paused": engine.set_paused(true) }))
}

#[tauri::command]
pub fn resume_backup(engine: State<'_, Engine>) -> Result<Value, String> {
    Ok(json!({ "resumed": engine.set_paused(false) }))
}

#[tauri::command]
pub fn cancel_backup(engine: State<'_, Engine>) -> Result<Value, String> {
    let active = engine.cancel();
    Ok(json!({ "cancelled": active.is_some(), "active_job_id": active }))
}

#[tauri::command]
pub fn list_failed_files(db: State<'_, AppDatabase>) -> Result<Vec<FailedFileRecord>, String> {
    db.list_failed_files().map_err(|e| e.to_string())
}

#[derive(Debug, serde::Deserialize)]
pub struct RetryParams {
    pub serial: Option<String>,
    pub verify_hash: Option<bool>,
    pub versioning: Option<bool>,
    pub parallel_workers: Option<u32>,
}

#[tauri::command]
pub fn retry_failed_files(params: RetryParams, engine: State<'_, Engine>) -> Result<Value, String> {
    let job_id = engine.start_retry(
        params.serial.unwrap_or_default(),
        params.verify_hash.unwrap_or(true),
        params.versioning.unwrap_or(true),
        params.parallel_workers.unwrap_or(3),
    )?;
    Ok(json!({ "job_id": job_id, "started": true }))
}

#[tauri::command]
pub fn clear_failed_files(db: State<'_, AppDatabase>) -> Result<(), String> {
    db.clear_failed_files().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_settings(db: State<'_, AppDatabase>) -> Result<AppSettings, String> {
    db.get_settings().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_settings(
    settings: AppSettings,
    db: State<'_, AppDatabase>,
    engine: State<'_, Engine>,
) -> Result<AppSettings, String> {
    let saved = db.update_settings(&settings).map_err(|e| e.to_string())?;
    if engine.adb().custom_path() != saved.custom_adb_path {
        engine.adb().set_custom_path(saved.custom_adb_path.clone());
    }
    Ok(saved)
}

#[tauri::command]
pub fn get_dashboard_overview(db: State<'_, AppDatabase>) -> Result<DashboardOverview, String> {
    let default_dir = db
        .get_settings()
        .map(|s| s.default_backup_dir)
        .unwrap_or_default();
    db.get_dashboard_overview(&default_dir)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_backup_history(
    limit: Option<usize>,
    offset: Option<usize>,
    db: State<'_, AppDatabase>,
) -> Result<Vec<BackupSessionRecord>, String> {
    db.list_backup_sessions(limit.unwrap_or(50), offset.unwrap_or(0))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_backup_history(db: State<'_, AppDatabase>) -> Result<(), String> {
    db.clear_backup_history().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_log_info(db: State<'_, AppDatabase>) -> Result<Value, String> {
    let count = db.get_log_count().map_err(|e| e.to_string())?;
    let logs = db.list_logs(200).map_err(|e| e.to_string())?;
    Ok(json!({ "total_count": count, "recent": logs }))
}

#[tauri::command]
pub fn export_logs(dest_path: String, db: State<'_, AppDatabase>) -> Result<usize, String> {
    let logs = db.list_logs(10_000).map_err(|e| e.to_string())?;
    let mut out = String::new();
    for l in &logs {
        let sid = l.session_id.as_deref().unwrap_or("-");
        out.push_str(&format!(
            "[{}] [{}] [{}] {}\n",
            l.timestamp,
            sid,
            l.level.to_uppercase(),
            l.message
        ));
    }
    std::fs::write(&dest_path, out).map_err(|e| format!("Gagal menyimpan file log: {}", e))?;
    Ok(logs.len())
}

#[tauri::command]
pub fn clear_logs(db: State<'_, AppDatabase>) -> Result<(), String> {
    db.clear_logs().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_folder_in_explorer(path: String, _app: AppHandle) -> Result<(), String> {
    let clean = path.trim();
    if clean.is_empty() {
        return Err("Path folder kosong.".into());
    }
    if !Path::new(clean).exists() {
        return Err(format!("Folder tidak ditemukan di harddisk: {}", clean));
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg(clean)
            .spawn();
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        use tauri_plugin_opener::OpenerExt;
        _app.opener()
            .open_path(clean, None::<&str>)
            .map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub fn get_app_info(app: AppHandle, db: State<'_, AppDatabase>) -> Result<AppInfo, String> {
    let app_dir = app
        .path()
        .app_data_dir()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(AppInfo {
        name: "ADB Phone Backup".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        identifier: "com.wildannazhif.adbphonebackup".into(),
        app_data_dir: app_dir,
        db_path: db.get_db_path().to_string_lossy().to_string(),
        platform: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
    })
}
