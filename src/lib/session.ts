/**
 * Session persistence: remembers open tabs, split layout, workspace folder
 * and sidebar state across app restarts (session.json in the config dir).
 *
 * Only tabs backed by a real file are persisted — their content is reloaded
 * from disk on restore, so the session file stays tiny and never goes stale.
 */
import { isPreviewTab, type useAppStore, type SplitMode } from "@/stores/app-store";
import { NEW_FILE, joinPath } from "@/lib/path-utils";
import { getConfigDir, saveJsonFile } from "@/lib/tauri";

export const SESSION_FILE = "session.json";

export interface PersistedPane {
  /** Absolute paths of the files open in this pane, in tab order. */
  paths: string[];
  /** Path of the pane's active tab (must be one of `paths`). */
  activePath: string | null;
}

export interface PersistedSession {
  version: 1;
  currentFolder: string | null;
  sidebarOpen: boolean;
  splitMode: SplitMode;
  splitRatio: number;
  activePaneIndex: 0 | 1;
  panes: [PersistedPane, PersistedPane];
}

type AppState = ReturnType<typeof useAppStore.getState>;

export function buildSessionSnapshot(state: AppState): PersistedSession {
  const panes = state.panes.map((pane) => {
    // Preview tabs are not saved: the code tab they render is, and reopens as its rich tab.
    const tabs = pane.tabs.filter((t) => !isPreviewTab(t));
    const paths = tabs.map((t) => t.path).filter((p) => p !== NEW_FILE);
    const activeTab = tabs.find((t) => t.id === pane.activeTabId);
    const activePath =
      activeTab && activeTab.path !== NEW_FILE ? activeTab.path : (paths[0] ?? null);
    return { paths, activePath };
  }) as [PersistedPane, PersistedPane];

  return {
    version: 1,
    currentFolder: state.currentFolder,
    sidebarOpen: state.sidebarOpen,
    splitMode: state.splitMode,
    splitRatio: state.splitRatio,
    activePaneIndex: state.activePaneIndex,
    panes,
  };
}

export function isValidSession(value: unknown): value is PersistedSession {
  if (!value || typeof value !== "object") return false;
  const s = value as Partial<PersistedSession>;
  return (
    s.version === 1 &&
    Array.isArray(s.panes) &&
    s.panes.length === 2 &&
    s.panes.every(
      (p) => p && Array.isArray(p.paths) && p.paths.every((x) => typeof x === "string"),
    )
  );
}

/** A session worth restoring has at least one file in some pane. */
export function sessionHasContent(session: PersistedSession): boolean {
  return session.panes.some((p) => p.paths.length > 0);
}

/** Writes the session snapshot immediately (used by the close guard before quit). */
/** The session last written, to skip the writes that would not change it. */
let lastWritten: string | null = null;

/** Writes session.json now (before quitting or installing an update). */
export async function persistSessionNow(state: AppState): Promise<void> {
  const snapshot = buildSessionSnapshot(state);
  const dir = await getConfigDir();
  await saveJsonFile(joinPath(dir, SESSION_FILE), snapshot);
  lastWritten = JSON.stringify(snapshot);
}

/**
 * Writes session.json unless it would not change. The panes change on every
 * content sync while the user types, but the session (which files are open,
 * and where) rarely does.
 */
export async function persistSessionIfChanged(state: AppState): Promise<void> {
  if (JSON.stringify(buildSessionSnapshot(state)) === lastWritten) return;
  await persistSessionNow(state);
}
