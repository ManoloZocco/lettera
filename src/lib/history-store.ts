/**
 * Writing and reading version history on disk.
 *
 * The policy lives in `history.ts`; this is the part that touches files. It is
 * called from the same door every save goes through, so a version is kept when
 * the document settles rather than on a timer of its own.
 */

import {
  atomicWriteFile,
  createDirectory,
  deletePathPermanently,
  readDirectory,
  readFile,
  registerTrustedScope,
} from "@/lib/tauri";
import { getFolderPath, joinPath } from "@/lib/path-utils";
import { getDesktopPlatform } from "@/lib/platform";
import {
  CHANGE_THRESHOLD_CHARS,
  IDLE_BEFORE_VERSION_MS,
  changedChars,
  formatVersionName,
  historyDirForKey,
  parseVersionName,
  restoredVersionContent,
  versionsToPurge,
} from "@/lib/history";
import { vaultPathForKey, vaultSyncKey } from "@/lib/vault-sync";
import { holdsActiveTab } from "@/lib/shown-tab";

/** One kept state of a document. */
export interface DocumentVersion {
  /** File name, which is also the moment it was taken. */
  name: string;
  date: Date;
  path: string;
}

/** The text the last version holds, per key, and when it was written. */
const lastVersion = new Map<string, { text: string; at: number }>();

/** Pending idle timers, per key. */
const pending = new Map<string, ReturnType<typeof setTimeout>>();

/** Test seam: forget everything this module remembers between documents. */
export function resetVersionHistory() {
  pending.forEach((timer) => clearTimeout(timer));
  pending.clear();
  lastVersion.clear();
}

async function isCaseInsensitive(): Promise<boolean> {
  return (await getDesktopPlatform().catch(() => "linux")) !== "linux";
}

/** The absolute directory holding one document's versions. */
async function historyPathForFile(filePath: string): Promise<string | null> {
  const { useAppStore } = await import("@/stores/app-store");
  const { vaultFolder } = useAppStore.getState().settings;
  if (!vaultFolder) return null;

  const key = vaultSyncKey(vaultFolder, filePath, await isCaseInsensitive());
  if (!key) return null;

  const relative = historyDirForKey(key);
  return relative ? vaultPathForKey(vaultFolder, relative) : null;
}

/**
 * Note that a document was saved, and keep a version of it when it is worth
 * keeping.
 *
 * A large change is kept immediately; a small one waits for the document to
 * sit still for a minute, and the wait restarts on every further save. That is
 * what keeps the history to considered states instead of keystrokes.
 */
export async function recordVersion(filePath: string, content: string): Promise<void> {
  try {
    const { useAppStore } = await import("@/stores/app-store");
    const { vaultFolder, versionHistory } = useAppStore.getState().settings;
    if (!versionHistory || !vaultFolder) return;

    const key = vaultSyncKey(vaultFolder, filePath, await isCaseInsensitive());
    if (!key) return;

    const known = lastVersion.get(key);
    const distance = known ? changedChars(known.text, content) : content.length;
    if (distance === 0) return;

    const existing = pending.get(key);
    if (existing) clearTimeout(existing);

    if (distance >= CHANGE_THRESHOLD_CHARS) {
      await writeVersion(key, filePath, content);
      return;
    }

    pending.set(
      key,
      setTimeout(() => {
        pending.delete(key);
        void writeVersion(key, filePath, content);
      }, IDLE_BEFORE_VERSION_MS),
    );
  } catch (err) {
    console.warn("[History] Could not keep a version:", err);
  }
}

/** Keep a version at once: the text is about to be replaced by one that is not the user's. */
export async function keepVersion(filePath: string, content: string): Promise<void> {
  const { useAppStore } = await import("@/stores/app-store");
  const { vaultFolder, versionHistory } = useAppStore.getState().settings;
  if (!versionHistory || !vaultFolder) return;
  const key = vaultSyncKey(vaultFolder, filePath, await isCaseInsensitive());
  if (key) await writeVersion(key, filePath, content);
}

async function writeVersion(key: string, filePath: string, content: string): Promise<void> {
  try {
    const directory = await historyPathForFile(filePath);
    if (!directory) return;

    await createDirectory(directory);
    await atomicWriteFile(joinPath(directory, formatVersionName(new Date())), content);
    lastVersion.set(key, { text: content, at: Date.now() });

    await pruneVersions(directory);
  } catch (err) {
    console.warn("[History] Could not write the version:", err);
  }
}

/** Apply the tiered retention to one document's history folder. */
async function pruneVersions(directory: string): Promise<void> {
  try {
    const entries = await readDirectory(directory);
    const names = entries.filter((entry) => !entry.isDirectory).map((entry) => entry.name);

    await Promise.allSettled(
      versionsToPurge(names).map((name) => deletePathPermanently(joinPath(directory, name))),
    );
  } catch {
    // A history folder that cannot be read is not worth interrupting a save.
  }
}

/** Every kept version of a document, newest first. */
export async function listVersions(filePath: string): Promise<DocumentVersion[]> {
  const directory = await historyPathForFile(filePath);
  if (!directory) return [];

  try {
    const { useAppStore } = await import("@/stores/app-store");
    await registerTrustedScope(useAppStore.getState().settings.vaultFolder);
    const entries = await readDirectory(directory);

    return entries
      .filter((entry) => !entry.isDirectory)
      .map((entry) => ({ name: entry.name, date: parseVersionName(entry.name), path: joinPath(directory, entry.name) }))
      .filter((entry): entry is DocumentVersion => entry.date !== null)
      .sort((a, b) => b.date.getTime() - a.date.getTime());
  } catch {
    // No history for this document yet.
    return [];
  }
}

/** The text one version holds. */
export async function readVersion(version: DocumentVersion): Promise<string> {
  return readFile(version.path);
}

/**
 * Put a version back into the document.
 *
 * The current text is kept as a version of its own first, so restoring is a
 * step forward in the history rather than a hole in it: change your mind and
 * the state you just left is still there.
 */
export async function restoreVersion(
  filePath: string,
  version: DocumentVersion,
  currentContent: string,
): Promise<string> {
  const { useAppStore } = await import("@/stores/app-store");
  const { vaultFolder } = useAppStore.getState().settings;
  const key = vaultSyncKey(vaultFolder, filePath, await isCaseInsensitive());

  if (key) {
    // Straight to disk, bypassing the "is it worth it" question: this state is
    // about to be replaced, so it is now or never.
    await writeVersion(key, filePath, currentContent);
  }

  return readVersion(version);
}

/**
 * Puts a restored version in the open document `filePath`: the frontmatter
 * goes back to its tab, the body to every editor showing it. The editors only
 * reload on a tab switch, so the text is pushed into them, without emitting
 * an update so it does not count as words written. The tab is left unsaved,
 * which arms the auto-save.
 */
export async function applyRestoredVersion(filePath: string, markdown: string): Promise<void> {
  const { useAppStore, isCodeTab, findTabInPanes, generateTabId, mirrorActivePane } = await import("@/stores/app-store");

  // A code file is text, not Markdown: the version goes back exactly as it
  // was kept, into the code view as an edit (undo can take it back), or into
  // the tab when no view shows it.
  const codeTabs = useAppStore.getState().panes.flatMap((pane) =>
    pane.tabs.filter((tab) => tab.path === filePath && isCodeTab(tab)),
  );
  if (codeTabs.length > 0) {
    const { codeViewFor } = await import("@/lib/code-view-registry");
    const hidden = new Set<string>();
    for (const tab of codeTabs) {
      const view = codeViewFor(tab.id);
      if (view) view.replaceText(markdown);
      else hidden.add(tab.id);
    }
    if (hidden.size > 0) {
      useAppStore.setState((s) => ({
        panes: s.panes.map((pane) => ({
          ...pane,
          tabs: pane.tabs.map((t) => (hidden.has(t.id) ? { ...t, content: markdown, isUnsaved: true } : t)),
        })) as typeof s.panes,
      }));
    }
    return;
  }

  // Cards: their view reads the document only when it opens, so the restored
  // tab gets a new id, which opens it again. A version from before the cards
  // turns the tab into rich text, which the rest of this function fills in.
  if (findTabInPanes(useAppStore.getState(), (t) => t.path === filePath && t.isCardMode === true)) {
    const { isCardModeDocument } = await import("@/components/card-mode/useCardDocument");
    const isCardMode = isCardModeDocument(markdown);
    useAppStore.setState((s) => {
      const panes = s.panes.map((pane) => {
        let { activeTabId } = pane;
        const tabs = pane.tabs.map((tab) => {
          if (tab.path !== filePath || !tab.isCardMode) return tab;
          const id = generateTabId();
          if (activeTabId === tab.id) activeTabId = id;
          return { ...tab, id, content: isCardMode ? markdown : "", isCardMode, isUnsaved: true };
        });
        return { tabs, activeTabId };
      }) as typeof s.panes;
      return mirrorActivePane(panes, s.activePaneIndex);
    });
  }

  const store = useAppStore.getState();
  // By path, not the active tab: while the version was read from disk the user
  // may have gone to another one, which must not receive this text.
  const found = findTabInPanes(store, (t) => t.path === filePath && t.kind === undefined && !t.isCardMode);
  if (!found) return;
  const { html, frontmatter } = restoredVersionContent(markdown, getFolderPath(filePath));
  store.updateTab(found.tab.id, { content: html, frontmatter, isUnsaved: true }, { syncMatchingPath: true });
  const after = useAppStore.getState();
  after.panes.forEach((pane, idx) => {
    const activeTab = pane.tabs.find((t) => t.id === pane.activeTabId);
    const editor = after.editorsByPane[idx as 0 | 1];
    if (!editor || activeTab?.path !== filePath || activeTab.isCardMode) return;
    // A view still on the tab being left loads the restored text when it swaps.
    if (holdsActiveTab(editor, activeTab.id)) editor.commands.setContent(html, { emitUpdate: false });
  });
}
