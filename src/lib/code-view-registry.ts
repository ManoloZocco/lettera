import type { ChangeSet, Text } from "@codemirror/state";

/**
 * The live code views, one per pane at most.
 *
 * A code tab's text lives in CodeMirror while it is shown; the store's
 * `tab.content` is only refreshed on save and on unmount. Saves, menu commands
 * and workspace search reach the live view through here instead of reading a
 * stale copy, the way TipTap tabs go through the pane's editor.
 */

export interface CodeViewHandle {
  getText(): string;
  undo(): void;
  redo(): void;
  openSearch(replace: boolean): void;
  gotoLine(): void;
  revealLine(line: number): void;
  /** Replaces the whole text as an edit: the tab turns unsaved, undo can take it back. */
  replaceText(text: string): void;
  /** Makes an edit of the view of the same file in the other pane, that has `doc` now. Undo leaves it to that view. */
  follow?(changes: ChangeSet, doc: Text): void;
  setReadOnly(readOnly: boolean): void;
}

const views: [{ tabId: string; handle: CodeViewHandle } | null, { tabId: string; handle: CodeViewHandle } | null] = [null, null];
const pendingReveals = new Map<string, number>();
const textListeners = new Map<string, Set<() => void>>();
const scrollListeners = new Map<string, Set<(topLine: number, totalLines: number) => void>>();

export function registerCodeView(paneIndex: 0 | 1, tabId: string, handle: CodeViewHandle): () => void {
  const entry = { tabId, handle };
  views[paneIndex] = entry;
  return () => {
    if (views[paneIndex] === entry) views[paneIndex] = null;
  };
}

export function getCodeView(paneIndex: 0 | 1): { tabId: string; handle: CodeViewHandle } | null {
  return views[paneIndex];
}

/** The mounted view showing `tabId`, or null when none shows it. */
export function codeViewFor(tabId: string): CodeViewHandle | null {
  return views.find((v) => v?.tabId === tabId)?.handle ?? null;
}

/** Every mounted code view. */
export function liveCodeViews(): CodeViewHandle[] {
  return views.flatMap((v) => (v ? [v.handle] : []));
}

/** The text of the mounted view showing `tabId`, or null when none shows it. */
export function liveCodeText(tabId: string): string | null {
  return codeViewFor(tabId)?.getText() ?? null;
}

/** Adds `listener` to the set of `tabId` in `table`; the returned function removes only it. */
function addListener<A extends unknown[]>(
  table: Map<string, Set<(...args: A) => void>>,
  tabId: string,
  listener: (...args: A) => void,
): () => void {
  let listeners = table.get(tabId);
  if (!listeners) {
    listeners = new Set();
    table.set(tabId, listeners);
  }
  listeners.add(listener);
  return () => {
    const current = table.get(tabId);
    if (!current) return;
    current.delete(listener);
    if (current.size === 0) table.delete(tabId);
  };
}

/** Calls every listener of `tabId` in `table` with `args`. A listener that throws does not stop the others. */
function emitToListeners<A extends unknown[]>(
  table: Map<string, Set<(...args: A) => void>>,
  tabId: string,
  args: A,
  name: string,
): void {
  const listeners = table.get(tabId);
  if (!listeners || listeners.size === 0) return;
  for (const listener of [...listeners]) {
    try {
      listener(...args);
    } catch (error) {
      console.error(`${name} listener failed:`, error);
    }
  }
}

/**
 * Calls `listener` each time the code view showing `tabId` changes its
 * document. The listener reads the text itself, with liveCodeText, when it
 * needs it. Returns a function that removes only this listener.
 */
export function onCodeTextChange(tabId: string, listener: () => void): () => void {
  return addListener(textListeners, tabId, listener);
}

/**
 * Called by CodeView on every document change. A listener that throws does not stop the others.
 */
export function notifyCodeTextChange(tabId: string): void {
  emitToListeners(textListeners, tabId, [], "Code text");
}

/** Calls `listener` with the first visible line (1-based) and the line count when the code view showing `tabId` scrolls. */
export function onCodeScroll(tabId: string, listener: (topLine: number, totalLines: number) => void): () => void {
  return addListener(scrollListeners, tabId, listener);
}

/** Called by CodeView on scroll. A listener that throws does not stop the others. */
export function notifyCodeScroll(tabId: string, topLine: number, totalLines: number): void {
  emitToListeners(scrollListeners, tabId, [topLine, totalLines], "Code scroll");
}

/** Asks the code view that will show `path` to put the cursor on `line` once mounted. */
export function setPendingReveal(path: string, line: number): void {
  pendingReveals.set(path, line);
}

export function takePendingReveal(path: string): number | null {
  const line = pendingReveals.get(path);
  if (line === undefined) return null;
  pendingReveals.delete(path);
  return line;
}
