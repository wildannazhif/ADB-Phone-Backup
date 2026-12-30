//! End-to-end engine test against a fake `adb` executable: Smart Auto-Skip,
//! hash verification, failed-file retry queue, and versioning — no phone
//! required. Unix-only because the fake adb is a shell script.
#![cfg(unix)]

use adb_phone_backup_lib::adb::Adb;
use adb_phone_backup_lib::db::AppDatabase;
use adb_phone_backup_lib::engine::{BackupRequest, Engine, TargetsConfig};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn write_fake_adb(dir: &Path, phone: &Path) -> PathBuf {
    let script = format!(
        r#"#!/bin/sh
PHONE="{phone}"
# strip "-s SERIAL"
if [ "$1" = "-s" ]; then shift 2; fi
case "$1" in
  version) echo "Android Debug Bridge version 1.0.41";;
  devices) printf "List of devices attached\nFAKE123\tdevice product:fake model:Fake_Phone device:fake\n";;
  shell)
    script="$2"
    case "$script" in
      *getprop*) echo "15";;
      *df*) printf "Filesystem Size Used Avail Use%% Mounted on\n/dev/fuse 256G 100G 156G 40%% /sdcard\n";;
      *dumpsys*) echo "  level: 90";;
      *sha256sum*)
        remote=$(echo "$script" | sed "s/^sha256sum //; s/^'//; s/'$//")
        local="$PHONE${{remote#/sdcard}}"
        sha256sum "$local";;
      *find*)
        dir=$(echo "$script" | sed "s/^find //; s/ -type f.*//; s/^'//; s/'$//")
        local="$PHONE${{dir#/sdcard}}"
        find "$local" -type f -printf "%s $dir/%P\n" 2>/dev/null;;
      *) echo "";;
    esac;;
  pull)
    shift
    if [ "$1" = "-a" ]; then shift; fi
    remote="$1"; dest="$2"
    if echo "$remote" | grep -q gagal && [ -f "$PHONE/.fail_on" ]; then
      echo "adb: error: failed to copy" >&2; exit 1
    fi
    cp "$PHONE${{remote#/sdcard}}" "$dest";;
esac
"#,
        phone = phone.display()
    );
    let path = dir.join("adb");
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn wait_idle(engine: &Engine) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while engine.active_job_id().is_some() {
        assert!(Instant::now() < deadline, "job tidak selesai-selesai");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn request(dest: &Path) -> BackupRequest {
    BackupRequest {
        job_id: None,
        serial: "FAKE123".to_string(),
        dest_dir: dest.to_string_lossy().to_string(),
        auto_subfolder: false,
        preserve_timestamps: true,
        smart_auto_skip: true,
        device_model: "Fake Phone".to_string(),
        device_android_version: "Android 15".to_string(),
        targets: TargetsConfig {
            dcim: true,
            documents: false,
            pictures: false,
            whatsapp: false,
            custom_enabled: false,
            custom_path: String::new(),
            custom_paths: Vec::new(),
        },
        verify_hash: true,
        versioning: true,
        parallel_workers: 2,
        exclude_patterns: vec!["*.tmp".to_string()],
    }
}

#[test]
fn backup_skip_hash_retry_and_versioning() {
    let base = std::env::temp_dir().join(format!("adb-engine-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let phone = base.join("phone");
    let dest = base.join("dest");
    std::fs::create_dir_all(phone.join("DCIM/Camera")).unwrap();
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(phone.join("DCIM/Camera/a.jpg"), b"hello-v1").unwrap();
    std::fs::write(phone.join("DCIM/.nomedia"), b"").unwrap();
    std::fs::write(phone.join("DCIM/Camera/gagal.jpg"), b"retry-me").unwrap();
    std::fs::write(phone.join("DCIM/Camera/skip.tmp"), b"tmp").unwrap();
    std::fs::write(phone.join(".fail_on"), b"1").unwrap();

    let adb_path = write_fake_adb(&base, &phone);
    let db = AppDatabase::new_in_memory().unwrap();
    let engine = Engine::new(Adb::new(adb_path.to_string_lossy().to_string()), db.clone());

    // Pre-scan, then backup reusing the cached plan.
    engine.start_prescan(request(&dest)).unwrap();
    wait_idle(&engine);
    engine.start_backup(request(&dest)).unwrap();
    wait_idle(&engine);

    assert_eq!(
        std::fs::read(dest.join("DCIM/Camera/a.jpg")).unwrap(),
        b"hello-v1"
    );
    assert!(
        dest.join("DCIM/.nomedia").exists(),
        ".nomedia ikut ter-backup"
    );
    assert!(
        !dest.join("DCIM/Camera/skip.tmp").exists(),
        "*.tmp dikecualikan"
    );
    assert!(!dest.join("DCIM/Camera/gagal.jpg").exists());
    assert!(
        !dest.join("DCIM/Camera/gagal.jpg.part").exists(),
        "file .part tidak tertinggal"
    );
    let failed = db.list_failed_files().unwrap();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].rel_path, "Camera/gagal.jpg");

    // Retry after the "connection" recovers.
    std::fs::remove_file(phone.join(".fail_on")).unwrap();
    engine.start_retry("FAKE123".into(), true, true, 2).unwrap();
    wait_idle(&engine);
    assert_eq!(
        std::fs::read(dest.join("DCIM/Camera/gagal.jpg")).unwrap(),
        b"retry-me"
    );
    assert!(db.list_failed_files().unwrap().is_empty());

    // Changed file on the phone: new version lands, old one is archived.
    std::fs::write(phone.join("DCIM/Camera/a.jpg"), b"hello-v2-longer").unwrap();
    engine.start_backup(request(&dest)).unwrap();
    wait_idle(&engine);
    assert_eq!(
        std::fs::read(dest.join("DCIM/Camera/a.jpg")).unwrap(),
        b"hello-v2-longer"
    );
    let mut archived = Vec::new();
    let mut stack = vec![dest.join("_versi")];
    while let Some(dir) = stack.pop() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    stack.push(entry.path());
                } else {
                    archived.push(entry.path());
                }
            }
        }
    }
    assert_eq!(
        archived.len(),
        1,
        "satu versi lama terarsip: {:?}",
        archived
    );
    assert_eq!(std::fs::read(&archived[0]).unwrap(), b"hello-v1");
    assert!(
        archived[0].to_string_lossy().contains("DCIM/Camera/a.jpg")
            || archived[0]
                .to_string_lossy()
                .contains("DCIM\\Camera\\a.jpg"),
        "path arsip mencerminkan struktur asal: {:?}",
        archived[0]
    );

    // Third backup with no changes: everything auto-skips.
    engine.start_backup(request(&dest)).unwrap();
    wait_idle(&engine);
    let sessions = db.list_backup_sessions(1, 0).unwrap();
    assert_eq!(sessions[0].files_transferred, 0);
    assert_eq!(sessions[0].files_skipped, 3);
    assert_eq!(sessions[0].status, "completed");

    let _ = std::fs::remove_dir_all(&base);
}
