import { createContext, useContext } from "react";
import type { FileEntry } from "@/stores/app-store";

export type SortMode =
  | "nameAsc"
  | "nameDesc"
  | "modifiedDesc"
  | "modifiedAsc"
  | "size";

export interface FileTreeCtxValue {
  sortMode: SortMode;
  /** Bumped by the "Collapse all" toolbar button. */
  collapseVersion: number;
  editingPath: string | null;
  setEditingPath: (p: string | null) => void;
  selectedSet: Set<string>;
  /** Called for clicks on file rows (handles plain/shift/mod-click selection). */
  onFileClick: (path: string, e: React.MouseEvent) => void;
  /** Called for right-click on any row. Return true to suppress default menu. */
  onRowContextMenu: (
    path: string,
    isDirectory: boolean,
    e: React.MouseEvent,
  ) => boolean;
}

export const FileTreeContext = createContext<FileTreeCtxValue | null>(null);

export function useFileTreeCtx(): FileTreeCtxValue | null {
  return useContext(FileTreeContext);
}

/** Sort a flat list of FileEntry according to the given mode. Non-destructive. */
export function sortEntries(
  entries: FileEntry[],
  mode: SortMode,
): FileEntry[] {
  const out = [...entries];
  const byName = (a: FileEntry, b: FileEntry) =>
    a.name.localeCompare(b.name, undefined, { sensitivity: "base" });

  switch (mode) {
    case "nameAsc":
      out.sort(byName);
      break;
    case "nameDesc":
      out.sort((a, b) => -byName(a, b));
      break;
    case "modifiedDesc":
      out.sort((a, b) => (b.modifiedAt ?? 0) - (a.modifiedAt ?? 0));
      break;
    case "modifiedAsc":
      out.sort((a, b) => (a.modifiedAt ?? 0) - (b.modifiedAt ?? 0));
      break;
    case "size":
      out.sort((a, b) => (b.size ?? 0) - (a.size ?? 0) || byName(a, b));
      break;
  }
  return out;
}
