import { useEffect, useState } from "react";
import { CheckCircle2, Download, FolderOpen, Search, Trash2, XCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { ACCENTS, type AppController } from "@/hooks/useAppController";
import { api } from "@/lib/tauri";
import { cn } from "@/lib/utils";
import type { AccentName, AppSettings, ThemeMode } from "@/types/backend";

function OptionRow({
  title,
  desc,
  checked,
  onChange,
}: {
  title: string;
  desc: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <div className="flex items-center gap-3.5 border-b border-[var(--border-subtle)] px-0.5 py-3 last:border-b-0">
      <div className="min-w-0 flex-1">
        <div className="text-[13.5px] font-semibold">{title}</div>
        <div className="text-xs text-[var(--text-secondary)]">{desc}</div>
      </div>
      <Switch checked={checked} onCheckedChange={onChange} aria-label={title} />
    </div>
  );
}

const THEME_CARDS: Array<{ mode: ThemeMode; label: string; desc: string; preview: string }> = [
  { mode: "dark", label: "Gelap", desc: "Liquid glass di atas latar gelap", preview: "linear-gradient(140deg,#0b1220,#131c30)" },
  { mode: "light", label: "Terang", desc: "Kaca susu di atas latar terang", preview: "linear-gradient(140deg,#f4f7fc,#dbe6f5)" },
  { mode: "system", label: "Ikuti sistem", desc: "Otomatis dari Windows", preview: "linear-gradient(105deg,#0b1220 50%,#e8eff9 50%)" },
];

export function SettingsPage({ ctrl }: { ctrl: AppController }) {
  const { settings, saveSettings, backendState, refreshDevices, appInfo } = ctrl;
  const [form, setForm] = useState<AppSettings>(settings);
  const [adbTest, setAdbTest] = useState<string | null>(null);
  const [logCount, setLogCount] = useState<number | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => setForm(settings), [settings]);
  useEffect(() => {
    void api.getLogInfo().then((r) => setLogCount(r.total_count)).catch(() => {});
  }, []);

  const patch = (p: Partial<AppSettings>) => {
    const next = { ...form, ...p };
    setForm(next);
    void saveSettings(next);
  };

  const pickDefaultFolder = async () => {
    const chosen = await api.pickFolder(form.default_backup_dir || undefined);
    if (chosen) patch({ default_backup_dir: chosen });
  };

  const pickAdb = async () => {
    const chosen = await api.pickAdbExecutable(form.custom_adb_path || undefined);
    if (chosen) {
      patch({ custom_adb_path: chosen });
      await api.setAdbPath(chosen);
      await refreshDevices();
    }
  };

  const testAdb = async () => {
    setAdbTest("Menguji…");
    try {
      const res = await api.getAdbStatus();
      setAdbTest(
        res.adb_available
          ? `OK — ${res.adb_version || "ADB tersedia"} (${res.adb_path})`
          : `Gagal — ${res.error || "ADB tidak ditemukan"}`
      );
    } catch (err) {
      setAdbTest(`Gagal — ${String(err)}`);
    }
  };

  return (
    <>
      <section className="glass p-5">
        <h3 className="text-[14.5px] font-bold">Tema</h3>
        <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
          Pilih mode tampilan. “Ikuti sistem” mengikuti tema Windows dan berubah otomatis.
        </p>
        <div className="mt-3.5 grid grid-cols-3 gap-3">
          {THEME_CARDS.map((card) => (
            <button
              key={card.mode}
              onClick={() => patch({ theme: card.mode })}
              className={cn(
                "cursor-pointer rounded-2xl border bg-[var(--bg-elevated)] p-3.5 text-left transition-all hover:-translate-y-px",
                form.theme === card.mode
                  ? "border-[color-mix(in_srgb,var(--accent)_65%,transparent)] shadow-[inset_0_1px_0_var(--specular)]"
                  : "border-[var(--border-subtle)]"
              )}
            >
              <span
                className="relative mb-2.5 block h-16 overflow-hidden rounded-[11px]"
                style={{ background: card.preview }}
              >
                <span className="absolute left-2.5 right-7 top-3 h-[15px] rounded-md border border-white/25 bg-white/15" />
                <span className="absolute left-2.5 right-11 top-[34px] h-[15px] rounded-md border border-white/25 bg-white/15" />
              </span>
              <span className="block text-[13.5px] font-bold">{card.label}</span>
              <span className="block text-[11.5px] text-[var(--text-secondary)]">{card.desc}</span>
            </button>
          ))}
        </div>
      </section>

      <section className="glass p-5">
        <h3 className="text-[14.5px] font-bold">Warna aksen</h3>
        <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
          Satu aksen untuk seluruh aplikasi — tombol, progres, sorotan menu, dan cahaya latar ikut berubah.
        </p>
        <div className="mt-3.5 inline-flex items-center gap-2.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3.5 py-2.5">
          {(Object.entries(ACCENTS) as Array<[AccentName, { label: string; a: string; b: string }]>).map(
            ([name, accent]) => (
              <button
                key={name}
                title={accent.label}
                aria-label={`Aksen ${accent.label}`}
                onClick={() => patch({ accent: name })}
                className={cn(
                  "h-[22px] w-[22px] cursor-pointer rounded-full shadow-[inset_0_1px_2px_rgba(255,255,255,0.6),0_2px_6px_rgba(0,0,0,0.25)] transition-transform hover:scale-110",
                  form.accent === name && "outline-2 outline-offset-2 outline-[var(--text-primary)]"
                )}
                style={{ background: `linear-gradient(140deg, ${accent.a}, ${accent.b})` }}
              />
            )
          )}
          <span className="ml-1 text-xs font-semibold">{ACCENTS[form.accent]?.label}</span>
        </div>
      </section>

      <section className="glass p-5">
        <h3 className="text-[14.5px] font-bold">Efek kaca</h3>
        <OptionRow
          title="Liquid Glass"
          desc="Panel transparan dengan blur dan kilau tepi. Matikan untuk tampilan solid yang lebih ringan."
          checked={form.glass_enabled}
          onChange={(v) => patch({ glass_enabled: v })}
        />
        <div className="flex items-center gap-3.5 border-b border-[var(--border-subtle)] px-0.5 py-3">
          <div className="min-w-0 flex-1">
            <div className="text-[13.5px] font-semibold">Intensitas blur</div>
            <div className="text-xs text-[var(--text-secondary)]">Seberapa buram latar di balik panel kaca</div>
          </div>
          <input
            type="range"
            min={0}
            max={40}
            value={form.glass_blur}
            disabled={!form.glass_enabled}
            onChange={(e) => patch({ glass_blur: Number(e.target.value) })}
            className="w-[220px] cursor-pointer disabled:opacity-40"
            aria-label="Intensitas blur"
          />
          <span className="w-10 text-right text-xs font-semibold">{form.glass_blur}px</span>
        </div>
        <div className="flex items-center gap-3.5 px-0.5 py-3">
          <div className="min-w-0 flex-1">
            <div className="text-[13.5px] font-semibold">Transparansi panel</div>
            <div className="text-xs text-[var(--text-secondary)]">Semakin tinggi, semakin tembus pandang</div>
          </div>
          <input
            type="range"
            min={2}
            max={22}
            value={form.glass_alpha}
            disabled={!form.glass_enabled}
            onChange={(e) => patch({ glass_alpha: Number(e.target.value) })}
            className="w-[220px] cursor-pointer disabled:opacity-40"
            aria-label="Transparansi panel"
          />
          <span className="w-10 text-right text-xs font-semibold">{form.glass_alpha}%</span>
        </div>
      </section>

      <section className="glass p-5">
        <h3 className="text-[14.5px] font-bold">Folder & ADB</h3>
        <div className="mt-3">
          <label className="text-[13px] font-semibold">Folder harddisk tujuan default</label>
          <div className="mt-1.5 flex gap-2">
            <Input
              value={form.default_backup_dir}
              onChange={(e) => setForm({ ...form, default_backup_dir: e.target.value })}
              onBlur={() => void saveSettings(form)}
              placeholder="Contoh: D:\Backup_HP"
              className="h-11 flex-1 font-mono text-[12.5px]"
            />
            <Button variant="ghost" className="h-11" onClick={() => void pickDefaultFolder()}>
              <FolderOpen /> Pilih
            </Button>
          </div>
          <p className="mt-1.5 text-xs text-[var(--text-secondary)]">
            Folder ini otomatis terpilih setiap aplikasi dibuka.
          </p>
        </div>
        <div className="mt-5">
          <div className="flex items-center justify-between">
            <label className="text-[13px] font-semibold">Biner ADB (Android Debug Bridge)</label>
            <Button variant="ghost" size="sm" onClick={() => void testAdb()}>
              <Search /> Uji Koneksi ADB
            </Button>
          </div>
          <div className="mt-1.5 flex gap-2">
            <Input
              value={form.custom_adb_path}
              onChange={(e) => setForm({ ...form, custom_adb_path: e.target.value })}
              onBlur={async () => {
                await saveSettings(form);
                await api.setAdbPath(form.custom_adb_path);
                await refreshDevices();
              }}
              placeholder="Kosongkan untuk auto-detect (bawaan aplikasi / C:\platform-tools\adb.exe)"
              className="h-11 flex-1 font-mono text-[12.5px]"
            />
            <Button variant="ghost" className="h-11" onClick={() => void pickAdb()}>
              Pilih adb.exe
            </Button>
          </div>
          <p className="mt-1.5 flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
            {backendState.adb_available ? (
              <>
                <CheckCircle2 className="h-3.5 w-3.5 text-[var(--ok)]" />
                Aktif saat ini: <span className="font-mono text-[var(--accent)]">{backendState.adb_path}</span>
              </>
            ) : (
              <>
                <XCircle className="h-3.5 w-3.5 text-[var(--bad)]" />
                Belum ditemukan
              </>
            )}
          </p>
          {adbTest && <p className="mt-1 text-xs text-[var(--text-secondary)]">{adbTest}</p>}
        </div>
      </section>

      <section className="glass p-5">
        <h3 className="text-[14.5px] font-bold">Preferensi default operasi backup</h3>
        <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
          Nilai awal yang digunakan saat aplikasi dibuka.
        </p>
        <OptionRow
          title="Smart Auto-Skip default aktif"
          desc="Mencocokkan relative path dan ukuran file identik secara otomatis"
          checked={form.smart_auto_skip}
          onChange={(v) => patch({ smart_auto_skip: v })}
        />
        <OptionRow
          title="Pertahankan tanggal asli foto (-a)"
          desc="Menyimpan tanggal pengambilan foto asli komputer"
          checked={form.preserve_timestamps}
          onChange={(v) => patch({ preserve_timestamps: v })}
        />
        <OptionRow
          title="Subfolder per tanggal"
          desc="Buat folder Backup_Model_Tanggal di dalam folder tujuan"
          checked={form.auto_subfolder}
          onChange={(v) => patch({ auto_subfolder: v })}
        />
        <OptionRow
          title="Verifikasi hash setelah salin"
          desc="Cocokkan SHA-256 file di HP dan harddisk, file gagal masuk antrean retry"
          checked={form.verify_hash}
          onChange={(v) => patch({ verify_hash: v })}
        />
        <OptionRow
          title="Simpan versi lama file berubah"
          desc="Arsipkan versi sebelumnya ke folder _versi/ bertanggal"
          checked={form.versioning}
          onChange={(v) => patch({ versioning: v })}
        />
        <OptionRow
          title="Buka folder otomatis setelah selesai"
          desc="Buka folder hasil di Explorer begitu backup selesai"
          checked={form.auto_open_destination}
          onChange={(v) => patch({ auto_open_destination: v })}
        />
        <div className="flex flex-wrap gap-2 pt-3">
          {(
            [
              ["default_dcim", "DCIM"],
              ["default_pictures", "Pictures"],
              ["default_whatsapp", "WhatsApp"],
              ["default_documents", "Dokumen"],
            ] as Array<[keyof AppSettings, string]>
          ).map(([key, label]) => (
            <button
              key={key}
              onClick={() => patch({ [key]: !form[key] } as Partial<AppSettings>)}
              className={cn(
                "cursor-pointer rounded-full border px-3.5 py-1.5 text-xs font-semibold transition-all",
                form[key]
                  ? "border-[color-mix(in_srgb,var(--accent)_65%,transparent)] bg-[color-mix(in_srgb,var(--accent)_18%,transparent)]"
                  : "border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)]"
              )}
            >
              {label}
            </button>
          ))}
          <span className="self-center text-xs text-[var(--text-secondary)]">
            folder sumber yang terpilih secara default
          </span>
        </div>
      </section>

      <section className="glass p-5">
        <h3 className="text-[14.5px] font-bold">Log & aplikasi</h3>
        <div className="flex items-center gap-3.5 border-b border-[var(--border-subtle)] px-0.5 py-3">
          <div className="min-w-0 flex-1">
            <div className="text-[13.5px] font-semibold">Log aktivitas</div>
            <div className="text-xs text-[var(--text-secondary)]">
              {logCount != null ? `${logCount.toLocaleString("id-ID")} baris tercatat di database lokal` : "Memuat…"}
            </div>
          </div>
          <Button
            variant="ghost"
            size="sm"
            onClick={async () => {
              const target = await api.pickLogSavePath();
              if (!target) return;
              const count = await api.exportLogs(target);
              setNotice(`Log diekspor: ${count} baris ke ${target}`);
            }}
          >
            <Download /> Ekspor Log
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={async () => {
              await api.clearLogs();
              setLogCount(0);
              setNotice("Log dibersihkan.");
            }}
          >
            <Trash2 /> Bersihkan
          </Button>
        </div>
        <div className="px-0.5 py-3 text-xs leading-relaxed text-[var(--text-secondary)]">
          {appInfo ? (
            <>
              {appInfo.name} v{appInfo.version} · mesin Rust native · {appInfo.platform}/{appInfo.arch}
              <br />
              Database: <span className="font-mono">{appInfo.db_path}</span>
            </>
          ) : (
            "ADB Phone Backup · mesin Rust native"
          )}
          {notice && <div className="mt-1.5 font-medium text-[var(--ok)]">{notice}</div>}
        </div>
      </section>
    </>
  );
}
