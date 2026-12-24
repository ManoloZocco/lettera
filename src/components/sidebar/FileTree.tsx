import { useState, useRef, useCallback, useEffect, useLayoutEffect, useMemo, useId } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore, type FileEntry as FileEntryType } from "@/stores/app-store";
import { ChevronRight, Folder } from "lucide-react";
import { getFileIcon, isOpenable } from "@/lib/file-icons";
import { cn } from "@/lib/utils";
import { FileContextMenu } from "./FileContextMenu";
import { readDirectory, renamePath } from "@/lib/tauri";
import { renamedEntryPath } from "@/lib/document-formats";
import { getFileName } from "@/lib/path-utils";
import * as Tooltip from "@radix-ui/react-tooltip";
import { useFileTreeCtx, sortEntries } from "./FileTreeContext";

interface FileTreeProps {
  entries: FileEntryType[];
  depth: number;
  parentPath?: string | null;
  /** Id of the `role="group"` element, so the folder row can own it. */
  groupId?: string;
}

import { moveIntoFolder, refreshTree } from "./move-into-folder";

/**
 * One tab stop for the whole tree, as the APG tree pattern asks: the row that
 * last had focus, else the selected one, else the first. Rows are reached with
 * the arrow keys from there. Done on the DOM because rows render at any depth,
 * in any order, and each nested tree mounts after its parent.
 */
function normalizeTabStop(tree: Element | null) {
  if (!tree) return;
  const items = Array.from(tree.querySelectorAll<HTMLElement>('[role="treeitem"]'));
  if (items.length === 0) return;
  const stop =
    items.find((i) => i.dataset.rovingStop === "true") ??
    items.find((i) => i.getAttribute("aria-selected") === "true") ??
    items[0]!;
  // `data-roving-stop` is only written when a row takes focus, so until then
  // the stop follows the selection as it changes.
  for (const item of items) item.tabIndex = item === stop ? 0 : -1;
}

export function FileTree({ entries, depth, parentPath = null, groupId }: FileTreeProps) {
  const { t } = useTranslation();
  const rootRef = useRef<HTMLDivElement>(null);
  const activeProjectDir = useAppStore((s) => s.activeProjectDir);
  const projectManifest = useAppStore((s) => s.projectManifest);
  const reorderFileTree = useAppStore((s) => s.reorderFileTree);
  const ctx = useFileTreeCtx();
  const dragState = useRef<{ index: number; path: string } | null>(null);
  const [dragOverIndex, setDragOverIndex] = useState<number | null>(null);

  const sortedEntries = useMemo(
    () => (ctx ? sortEntries(entries, ctx.sortMode) : entries),
    [entries, ctx],
  );

  useLayoutEffect(() => {
    normalizeTabStop(rootRef.current?.closest('[role="tree"]') ?? rootRef.current);
  });

  const handleFocusCapture = useCallback((e: React.FocusEvent<HTMLDivElement>) => {
    const row = (e.target as HTMLElement).closest<HTMLElement>('[role="treeitem"]');
    const tree = e.currentTarget.closest('[role="tree"]') ?? e.currentTarget;
    if (!row || row !== e.target) return;
    for (const other of tree.querySelectorAll<HTMLElement>('[data-roving-stop="true"]')) {
      delete other.dataset.rovingStop;
    }
    row.dataset.rovingStop = "true";
    normalizeTabStop(tree);
  }, []);

  const handleDragStart = useCallback((index: number, path: string) => {
    dragState.current = { index, path };
  }, []);

  const handleDragOver = useCallback((e: React.DragEvent, index: number) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    setDragOverIndex(index);
  }, []);

  const handleDrop = useCallback(
    async (targetIndex: number, targetEntry: FileEntryType) => {
      if (!dragState.current) return;

      const sourcePath = dragState.current.path;

      // If dropped ON a directory, move the file into it
      if (targetEntry.isDirectory && sourcePath !== targetEntry.path) {
        await moveIntoFolder(sourcePath, targetEntry.path);
      }
      // If dropped on the same level (for reordering)
      else if (dragState.current.index !== targetIndex) {
        reorderFileTree(parentPath ?? null, dragState.current.index, targetIndex);
      }

      dragState.current = null;
      setDragOverIndex(null);
    },
    [parentPath, reorderFileTree],
  );

  const handleDragEnd = useCallback(() => {
    dragState.current = null;
    setDragOverIndex(null);
  }, []);

  // Binder project view — show project title instead of file tree
  if (activeProjectDir && projectManifest && depth === 0) {
    return (
      <div className="binder-project-view">
        <div className="project-title font-medium p-2 text-primary">{projectManifest.title}</div>
        <div className="px-2 text-xs text-muted-foreground italic tracking-wide mb-2">{t("sidebar.binderProject")}</div>
        {/* Render the regular file tree below the binder header */}
        <div ref={rootRef} role="tree" aria-label={t("sidebar.treeLabel")} onFocusCapture={handleFocusCapture}>
          {sortedEntries.map((entry, index) => (
            <FileTreeItem
              key={entry.path}
              entry={entry}
              depth={depth}
              index={index}
              isDragOver={dragOverIndex === index}
              onDragStart={(idx) => handleDragStart(idx, entry.path)}
              onDragOver={handleDragOver}
              onDrop={(idx) => handleDrop(idx, entry)}
              onDragEnd={handleDragEnd}
            />
          ))}
        </div>
      </div>
    );
  }

  const isRoot = depth === 0;
  return (
    <div
      ref={rootRef}
      id={groupId}
      role={isRoot ? "tree" : "group"}
      aria-label={isRoot ? t("sidebar.treeLabel") : undefined}
      onFocusCapture={isRoot ? handleFocusCapture : undefined}
    >
      {sortedEntries.map((entry, index) => (
        <FileTreeItem
          key={entry.path}
          entry={entry}
          depth={depth}
          index={index}
          isDragOver={dragOverIndex === index}
          onDragStart={(idx) => handleDragStart(idx, entry.path)}
          onDragOver={handleDragOver}
          onDrop={(idx) => handleDrop(idx, entry)}
          onDragEnd={handleDragEnd}
        />
      ))}
    </div>
  );
}

/**
 * What is in an open folder. The tree is read down to a few levels, and a
 * folder that is deeper comes without `children`: it is read when it opens.
 */
function useChildren(entry: FileEntryType, open: boolean): FileEntryType[] | undefined {
  const [read, setRead] = useState<FileEntryType[]>();
  const wanted = open && entry.isDirectory && !entry.children;
  useEffect(() => {
    if (!wanted) return;
    let stale = false;
    readDirectory(entry.path)
      .then((children) => !stale && setRead(children))
      .catch((err) => console.error("Reading a folder failed:", err));
    return () => {
      stale = true;
    };
    // `entry` is a new one after each refresh of the tree: this is read again too.
  }, [entry, wanted]);
  return entry.children ?? read;
}

interface ContextMenuState {
  x: number;
  y: number;
  path: string;
  isDirectory: boolean;
  multiPaths?: string[];
}

interface FileTreeItemProps {
  entry: FileEntryType;
  depth: number;
  index: number;
  isDragOver: boolean;
  onDragStart: (index: number) => void;
  onDragOver: (e: React.DragEvent, index: number) => void;
  onDrop: (index: number) => void;
  onDragEnd: () => void;
}

function FileTreeItem({
  entry, depth, index,
  isDragOver, onDragStart, onDragOver, onDrop, onDragEnd,
}: FileTreeItemProps) {
  const { t } = useTranslation();
  const groupId = useId();
  const [expanded, setExpanded] = useState(depth < 1);
  const children = useChildren(entry, expanded);
  const currentFile = useAppStore((s) => s.currentFile);
  const openFile = useAppStore((s) => s.openFile);
  const isUnsaved = useAppStore((s) =>
    !entry.isDirectory &&
    s.tabs.some((t) => t.isUnsaved && t.path === entry.path),
  );
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const ctx = useFileTreeCtx();
  const isEditing = ctx?.editingPath === entry.path;
  const isSelected = !entry.isDirectory && (ctx?.selectedSet.has(entry.path) ?? false);

  // Collapse-all: react to bumps of the shared version counter using the
  // "adjust state on prop change" pattern (React docs) to avoid setState-in-effect.
  const collapseVersion = ctx?.collapseVersion ?? 0;
  const [prevCollapseVersion, setPrevCollapseVersion] = useState(collapseVersion);
  if (prevCollapseVersion !== collapseVersion) {
    setPrevCollapseVersion(collapseVersion);
    if (entry.isDirectory && collapseVersion > 0) {
      setExpanded(false);
    }
  }

  const isActive = currentFile === entry.path;
  const openable = !entry.isDirectory && isOpenable(entry.name);

  const handleClick = (e: React.MouseEvent) => {
    if (entry.isDirectory) {
      setExpanded(!expanded);
      return;
    }
    // File: notify selection context first, then open if it's a plain click.
    if (ctx) {
      ctx.onFileClick(entry.path, e);
      const modified = e.shiftKey || e.metaKey || e.ctrlKey;
      if (modified) return; // selection-only, don't open
    }
    openFile(entry.path);
  };

  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    // Let the context decide whether to open a multi-selection menu.
    const handled = ctx?.onRowContextMenu(entry.path, entry.isDirectory, e);
    if (handled) {
      const multi = Array.from(ctx!.selectedSet);
      setContextMenu({
        x: e.clientX,
        y: e.clientY,
        path: entry.path,
        isDirectory: entry.isDirectory,
        multiPaths: multi,
      });
      return;
    }
    setContextMenu({
      x: e.clientX,
      y: e.clientY,
      path: entry.path,
      isDirectory: entry.isDirectory,
    });
  };

  const currentLevel = depth + 1;

  const handleKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>) => {
    const root = e.currentTarget.closest('[role="tree"]');
    if (!root) return;
    const items = Array.from(
      root.querySelectorAll<HTMLButtonElement>('[role="treeitem"]'),
    );
    const idx = items.indexOf(e.currentTarget);

    switch (e.key) {
      case "ArrowDown": {
        e.preventDefault();
        const nextItem = items[idx + 1];
        if (idx >= 0 && nextItem) nextItem.focus();
        break;
      }
      case "ArrowUp": {
        e.preventDefault();
        const prevItem = items[idx - 1];
        if (idx > 0 && prevItem) prevItem.focus();
        break;
      }
      case "ArrowRight": {
        if (!entry.isDirectory) break;
        e.preventDefault();
        if (!expanded) {
          setExpanded(true);
        } else {
          const next = items[idx + 1];
          if (next && Number(next.getAttribute("aria-level")) > currentLevel) {
            next.focus();
          }
        }
        break;
      }
      case "ArrowLeft": {
        e.preventDefault();
        if (entry.isDirectory && expanded) {
          setExpanded(false);
        } else {
          for (let i = idx - 1; i >= 0; i--) {
            const prevRow = items[i];
            if (!prevRow) continue;
            const lvl = Number(prevRow.getAttribute("aria-level"));
            if (lvl < currentLevel) {
              prevRow.focus();
              break;
            }
          }
        }
        break;
      }
      case "Home": {
        e.preventDefault();
        items[0]?.focus();
        break;
      }
      case "End": {
        e.preventDefault();
        items[items.length - 1]?.focus();
        break;
      }
      case "F2": {
        e.preventDefault();
        ctx?.setEditingPath(entry.path);
        break;
      }
      case "Enter":
      case " ": {
        e.preventDefault();
        // Synthesize a plain click (no modifiers) for keyboard activation.
        handleClick(e as unknown as React.MouseEvent);
        break;
      }
    }
  };

  // ── Inline rename input (F2) ───────────────────────────
  const renameInputRef = useRef<HTMLInputElement>(null);
  const [draftName, setDraftName] = useState(entry.name);
  // Reset the draft when entering edit mode (adjust-state-on-prop-change pattern).
  const [prevEditing, setPrevEditing] = useState(isEditing);
  if (prevEditing !== isEditing) {
    setPrevEditing(isEditing);
    if (isEditing) setDraftName(entry.name);
  }

  useEffect(() => {
    if (!isEditing) return;
    // Focus + select filename stem (without extension) after mount.
    const raf = requestAnimationFrame(() => {
      const input = renameInputRef.current;
      if (!input) return;
      input.focus();
      const dot = entry.name.lastIndexOf(".");
      if (!entry.isDirectory && dot > 0) {
        input.setSelectionRange(0, dot);
      } else {
        input.select();
      }
    });
    return () => cancelAnimationFrame(raf);
  }, [isEditing, entry.name, entry.isDirectory]);

  const commitRename = useCallback(async () => {
    const newPath = renamedEntryPath(entry.path, draftName, entry.isDirectory);
    if (!draftName.trim() || newPath === entry.path) {
      ctx?.setEditingPath(null);
      return;
    }
    try {
      await renamePath(entry.path, newPath);
      useAppStore.getState().renameTabPath(entry.path, newPath);
      await refreshTree();
    } catch (err) {
      console.error("Rename failed:", err);
      const { toast } = await import("sonner");
      toast.error(t("fileMenu.renameFailed", { name: getFileName(newPath) }), {
        description: err instanceof Error ? err.message : String(err),
      });
    }
    ctx?.setEditingPath(null);
  }, [draftName, entry.path, entry.isDirectory, ctx, t]);

  // The rename field is an <input>, which cannot live inside a <button>: while
  // editing, the row is a plain element with the same role.
  const Row = (isEditing ? "div" : "button") as "button";
  const ownsGroup = entry.isDirectory && expanded && Boolean(children);

  return (
    <Tooltip.Provider delayDuration={600}>
      <Tooltip.Root>
        <div>
          <Tooltip.Trigger asChild>
            <Row
              role="treeitem"
              aria-level={currentLevel}
              aria-owns={ownsGroup ? groupId : undefined}
              aria-expanded={entry.isDirectory ? expanded : undefined}
              aria-selected={
                isSelected || (!entry.isDirectory && isActive) ? true : undefined
              }
              data-selected={isSelected ? "true" : undefined}
              data-sidebar-file={!entry.isDirectory ? "true" : undefined}
              data-path={entry.path}
              draggable={!isEditing}
              onDragStart={() => onDragStart(index)}
              onDragOver={(e) => onDragOver(e, index)}
              onDrop={() => onDrop(index)}
              onDragEnd={onDragEnd}
              onClick={isEditing ? undefined : handleClick}
              onContextMenu={handleContextMenu}
              onKeyDown={handleKeyDown}
              className={cn(
                "flex items-center gap-1 w-full px-1.5 py-1 rounded-md text-xs transition-colors text-left",
                isActive
                  ? "bg-primary/10 text-primary"
                  : "text-muted-foreground hover:bg-foreground/5 hover:text-foreground",
                isSelected && !isActive && "bg-foreground/[0.06] text-foreground",
                isDragOver && "ring-1 ring-primary/40 bg-primary/5",
              )}
              style={{ paddingLeft: `${depth * 12 + 6}px` }}
            >
              {entry.isDirectory ? (
                <>
                  <ChevronRight
                    size={12}
                    className={cn(
                      "shrink-0 transition-transform duration-150",
                      expanded && "rotate-90"
                    )} aria-hidden="true" />
                  <Folder size={14} className="shrink-0" aria-hidden="true" />
                </>
              ) : (
                <>
                  <span className="w-3 shrink-0" />
                  {(() => {
                    const Icon = getFileIcon(entry.name);
                    return <Icon size={14} aria-hidden="true" className={cn("shrink-0", !openable && "opacity-50")} />;
                  })()}
                </>
              )}
              {isUnsaved && (
                <span
                  aria-hidden="true"
                  className="w-1.5 h-1.5 rounded-full bg-primary shrink-0"
                />
              )}
              {isEditing ? (
                <input
                  ref={renameInputRef}
                  value={draftName}
                  aria-label={t("sidebar.contextMenu.renameLabel")}
                  onChange={(e) => setDraftName(e.target.value)}
                  onClick={(e) => e.stopPropagation()}
                  onKeyDown={(e) => {
                    e.stopPropagation();
                    if (e.key === "Enter") {
                      e.preventDefault();
                      commitRename();
                    } else if (e.key === "Escape") {
                      e.preventDefault();
                      ctx?.setEditingPath(null);
                    }
                  }}
                  onBlur={commitRename}
                  className="flex-1 min-w-0 px-1 py-0 text-xs rounded-sm border border-primary/40 bg-background text-foreground outline-hidden"
                />
              ) : (
                <span className="truncate">{entry.name}</span>
              )}
              {isUnsaved && <span className="sr-only">{t("tabs.unsaved")}</span>}
            </Row>
          </Tooltip.Trigger>

          {!isEditing && (
            <Tooltip.Portal>
              <Tooltip.Content
                side="right"
                sideOffset={8}
                className="z-(--z-popover) rounded-md border border-border bg-popover px-2 py-1 text-xs text-popover-foreground shadow-md"
              >
                {entry.name}
              </Tooltip.Content>
            </Tooltip.Portal>
          )}

          {contextMenu && (
            <FileContextMenu
              x={contextMenu.x}
              y={contextMenu.y}
              targetPath={contextMenu.path}
              isDirectory={contextMenu.isDirectory}
              multiPaths={contextMenu.multiPaths}
              onClose={() => setContextMenu(null)}
            />
          )}

          {entry.isDirectory && expanded && children && (
            <FileTree entries={children} depth={depth + 1} parentPath={entry.path} groupId={groupId} />
          )}
        </div>
      </Tooltip.Root>
    </Tooltip.Provider>
  );
}

// ── Card View ──────────────────────────────────────────────

import { getExtension, stripExtension } from "@/lib/path-utils";
import { relativeDate } from "@/lib/date-utils";
import { getFilePreviews } from "@/lib/tauri";

interface FileCardListProps {
  entries: FileEntryType[];
  depth: number;
  parentPath?: string | null;
}

export function FileCardList({ entries, depth, parentPath = null }: FileCardListProps) {
  const reorderFileTree = useAppStore((s) => s.reorderFileTree);
  const language = useAppStore((s) => s.settings.language);
  const dragState = useRef<{ index: number; path: string } | null>(null);
  const [dragOverIndex, setDragOverIndex] = useState<number | null>(null);
  const [previews, setPreviews] = useState<Record<string, string>>({});

  // Lazy-load previews for visible file entries
  useEffect(() => {
    const filePaths = entries
      .filter((e) => !e.isDirectory)
      .map((e) => e.path);
    if (filePaths.length === 0) return;

    let cancelled = false;
    getFilePreviews(filePaths)
      .then((result) => {
        if (!cancelled) setPreviews(result);
      })
      .catch(() => {});
    return () => { cancelled = true; };
  }, [entries]);

  const handleDragStart = useCallback((index: number, path: string) => {
    dragState.current = { index, path };
  }, []);

  const handleDragOver = useCallback((e: React.DragEvent, index: number) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    setDragOverIndex(index);
  }, []);

  const handleDrop = useCallback(
    async (targetIndex: number, targetEntry: FileEntryType) => {
      if (!dragState.current) return;
      const sourcePath = dragState.current.path;

      if (targetEntry.isDirectory && sourcePath !== targetEntry.path) {
        await moveIntoFolder(sourcePath, targetEntry.path);
      } else if (dragState.current.index !== targetIndex) {
        reorderFileTree(parentPath ?? null, dragState.current.index, targetIndex);
      }

      dragState.current = null;
      setDragOverIndex(null);
    },
    [parentPath, reorderFileTree],
  );

  const handleDragEnd = useCallback(() => {
    dragState.current = null;
    setDragOverIndex(null);
  }, []);

  return (
    <div>
      {entries.map((entry, index) => {
        if (entry.isDirectory) {
          return (
            <CardFolder
              key={entry.path}
              entry={entry}
              depth={depth}
              index={index}
              isDragOver={dragOverIndex === index}
              onDragStart={(idx) => handleDragStart(idx, entry.path)}
              onDragOver={handleDragOver}
              onDrop={(idx) => handleDrop(idx, entry)}
              onDragEnd={handleDragEnd}
              language={language}
            />
          );
        }
        return (
          <FileCard
            key={entry.path}
            entry={entry}
            index={index}
            isDragOver={dragOverIndex === index}
            preview={previews[entry.path]}
            language={language}
            onDragStart={(idx) => handleDragStart(idx, entry.path)}
            onDragOver={handleDragOver}
            onDrop={(idx) => handleDrop(idx, entry)}
            onDragEnd={handleDragEnd}
          />
        );
      })}
    </div>
  );
}

// ── FileCard (single file) ─────────────────────────────────

interface FileCardProps {
  entry: FileEntryType;
  index: number;
  isDragOver: boolean;
  preview?: string;
  language: string;
  onDragStart: (index: number) => void;
  onDragOver: (e: React.DragEvent, index: number) => void;
  onDrop: (index: number) => void;
  onDragEnd: () => void;
}

function FileCard({
  entry, index, isDragOver, preview, language,
  onDragStart, onDragOver, onDrop, onDragEnd,
}: FileCardProps) {
  const currentFile = useAppStore((s) => s.currentFile);
  const openFile = useAppStore((s) => s.openFile);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);

  const isActive = currentFile === entry.path;
  const ext = getExtension(entry.path);
  const title = stripExtension(entry.name);
  const dateStr = entry.modifiedAt ? relativeDate(entry.modifiedAt, language) : "";

  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    setContextMenu({ x: e.clientX, y: e.clientY, path: entry.path, isDirectory: false });
  };

  return (
    <>
      <button
        draggable
        onDragStart={() => onDragStart(index)}
        onDragOver={(e) => onDragOver(e, index)}
        onDrop={() => onDrop(index)}
        onDragEnd={onDragEnd}
        onClick={() => openFile(entry.path)}
        onContextMenu={handleContextMenu}
        aria-current={isActive ? "true" : undefined}
        className={cn(
          "file-card",
          isActive && "is-active",
          isDragOver && "file-card-drag-over",
        )}
      >
        <div className="file-card-header">
          <span className="file-card-ext">{ext ? `.${ext}` : ""}</span>
          <span className="file-card-date">{dateStr}</span>
        </div>
        <div className="file-card-title">{title}</div>
        {preview && (
          <div className="file-card-preview">{preview}</div>
        )}
      </button>

      {contextMenu && (
        <FileContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          targetPath={contextMenu.path}
          isDirectory={contextMenu.isDirectory}
          onClose={() => setContextMenu(null)}
        />
      )}
    </>
  );
}

// ── CardFolder (compact directory accordion) ───────────────

interface CardFolderProps {
  entry: FileEntryType;
  depth: number;
  index: number;
  isDragOver: boolean;
  language: string;
  onDragStart: (index: number) => void;
  onDragOver: (e: React.DragEvent, index: number) => void;
  onDrop: (index: number) => void;
  onDragEnd: () => void;
}

function CardFolder({
  entry, depth, index, isDragOver,
  onDragStart, onDragOver, onDrop, onDragEnd,
}: CardFolderProps) {
  const [expanded, setExpanded] = useState(depth < 1);
  const children = useChildren(entry, expanded);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);

  const handleContextMenu = (e: React.MouseEvent) => {
    e.preventDefault();
    setContextMenu({ x: e.clientX, y: e.clientY, path: entry.path, isDirectory: true });
  };

  return (
    <div>
      <button
        draggable
        onDragStart={() => onDragStart(index)}
        onDragOver={(e) => onDragOver(e, index)}
        onDrop={() => onDrop(index)}
        onDragEnd={onDragEnd}
        onClick={() => setExpanded(!expanded)}
        onContextMenu={handleContextMenu}
        aria-expanded={expanded}
        className={cn(
          "flex items-center gap-1 w-full px-3 py-[5px] text-xs transition-colors text-left text-muted-foreground hover:bg-foreground/5 hover:text-foreground",
          isDragOver && "ring-1 ring-primary/40 bg-primary/5",
        )}
      >
        <ChevronRight
          size={12}
          className={cn(
            "shrink-0 transition-transform duration-150",
            expanded && "rotate-90",
          )} aria-hidden="true" />
        <Folder size={14} className="shrink-0" aria-hidden="true" />
        <span className="truncate font-medium">{entry.name}</span>
      </button>

      {contextMenu && (
        <FileContextMenu
          x={contextMenu.x}
          y={contextMenu.y}
          targetPath={contextMenu.path}
          isDirectory={contextMenu.isDirectory}
          onClose={() => setContextMenu(null)}
        />
      )}

      {expanded && children && (
        <FileCardList entries={children} depth={depth + 1} parentPath={entry.path} />
      )}
    </div>
  );
}
