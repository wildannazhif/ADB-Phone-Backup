import {
  FolderSearch,
  HardDriveDownload,
  History,
  LayoutDashboard,
  Settings,
  Smartphone,
} from "lucide-react";
import { cn } from "@/lib/utils";
import type { BackendStateSnapshot, NavPage } from "@/types/backend";

const NAV: Array<{ id: NavPage; label: string; icon: typeof LayoutDashboard }> = [
  { id: "dashboard", label: "Dashboard", icon: LayoutDashboard },
  { id: "backup", label: "Backup", icon: HardDriveDownload },
  { id: "browser", label: "File Browser", icon: FolderSearch },
  { id: "history", label: "Riwayat", icon: History },
  { id: "settings", label: "Pengaturan", icon: Settings },
];

interface SidebarProps {
  activePage: NavPage;
  onNavigate: (page: NavPage) => void;
  backendState: BackendStateSnapshot;
  isBackingUp: boolean;
  version: string;
}

export function Sidebar({ activePage, onNavigate, backendState, isBackingUp, version }: SidebarProps) {
  const readyCount = backendState.devices.filter((d) => d.is_ready).length;
  return (
    <aside className="glass flex w-[216px] shrink-0 flex-col px-3 py-[18px]">
      <div className="flex items-center gap-[11px] px-2 pb-[18px]">
        <div className="accent-gradient grid h-[38px] w-[38px] shrink-0 place-items-center rounded-xl text-white shadow-[0_8px_20px_color-mix(in_srgb,var(--accent)_45%,transparent),inset_0_1px_0_rgba(255,255,255,0.55)]">
          <Smartphone className="h-5 w-5" />
        </div>
        <div className="min-w-0">
          <div className="whitespace-nowrap text-[13.5px] font-bold tracking-[-0.01em]">
            ADB Phone Backup
          </div>
          <div className="text-[11px] text-[var(--text-secondary)]">Smart Auto-Skip</div>
        </div>
      </div>

      <nav className="flex flex-col gap-[3px]">
        {NAV.map((item) => {
          const Icon = item.icon;
          const active = activePage === item.id;
          return (
            <button
              key={item.id}
              onClick={() => onNavigate(item.id)}
              className={cn(
                "flex cursor-pointer items-center gap-[11px] rounded-[13px] px-3 py-2.5 text-left text-[13.5px] transition-all",
                active
                  ? "bg-[linear-gradient(135deg,color-mix(in_srgb,var(--accent)_26%,transparent),color-mix(in_srgb,var(--accent-2)_16%,transparent))] font-semibold text-[var(--text-primary)] shadow-[inset_0_1px_0_var(--specular),inset_0_0_0_1px_var(--border-strong)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
              )}
            >
              <Icon className="h-[18px] w-[18px] shrink-0" />
              <span>{item.label}</span>
              {item.id === "backup" && isBackingUp && (
                <span className="ml-auto h-2 w-2 animate-pulse rounded-full bg-[var(--accent)]" />
              )}
            </button>
          );
        })}
      </nav>

      <div className="inner-panel mt-auto p-3">
        <div className="flex items-center gap-2 text-[12.5px] font-semibold">
          <span
            className={cn(
              "h-2 w-2 rounded-full",
              backendState.adb_available
                ? "bg-[var(--ok)] shadow-[0_0_0_4px_color-mix(in_srgb,var(--ok)_22%,transparent)]"
                : "bg-[var(--bad)] shadow-[0_0_0_4px_color-mix(in_srgb,var(--bad)_22%,transparent)]"
            )}
          />
          {backendState.adb_available ? "ADB Terhubung" : "ADB Tidak Ditemukan"}
        </div>
        <p className="mt-1.5 text-[11.5px] leading-relaxed text-[var(--text-secondary)]">
          {backendState.adb_available
            ? `${readyCount} perangkat terotorisasi`
            : "Atur path adb.exe di Pengaturan"}
          <br />
          Mesin Rust · v{version}
        </p>
      </div>
    </aside>
  );
}
