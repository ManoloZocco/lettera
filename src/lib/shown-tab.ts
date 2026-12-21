import type { Editor } from "@tiptap/core";

/**
 * The tab each rich-text editor holds. On a tab switch it lags behind the
 * pane's `activeTabId`: until the swap has run, the view still shows the tab
 * being left, and its text is not the active tab's.
 */
const shownTabs = new WeakMap<Editor, string>();

/** Null before the editor's first tab effect. */
export function shownTabId(editor: Editor): string | null {
  return shownTabs.get(editor) ?? null;
}

export function setShownTabId(editor: Editor, tabId: string): void {
  shownTabs.set(editor, tabId);
}

/**
 * Whether the view of `editor` holds `tabId`, the active tab of its pane.
 * Before the first tab effect it does: it was made for that tab.
 */
export function holdsActiveTab(editor: Editor, tabId: string): boolean {
  return (shownTabId(editor) ?? tabId) === tabId;
}
