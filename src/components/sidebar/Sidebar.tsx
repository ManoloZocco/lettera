import { useState, useMemo, useEffect, useRef, useCallback, lazy, Suspense, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { motion, useReducedMotion } from "@/lib/motion";
import { useAppStore } from "@/stores/app-store";
import { FileTree, FileCardList } from "./FileTree";
import { SearchFilter } from "./SearchFilter";
import { DocumentOutline } from "./DocumentOutline";
import { SidebarToolbar } from "./SidebarToolbar";
import { RecentSection } from "./RecentSection";
import { FileTreeContext, sortEntries, type SortMode } from "./FileTreeContext";
import { createDirectory, readDirectory, fileExists } from "@/lib/tauri";
import { joinPath, NEW_FILE } from "@/lib/path-utils";
import { isGuestFile } from "@/lib/vault-selectors";
import { useCaseInsensitiveFs } from "@/hooks/useCaseInsensitiveFs";
import { FolderOpen, Files, ListTree, BarChart3, LayoutTemplate, Pin, BookOpen, List, LayoutList, Search as SearchIcon, Loader2, FilePlus, Table2, History } from "lucide-react";
import { cn } from "@/lib/utils";
import type { FileEntry } from "@/stores/app-store";
import type { LucideIcon } from "lucide-react";
import { getFileName } from "@/lib/path-utils";
import { Button } from "@/components/ui/Button";

// Panels behind a sidebar tab load when the tab is first opened, not with the app.
const StatsPanel = lazy(() => import("./StatsPanel").then((m) => ({ default: m.StatsPanel })));
const VersionHistoryPanel = lazy(() =>
  import("./VersionHistoryPanel").then((m) => ({ default: m.VersionHistoryPanel })),
);
const TableSettingsPanel = lazy(() =>
  import("./TableSettingsPanel").then((m) => ({ default: m.TableSettingsPanel })),
);
const WorkspaceSearch = lazy(() => import("./WorkspaceSearch").then((m) => ({ default: m.WorkspaceSearch })));
const CardSettingsPanel = lazy(() =>
  import("@/components/card-mode/CardSettingsPanel").then((m) => ({ default: m.CardSettingsPanel })),
);

function PinnedSection() {
  const { t } = useTranslation();
  const pinnedFiles = useAppStore((s) => s.settings.pinnedFiles);
  const openFile = useAppStore((s) => s.openFile);
  const currentFile = useAppStore((s) => s.currentFile);

  if (pinnedFiles.length === 0) return null;

  return (
    <div className="px-2 mb-4 shrink-0">
      <h2 className="flex items-center gap-1.5 px-2 mb-1.5 text-caption font-semibold text-muted-foreground uppercase tracking-wider">
        <Pin size={10} aria-hidden="true" className="rotate-45" />
        {t("sidebar.pinned", "Pinned")}
      </h2>
      <div className="space-y-0.5">
        {pinnedFiles.map((path) => (
          <button
            key={path}
            onClick={() => openFile(path)}
            aria-current={currentFile === path ? "true" : undefined}
            className={cn(
              "w-full px-2 py-1 rounded-md text-caption transition-colors text-left truncate block",
              currentFile === path
                ? "bg-primary/10 text-primary font-medium"
                : "text-muted-foreground hover:bg-foreground/5 hover:text-foreground"
            )}
            title={path}
          >
            {getFileName(path)}
          </button>
        ))}
      </div>
    </div>
  );
}

const SIDEBAR_TABS: { key: "files" | "outline" | "stats" | "card" | "search" | "tableSettings" | "versions"; labelKey: string; icon: LucideIcon }[] = [
  { key: "files", labelKey: "sidebar.files", icon: Files },
  { key: "search", labelKey: "sidebar.tab.search", icon: SearchIcon },
  { key: "outline", labelKey: "sidebar.outline", icon: ListTree },
  { key: "stats", labelKey: "sidebar.stats", icon: BarChart3 },
];

export function Sidebar() {
  const { t } = useTranslation();
  const sidebarOpen = useAppStore((s) => s.sidebarOpen);
  const fileTree = useAppStore((s) => s.fileTree);
  const currentFolder = useAppStore((s) => s.currentFolder);
  const setCurrentFolder = useAppStore((s) => s.setCurrentFolder);
  const setFileTree = useAppStore((s) => s.setFileTree);
  const editor = useAppStore((s) => s.editor);
  const hasOpenTabs = useAppStore((s) => s.tabs.length > 0);
  const activeTabId = useAppStore((s) => s.activeTabId);
  const isCardMode = useAppStore((s) => s.tabs.find(t => t.id === activeTabId)?.isCardMode ?? false);
  const activeCardSettings = useAppStore((s) => s.activeCardSettings);
  const setActiveCardSettings = useAppStore((s) => s.setActiveCardSettings);
  const activeProjectDir = useAppStore((s) => s.activeProjectDir);
  const importState = useAppStore((s) => s.importState);
  const isCursorInTable = useAppStore((s) => s.isCursorInTable);
  const currentFile = useAppStore((s) => s.currentFile);
  const vaultFolder = useAppStore((s) => s.settings.vaultFolder);
  const caseInsensitiveFs = useCaseInsensitiveFs();

  // Global sidebar tab state
  const activeTab = useAppStore((s) => s.sidebarActiveTab);
  const setActiveTab = useAppStore((s) => s.setSidebarActiveTab);

  const sidebarWidth = useAppStore((s) => s.settings.sidebarWidth);
  const setSidebarWidth = useAppStore((s) => s.setSidebarWidth);
  const fileView = useAppStore((s) => s.settings.sidebarFileView);
  const setSidebarFileView = useAppStore((s) => s.setSidebarFileView);
  const DEFAULT_SIDEBAR_WIDTH = 260;
  const MIN_SIDEBAR_WIDTH = 160;
  const isResizing = useRef(false);
  const contentRef = useRef<HTMLDivElement>(null);

  // A closed sidebar is only clipped to zero width, so its controls would stay
  // in the tab order and in the accessibility tree: `inert` takes them out.
  useEffect(() => {
    const el = contentRef.current;
    if (el) el.inert = !sidebarOpen;
  }, [sidebarOpen]);

  const maxSidebarWidth = () => Math.max(MIN_SIDEBAR_WIDTH, window.innerWidth * 0.3);
  const reduceMotion = useReducedMotion();

  // The stored width is a preference, not a promise: on a narrow window (the
  // minimum is 420 px) a 260 px sidebar would leave the document 160 px.
  const [windowWidth, setWindowWidth] = useState(() => window.innerWidth);
  useEffect(() => {
    const onResize = () => setWindowWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);
  const shownWidth = Math.min(sidebarWidth, Math.max(MIN_SIDEBAR_WIDTH, windowWidth * 0.4));

  const handleResizeStart = useCallback((e: React.MouseEvent) => {
    e.preventDefault();
    isResizing.current = true;

    const onMouseMove = (e: MouseEvent) => {
      if (!isResizing.current) return;
      const newWidth = Math.max(MIN_SIDEBAR_WIDTH, Math.min(maxSidebarWidth(), e.clientX));
      setSidebarWidth(newWidth);
    };

    const onMouseUp = () => {
      isResizing.current = false;
      document.removeEventListener("mousemove", onMouseMove);
      document.removeEventListener("mouseup", onMouseUp);
    };

    document.addEventListener("mousemove", onMouseMove);
    document.addEventListener("mouseup", onMouseUp);
  }, [setSidebarWidth]);

  const handleResizeDoubleClick = useCallback(() => {
    setSidebarWidth(DEFAULT_SIDEBAR_WIDTH);
  }, [setSidebarWidth]);

  // Keyboard route to what the drag handle does: arrows resize (Shift for a
  // bigger step), Home restores the default width.
  const handleResizeKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 48 : 16;
    if (e.key === "ArrowLeft") {
      e.preventDefault();
      setSidebarWidth(Math.max(MIN_SIDEBAR_WIDTH, sidebarWidth - step));
    } else if (e.key === "ArrowRight") {
      e.preventDefault();
      setSidebarWidth(Math.min(maxSidebarWidth(), sidebarWidth + step));
    } else if (e.key === "Home") {
      e.preventDefault();
      setSidebarWidth(DEFAULT_SIDEBAR_WIDTH);
    }
  };

  // Tabs: arrows and Home/End move focus between them, Enter and Space open.
  const handleTabListKeyDown = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    const tabs = Array.from(
      e.currentTarget.querySelectorAll<HTMLElement>('[role="tab"]'),
    );
    const index = tabs.indexOf(document.activeElement as HTMLElement);
    if (index === -1) return;
    e.preventDefault();
    const next =
      e.key === "Home"
        ? 0
        : e.key === "End"
          ? tabs.length - 1
          : (index + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
    tabs[next]?.focus();
  };

  const [searchQuery, setSearchQuery] = useState("");
  const [debouncedSearchQuery, setDebouncedSearchQuery] = useState("");

  useEffect(() => {
    const timer = setTimeout(() => setDebouncedSearchQuery(searchQuery), 150);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  // ── File tree interaction state (sort / collapse-all / F2 rename / multi-select) ──
  const [sortMode, setSortMode] = useState<SortMode>("nameAsc");
  const [collapseVersion, setCollapseVersion] = useState(0);
  const [editingPath, setEditingPath] = useState<string | null>(null);
  const [selectedSet, setSelectedSet] = useState<Set<string>>(new Set());
  const selectionAnchor = useRef<string | null>(null);

  const handleFileClick = useCallback(
    (path: string, e: React.MouseEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      const shift = e.shiftKey;

      if (mod) {
        setSelectedSet((prev) => {
          const next = new Set(prev);
          if (next.has(path)) next.delete(path);
          else next.add(path);
          return next;
        });
        selectionAnchor.current = path;
        return;
      }

      if (shift && selectionAnchor.current) {
        // Compute visible-order range from currently-rendered file rows in the DOM.
        const rows = Array.from(
          document.querySelectorAll<HTMLElement>('[data-sidebar-file="true"]'),
        );
        const paths = rows.map((r) => r.getAttribute("data-path") ?? "");
        const fromIdx = paths.indexOf(selectionAnchor.current);
        const toIdx = paths.indexOf(path);
        if (fromIdx === -1 || toIdx === -1) {
          setSelectedSet(new Set([path]));
          selectionAnchor.current = path;
          return;
        }
        const [lo, hi] = fromIdx <= toIdx ? [fromIdx, toIdx] : [toIdx, fromIdx];
        const range = paths.slice(lo, hi + 1).filter(Boolean);
        setSelectedSet(new Set(range));
        return;
      }

      // Plain click: single selection, becomes the anchor. Opening is handled by FileTree.
      setSelectedSet(new Set([path]));
      selectionAnchor.current = path;
    },
    [],
  );

  const handleRowContextMenu = useCallback(
    (path: string, isDirectory: boolean) => {
      // Multi-mode menu only if the right-clicked file is already in the selection
      // AND the selection has more than one entry.
      if (
        !isDirectory &&
        selectedSet.size > 1 &&
        selectedSet.has(path)
      ) {
        return true;
      }
      return false;
    },
    [selectedSet],
  );

  const fileTreeCtxValue = useMemo(
    () => ({
      sortMode,
      collapseVersion,
      editingPath,
      setEditingPath,
      selectedSet,
      onFileClick: handleFileClick,
      onRowContextMenu: handleRowContextMenu,
    }),
    [sortMode, collapseVersion, editingPath, selectedSet, handleFileClick, handleRowContextMenu],
  );

  // ── Toolbar actions ───────────────────────────────────
  const toolbarNewFile = useCallback(() => {
    // Simple, always-available: open a new untitled tab.
    useAppStore.getState().newFile();
  }, []);

  const toolbarNewFolder = useCallback(async () => {
    const folder = useAppStore.getState().currentFolder;
    if (!folder) return;
    try {
      const base = t("sidebar.defaultFolderName");
      let name = base;
      let counter = 1;
      let target = joinPath(folder, name);
      while (await fileExists(target)) {
        name = `${base} ${counter++}`;
        target = joinPath(folder, name);
      }
      await createDirectory(target);
      const tree = await readDirectory(folder);
      setFileTree(tree);
    } catch (err) {
      console.error("Create folder failed:", err);
      try {
        const { toast } = await import("sonner");
        toast.error(t("sidebar.toolbar.newFolderError", "Impossibile creare la cartella"));
      } catch {
        // sonner unavailable — no-op
      }
    }
  }, [setFileTree, t]);

  const toolbarCollapseAll = useCallback(() => {
    setCollapseVersion((v) => v + 1);
  }, []);

  const handleOpenFolder = async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const { readDirectory } = await import("@/lib/tauri");
      const selected = await open({ directory: true });
      if (selected) {
        setCurrentFolder(selected as string);
        const tree = await readDirectory(selected as string);
        setFileTree(tree);
        // Auto-detect Binder project
        try {
          const { loadProjectManifest } = await import("@/lib/binder");
          const manifest = await loadProjectManifest(selected as string);
          if (manifest) {
            useAppStore.getState().openProject(selected as string, manifest);
          }
        } catch {
          // Not a Binder project — that's fine
        }
      }
    } catch {
      // Dev mode fallback
    }
  };

  const filteredTree = useMemo(() => {
    if (!debouncedSearchQuery.trim()) return fileTree;
    return filterTree(fileTree, debouncedSearchQuery.toLowerCase());
  }, [fileTree, debouncedSearchQuery]);

  // Auto-switch to card tab when entering Card Mode
  useEffect(() => {
    if (isCardMode) {
      setActiveTab("card");
    }
  }, [isCardMode, setActiveTab]);

  // Reset to files tab when exiting Card Mode
  useEffect(() => {
    if (!isCardMode && activeTab === "card") {
      setActiveTab("files");
    }
  }, [isCardMode, activeTab, setActiveTab]);

  // Reset to files tab when the cursor leaves the table
  useEffect(() => {
    if (!isCursorInTable && activeTab === "tableSettings") {
      setActiveTab("files");
    }
  }, [isCursorInTable, activeTab, setActiveTab]);

  const showOutline = activeTab === "outline" && editor && hasOpenTabs;

  // A document has versions only when it is saved inside the vault, which is
  // also the only place the history is written.
  const hasVaultDocument =
    caseInsensitiveFs !== null &&
    Boolean(vaultFolder) &&
    currentFile !== null &&
    currentFile !== NEW_FILE &&
    !isGuestFile(vaultFolder, currentFile, caseInsensitiveFs);

  const tabsToRender = useMemo(() => {
    const tabs = [...SIDEBAR_TABS];
    if (isCardMode) {
      tabs.splice(1, 0, { key: "card", labelKey: "sidebar.cardSettings", icon: LayoutTemplate });
    }
    if (isCursorInTable) {
      tabs.splice(1, 0, { key: "tableSettings", labelKey: "sidebar.tableSettings", icon: Table2 });
    }
    // Versions only make sense for a saved document inside the vault: on
    // anything else the panel would have nothing to show but an explanation.
    if (hasVaultDocument) {
      tabs.push({ key: "versions", labelKey: "sidebar.versions", icon: History });
    }
    return tabs;
  }, [isCardMode, isCursorInTable, hasVaultDocument]);

  return (
    <motion.aside
      aria-label={t("sidebar.landmark")}
      aria-hidden={!sidebarOpen}
      initial={false}
      animate={{ width: sidebarOpen ? shownWidth : 0 }}
      transition={reduceMotion ? { duration: 0 } : { type: "spring", stiffness: 300, damping: 30 }}
      className="sidebar-container relative shrink-0 overflow-hidden"
      style={{ width: sidebarOpen ? shownWidth : 0 }}
    >
      <div ref={contentRef} className="flex flex-col h-full" style={{ width: `${shownWidth}px` }}>
        {/* Tab switcher */}
        {(currentFolder || hasOpenTabs) && (
          <div className="flex items-start gap-1 px-2 pt-2 pb-1">
            <div
              role="tablist"
              aria-label={t("sidebar.tabsLabel")}
              onKeyDown={handleTabListKeyDown}
              className="flex flex-1 min-w-0 flex-wrap items-center gap-1"
            >
              {tabsToRender.map(({ key, labelKey, icon: Icon }) => (
                <button
                  key={key}
                  role="tab"
                  id={`sidebar-tab-${key}`}
                  aria-selected={activeTab === key}
                  tabIndex={activeTab === key ? 0 : -1}
                  onClick={() => setActiveTab(key)}
                  className={cn(
                    "flex items-center gap-1 px-2 py-1 rounded-md text-caption transition-colors shrink-0",
                    activeTab === key
                      ? "bg-foreground/5 text-foreground font-medium"
                      : "text-muted-foreground hover:text-foreground"
                  )}
                >
                  <Icon size={12} aria-hidden="true" />
                  {t(labelKey, key === "card" ? { defaultValue: "Card Mode" } : undefined)}
                </button>
              ))}
            </div>

            {/* Card/Tree view toggle — only in Files tab with a folder open */}
            {activeTab === "files" && currentFolder && (
              <Button variant="ghost" size="icon"
                onClick={() => setSidebarFileView(fileView === "tree" ? "card" : "tree")}
                className="shrink-0"
                aria-label={t(fileView === "tree" ? "sidebar.cardView" : "sidebar.treeView")}
                title={t(fileView === "tree" ? "sidebar.cardView" : "sidebar.treeView")}
              >
                {fileView === "tree" ? <LayoutList size={13} aria-hidden="true" /> : <List size={13} aria-hidden="true" />}
              </Button>
            )}
          </div>
        )}

        {/* Content */}
        <div
          role={currentFolder || hasOpenTabs ? "tabpanel" : undefined}
          aria-labelledby={currentFolder || hasOpenTabs ? `sidebar-tab-${activeTab}` : undefined}
          className="flex-1 flex flex-col min-h-0"
        >
          {/* The panels behind a tab load on first use: nothing shows meanwhile. */}
          <Suspense fallback={null}>
            {!currentFolder && !hasOpenTabs ? (
              <div className="flex-1 flex flex-col min-h-0">
                <div className="flex-1 overflow-y-auto scrollbar-auto-hide px-1 pb-2 pt-2">
                  <PinnedSection />
                  <RecentSection />
                </div>
                <div className="px-2 py-3 flex justify-center shrink-0">
                  <Button variant="ghost" size="md"
                    onClick={handleOpenFolder}
                    className="flex-col gap-2 px-4 py-3"
                  >
                    <FolderOpen size={28} strokeWidth={1.5} className="opacity-50" aria-hidden="true" />
                    <span className="text-xs text-center">
                      {t("sidebar.openFolder")}
                    </span>
                  </Button>
                </div>
              </div>
            ) : activeTab === "search" ? (
              <WorkspaceSearch />
            ) : activeTab === "stats" ? (
              <StatsPanel />
            ) : activeTab === "versions" ? (
              <VersionHistoryPanel />
            ) : activeTab === "tableSettings" && isCursorInTable ? (
              <TableSettingsPanel />
            ) : activeTab === "card" && isCardMode ? (
              <div className="flex-1 overflow-y-auto scrollbar-auto-hide">
                {activeCardSettings ? (
                  <CardSettingsPanel
                    settings={activeCardSettings}
                    onChange={setActiveCardSettings}
                  />
                ) : (
                  <div role="status" className="flex items-center justify-center h-full text-xs text-muted-foreground">
                    {t("common.loading", "Loading...")}
                  </div>
                )}
              </div>
            ) : activeTab === "outline" ? (
              showOutline ? (
                <div className="flex-1 overflow-y-auto scrollbar-auto-hide px-1 pb-2">
                  <DocumentOutline editor={editor} />
                </div>
              ) : (
                <div className="flex-1 flex flex-col items-center justify-center text-muted-foreground gap-2 px-4">
                  <ListTree size={32} strokeWidth={1.5} className="opacity-40" aria-hidden="true" />
                  <p className="text-xs text-center">
                    {t("sidebar.noOutline")}
                  </p>
                </div>
              )
            ) : activeTab === "files" && currentFolder ? (
              <div className="flex-1 flex flex-col min-h-0">
                <SearchFilter value={searchQuery} onChange={setSearchQuery} />
                <SidebarToolbar
                  sortMode={sortMode}
                  onSortChange={setSortMode}
                  onNewFile={toolbarNewFile}
                  onNewFolder={toolbarNewFolder}
                  onCollapseAll={fileView === "tree" ? toolbarCollapseAll : undefined}
                />
                <div className="flex-1 overflow-y-auto scrollbar-auto-hide px-1 pb-2 relative">
                  {importState === "importing" && (
                    <div role="status" className="absolute inset-0 z-10 flex flex-col items-center justify-center gap-2 bg-background/70 backdrop-blur-sm">
                      <Loader2 size={20} aria-hidden="true" className="animate-spin text-muted-foreground" />
                      <span className="text-xs text-muted-foreground">{t("import.importing", "Importazione…")}</span>
                    </div>
                  )}
                  <PinnedSection />
                  <RecentSection />
                  {fileView === "card" ? (
                    <FileCardList entries={sortEntries(filteredTree, sortMode)} depth={0} />
                  ) : (
                    <FileTreeContext.Provider value={fileTreeCtxValue}>
                      <FileTree entries={filteredTree} depth={0} />
                    </FileTreeContext.Provider>
                  )}
                  {filteredTree.length === 0 && fileTree.length === 0 && (
                    <div className="flex flex-col items-center justify-center py-8 px-4 gap-3 text-muted-foreground">
                      <FolderOpen size={32} strokeWidth={1.2} className="opacity-40" aria-hidden="true" />
                      <p className="text-xs text-center">{t("sidebar.emptyFolder", "Cartella vuota")}</p>
                      <button
                        onClick={toolbarNewFile}
                        className="flex items-center gap-1.5 text-xs px-3 py-1.5 rounded-lg hover:bg-foreground/5 hover:text-foreground transition-colors"
                      >
                        <FilePlus size={13} aria-hidden="true" />
                        {t("sidebar.newFile", "Nuovo file")}
                      </button>
                    </div>
                  )}
                  {filteredTree.length === 0 && fileTree.length > 0 && debouncedSearchQuery && (
                    <p role="status" className="text-xs text-center text-muted-foreground py-6 px-4">
                      {t("sidebar.noResults", "Nessun risultato")}
                    </p>
                  )}
                </div>
              </div>
            ) : activeTab === "files" && !currentFolder ? (
              <div className="flex-1 flex flex-col min-h-0">
                <div className="flex-1 overflow-y-auto scrollbar-auto-hide px-1 pb-2 pt-2">
                  <PinnedSection />
                  <RecentSection />
                </div>
                <div className="px-2 py-3 flex justify-center shrink-0">
                  <Button variant="ghost" size="md"
                    onClick={handleOpenFolder}
                    className="flex-col gap-2 px-4 py-3"
                  >
                    <FolderOpen size={28} strokeWidth={1.5} className="opacity-50" aria-hidden="true" />
                    <span className="text-xs text-center">
                      {t("sidebar.openFolder")}
                    </span>
                  </Button>
                </div>
              </div>
            ) : null}
          </Suspense>
        </div>

        {/* Compile button — or project creation when a workspace is open without one */}
        {activeProjectDir ? (
          <div className="px-2 py-2 shrink-0" style={{ borderTop: "1px solid var(--border)" }}>
            <Button variant="ghost" size="md"
              onClick={() => useAppStore.getState().setCompileDialogOpen(true)}
              className="w-full gap-2 px-3 py-2 text-caption font-medium"
            >
              <BookOpen size={14} className="opacity-60" aria-hidden="true" />
              {t("compile.title", "Compila Progetto")}
            </Button>
          </div>
        ) : currentFolder ? (
          <div className="px-2 py-2 shrink-0" style={{ borderTop: "1px solid var(--border)" }}>
            <Button variant="ghost" size="md"
              onClick={() => {
                void import("@/lib/project-actions").then(({ createProjectInCurrentFolder }) =>
                  createProjectInCurrentFolder(),
                );
              }}
              title={t("project.create.hint", "Raggruppa i documenti della cartella per compilarli in un unico manoscritto")}
              className="w-full gap-2 px-3 py-2 text-caption font-medium"
            >
              <BookOpen size={14} className="opacity-60" aria-hidden="true" />
              {t("project.create.action", "Crea progetto")}
            </Button>
          </div>
        ) : null}
      </div>

      {/* Resize handle */}
      {sidebarOpen && (
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label={t("sidebar.resize")}
          aria-valuenow={Math.round(sidebarWidth)}
          aria-valuemin={MIN_SIDEBAR_WIDTH}
          aria-valuemax={Math.round(maxSidebarWidth())}
          tabIndex={0}
          className="absolute right-0 top-0 h-full w-1 cursor-col-resize hover:bg-primary/20 transition-colors z-10"
          onMouseDown={handleResizeStart}
          onDoubleClick={handleResizeDoubleClick}
          onKeyDown={handleResizeKeyDown}
        />
      )}
    </motion.aside>
  );
}

function filterTree(entries: FileEntry[], query: string): FileEntry[] {
  const result: FileEntry[] = [];
  for (const entry of entries) {
    if (entry.isDirectory && entry.children) {
      const filteredChildren = filterTree(entry.children, query);
      if (filteredChildren.length > 0) {
        result.push({ ...entry, children: filteredChildren });
      }
    } else if (entry.name.toLowerCase().includes(query)) {
      result.push(entry);
    }
  }
  return result;
}
