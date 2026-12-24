import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { findNear } from "@/lib/find-in-document";
import { getCodeView, setPendingReveal } from "@/lib/code-view-registry";
import { useTranslation } from "react-i18next";
import { FolderOpen, Search as SearchIcon } from "lucide-react";
import { useAppStore } from "@/stores/app-store";
import { cn } from "@/lib/utils";
import { getFileName, stripExtension } from "@/lib/path-utils";
import {
  listMarkdownFiles,
  readMarkdownFile,
  type SearchHit,
} from "@/lib/workspace-search";
import {
  isTauriSearchAvailable,
  nativeWorkspaceSearch,
} from "@/lib/workspace-search-native";
// Vite Web Worker import: emits a worker bundle and gives us a typed constructor.
import WorkspaceSearchWorker from "./workspace-search.worker.ts?worker";
import { Button } from "@/components/ui/Button";

interface FileBucket {
  path: string;
  hits: SearchHit[];
}

const READ_BATCH_SIZE = 10;
const DEBOUNCE_MS = 250;

function groupHitsByFile(hits: SearchHit[]): FileBucket[] {
  const map = new Map<string, SearchHit[]>();
  for (const hit of hits) {
    const existing = map.get(hit.path);
    if (existing) existing.push(hit);
    else map.set(hit.path, [hit]);
  }
  return Array.from(map, ([path, fileHits]) => ({ path, hits: fileHits }));
}

function Highlight({ hit }: { hit: SearchHit }) {
  const before = hit.snippet.slice(0, hit.matchStart);
  const matched = hit.snippet.slice(
    hit.matchStart,
    hit.matchStart + hit.matchLength,
  );
  const after = hit.snippet.slice(hit.matchStart + hit.matchLength);
  return (
    <span className="truncate">
      {before}
      <mark
        style={{
          backgroundColor: "color-mix(in srgb, var(--primary) 25%, transparent)",
          color: "inherit",
          padding: "0 1px",
          borderRadius: "2px",
        }}
      >
        {matched}
      </mark>
      {after}
    </span>
  );
}

export function WorkspaceSearch() {
  const { t } = useTranslation();
  const currentFolder = useAppStore((s) => s.currentFolder);
  const query = useAppStore((s) => s.workspaceSearchQuery);
  const setQuery = useAppStore((s) => s.setWorkspaceSearchQuery);
  const options = useAppStore((s) => s.workspaceSearchOptions);
  const setOptions = useAppStore((s) => s.setWorkspaceSearchOptions);
  const openFile = useAppStore((s) => s.openFile);
  const setCurrentFolder = useAppStore((s) => s.setCurrentFolder);
  const setFileTree = useAppStore((s) => s.setFileTree);

  const workerRef = useRef<Worker | null>(null);
  const requestIdRef = useRef(0);
  const seededRef = useRef<string | null>(null);
  // Native (ripgrep) is preferred whenever we're inside Tauri; the worker
  // path only runs in plain-browser dev mode.
  const nativeAvailable = isTauriSearchAvailable();

  const [indexed, setIndexed] = useState(0);
  const [total, setTotal] = useState(0);
  const [indexing, setIndexing] = useState(false);
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [searching, setSearching] = useState(false);
  const [totalHits, setTotalHits] = useState(0);
  const [fileCount, setFileCount] = useState(0);

  // Lazily spawn the worker once — only while this component is mounted.
  // When the native (ripgrep) path is available we skip the worker entirely:
  // ripgrep reads fresh on every query, so there's nothing to index.
  useEffect(() => {
    if (nativeAvailable) return;
    const worker = new WorkspaceSearchWorker();
    workerRef.current = worker;

    worker.onmessage = (event: MessageEvent) => {
      const msg = event.data as
        | { type: "progress"; indexed: number; total: number }
        | { type: "results"; requestId: number; hits: SearchHit[] }
        | {
            type: "done";
            requestId: number;
            totalHits: number;
            fileCount: number;
          };

      if (msg.type === "progress") {
        setIndexed(msg.indexed);
        setTotal((prev) => Math.max(prev, msg.total));
      } else if (msg.type === "results") {
        if (msg.requestId !== requestIdRef.current) return;
        setHits((prev) => prev.concat(msg.hits));
      } else if (msg.type === "done") {
        if (msg.requestId !== requestIdRef.current) return;
        setSearching(false);
        setTotalHits(msg.totalHits);
        setFileCount(msg.fileCount);
      }
    };

    return () => {
      worker.terminate();
      workerRef.current = null;
      seededRef.current = null;
    };
  }, [nativeAvailable]);

  // (Re)build the index whenever the workspace root changes.
  useEffect(() => {
    if (nativeAvailable) return;
    const worker = workerRef.current;
    if (!worker || !currentFolder) return;
    if (seededRef.current === currentFolder) return;
    seededRef.current = currentFolder;

    let cancelled = false;
    setIndexing(true);
    setIndexed(0);
    setTotal(0);
    worker.postMessage({ type: "clear" });

    (async () => {
      try {
        const paths = await listMarkdownFiles(currentFolder);
        if (cancelled) return;
        setTotal(paths.length);

        for (let i = 0; i < paths.length; i += READ_BATCH_SIZE) {
          if (cancelled) return;
          const batch = paths.slice(i, i + READ_BATCH_SIZE);
          const files = await Promise.all(
            batch.map(async (path) => {
              try {
                const content = await readMarkdownFile(path);
                return { path, content };
              } catch {
                return { path, content: "" };
              }
            }),
          );
          if (cancelled) return;
          worker.postMessage({ type: "seed", files, append: true });
        }
      } finally {
        if (!cancelled) setIndexing(false);
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [currentFolder, nativeAvailable]);

  // Debounced query dispatch — either to the native ripgrep command or,
  // when running in a plain browser, to the in-memory worker.
  useEffect(() => {
    const trimmed = query.trim();
    if (!trimmed) {
      setHits([]);
      setTotalHits(0);
      setFileCount(0);
      setSearching(false);
      return;
    }
    if (!nativeAvailable && !workerRef.current) return;

    const handle = window.setTimeout(() => {
      const id = ++requestIdRef.current;
      setHits([]);
      setTotalHits(0);
      setFileCount(0);
      setSearching(true);

      if (nativeAvailable) {
        if (!currentFolder) {
          setSearching(false);
          return;
        }
        // Freeze the request id so late events from a previous query are
        // silently dropped even though the Channel stays alive.
        const requestId = id;
        nativeWorkspaceSearch(currentFolder, trimmed, options, (ev) => {
          if (requestId !== requestIdRef.current) return;
          if (ev.type === "results") {
            setHits((prev) => prev.concat(ev.hits));
          } else if (ev.type === "done") {
            setSearching(false);
            setTotalHits(ev.totalHits);
            setFileCount(ev.fileCount);
          } else if (ev.type === "error") {
            setSearching(false);
          }
        }).catch(() => {
          if (requestId === requestIdRef.current) setSearching(false);
        });
        return;
      }

      workerRef.current?.postMessage({
        type: "query",
        query: trimmed,
        options,
        requestId: id,
      });
    }, DEBOUNCE_MS);

    return () => window.clearTimeout(handle);
  }, [query, options, indexed, nativeAvailable, currentFolder]);

  const grouped = useMemo(() => groupHitsByFile(hits), [hits]);

  const handleHitClick = useCallback(
    async (hit: SearchHit, skip: number) => {
      const { path, line, snippet, matchStart, matchLength } = hit;
      await openFile(path);
      const state = useAppStore.getState();
      const pane = state.panes[state.activePaneIndex];
      const tab = pane.tabs.find((t) => t.id === pane.activeTabId);
      if (tab?.kind === "code") {
        // A code view counts real lines; it may still be loading.
        const view = getCodeView(state.activePaneIndex);
        if (view?.tabId === tab.id) view.handle.revealLine(line);
        else setPendingReveal(path, line);
        return;
      }
      // Small delay gives the editor a frame to mount / load new content
      // before we jump. Navigate through the live ProseMirror editor without
      // touching TipTapEditor.tsx (which is out of scope for this task).
      window.setTimeout(() => {
        const editor = useAppStore.getState().editor;
        if (!editor) return;
        // By its text: the lines of the file are not the blocks of the document.
        const place = findNear(
          editor.state.doc,
          { text: query.trim(), ...options },
          snippet.slice(0, matchStart),
          snippet.slice(matchStart + matchLength),
          skip,
        );
        const chain = editor.chain().focus();
        if (place) chain.setTextSelection(place).scrollIntoView();
        chain.run();
      }, 220);
    },
    [openFile, query, options],
  );

  const handleOpenFolder = useCallback(async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const { readDirectory } = await import("@/lib/tauri");
      const selected = await open({ directory: true });
      if (selected) {
        setCurrentFolder(selected as string);
        const tree = await readDirectory(selected as string);
        setFileTree(tree);
      }
    } catch {
      // Dev mode fallback — no-op.
    }
  }, [setCurrentFolder, setFileTree]);

  if (!currentFolder) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center px-4 gap-3">
        <SearchIcon size={32} strokeWidth={1.5} className="opacity-40" aria-hidden="true" />
        <p className="text-xs text-center text-muted-foreground">
          {t("workspaceSearch.noFolder")}
        </p>
        <Button variant="ghost" size="md"
          onClick={handleOpenFolder}
          className="gap-2 px-3 py-1.5"
        >
          <FolderOpen size={13} aria-hidden="true" />
          {t("sidebar.openFolder")}
        </Button>
      </div>
    );
  }

  const progressText = indexing
    ? t("workspaceSearch.indexing", { indexed, total })
    : null;
  const summaryText =
    !searching && query.trim() && totalHits > 0
      ? t("workspaceSearch.matches", { count: totalHits, files: fileCount })
      : null;
  const noResultsText =
    query.trim() && !searching && !indexing && grouped.length === 0
      ? t("workspaceSearch.noResults")
      : null;

  return (
    <div className="flex-1 flex flex-col min-h-0">
      <div role="search" className="px-2 pt-2 pb-1">
        <div className="relative">
          <SearchIcon
            size={14}
            aria-hidden="true"
            className="absolute left-2 top-1/2 -translate-y-1/2 text-muted-foreground"
          />
          <input
            type="text"
            aria-label={t("workspaceSearch.label")}
            placeholder={t("workspaceSearch.placeholder")}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="w-full h-7 pl-7 pr-2 text-xs rounded-md bg-foreground/5 border border-transparent focus:border-primary/30 focus:bg-foreground/[0.03] text-foreground placeholder:text-muted-foreground outline-hidden transition-colors"
          />
        </div>
      </div>

      <div className="flex items-center gap-3 px-3 pb-1 text-caption text-muted-foreground">
        <label className="flex items-center gap-1.5 min-h-6 cursor-pointer hover:text-foreground transition-colors">
          <input
            type="checkbox"
            checked={options.caseSensitive}
            onChange={(e) =>
              setOptions({ caseSensitive: e.target.checked })
            }
            className="h-4 w-4 accent-primary"
          />
          {t("workspaceSearch.options.caseSensitive")}
        </label>
        <label className="flex items-center gap-1.5 min-h-6 cursor-pointer hover:text-foreground transition-colors">
          <input
            type="checkbox"
            checked={options.wholeWord}
            onChange={(e) => setOptions({ wholeWord: e.target.checked })}
            className="h-4 w-4 accent-primary"
          />
          {t("workspaceSearch.options.wholeWord")}
        </label>
        <label className="flex items-center gap-1.5 min-h-6 cursor-pointer hover:text-foreground transition-colors">
          <input
            type="checkbox"
            checked={options.regex}
            onChange={(e) => setOptions({ regex: e.target.checked })}
            className="h-4 w-4 accent-primary"
          />
          {t("workspaceSearch.options.regex")}
        </label>
      </div>

      {/* Always in the tree, so a screen reader announces what lands in it. */}
      <div role="status" className="px-3 pb-1 text-caption text-muted-foreground tabular-nums truncate empty:hidden">
        {progressText ?? summaryText ?? noResultsText}
      </div>

      <div className="flex-1 overflow-y-auto scrollbar-auto-hide px-1 pb-2">
        {query.trim() &&
          !searching &&
          !indexing &&
          grouped.length === 0 && (
            <div aria-hidden="true" className="px-3 py-4 text-caption text-muted-foreground text-center">
              {t("workspaceSearch.noResults")}
            </div>
          )}

        {grouped.map((bucket) => (
          <div
            key={bucket.path}
            role="group"
            aria-label={stripExtension(getFileName(bucket.path))}
            className="mb-2"
          >
            <div
              aria-hidden="true"
              className="px-2 py-1 text-caption font-semibold text-muted-foreground uppercase tracking-wide truncate"
              title={bucket.path}
            >
              {stripExtension(getFileName(bucket.path))}
            </div>
            <div className="space-y-0.5">
              {bucket.hits.map((hit, idx) => (
                <button
                  key={`${hit.path}:${hit.line}:${idx}`}
                  onClick={() => handleHitClick(hit, bucket.hits.slice(0, idx).filter((other) => other.snippet === hit.snippet).length)}
                  className={cn(
                    "w-full flex items-start gap-2 px-2 py-1 rounded-md text-left text-caption transition-colors",
                    "text-muted-foreground hover:bg-foreground/5 hover:text-foreground",
                  )}
                  title={`${hit.path}:${hit.line}`}
                >
                  <span className="tabular-nums text-muted-foreground shrink-0 w-8 text-right">
                    {hit.line}
                  </span>
                  <Highlight hit={hit} />
                </button>
              ))}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
