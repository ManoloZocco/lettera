import { useCallback, useRef, useMemo, useState, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { usePlatform } from "@/hooks/usePlatform";
import { useShallow } from "zustand/react/shallow";
import { useAppStore } from "@/stores/app-store";
import { WindowControls } from "./WindowControls";
import { TitlebarActions } from "./TitlebarActions";
import { DocumentTitle } from "./DocumentTitle";
import { SyncIndicator } from "./SyncIndicator";
import { FileText, X, Plus, Settings, Columns2, FolderOpen } from "lucide-react";
import { cn } from "@/lib/utils";
import { flushEditorContent } from "@/lib/editor-content-flush";
import { NEW_FILE, renamedPath, tabLabel } from "@/lib/path-utils";
import { renamePath, revealPath } from "@/lib/tauri";
import { openSettingsWindow, prewarmSettingsWindow } from "@/lib/settings-window";
import { revealLabelKey } from "@/lib/platform";
import { PointContextMenu } from "@/components/ui/PointContextMenu";
import { toast } from "sonner";
import { Button } from "@/components/ui/Button";

/** Transparent 1×1 GIF used as drag image */
const TRANSPARENT_IMG = (() => {
  const img = new Image();
  img.src =
    "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
  return img;
})();

export function Titlebar() {
  const { t } = useTranslation();
  const platform = usePlatform();
  const isMac = platform === "macos";

  // ── Renaming state ─────────────────────────────────────
  const [renamingTabId, setRenamingTabId] = useState<string | null>(null);
  const [newName, setNewName] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  // ── Tab state ──────────────────────────────────────────
  // Flattened to primitives and compared shallowly, so typing (which replaces
  // the active tab object with new content) doesn't re-render the titlebar;
  // only a change to one of these four fields does.
  const tabFields = useAppStore(
    useShallow((s) => s.tabs.flatMap((t) => [t.id, t.path, t.title, t.isUnsaved])),
  );
  const tabs = useMemo(() => {
    const result: { id: string; path: string; title: string; isUnsaved: boolean }[] = [];
    for (let i = 0; i < tabFields.length; i += 4) {
      result.push({
        id: tabFields[i] as string,
        path: tabFields[i + 1] as string,
        title: tabFields[i + 2] as string,
        isUnsaved: tabFields[i + 3] as boolean,
      });
    }
    return result;
  }, [tabFields]);
  const activeTabId = useAppStore((s) => s.activeTabId);
  const switchTab = useAppStore((s) => s.switchTab);
  const closeTab = useAppStore((s) => s.safeCloseTab);
  const reorderTabs = useAppStore((s) => s.reorderTabs);
  const newFile = useAppStore((s) => s.newFile);
  const splitMode = useAppStore((s) => s.splitMode);
  const openFileInPane = useAppStore((s) => s.openFileInPane);

  const handleOpenInOtherPane = useCallback(
    (tabId: string) => {
      const tab = tabs.find((t) => t.id === tabId);
      if (!tab) return;

      const store = useAppStore.getState();
      const otherPane = store.activePaneIndex === 0 ? 1 : 0;

      // A tab without a file cannot be opened by its path: the store links a copy.
      if (tab.path === NEW_FILE) {
        const from = store.activePaneIndex;
        flushEditorContent();
        if (store.splitMode === "none") store.toggleSplit();
        store.openTwinInOtherPane(tabId, from);
        store.setActivePaneIndex(otherPane);
        toast.success(t("split.openedInOtherPane"));
        return;
      }

      const otherPaneTabs = store.panes[otherPane].tabs;
      const alreadyOpen = otherPaneTabs.some((t) => t.path === tab.path);

      if (store.splitMode === "none") store.toggleSplit();
      if (store.activePaneIndex !== otherPane) store.setActivePaneIndex(otherPane);
      void openFileInPane(tab.path, otherPane);
      toast.success(
        alreadyOpen
          ? t("split.alreadyOpenInOtherPane")
          : t("split.openedInOtherPane"),
      );
    },
    [openFileInPane, tabs, t],
  );

  const hasOpenTabs = tabs.length > 0;

  // ── Context menu state ─────────────────────────────────
  const [contextMenu, setContextMenu] = useState<{ x: number; y: number; tabId: string } | null>(null);

  const handleContextMenu = useCallback((e: React.MouseEvent, tabId: string) => {
    e.preventDefault();
    setContextMenu({ x: e.clientX, y: e.clientY, tabId });
  }, []);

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
      const newPath = renamedPath(tab.path, newName);
      await renamePath(tab.path, newPath);
      useAppStore.getState().renameTabPath(tab.path, newPath);
    } catch (err) {
      console.error("Rename from titlebar failed:", err);
      toast.error(t("fileMenu.renameFailed", { name: newName }), {
        description: err instanceof Error ? err.message : String(err),
      });
    }
    setRenamingTabId(null);
  };

  // ── Tab reorder drag state ─────────────────────────────
  const dragRef = useRef<{
    tabId: string;
    startX: number;
    index: number;
  } | null>(null);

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
    (e: React.DragEvent, tabId: string, index: number) => {
      dragRef.current = { tabId, startX: e.clientX, index };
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
        reorderTabs(dragRef.current.index, index);
        dragRef.current.index = index;
      }
    },
    [reorderTabs],
  );

  const handleDragEnd = useCallback(() => {
    dragRef.current = null;
  }, []);

  // ── Tab keyboard ───────────────────────────────────────
  // Roving focus over the tabs: arrows and Home/End move, Enter and Space open,
  // F2 renames, Delete closes, Alt+arrows reorder (the keyboard route to what
  // dragging does with the mouse).
  const focusTab = useCallback((tabId: string) => {
    requestAnimationFrame(() => {
      document
        .querySelector<HTMLElement>(`[data-titlebar-tab="${CSS.escape(tabId)}"]`)
        ?.focus();
    });
  }, []);

  const handleTabKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>, tab: { id: string; title: string; path: string }, index: number) => {
      const last = tabs.length - 1;
      switch (e.key) {
        case "ArrowLeft":
        case "ArrowRight": {
          e.preventDefault();
          const delta = e.key === "ArrowRight" ? 1 : -1;
          if (e.altKey) {
            const to = index + delta;
            if (to < 0 || to > last) return;
            reorderTabs(index, to);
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
          switchTab(tab.id);
          return;
        case "F2":
          e.preventDefault();
          if (tab.path !== NEW_FILE) {
            switchTab(tab.id);
            setRenamingTabId(tab.id);
            setNewName(tab.title);
          }
          return;
        case "Delete":
          e.preventDefault();
          closeTab(tab.id);
          return;
      }
    },
    [tabs, reorderTabs, focusTab, switchTab, closeTab],
  );

  // ── Window dragging ────────────────────────────────────
  const handleMouseDown = useCallback(
    async (e: React.MouseEvent<HTMLDivElement>) => {
      const target = e.target as HTMLElement;
      if (target.closest("button, a, input, select, [role='button']")) return;
      if (e.buttons !== 1) return;

      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const win = getCurrentWindow();
        if (e.detail === 2) {
          await win.toggleMaximize();
        } else {
          await win.startDragging();
        }
      } catch {
        // Dev mode fallback
      }
    },
    [],
  );

  // ── Unified titlebar with fixed slots ────────────────────
  return (
    <header
      // No fill and no rule: the window's own background shows through, so the
      // bar reads as part of the page and the traffic lights sit on it like
      // the controls beside them.
      className="titlebar-container flex items-center h-titlebar select-none shrink-0"
      data-onboard="palette"
      style={{
        pointerEvents: isMac ? "none" : undefined,
      }}
    >
      {/* Lead-in before the first icon, so the icon shows on macOS one
          --chrome-gap after the traffic lights, elsewhere at --chrome-inset. */}
      <div
        aria-hidden="true"
        className={cn(
          "shrink-0",
          isMac
            ? "w-[calc(var(--chrome-inset)+var(--traffic-lights-width)+var(--chrome-gap)-var(--chrome-icon-inset))]"
            : "w-[calc(var(--chrome-inset)-var(--chrome-icon-inset))]",
        )}
      />

      {/* eslint-disable-next-line jsx-a11y/no-static-element-interactions -- empty titlebar area starts a window drag */}
      <div
        onMouseDown={handleMouseDown}
        className="flex-1 flex items-center"
        style={{ pointerEvents: isMac ? "auto" : undefined }}
      >
        {/* SLOT LEFT — flex-1 only when tabs aren't shown (balances centered title) */}
        <div className={cn("flex items-center justify-start", !(hasOpenTabs && splitMode === "none") && "flex-1")}>
          <TitlebarActions />
        </div>

        {hasOpenTabs && splitMode === "none" ? (
          <>
            {/* SLOT CENTER — tab bar grows to fill remaining space, starts from left */}
            <div className="flex-1 flex items-center gap-1 min-w-0 overflow-x-auto scrollbar-none ml-[calc(var(--chrome-gap)-var(--chrome-icon-inset))]">
              <div
                role="tablist"
                aria-label={t("tabs.list")}
                className="flex items-center gap-0.5 min-w-0"
              >
                {tabs.map((tab, index) => {
                  const isActive = tab.id === activeTabId;
                  const isNew = tab.path === NEW_FILE;
                  const title = tabLabel(tab, t("editor.untitled"));
                  const isRenaming = renamingTabId === tab.id;

                  return (
                    // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- drag is the pointer path; Alt+arrows are the keyboard one
                    <div
                      key={tab.id}
                      draggable={!isRenaming}
                      onDragStart={(e) => handleDragStart(e, tab.id, index)}
                      onDragOver={(e) => handleDragOver(e, index)}
                      onDragEnd={handleDragEnd}
                      onMouseDown={(e) => handleMiddleClick(e, tab.id)}
                      onContextMenu={(e) => handleContextMenu(e, tab.id)}
                      className={cn(
                        "group flex items-center gap-1 pl-3 pr-1 rounded-md text-xs transition-colors min-w-0 max-w-[200px]",
                        isActive
                          ? "bg-foreground/[0.05] text-foreground"
                          : "text-muted-foreground hover:bg-foreground/[0.04]",
                      )}
                    >
                      {isRenaming ? (
                        <>
                          <FileText size={12} aria-hidden="true" className="shrink-0 opacity-50" />
                          <input
                            ref={inputRef}
                            value={newName}
                            aria-label={t("tabs.renameLabel")}
                            onChange={(e) => setNewName(e.target.value)}
                            onBlur={() => handleRenameSubmit(tab)}
                            onKeyDown={(e) => {
                              if (e.key === "Enter") handleRenameSubmit(tab);
                              if (e.key === "Escape") {
                                setRenamingTabId(null);
                                focusTab(tab.id);
                              }
                            }}
                            className="bg-background border border-primary/30 rounded-sm px-1 py-0 my-1.5 w-full outline-hidden"
                            onClick={(e) => e.stopPropagation()}
                          />
                        </>
                      ) : (
                        <div
                          role="tab"
                          data-titlebar-tab={tab.id}
                          aria-selected={isActive}
                          tabIndex={isActive ? 0 : -1}
                          onClick={() => {
                            if (isActive && !isNew) {
                              setRenamingTabId(tab.id);
                              setNewName(tab.title);
                            } else {
                              switchTab(tab.id);
                            }
                          }}
                          onKeyDown={(e) => handleTabKeyDown(e, tab, index)}
                          className="flex items-center gap-2 py-1.5 min-w-0 cursor-pointer"
                        >
                          <FileText
                            size={12}
                            aria-hidden="true"
                            className={cn(
                              "shrink-0 opacity-50",
                              isActive && "text-primary opacity-70",
                            )}
                          />
                          <span className="truncate max-w-[120px]">{title}</span>
                          {tab.isUnsaved && (
                            <>
                              <span
                                aria-hidden="true"
                                className={cn(
                                  "w-1.5 h-1.5 rounded-full shrink-0",
                                  isActive
                                    ? "bg-muted-foreground/80"
                                    : "bg-muted-foreground/60",
                                )}
                              />
                              <span className="sr-only">{t("tabs.unsaved")}</span>
                            </>
                          )}
                        </div>
                      )}
                      {/* A mouse affordance only. A tablist may own nothing but tabs, so the
                          button stays out of the accessibility tree; for the keyboard and
                          screen readers a tab closes with Delete, Mod+W or its context menu. */}
                      <button
                        tabIndex={-1}
                        aria-hidden="true"
                        onClick={(e) => {
                          e.stopPropagation();
                          closeTab(tab.id);
                        }}
                        className={cn(
                          "p-1.5 rounded-sm shrink-0 transition-all",
                          "opacity-0 group-hover:opacity-100 focus-visible:opacity-100 group-focus-within:opacity-100",
                          "hover:bg-foreground/10 text-muted-foreground hover:text-foreground",
                        )}
                      >
                        <X size={12} aria-hidden="true" />
                      </button>
                    </div>
                  );
                })}
              </div>

              {/* New tab button */}
              <Button variant="ghost" size="icon"
                onClick={(e) => {
                  e.currentTarget.blur();
                  newFile();
                }}
                className="shrink-0"
                aria-label={t("tabs.newTab")}
                title={t("tabs.newTab")}
              >
                <Plus size={16} aria-hidden="true" />
              </Button>
            </div>

            {/* Context menu */}
            {contextMenu && (() => {
              const ctxTab = tabs.find((t) => t.id === contextMenu.tabId);
              return (
                <PointContextMenu
                  x={contextMenu.x}
                  y={contextMenu.y}
                  label={t("tabs.menuLabel")}
                  onClose={() => setContextMenu(null)}
                  items={[
                    ...(ctxTab && ctxTab.path !== NEW_FILE
                      ? [
                          {
                            key: "reveal",
                            label: t(revealLabelKey(platform)),
                            icon: <FolderOpen size={13} aria-hidden="true" className="text-muted-foreground/60" />,
                            onSelect: () => {
                              void revealPath(ctxTab.path);
                              setContextMenu(null);
                            },
                          },
                        ]
                      : []),
                    {
                      key: "other-pane",
                      label: t("split.openInOtherPane"),
                      icon: <Columns2 size={13} aria-hidden="true" className="text-muted-foreground/60" />,
                      onSelect: () => {
                        handleOpenInOtherPane(contextMenu.tabId);
                        setContextMenu(null);
                      },
                    },
                    {
                      key: "close",
                      label: t("tabs.close"),
                      icon: <X size={13} aria-hidden="true" />,
                      danger: true,
                      separatorBefore: true,
                      onSelect: () => {
                        closeTab(contextMenu.tabId);
                        setContextMenu(null);
                      },
                    },
                  ]}
                />
              );
            })()}
          </>
        ) : hasOpenTabs ? (
          /* SLOT CENTER — split mode: just show title, tabs are in pane bars */
          <div className="flex-1 flex justify-center">
            <DocumentTitle />
          </div>
        ) : (
          /* SLOT CENTER — branding */
          <div className="flex-1 flex justify-center">
            <DocumentTitle />
          </div>
        )}

        {/* SLOT RIGHT — flex-1 only when title is centered (balances left slot) */}
        <div className={cn("flex items-center justify-end", !(hasOpenTabs && splitMode === "none") && "flex-1")}>
          <SyncIndicator />
          <Button variant="ghost" size="icon"
            onClick={() => void openSettingsWindow()}
            onPointerEnter={prewarmSettingsWindow}
            onFocus={prewarmSettingsWindow}
            // Puts the icon itself, not its button, at --chrome-inset.
            className={cn("shrink-0", isMac ? "mr-[calc(var(--chrome-inset)-var(--chrome-icon-inset))]" : "mr-1")}
            aria-label={t("titlebar.settings")}
            data-onboard="settings"
          >
            <Settings size={16} aria-hidden="true" />
          </Button>
        </div>
      </div>

      {!isMac && <WindowControls />}
    </header>
  );
}
