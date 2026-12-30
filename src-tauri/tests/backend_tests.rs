use adb_phone_backup_lib::adb::DeviceStatusPayload;
use adb_phone_backup_lib::db::{AppDatabase, BackupSessionRecord, FailedFileRecord};

#[test]
fn test_settings_roundtrip() {
    let db = AppDatabase::new_in_memory().unwrap();
    let defaults = db.get_settings().unwrap();
    assert_eq!(defaults.theme, "dark");
    assert!(defaults.smart_auto_skip);

    let mut updated = defaults;
    updated.default_backup_dir = "D:\\TestBackup".to_string();
    updated.auto_subfolder = true;
    db.update_settings(&updated).unwrap();

    let loaded = db.get_settings().unwrap();
    assert_eq!(loaded.default_backup_dir, "D:\\TestBackup");
    assert!(loaded.auto_subfolder);
}

#[test]
fn test_record_session_and_overview_aggregation() {
    let db = AppDatabase::new_in_memory().unwrap();
    let initial_overview = db.get_dashboard_overview("").unwrap();
    assert_eq!(initial_overview.total_backup_files, 0);
    assert_eq!(initial_overview.total_backup_bytes, 0);
    assert!(initial_overview.last_backup_date.is_none());

    let session1 = BackupSessionRecord {
        id: "job-1".to_string(),
        started_at: "2026-11-11T10:00:00Z".to_string(),
        finished_at: Some("2026-11-11T10:01:00Z".to_string()),
        duration_seconds: 60,
        device_serial: "SERIAL1".to_string(),
        device_model: "Phone 1".to_string(),
        device_android_version: "Android 14".to_string(),
        dest_dir: "D:\\Backup".to_string(),
        targets_json: "[]".to_string(),
        preserve_timestamps: true,
        auto_subfolder: false,
        smart_auto_skip: true,
        files_transferred: 10,
        files_skipped: 100,
        files_failed: 0,
        bytes_transferred: 50_000_000,
        status: "completed".to_string(),
        error_message: None,
    };
    db.record_backup_session(&session1).unwrap();

    let overview = db.get_dashboard_overview("").unwrap();
    assert_eq!(overview.total_backup_files, 10);
    assert_eq!(overview.total_backup_bytes, 50_000_000);
    assert_eq!(
        overview.last_backup_date.as_deref(),
        Some("2026-11-11T10:00:00Z")
    );
    assert_eq!(overview.recent_sessions.len(), 1);

    db.clear_backup_history().unwrap();
    let cleared = db.get_dashboard_overview("").unwrap();
    assert_eq!(cleared.total_backup_files, 0);
    assert!(cleared.recent_sessions.is_empty());
}

#[test]
fn test_logs_persistence_and_clear() {
    let db = AppDatabase::new_in_memory().unwrap();
    db.append_log(Some("job-1"), "10:00:00", "info", "Scan started")
        .unwrap();
    db.append_log(Some("job-1"), "10:00:02", "skip", "120 files skipped")
        .unwrap();

    assert_eq!(db.get_log_count().unwrap(), 2);
    let logs = db.list_logs(10).unwrap();
    assert_eq!(logs.len(), 2);
    assert_eq!(logs[0].message, "Scan started");
    assert_eq!(logs[1].level, "skip");

    db.clear_logs().unwrap();
    assert_eq!(db.get_log_count().unwrap(), 0);
}

#[test]
fn test_device_status_deserialization() {
    let raw = r#"{
        "adb_available": true,
        "adb_path": "C:\\platform-tools\\adb.exe",
        "adb_version": "Android Debug Bridge version 1.0.41",
        "custom_adb_path": "",
        "devices": [{
            "serial": "ABC123",
            "status": "device",
            "model": "Pixel 8",
            "product": "shiba",
            "android_version": "Android 14",
            "battery_level": 88,
            "storage_total": "110G",
            "storage_free": "42G",
            "is_ready": true,
            "display_name": "Pixel 8 (ABC123)"
        }],
        "error": null
    }"#;

    let parsed: serde_json::Value = serde_json::from_str(raw).unwrap();
    assert_eq!(parsed["adb_available"], true);
    assert_eq!(parsed["devices"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["devices"][0]["is_ready"], true);
    assert_eq!(parsed["devices"][0]["battery_level"], 88);
    // The native payload type serializes to the same shape.
    let payload = DeviceStatusPayload {
        adb_available: true,
        adb_path: Some("C:\\platform-tools\\adb.exe".to_string()),
        adb_version: None,
        custom_adb_path: String::new(),
        devices: Vec::new(),
        error: None,
    };
    let encoded = serde_json::to_value(&payload).unwrap();
    assert_eq!(encoded["adb_available"], true);
}

#[test]
fn test_failed_file_retry_queue() {
    let db = AppDatabase::new_in_memory().unwrap();
    let failed = FailedFileRecord {
        id: 0,
        serial: "SERIAL1".to_string(),
        remote_path: "/sdcard/DCIM/Camera/IMG.jpg".to_string(),
        local_path: "D:\\Backup\\DCIM\\Camera\\IMG.jpg".to_string(),
        rel_path: "Camera/IMG.jpg".to_string(),
        size_bytes: 1234,
        reason: "Hash tidak cocok setelah salin".to_string(),
        attempts: 1,
        last_attempt_at: "2026-12-30T10:00:00Z".to_string(),
        dest_root: "D:\\Backup".to_string(),
        preserve_timestamps: true,
    };
    db.upsert_failed_file(&failed).unwrap();
    db.upsert_failed_file(&failed).unwrap();
    let rows = db.list_failed_files().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].attempts, 2);
    db.delete_failed_file(rows[0].id).unwrap();
    assert!(db.list_failed_files().unwrap().is_empty());
}
