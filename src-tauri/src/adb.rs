//! Native Rust ADB layer — port of the former Python `AdbManager`
//! (`src/adb_manager.py`) plus the directory-browsing parser from
//! `src/ipc_worker.py`. Behaviour is preserved 1:1: exact relative-path +
//! file-size Auto-Skip semantics live in `engine.rs`, this module only
//! talks to the `adb` executable.

use serde::Serialize;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
pub struct DeviceInfo {
    pub serial: String,
    pub status: String,
    pub model: String,
    pub product: String,
    pub android_version: String,
    pub battery_level: Option<i64>,
    pub storage_total: String,
    pub storage_free: String,
    pub is_ready: bool,
    pub display_name: String,
}

impl DeviceInfo {
    fn new(serial: String, status: String, model: String, product: String) -> Self {
        let is_ready = status == "device";
        let name = if model.is_empty() || model == "Unknown" {
            serial.clone()
        } else {
            model.clone()
        };
        let display_name = if is_ready {
            format!("{} ({})", name, serial)
        } else {
            format!("[{}] {} ({})", status.to_uppercase(), name, serial)
        };
        Self {
            serial,
            status,
            model,
            product,
            android_version: String::new(),
            battery_level: None,
            storage_total: String::new(),
            storage_free: String::new(),
            is_ready,
            display_name,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceStatusPayload {
    pub adb_available: bool,
    pub adb_path: Option<String>,
    pub adb_version: Option<String>,
    pub custom_adb_path: String,
    pub devices: Vec<DeviceInfo>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteEntry {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub entry_type: String,
    pub size: Option<i64>,
    pub modified: String,
    pub is_symlink: bool,
    pub link_target: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BrowseDirectoryResult {
    pub path: String,
    pub accessible: bool,
    pub error: Option<String>,
    pub entries: Vec<RemoteEntry>,
    pub total_dirs: usize,
    pub total_files: usize,
    pub total_count: usize,
    pub offset: usize,
    pub limit: usize,
    pub has_more: bool,
}

pub struct CmdOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Clone)]
pub struct Adb {
    custom_path: Arc<RwLock<String>>,
    resource_dir: Arc<RwLock<Option<PathBuf>>>,
    tracker_child: Arc<Mutex<Option<Child>>>,
}

impl Adb {
    pub fn new(custom_path: String) -> Self {
        Self {
            custom_path: Arc::new(RwLock::new(custom_path)),
            resource_dir: Arc::new(RwLock::new(None)),
            tracker_child: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_resource_dir(&self, dir: PathBuf) {
        *self.resource_dir.write().unwrap() = Some(dir);
    }

    pub fn custom_path(&self) -> String {
        self.custom_path.read().unwrap().clone()
    }

    pub fn set_custom_path(&self, path: String) {
        *self.custom_path.write().unwrap() = path;
        // Force the track-devices loop to restart against the new binary.
        self.kill_tracker();
    }

    fn exe_name() -> &'static str {
        if cfg!(windows) {
            "adb.exe"
        } else {
            "adb"
        }
    }

    /// Same search order as the Python engine: custom path, bundled
    /// platform-tools next to the executable / in Tauri resources, PATH,
    /// Android SDK location, then the usual Windows install folders.
    pub fn find_adb(&self) -> Result<PathBuf, String> {
        let custom = self.custom_path();
        if !custom.trim().is_empty() {
            let p = PathBuf::from(custom.trim());
            if p.exists() {
                return Ok(p);
            }
        }

        let exe = Self::exe_name();
        let mut candidates: Vec<PathBuf> = Vec::new();

        if let Some(res) = self.resource_dir.read().unwrap().clone() {
            candidates.push(res.join("resources").join("platform-tools").join(exe));
            candidates.push(res.join("platform-tools").join(exe));
        }
        if let Ok(current) = std::env::current_exe() {
            if let Some(dir) = current.parent() {
                candidates.push(dir.join(exe));
                candidates.push(dir.join("platform-tools").join(exe));
                if let Some(parent) = dir.parent() {
                    candidates.push(parent.join("platform-tools").join(exe));
                    candidates.push(parent.join("resources").join("platform-tools").join(exe));
                }
            }
        }
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                candidates.push(dir.join(exe));
            }
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(
                PathBuf::from(local)
                    .join("Android")
                    .join("Sdk")
                    .join("platform-tools")
                    .join(exe),
            );
        }
        for fixed in [
            "C:/platform-tools/adb.exe",
            "C:/Android/platform-tools/adb.exe",
            "C:/Program Files/Android/platform-tools/adb.exe",
        ] {
            candidates.push(PathBuf::from(fixed));
        }

        for c in candidates {
            if c.exists() {
                return Ok(c);
            }
        }
        Err("adb.exe tidak ditemukan di PATH atau folder standar.".to_string())
    }

    pub fn command(&self, args: &[&str]) -> Result<Command, String> {
        let adb = self.find_adb()?;
        let mut cmd = Command::new(adb);
        cmd.args(args);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        Ok(cmd)
    }

    /// Run adb with a hard timeout, capturing stdout/stderr as lossy UTF-8
    /// (the Python engine used `errors="replace"`).
    pub fn run(&self, args: &[&str], timeout_secs: u64) -> Result<CmdOutput, String> {
        let mut cmd = self.command(args)?;
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Gagal menjalankan adb: {}", e))?;

        let mut out_pipe = child.stdout.take();
        let mut err_pipe = child.stderr.take();
        let out_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(p) = out_pipe.as_mut() {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        });
        let err_thread = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(p) = err_pipe.as_mut() {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        });

        let deadline = Instant::now() + Duration::from_secs(timeout_secs);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(format!(
                            "Perintah adb melebihi batas waktu ({} detik): adb {}",
                            timeout_secs,
                            args.join(" ")
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => return Err(format!("Gagal menunggu adb: {}", e)),
            }
        };

        let stdout = String::from_utf8_lossy(&out_thread.join().unwrap_or_default()).to_string();
        let stderr = String::from_utf8_lossy(&err_thread.join().unwrap_or_default()).to_string();
        Ok(CmdOutput {
            code: status.code().unwrap_or(-1),
            stdout,
            stderr,
        })
    }

    pub fn version(&self) -> Option<String> {
        let res = self.run(&["version"], 5).ok()?;
        res.stdout
            .lines()
            .next()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
    }

    pub fn status_payload(&self, with_devices: bool) -> DeviceStatusPayload {
        match self.find_adb() {
            Ok(path) => DeviceStatusPayload {
                adb_available: true,
                adb_path: Some(path.to_string_lossy().to_string()),
                adb_version: self.version(),
                custom_adb_path: self.custom_path(),
                devices: if with_devices {
                    self.list_devices()
                } else {
                    Vec::new()
                },
                error: None,
            },
            Err(e) => DeviceStatusPayload {
                adb_available: false,
                adb_path: None,
                adb_version: None,
                custom_adb_path: self.custom_path(),
                devices: Vec::new(),
                error: Some(e),
            },
        }
    }

    pub fn list_devices(&self) -> Vec<DeviceInfo> {
        let res = match self.run(&["devices", "-l"], 10) {
            Ok(r) => r,
            Err(_) => return Vec::new(),
        };
        let mut devices = Vec::new();
        for line in res.stdout.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("List of devices") {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }
            let serial = parts[0].to_string();
            let status = parts.get(1).unwrap_or(&"unknown").to_string();
            let mut model = "Android Device".to_string();
            let mut product = String::new();
            for part in parts.iter().skip(2) {
                if let Some(v) = part.strip_prefix("model:") {
                    model = v.replace('_', " ");
                } else if let Some(v) = part.strip_prefix("product:") {
                    product = v.to_string();
                }
            }
            let mut dev = DeviceInfo::new(serial, status, model, product);
            if dev.is_ready {
                self.enrich(&mut dev);
            }
            devices.push(dev);
        }
        devices
    }

    fn enrich(&self, dev: &mut DeviceInfo) {
        if let Ok(res) = self.run(
            &[
                "-s",
                &dev.serial,
                "shell",
                "getprop",
                "ro.build.version.release",
            ],
            5,
        ) {
            let v = res.stdout.trim();
            if res.code == 0 && !v.is_empty() {
                dev.android_version = format!("Android {}", v);
            }
        }
        if let Ok(res) = self.run(
            &[
                "-s",
                &dev.serial,
                "shell",
                "df -h /sdcard 2>/dev/null || df -h /storage/emulated/0",
            ],
            5,
        ) {
            if res.code == 0 {
                if let Some(last) = res.stdout.trim().lines().last() {
                    let cols: Vec<&str> = last.split_whitespace().collect();
                    if cols.len() >= 4 {
                        dev.storage_total = cols[1].to_string();
                        dev.storage_free = cols[3].to_string();
                    }
                }
            }
        }
        if let Ok(res) = self.run(&["-s", &dev.serial, "shell", "dumpsys battery"], 5) {
            if res.code == 0 {
                for line in res.stdout.lines() {
                    let line = line.trim();
                    if let Some(v) = line.strip_prefix("level:") {
                        dev.battery_level = v.trim().parse::<i64>().ok();
                        break;
                    }
                }
            }
        }
    }

    /// WhatsApp media folders worth backing up (Images / Video / Documents
    /// only — audio, voice notes and stickers are skipped, as before).
    pub fn resolve_whatsapp_targets(&self, serial: &str) -> Vec<(String, String)> {
        let base_candidates = [
            "/sdcard/Android/media/com.whatsapp/WhatsApp/Media",
            "/sdcard/WhatsApp/Media",
            "/sdcard/Android/media/com.whatsapp.w4b/WhatsApp Business/Media",
            "/sdcard/WhatsApp Business/Media",
        ];
        let subfolders = [
            ("WhatsApp Images", "WhatsApp Images"),
            ("WhatsApp Video", "WhatsApp Video"),
            ("WhatsApp Documents", "WhatsApp Documents"),
            ("WhatsApp Document", "WhatsApp Documents"),
        ];

        let mut found: Vec<(String, String)> = Vec::new();
        for base in base_candidates {
            if !self.remote_dir_exists(serial, base) {
                continue;
            }
            for (sub_name, local_sub) in subfolders {
                let remote_sub = format!("{}/{}", base, sub_name);
                if self.remote_dir_exists(serial, &remote_sub)
                    && !found.iter().any(|(_, l)| l == local_sub)
                {
                    found.push((remote_sub, local_sub.to_string()));
                }
            }
            if !found.is_empty() {
                break;
            }
        }
        if found.is_empty() {
            let base = "/sdcard/Android/media/com.whatsapp/WhatsApp/Media";
            found = vec![
                (
                    format!("{}/WhatsApp Images", base),
                    "WhatsApp Images".into(),
                ),
                (format!("{}/WhatsApp Video", base), "WhatsApp Video".into()),
                (
                    format!("{}/WhatsApp Documents", base),
                    "WhatsApp Documents".into(),
                ),
            ];
        }
        found
    }

    fn remote_dir_exists(&self, serial: &str, path: &str) -> bool {
        let script = format!("[ -d {} ] && echo FOUND", shell_quote(path));
        match self.run(&["-s", serial, "shell", &script], 5) {
            Ok(res) => res.stdout.contains("FOUND"),
            Err(_) => false,
        }
    }

    /// Recursive remote scan. Primary: `find -printf` (fast, handles tens of
    /// thousands of files). Fallbacks: `find -exec stat`, then bare `find`
    /// with unknown sizes (0). Returns (relative_path, size_bytes).
    pub fn scan_remote_files(&self, serial: &str, remote_dir: &str) -> Vec<(String, i64)> {
        let clean = remote_dir.trim_end_matches('/');
        let quoted = shell_quote(clean);

        let printf_cmd = format!("find {} -type f -printf '%s %p\\n' 2>/dev/null", quoted);
        if let Ok(res) = self.run(&["-s", serial, "shell", &printf_cmd], 120) {
            if res.code == 0 && !res.stdout.trim().is_empty() {
                let files = parse_sized_listing(&res.stdout, clean);
                if !files.is_empty() {
                    return files;
                }
            }
        }

        let stat_cmd = format!(
            "find {} -type f -exec stat -c '%s %n' {{}} + 2>/dev/null",
            quoted
        );
        if let Ok(res) = self.run(&["-s", serial, "shell", &stat_cmd], 90) {
            if res.code == 0 && !res.stdout.trim().is_empty() {
                let files = parse_sized_listing(&res.stdout, clean);
                if !files.is_empty() {
                    return files;
                }
            }
        }

        let bare_cmd = format!("find {} -type f 2>/dev/null", quoted);
        let mut files = Vec::new();
        if let Ok(res) = self.run(&["-s", serial, "shell", &bare_cmd], 90) {
            if res.code == 0 {
                for line in res.stdout.lines() {
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    files.push((relative_to(line, clean), 0));
                }
            }
        }
        files
    }

    /// SHA-256 of a remote file, computed on the phone (toybox sha256sum).
    pub fn remote_sha256(&self, serial: &str, remote_path: &str) -> Option<String> {
        let script = format!("sha256sum {}", shell_quote(remote_path));
        let res = self.run(&["-s", serial, "shell", &script], 120).ok()?;
        if res.code != 0 {
            return None;
        }
        let hash = res.stdout.split_whitespace().next()?.to_lowercase();
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            Some(hash)
        } else {
            None
        }
    }

    pub fn browse_directory(
        &self,
        serial: &str,
        path: &str,
        offset: usize,
        limit: usize,
        query: &str,
    ) -> BrowseDirectoryResult {
        let mut clean = if path.trim().is_empty() {
            "/sdcard".to_string()
        } else {
            path.trim().to_string()
        };
        if clean != "/" {
            clean = clean.trim_end_matches('/').to_string();
            if clean.is_empty() {
                clean = "/".to_string();
            }
        }
        let target = if clean == "/" {
            "/".to_string()
        } else {
            format!("{}/", clean)
        };
        let script = format!("ls -lpa {} 2>&1", shell_quote(&target));

        let empty = |error: String| BrowseDirectoryResult {
            path: clean.clone(),
            accessible: false,
            error: Some(error),
            entries: Vec::new(),
            total_dirs: 0,
            total_files: 0,
            total_count: 0,
            offset,
            limit,
            has_more: false,
        };

        let res = match self.run(&["-s", serial, "shell", &script], 15) {
            Ok(r) => r,
            Err(e) => return empty(e),
        };
        let combined = format!("{}\n{}", res.stdout, res.stderr).trim().to_string();
        let (mut dirs, mut files, matched_long) = parse_ls_long(&res.stdout);

        if !matched_long {
            let lowered = combined.to_lowercase();
            let denied = [
                "permission denied",
                "no such file",
                "not a directory",
                "cannot access",
                "opendir failed",
            ]
            .iter()
            .any(|needle| lowered.contains(needle));
            if denied {
                return empty(
                    combined
                        .lines()
                        .next()
                        .unwrap_or("Direktori tidak dapat diakses.")
                        .to_string(),
                );
            }
            // Fallback: plain `ls -1pa` names only.
            let (fb_dirs, fb_files) = self.list_remote_names(serial, &clean);
            if res.code != 0 && fb_dirs.is_empty() && fb_files.is_empty() {
                return empty(
                    combined
                        .lines()
                        .next()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("Gagal membuka direktori (exit {})", res.code)),
                );
            }
            dirs = fb_dirs
                .into_iter()
                .map(|name| RawEntry {
                    name,
                    entry_type: "dir".into(),
                    size: Some(0),
                    modified: String::new(),
                    is_symlink: false,
                    link_target: None,
                })
                .collect();
            files = fb_files
                .into_iter()
                .map(|name| RawEntry {
                    name,
                    entry_type: "file".into(),
                    size: None,
                    modified: String::new(),
                    is_symlink: false,
                    link_target: None,
                })
                .collect();
        }

        let q = query.trim().to_lowercase();
        if !q.is_empty() {
            dirs.retain(|d| d.name.to_lowercase().contains(&q));
            files.retain(|f| f.name.to_lowercase().contains(&q));
        }

        let total_dirs = dirs.len();
        let total_files = files.len();
        let all: Vec<RemoteEntry> = dirs
            .into_iter()
            .chain(files.into_iter())
            .map(|item| {
                let child = if clean == "/" {
                    format!("/{}", item.name)
                } else {
                    format!("{}/{}", clean, item.name)
                };
                RemoteEntry {
                    name: item.name,
                    path: child,
                    entry_type: item.entry_type,
                    size: item.size,
                    modified: item.modified,
                    is_symlink: item.is_symlink,
                    link_target: item.link_target,
                }
            })
            .collect();

        let safe_limit = limit.clamp(1, 1000);
        let total_count = all.len();
        let entries: Vec<RemoteEntry> = all.into_iter().skip(offset).take(safe_limit).collect();
        BrowseDirectoryResult {
            path: clean,
            accessible: true,
            error: None,
            has_more: offset + safe_limit < total_count,
            entries,
            total_dirs,
            total_files,
            total_count,
            offset,
            limit: safe_limit,
        }
    }

    fn list_remote_names(&self, serial: &str, remote_path: &str) -> (Vec<String>, Vec<String>) {
        let clean = remote_path.trim_end_matches('/');
        let clean = if clean.is_empty() { "/" } else { clean };
        let script = format!("ls -1pa {}", shell_quote(clean));
        let res = match self.run(&["-s", serial, "shell", &script], 15) {
            Ok(r) if r.code == 0 => r,
            _ => return (Vec::new(), Vec::new()),
        };
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for line in res.stdout.lines() {
            let line = line.trim();
            if line.is_empty() || matches!(line, "." | ".." | "./" | "../") {
                continue;
            }
            if let Some(name) = line.strip_suffix('/') {
                dirs.push(name.to_string());
            } else {
                files.push(line.to_string());
            }
        }
        dirs.sort_by_key(|a| a.to_lowercase());
        files.sort_by_key(|a| a.to_lowercase());
        (dirs, files)
    }

    // ---- track-devices ----

    pub fn kill_tracker(&self) {
        if let Some(mut child) = self.tracker_child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Event-driven device tracking, same protocol as the Python worker:
    /// `adb track-devices` frames are a 4-char hex length + payload; every
    /// frame triggers a fresh device list, emitted only when it changed.
    pub fn spawn_tracker<F>(&self, on_change: F)
    where
        F: Fn(DeviceStatusPayload) + Send + 'static,
    {
        let adb = self.clone();
        std::thread::spawn(move || {
            let mut last_snapshot = String::new();
            loop {
                let adb_path = match adb.find_adb() {
                    Ok(p) => p,
                    Err(e) => {
                        let payload = DeviceStatusPayload {
                            adb_available: false,
                            adb_path: None,
                            adb_version: None,
                            custom_adb_path: adb.custom_path(),
                            devices: Vec::new(),
                            error: Some(e),
                        };
                        let snap = serde_json::to_string(&payload).unwrap_or_default();
                        if snap != last_snapshot {
                            last_snapshot = snap;
                            on_change(payload);
                        }
                        std::thread::sleep(Duration::from_secs(5));
                        continue;
                    }
                };

                let mut cmd = Command::new(&adb_path);
                cmd.arg("track-devices")
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null());
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                    cmd.creation_flags(CREATE_NO_WINDOW);
                }
                let mut child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(_) => {
                        std::thread::sleep(Duration::from_secs(3));
                        continue;
                    }
                };
                let mut stdout = child.stdout.take();
                *adb.tracker_child.lock().unwrap() = Some(child);

                if let Some(out) = stdout.as_mut() {
                    loop {
                        let mut len_buf = [0u8; 4];
                        if out.read_exact(&mut len_buf).is_err() {
                            break;
                        }
                        let len_str = String::from_utf8_lossy(&len_buf);
                        let payload_len = match usize::from_str_radix(len_str.trim(), 16) {
                            Ok(n) => n,
                            Err(_) => break,
                        };
                        if payload_len > 0 {
                            let mut buf = vec![0u8; payload_len];
                            if out.read_exact(&mut buf).is_err() {
                                break;
                            }
                        }
                        let payload = adb.status_payload(true);
                        let snap = serde_json::to_string(&payload).unwrap_or_default();
                        if snap != last_snapshot {
                            last_snapshot = snap;
                            on_change(payload);
                        }
                    }
                }
                adb.kill_tracker();
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    }
}

/// POSIX shell single-quote escaping (equivalent of Python `shlex.quote`).
pub fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "@%_+=:,./-".contains(c))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

fn relative_to(full: &str, clean_dir: &str) -> String {
    let prefix = format!("{}/", clean_dir);
    if let Some(rel) = full.strip_prefix(&prefix) {
        rel.to_string()
    } else if let Some(rel) = full.strip_prefix(clean_dir) {
        rel.trim_start_matches('/').to_string()
    } else {
        full.rsplit('/').next().unwrap_or(full).to_string()
    }
}

fn parse_sized_listing(stdout: &str, clean_dir: &str) -> Vec<(String, i64)> {
    let mut files = Vec::new();
    for line in stdout.lines() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() {
            continue;
        }
        if let Some((size_str, full)) = line.split_once(' ') {
            if let Ok(size) = size_str.trim().parse::<i64>() {
                files.push((relative_to(full, clean_dir), size));
            }
        }
    }
    files
}

struct RawEntry {
    name: String,
    entry_type: String,
    size: Option<i64>,
    modified: String,
    is_symlink: bool,
    link_target: Option<String>,
}

/// Manual equivalent of the Python `_LS_LONG_RE` parser for `ls -lpa`.
fn parse_ls_long(stdout: &str) -> (Vec<RawEntry>, Vec<RawEntry>, bool) {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let mut matched = false;

    for raw_line in stdout.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with("total ") {
            continue;
        }
        let Some(entry) = parse_ls_line(line) else {
            continue;
        };
        matched = true;
        if entry.entry_type == "dir" {
            dirs.push(entry);
        } else {
            files.push(entry);
        }
    }
    dirs.sort_by_key(|a| a.name.to_lowercase());
    files.sort_by_key(|a| a.name.to_lowercase());
    (dirs, files, matched)
}

fn parse_ls_line(line: &str) -> Option<RawEntry> {
    // mode links owner group size date time name...
    // date is either "YYYY-MM-DD HH:MM[:SS]" or "Mon DD HH:MM|YYYY".
    let mut split = line.splitn(2, char::is_whitespace);
    let mode = split.next()?;
    let mode_char = mode.chars().next()?;
    if !"dlcbps-".contains(mode_char) || mode.len() < 10 {
        return None;
    }
    let rest = split.next()?.trim_start();

    // Skip links, owner, group.
    let mut fields = rest.split_whitespace();
    let _links = fields.next()?;
    let _owner = fields.next()?;
    let _group = fields.next()?;
    let size_token = fields.next()?;

    // Size may be "major, minor" for device files.
    let (size_str, after_size) = if size_token.ends_with(',') {
        let minor = fields.next()?;
        (
            format!("{}{}", size_token, minor),
            rest_after_tokens(rest, 5)?,
        )
    } else {
        (size_token.to_string(), rest_after_tokens(rest, 4)?)
    };

    // Date + time, then the name is whatever remains.
    let mut date_fields = after_size.split_whitespace();
    let d1 = date_fields.next()?;
    let d2 = date_fields.next()?;
    let (modified, name_start_tokens) = if d1.len() == 10 && d1.as_bytes().get(4) == Some(&b'-') {
        (format!("{} {}", d1, d2), 2)
    } else {
        let d3 = date_fields.next()?;
        (format!("{} {} {}", d1, d2, d3), 3)
    };
    let raw_name = rest_after_tokens(after_size, name_start_tokens)?.trim_end();

    let is_symlink = mode_char == 'l';
    let (mut name, link_target) = if is_symlink {
        match raw_name.split_once(" -> ") {
            Some((n, t)) => (n.to_string(), Some(t.to_string())),
            None => (raw_name.to_string(), None),
        }
    } else {
        (raw_name.to_string(), None)
    };
    let is_dir = mode_char == 'd' || name.ends_with('/');
    if name.ends_with('/') {
        name.pop();
    }
    if name.is_empty() || name == "." || name == ".." {
        return None;
    }
    let size = if is_dir {
        Some(0)
    } else {
        Some(size_str.replace(',', "").parse::<i64>().unwrap_or(0))
    };
    Some(RawEntry {
        name,
        entry_type: if is_dir {
            "dir".into()
        } else if is_symlink {
            "symlink".into()
        } else {
            "file".into()
        },
        size,
        modified,
        is_symlink,
        link_target,
    })
}

/// Remainder of `s` after skipping `n` whitespace-separated tokens.
fn rest_after_tokens(s: &str, n: usize) -> Option<&str> {
    let mut rest = s;
    for _ in 0..n {
        rest = rest.trim_start();
        let idx = rest.find(char::is_whitespace)?;
        rest = &rest[idx..];
    }
    Some(rest.trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_quote_escapes() {
        assert_eq!(shell_quote("/sdcard/DCIM"), "/sdcard/DCIM");
        assert_eq!(
            shell_quote("/sdcard/WhatsApp Images"),
            "'/sdcard/WhatsApp Images'"
        );
        assert_eq!(shell_quote("a'b"), "'a'\"'\"'b'");
    }

    #[test]
    fn parse_sized_listing_keeps_spaces_and_nomedia() {
        let out = "1234 /sdcard/DCIM/Camera/IMG 1.jpg\n0 /sdcard/DCIM/.nomedia\n";
        let files = parse_sized_listing(out, "/sdcard/DCIM");
        assert_eq!(
            files,
            vec![
                ("Camera/IMG 1.jpg".to_string(), 1234),
                (".nomedia".to_string(), 0)
            ]
        );
    }

    #[test]
    fn parse_ls_long_dirs_files_symlinks() {
        let out = "\
total 24
drwxrwx--- 2 u0_a1 media_rw 4096 2026-12-01 10:00 Camera/
-rw-rw---- 1 u0_a1 media_rw 12345 2026-12-02 11:30 IMG 1.jpg
lrwxrwxrwx 1 root root 21 2026-12-02 11:31 link -> /sdcard/DCIM
";
        let (dirs, files, matched) = parse_ls_long(out);
        assert!(matched);
        assert_eq!(dirs.len(), 1);
        assert_eq!(dirs[0].name, "Camera");
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].name, "IMG 1.jpg");
        assert_eq!(files[0].size, Some(12345));
        assert_eq!(files[1].entry_type, "symlink");
        assert_eq!(files[1].link_target.as_deref(), Some("/sdcard/DCIM"));
    }
}
