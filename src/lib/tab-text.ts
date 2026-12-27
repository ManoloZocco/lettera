import type { Editor } from "@tiptap/core";
import { findTabInPanes, isCodeTab, sharesFileWith, useAppStore, type Tab } from "@/stores/app-store";
import { getCodeView, liveCodeText, type CodeViewHandle } from "@/lib/code-view-registry";
import { documentHtml } from "@/lib/document-html";
import { flushEditorContent } from "@/lib/editor-content-flush";
import { composeMarkdownFile, htmlToMarkdown } from "@/lib/markdown";
import type { DocumentSource } from "@/lib/markdown-rust";
import { shownTabId } from "@/lib/shown-tab";

/**
 * The text of a tab, whatever the user is looking at. Saving takes time (the
 * file's date, a question, the write itself) and the active tab can change
 * meanwhile, so a save follows its tab by id, from the first step to the last.
 */

export function findTab(tabId: string): Tab | undefined {
  return findTabInPanes(useAppStore.getState(), (t) => t.id === tabId)?.tab;
}

/** The one of `views` that shows another tab with the file of tab `tabId`: what is written in one is in both. */
export function twinView<V extends { tabId: string }>(views: Iterable<V | null>, tabId: string): V | null {
  const tab = findTab(tabId);
  if (!tab) return null;
  for (const view of views) {
    const other = view && view.tabId !== tabId ? findTab(view.tabId) : undefined;
    if (other && sharesFileWith(other, tab)) return view;
  }
  return null;
}

/** The view of another code tab with the file of tab `tabId`, if one is on screen. */
export function codeTwin(tabId: string): CodeViewHandle | null {
  return twinView([getCodeView(0), getCodeView(1)], tabId)?.handle ?? null;
}

/** The rich-text view that holds `tab` now, if any. */
function viewHolding(tab: Tab): Editor | null {
  const state = useAppStore.getState();
  const found = findTabInPanes(state, (t) => t.id === tab.id);
  // The editor of a card holds that card, not the document.
  if (!found || isCodeTab(found.tab) || found.tab.isCardMode) return null;
  const view = state.editorsByPane[found.pane] ?? (found.pane === state.activePaneIndex ? state.editor : null);
  if (!view || view.isDestroyed) return null;
  return (shownTabId(view) ?? state.panes[found.pane].activeTabId) === tab.id ? view : null;
}

/**
 * The text of `tab` as it is now, even if `tab` was read a while ago (HTML, or
 * the raw text of a code tab): from the view that holds it, or from the store,
 * where a view writes its text when it leaves a tab.
 */
export function liveTabText(tab: Tab): string {
  const current = findTab(tab.id);
  if (!current) return tab.content;
  if (isCodeTab(current)) return liveCodeText(tab.id) ?? codeTwin(tab.id)?.getText() ?? current.content;
  const view = viewHolding(tab);
  return view ? documentHtml(view.state.doc) : current.content;
}

/**
 * The document of `tab` for a save: its text now, and the same document as the
 * JSON of the editor when a view or the tab still holds it.
 */
export function liveTabDocument(tab: Tab): DocumentSource {
  const view = viewHolding(tab);
  if (view) return { html: documentHtml(view.state.doc), json: view.state.doc.toJSON() as Record<string, unknown> };
  const { content, parsedDoc } = findTab(tab.id) ?? tab;
  return { html: content, json: parsedDoc?.html === content ? parsedDoc.json : undefined };
}

/**
 * The document of `tab` as its file holds it once saved, which is also how a
 * version keeps it: the raw text for a code tab or a card document, Markdown
 * with its frontmatter otherwise.
 */
export function documentFileText(tab: Tab): string {
  flushEditorContent();
  const text = liveTabText(tab);
  return isCodeTab(tab) || tab.isCardMode ? text : composeMarkdownFile(htmlToMarkdown(text), tab.frontmatter);
}

/**
 * Records that `text` of tab `tabId` reached the file `path`. A tab edited
 * while the file was being written stays unsaved, since those keys are not on
 * disk, and so does one whose file was renamed: its text went to the old name.
 * Returns whether the file holds all of the tab.
 */
export function markTabSaved(tabId: string, text: string, path: string): boolean {
  const tab = findTab(tabId);
  if (!tab) return true;
  if (tab.path !== path || liveTabText(tab) !== text) return false;
  useAppStore.getState().updateTab(tabId, { content: text, isUnsaved: false }, { syncMatchingPath: true });
  return true;
}
