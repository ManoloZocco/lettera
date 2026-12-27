/**
 * The documents that no file has yet, and the changes that no file has if the
 * user saves by hand or the file cannot be written. A copy of them stays in drafts.json (in the config dir)
 * while they are open: if the app ends without asking, with a crash or a power
 * cut, they come back at the next start.
 */
import { isCodeTab, isDiscardableDraft, isPreviewTab, isSameDocument, titleWithoutFile, useAppStore, type PaneState, type Tab } from "@/stores/app-store";
import { NEW_FILE, joinPath } from "@/lib/path-utils";
import { getConfigDir, loadJsonFile, saveJsonFile } from "@/lib/tauri";
import { liveTabText } from "@/lib/tab-text";

const DRAFTS_FILE = "drafts.json";

/** What of a tab makes it again. */
const FIELDS = ["title", "content", "frontmatter", "kind", "codeLanguage", "isCardMode"] as const;
type Draft = Pick<Tab, (typeof FIELDS)[number]>;

export function draftsOf(panes: readonly PaneState[]): Draft[] {
  const byHand = useAppStore.getState().settings.autoSaveInterval <= 0;
  const tabs = panes
    .flatMap((pane) => pane.tabs)
    .filter((tab) => (byHand || tab.saveFailed || tab.path === NEW_FILE) && tab.isUnsaved && !isPreviewTab(tab) && !isDiscardableDraft(tab, null, false));
  return tabs
    .filter((tab, i) => !tabs.slice(0, i).some((other) => isSameDocument(tab, other)))
    .map((tab) => ({
      title: titleWithoutFile(tab),
      // A code view writes its text in the store only when it goes.
      content: isCodeTab(tab) ? liveTabText(tab) : tab.content,
      frontmatter: tab.frontmatter,
      kind: tab.kind,
      codeLanguage: tab.codeLanguage,
      isCardMode: tab.isCardMode,
    }));
}

const path = async () => joinPath(await getConfigDir(), DRAFTS_FILE);

/** What the file has, as far as this window knows. */
let kept: Draft[] = [];
let isLeaving = false;
/** One write after the other: the last one asked for is the one that stays. */
let writing: Promise<void> = Promise.resolve();

/** Makes drafts.json hold `drafts`, if it does not already. */
export function keepDrafts(drafts: Draft[]): Promise<void> {
  return isLeaving ? writing : write(drafts);
}

function write(drafts: Draft[]): Promise<void> {
  const isKept = drafts.length === kept.length && drafts.every((draft, i) => FIELDS.every((field) => draft[field] === kept[i]![field]));
  if (isKept) return writing;
  kept = drafts;
  writing = writing
    .then(async () => saveJsonFile(await path(), { version: 1, documents: drafts }))
    .catch((err: unknown) => {
      console.error("Failed to keep the unsaved documents:", err);
      // It tries again the next time.
      if (kept === drafts) kept = [];
    });
  return writing;
}

/** The window is going, and nothing has to come back. */
export function dropDrafts(): Promise<void> {
  isLeaving = true;
  return write([]);
}

function isDraft(value: unknown): value is Draft {
  const draft = value as Partial<Draft> | null;
  return typeof draft?.title === "string" && typeof draft.content === "string";
}

/** Opens again the documents that were left without a file. They stay in drafts.json until they are saved or closed. */
export async function reopenDrafts(): Promise<void> {
  const file = await loadJsonFile<{ documents?: unknown }>(await path());
  const drafts = Array.isArray(file?.documents) ? file.documents.filter(isDraft) : [];
  for (const draft of drafts) {
    const { newDocument, updateTab } = useAppStore.getState();
    newDocument(draft.content, draft.title);
    const { activeTabId } = useAppStore.getState();
    const { frontmatter, kind, codeLanguage, isCardMode } = draft;
    if (activeTabId) updateTab(activeTabId, { frontmatter, kind, codeLanguage, isCardMode, isUnsaved: true });
  }
  kept = drafts;
}
