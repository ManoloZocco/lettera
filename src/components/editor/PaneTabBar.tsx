import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "@/stores/app-store";
import { flushEditorContent } from "@/lib/editor-content-flush";
import { FileText, X, Plus, Columns2, ArrowRightLeft, FolderOpen } from "lucide-react";
import { NEW_FILE, getFolderPath, joinPath, stripExtension, tabLabel } from "@/lib/path-utils";
import { renamePath, revealPath } from "@/lib/tauri";
import { cn } from "@/lib/utils";
import { usePlatform } from "@/hooks/usePlatform";
import { revealLabelKey } from "@/lib/platform";
import { PointContextMenu } from "@/components/ui/PointContextMenu";
import { toast } from "sonner";
import { isGuestFile } from "@/lib/vault-selectors";
import { useCaseInsensitiveFs } from "@/hooks/useCaseInsensitiveFs";

/** Transparent 1×1 GIF used as drag image */
const TRANSPARENT_IMG = (() => {
  const img = new Image();
  img.src =
    "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
  return img;
})();

interface PaneTabBarProps {
  paneIndex: 0 | 1;
}

/**
 * Mini tab bar rendered inside each split pane.
 * Always shown in split mode so the user sees which file each pane has.
 */
export function PaneTabBar({ paneIndex }: PaneTabBarProps) {
  const { t } = useTranslation();
  const platform = usePlatform();
  const pane = useAppStore((s) => s.panes[paneIndex]);
  const tabs = useMemo(
    () =>
      pane.tabs.map(({ id, path, title, isUnsaved }) => ({
        id,
        path,
        title,
        isUnsaved,
      })),
    [pane.tabs],
  );
  const activePaneIndex = useAppStore((s) => s.activePaneIndex);
  const setActivePaneIndex = useAppStore((s) => s.setActivePaneIndex);
  const switchTabInPane = useAppStore((s) => s.switchTabInPane);
  const closeTab = useAppStore((s) => s.safeCloseTab);
  const reorderTabsInPane = useAppStore((s) => s.reorderTabsInPane);
  const newFile = useAppStore((s) => s.newFile);
  const moveTabToOtherPane = useAppStore((s) => s.moveTabToOtherPane);
  const openFileInPane = useAppStore((s) => s.openFileInPane);
  const updateTab = useAppStore((s) => s.updateTab);
  const vaultFolder = useAppStore((s) => s.settings.vaultFolder);
  const caseInsensitiveFs = useCaseInsensitiveFs();

  // Renaming state
  const [renamingTabId, setRenamingTabId] = useState<string | null>(null);
  const [newName, setNewName] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  // Context menu
  const [ctxMenu, setCtxMenu] = useState<{ x: number; y: number; tabId: string } | null>(null);
  const dragRef = useRef<{ index: number } | null>(null);

  const handleTabClick = useCallback(
    (tabId: string) => {
      // Only set active pane if switching to a different pane — calling
      // setActivePaneIndex on the already-active pane emits an intermediate
      // Zustand state with the old activeTabId, causing a visual glitch
      // where the previous tab briefly appears selected.
      if (activePaneIndex !== paneIndex) setActivePaneIndex(paneIndex);
      switchTabInPane(tabId, paneIndex);
    },
    [paneIndex, activePaneIndex, setActivePaneIndex, switchTabInPane],
  );

  useEffect(() => {
    if (renamingTabId && inputRef.current) {
      inputRef.current.focus();
      inputRef.current.select();
    }
  }, [renamingTabId]);

  const handleRenameSubmit = async (tab: { id: string; path: string; title: string }) => {
    if (!newName.trim() || newName === tab.title || tab.path === NEW_FILE) {
      setRenamingTabId(null);
      return;
    }

    try {
      const dir = getFolderPath(tab.path);
      const ext = tab.path.includes(".") ? tab.path.split(".").pop() : "md";
      const cleanName = stripExtension(newName.trim());
      const newPath = joinPath(dir, `${cleanName}.${ext}`);

      await renamePath(tab.path, newPath);
      updateTab(
        tab.id,
        { path: newPath, title: newName.trim() },
        { syncMatchingPath: true },
      );
    } catch (err) {
      console.error("Rename from split tab bar failed:", err);
      toast.error(t("fileMenu.renameFailed", { name: newName.trim() }), {
        description: err instanceof Error ? err.message : String(err),
      });
    }

    setRenamingTabId(null);
  };

  const handleMiddleClick = useCallback(
    (e: React.MouseEvent, tabId: string) => {
      if (e.button === 1) {
        e.preventDefault();
        closeTab(tabId);
      }
    },
    [closeTab],
  );

  const handleDragStart = useCallback(
    (e: React.DragEvent, index: number) => {
      dragRef.current = { index };
      e.dataTransfer.effectAllowed = "move";
      e.dataTransfer.setDragImage(TRANSPARENT_IMG, 0, 0);
    },
    [],
  );

  const handleDragOver = useCallback(
    (e: React.DragEvent, index: number) => {
      e.preventDefault();
      e.dataTransfer.dropEffect = "move";
      if (dragRef.current && dragRef.current.index !== index) {
        reorderTabsInPane(dragRef.current.index, index, paneIndex);
        dragRef.current.index = index;
      }
    },
    [paneIndex, reorderTabsInPane],
  );

  const handleDragEnd = useCallback(() => {
    dragRef.current = null;
  }, []);

  const otherPaneIdx = paneIndex === 0 ? 1 : 0;
  const handleOpenInOtherPane = useCallback(
    (tabId: string) => {
      // The clone below copies the tab's content, which may still be waiting
      // to be written from the editor.
      flushEditorContent();
      const tab = useAppStore.getState().panes[paneIndex].tabs.find((t) => t.id === tabId);
      if (!tab) return;

      // Unsaved tabs don't have a real filesystem path, so `openFileInPane`
      // cannot open them in the destination pane: the store links a copy instead.
      if (tab.path === NEW_FILE) {
        const alreadyOpen = useAppStore.getState().openTwinInOtherPane(tab.id, paneIndex);
        if (activePaneIndex !== otherPaneIdx) setActivePaneIndex(otherPaneIdx);
        toast.success(t(alreadyOpen ? "split.alreadyOpenInOtherPane" : "split.openedInOtherPane"));
        return;
      }

      const store = useAppStore.getState();
      const otherPane = store.panes[otherPaneIdx];
      const alreadyOpen = otherPane.tabs.some((t) => t.path === tab.path);

      if (activePaneIndex !== otherPaneIdx) setActivePaneIndex(otherPaneIdx);
      void openFileInPane(tab.path, otherPaneIdx);
      toast.success(
        alreadyOpen
          ? t("split.alreadyOpenInOtherPane")
          : t("split.openedInOtherPane"),
      );
    },
    [activePaneIndex, openFileInPane, otherPaneIdx, paneIndex, setActivePaneIndex, t],
  );

  // Same keyboard model as the title bar tabs: arrows and Home/End move, Enter
  // and Space open, F2 renames, Delete closes, Alt+arrows reorder.
  const focusTab = useCallback((tabId: string) => {
    requestAnimationFrame(() => {
      document
        .querySelector<HTMLElement>(`[data-pane-tab="${paneIndex}:${CSS.escape(tabId)}"]`)
        ?.focus();
    });
  }, [paneIndex]);

  const handleTabKeyDown = (
    e: React.KeyboardEvent<HTMLDivElement>,
    tab: { id: string; title: string; path: string },
    index: number,
  ) => {
    const last = tabs.length - 1;
    switch (e.key) {
      case "ArrowLeft":
      case "ArrowRight": {
        e.preventDefault();
        const delta = e.key === "ArrowRight" ? 1 : -1;
        if (e.altKey) {
          const to = index + delta;
          if (to < 0 || to > last) return;
          reorderTabsInPane(index, to, paneIndex);
          focusTab(tab.id);
          return;
        }
        const next = tabs[(index + delta + tabs.length) % tabs.length];
        if (next) focusTab(next.id);
        return;
      }
      case "Home":
        e.preventDefault();
        if (tabs[0]) focusTab(tabs[0].id);
        return;
      case "End":
        e.preventDefault();
        if (tabs[last]) focusTab(tabs[last].id);
        return;
      case "Enter":
      case " ":
        e.preventDefault();
        handleTabClick(tab.id);
        return;
      case "F2":
        e.preventDefault();
        if (tab.path !== NEW_FILE) {
          handleTabClick(tab.id);
          setRenamingTabId(tab.id);
          setNewName(tab.title);
        }
        return;
      case "Delete":
        e.preventDefault();
        if (activePaneIndex !== paneIndex) setActivePaneIndex(paneIndex);
        closeTab(tab.id);
        return;
    }
  };

  if (pane.tabs.length === 0) return null;

  return (
    <div className="pane-tab-bar">
      <div
        role="tablist"
        aria-label={t("tabs.listPane", { pane: paneIndex + 1 })}
        className="flex items-center gap-0.5 min-w-0"
      >
        {tabs.map((tab, index) => {
          const isActive = tab.id === pane.activeTabId;
          const isNew = tab.path === NEW_FILE;
          const title = tabLabel(tab, t("editor.untitled"));
          const isRenaming = renamingTabId === tab.id;

          return (
            // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- drag is the pointer path; Alt+arrows and the menu are the keyboard ones
            <div
              key={tab.id}
              draggable={!isRenaming}
              onDragStart={(e) => handleDragStart(e, index)}
              onDragOver={(e) => handleDragOver(e, index)}
              onDragEnd={handleDragEnd}
              onMouseDown={(e) => handleMiddleClick(e, tab.id)}
              onContextMenu={(e) => {
                e.preventDefault();
                setCtxMenu({ x: e.clientX, y: e.clientY, tabId: tab.id });
              }}
              className={cn(
                "pane-tab group",
                isActive && "pane-tab-active",
              )}
              title={title}
            >
              {isRenaming ? (
                <>
                  <FileText size={12} aria-hidden="true" className="shrink-0 opacity-50" />
                  <input
                    ref={inputRef}
                    value={newName}
                    aria-label={t("tabs.renameLabel")}
                    onChange={(e) => setNewName(e.target.value)}
                    onBlur={() => void handleRenameSubmit(tab)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void handleRenameSubmit(tab);
                      if (e.key === "Escape") {
                        setRenamingTabId(null);
                        focusTab(tab.id);
                      }
                    }}
                    className="bg-background border border-primary/30 rounded-sm px-1 py-0 w-full outline-hidden"
                    onClick={(e) => e.stopPropagation()}
                  />
                </>
              ) : (
                <div
                  role="tab"
                  data-pane-tab={`${paneIndex}:${tab.id}`}
                  aria-selected={isActive}
                  tabIndex={isActive ? 0 : -1}
                  onClick={() => {
                    if (isActive && !isNew) {
                      if (activePaneIndex !== paneIndex) setActivePaneIndex(paneIndex);
                      setRenamingTabId(tab.id);
                      setNewName(tab.title);
                    } else {
                      handleTabClick(tab.id);
                    }
                  }}
                  onKeyDown={(e) => handleTabKeyDown(e, tab, index)}
                  className="flex items-center gap-2 min-w-0"
                >
                  <FileText
                    size={12}
                    aria-hidden="true"
                    className={cn(
                      "shrink-0 opacity-50",
                      isActive && "text-primary opacity-70",
                    )}
                  />
                  <span className="truncate">{title}</span>
                  {caseInsensitiveFs !== null &&
                    isGuestFile(vaultFolder, tab.path, caseInsensitiveFs) && (
                      <span
                        className="w-1.5 h-1.5 rounded-full shrink-0 border border-foreground-secondary/40"
                        role="img"
                        title={t("settings.vaultData.guestFile")}
                        aria-label={t("settings.vaultData.guestFile")}
                      />
                    )}
                  {tab.isUnsaved && (
                    <>
                      <span aria-hidden="true" className="w-1.5 h-1.5 rounded-full shrink-0 bg-foreground-secondary/30" />
                      <span className="sr-only">{t("tabs.unsaved")}</span>
                    </>
                  )}
                </div>
              )}
              {/* A mouse affordance only: out of the tablist's tree and tab order; a tab
                  closes with Delete, Mod+W or its context menu. */}
              <button
                tabIndex={-1}
                aria-hidden="true"
                onClick={(e) => {
                  e.stopPropagation();
                  if (activePaneIndex !== paneIndex) setActivePaneIndex(paneIndex);
                  closeTab(tab.id);
                }}
                className="pane-tab-close"
              >
                <X size={12} aria-hidden="true" />
              </button>
            </div>
          );
        })}
      </div>

      {/* New tab in this pane */}
      <button
        onClick={(e) => {
          e.currentTarget.blur();
          if (activePaneIndex !== paneIndex) setActivePaneIndex(paneIndex);
          newFile();
        }}
        className="pane-tab-new"
        aria-label={t("tabs.newTab")}
        title={t("tabs.newTab")}
      >
        <Plus size={14} aria-hidden="true" />
      </button>

      {/* Pane tab context menu */}
      {ctxMenu && (() => {
        const ctxTab = tabs.find((tb) => tb.id === ctxMenu.tabId);
        return (
          <PointContextMenu
            x={ctxMenu.x}
            y={ctxMenu.y}
            label={t("tabs.menuLabel")}
            onClose={() => setCtxMenu(null)}
            items={[
              ...(ctxTab && ctxTab.path !== NEW_FILE
                ? [
                    {
                      key: "reveal",
                      label: t(revealLabelKey(platform)),
                      icon: <FolderOpen size={13} aria-hidden="true" className="text-muted-foreground/60" />,
                      onSelect: () => {
                        void revealPath(ctxTab.path);
                        setCtxMenu(null);
                      },
                    },
                  ]
                : []),
              {
                key: "other-pane",
                label: t("split.openInOtherPane"),
                icon: <Columns2 size={13} aria-hidden="true" className="text-muted-foreground/60" />,
                onSelect: () => {
                  handleOpenInOtherPane(ctxMenu.tabId);
                  setCtxMenu(null);
                },
              },
              {
                key: "move",
                label: t("split.moveToOtherPane"),
                icon: <ArrowRightLeft size={13} aria-hidden="true" className="text-muted-foreground/60" />,
                onSelect: () => {
                  if (activePaneIndex !== paneIndex) setActivePaneIndex(paneIndex);
                  moveTabToOtherPane(ctxMenu.tabId);
                  setCtxMenu(null);
                },
              },
              {
                key: "close",
                label: t("tabs.close"),
                icon: <X size={13} aria-hidden="true" />,
                danger: true,
                separatorBefore: true,
                onSelect: () => {
                  if (activePaneIndex !== paneIndex) setActivePaneIndex(paneIndex);
                  closeTab(ctxMenu.tabId);
                  setCtxMenu(null);
                },
              },
            ]}
          />
        );
      })()}
    </div>
  );
}
