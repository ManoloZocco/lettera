import { useState, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { FilePlus, FolderPlus, FolderInput, Pencil, Trash2, Pin, PinOff, Copy, ExternalLink } from "lucide-react";
import { renamedEntryPath, newEntryPath } from "@/lib/document-formats";
import { getFileName, getFolderPath, joinPath, stripExtension } from "@/lib/path-utils";
import { copyFile, fileExists, createDirectory, renamePath, deletePath, deletePathPermanently, NO_TRASH, readDirectory, registerTrustedScope } from "@/lib/tauri";
import { moveIntoFolder } from "./move-into-folder";
import { useAppStore } from "@/stores/app-store";
import { usePlatform } from "@/hooks/usePlatform";
import { revealLabelKey } from "@/lib/platform";
import { PointContextMenu, type PointContextMenuItem } from "@/components/ui/PointContextMenu";

interface ContextMenuProps {
  x: number;
  y: number;
  targetPath: string;
  isDirectory: boolean;
  onClose: () => void;
  /** When present (length > 1), render a compact multi-selection menu. */
  multiPaths?: string[];
}

async function refreshTree() {
  const { currentFolder, setFileTree } = useAppStore.getState();
  if (currentFolder) {
    const tree = await readDirectory(currentFolder);
    setFileTree(tree);
  }
}

async function errorToast(title: string, err: unknown) {
  try {
    const { toast } = await import("sonner");
    toast.error(title, { description: err instanceof Error ? err.message : String(err) });
  } catch {
    // sonner not available: nothing else to tell the user with
  }
}

/** Shared inline input for rename/create operations */
function InlineInput({
  x, y, value, label, onChange, onSubmit, onClose,
}: {
  x: number; y: number; value: string; label: string;
  onChange: (v: string) => void; onSubmit: () => void; onClose: () => void;
}) {
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setTimeout(() => inputRef.current?.focus(), 50);
  }, []);

  return (
    <div role="presentation" className="fixed inset-0 z-(--z-popover)" onClick={onClose}>
      {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events -- only stops the click-away of the wrapper */}
      <div
        role="dialog"
        aria-label={label}
        className="absolute bg-background border border-border rounded-lg shadow-lg p-2"
        style={{ left: x, top: y }}
        onClick={(e) => e.stopPropagation()}
      >
        <p aria-hidden="true" className="text-caption text-muted-foreground mb-1">{label}</p>
        <input
          ref={inputRef}
          value={value}
          aria-label={label}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") onSubmit();
            if (e.key === "Escape") onClose();
          }}
          className="w-40 px-2 py-1 text-xs rounded-sm border border-control bg-secondary text-foreground outline-hidden focus:border-primary"
        />
      </div>
    </div>
  );
}

export function FileContextMenu({
  x,
  y,
  targetPath,
  isDirectory,
  onClose,
  multiPaths,
}: ContextMenuProps) {
  const { t } = useTranslation();
  const revealKey = revealLabelKey(usePlatform());
  const [renaming, setRenaming] = useState(false);
  const [newName, setNewName] = useState("");
  const [creating, setCreating] = useState<"file" | "folder" | null>(null);
  const [createName, setCreateName] = useState("");

  const isMulti = !!multiPaths && multiPaths.length > 1;

  const parentDir = isDirectory ? targetPath : getFolderPath(targetPath);
  const fileName = getFileName(targetPath);

  const handleNewFile = () => {
    setCreating("file");
    setCreateName(t("sidebar.defaultFileName"));
  };

  const handleNewFolder = () => {
    setCreating("folder");
    setCreateName(t("sidebar.defaultFolderName"));
  };

  const handleRename = () => {
    setRenaming(true);
    setNewName(fileName);
  };

  const handleTogglePin = () => {
    useAppStore.getState().togglePinnedFile(targetPath);
    onClose();
  };

  const handlePinMulti = () => {
    if (!multiPaths) return;
    const { togglePinnedFile, settings } = useAppStore.getState();
    // The menu says «pin»: those already pinned stay.
    for (const p of multiPaths.filter((path) => !settings.pinnedFiles.includes(path))) {
      togglePinnedFile(p);
    }
    onClose();
  };

  const handleDuplicate = async () => {
    try {
      // `.gitignore` is all name: it has no extension.
      const base = stripExtension(fileName);
      const extension = fileName.slice(base.length);
      let copies = 0;
      let newPath: string;
      do {
        const name = t(copies ? "fileMenu.copyNameN" : "fileMenu.copyName", { name: base, n: copies + 1 });
        newPath = joinPath(getFolderPath(targetPath), name + extension);
        copies++;
      } while (await fileExists(newPath));

      // Byte for byte: it may be a picture, or a text that is not UTF-8.
      await copyFile(targetPath, newPath);
      await refreshTree();
    } catch (err) {
      console.error("Duplicate failed:", err);
      void errorToast(t("fileMenu.duplicateFailed"), err);
    }
    onClose();
  };

  // The keyboard (and no-drag) route to what dropping a row on a folder does.
  const handleMoveTo = async () => {
    onClose();
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const destination = await open({
        directory: true,
        defaultPath: useAppStore.getState().currentFolder ?? undefined,
        title: t("sidebar.contextMenu.moveToTitle", { name: fileName }),
      });
      if (typeof destination !== "string") return;
      // Already there, or into itself: nothing to move.
      if (destination === getFolderPath(targetPath) || destination === targetPath) return;
      await registerTrustedScope(destination);
      await moveIntoFolder(targetPath, destination);
    } catch (err) {
      console.error("Move failed:", err);
      void errorToast(t("fileMenu.moveFailed"), err);
    }
  };

  const handleReveal = async () => {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("reveal_path", { path: targetPath });
    } catch (err) {
      console.error("Reveal failed:", err);
      void errorToast(t("fileMenu.revealFailed"), err);
    }
    onClose();
  };

  const handleDelete = async () => {
    onClose();
    try {
      const { ask } = await import("@tauri-apps/plugin-dialog");
      const confirmed = await ask(
        t("fileMenu.trashConfirm", { defaultValue: "Move “{{name}}” to the Trash?", name: fileName }),
        {
          title: "Lettera",
          kind: "warning",
          okLabel: t("fileMenu.moveToTrash", "Move to Trash"),
          cancelLabel: t("common.cancel", "Cancel"),
        },
      );
      if (!confirmed) return;
      try {
        await deletePath(targetPath);
      } catch (err) {
        if (err !== NO_TRASH) throw err;
        const forever = await ask(t("fileMenu.noTrashConfirm", { name: fileName }), {
          title: "Lettera",
          kind: "warning",
          okLabel: t("fileMenu.deleteForever"),
          cancelLabel: t("common.cancel", "Cancel"),
        });
        if (!forever) return;
        await deletePathPermanently(targetPath);
        useAppStore.getState().closeDeletedTabs(targetPath);
        await refreshTree();
        return;
      }
      useAppStore.getState().closeDeletedTabs(targetPath);
      await refreshTree();
      const { toast } = await import("sonner");
      toast.success(t("fileMenu.movedToTrash", "Moved to Trash"), { description: fileName });
    } catch (err) {
      console.error("Delete failed:", err);
      void errorToast(t("fileMenu.deleteFailed"), err);
    }
  };

  const handleDeleteMulti = async () => {
    if (!multiPaths) return;
    onClose();
    try {
      const { ask } = await import("@tauri-apps/plugin-dialog");
      const confirmed = await ask(
        t("fileMenu.trashConfirmMulti", { defaultValue: "Move {{count}} items to the Trash?", count: multiPaths.length }),
        {
          title: "Lettera",
          kind: "warning",
          okLabel: t("fileMenu.moveToTrash", "Move to Trash"),
          cancelLabel: t("common.cancel", "Cancel"),
        },
      );
      if (!confirmed) return;
      const failed: string[] = [];
      const withoutTrash: string[] = [];
      const deleteAll = async (paths: string[], remove: (path: string) => Promise<void>) => {
        for (const p of paths) {
          try {
            await remove(p);
            useAppStore.getState().closeDeletedTabs(p);
          } catch (err) {
            if (err === NO_TRASH) {
              withoutTrash.push(p);
              continue;
            }
            console.error("Delete failed for", p, err);
            failed.push(getFileName(p));
          }
        }
      };
      await deleteAll(multiPaths, deletePath);
      if (withoutTrash.length > 0) {
        const forever = await ask(t("fileMenu.noTrashConfirmMulti", { count: withoutTrash.length }), {
          title: "Lettera",
          kind: "warning",
          okLabel: t("fileMenu.deleteForever"),
          cancelLabel: t("common.cancel", "Cancel"),
        });
        if (forever) await deleteAll([...withoutTrash], deletePathPermanently);
      }
      await refreshTree();
      const { toast } = await import("sonner");
      if (failed.length === 0 && withoutTrash.length === multiPaths.length) return;
      if (failed.length === 0) {
        toast.success(t("fileMenu.movedToTrash", "Moved to Trash"));
      } else {
        toast.error(t("fileMenu.deleteSomeFailed", { count: failed.length }), {
          description: failed.join(", "),
        });
      }
    } catch (err) {
      console.error("Delete failed:", err);
      void errorToast(t("fileMenu.deleteFailed"), err);
    }
  };

  const submitRename = async () => {
    const newPath = renamedEntryPath(targetPath, newName, isDirectory);
    if (!newName.trim() || newPath === targetPath) {
      setRenaming(false);
      return;
    }
    try {
      await renamePath(targetPath, newPath);
      await refreshTree();
      useAppStore.getState().renameTabPath(targetPath, newPath);
    } catch (err) {
      // Keep the field open so the name can be fixed.
      console.error("Rename failed:", err);
      void errorToast(t("fileMenu.renameFailed", { name: newName }), err);
      return;
    }
    onClose();
  };

  const submitCreate = async () => {
    if (!createName.trim()) {
      setCreating(null);
      return;
    }
    try {
      const newPath = newEntryPath(parentDir, createName, creating === "folder");
      if (creating === "folder") {
        await createDirectory(newPath);
      } else {
        const { createFile } = await import("@/lib/tauri");
        await createFile(newPath);
      }
      await refreshTree();
    } catch (err) {
      // Keep the field open so the name can be fixed.
      console.error("Create failed:", err);
      void errorToast(t("fileMenu.createFailed", { name: createName }), err);
      return;
    }
    onClose();
  };

  if (renaming) {
    return (
      <InlineInput
        x={x} y={y}
        value={newName}
        label={t("sidebar.contextMenu.renameLabel")}
        onChange={setNewName}
        onSubmit={submitRename}
        onClose={onClose}
      />
    );
  }

  if (creating) {
    return (
      <InlineInput
        x={x} y={y}
        value={createName}
        label={creating === "folder" ? t("sidebar.contextMenu.newFolderName") : t("sidebar.contextMenu.newFileName")}
        onChange={setCreateName}
        onSubmit={submitCreate}
        onClose={onClose}
      />
    );
  }

  const isPinned = useAppStore.getState().settings.pinnedFiles.includes(targetPath);

  let items: PointContextMenuItem[];

  if (isMulti) {
    // Only operations with straightforward per-path semantics.
    items = [
      {
        key: "delete",
        label: `${t("sidebar.contextMenu.delete")} (${multiPaths!.length})`,
        icon: <Trash2 size={13} aria-hidden="true" />,
        onSelect: () => void handleDeleteMulti(),
        danger: true,
      },
      {
        key: "pin",
        label: t("sidebar.contextMenu.pin"),
        icon: <Pin size={13} aria-hidden="true" />,
        onSelect: handlePinMulti,
      },
    ];
  } else {
    items = [
      { key: "new-file", label: t("sidebar.contextMenu.newFile"), icon: <FilePlus size={13} aria-hidden="true" />, onSelect: handleNewFile },
      { key: "new-folder", label: t("sidebar.contextMenu.newFolder"), icon: <FolderPlus size={13} aria-hidden="true" />, onSelect: handleNewFolder },
      ...(!isDirectory
        ? [{ key: "duplicate", label: t("sidebar.contextMenu.duplicate"), icon: <Copy size={13} aria-hidden="true" />, onSelect: () => void handleDuplicate() }]
        : []),
      { key: "reveal", label: t(revealKey), icon: <ExternalLink size={13} aria-hidden="true" />, onSelect: () => void handleReveal() },
      ...(!isDirectory
        ? [
            {
              key: "pin",
              label: isPinned ? t("sidebar.contextMenu.unpin") : t("sidebar.contextMenu.pin"),
              icon: isPinned ? <PinOff size={13} aria-hidden="true" /> : <Pin size={13} aria-hidden="true" />,
              onSelect: handleTogglePin,
            },
          ]
        : []),
      { key: "move", label: t("sidebar.contextMenu.moveTo"), icon: <FolderInput size={13} aria-hidden="true" />, onSelect: () => void handleMoveTo() },
      { key: "rename", label: t("sidebar.contextMenu.rename"), icon: <Pencil size={13} aria-hidden="true" />, onSelect: handleRename },
      { key: "delete", label: t("sidebar.contextMenu.delete"), icon: <Trash2 size={13} aria-hidden="true" />, onSelect: () => void handleDelete(), danger: true, separatorBefore: true },
    ];
  }

  return (
    <PointContextMenu
      x={x}
      y={y}
      items={items}
      label={t("sidebar.contextMenu.label")}
      onClose={onClose}
    />
  );
}
