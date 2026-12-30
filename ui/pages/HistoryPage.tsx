import { useCallback, useEffect, useState } from "react";
import { History, RefreshCw, Trash2 } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import type { AppController } from "@/hooks/useAppController";
import { api } from "@/lib/tauri";
import { formatBytes, formatCount, formatDuration, formatTimestamp } from "@/lib/utils";
import type { BackupSessionRecord } from "@/types/backend";

const STATUS_LABEL: Record<string, { label: string; variant: "success" | "warning" | "destructive" | "secondary" }> = {
  completed: { label: "Selesai", variant: "success" },
  completed_with_errors: { label: "Selesai, ada gagal", variant: "warning" },
  cancelled: { label: "Dibatalkan", variant: "secondary" },
  failed: { label: "Gagal", variant: "destructive" },
};

export function HistoryPage({ ctrl }: { ctrl: AppController }) {
  const { overview, refreshOverview } = ctrl;
  const [records, setRecords] = useState<BackupSessionRecord[]>([]);
  const [loading, setLoading] = useState(true);
  const [confirmClear, setConfirmClear] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      setRecords(await api.listBackupHistory(100, 0));
    } catch {
      setRecords([]);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const totalSkipped = records.reduce((sum, r) => sum + r.files_skipped, 0);

  return (
    <>
      <section className="grid grid-cols-4 gap-3.5">
        {[
          ["Total sesi tercatat", `${formatCount(overview.total_sessions_count)} sesi`],
          ["Total file disalin baru", `${formatCount(overview.total_backup_files)} file`],
          ["Total file dilewati", `${formatCount(totalSkipped)} file`],
          ["Volume data tersimpan", formatBytes(overview.total_backup_bytes)],
        ].map(([label, value]) => (
          <div key={label} className="glass p-5">
            <div className="text-xs text-[var(--text-secondary)]">{label}</div>
            <div className="mt-1.5 text-[22px] font-extrabold tracking-[-0.02em]">{value}</div>
          </div>
        ))}
      </section>

      <section className="glass p-5">
        <div className="mb-1 flex items-center justify-between">
          <h3 className="text-[14.5px] font-bold">Riwayat sesi backup</h3>
          <div className="flex items-center gap-2">
            <Button variant="ghost" size="sm" onClick={() => void load()} disabled={loading}>
              <RefreshCw className={loading ? "animate-spin" : ""} /> Muat Ulang
            </Button>
            {records.length > 0 &&
              (confirmClear ? (
                <>
                  <Button
                    variant="destructive"
                    size="sm"
                    onClick={async () => {
                      await api.clearBackupHistory();
                      setConfirmClear(false);
                      await load();
                      await refreshOverview();
                    }}
                  >
                    Yakin, hapus semua
                  </Button>
                  <Button variant="ghost" size="sm" onClick={() => setConfirmClear(false)}>
                    Batal
                  </Button>
                </>
              ) : (
                <Button variant="ghost" size="sm" onClick={() => setConfirmClear(true)}>
                  <Trash2 /> Hapus Riwayat
                </Button>
              ))}
          </div>
        </div>

        {loading ? (
          <div className="py-12 text-center text-[13px] text-[var(--text-secondary)]">Memuat riwayat…</div>
        ) : records.length === 0 ? (
          <div className="py-12 text-center">
            <History className="mx-auto h-9 w-9 text-[var(--text-muted)]" />
            <p className="mt-3 text-[13px] text-[var(--text-secondary)]">
              Belum ada riwayat backup yang tercatat.
              <br />
              Jalankan backup untuk melihat log sesi otomatis tersimpan di sini.
            </p>
          </div>
        ) : (
          records.map((r) => {
            const status = STATUS_LABEL[r.status] ?? { label: r.status, variant: "secondary" as const };
            return (
              <div
                key={r.id}
                className="flex items-center gap-3.5 border-b border-[var(--border-subtle)] px-1 py-3 last:border-b-0"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate text-[13.5px] font-semibold">
                      {r.device_model || "Perangkat Android"}
                    </span>
                    <Badge variant={status.variant}>{status.label}</Badge>
                  </div>
                  <div className="mt-0.5 truncate text-xs text-[var(--text-secondary)]">
                    {formatTimestamp(r.started_at)} · {formatDuration(r.duration_seconds)} · {r.dest_dir}
                  </div>
                  {r.error_message && (
                    <div className="mt-0.5 truncate text-xs text-[var(--bad)]">{r.error_message}</div>
                  )}
                </div>
                <div className="shrink-0 text-right">
                  <div className="text-[13.5px] font-bold text-[var(--ok)]">
                    +{formatCount(r.files_transferred)} file
                  </div>
                  <div className="text-xs text-[var(--text-secondary)]">
                    {formatCount(r.files_skipped)} dilewati · {formatBytes(r.bytes_transferred)}
                    {r.files_failed > 0 ? ` · ${r.files_failed} gagal` : ""}
                  </div>
                </div>
              </div>
            );
          })
        )}
      </section>
    </>
  );
}
