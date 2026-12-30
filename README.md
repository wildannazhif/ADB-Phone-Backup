# 📱 ADB Phone Backup — Rust Native + Liquid Glass

Aplikasi desktop Windows untuk backup file HP Android ke harddisk lewat ADB,
dengan **Smart Auto-Skip**: file yang relative path dan ukurannya sudah identik
di tujuan dilewati otomatis (termasuk file 0 byte seperti `.nomedia`), jadi
backup berikutnya hanya menyalin file baru dan yang berubah.

Sejak v2.1.0 mesin backup-nya **100% Rust native** — Python sidecar dan
PyInstaller sudah dihapus. UI-nya memakai liquid glass dengan tema
gelap/terang/ikuti sistem dan 6 warna aksen.

## 💾 Unduh & Jalankan di Windows (Siap Pakai)

Ambil dari [Releases](https://github.com/wildannazhif/ADB-Phone-Backup/releases)
atau folder `dist/`:

1. **`ADB-Phone-Backup-Setup.exe`** (disarankan) — installer resmi, sudah
   membawa `adb.exe` (platform-tools). Tidak perlu instal Python/Node.js.
2. **`ADB-Phone-Backup.exe`** — versi portable tanpa instalasi. Tidak membawa
   `adb.exe`, jadi gunakan ADB dari `C:\platform-tools` atau atur path-nya di
   Pengaturan → Biner ADB.

Syarat di HP: aktifkan **USB debugging** (Opsi Pengembang), colok kabel USB,
setujui prompt otorisasi di HP.

## ⚡ Fitur

- **Smart Auto-Skip** — pencocokan relative path + ukuran file persis;
  struktur folder tujuan lama (DCIM/Camera, Documents/Dokumen, WhatsApp
  flat/nested) terdeteksi otomatis agar backup lama tetap ter-skip.
- **Target siap pakai** — DCIM, Pictures, WhatsApp (Images/Video/Documents
  saja), Dokumen, plus folder kustom dari File Browser HP.
- **Verifikasi hash + retry** — SHA-256 file di HP dicocokkan dengan hasil
  salin di PC. File gagal (hash beda, koneksi putus) masuk antrean retry
  persisten di SQLite dan bisa di-retry saja tanpa mengulang semua. Pull
  ditulis ke file `.part` dulu dan hanya dipindah setelah utuh & terverifikasi.
- **Versioning** — file yang berubah di HP tidak menimpa versi lama begitu
  saja; versi sebelumnya diarsipkan ke `_versi/<tanggal>/…`.
- **Jeda/lanjut + pull paralel** — pause berhenti mengambil file baru (file
  berjalan diselesaikan), 1–4 worker pull bersamaan.
- **Pre-scan informatif + filter** — per kategori: file baru, berubah,
  dilewati, dikecualikan, ukuran, estimasi waktu, dan cek ruang tujuan.
  Pola exclude bisa diatur (default `.thumbnails`, `*/cache/*`, `*.tmp`).
  Hasil pre-scan dipakai ulang saat backup dimulai.
- **Liquid glass UI** — tema gelap/terang/ikuti sistem, 6 warna aksen,
  efek kaca bisa dimatikan (panel solid), intensitas blur dan transparansi
  bisa diatur. Semua tersimpan persisten.
- **Deteksi perangkat event-driven** via `adb track-devices` (tanpa polling),
  riwayat sesi + log tersimpan di SQLite lokal.

## 🏗️ Arsitektur

```
┌────────────────────────────────────────────────────────┐
│ React 19 + TypeScript + Tailwind CSS (ui/)             │
│ Dashboard · Backup · File Browser · Riwayat · Pengaturan│
└──────────────────────┬─────────────────────────────────┘
                       │ Tauri commands + events (backend://*)
┌──────────────────────┴─────────────────────────────────┐
│ Rust (src-tauri/src/)                                  │
│  adb.rs     — find/run adb, devices, browse, scan,     │
│               track-devices, WhatsApp resolver         │
│  engine.rs  — plan/pre-scan, smart-sync, worker pool,  │
│               hash verify, versioning, retry queue     │
│  db.rs      — SQLite: settings, sesi, log, file gagal  │
│  commands.rs— jembatan Tauri command                   │
└──────────────────────┬─────────────────────────────────┘
                       │ subprocess
                  adb.exe (platform-tools, dibundle)
```

`adb.exe` tetap dibundle karena itu biner resmi Android; Rust menggantikan
Python, bukan ADB.

## 📁 Struktur Direktori

```
├── ui/                      # Frontend React
│   ├── App.tsx
│   ├── components/          # Sidebar, TopBar, primitives UI
│   ├── hooks/               # useAppController (state aplikasi)
│   ├── lib/                 # wrapper Tauri invoke/events, utils
│   ├── pages/               # Dashboard, Backup, FileBrowser, History, Settings
│   ├── styles/index.css     # token tema + liquid glass
│   └── types/backend.ts     # kontrak payload frontend ↔ Rust
├── src-tauri/
│   ├── src/                 # adb.rs, engine.rs, db.rs, commands.rs, lib.rs
│   ├── tests/               # integration tests Rust
│   └── tauri.conf.json
├── scripts/prepare-bundle.ps1   # stage adb.exe ke resources bundle
└── .github/workflows/build.yml  # CI: cargo test + build installer Windows
```

## 🛠️ Pengembangan Lokal

Prasyarat: Node.js 22+, Rust stable, dan (untuk bundle) platform-tools.

```powershell
npm ci
.\scripts\prepare-bundle.ps1 -PlatformTools C:\platform-tools
npm run tauri dev
```

Tes:

```powershell
cd src-tauri
cargo test
```

Build installer Windows:

```powershell
npm run build
npx tauri build
# hasil: src-tauri/target/release/bundle/nsis/*.exe (+ msi)
# portable: src-tauri/target/release/adb-phone-backup.exe
```

## 📱 Panduan Penggunaan Singkat

1. Colok HP, setujui USB debugging.
2. Di halaman **Backup**, pilih folder sumber dan folder tujuan.
3. (Opsional) klik **Pre-Scan** untuk melihat file baru/berubah dan estimasi.
4. Klik **Mulai Backup**. Gunakan **Jeda** untuk berhenti sementara,
   **Batal** untuk menghentikan.
5. Kalau ada file gagal, panel **File Gagal** muncul — klik **Retry Semua**
   setelah koneksi stabil.
6. Versi lama file yang berubah ada di folder `_versi/` di dalam folder tujuan.

## 📄 Lisensi

MIT — lihat file lisensi di repository.
