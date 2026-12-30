import { RefreshCw } from "lucide-react";
import { ACCENTS } from "@/hooks/useAppController";
import { cn } from "@/lib/utils";
import type {
  AccentName,
  AppSettings,
  BackendStateSnapshot,
  DeviceInfo,
  NavPage,
} from "@/types/backend";

const TITLES: Record<NavPage, { title: string; sub: string }> = {
  dashboard: { title: "Dashboard", sub: "Status perangkat dan ringkasan backup" },
  backup: { title: "Backup", sub: "Pilih folder sumber, tujuan, lalu mulai" },
  browser: { title: "File Browser", sub: "Jelajahi folder di HP dan pilih target kustom" },
  history: { title: "Riwayat", sub: "Sesi backup yang tercatat di PC ini" },
  settings: { title: "Pengaturan", sub: "Tema, warna aksen, efek kaca, folder & ADB" },
};

interface TopBarProps {
  activePage: NavPage;
  backendState: BackendStateSnapshot;
  selectedDevice: DeviceInfo | null;
  selectedSerial: string;
  onSelectSerial: (serial: string) => void;
  onRefreshDevices: () => void;
  isRefreshing: boolean;
  settings: AppSettings;
  onSaveSettings: (next: AppSettings) => void;
}

export function TopBar({
  activePage,
  backendState,
  selectedDevice,
  selectedSerial,
  onSelectSerial,
  onRefreshDevices,
  isRefreshing,
  settings,
  onSaveSettings,
}: TopBarProps) {
  const { title, sub } = TITLES[activePage];
  const dark = settings.theme === "dark";
  return (
    <header className="glass flex shrink-0 items-center gap-3.5 px-[18px] py-3">
      <div className="min-w-0">
        <h1 className="text-[17px] font-bold tracking-[-0.015em]">{title}</h1>
        <div className="truncate text-xs text-[var(--text-secondary)]">{sub}</div>
      </div>

      <div className="ml-auto flex items-center gap-2.5">
        {backendState.devices.length > 1 ? (
          <select
            value={selectedSerial}
            onChange={(e) => onSelectSerial(e.target.value)}
            className="h-9 cursor-pointer rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-[12.5px] font-semibold outline-none"
            aria-label="Pilih perangkat"
          >
            {backendState.devices.map((d) => (
              <option key={d.serial} value={d.serial}>
                {d.display_name}
              </option>
            ))}
          </select>
        ) : (
          <div className="flex items-center gap-2 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3.5 py-[7px] text-[12.5px] font-semibold">
            <span
              className={cn(
                "h-2 w-2 rounded-full",
                selectedDevice?.is_ready ? "bg-[var(--ok)]" : "bg-[var(--warn)]"
              )}
            />
            {selectedDevice ? selectedDevice.model : "Belum ada HP"}
          </div>
        )}

        <button
          onClick={onRefreshDevices}
          disabled={isRefreshing}
          title="Pindai ulang perangkat"
          className="grid h-9 w-9 cursor-pointer place-items-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] text-[var(--text-secondary)] transition-all hover:text-[var(--text-primary)] disabled:opacity-50"
        >
          <RefreshCw className={cn("h-4 w-4", isRefreshing && "animate-spin")} />
        </button>

        <div
          className="flex items-center gap-[7px] rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-[11px] py-[7px]"
          title="Warna aksen"
        >
          {(Object.entries(ACCENTS) as Array<[AccentName, { label: string; a: string; b: string }]>).map(
            ([name, accent]) => (
              <button
                key={name}
                title={accent.label}
                aria-label={`Aksen ${accent.label}`}
                onClick={() => onSaveSettings({ ...settings, accent: name })}
                className={cn(
                  "h-[18px] w-[18px] cursor-pointer rounded-full shadow-[inset_0_1px_2px_rgba(255,255,255,0.6),0_2px_6px_rgba(0,0,0,0.25)] transition-transform hover:scale-110",
                  settings.accent === name && "outline-2 outline-offset-2 outline-[var(--text-primary)]"
                )}
                style={{ background: `linear-gradient(140deg, ${accent.a}, ${accent.b})` }}
              />
            )
          )}
        </div>

        <div className="flex gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-[3px]">
          <button
            onClick={() => onSaveSettings({ ...settings, theme: "dark" })}
            className={cn(
              "cursor-pointer rounded-full px-3.5 py-1.5 text-[12.5px] transition-all",
              dark
                ? "bg-[var(--glass-strong)] font-semibold shadow-[inset_0_1px_0_var(--specular),0_2px_8px_rgba(0,0,0,0.18)]"
                : "text-[var(--text-secondary)]"
            )}
          >
            Gelap
          </button>
          <button
            onClick={() => onSaveSettings({ ...settings, theme: "light" })}
            className={cn(
              "cursor-pointer rounded-full px-3.5 py-1.5 text-[12.5px] transition-all",
              !dark && settings.theme === "light"
                ? "bg-[var(--glass-strong)] font-semibold shadow-[inset_0_1px_0_var(--specular),0_2px_8px_rgba(0,0,0,0.18)]"
                : "text-[var(--text-secondary)]"
            )}
          >
            Terang
          </button>
        </div>
      </div>
    </header>
  );
}
