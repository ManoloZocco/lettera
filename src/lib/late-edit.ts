import type { Editor } from "@tiptap/core";
import { DOMParser } from "@tiptap/pm/model";
import { EditorState, type Transaction } from "@tiptap/pm/state";
import { useAppStore } from "@/stores/app-store";
import { documentHtml } from "@/lib/document-html";
import { flushEditorContent } from "@/lib/editor-content-flush";
import { shownTabId } from "@/lib/shown-tab";
import { findTab } from "@/lib/tab-text";

export interface Range {
  from: number;
  to: number;
}

/** The file of the document `editor` shows, or null when it shows no tab. */
export function documentPathOf(editor: Editor): string | null {
  const tabId = shownTabId(editor);
  return (tabId && findTab(tabId)?.path) || null;
}

/**
 * Whether what is written in `editor` now goes in `tabId`, a tab it was showing
 * earlier (null for an editor outside the tabs). For a moment after a tab
 * change the view still shows the old tab, but nothing it receives is kept.
 */
export function isStillOn(editor: Editor, tabId: string | null): boolean {
  if (editor.isDestroyed || shownTabId(editor) !== tabId) return false;
  return tabId === null || useAppStore.getState().panes.some((pane) => pane.activeTabId === tabId);
}

/**
 * Waits for `work` (a picture being saved, a file being chosen), then edits the
 * document `editor` shows now, at `range`: the same document, even if the user
 * has gone to another tab meanwhile, and the same place, even if more was typed
 * before it. `work` that gives null leaves the document as it is. Returns
 * whether the document changed on screen.
 */
export async function editWhenReady<T>(
  editor: Editor,
  range: Range,
  work: Promise<T | null>,
  edit: (tr: Transaction, value: T, range: Range) => void,
): Promise<boolean> {
  const tabId = shownTabId(editor);
  let place = range;
  const follow = ({ transaction, appendedTransactions }: { transaction: Transaction; appendedTransactions: Transaction[] }) => {
    if (shownTabId(editor) !== tabId) return;
    for (const { mapping } of [transaction, ...appendedTransactions]) {
      place = { from: mapping.map(place.from), to: mapping.map(place.to) };
    }
  };

  editor.on("transaction", follow);
  let value: T | null;
  try {
    value = await work;
  } finally {
    editor.off("transaction", follow);
  }
  if (value === null) return false;

  if (isStillOn(editor, tabId)) {
    const { tr } = editor.state;
    edit(tr, value, place);
    editor.view.dispatch(tr);
    return true;
  }

  // Not on screen: its text is in the store, once the view has handed it over.
  flushEditorContent();
  const tab = tabId && findTab(tabId);
  if (!tab || tab.kind !== undefined || tab.isCardMode) return false;
  const body = document.createElement("div");
  body.innerHTML = tab.content;
  const { tr } = EditorState.create({ doc: DOMParser.fromSchema(editor.schema).parse(body) });
  const end = tr.doc.content.size;
  edit(tr, value, { from: Math.min(place.from, end), to: Math.min(place.to, end) });
  useAppStore.getState().updateTab(tab.id, { content: documentHtml(tr.doc), isUnsaved: true }, { syncMatchingPath: true });
  return false;
}
