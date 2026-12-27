import type { Editor } from "@tiptap/core";
import { isStillOn } from "@/lib/late-edit";
import { useAppStore, type Tab } from "@/stores/app-store";

/** Time for a tab just opened to take the caret and its own scroll place. */
const FIRST_MS = 220;
const EVERY_MS = 50;
/** Then the document could not be shown: the view would keep the one of before for ever. */
const MOST_LOOKS = 200;

/** The tab in front that has the file at `path`, and its pane: the one in use first. */
export function tabShowing(path: string): { paneIndex: 0 | 1; tab: Tab } | null {
  const { panes, activePaneIndex } = useAppStore.getState();
  for (const paneIndex of activePaneIndex === 0 ? ([0, 1] as const) : ([1, 0] as const)) {
    const { tabs, activeTabId } = panes[paneIndex];
    const tab = tabs.find((t) => t.id === activeTabId);
    if (tab?.path === path) return { paneIndex, tab };
  }
  return null;
}

/**
 * Runs `run` on the editor that shows the file at `path`, once it does: after
 * a tab change the view keeps the document of before for a while, a long one
 * with a big file. Never, if the user goes to another tab meanwhile or the tab
 * has another view: code, preview, cards.
 */
export function whenShown(path: string, run: (editor: Editor) => void): void {
  let looks = 0;
  const look = () => {
    const shown = tabShowing(path);
    if (!shown || shown.tab.kind !== undefined || shown.tab.isCardMode) return;
    const editor = useAppStore.getState().editorsByPane[shown.paneIndex];
    if (editor && isStillOn(editor, shown.tab.id)) run(editor);
    else if (++looks < MOST_LOOKS) setTimeout(look, EVERY_MS);
  };
  setTimeout(look, FIRST_MS);
}
