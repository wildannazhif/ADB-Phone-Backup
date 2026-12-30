import { Battery, Camera, FileText, FolderOpen, Play, RefreshCw, Smartphone } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import type { AppController } from "@/hooks/useAppController";
import { formatBytes, formatCount, formatTimestamp } from "@/lib/utils";

export function DashboardPage({ ctrl }: { ctrl: AppController }) {
  const {
    backendState,
    selectedDevice,
    overview,
    destDir,
    destInfo,
    setActivePage,
    refreshDevices,
    isRefreshingDevices,
    openDestFolder,
    failedFiles,
  } = ctrl;

  const device = selectedDevice;
  const freePercent =
    destInfo?.valid && destInfo.total_bytes && destInfo.free_bytes != null
      ? (destInfo.free_bytes / destInfo.total_bytes) * 100
      : null;

  return (
    <>
      {/* Hero perangkat */}
      <section className="glass flex items-center gap-[22px] overflow-hidden p-6">
        <div className="grid h-[118px] w-[74px] shrink-0 place-items-center rounded-[17px] border border-[var(--border-strong)] bg-[linear-gradient(160deg,color-mix(in_srgb,var(--accent)_34%,transparent),color-mix(in_srgb,var(--accent-2)_26%,transparent))] text-white shadow-[inset_0_1px_0_var(--specular),0_16px_34px_rgba(0,0,0,0.3)]">
          <Smartphone className="h-8 w-8" />
        </div>
        <div className="min-w-0">
          <h2 className="truncate text-[21px] font-bold tracking-[-0.02em]">
            {device ? device.model : "Belum ada HP terhubung"}
          </h2>
          <div className="mt-1 text-[13px] text-[var(--text-secondary)]">
            {device
              ? device.is_ready
                ? `${device.android_version || "Android"} · terhubung via USB · siap backup`
                : `Status: ${device.status} — setujui USB debugging di HP`
              : "Colok kabel USB dan aktifkan USB debugging"}
          </div>
          <div className="mt-3.5 flex flex-wrap gap-2">
            {device?.storage_total && (
              <span className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-[5px] text-[11.5px] text-[var(--text-secondary)]">
                Penyimpanan HP <b className="text-[var(--text-primary)]">{device.storage_free} bebas</b> dari{" "}
                {device.storage_total}
              </span>
            )}
            {device?.battery_level != null && (
              <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-[5px] text-[11.5px] text-[var(--text-secondary)]">
                <Battery className="h-3.5 w-3.5" />
                Baterai <b className="text-[var(--text-primary)]">{device.battery_level}%</b>
              </span>
            )}
            <span className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-[5px] text-[11.5px] text-[var(--text-secondary)]">
              Terakhir backup{" "}
              <b className="text-[var(--text-primary)]">{formatTimestamp(overview.last_backup_date)}</b>
            </span>
            {failedFiles.length > 0 && (
              <button
                onClick={() => setActivePage("backup")}
                className="cursor-pointer rounded-full border border-[color-mix(in_srgb,var(--bad)_40%,transparent)] bg-[color-mix(in_srgb,var(--bad)_12%,transparent)] px-3 py-[5px] text-[11.5px] font-semibold text-[var(--bad)]"
              >
                {failedFiles.length} file gagal — retry
              </button>
            )}
          </div>
        </div>
        <div className="ml-auto shrink-0 text-right">
          {device?.is_ready ? (
            <>
              <Button size="lg" onClick={() => setActivePage("backup")}>
                <Play className="fill-current" /> Mulai Backup
              </Button>
              <p className="mt-2.5 text-[11.5px] text-[var(--text-secondary)]">
                Smart Auto-Skip aktif — file lama dilewati
              </p>
            </>
          ) : (
            <Button size="lg" variant="ghost" onClick={refreshDevices} disabled={isRefreshingDevices}>
              <RefreshCw className={isRefreshingDevices ? "animate-spin" : ""} /> Pindai Perangkat
            </Button>
          )}
        </div>
      </section>

      {/* Statistik */}
      <section className="grid grid-cols-3 gap-3.5">
        <div className="glass p-5">
          <div className="flex justify-between text-xs text-[var(--text-secondary)]">
            <span>Total tersimpan</span>
            <span>{overview.total_sessions_count} sesi</span>
          </div>
          <div className="mt-1.5 text-[26px] font-extrabold tracking-[-0.02em]">
            {formatCount(overview.total_backup_files)}{" "}
            <small className="text-sm font-semibold text-[var(--text-secondary)]">file</small>
          </div>
          <Progress className="mt-3.5" value={overview.total_backup_files > 0 ? 72 : 0} />
        </div>
        <div className="glass p-5">
          <div className="flex justify-between text-xs text-[var(--text-secondary)]">
            <span>Ukuran backup</span>
            <span className="max-w-[55%] truncate">{destDir || overview.default_backup_dir || "—"}</span>
          </div>
          <div className="mt-1.5 text-[26px] font-extrabold tracking-[-0.02em]">
            {formatBytes(overview.total_backup_bytes)}
          </div>
          <Progress className="mt-3.5" value={overview.total_backup_bytes > 0 ? 58 : 0} />
        </div>
        <div className="glass p-5">
          <div className="flex justify-between text-xs text-[var(--text-secondary)]">
            <span>Ruang bebas tujuan</span>
            <span>{destInfo?.total_bytes ? `dari ${formatBytes(destInfo.total_bytes)}` : "belum dipilih"}</span>
          </div>
          <div className="mt-1.5 text-[26px] font-extrabold tracking-[-0.02em]">
            {destInfo?.free_bytes != null ? formatBytes(destInfo.free_bytes) : "—"}
          </div>
          <Progress className="mt-3.5" value={freePercent ?? 0} />
        </div>
      </section>

      {/* Aktivitas terakhir */}
      <section className="glass p-5">
        <div className="mb-1.5 flex items-center justify-between">
          <h3 className="text-[14.5px] font-bold">Aktivitas terakhir</h3>
          <div className="flex items-center gap-4">
            {(destDir || overview.default_backup_dir) && (
              <button
                onClick={() => void openDestFolder()}
                className="inline-flex cursor-pointer items-center gap-1.5 text-[12.5px] font-semibold text-[var(--accent)]"
              >
                <FolderOpen className="h-3.5 w-3.5" /> Buka folder hasil
              </button>
            )}
            <button
              onClick={() => setActivePage("history")}
              className="cursor-pointer text-[12.5px] font-semibold text-[var(--accent)]"
            >
              Lihat semua riwayat
            </button>
          </div>
        </div>
        {overview.recent_sessions.length === 0 ? (
          <p className="py-8 text-center text-[13px] text-[var(--text-secondary)]">
            Belum ada sesi backup tercatat. Colok HP lalu mulai backup pertama.
          </p>
        ) : (
          overview.recent_sessions.map((s) => (
            <div
              key={s.id}
              className="flex items-center gap-3.5 border-b border-[var(--border-subtle)] px-1 py-3 last:border-b-0"
            >
              <div className="grid h-[37px] w-[37px] shrink-0 place-items-center rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--accent)]">
                {s.targets_json.includes("Dokumen") && !s.targets_json.includes("DCIM") ? (
                  <FileText className="h-[18px] w-[18px]" />
                ) : (
                  <Camera className="h-[18px] w-[18px]" />
                )}
              </div>
              <div className="min-w-0">
                <div className="truncate text-[13.5px] font-semibold">
                  {s.device_model || "Perangkat Android"}
                </div>
                <div className="truncate text-xs text-[var(--text-secondary)]">
                  {formatTimestamp(s.started_at)} · {s.dest_dir}
                </div>
              </div>
              <div className="ml-auto shrink-0 text-right">
                <div
                  className={
                    s.status === "completed"
                      ? "text-[13.5px] font-bold text-[var(--ok)]"
                      : "text-[13.5px] font-bold text-[var(--warn)]"
                  }
                >
                  +{formatCount(s.files_transferred)} file
                </div>
                <div className="text-xs text-[var(--text-secondary)]">
                  {formatCount(s.files_skipped)} dilewati · {formatBytes(s.bytes_transferred)}
                  {s.files_failed > 0 ? ` · ${s.files_failed} gagal` : ""}
                </div>
              </div>
            </div>
          ))
        )}
        {!backendState.adb_available && (
          <p className="mt-3 text-xs text-[var(--bad)]">
            ADB belum ditemukan — statistik di atas dari riwayat lokal.
          </p>
        )}
      </section>
    </>
  );
}
