import { toast } from "sonner";
import { Channel, invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import type { Editor } from "@tiptap/core";
import i18n from "@/i18n";
import { NEW_FILE, getFileName } from "@/lib/path-utils";
import { MAIN_WINDOW_LABEL } from "@/lib/settings-window";
import type { PaneState, UpdateChannel } from "@/stores/app-store";

const STABLE_CHANNEL = "stable" as const;

/**
 * Where an in-app update has got to. `checking`, `downloading` and
 * `installing` come from the native side (`UpdateEvent` in
 * src-tauri/src/commands/updates.rs); `saving` is added here while the open
 * documents are saved, and `restarting` right before the relaunch.
 */
export type UpdateProgress =
  | { type: "saving" }
  | { type: "checking" }
  | { type: "downloading"; version: string; downloaded: number; total: number | null }
  | { type: "installing"; version: string }
  | { type: "restarting"; version: string };

/** Share of the download done, in [0, 1]; null when it can't be measured. */
export function updateProgressFraction(progress: UpdateProgress): number | null {
  if (progress.type !== "downloading" || !progress.total) return null;
  return Math.min(1, progress.downloaded / progress.total);
}

function megabytes(bytes: number): string {
  return new Intl.NumberFormat(i18n.language, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  }).format(bytes / 1_048_576);
}

/** One line saying what the update is doing right now. */
export function describeUpdateProgress(progress: UpdateProgress): string {
  switch (progress.type) {
    case "saving":
      return i18n.t("update.saving");
    case "checking":
      return i18n.t("update.connecting");
    case "downloading": {
      const fraction = updateProgressFraction(progress);
      if (fraction === null) {
        return i18n.t("update.downloadingBytes", {
          version: progress.version,
          done: megabytes(progress.downloaded),
        });
      }
      return i18n.t("update.downloadingPercent", {
        version: progress.version,
        percent: Math.floor(fraction * 100),
        done: megabytes(progress.downloaded),
        total: megabytes(progress.total ?? 0),
      });
    }
    case "installing":
      return i18n.t("update.installing", { version: progress.version });
    case "restarting":
      return i18n.t("update.restarting");
  }
}

/**
 * Downloads and installs the newest build on `channel`, reporting each step
 * to `onProgress`, then relaunches. Resolves to null when there is nothing to
 * install; throws when the check, the download or the install fails, so the
 * caller decides how to show the error.
 */
export async function installUpdate(
  channel: UpdateChannel,
  onProgress: (progress: UpdateProgress) => void,
): Promise<string | null> {
  const events = new Channel<UpdateProgress>();
  events.onmessage = onProgress;
  const version = await invoke<string | null>("check_and_install_channel_update", {
    channel,
    onEvent: events,
  });
  if (!version) return null;
  onProgress({ type: "restarting", version });
  await relaunch();
  return version;
}

/**
 * Check-only flow for the menu and the About pane, reported through a single
 * toast. Returns the newer version on `channel`, or null. Installing is a
 * separate step the user starts from the update banner, because it restarts
 * the app.
 */
export async function checkForUpdates(opts?: { channel?: UpdateChannel }): Promise<string | null> {
  const toastId = toast.loading(i18n.t("update.connecting"));
  try {
    const version = await invoke<string | null>("check_channel_update_available", {
      channel: opts?.channel ?? STABLE_CHANNEL,
    });
    if (!version) {
      toast.success(i18n.t("update.upToDate"), { id: toastId });
      return null;
    }
    toast.success(i18n.t("update.available", { version }), { id: toastId });
    return version;
  } catch (e) {
    const message = e instanceof Error ? e.message : String(e);
    toast.error(i18n.t("update.failed", { message }), { id: toastId });
    return null;
  }
}

/**
 * Sent by the settings window, which has a store of its own, so that the
 * editor window shows its update banner.
 */
export const UPDATE_AVAILABLE_EVENT = "update://available";

export async function announceUpdateToEditor(version: string): Promise<void> {
  const { emitTo } = await import("@tauri-apps/api/event");
  await emitTo(MAIN_WINDOW_LABEL, UPDATE_AVAILABLE_EVENT, { version });
}

/**
 * Unsaved tabs a restart would affect. Untitled sheets have no file to be
 * saved to and are not kept across a restart; named documents can be saved
 * first. Card Mode documents are saved by their own view, out of reach of
 * the update: they are listed by file name, once per file, so the user can
 * be told which ones to save.
 */
export function unsavedWorkBeforeRestart(
  panes: readonly PaneState[],
): { untitled: number; named: number; cardMode: string[] } {
  let untitled = 0;
  let named = 0;
  const cardMode = new Map<string, string>();
  for (const pane of panes) {
    for (const tab of pane.tabs) {
      if (!tab.isUnsaved) continue;
      if (tab.path === NEW_FILE) untitled++;
      else if (tab.isCardMode) cardMode.set(tab.path, getFileName(tab.path));
      else named++;
    }
  }
  return { untitled, named, cardMode: [...cardMode.values()] };
}

/**
 * How `installUpdateSafely` ended. The ones that stop it name the documents
 * that did, by file name: the Card Mode ones to save, and those that could
 * not be saved, split into read-only ones and the others (both empty when a
 * document was left unsaved without an error).
 */
export type SafeInstallResult =
  | { status: "installed" | "none" | "blocked" | "cancelled" }
  | { status: "cardModeUnsaved"; documents: string[] }
  | { status: "saveFailed"; readOnly: string[]; others: string[] };

/**
 * Installs the newest build on `channel` without losing work. The relaunch
 * does not go through the window's close guard, so the saving happens here:
 * untitled sheets and unsaved Card Mode documents block the update, unsaved
 * documents are saved once the user agrees through `confirm`, and a save
 * that fails stops the update.
 * Progress is reported from the moment nothing more is asked of the user:
 * `saving` comes before the documents are saved (or `checking`, with none
 * to save).
 */
export async function installUpdateSafely(
  channel: UpdateChannel,
  onProgress: (progress: UpdateProgress) => void,
  confirm: (message: string) => Promise<boolean>,
): Promise<SafeInstallResult> {
  const { useAppStore } = await import("@/stores/app-store");
  const pending = unsavedWorkBeforeRestart(useAppStore.getState().panes);
  if (pending.untitled > 0) return { status: "blocked" };
  if (pending.cardMode.length > 0) return { status: "cardModeUnsaved", documents: pending.cardMode };
  if (pending.named > 0 && !(await confirm(i18n.t("update.saveBeforeRestart")))) return { status: "cancelled" };
  onProgress({ type: pending.named > 0 ? "saving" : "checking" });

  // From the save to the restart, anything typed would be lost (on Windows the
  // installer closes the app by itself): the editors stay read-only until the
  // app restarts, or until the flow stops short of it. A view that opens
  // meanwhile looks at isUpdating, and so does Card Mode.
  const { liveCodeViews } = await import("@/lib/code-view-registry");
  const setLocked = (isUpdating: boolean) => {
    useAppStore.setState({ isUpdating });
    const { editor, editorsByPane } = useAppStore.getState();
    const editors = [...new Set([...editorsByPane, editor])].filter((e): e is Editor => !!e && !e.isDestroyed);
    for (const e of editors) e.setEditable(!isUpdating, false);
    for (const view of liveCodeViews()) view.setReadOnly(isUpdating);
  };
  setLocked(true);
  let result: SafeInstallResult | null = null;
  try {
    if (pending.named > 0) {
      const { saveAllDocuments, isReadOnlyError } = await import("@/lib/tauri");
      const failures = await saveAllDocuments();
      if (failures.length > 0 || unsavedWorkBeforeRestart(useAppStore.getState().panes).named > 0) {
        const names = (readOnly: boolean) =>
          failures.filter((f) => isReadOnlyError(f.error) === readOnly).map((f) => getFileName(f.path));
        result = { status: "saveFailed", readOnly: names(true), others: names(false) };
        return result;
      }
    }
    // The session is written a second after each change: write it now, or
    // the restart could reopen an older set of tabs.
    const { persistSessionNow } = await import("@/lib/session");
    await persistSessionNow(useAppStore.getState()).catch(() => {});
    // Here every document has a file: one that has just got it must not come back as a draft.
    const { draftsOf, keepDrafts } = await import("@/lib/drafts");
    await keepDrafts(draftsOf(useAppStore.getState().panes));
    const version = await installUpdate(channel, onProgress);
    result = { status: version ? "installed" : "none" };
    return result;
  } finally {
    if (result?.status !== "installed") setLocked(false);
  }
}

/**
 * Silently checks if an update is available. Returns the version string if
 * found, null otherwise. Never throws — errors are swallowed silently.
 */
export async function silentCheckForUpdates(
  channel: UpdateChannel = "stable",
): Promise<string | null> {
  try {
    if (!isUpdaterAvailable()) return null;
    const version = await invoke<string | null>("check_channel_update_available", { channel });
    return version ?? null;
  } catch {
    return null;
  }
}

/** True when the updater plugin is reachable (i.e., we're in Tauri). */
function isUpdaterAvailable(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}
