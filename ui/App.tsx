import { Suspense, lazy } from "react";
import { AlertTriangle } from "lucide-react";
import { Sidebar } from "@/components/Sidebar";
import { TopBar } from "@/components/TopBar";
import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useAppController } from "@/hooks/useAppController";
import { DashboardPage } from "@/pages/DashboardPage";
import { BackupPage } from "@/pages/BackupPage";

const FileBrowserPage = lazy(() =>
  import("@/pages/FileBrowserPage").then((m) => ({ default: m.FileBrowserPage }))
);
const HistoryPage = lazy(() =>
  import("@/pages/HistoryPage").then((m) => ({ default: m.HistoryPage }))
);
const SettingsPage = lazy(() =>
  import("@/pages/SettingsPage").then((m) => ({ default: m.SettingsPage }))
);

export function App() {
  const ctrl = useAppController();
  const {
    activePage,
    setActivePage,
    backendState,
    selectedDevice,
    selectedSerial,
    setSelectedSerial,
    refreshDevices,
    isRefreshingDevices,
    isBackingUp,
    appInfo,
    settings,
    saveSettings,
  } = ctrl;

  return (
    <div className="relative flex h-screen w-screen gap-3.5 overflow-hidden p-3.5">
      <div className="app-bg" aria-hidden>
        <div className="blob blob-1" />
        <div className="blob blob-2" />
        <div className="blob blob-3" />
      </div>

      <Sidebar
        activePage={activePage}
        onNavigate={setActivePage}
        backendState={backendState}
        isBackingUp={isBackingUp}
        version={appInfo?.version || "2.1.0"}
      />

      <div className="relative z-[1] flex min-w-0 flex-1 flex-col gap-3.5">
        <TopBar
          activePage={activePage}
          backendState={backendState}
          selectedDevice={selectedDevice}
          selectedSerial={selectedSerial}
          onSelectSerial={setSelectedSerial}
          onRefreshDevices={refreshDevices}
          isRefreshing={isRefreshingDevices}
          settings={settings}
          onSaveSettings={(next) => void saveSettings(next)}
        />

        {!backendState.adb_available && (
          <Alert variant="destructive" className="shrink-0 justify-between">
            <div className="flex items-start gap-2.5">
              <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--bad)]" />
              <div>
                <div className="font-semibold">ADB executable tidak ditemukan</div>
                <p className="text-[11.5px] opacity-90">
                  {backendState.last_error ||
                    "Pastikan platform-tools (adb.exe) terpasang atau atur path kustom di Pengaturan."}
                </p>
              </div>
            </div>
            <Button variant="ghost" size="sm" onClick={() => setActivePage("settings")}>
              Buka Pengaturan
            </Button>
          </Alert>
        )}

        <main className="flex-1 overflow-y-auto pr-0.5">
          <div key={activePage} className="page-enter flex flex-col gap-3.5 pb-1">
            {activePage === "dashboard" && <DashboardPage ctrl={ctrl} />}
            {activePage === "backup" && <BackupPage ctrl={ctrl} />}
            {activePage !== "dashboard" && activePage !== "backup" && (
              <Suspense
                fallback={
                  <div className="flex h-40 items-center justify-center text-xs text-[var(--text-muted)]">
                    Memuat halaman…
                  </div>
                }
              >
                {activePage === "browser" && <FileBrowserPage ctrl={ctrl} />}
                {activePage === "history" && <HistoryPage ctrl={ctrl} />}
                {activePage === "settings" && <SettingsPage ctrl={ctrl} />}
              </Suspense>
            )}
          </div>
        </main>
      </div>
    </div>
  );
}

export default App;
