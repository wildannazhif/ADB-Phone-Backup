import { useEffect, useRef, useState } from "react";
import {
  Camera,
  Check,
  FileText,
  FolderOpen,
  Image as ImageIcon,
  MessageCircle,
  Pause,
  Play,
  ScanSearch,
  Square,
  Trash2,
  X,
} from "lucide-react";
import { Alert } from "@/components/ui/alert";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Progress } from "@/components/ui/progress";
import { Switch } from "@/components/ui/switch";
import type { AppController } from "@/hooks/useAppController";
import { cn, formatBytes, formatCount, formatDuration, formatEta, formatSpeed } from "@/lib/utils";

const TARGET_CARDS = [
  { key: "dcim", label: "DCIM", desc: "Foto & video kamera · /sdcard/DCIM", icon: Camera },
  { key: "pictures", label: "Pictures", desc: "Screenshot & galeri · /sdcard/Pictures", icon: ImageIcon },
  { key: "whatsapp", label: "WhatsApp", desc: "Gambar, video & dokumen saja", icon: MessageCircle },
  { key: "documents", label: "Dokumen", desc: "PDF & file kantor · /sdcard/Documents", icon: FileText },
] as const;

function OptionRow({
  title,
  desc,
  checked,
  onChange,
  disabled,
}: {
  title: string;
  desc: string;
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <div className="flex items-center gap-3.5 border-b border-[var(--border-subtle)] px-0.5 py-3 last:border-b-0">
      <div className="min-w-0 flex-1">
        <div className="text-[13.5px] font-semibold">{title}</div>
        <div className="text-xs text-[var(--text-secondary)]">{desc}</div>
      </div>
      <Switch checked={checked} onCheckedChange={onChange} disabled={disabled} aria-label={title} />
    </div>
  );
}

export function BackupPage({ ctrl }: { ctrl: AppController }) {
  const {
    selectedDevice,
    destDir,
    setDestDir,
    destInfo,
    chooseDestDirectory,
    openDestFolder,
    targets,
    setTargets,
    autoSubfolder,
    setAutoSubfolder,
    preserveTimestamps,
    setPreserveTimestamps,
    smartAutoSkip,
    setSmartAutoSkip,
    settings,
    saveSettings,
    isBackingUp,
    isCancelling,
    isPaused,
    togglePause,
    backupProgress,
    backupCompleted,
    backupError,
    setBackupError,
    logs,
    clearLiveLogs,
    prescan,
    runPrescan,
    startBackup,
    cancelBackup,
    failedFiles,
    retryFailedFiles,
    clearFailedFiles,
    setActivePage,
  } = ctrl;

  const [newPattern, setNewPattern] = useState("");
  const [autoScroll, setAutoScroll] = useState(true);
  const logRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (autoScroll && logRef.current) {
      logRef.current.scrollTop = logRef.current.scrollHeight;
    }
  }, [logs, autoScroll]);

  const ready = !!selectedDevice?.is_ready;
  const canRun = ready && destDir.trim().length > 0 && !isBackingUp;
  const percent = backupProgress?.overall_percent ?? (backupCompleted ? 100 : 0);
  const prescanResult = prescan.result;

  const patchSettings = (patch: Partial<typeof settings>) =>
    void saveSettings({ ...settings, ...patch });

  const addPattern = () => {
    const clean = newPattern.trim();
    if (!clean || settings.exclude_patterns.includes(clean)) return;
    patchSettings({ exclude_patterns: [...settings.exclude_patterns, clean] });
    setNewPattern("");
  };

  return (
    <div className="grid items-start gap-3.5 lg:grid-cols-[1.55fr_1fr]">
      {/* Kolom kiri: konfigurasi */}
      <div className="flex min-w-0 flex-col gap-3.5">
        <section className="glass p-5">
          <div className="mb-3.5 flex items-center justify-between">
            <h3 className="text-[14.5px] font-bold">Folder sumber di HP</h3>
            <button
              onClick={() => setActivePage("browser")}
              className="cursor-pointer text-[12.5px] font-semibold text-[var(--accent)]"
            >
              Jelajahi HP…
            </button>
          </div>
          <div className="grid grid-cols-2 gap-[11px]">
            {TARGET_CARDS.map(({ key, label, desc, icon: Icon }) => {
              const on = targets[key];
              return (
                <button
                  key={key}
                  onClick={() => setTargets((t) => ({ ...t, [key]: !t[key] }))}
                  className={cn(
                    "relative cursor-pointer rounded-2xl border p-[15px] text-left transition-all hover:-translate-y-px",
                    on
                      ? "border-[color-mix(in_srgb,var(--accent)_65%,transparent)] bg-[linear-gradient(140deg,color-mix(in_srgb,var(--accent)_18%,transparent),color-mix(in_srgb,var(--accent-2)_10%,transparent))] shadow-[inset_0_1px_0_var(--specular)]"
                      : "border-[var(--border-subtle)] bg-[var(--bg-elevated)]"
                  )}
                >
                  <span
                    className={cn(
                      "accent-gradient absolute right-3 top-3 grid h-5 w-5 place-items-center rounded-full text-white transition-all",
                      on ? "scale-100 opacity-100" : "scale-50 opacity-0"
                    )}
                  >
                    <Check className="h-3 w-3" strokeWidth={3} />
                  </span>
                  <span className="mb-2.5 grid h-[35px] w-[35px] place-items-center rounded-[11px] border border-[var(--border-subtle)] bg-[var(--glass-strong)] text-[var(--accent)]">
                    <Icon className="h-[18px] w-[18px]" />
                  </span>
                  <span className="block text-[13.5px] font-bold">{label}</span>
                  <span className="block text-[11.5px] text-[var(--text-secondary)]">{desc}</span>
                </button>
              );
            })}
          </div>

          {targets.custom_paths.length > 0 && (
            <div className="mt-3 flex flex-wrap gap-2">
              {targets.custom_paths.map((p) => (
                <span
                  key={p}
                  className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 font-mono text-[11px] text-[var(--text-secondary)]"
                >
                  {p}
                  <button
                    aria-label={`Hapus ${p}`}
                    className="cursor-pointer hover:text-[var(--bad)]"
                    onClick={() =>
                      setTargets((t) => ({
                        ...t,
                        custom_paths: t.custom_paths.filter((x) => x !== p),
                        custom_enabled: t.custom_paths.length > 1,
                      }))
                    }
                  >
                    <X className="h-3 w-3" />
                  </button>
                </span>
              ))}
            </div>
          )}

          <div className="mt-4 flex flex-wrap items-center gap-2">
            <span className="text-xs font-semibold">Kecualikan:</span>
            {settings.exclude_patterns.map((pattern) => (
              <span
                key={pattern}
                className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2.5 py-1 font-mono text-[11px] text-[var(--text-secondary)]"
              >
                {pattern}
                <button
                  aria-label={`Hapus pola ${pattern}`}
                  className="cursor-pointer hover:text-[var(--bad)]"
                  onClick={() =>
                    patchSettings({
                      exclude_patterns: settings.exclude_patterns.filter((x) => x !== pattern),
                    })
                  }
                >
                  <X className="h-3 w-3" />
                </button>
              </span>
            ))}
            <span className="inline-flex items-center gap-1.5">
              <Input
                value={newPattern}
                onChange={(e) => setNewPattern(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && addPattern()}
                placeholder="pola, mis. *.log"
                className="h-7 w-36 rounded-full px-3 font-mono text-[11px]"
              />
              <button
                onClick={addPattern}
                className="cursor-pointer text-[12px] font-semibold text-[var(--accent)]"
              >
                + Tambah
              </button>
            </span>
          </div>
        </section>

        <section className="glass p-5">
          <h3 className="mb-3 text-[14.5px] font-bold">Folder tujuan</h3>
          <div className="flex gap-2">
            <Input
              value={destDir}
              onChange={(e) => setDestDir(e.target.value)}
              placeholder="Contoh: D:\Backup_HP"
              className="h-11 flex-1 font-mono text-[12.5px]"
            />
            <Button variant="ghost" className="h-11" onClick={() => void chooseDestDirectory()}>
              <FolderOpen /> Pilih Folder
            </Button>
            <Button
              variant="ghost"
              className="h-11 px-3"
              title="Buka di Explorer"
              disabled={!destDir.trim()}
              onClick={() => void openDestFolder()}
            >
              <FolderOpen />
            </Button>
          </div>
          {destInfo?.valid && destInfo.total_bytes ? (
            <>
              <Progress
                className="mt-4"
                value={destInfo.used_percent ?? 0}
              />
              <p className="mt-2 text-xs text-[var(--text-secondary)]">
                Ruang bebas{" "}
                <b className="text-[var(--text-primary)]">{formatBytes(destInfo.free_bytes)}</b> dari{" "}
                {formatBytes(destInfo.total_bytes)}
                {prescanResult && !prescanResult.error
                  ? prescanResult.enough_space
                    ? ` — cukup untuk ${formatBytes(prescanResult.total_new_bytes)} file baru.`
                    : ` — TIDAK cukup untuk ${formatBytes(prescanResult.total_new_bytes)} file baru!`
                  : "."}
              </p>
            </>
          ) : (
            <p className="mt-2.5 text-xs text-[var(--text-secondary)]">
              {destInfo?.error || "Pilih folder harddisk tujuan untuk memeriksa ruang tersedia."}
            </p>
          )}
        </section>

        <section className="glass p-5">
          <h3 className="text-[14.5px] font-bold">Opsi</h3>
          <OptionRow
            title="Smart Auto-Skip"
            desc="Lewati file yang path & ukurannya identik, termasuk .nomedia"
            checked={smartAutoSkip}
            onChange={setSmartAutoSkip}
            disabled={isBackingUp}
          />
          <OptionRow
            title="Pertahankan tanggal asli foto"
            desc="Memakai adb pull -a agar timestamp tidak berubah"
            checked={preserveTimestamps}
            onChange={setPreserveTimestamps}
            disabled={isBackingUp}
          />
          <OptionRow
            title="Subfolder per tanggal"
            desc="Nonaktif agar file lama otomatis terdeteksi dan dilewati"
            checked={autoSubfolder}
            onChange={setAutoSubfolder}
            disabled={isBackingUp}
          />
          <OptionRow
            title="Verifikasi hash setelah salin"
            desc="Cocokkan SHA-256 file di HP dan harddisk; yang tidak cocok masuk daftar gagal untuk di-retry"
            checked={settings.verify_hash}
            onChange={(v) => patchSettings({ verify_hash: v })}
            disabled={isBackingUp}
          />
          <OptionRow
            title="Simpan versi lama file berubah"
            desc="Versi sebelumnya dipindah ke folder _versi/ bertanggal, tidak ditimpa hilang"
            checked={settings.versioning}
            onChange={(v) => patchSettings({ versioning: v })}
            disabled={isBackingUp}
          />
          <div className="flex items-center gap-3.5 px-0.5 py-3">
            <div className="min-w-0 flex-1">
              <div className="text-[13.5px] font-semibold">Pull paralel</div>
              <div className="text-xs text-[var(--text-secondary)]">
                Jumlah file disalin bersamaan. 2–3 biasanya tercepat di USB
              </div>
            </div>
            <div className="flex gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-[3px]">
              {[1, 2, 3, 4].map((n) => (
                <button
                  key={n}
                  disabled={isBackingUp}
                  onClick={() => patchSettings({ parallel_workers: n })}
                  className={cn(
                    "h-7 w-9 cursor-pointer rounded-full text-xs transition-all disabled:opacity-45",
                    settings.parallel_workers === n
                      ? "bg-[var(--glass-strong)] font-bold shadow-[inset_0_1px_0_var(--specular)]"
                      : "text-[var(--text-secondary)]"
                  )}
                >
                  {n}
                </button>
              ))}
            </div>
          </div>
        </section>
      </div>

      {/* Kolom kanan: sticky progres */}
      <div className="sticky top-0 flex min-w-0 flex-col gap-3.5">
        {(prescan.running || prescanResult) && (
          <section className="glass p-5">
            <div className="mb-1 flex items-center justify-between">
              <h3 className="text-[14.5px] font-bold">Hasil pre-scan</h3>
              <Badge>{prescan.running ? "memindai…" : "baru saja"}</Badge>
            </div>
            {prescan.running ? (
              <p className="py-2 text-[13px] text-[var(--text-secondary)]">
                Memindai {prescan.progressLabel}
                {prescan.progressTotal > 0
                  ? ` (${prescan.progressIndex}/${prescan.progressTotal})`
                  : ""}
                …
              </p>
            ) : prescanResult?.error ? (
              <p className="py-2 text-[13px] text-[var(--bad)]">{prescanResult.error}</p>
            ) : (
              prescanResult && (
                <>
                  {prescanResult.targets.map((t) => (
                    <div
                      key={t.label}
                      className="flex items-center gap-2.5 border-b border-[var(--border-subtle)] px-0.5 py-2 text-[12.5px] last:border-b-0"
                    >
                      <b>{t.label}</b>
                      <span className="ml-auto text-right text-[var(--text-secondary)]">
                        <b className="text-[var(--text-primary)]">
                          {formatCount(t.new_files)} file baru
                        </b>{" "}
                        · {formatBytes(t.new_bytes)}
                        {t.changed_files > 0 ? ` · ${t.changed_files} berubah` : ""}
                        {t.excluded_files > 0 ? ` · ${t.excluded_files} dikecualikan` : ""}
                      </span>
                    </div>
                  ))}
                  <div className="flex items-center gap-2.5 px-0.5 py-2 text-[12.5px]">
                    <b>Total</b>
                    <span className="ml-auto text-right text-[var(--text-secondary)]">
                      <b className="text-[var(--text-primary)]">
                        {formatCount(prescanResult.total_new)} file ·{" "}
                        {formatBytes(prescanResult.total_new_bytes)}
                      </b>
                      <br />
                      {formatCount(prescanResult.total_already_on_disk)} dilewati
                      {prescanResult.eta_seconds != null
                        ? ` · estimasi ${formatEta(prescanResult.eta_seconds)}`
                        : ""}
                    </span>
                  </div>
                  <p
                    className={cn(
                      "mt-1.5 text-xs",
                      prescanResult.enough_space
                        ? "text-[var(--text-secondary)]"
                        : "font-semibold text-[var(--bad)]"
                    )}
                  >
                    {prescanResult.enough_space
                      ? `Ruang tujuan cukup: butuh ${formatBytes(prescanResult.total_new_bytes)}, bebas ${formatBytes(prescanResult.free_bytes)}.`
                      : `Ruang tujuan TIDAK cukup: butuh ${formatBytes(prescanResult.total_new_bytes)}, bebas ${formatBytes(prescanResult.free_bytes)}.`}
                  </p>
                </>
              )
            )}
          </section>
        )}

        <section className="glass p-5">
          <div className="mb-1 flex items-center justify-between">
            <h3 className="text-[14.5px] font-bold">Progres transfer</h3>
            <Badge variant={isPaused ? "warning" : isBackingUp ? "default" : "secondary"}>
              {isPaused
                ? "Dijeda"
                : isBackingUp
                  ? backupProgress?.phase === "scanning"
                    ? "Memindai…"
                    : "Menyalin…"
                  : backupCompleted
                    ? backupCompleted.status === "completed"
                      ? "Selesai"
                      : backupCompleted.status
                    : "Siap"}
            </Badge>
          </div>
          <div className="text-[38px] font-extrabold leading-none tracking-[-0.03em]">
            {Math.floor(percent)}
            <small className="text-[17px] text-[var(--text-secondary)]">%</small>
          </div>
          <Progress className="mt-3 h-[9px]" value={percent} />
          <p className="mt-2.5 truncate font-mono text-[11.5px] text-[var(--text-secondary)]" title={backupProgress?.current_file_rel}>
            {backupProgress?.current_file_rel ||
              (backupCompleted
                ? `${formatCount(backupCompleted.files_transferred)} disalin, ${formatCount(backupCompleted.files_skipped)} dilewati, ${backupCompleted.files_failed} gagal.`
                : ready
                  ? "Menunggu dimulai…"
                  : "Hubungkan HP yang terotorisasi untuk memulai.")}
          </p>

          <div className="mt-4 grid grid-cols-2 gap-2.5">
            {[
              ["Disalin baru", formatCount(backupProgress?.files_completed ?? backupCompleted?.files_transferred ?? 0)],
              ["Dilewati", formatCount(backupProgress?.files_skipped ?? backupCompleted?.files_skipped ?? 0)],
              ["Gagal", formatCount(backupProgress?.files_failed ?? backupCompleted?.files_failed ?? 0)],
              ["Kecepatan", formatSpeed(backupProgress?.speed_bps)],
              ["Estimasi sisa", formatEta(backupProgress?.eta_seconds)],
              ["Waktu berjalan", formatDuration(backupProgress?.elapsed_seconds ?? backupCompleted?.duration_seconds ?? 0)],
            ].map(([label, value]) => (
              <div key={label} className="inner-panel px-3.5 py-3">
                <span className="block text-[11px] text-[var(--text-secondary)]">{label}</span>
                <b className="mt-0.5 block text-base">{value}</b>
              </div>
            ))}
          </div>

          {backupError && (
            <Alert variant="destructive" className="mt-4 justify-between">
              <span className="text-xs">{backupError}</span>
              <button
                className="cursor-pointer text-xs font-semibold"
                onClick={() => setBackupError(null)}
              >
                Tutup
              </button>
            </Alert>
          )}

          <div className="mt-4 flex gap-2">
            {!isBackingUp ? (
              <>
                <Button className="flex-1" size="lg" disabled={!canRun} onClick={() => void startBackup()}>
                  <Play className="fill-current" /> Mulai Backup
                </Button>
                <Button variant="ghost" size="lg" disabled={!canRun || prescan.running} onClick={() => void runPrescan()}>
                  <ScanSearch /> Pre-Scan
                </Button>
              </>
            ) : (
              <>
                <Button variant="ghost" size="lg" className="flex-1" onClick={() => void togglePause()}>
                  {isPaused ? <Play className="fill-current" /> : <Pause />}
                  {isPaused ? "Lanjut" : "Jeda"}
                </Button>
                <Button
                  variant="destructive"
                  size="lg"
                  disabled={isCancelling}
                  onClick={() => void cancelBackup()}
                >
                  <Square /> {isCancelling ? "Membatalkan…" : "Batal"}
                </Button>
              </>
            )}
          </div>
          {!ready && (
            <p className="mt-2.5 text-center text-xs font-medium text-[var(--warn)]">
              Hubungkan ponsel Android yang terotorisasi untuk memulai backup.
            </p>
          )}
        </section>

        <section className="glass p-5">
          <div className="mb-2 flex items-center justify-between">
            <h3 className="text-[14.5px] font-bold">
              Log aktivitas{" "}
              <span className="text-xs font-medium text-[var(--text-muted)]">({logs.length} baris)</span>
            </h3>
            <div className="flex items-center gap-3">
              <label className="flex cursor-pointer items-center gap-1.5 text-xs text-[var(--text-secondary)]">
                <input
                  type="checkbox"
                  checked={autoScroll}
                  onChange={(e) => setAutoScroll(e.target.checked)}
                  className="accent-[var(--accent)]"
                />
                Auto-scroll
              </label>
              <button
                onClick={clearLiveLogs}
                className="inline-flex cursor-pointer items-center gap-1 text-xs font-semibold text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              >
                <Trash2 className="h-3.5 w-3.5" /> Bersihkan
              </button>
            </div>
          </div>
          <div
            ref={logRef}
            className="h-[148px] overflow-y-auto rounded-[14px] border border-[var(--border-subtle)] bg-[var(--bg-input)] p-3 font-mono text-[11.5px] leading-[1.75] text-[var(--text-secondary)]"
          >
            {logs.length === 0 ? (
              <div className="text-[var(--text-muted)]">Menunggu aktivitas backup atau pre-scan…</div>
            ) : (
              logs.map((entry, i) => (
                <div key={i}>
                  <span className="text-[var(--text-muted)]">{entry.timestamp}</span>{" "}
                  <span
                    className={cn(
                      entry.level === "success" && "text-[var(--ok)]",
                      entry.level === "error" && "text-[var(--bad)]",
                      entry.level === "warning" && "text-[var(--warn)]"
                    )}
                  >
                    {entry.message}
                  </span>
                </div>
              ))
            )}
          </div>
        </section>

        {failedFiles.length > 0 && (
          <section className="glass p-5">
            <div className="mb-1 flex items-center justify-between">
              <h3 className="text-[14.5px] font-bold">
                File gagal <span className="text-[var(--bad)]">({failedFiles.length})</span>
              </h3>
              <div className="flex items-center gap-3">
                <button
                  onClick={() => void clearFailedFiles()}
                  className="cursor-pointer text-xs font-semibold text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                >
                  Hapus daftar
                </button>
                <button
                  onClick={() => void retryFailedFiles()}
                  disabled={isBackingUp || !ready}
                  className="cursor-pointer text-[12.5px] font-bold text-[var(--accent)] disabled:opacity-45"
                >
                  Retry Semua
                </button>
              </div>
            </div>
            <div className="max-h-[220px] overflow-y-auto">
              {failedFiles.map((f) => (
                <div key={f.id} className="border-b border-[var(--border-subtle)] px-0.5 py-2 text-xs last:border-b-0">
                  <code className="break-all font-mono text-[11px] text-[var(--text-secondary)]">
                    {f.rel_path}
                  </code>
                  <div className="mt-0.5 text-[11px] text-[var(--bad)]">
                    {f.reason}
                    {f.attempts > 1 ? ` · sudah dicoba ${f.attempts}×` : ""}
                  </div>
                </div>
              ))}
            </div>
          </section>
        )}
      </div>
    </div>
  );
}
