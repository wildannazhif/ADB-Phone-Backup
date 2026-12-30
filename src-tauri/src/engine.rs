//! Native Rust backup engine — replaces the Python sidecar
//! (`ipc_worker.py` + `adb_manager.smart_sync` + `target_resolver.py`).
//!
//! Preserved behaviour: exact relative-path + size Smart Auto-Skip
//! (including 0-byte `.nomedia`), WhatsApp Images/Video/Documents only,
//! existing destination folder layouts are detected so old backups still
//! match, `adb pull -a` timestamp preservation.
//!
//! New in the Rust migration:
//! - Hash verification (SHA-256 on phone vs PC) with a persistent
//!   failed-file retry queue; pulls land in `.part` files and are only
//!   renamed into place once complete (and verified).
//! - Versioning: a changed file's previous copy is archived under
//!   `_versi/<date>/…` instead of being overwritten.
//! - Pause/resume and parallel pull workers (1–4).
//! - Informative pre-scan (per-target new/changed/skipped/excluded,
//!   ETA, free-space check) with exclude-pattern filters; the scan plan
//!   is cached and reused when the backup starts right after.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

use crate::adb::Adb;
use crate::db::{AppDatabase, BackupSessionRecord, FailedFileRecord};

// ---------------------------------------------------------------- request

#[derive(Debug, Clone, Deserialize)]
pub struct TargetsConfig {
    #[serde(default = "default_true")]
    pub dcim: bool,
    #[serde(default = "default_true")]
    pub documents: bool,
    #[serde(default = "default_true")]
    pub pictures: bool,
    #[serde(default = "default_true")]
    pub whatsapp: bool,
    #[serde(default)]
    pub custom_enabled: bool,
    #[serde(default)]
    pub custom_path: String,
    #[serde(default)]
    pub custom_paths: Vec<String>,
}

fn default_true() -> bool {
    true
}

impl Default for TargetsConfig {
    fn default() -> Self {
        Self {
            dcim: true,
            documents: true,
            pictures: true,
            whatsapp: true,
            custom_enabled: false,
            custom_path: String::new(),
            custom_paths: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct BackupRequest {
    pub job_id: Option<String>,
    pub serial: String,
    pub dest_dir: String,
    #[serde(default)]
    pub auto_subfolder: bool,
    #[serde(default = "default_true")]
    pub preserve_timestamps: bool,
    #[serde(default = "default_true")]
    pub smart_auto_skip: bool,
    #[serde(default)]
    pub device_model: String,
    #[serde(default)]
    pub device_android_version: String,
    #[serde(default)]
    pub targets: TargetsConfig,
    #[serde(default = "default_true")]
    pub verify_hash: bool,
    #[serde(default = "default_true")]
    pub versioning: bool,
    #[serde(default = "default_workers")]
    pub parallel_workers: u32,
    #[serde(default)]
    pub exclude_patterns: Vec<String>,
}

fn default_workers() -> u32 {
    3
}

impl BackupRequest {
    fn fingerprint(&self) -> String {
        // Everything that changes the scan plan; job_id deliberately excluded
        // so a pre-scan plan can be reused by the backup that follows it.
        format!(
            "{}|{}|{}|{}|{}|{:?}|{:?}",
            self.serial,
            self.dest_dir.trim(),
            self.auto_subfolder,
            self.smart_auto_skip,
            self.device_model,
            (
                self.targets.dcim,
                self.targets.documents,
                self.targets.pictures,
                self.targets.whatsapp,
                self.targets.custom_enabled,
                &self.targets.custom_path,
                &self.targets.custom_paths,
            ),
            self.exclude_patterns
        )
    }
}

// ------------------------------------------------------------------- plan

#[derive(Debug, Clone)]
struct Target {
    remote_path: String,
    local_path: PathBuf,
    label: String,
}

#[derive(Debug, Clone)]
struct FileTask {
    rel_path: String,
    size: i64,
    remote_full: String,
    local_path: PathBuf,
}

#[derive(Debug, Clone)]
struct TargetPlan {
    target: Target,
    on_phone: usize,
    skipped: usize,
    excluded: usize,
    changed: usize,
    need: Vec<FileTask>,
    new_bytes: i64,
}

#[derive(Debug, Clone)]
struct Plan {
    root_dest: PathBuf,
    targets: Vec<TargetPlan>,
}

impl Plan {
    fn total_new(&self) -> usize {
        self.targets.iter().map(|t| t.need.len()).sum()
    }
    fn total_new_bytes(&self) -> i64 {
        self.targets.iter().map(|t| t.new_bytes).sum()
    }
    fn total_skipped(&self) -> usize {
        self.targets.iter().map(|t| t.skipped).sum()
    }
    fn total_scanned(&self) -> usize {
        self.targets.iter().map(|t| t.on_phone).sum()
    }
}

struct CachedPlan {
    fingerprint: String,
    created: Instant,
    plan: Plan,
}

// ----------------------------------------------------------------- events

#[derive(Debug, Clone, Serialize)]
struct ProgressEvent {
    job_id: String,
    phase: String,
    target_index: usize,
    total_targets: usize,
    target_label: String,
    overall_percent: f64,
    target_percent: f64,
    current_file: String,
    current_file_rel: String,
    files_completed: i64,
    files_skipped: i64,
    files_failed: i64,
    files_total_to_pull: i64,
    files_scanned: i64,
    bytes_transferred: i64,
    bytes_total_to_pull: i64,
    speed_bps: Option<f64>,
    eta_seconds: Option<f64>,
    elapsed_seconds: i64,
    paused: bool,
}

#[derive(Debug, Clone, Serialize)]
struct PrescanTargetItem {
    label: String,
    remote_path: String,
    local_path: String,
    on_phone: usize,
    already_on_disk: usize,
    new_files: usize,
    changed_files: usize,
    excluded_files: usize,
    new_bytes: i64,
}

#[derive(Debug, Clone, Serialize)]
struct PrescanCompletedEvent {
    job_id: String,
    cancelled: bool,
    root_dest: String,
    targets: Vec<PrescanTargetItem>,
    total_on_phone: usize,
    total_already_on_disk: usize,
    total_new: usize,
    total_changed: usize,
    total_excluded: usize,
    total_new_bytes: i64,
    eta_seconds: Option<f64>,
    free_bytes: Option<i64>,
    enough_space: bool,
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct TargetSummaryItem {
    label: String,
    remote_path: String,
    local_path: String,
    transferred: i64,
    skipped: i64,
    errors: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct BackupCompletedEvent {
    job_id: String,
    status: String,
    serial: String,
    device_model: String,
    dest_dir: String,
    files_transferred: i64,
    files_skipped: i64,
    files_failed: i64,
    bytes_transferred: i64,
    duration_seconds: i64,
    targets_summary: Vec<TargetSummaryItem>,
    error: Option<String>,
}

// ----------------------------------------------------------------- engine

struct JobControl {
    id: String,
    kind: String,
    cancel: AtomicBool,
    pause: AtomicBool,
    children: Mutex<HashMap<usize, Child>>,
}

impl JobControl {
    fn kill_children(&self) {
        let mut map = self.children.lock().unwrap();
        for (_, child) in map.iter_mut() {
            let _ = child.kill();
        }
    }
}

#[derive(Clone)]
pub struct Engine {
    adb: Adb,
    db: AppDatabase,
    app: Arc<Mutex<Option<AppHandle>>>,
    job: Arc<Mutex<Option<Arc<JobControl>>>>,
    cache: Arc<Mutex<Option<CachedPlan>>>,
}

impl Engine {
    pub fn new(adb: Adb, db: AppDatabase) -> Self {
        Self {
            adb,
            db,
            app: Arc::new(Mutex::new(None)),
            job: Arc::new(Mutex::new(None)),
            cache: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_app(&self, app: AppHandle) {
        *self.app.lock().unwrap() = Some(app);
    }

    pub fn adb(&self) -> &Adb {
        &self.adb
    }

    pub fn active_job_id(&self) -> Option<String> {
        self.job.lock().unwrap().as_ref().map(|j| j.id.clone())
    }

    pub fn is_paused(&self) -> bool {
        self.job
            .lock()
            .unwrap()
            .as_ref()
            .map(|j| j.pause.load(Ordering::SeqCst))
            .unwrap_or(false)
    }

    fn emit<T: Serialize + Clone>(&self, channel: &str, payload: &T) {
        if let Some(app) = self.app.lock().unwrap().as_ref() {
            let _ = app.emit(channel, payload.clone());
        }
    }

    fn log(&self, job_id: &str, level: &str, message: &str) {
        let ts = chrono::Local::now().format("%H:%M:%S").to_string();
        let _ = self.db.append_log(Some(job_id), &ts, level, message);
        self.emit(
            "backend://backup_log",
            &serde_json::json!({
                "job_id": job_id,
                "timestamp": ts,
                "level": level,
                "message": message,
            }),
        );
    }

    fn claim_job(&self, id: String, kind: &str) -> Result<Arc<JobControl>, String> {
        let mut slot = self.job.lock().unwrap();
        if let Some(active) = slot.as_ref() {
            return Err(format!("Operasi lain ({}) sedang berjalan.", active.kind));
        }
        let job = Arc::new(JobControl {
            id,
            kind: kind.to_string(),
            cancel: AtomicBool::new(false),
            pause: AtomicBool::new(false),
            children: Mutex::new(HashMap::new()),
        });
        *slot = Some(job.clone());
        Ok(job)
    }

    fn release_job(&self, id: &str) {
        let mut slot = self.job.lock().unwrap();
        if slot.as_ref().map(|j| j.id.as_str()) == Some(id) {
            *slot = None;
        }
    }

    pub fn set_paused(&self, paused: bool) -> bool {
        if let Some(job) = self.job.lock().unwrap().as_ref() {
            job.pause.store(paused, Ordering::SeqCst);
            self.log(
                &job.id.clone(),
                "warning",
                if paused {
                    "Backup dijeda — file yang sedang berjalan diselesaikan dulu."
                } else {
                    "Backup dilanjutkan."
                },
            );
            true
        } else {
            false
        }
    }

    pub fn cancel(&self) -> Option<String> {
        let job = self.job.lock().unwrap().clone()?;
        job.cancel.store(true, Ordering::SeqCst);
        job.pause.store(false, Ordering::SeqCst);
        job.kill_children();
        Some(job.id.clone())
    }

    // ------------------------------------------------------------ prescan

    pub fn start_prescan(&self, req: BackupRequest) -> Result<String, String> {
        let job_id = req
            .job_id
            .clone()
            .unwrap_or_else(|| format!("scan-{}", chrono::Utc::now().timestamp()));
        let job = self.claim_job(job_id.clone(), "prescan")?;
        let engine = self.clone();
        std::thread::spawn(move || {
            engine.run_prescan(req, job);
        });
        Ok(job_id)
    }

    fn run_prescan(&self, req: BackupRequest, job: Arc<JobControl>) {
        let started = Instant::now();
        let result = self.build_plan(&req, &job, true);
        match result {
            Ok(plan) => {
                let free = free_space(&plan.root_dest);
                let total_new_bytes = plan.total_new_bytes();
                let event = PrescanCompletedEvent {
                    job_id: job.id.clone(),
                    cancelled: job.cancel.load(Ordering::SeqCst),
                    root_dest: plan.root_dest.to_string_lossy().to_string(),
                    targets: plan
                        .targets
                        .iter()
                        .map(|t| PrescanTargetItem {
                            label: t.target.label.clone(),
                            remote_path: t.target.remote_path.clone(),
                            local_path: t.target.local_path.to_string_lossy().to_string(),
                            on_phone: t.on_phone,
                            already_on_disk: t.skipped,
                            new_files: t.need.len(),
                            changed_files: t.changed,
                            excluded_files: t.excluded,
                            new_bytes: t.new_bytes,
                        })
                        .collect(),
                    total_on_phone: plan.total_scanned(),
                    total_already_on_disk: plan.total_skipped(),
                    total_new: plan.total_new(),
                    total_changed: plan.targets.iter().map(|t| t.changed).sum(),
                    total_excluded: plan.targets.iter().map(|t| t.excluded).sum(),
                    total_new_bytes,
                    eta_seconds: self.estimate_eta(total_new_bytes),
                    free_bytes: free,
                    enough_space: free.map(|f| f >= total_new_bytes).unwrap_or(true),
                    error: None,
                };
                *self.cache.lock().unwrap() = Some(CachedPlan {
                    fingerprint: req.fingerprint(),
                    created: Instant::now(),
                    plan,
                });
                self.log(
                    &job.id,
                    "info",
                    &format!(
                        "Pre-scan selesai dalam {} detik: {} file baru ({}), {} dilewati.",
                        started.elapsed().as_secs(),
                        event.total_new,
                        format_bytes(event.total_new_bytes),
                        event.total_already_on_disk
                    ),
                );
                self.emit("backend://prescan_completed", &event);
            }
            Err(e) => {
                self.emit(
                    "backend://prescan_completed",
                    &PrescanCompletedEvent {
                        job_id: job.id.clone(),
                        cancelled: job.cancel.load(Ordering::SeqCst),
                        root_dest: req.dest_dir.clone(),
                        targets: Vec::new(),
                        total_on_phone: 0,
                        total_already_on_disk: 0,
                        total_new: 0,
                        total_changed: 0,
                        total_excluded: 0,
                        total_new_bytes: 0,
                        eta_seconds: None,
                        free_bytes: None,
                        enough_space: true,
                        error: Some(e),
                    },
                );
            }
        }
        self.release_job(&job.id);
    }

    fn estimate_eta(&self, bytes: i64) -> Option<f64> {
        if bytes <= 0 {
            return Some(0.0);
        }
        let sessions = self.db.list_backup_sessions(5, 0).ok()?;
        let (mut b, mut d) = (0i64, 0i64);
        for s in sessions {
            if s.duration_seconds > 0 && s.bytes_transferred > 0 {
                b += s.bytes_transferred;
                d += s.duration_seconds;
            }
        }
        if b > 0 && d > 0 {
            Some(bytes as f64 / (b as f64 / d as f64))
        } else {
            None
        }
    }

    // ------------------------------------------------------------- backup

    pub fn start_backup(&self, req: BackupRequest) -> Result<String, String> {
        let job_id = req
            .job_id
            .clone()
            .unwrap_or_else(|| format!("backup-{}", chrono::Utc::now().timestamp()));
        let job = self.claim_job(job_id.clone(), "backup")?;
        let engine = self.clone();
        std::thread::spawn(move || {
            engine.run_backup(req, job);
        });
        Ok(job_id)
    }

    fn run_backup(&self, req: BackupRequest, job: Arc<JobControl>) {
        let started = Instant::now();
        let started_at = chrono::Utc::now().to_rfc3339();
        let mut root_dest = PathBuf::from(req.dest_dir.trim());
        let mut summary: Vec<TargetSummaryItem> = Vec::new();
        let (mut transferred, mut skipped, mut failed, mut bytes_done) = (0i64, 0i64, 0i64, 0i64);
        let mut fatal: Option<String> = None;

        // Reuse the pre-scan plan when it is fresh and for the same request.
        let cached = {
            let mut slot = self.cache.lock().unwrap();
            match slot.take() {
                Some(c)
                    if c.fingerprint == req.fingerprint()
                        && c.created.elapsed() < Duration::from_secs(600) =>
                {
                    Some(c.plan)
                }
                _ => None,
            }
        };

        let plan = match cached {
            Some(plan) => {
                self.log(&job.id, "info", "Memakai hasil pre-scan terakhir.");
                Ok(plan)
            }
            None => self.build_plan(&req, &job, false),
        };

        match plan {
            Ok(plan) => {
                root_dest = plan.root_dest.clone();
                if let Err(e) = std::fs::create_dir_all(&root_dest) {
                    fatal = Some(format!("Gagal membuat folder tujuan: {}", e));
                } else {
                    self.log(
                        &job.id,
                        "info",
                        &format!("Memulai backup ke: {}", root_dest.display()),
                    );
                    if req.smart_auto_skip {
                        self.log(
                            &job.id,
                            "skip",
                            "Smart Auto-Skip aktif: relative path & ukuran file dicocokkan persis.",
                        );
                    }
                    if let Some(free) = free_space(&root_dest) {
                        if free < plan.total_new_bytes() {
                            self.log(
                                &job.id,
                                "warning",
                                &format!(
                                    "Ruang bebas tujuan ({}) lebih kecil dari kebutuhan ({}).",
                                    format_bytes(free),
                                    format_bytes(plan.total_new_bytes())
                                ),
                            );
                        }
                    }

                    let total_targets = plan.targets.len();
                    let total_bytes = plan.total_new_bytes();
                    let total_files = plan.total_new() as i64;
                    let counters = Arc::new(Counters::default());
                    counters
                        .skipped
                        .store(plan.total_skipped() as i64, Ordering::SeqCst);
                    skipped = plan.total_skipped() as i64;

                    for (idx, tp) in plan.targets.iter().enumerate() {
                        if job.cancel.load(Ordering::SeqCst) {
                            break;
                        }
                        let _ = std::fs::create_dir_all(&tp.target.local_path);
                        self.log(
                            &job.id,
                            "info",
                            &format!(
                                "[{}/{}] {}: {} file baru, {} dilewati, {} dikecualikan.",
                                idx + 1,
                                total_targets,
                                tp.target.label,
                                tp.need.len(),
                                tp.skipped,
                                tp.excluded
                            ),
                        );
                        let before_t = counters.transferred.load(Ordering::SeqCst);
                        let before_f = counters.failed.load(Ordering::SeqCst);
                        self.pull_tasks(
                            &req,
                            &job,
                            &tp.need,
                            &root_dest,
                            &counters,
                            ProgressCtx {
                                target_index: idx + 1,
                                total_targets,
                                target_label: tp.target.label.clone(),
                                total_files,
                                total_bytes,
                                total_scanned: plan.total_scanned() as i64,
                                started,
                            },
                        );
                        summary.push(TargetSummaryItem {
                            label: tp.target.label.clone(),
                            remote_path: tp.target.remote_path.clone(),
                            local_path: tp.target.local_path.to_string_lossy().to_string(),
                            transferred: counters.transferred.load(Ordering::SeqCst) - before_t,
                            skipped: tp.skipped as i64,
                            errors: counters.failed.load(Ordering::SeqCst) - before_f,
                            error: None,
                        });
                    }
                    transferred = counters.transferred.load(Ordering::SeqCst);
                    failed = counters.failed.load(Ordering::SeqCst);
                    bytes_done = counters.bytes.load(Ordering::SeqCst);
                }
            }
            Err(e) => fatal = Some(e),
        }

        let duration = started.elapsed().as_secs() as i64;
        let cancelled = job.cancel.load(Ordering::SeqCst);
        let status = if fatal.is_some() {
            "failed"
        } else if cancelled {
            "cancelled"
        } else if failed > 0 {
            "completed_with_errors"
        } else {
            "completed"
        };
        match status {
            "completed" => self.log(
                &job.id,
                "success",
                &format!(
                    "BACKUP SELESAI dalam {} detik! ({} disalin, {} dilewati).",
                    duration, transferred, skipped
                ),
            ),
            "completed_with_errors" => self.log(
                &job.id,
                "warning",
                &format!(
                    "Backup selesai dengan {} kegagalan ({} disalin, {} dilewati). File gagal bisa di-retry dari panel File Gagal.",
                    failed, transferred, skipped
                ),
            ),
            "cancelled" => self.log(&job.id, "warning", "Operasi backup dibatalkan oleh pengguna."),
            _ => self.log(
                &job.id,
                "error",
                &format!("Backup gagal: {}", fatal.clone().unwrap_or_default()),
            ),
        }

        let _ = self.db.record_backup_session(&BackupSessionRecord {
            id: job.id.clone(),
            started_at,
            finished_at: Some(chrono::Utc::now().to_rfc3339()),
            duration_seconds: duration,
            device_serial: req.serial.clone(),
            device_model: req.device_model.clone(),
            device_android_version: req.device_android_version.clone(),
            dest_dir: root_dest.to_string_lossy().to_string(),
            targets_json: serde_json::to_string(&summary).unwrap_or_else(|_| "[]".into()),
            preserve_timestamps: req.preserve_timestamps,
            auto_subfolder: req.auto_subfolder,
            smart_auto_skip: req.smart_auto_skip,
            files_transferred: transferred,
            files_skipped: skipped,
            files_failed: failed,
            bytes_transferred: bytes_done,
            status: status.to_string(),
            error_message: fatal.clone(),
        });

        self.emit(
            "backend://backup_completed",
            &BackupCompletedEvent {
                job_id: job.id.clone(),
                status: status.to_string(),
                serial: req.serial.clone(),
                device_model: req.device_model.clone(),
                dest_dir: root_dest.to_string_lossy().to_string(),
                files_transferred: transferred,
                files_skipped: skipped,
                files_failed: failed,
                bytes_transferred: bytes_done,
                duration_seconds: duration,
                targets_summary: summary,
                error: fatal,
            },
        );
        self.release_job(&job.id);
    }

    // -------------------------------------------------------------- retry

    pub fn start_retry(
        &self,
        serial: String,
        verify_hash: bool,
        versioning: bool,
        parallel_workers: u32,
    ) -> Result<String, String> {
        let job_id = format!("retry-{}", chrono::Utc::now().timestamp());
        let job = self.claim_job(job_id.clone(), "retry")?;
        let engine = self.clone();
        std::thread::spawn(move || {
            engine.run_retry(serial, verify_hash, versioning, parallel_workers, job);
        });
        Ok(job_id)
    }

    fn run_retry(
        &self,
        serial: String,
        verify_hash: bool,
        versioning: bool,
        parallel_workers: u32,
        job: Arc<JobControl>,
    ) {
        let started = Instant::now();
        let rows: Vec<FailedFileRecord> = self
            .db
            .list_failed_files()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| serial.is_empty() || r.serial == serial)
            .collect();

        let req = BackupRequest {
            job_id: Some(job.id.clone()),
            serial: serial.clone(),
            dest_dir: rows
                .first()
                .map(|r| r.dest_root.clone())
                .unwrap_or_default(),
            auto_subfolder: false,
            preserve_timestamps: rows.first().map(|r| r.preserve_timestamps).unwrap_or(true),
            smart_auto_skip: false,
            device_model: String::new(),
            device_android_version: String::new(),
            targets: TargetsConfig::default(),
            verify_hash,
            versioning,
            parallel_workers,
            exclude_patterns: Vec::new(),
        };

        let tasks: Vec<FileTask> = rows
            .iter()
            .map(|r| FileTask {
                rel_path: r.rel_path.clone(),
                size: r.size_bytes,
                remote_full: r.remote_path.clone(),
                local_path: PathBuf::from(&r.local_path),
            })
            .collect();
        let root_dest = PathBuf::from(&req.dest_dir);
        let counters = Arc::new(Counters::default());
        self.log(
            &job.id,
            "info",
            &format!("Retry {} file gagal…", tasks.len()),
        );
        self.pull_tasks(
            &req,
            &job,
            &tasks,
            &root_dest,
            &counters,
            ProgressCtx {
                target_index: 1,
                total_targets: 1,
                target_label: "Retry file gagal".to_string(),
                total_files: tasks.len() as i64,
                total_bytes: tasks.iter().map(|t| t.size.max(0)).sum(),
                total_scanned: tasks.len() as i64,
                started,
            },
        );

        let transferred = counters.transferred.load(Ordering::SeqCst);
        let failed = counters.failed.load(Ordering::SeqCst);
        let cancelled = job.cancel.load(Ordering::SeqCst);
        let status = if cancelled {
            "cancelled"
        } else if failed > 0 {
            "completed_with_errors"
        } else {
            "completed"
        };
        self.log(
            &job.id,
            if failed == 0 { "success" } else { "warning" },
            &format!(
                "Retry selesai: {} berhasil, {} masih gagal.",
                transferred, failed
            ),
        );
        self.emit(
            "backend://backup_completed",
            &BackupCompletedEvent {
                job_id: job.id.clone(),
                status: status.to_string(),
                serial,
                device_model: String::new(),
                dest_dir: req.dest_dir.clone(),
                files_transferred: transferred,
                files_skipped: 0,
                files_failed: failed,
                bytes_transferred: counters.bytes.load(Ordering::SeqCst),
                duration_seconds: started.elapsed().as_secs() as i64,
                targets_summary: vec![TargetSummaryItem {
                    label: "Retry file gagal".to_string(),
                    remote_path: String::new(),
                    local_path: req.dest_dir.clone(),
                    transferred,
                    skipped: 0,
                    errors: failed,
                    error: None,
                }],
                error: None,
            },
        );
        self.release_job(&job.id);
    }

    // --------------------------------------------------------------- plan

    fn build_plan(
        &self,
        req: &BackupRequest,
        job: &Arc<JobControl>,
        emit_prescan_progress: bool,
    ) -> Result<Plan, String> {
        let root_dest =
            compute_backup_root_dest(&req.dest_dir, req.auto_subfolder, &req.device_model);
        let targets = build_active_targets(&self.adb, &root_dest, req);
        if targets.is_empty() {
            return Err("Tidak ada folder target backup yang dipilih.".to_string());
        }
        let total_targets = targets.len();
        let mut plan_targets = Vec::new();

        for (idx, target) in targets.into_iter().enumerate() {
            if job.cancel.load(Ordering::SeqCst) {
                break;
            }
            if emit_prescan_progress {
                self.emit(
                    "backend://prescan_progress",
                    &serde_json::json!({
                        "job_id": job.id,
                        "target_index": idx + 1,
                        "total_targets": total_targets,
                        "target_label": target.label,
                        "remote_path": target.remote_path,
                    }),
                );
            } else {
                self.emit(
                    "backend://backup_progress",
                    &ProgressEvent {
                        job_id: job.id.clone(),
                        phase: "scanning".to_string(),
                        target_index: idx + 1,
                        total_targets,
                        target_label: target.label.clone(),
                        overall_percent: (idx as f64 / total_targets as f64) * 100.0,
                        target_percent: 0.0,
                        current_file: String::new(),
                        current_file_rel: String::new(),
                        files_completed: 0,
                        files_skipped: 0,
                        files_failed: 0,
                        files_total_to_pull: 0,
                        files_scanned: 0,
                        bytes_transferred: 0,
                        bytes_total_to_pull: 0,
                        speed_bps: None,
                        eta_seconds: None,
                        elapsed_seconds: 0,
                        paused: false,
                    },
                );
            }
            self.log(
                &job.id,
                "info",
                &format!("Memindai file di HP: {}…", target.remote_path),
            );

            let phone_files = self.adb.scan_remote_files(&req.serial, &target.remote_path);
            let local_index = build_local_index(&target.local_path);

            let mut skipped = 0usize;
            let mut excluded = 0usize;
            let mut changed = 0usize;
            let mut need = Vec::new();
            let mut new_bytes = 0i64;

            for (rel_path, size) in &phone_files {
                if is_excluded(rel_path, &req.exclude_patterns) {
                    excluded += 1;
                    continue;
                }
                let rel_norm = normalize_rel(rel_path);
                let local_size = local_index.get(&rel_norm);
                if req.smart_auto_skip && local_size == Some(size) {
                    skipped += 1;
                    continue;
                }
                let existed_before = local_size.is_some();
                if existed_before {
                    changed += 1;
                }
                new_bytes += (*size).max(0);
                need.push(FileTask {
                    rel_path: rel_path.clone(),
                    size: *size,
                    remote_full: format!(
                        "{}/{}",
                        target.remote_path.trim_end_matches('/'),
                        rel_path
                    ),
                    local_path: target
                        .local_path
                        .join(rel_path.replace('/', std::path::MAIN_SEPARATOR_STR)),
                });
            }

            plan_targets.push(TargetPlan {
                on_phone: phone_files.len(),
                skipped,
                excluded,
                changed,
                need,
                new_bytes,
                target,
            });
        }

        Ok(Plan {
            root_dest,
            targets: plan_targets,
        })
    }

    // --------------------------------------------------------------- pull

    fn pull_tasks(
        &self,
        req: &BackupRequest,
        job: &Arc<JobControl>,
        tasks: &[FileTask],
        root_dest: &Path,
        counters: &Arc<Counters>,
        ctx: ProgressCtx,
    ) {
        if tasks.is_empty() {
            return;
        }
        let workers = req.parallel_workers.clamp(1, 4) as usize;
        let next = Arc::new(AtomicUsize::new(0));
        let last_emit = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(1)));

        std::thread::scope(|scope| {
            for worker_id in 0..workers {
                let next = next.clone();
                let counters = counters.clone();
                let last_emit = last_emit.clone();
                let ctx = &ctx;
                scope.spawn(move || loop {
                    if job.cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    // Pause: stop taking new files; in-flight pulls finish.
                    while job.pause.load(Ordering::SeqCst) && !job.cancel.load(Ordering::SeqCst) {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    if i >= tasks.len() {
                        return;
                    }
                    let task = &tasks[i];
                    self.emit_progress(req, job, counters.as_ref(), ctx, task, &last_emit, false);
                    match self.pull_one(req, job, worker_id, task, root_dest) {
                        Ok(bytes) => {
                            counters.transferred.fetch_add(1, Ordering::SeqCst);
                            counters.bytes.fetch_add(bytes, Ordering::SeqCst);
                            // A previously failed file that now succeeds
                            // leaves the retry queue.
                            if let Ok(rows) = self.db.list_failed_files() {
                                for row in rows {
                                    if row.serial == req.serial
                                        && row.remote_path == task.remote_full
                                        && row.local_path == task.local_path.to_string_lossy()
                                    {
                                        let _ = self.db.delete_failed_file(row.id);
                                    }
                                }
                            }
                            let done = counters.transferred.load(Ordering::SeqCst);
                            if done <= 5 || done % 25 == 0 {
                                self.log(
                                    &job.id,
                                    "detail",
                                    &format!(
                                        "✓ Disalin ({}/{}): {}",
                                        done,
                                        ctx.total_files,
                                        file_name(&task.rel_path)
                                    ),
                                );
                            }
                        }
                        Err(reason) => {
                            if job.cancel.load(Ordering::SeqCst) {
                                return;
                            }
                            counters.failed.fetch_add(1, Ordering::SeqCst);
                            self.log(
                                &job.id,
                                "error",
                                &format!("✗ Gagal ({}): {}", file_name(&task.rel_path), reason),
                            );
                            let _ = self.db.upsert_failed_file(&FailedFileRecord {
                                id: 0,
                                serial: req.serial.clone(),
                                remote_path: task.remote_full.clone(),
                                local_path: task.local_path.to_string_lossy().to_string(),
                                rel_path: task.rel_path.clone(),
                                size_bytes: task.size,
                                reason,
                                attempts: 1,
                                last_attempt_at: chrono::Utc::now().to_rfc3339(),
                                dest_root: root_dest.to_string_lossy().to_string(),
                                preserve_timestamps: req.preserve_timestamps,
                            });
                        }
                    }
                    self.emit_progress(req, job, counters.as_ref(), ctx, task, &last_emit, true);
                });
            }
        });
    }

    fn pull_one(
        &self,
        req: &BackupRequest,
        job: &Arc<JobControl>,
        worker_id: usize,
        task: &FileTask,
        root_dest: &Path,
    ) -> Result<i64, String> {
        if let Some(parent) = task.local_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Gagal membuat folder tujuan: {}", e))?;
        }
        let part_path = part_path_for(&task.local_path);
        let _ = std::fs::remove_file(&part_path);

        let mut cmd = self.adb.command(&[])?;
        cmd.arg("-s").arg(&req.serial).arg("pull");
        if req.preserve_timestamps {
            cmd.arg("-a");
        }
        cmd.arg(&task.remote_full)
            .arg(&part_path)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let child = cmd
            .spawn()
            .map_err(|e| format!("Gagal menjalankan adb pull: {}", e))?;
        job.children.lock().unwrap().insert(worker_id, child);

        // Wait, honouring cancellation (cancel kills registered children).
        let status = loop {
            {
                let mut map = job.children.lock().unwrap();
                match map.get_mut(&worker_id) {
                    Some(child) => match child.try_wait() {
                        Ok(Some(status)) => {
                            let child = map.remove(&worker_id).unwrap();
                            break (status, child);
                        }
                        Ok(None) => {}
                        Err(e) => {
                            map.remove(&worker_id);
                            return Err(format!("Gagal menunggu adb pull: {}", e));
                        }
                    },
                    None => return Err("Proses pull hilang.".to_string()),
                }
            }
            std::thread::sleep(Duration::from_millis(30));
        };
        let (status, child) = status;
        let output = child.wait_with_output().ok();
        if job.cancel.load(Ordering::SeqCst) {
            let _ = std::fs::remove_file(&part_path);
            return Err("Dibatalkan".to_string());
        }
        if !status.success() {
            let _ = std::fs::remove_file(&part_path);
            let stderr = output
                .map(|o| String::from_utf8_lossy(&o.stderr).trim().to_string())
                .unwrap_or_default();
            return Err(if stderr.is_empty() {
                format!("adb pull gagal (exit {})", status.code().unwrap_or(-1))
            } else {
                stderr
            });
        }

        let part_size = std::fs::metadata(&part_path)
            .map(|m| m.len() as i64)
            .unwrap_or(-1);
        if part_size < 0 {
            return Err("File hasil pull tidak ditemukan.".to_string());
        }
        if task.size > 0 && part_size != task.size {
            let _ = std::fs::remove_file(&part_path);
            return Err(format!(
                "Ukuran tidak cocok: di HP {} byte, hasil salin {} byte",
                task.size, part_size
            ));
        }

        if req.verify_hash {
            let local_hash = sha256_file(&part_path)
                .ok_or_else(|| "Gagal menghitung hash file hasil salin.".to_string())?;
            match self.adb.remote_sha256(&req.serial, &task.remote_full) {
                Some(remote_hash) if remote_hash != local_hash => {
                    let _ = std::fs::remove_file(&part_path);
                    return Err("Hash tidak cocok setelah salin".to_string());
                }
                Some(_) => {}
                None => {
                    self.log(
                        &job.id,
                        "warning",
                        &format!(
                            "Hash di HP tidak bisa dibaca untuk {}, verifikasi dilewati.",
                            file_name(&task.rel_path)
                        ),
                    );
                }
            }
        }

        // Finalize: archive the previous version (when it actually differs),
        // then rename the verified .part into place.
        if task.local_path.exists() {
            let same = std::fs::metadata(&task.local_path)
                .map(|m| m.len() as i64 == part_size)
                .unwrap_or(false)
                && (!req.verify_hash
                    || sha256_file(&task.local_path)
                        .zip(sha256_file(&part_path))
                        .map(|(a, b)| a == b)
                        .unwrap_or(false));
            if req.versioning && !same {
                archive_version(root_dest, task)?;
            } else {
                std::fs::remove_file(&task.local_path)
                    .map_err(|e| format!("Gagal menimpa file lama: {}", e))?;
            }
        }
        std::fs::rename(&part_path, &task.local_path)
            .map_err(|e| format!("Gagal memindahkan file hasil salin: {}", e))?;
        Ok(if task.size > 0 { task.size } else { part_size })
    }

    fn emit_progress(
        &self,
        _req: &BackupRequest,
        job: &Arc<JobControl>,
        counters: &Counters,
        ctx: &ProgressCtx,
        task: &FileTask,
        last_emit: &Mutex<Instant>,
        force: bool,
    ) {
        {
            let mut last = last_emit.lock().unwrap();
            if !force && last.elapsed() < Duration::from_millis(150) {
                return;
            }
            *last = Instant::now();
        }
        let bytes = counters.bytes.load(Ordering::SeqCst);
        let elapsed = ctx.started.elapsed().as_secs_f64();
        let speed = if elapsed >= 0.5 && bytes > 0 {
            Some(bytes as f64 / elapsed)
        } else {
            None
        };
        let eta = speed.and_then(|s| {
            if s > 0.0 && ctx.total_bytes > bytes {
                Some((ctx.total_bytes - bytes) as f64 / s)
            } else {
                None
            }
        });
        let overall = if ctx.total_bytes > 0 {
            (bytes as f64 / ctx.total_bytes as f64 * 100.0).min(100.0)
        } else if ctx.total_files > 0 {
            (counters.transferred.load(Ordering::SeqCst) as f64 / ctx.total_files as f64 * 100.0)
                .min(100.0)
        } else {
            100.0
        };
        let paused = job.pause.load(Ordering::SeqCst);
        self.emit(
            "backend://backup_progress",
            &ProgressEvent {
                job_id: job.id.clone(),
                phase: if paused {
                    "paused".to_string()
                } else {
                    "transferring".to_string()
                },
                target_index: ctx.target_index,
                total_targets: ctx.total_targets,
                target_label: ctx.target_label.clone(),
                overall_percent: (overall * 100.0).round() / 100.0,
                target_percent: (overall * 100.0).round() / 100.0,
                current_file: file_name(&task.rel_path),
                current_file_rel: task.rel_path.clone(),
                files_completed: counters.transferred.load(Ordering::SeqCst),
                files_skipped: counters.skipped.load(Ordering::SeqCst),
                files_failed: counters.failed.load(Ordering::SeqCst),
                files_total_to_pull: ctx.total_files,
                files_scanned: ctx.total_scanned,
                bytes_transferred: bytes,
                bytes_total_to_pull: ctx.total_bytes,
                speed_bps: speed.map(|s| (s * 10.0).round() / 10.0),
                eta_seconds: eta.map(|s| (s * 10.0).round() / 10.0),
                elapsed_seconds: elapsed as i64,
                paused,
            },
        );
    }
}

#[derive(Default)]
struct Counters {
    transferred: AtomicI64,
    skipped: AtomicI64,
    failed: AtomicI64,
    bytes: AtomicI64,
}

struct ProgressCtx {
    target_index: usize,
    total_targets: usize,
    target_label: String,
    total_files: i64,
    total_bytes: i64,
    total_scanned: i64,
    started: Instant,
}

// ------------------------------------------------------------- destination

#[derive(Debug, Clone, Serialize)]
pub struct DestinationInspectResult {
    pub valid: bool,
    pub exists: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_bytes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_bytes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used_bytes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub used_percent: Option<f64>,
    pub error: Option<String>,
}

pub fn inspect_destination(path: &str) -> DestinationInspectResult {
    let clean = path.trim();
    if clean.is_empty() {
        return DestinationInspectResult {
            valid: false,
            exists: false,
            path: None,
            drive: None,
            total_bytes: None,
            free_bytes: None,
            used_bytes: None,
            used_percent: None,
            error: Some("Folder tujuan belum dipilih.".to_string()),
        };
    }
    let target = PathBuf::from(clean);
    let mut probe: Option<PathBuf> = None;
    let mut cur: Option<&Path> = Some(target.as_path());
    while let Some(p) = cur {
        if p.exists() {
            probe = Some(p.to_path_buf());
            break;
        }
        cur = p.parent();
    }
    let Some(probe) = probe else {
        return DestinationInspectResult {
            valid: false,
            exists: false,
            path: Some(clean.to_string()),
            drive: None,
            total_bytes: None,
            free_bytes: None,
            used_bytes: None,
            used_percent: None,
            error: Some("Drive atau path tujuan tidak ditemukan.".to_string()),
        };
    };
    let total = fs2::total_space(&probe).map(|v| v as i64).ok();
    let free = fs2::available_space(&probe).map(|v| v as i64).ok();
    let (used, pct) = match (total, free) {
        (Some(t), Some(f)) if t > 0 => {
            let u = t - f;
            (
                Some(u),
                Some(((u as f64 / t as f64) * 1000.0).round() / 10.0),
            )
        }
        _ => (None, None),
    };
    let drive = target
        .components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| probe.to_string_lossy().to_string());
    DestinationInspectResult {
        valid: true,
        exists: target.exists(),
        path: Some(clean.to_string()),
        drive: Some(drive),
        total_bytes: total,
        free_bytes: free,
        used_bytes: used,
        used_percent: pct,
        error: None,
    }
}

fn free_space(path: &Path) -> Option<i64> {
    let mut cur: Option<&Path> = Some(path);
    while let Some(p) = cur {
        if p.exists() {
            return fs2::available_space(p).map(|v| v as i64).ok();
        }
        cur = p.parent();
    }
    None
}

// ---------------------------------------------------------- target layout
// Port of target_resolver.py — folder compatibility rules are preserved so
// backups made by older versions are still found and auto-skipped.

fn resolve_target_dir(base_dest: &Path, category: &str, sub_name: &str) -> PathBuf {
    let base = base_dest;
    let base_lower = base
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let simple = |names: &[&str], fallback: &str| -> PathBuf {
        if names.iter().any(|n| n.to_lowercase() == base_lower) {
            return base.to_path_buf();
        }
        for candidate in names {
            let p = base.join(candidate);
            if p.is_dir() {
                return p;
            }
        }
        base.join(fallback)
    };

    match category {
        "DCIM" => simple(&["DCIM", "dcim", "Camera", "camera"], "DCIM"),
        "Documents" => simple(
            &["Documents", "documents", "Dokumen", "dokumen"],
            "Documents",
        ),
        "Pictures" => simple(&["Pictures", "pictures", "Gambar", "gambar"], "Pictures"),
        "WhatsApp" => {
            let clean_sub = Path::new(sub_name)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| sub_name.to_string());
            let stripped = clean_sub.replace("WhatsApp ", "");
            let candidates = [
                base.join("WhatsApp").join(&clean_sub),
                base.join(&clean_sub),
                base.join("WhatsApp Media").join(&clean_sub),
                base.join("Media").join(&clean_sub),
                base.join("WhatsApp").join(&stripped),
                base.join(&stripped),
            ];
            for c in candidates {
                if c.is_dir() {
                    return c;
                }
            }
            base.join("WhatsApp").join(&clean_sub)
        }
        _ => base.join(if sub_name.is_empty() {
            category
        } else {
            sub_name
        }),
    }
}

fn compute_backup_root_dest(dest_dir: &str, auto_subfolder: bool, device_model: &str) -> PathBuf {
    let clean = PathBuf::from(dest_dir.trim());
    if !auto_subfolder {
        return clean;
    }
    let raw = if device_model.is_empty() {
        "Android_Device"
    } else {
        device_model
    };
    let device_clean: String = raw
        .replace([' ', '/'], "_")
        .chars()
        .map(|c| if "<>:\"\\|?*".contains(c) { '_' } else { c })
        .collect();
    let stamp = chrono::Local::now().format("%Y-%m-%d");
    clean.join(format!("Backup_{}_{}", device_clean, stamp))
}

fn build_active_targets(adb: &Adb, root_dest: &Path, req: &BackupRequest) -> Vec<Target> {
    let cfg = &req.targets;
    let mut targets = Vec::new();
    if cfg.dcim {
        targets.push(Target {
            remote_path: "/sdcard/DCIM".into(),
            local_path: resolve_target_dir(root_dest, "DCIM", ""),
            label: "DCIM".into(),
        });
    }
    if cfg.documents {
        targets.push(Target {
            remote_path: "/sdcard/Documents".into(),
            local_path: resolve_target_dir(root_dest, "Documents", ""),
            label: "Dokumen".into(),
        });
    }
    if cfg.pictures {
        targets.push(Target {
            remote_path: "/sdcard/Pictures".into(),
            local_path: resolve_target_dir(root_dest, "Pictures", ""),
            label: "Pictures".into(),
        });
    }
    if cfg.whatsapp {
        for (remote, sub) in adb.resolve_whatsapp_targets(&req.serial) {
            targets.push(Target {
                local_path: resolve_target_dir(root_dest, "WhatsApp", &sub),
                label: format!("WhatsApp ({})", sub),
                remote_path: remote,
            });
        }
    }

    let mut custom_paths: Vec<String> = Vec::new();
    if cfg.custom_enabled && !cfg.custom_path.trim().is_empty() {
        custom_paths.push(cfg.custom_path.trim().to_string());
    }
    for p in &cfg.custom_paths {
        let clean = p.trim().to_string();
        if !clean.is_empty() && !custom_paths.contains(&clean) {
            custom_paths.push(clean);
        }
    }
    let mut seen: HashSet<String> = targets
        .iter()
        .map(|t| t.remote_path.trim_end_matches('/').to_string())
        .collect();
    for c_path in custom_paths {
        let norm = c_path.trim_end_matches('/').to_string();
        let norm = if norm.is_empty() {
            "/".to_string()
        } else {
            norm
        };
        if !seen.insert(norm.clone()) {
            continue;
        }
        let name = norm
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("Custom_Folder")
            .to_string();
        targets.push(Target {
            local_path: root_dest.join(&name),
            label: format!("Kustom ({})", name),
            remote_path: c_path,
        });
    }
    targets
}

// ---------------------------------------------------------------- helpers

fn normalize_rel(rel: &str) -> String {
    rel.replace('\\', "/").trim_matches('/').to_lowercase()
}

fn build_local_index(local_dest: &Path) -> HashMap<String, i64> {
    let mut index = HashMap::new();
    if !local_dest.exists() {
        return index;
    }
    let mut stack = vec![local_dest.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                // Archived versions and partial pulls never count as backed up.
                if name != "_versi" {
                    stack.push(path);
                }
            } else if !name.ends_with(".part") {
                if let Ok(meta) = entry.metadata() {
                    if let Ok(rel) = path.strip_prefix(local_dest) {
                        index.insert(normalize_rel(&rel.to_string_lossy()), meta.len() as i64);
                    }
                }
            }
        }
    }
    index
}

fn part_path_for(local_path: &Path) -> PathBuf {
    let mut name = local_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    name.push_str(".part");
    local_path.with_file_name(name)
}

fn archive_version(root_dest: &Path, task: &FileTask) -> Result<(), String> {
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    // Mirror the file's path relative to the backup root, e.g.
    // DCIM/Camera/IMG.jpg -> _versi/2026-12-30/DCIM/Camera/IMG.jpg
    let relative = task
        .local_path
        .strip_prefix(root_dest)
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|_| {
            PathBuf::from(task.rel_path.replace('/', std::path::MAIN_SEPARATOR_STR))
        });
    let mut dest = root_dest.join("_versi").join(&date).join(relative);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Gagal membuat folder arsip versi: {}", e))?;
    }
    if dest.exists() {
        let stamp = chrono::Local::now().format("%H%M%S");
        let stem = dest
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let ext = dest
            .extension()
            .map(|s| format!(".{}", s.to_string_lossy()))
            .unwrap_or_default();
        dest = dest.with_file_name(format!("{}_{}{}", stem, stamp, ext));
    }
    std::fs::rename(&task.local_path, &dest)
        .map_err(|e| format!("Gagal mengarsipkan versi lama: {}", e))
}

fn sha256_file(path: &Path) -> Option<String> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 128 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(format!("{:x}", hasher.finalize()))
}

fn file_name(rel: &str) -> String {
    rel.rsplit('/').next().unwrap_or(rel).to_string()
}

pub fn format_bytes(bytes: i64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes.max(0) as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", bytes.max(0), units[unit])
    } else {
        format!("{:.1} {}", value, units[unit]).replace('.', ",")
    }
}

// ---------------------------------------------------------- exclude globs

/// Exclude-pattern matching for pre-scan filters. Patterns are matched
/// case-insensitively against the relative path; a pattern without `/`
/// matches any path segment or the file name (`.thumbnails`, `*.tmp`),
/// a pattern with `/` matches the whole path or any suffix of it
/// (`*/cache/*`). `*` matches any run of characters, `?` one character.
pub fn is_excluded(rel_path: &str, patterns: &[String]) -> bool {
    let rel = rel_path.replace('\\', "/").to_lowercase();
    let segments: Vec<&str> = rel.split('/').collect();
    for raw in patterns {
        let pattern = raw.trim().trim_matches('/').to_lowercase();
        if pattern.is_empty() {
            continue;
        }
        if pattern.contains('/') {
            if glob_match(&pattern, &rel) {
                return true;
            }
            // Suffix match at segment boundaries: "cache/*" hits "a/cache/x".
            for i in 1..segments.len() {
                if glob_match(&pattern, &segments[i..].join("/")) {
                    return true;
                }
            }
        } else if segments.iter().any(|seg| glob_match(&pattern, seg)) {
            return true;
        }
    }
    false
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut memo = HashMap::new();
    glob_rec(&p, 0, &t, 0, &mut memo)
}

fn glob_rec(
    p: &[char],
    mut pi: usize,
    t: &[char],
    mut ti: usize,
    memo: &mut HashMap<(usize, usize), bool>,
) -> bool {
    if let Some(v) = memo.get(&(pi, ti)) {
        return *v;
    }
    let result = loop {
        if pi == p.len() {
            break ti == t.len();
        }
        match p[pi] {
            '*' => {
                // Collapse consecutive stars; try every split.
                while pi < p.len() && p[pi] == '*' {
                    pi += 1;
                }
                if pi == p.len() {
                    break true;
                }
                let mut matched = false;
                for skip in ti..=t.len() {
                    if glob_rec(p, pi, t, skip, memo) {
                        matched = true;
                        break;
                    }
                }
                break matched;
            }
            '?' => {
                if ti >= t.len() {
                    break false;
                }
                pi += 1;
                ti += 1;
            }
            c => {
                if ti >= t.len() || t[ti] != c {
                    break false;
                }
                pi += 1;
                ti += 1;
            }
        }
    };
    memo.insert((pi, ti), result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclude_patterns_match_segments_and_paths() {
        let patterns = vec![
            ".thumbnails".to_string(),
            "*/cache/*".to_string(),
            "*.tmp".to_string(),
        ];
        assert!(is_excluded("DCIM/.thumbnails/123.jpg", &patterns));
        assert!(is_excluded("WhatsApp/Media/cache/file.jpg", &patterns));
        assert!(is_excluded("Documents/draft.tmp", &patterns));
        assert!(!is_excluded("DCIM/Camera/IMG_1.jpg", &patterns));
        assert!(!is_excluded("DCIM/.nomedia", &patterns));
    }

    #[test]
    fn local_index_skips_versions_and_parts() {
        let dir = std::env::temp_dir().join(format!("adb-backup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Camera")).unwrap();
        std::fs::create_dir_all(dir.join("_versi/2026-12-30")).unwrap();
        std::fs::write(dir.join("Camera/IMG.jpg"), b"12345").unwrap();
        std::fs::write(dir.join("Camera/IMG2.jpg.part"), b"12").unwrap();
        std::fs::write(dir.join("_versi/2026-12-30/IMG.jpg"), b"999").unwrap();
        let index = build_local_index(&dir);
        assert_eq!(index.get("camera/img.jpg"), Some(&5));
        assert_eq!(index.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn root_dest_subfolder_naming_preserved() {
        let root = compute_backup_root_dest("D:\\Backup_HP", true, "Galaxy S24 Ultra");
        let name = root.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("Backup_Galaxy_S24_Ultra_"), "{}", name);
        assert_eq!(
            compute_backup_root_dest("D:\\Backup_HP", false, "X"),
            PathBuf::from("D:\\Backup_HP")
        );
    }
}
