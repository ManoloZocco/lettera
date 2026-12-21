import { findTabInPanes, isCodeTab, useAppStore, type Tab } from "@/stores/app-store";
import { liveCodeText } from "@/lib/code-view-registry";
import { documentHtml } from "@/lib/document-html";
import { shownTabId } from "@/lib/shown-tab";

/**
 * The text of a tab, whatever the user is looking at. Saving takes time (the
 * file's date, a question, the write itself) and the active tab can change
 * meanwhile, so a save follows its tab by id, from the first step to the last.
 */

export function findTab(tabId: string): Tab | undefined {
  return findTabInPanes(useAppStore.getState(), (t) => t.id === tabId)?.tab;
}

/**
 * The text of `tab` as it is now, even if `tab` was read a while ago (HTML, or
 * the raw text of a code tab): from the view that holds it, or from the store,
 * where a view writes its text when it leaves a tab.
 */
export function liveTabText(tab: Tab): string {
  const state = useAppStore.getState();
  const found = findTabInPanes(state, (t) => t.id === tab.id);
  if (!found) return tab.content;
  if (isCodeTab(found.tab)) return liveCodeText(tab.id) ?? found.tab.content;
  const view = state.editorsByPane[found.pane] ?? (found.pane === state.activePaneIndex ? state.editor : null);
  if (!view || view.isDestroyed) return found.tab.content;
  const held = shownTabId(view) ?? state.panes[found.pane].activeTabId;
  return held === tab.id ? documentHtml(view.state.doc) : found.tab.content;
}

/**
 * Records that `text` reached the file of tab `tabId`. A tab edited while the
 * file was being written stays unsaved: those keys are not on disk. Returns
 * whether the file holds all of the tab.
 */
export function markTabSaved(tabId: string, text: string): boolean {
  const tab = findTab(tabId);
  if (!tab) return true;
  if (liveTabText(tab) !== text) return false;
  useAppStore.getState().updateTab(tabId, { content: text, isUnsaved: false }, { syncMatchingPath: true });
  return true;
}
