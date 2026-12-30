import { useCallback, useEffect, useState } from "react";
import {
  ChevronRight,
  File,
  Folder,
  FolderPlus,
  Home,
  Link2,
  RefreshCw,
  Search,
  Smartphone,
} from "lucide-react";
import { Alert } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import type { AppController } from "@/hooks/useAppController";
import { api } from "@/lib/tauri";
import { cn, formatBytes, formatCount } from "@/lib/utils";
import type { BrowseDirectoryResult } from "@/types/backend";

const PAGE_SIZE = 200;

export function FileBrowserPage({ ctrl }: { ctrl: AppController }) {
  const { selectedDevice, addCustomFolderFromBrowser } = ctrl;
  const [path, setPath] = useState("/sdcard");
  const [result, setResult] = useState<BrowseDirectoryResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [query, setQuery] = useState("");
  const [offset, setOffset] = useState(0);

  const load = useCallback(
    async (targetPath: string, targetOffset = 0, targetQuery = query) => {
      if (!selectedDevice?.is_ready) return;
      setLoading(true);
      try {
        const res = await api.browseDirectory({
          serial: selectedDevice.serial,
          path: targetPath,
          offset: targetOffset,
          limit: PAGE_SIZE,
          query: targetQuery,
        });
        setResult(res);
        setPath(res.path);
        setOffset(targetOffset);
      } catch (err) {
        setResult({
          path: targetPath,
          accessible: false,
          error: String(err),
          entries: [],
          total_dirs: 0,
          total_files: 0,
          total_count: 0,
          offset: targetOffset,
          limit: PAGE_SIZE,
          has_more: false,
        });
      } finally {
        setLoading(false);
      }
    },
    [selectedDevice, query]
  );

  useEffect(() => {
    if (selectedDevice?.is_ready) {
      void load("/sdcard", 0, "");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedDevice?.serial, selectedDevice?.is_ready]);

  if (!selectedDevice?.is_ready) {
    return (
      <section className="glass px-8 py-14 text-center">
        <Smartphone className="mx-auto h-10 w-10 text-[var(--text-muted)]" />
        <h3 className="mt-4 text-base font-bold">Ponsel belum terhubung</h3>
        <p className="mx-auto mt-2 max-w-[420px] text-[13px] leading-relaxed text-[var(--text-secondary)]">
          Sambungkan ponsel Android via USB dan pastikan USB debugging terotorisasi untuk
          menjelajahi folder perangkat.
        </p>
      </section>
    );
  }

  const crumbs = path.split("/").filter(Boolean);

  return (
    <section className="glass p-5">
      <div className="flex flex-wrap items-center gap-2">
        <button
          onClick={() => void load("/sdcard", 0)}
          className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 py-1.5 text-xs font-semibold hover:text-[var(--accent)]"
        >
          <Home className="h-3.5 w-3.5" /> /sdcard
        </button>
        {crumbs.slice(1).map((part, i) => {
          const target = "/" + crumbs.slice(0, i + 2).join("/");
          return (
            <span key={target} className="inline-flex items-center gap-1">
              <ChevronRight className="h-3.5 w-3.5 text-[var(--text-muted)]" />
              <button
                onClick={() => void load(target, 0)}
                className="cursor-pointer rounded-full px-2 py-1.5 text-xs font-semibold text-[var(--text-secondary)] hover:text-[var(--accent)]"
              >
                {part}
              </button>
            </span>
          );
        })}
        <div className="ml-auto flex items-center gap-2">
          <span className="relative">
            <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && void load(path, 0)}
              placeholder="Cari di folder ini…"
              className="h-9 w-52 rounded-full pl-9 text-xs"
            />
          </span>
          <Button variant="ghost" size="sm" onClick={() => void load(path, offset)} disabled={loading}>
            <RefreshCw className={cn("h-3.5 w-3.5", loading && "animate-spin")} /> Muat Ulang
          </Button>
          <Button size="sm" onClick={() => addCustomFolderFromBrowser(path)}>
            <FolderPlus /> Pilih Folder Ini
          </Button>
        </div>
      </div>

      <p className="mt-3 font-mono text-[11.5px] text-[var(--text-muted)]">{path}</p>

      {result && !result.accessible ? (
        <Alert variant="destructive" className="mt-4">
          {result.error || "Direktori tidak dapat diakses."}
        </Alert>
      ) : (
        <>
          <div className="mt-3 overflow-hidden rounded-2xl border border-[var(--border-subtle)]">
            {loading && !result ? (
              <div className="py-12 text-center text-[13px] text-[var(--text-secondary)]">
                Memuat isi folder…
              </div>
            ) : result && result.entries.length === 0 ? (
              <div className="py-12 text-center text-[13px] text-[var(--text-secondary)]">
                Folder kosong{query ? ` untuk pencarian “${query}”` : ""}.
              </div>
            ) : (
              result?.entries.map((entry) => (
                <div
                  key={entry.path}
                  className={cn(
                    "flex items-center gap-3 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-4 py-2.5 text-[13px] last:border-b-0",
                    entry.type === "dir" && "cursor-pointer hover:brightness-110"
                  )}
                  onClick={() => entry.type === "dir" && void load(entry.path, 0)}
                >
                  {entry.type === "dir" ? (
                    <Folder className="h-[18px] w-[18px] shrink-0 text-[var(--accent)]" />
                  ) : entry.type === "symlink" ? (
                    <Link2 className="h-[18px] w-[18px] shrink-0 text-[var(--text-muted)]" />
                  ) : (
                    <File className="h-[18px] w-[18px] shrink-0 text-[var(--text-muted)]" />
                  )}
                  <span className="min-w-0 flex-1 truncate font-medium">{entry.name}</span>
                  {entry.link_target && (
                    <span className="hidden max-w-[240px] truncate font-mono text-[11px] text-[var(--text-muted)] lg:block">
                      → {entry.link_target}
                    </span>
                  )}
                  <span className="w-24 shrink-0 text-right text-xs text-[var(--text-secondary)]">
                    {entry.type === "dir" ? "Folder" : formatBytes(entry.size)}
                  </span>
                  <span className="hidden w-36 shrink-0 text-right text-xs text-[var(--text-muted)] md:block">
                    {entry.modified}
                  </span>
                </div>
              ))
            )}
          </div>

          {result && (
            <div className="mt-3 flex items-center gap-3 text-xs text-[var(--text-secondary)]">
              <span>
                {formatCount(result.total_dirs)} folder · {formatCount(result.total_files)} file
                {result.total_count > result.entries.length
                  ? ` · menampilkan ${offset + 1}–${offset + result.entries.length} dari ${formatCount(result.total_count)}`
                  : ""}
              </span>
              <span className="ml-auto flex gap-2">
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={offset === 0 || loading}
                  onClick={() => void load(path, Math.max(0, offset - PAGE_SIZE))}
                >
                  Sebelumnya
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  disabled={!result.has_more || loading}
                  onClick={() => void load(path, offset + PAGE_SIZE)}
                >
                  Berikutnya
                </Button>
              </span>
            </div>
          )}
        </>
      )}
    </section>
  );
}
