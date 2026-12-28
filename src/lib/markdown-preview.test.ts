import { beforeEach, describe, expect, it, vi } from "vitest";

const loadCodeTabFields = vi.fn();
const saveCodeFile = vi.fn();
const saveCurrentDocument = vi.fn();
const getFileMtime = vi.fn();
const liveCodeText = vi.fn();
const toastError = vi.fn();

vi.mock("@/lib/code-file-open", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/code-file-open")>()),
  loadCodeTabFields: (...args: unknown[]) => loadCodeTabFields(...args),
  codeOpenErrorMessage: () => "CODE_OPEN_FAILED",
}));

vi.mock("@/lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/tauri")>()),
  saveCodeFile: (...args: unknown[]) => saveCodeFile(...args),
  saveCurrentDocument: (...args: unknown[]) => saveCurrentDocument(...args),
  getFileMtime: (...args: unknown[]) => getFileMtime(...args),
}));

vi.mock("@/lib/code-view-registry", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/code-view-registry")>()),
  liveCodeText: (...args: unknown[]) => liveCodeText(...args),
}));

vi.mock("sonner", () => ({
  toast: { error: (...args: unknown[]) => toastError(...args) },
}));

import {
  canToggleMarkdownPreview,
  findActivePreviewPair,
  markdownPreviewStatus,
  toggleMarkdownPreview,
} from "./markdown-preview";
import { useAppStore, type PaneState, type SplitMode, type Tab } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";
import { buildSessionSnapshot } from "@/lib/session";
import { editorWith } from "@/test/editor-with";

const PATH = "/Users/manolo/Documenti/nota.md";
const OTHER_PATH = "/Users/manolo/Documenti/altra.md";
const TXT_PATH = "/Users/manolo/Documenti/appunti.txt";
const CODE_TEXT = "# Titolo\n\ncorpo del testo\n";
const ENCODING = { encoding: "utf-8" as const, bom: false };

function codeFields() {
  return { content: CODE_TEXT, kind: "code", codeLanguage: "markdown", textEncoding: { ...ENCODING } };
}

function richTab(overrides: Partial<Tab> = {}): Tab {
  return {
    id: "rich-1",
    path: PATH,
    title: "nota",
    content: "<p>ciao</p>",
    isUnsaved: false,
    lastKnownMtime: 1000,
    ...overrides,
  };
}

function codeTab(overrides: Partial<Tab> = {}): Tab {
  return {
    id: "code-1",
    path: PATH,
    title: "nota",
    content: CODE_TEXT,
    isUnsaved: false,
    kind: "code",
    codeLanguage: "markdown",
    textEncoding: { ...ENCODING },
    lastKnownMtime: 1000,
    ...overrides,
  };
}

function previewTab(sourceId: string, overrides: Partial<Tab> = {}): Tab {
  return {
    id: "preview-1",
    path: PATH,
    title: "nota",
    content: "",
    isUnsaved: false,
    kind: "preview",
    previewSourceId: sourceId,
    ...overrides,
  };
}

interface Seed {
  panes: [Tab[], Tab[]];
  splitMode?: SplitMode;
  activePane?: 0 | 1;
  /** Active tab id of each pane; null or missing means the pane's first tab. */
  active?: [string | null, string | null];
}

/** Sets the store the way the app would hold it: compatibility fields mirror the active tab. */
function seed({ panes, splitMode = "none", activePane = 0, active }: Seed): void {
  const built = [0, 1].map((i) => ({
    tabs: panes[i as 0 | 1],
    activeTabId: active?.[i as 0 | 1] ?? panes[i as 0 | 1][0]?.id ?? null,
  })) as [PaneState, PaneState];
  const pane = built[activePane];
  const current = pane.tabs.find((t) => t.id === pane.activeTabId);
  useAppStore.setState({
    panes: built,
    splitMode,
    activePaneIndex: activePane,
    tabs: pane.tabs,
    activeTabId: pane.activeTabId,
    currentFile: current?.path ?? null,
    fileContent: current?.content ?? null,
    isUnsaved: current?.isUnsaved ?? false,
    documentTitle: current?.title ?? "Lettera",
  });
}

function state() {
  return useAppStore.getState();
}

describe("markdown preview mode", () => {
  beforeEach(() => {
    // The editor too: the text of a rich tab is read from it before the store.
    useAppStore.setState(useAppStore.getInitialState());
    for (const mock of [loadCodeTabFields, saveCodeFile, saveCurrentDocument, getFileMtime, liveCodeText, toastError]) {
      mock.mockReset();
    }
    loadCodeTabFields.mockImplementation(async () => codeFields());
    saveCodeFile.mockResolvedValue(undefined);
    saveCurrentDocument.mockResolvedValue(true);
    getFileMtime.mockResolvedValue(null);
    liveCodeText.mockReturnValue(null);
  });

  describe("canToggleMarkdownPreview", () => {
    it("is true for an active Markdown rich-text tab", () => {
      seed({ panes: [[richTab()], []] });
      expect(canToggleMarkdownPreview(state())).toBe(true);
    });

    it("is false for a plain-text file", () => {
      seed({ panes: [[richTab({ path: TXT_PATH, title: "appunti" })], []] });
      expect(canToggleMarkdownPreview(state())).toBe(false);
    });

    it("is true for an unsaved new document", () => {
      seed({ panes: [[richTab({ path: NEW_FILE, title: "Untitled", isUnsaved: true })], []] });
      expect(canToggleMarkdownPreview(state())).toBe(true);
      expect(markdownPreviewStatus(state())).toBe("can");
    });

    it("is false in Card Mode", () => {
      seed({ panes: [[richTab({ isCardMode: true, content: "---\ncardMode: true\n---\n" })], []] });
      expect(canToggleMarkdownPreview(state())).toBe(false);
    });

    it("is false for an image tab", () => {
      seed({ panes: [[richTab({ content: "__IMAGE__:localfile://x.md" })], []] });
      expect(canToggleMarkdownPreview(state())).toBe(false);
    });

    it("is true for a Markdown code tab without a preview, which can get one", () => {
      seed({ panes: [[codeTab()], []] });
      expect(canToggleMarkdownPreview(state())).toBe(true);
    });

    it("is false for a plain-text code tab", () => {
      seed({ panes: [[codeTab({ path: TXT_PATH, title: "appunti" })], []] });
      expect(canToggleMarkdownPreview(state())).toBe(false);
    });

    it("is true for a code tab that has a preview beside it", () => {
      seed({ panes: [[codeTab()], [previewTab("code-1")]], splitMode: "horizontal" });
      expect(canToggleMarkdownPreview(state())).toBe(true);
    });

    it("is false when there is no active tab", () => {
      seed({ panes: [[], []] });
      expect(canToggleMarkdownPreview(state())).toBe(false);
    });
  });

  describe("findActivePreviewPair", () => {
    it("pairs a code tab with its preview from either side", () => {
      seed({ panes: [[codeTab()], [previewTab("code-1")]], splitMode: "horizontal" });
      const fromCode = findActivePreviewPair(state());
      expect(fromCode).toMatchObject({ source: { id: "code-1" }, sourcePane: 0, preview: { id: "preview-1" }, previewPane: 1 });

      seed({ panes: [[codeTab()], [previewTab("code-1")]], splitMode: "horizontal", activePane: 1, active: ["code-1", "preview-1"] });
      const fromPreview = findActivePreviewPair(state());
      expect(fromPreview).toMatchObject({ source: { id: "code-1" }, sourcePane: 0, preview: { id: "preview-1" }, previewPane: 1 });
    });

    it("is null when the preview's source is missing", () => {
      seed({ panes: [[], [previewTab("gone")]], splitMode: "horizontal", activePane: 1 });
      expect(findActivePreviewPair(state())).toBeNull();
    });
  });

  describe("entering the preview mode", () => {
    it("opens from a closed split: the code tab stays in pane 0 and the preview fills pane 1", async () => {
      seed({ panes: [[richTab()], []] });

      await toggleMarkdownPreview();

      const s = state();
      expect(s.splitMode).toBe("horizontal");
      expect(s.activePaneIndex).toBe(0);
      const [code] = s.panes[0].tabs;
      const [preview] = s.panes[1].tabs;
      expect(s.panes[0].tabs).toHaveLength(1);
      expect(code).toMatchObject({ path: PATH, title: "nota", kind: "code", content: CODE_TEXT, isUnsaved: false });
      expect(s.panes[0].activeTabId).toBe(code!.id);
      expect(preview).toMatchObject({ path: PATH, title: "nota", content: "", kind: "preview", previewSourceId: code!.id });
      expect(s.panes[1].activeTabId).toBe(preview!.id);
      expect(loadCodeTabFields).toHaveBeenCalledWith(PATH);
      expect(s.tabs).toEqual([code]);
      expect(s.activeTabId).toBe(code!.id);
      expect(s.currentFile).toBe(PATH);
      expect(s.fileContent).toBe(CODE_TEXT);
      expect(s.documentTitle).toBe("nota");
    });

    it("gives the new code and preview tabs ids that are unique and new", async () => {
      seed({ panes: [[richTab()], [richTab({ id: "rich-2", path: OTHER_PATH })]], splitMode: "horizontal" });

      await toggleMarkdownPreview();

      const ids = state().panes.flatMap((pane) => pane.tabs.map((t) => t.id));
      expect(new Set(ids).size).toBe(ids.length);
      expect(ids).not.toContain("rich-1");
      expect(ids).toContain("rich-2");
    });

    it("removes the same file's rich twin from the other pane, and nothing else", async () => {
      seed({
        panes: [
          [richTab({ id: "rich-1" })],
          [richTab({ id: "rich-2" }), richTab({ id: "alt", path: OTHER_PATH, title: "altra" })],
        ],
        splitMode: "horizontal",
      });

      await toggleMarkdownPreview();

      const s = state();
      expect(s.splitMode).toBe("horizontal");
      expect(s.panes[0].tabs.map((t) => t.kind)).toEqual(["code"]);
      expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["alt", s.panes[1].activeTabId]);
      expect(s.panes[1].tabs[1]).toMatchObject({ kind: "preview", previewSourceId: s.panes[0].tabs[0]!.id });
      expect(s.activePaneIndex).toBe(0);
    });

    it("keeps the same file's code tab in the other pane when it has unsaved edits", async () => {
      seed({
        panes: [[richTab()], [codeTab({ id: "mine", isUnsaved: true, content: "# Mie modifiche\n" })]],
        splitMode: "horizontal",
      });

      await toggleMarkdownPreview();

      expect(state().panes[1].tabs).toHaveLength(2);
      expect(state().panes[1].tabs[0]).toMatchObject({ id: "mine", isUnsaved: true, content: "# Mie modifiche\n" });
    });

    it("changes nothing when the document cannot be saved", async () => {
      seed({ panes: [[richTab({ isUnsaved: true })], []] });
      saveCurrentDocument.mockResolvedValue(false);
      const before = state().panes;

      await toggleMarkdownPreview();

      expect(saveCurrentDocument).toHaveBeenCalledTimes(1);
      expect(loadCodeTabFields).not.toHaveBeenCalled();
      expect(state().panes).toBe(before);
      expect(state().splitMode).toBe("none");
    });

    it("enters once the unsaved document is saved", async () => {
      seed({ panes: [[richTab({ isUnsaved: true })], []] });

      await toggleMarkdownPreview();

      expect(saveCurrentDocument).toHaveBeenCalledTimes(1);
      expect(state().splitMode).toBe("horizontal");
      expect(state().panes[1].tabs[0]?.kind).toBe("preview");
    });


    it("changes nothing and shows a message when the file cannot be read", async () => {
      seed({ panes: [[richTab()], []] });
      loadCodeTabFields.mockRejectedValue(new Error("BINARY_FILE"));
      const before = state().panes;

      await toggleMarkdownPreview();

      expect(state().panes).toBe(before);
      expect(state().splitMode).toBe("none");
      expect(toastError).toHaveBeenCalledWith("CODE_OPEN_FAILED");
    });

    it("does nothing for a .txt file", async () => {
      seed({ panes: [[richTab({ path: TXT_PATH, title: "appunti" })], []] });
      const before = state().panes;

      await toggleMarkdownPreview();

      expect(loadCodeTabFields).not.toHaveBeenCalled();
      expect(state().panes).toBe(before);
    });

    it("ignores a second request while the first is still running", async () => {
      seed({ panes: [[richTab()], []] });

      await Promise.all([toggleMarkdownPreview(), toggleMarkdownPreview()]);

      expect(loadCodeTabFields).toHaveBeenCalledTimes(1);
      expect(state().panes[0].tabs).toHaveLength(1);
      expect(state().panes[1].tabs).toHaveLength(1);
    });
  });

  // Reading and saving the file take time, and the document stays editable meanwhile.
  describe("what is typed while the preview mode is changing", () => {
    it("is in the code tab when entering", async () => {
      seed({ panes: [[richTab()], []] });
      loadCodeTabFields.mockImplementationOnce(async () => {
        state().updateTab("rich-1", { content: "<p>ciao a tutti</p>", isUnsaved: true });
        return codeFields();
      });
      saveCurrentDocument.mockImplementation(async () => {
        state().updateTab("rich-1", { isUnsaved: false });
        return true;
      });
      loadCodeTabFields.mockImplementationOnce(async () => ({ ...codeFields(), content: "ciao a tutti\n" }));

      await toggleMarkdownPreview();

      expect(saveCurrentDocument).toHaveBeenCalledTimes(1);
      expect(state().panes[0].tabs[0]).toMatchObject({ kind: "code", content: "ciao a tutti\n" });
    });

    it("leaves the document alone when the user has gone to another tab", async () => {
      seed({ panes: [[richTab(), richTab({ id: "rich-2", path: OTHER_PATH })], []] });
      loadCodeTabFields.mockImplementationOnce(async () => {
        state().updateTab("rich-1", { content: "<p>ciao a tutti</p>", isUnsaved: true });
        state().switchTabInPane("rich-2", 0);
        return codeFields();
      });

      await toggleMarkdownPreview();

      expect(state().panes[0].tabs[0]).toMatchObject({ id: "rich-1", content: "<p>ciao a tutti</p>", isUnsaved: true });
      expect(state().panes[0].activeTabId).toBe("rich-2");
    });

    it("does not take the user back from the tab they went to", async () => {
      seed({ panes: [[richTab(), richTab({ id: "rich-2", path: OTHER_PATH })], []] });
      loadCodeTabFields.mockImplementationOnce(async () => {
        state().switchTabInPane("rich-2", 0);
        return codeFields();
      });

      await toggleMarkdownPreview();

      expect(state().panes[0].activeTabId).toBe("rich-2");
      expect(state().panes[0].tabs[0]!.kind).toBeUndefined();
    });

    it("is in the rich tab when leaving, and still to be saved", async () => {
      const code = codeTab({ isUnsaved: true });
      seed({ panes: [[code], [previewTab("code-1")]], splitMode: "horizontal" });
      liveCodeText.mockReturnValue("prima\n");
      saveCodeFile.mockImplementation(async () => void liveCodeText.mockReturnValue("prima e dopo\n"));

      await toggleMarkdownPreview();

      const rich = state().panes[0].tabs[0]!;
      expect(rich.kind).toBeUndefined();
      expect(rich.content).toContain("prima e dopo");
      expect(rich.isUnsaved).toBe(true);
    });
  });

  describe("leaving the preview mode", () => {
    it("saves the live text when the source is unsaved, and renders it", async () => {
      seed({
        panes: [[codeTab({ isUnsaved: true, content: "vecchio" })], [previewTab("code-1")]],
        splitMode: "horizontal",
      });
      liveCodeText.mockReturnValue("# Nuovo\n\ntesto vivo\n");

      await toggleMarkdownPreview();

      expect(liveCodeText).toHaveBeenCalledWith("code-1");
      expect(saveCodeFile).toHaveBeenCalledWith(PATH, "# Nuovo\n\ntesto vivo\n", ENCODING);
      const rich = state().panes[0].tabs[0];
      expect(rich).toMatchObject({ path: PATH, title: "nota", isUnsaved: false, lastKnownMtime: 1000 });
      expect(rich?.kind).toBeUndefined();
      expect(rich?.content).toContain("Nuovo");
      expect(rich?.content).not.toContain("vecchio");
    });

    it("does not save a source that has no unsaved changes", async () => {
      seed({ panes: [[richTab({ id: "alt", path: OTHER_PATH }), codeTab()], [previewTab("code-1")]], splitMode: "horizontal", active: ["code-1", "preview-1"] });

      await toggleMarkdownPreview();

      expect(saveCodeFile).not.toHaveBeenCalled();
      const s = state();
      expect(s.panes[0].tabs.map((t) => t.id)).toEqual(["alt", s.panes[0].activeTabId]);
      expect(s.panes[0].tabs[1]).toMatchObject({ path: PATH, isUnsaved: false });
      expect(s.panes[0].tabs[1]?.kind).toBeUndefined();
      expect(s.panes[0].tabs[1]?.content).toContain("Titolo");
    });

    it("changes nothing and shows a message when the save fails", async () => {
      seed({ panes: [[codeTab({ isUnsaved: true })], [previewTab("code-1")]], splitMode: "horizontal" });
      saveCodeFile.mockRejectedValue(new Error("disco pieno"));
      const before = state().panes;

      await toggleMarkdownPreview();

      expect(state().panes).toBe(before);
      expect(state().splitMode).toBe("horizontal");
      expect(toastError).toHaveBeenCalledWith("disco pieno");
    });

    it("closes the split when the preview was alone in its pane", async () => {
      seed({ panes: [[codeTab()], [previewTab("code-1")]], splitMode: "horizontal" });

      await toggleMarkdownPreview();

      const s = state();
      expect(s.splitMode).toBe("none");
      expect(s.activePaneIndex).toBe(0);
      expect(s.panes[0].tabs.map((t) => t.kind)).toEqual([undefined]);
      expect(s.panes[1]).toEqual({ tabs: [], activeTabId: null });
      expect(s.tabs).toEqual(s.panes[0].tabs);
      expect(s.currentFile).toBe(PATH);
    });

    it("keeps the split when other tabs share the preview's pane", async () => {
      seed({
        panes: [[codeTab()], [richTab({ id: "alt", path: OTHER_PATH, title: "altra" }), previewTab("code-1")]],
        splitMode: "horizontal",
        activePane: 1,
        active: ["code-1", "preview-1"],
      });

      await toggleMarkdownPreview();

      const s = state();
      expect(s.splitMode).toBe("horizontal");
      expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["alt"]);
      expect(s.panes[1].activeTabId).toBe("alt");
      expect(s.activePaneIndex).toBe(0);
      expect(s.activeTabId).toBe(s.panes[0].tabs[0]!.id);
    });

    it("leaves the rich tab in the source's place, and collapses to pane 0 when pane 0 is left empty", async () => {
      seed({
        panes: [[previewTab("code-1")], [codeTab()]],
        splitMode: "horizontal",
        activePane: 1,
        active: ["preview-1", "code-1"],
      });

      await toggleMarkdownPreview();

      const s = state();
      expect(s.splitMode).toBe("none");
      expect(s.activePaneIndex).toBe(0);
      expect(s.panes[0].tabs).toHaveLength(1);
      expect(s.panes[0].tabs[0]).toMatchObject({ path: PATH, isUnsaved: false });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(s.panes[0].activeTabId).toBe(s.panes[0].tabs[0]!.id);
      expect(s.panes[1]).toEqual({ tabs: [], activeTabId: null });
      expect(s.currentFile).toBe(PATH);
    });

    it("returns to the rich tab and its text after a round trip", async () => {
      seed({ panes: [[richTab()], []] });

      await toggleMarkdownPreview();
      await toggleMarkdownPreview();

      const s = state();
      expect(s.splitMode).toBe("none");
      expect(s.panes[1]).toEqual({ tabs: [], activeTabId: null });
      expect(s.panes[0].tabs).toHaveLength(1);
      expect(s.panes[0].tabs[0]).toMatchObject({ path: PATH, title: "nota", isUnsaved: false });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(s.panes[0].tabs[0]?.content).toContain("Titolo");
    });

    it("can enter the preview again after leaving it", async () => {
      seed({ panes: [[richTab()], []] });

      await toggleMarkdownPreview();
      await toggleMarkdownPreview();
      expect(markdownPreviewStatus(state())).toBe("can");

      await toggleMarkdownPreview();

      const s = state();
      expect(markdownPreviewStatus(s)).toBe("active");
      expect(s.splitMode).toBe("horizontal");
      expect(s.panes[0].tabs[0]).toMatchObject({ kind: "code", path: PATH });
      expect(s.panes[1].tabs[0]).toMatchObject({ kind: "preview", previewSourceId: s.panes[0].tabs[0]!.id });
    });

    it("returns to the rich tab when the split is closed from the preview, and can enter again", async () => {
      seed({ panes: [[richTab()], []] });
      await toggleMarkdownPreview();

      state().toggleSplit();

      const s = state();
      expect(s.splitMode).toBe("none");
      expect(s.panes[0].tabs).toHaveLength(1);
      expect(s.panes[0].tabs[0]).toMatchObject({ path: PATH, isUnsaved: false });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(s.panes[0].tabs[0]?.content).toContain("Titolo");
      expect(s.activeTabId).toBe(s.panes[0].tabs[0]!.id);
      expect(canToggleMarkdownPreview(s)).toBe(true);

      await toggleMarkdownPreview();

      expect(markdownPreviewStatus(state())).toBe("active");
      expect(state().panes[1].tabs[0]?.kind).toBe("preview");
    });
  });

  describe("code tabs without a preview", () => {
    it("adds a preview beside a Markdown code tab, without reading or saving the file", async () => {
      seed({ panes: [[codeTab()], []] });

      await toggleMarkdownPreview();

      const s = state();
      expect(s.splitMode).toBe("horizontal");
      expect(s.activePaneIndex).toBe(0);
      expect(s.panes[0].tabs[0]).toMatchObject({ id: "code-1", kind: "code", path: PATH });
      expect(s.panes[0].activeTabId).toBe("code-1");
      expect(s.panes[1].tabs[0]).toMatchObject({ kind: "preview", path: PATH, previewSourceId: "code-1" });
      expect(loadCodeTabFields).not.toHaveBeenCalled();
      expect(saveCodeFile).not.toHaveBeenCalled();
    });

    it("adds the preview to an unsaved code tab without saving it", async () => {
      seed({ panes: [[codeTab({ isUnsaved: true })], []] });
      liveCodeText.mockReturnValue("# typed\n");

      await toggleMarkdownPreview();

      expect(saveCodeFile).not.toHaveBeenCalled();
      expect(state().panes[0].tabs[0]).toMatchObject({ kind: "code", isUnsaved: true });
      expect(state().panes[1].tabs[0]?.kind).toBe("preview");
    });

    it("entering from a code tab keeps a rich twin of the document that has unsaved edits", async () => {
      seed({
        panes: [[codeTab()], [richTab({ id: "twin", isUnsaved: true, content: "<p>modifiche</p>" })]],
        splitMode: "horizontal",
        activePane: 0,
        active: ["code-1", "twin"],
      });

      await toggleMarkdownPreview();

      const s = state();
      expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["twin", s.panes[1].activeTabId]);
      expect(s.panes[1].tabs[0]).toMatchObject({ id: "twin", isUnsaved: true, content: "<p>modifiche</p>" });
      expect(s.panes[1].tabs[1]).toMatchObject({ kind: "preview", previewSourceId: "code-1" });
    });
  });

  describe("untitled documents", () => {
    const UNTITLED = (over: Partial<Tab> = {}) =>
      richTab({ id: "rich-1", path: NEW_FILE, title: "Untitled", isUnsaved: true, content: "<h1>Titolo</h1><p>corpo</p>", ...over });

    /** The rich editor of the active pane, as the store holds it. */
    function withEditor(html: string): void {
      useAppStore.setState({ editor: editorWith(html) as never });
    }

    it("opens the preview of the editor's text without saving the document", async () => {
      seed({ panes: [[UNTITLED()], []] });
      withEditor("<h1>Titolo</h1><p>corpo</p>");

      await toggleMarkdownPreview();

      expect(saveCurrentDocument).not.toHaveBeenCalled();
      expect(saveCodeFile).not.toHaveBeenCalled();
      expect(loadCodeTabFields).not.toHaveBeenCalled();
      const s = state();
      expect(s.splitMode).toBe("horizontal");
      expect(s.panes[0].tabs[0]).toMatchObject({ kind: "code", path: NEW_FILE, codeLanguage: "markdown", isUnsaved: true });
      expect(s.panes[0].tabs[0]?.content).toContain("# Titolo");
      expect(s.panes[1].tabs[0]).toMatchObject({ kind: "preview", path: NEW_FILE, previewSourceId: s.panes[0].tabs[0]!.id });
    });

    it("removes only the untitled twin of the document from the other pane", async () => {
      seed({
        panes: [
          [UNTITLED({ twinKey: "k" })],
          [UNTITLED({ id: "twin", twinKey: "k" }), UNTITLED({ id: "other", twinKey: undefined })],
        ],
        splitMode: "horizontal",
      });
      withEditor("<h1>Titolo</h1>");

      await toggleMarkdownPreview();

      const s = state();
      expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["other", s.panes[1].activeTabId]);
      expect(s.panes[1].tabs[1]).toMatchObject({ kind: "preview", previewSourceId: s.panes[0].tabs[0]!.id });
    });

    it("leaves the preview without saving, and the document stays unsaved", async () => {
      seed({ panes: [[UNTITLED()], []] });
      withEditor("<h1>Titolo</h1><p>corpo</p>");

      await toggleMarkdownPreview();
      await toggleMarkdownPreview();

      expect(saveCodeFile).not.toHaveBeenCalled();
      const s = state();
      expect(s.splitMode).toBe("none");
      expect(s.panes[0].tabs[0]).toMatchObject({ path: NEW_FILE, isUnsaved: true });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(s.panes[0].tabs[0]?.content).toContain("Titolo");
    });
  });

  describe("closing the preview tab", () => {
    it("returns the source to rich text when the preview is closed with its × button", () => {
      seed({ panes: [[codeTab()], [previewTab("code-1")]], splitMode: "horizontal", activePane: 1, active: ["code-1", "preview-1"] });

      state().closeTabInPane("preview-1", 1);

      const s = state();
      expect(s.splitMode).toBe("none");
      expect(s.panes[0].tabs).toHaveLength(1);
      expect(s.panes[0].tabs[0]).toMatchObject({ path: PATH, isUnsaved: false });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(s.activeTabId).toBe(s.panes[0].tabs[0]!.id);
      expect(markdownPreviewStatus(s)).toBe("can");
    });

    it("returns the source to rich text when the preview is closed beside other tabs", () => {
      seed({
        panes: [[codeTab()], [richTab({ id: "alt", path: OTHER_PATH, title: "altra" }), previewTab("code-1")]],
        splitMode: "horizontal",
        activePane: 1,
        active: ["code-1", "preview-1"],
      });

      state().closeTab("preview-1");

      const s = state();
      expect(s.splitMode).toBe("horizontal");
      expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["alt"]);
      expect(s.panes[0].tabs[0]).toMatchObject({ path: PATH });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(canToggleMarkdownPreview(s)).toBe(true);
    });

    it("keeps an unsaved code tab of a saved file as code, which can enter the preview again", async () => {
      seed({
        panes: [[codeTab({ isUnsaved: true, content: "# Nuovo\n" })], [previewTab("code-1")]],
        splitMode: "horizontal",
        activePane: 1,
        active: ["code-1", "preview-1"],
      });

      state().closeTab("preview-1");

      expect(state().panes[0].tabs[0]).toMatchObject({ kind: "code", isUnsaved: true, content: "# Nuovo\n" });
      expect(canToggleMarkdownPreview(state())).toBe(true);
      await toggleMarkdownPreview();
      expect(markdownPreviewStatus(state())).toBe("active");
    });

    it("keeps the text of an untitled document as an unsaved rich tab", () => {
      seed({
        panes: [
          [codeTab({ path: NEW_FILE, title: "Untitled", isUnsaved: true, content: "# Nuovo\n" })],
          [previewTab("code-1", { path: NEW_FILE, title: "Untitled" })],
        ],
        splitMode: "horizontal",
        activePane: 1,
        active: ["code-1", "preview-1"],
      });

      state().closeTab("preview-1");

      const s = state();
      expect(s.panes[0].tabs[0]).toMatchObject({ path: NEW_FILE, isUnsaved: true });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(s.panes[0].tabs[0]?.content).toContain("Nuovo");
    });

    it("closeOtherTabs returns the source of the preview it drops to rich text", () => {
      seed({
        panes: [[codeTab()], [richTab({ id: "alt", path: OTHER_PATH, title: "altra" }), previewTab("code-1")]],
        splitMode: "horizontal",
        activePane: 1,
        active: ["code-1", "alt"],
      });

      state().closeOtherTabs("alt");

      const s = state();
      expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["alt"]);
      expect(s.panes[0].tabs[0]).toMatchObject({ path: PATH });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(s.activeTabId).toBe("alt");
    });

    it("closeOtherTabs keeps the preview pair when it keeps the code tab", () => {
      seed({
        panes: [[codeTab(), richTab({ id: "other", path: OTHER_PATH })], [previewTab("code-1")]],
        splitMode: "horizontal",
        activePane: 0,
        active: ["code-1", "preview-1"],
      });

      state().closeOtherTabs("code-1");

      expect(state().panes[0].tabs.map((t) => t.id)).toEqual(["code-1"]);
      expect(markdownPreviewStatus(state())).toBe("active");
    });

    it("closeOtherTabs keeps a kept preview with its source, and trims each pane to its half of the pair", () => {
      seed({
        panes: [
          [codeTab(), richTab({ id: "sibling-source", path: OTHER_PATH, title: "altra" })],
          [richTab({ id: "sibling-preview", path: OTHER_PATH, title: "altra" }), previewTab("code-1")],
        ],
        splitMode: "horizontal",
        activePane: 1,
        active: ["code-1", "preview-1"],
      });

      state().closeOtherTabs("preview-1");

      const s = state();
      expect(s.panes[0].tabs.map((t) => t.id)).toEqual(["code-1"]);
      expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["preview-1"]);
      expect(s.splitMode).toBe("horizontal");
      expect(markdownPreviewStatus(s)).toBe("active");
    });
  });

  describe("markdownPreviewStatus", () => {
    it("is can for an active Markdown rich-text tab", () => {
      seed({ panes: [[richTab()], []] });
      expect(markdownPreviewStatus(state())).toBe("can");
    });

    it("is none for a plain-text file", () => {
      seed({ panes: [[richTab({ path: TXT_PATH })], []] });
      expect(markdownPreviewStatus(state())).toBe("none");
    });

    it("is active for a code tab with its preview beside it", () => {
      seed({ panes: [[codeTab()], [previewTab("code-1")]], splitMode: "horizontal" });
      expect(markdownPreviewStatus(state())).toBe("active");
    });
  });

  describe("closing tabs and splits", () => {
    it("closing the source closes its preview too", () => {
      seed({ panes: [[codeTab()], [previewTab("code-1")]], splitMode: "horizontal" });

      state().closeTab("code-1");

      const s = state();
      expect(s.splitMode).toBe("none");
      expect(s.panes[0].tabs).toEqual([]);
      expect(s.panes[1].tabs).toEqual([]);
    });

    it("closing the source closes a preview in the same pane, and keeps the other tabs", () => {
      seed({ panes: [[richTab({ id: "alt", path: OTHER_PATH }), codeTab(), previewTab("code-1")], []] });

      state().closeTab("code-1");

      const s = state();
      expect(s.panes[0].tabs.map((t) => t.id)).toEqual(["alt"]);
      expect(s.panes[0].tabs.some((t) => t.kind === "preview")).toBe(false);
    });

    it("closeSplit ends both previews, and the code tab goes back to rich text in its place", () => {
      seed({
        panes: [[codeTab()], [richTab({ id: "alt", path: OTHER_PATH }), previewTab("code-1")]],
        splitMode: "horizontal",
      });

      state().closeSplit();

      const s = state();
      expect(s.splitMode).toBe("none");
      expect(s.panes[0].tabs.map((t) => t.path)).toEqual([PATH, OTHER_PATH]);
      expect(s.panes[0].tabs[0]).toMatchObject({ path: PATH, isUnsaved: false });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(s.panes[0].tabs[0]?.content).toContain("Titolo");
      expect(s.panes[0].tabs[1]?.id).toBe("alt");
      expect(s.panes[0].activeTabId).toBe(s.panes[0].tabs[0]!.id);
      expect(s.panes[1]).toEqual({ tabs: [], activeTabId: null });
      expect(s.panes.flatMap((p) => p.tabs).some((t) => t.kind === "preview")).toBe(false);
    });

    it("closeSplit keeps two different untitled documents, and merges an untitled twin", () => {
      const a = richTab({ id: "a", path: NEW_FILE, title: "A", twinKey: "ka", content: "<p>a</p>" });
      const aTwin = richTab({ id: "a2", path: NEW_FILE, title: "A", twinKey: "ka", content: "<p>a</p>" });
      const b = richTab({ id: "b", path: NEW_FILE, title: "B", content: "<p>b</p>", isUnsaved: true });
      seed({ panes: [[a], [aTwin, b]], splitMode: "horizontal" });

      state().closeSplit();

      expect(state().panes[0].tabs.map((t) => t.id)).toEqual(["a", "b"]);
    });

    it("closeSplit keeps the unsaved edits of a rich tab whose file is open as code in the other pane", () => {
      seed({
        panes: [[codeTab()], [richTab({ id: "twin", isUnsaved: true, content: "<p>modifiche</p>" }), previewTab("code-1")]],
        splitMode: "horizontal",
      });

      state().closeSplit();

      expect(state().panes[0].tabs).toHaveLength(2);
      expect(state().panes[0].tabs[1]).toMatchObject({ id: "twin", isUnsaved: true, content: "<p>modifiche</p>" });
    });

    it("closeSplit keeps an unsaved code tab of a saved file as code, with its text", () => {
      seed({
        panes: [[codeTab({ isUnsaved: true, content: "# Nuovo\n\ntesto\n" })], [previewTab("code-1")]],
        splitMode: "horizontal",
      });

      state().closeSplit();

      const s = state();
      expect(s.panes[0].tabs[0]).toMatchObject({ kind: "code", path: PATH, isUnsaved: true, content: "# Nuovo\n\ntesto\n" });
      expect(s.panes.flatMap((p) => p.tabs).some((t) => t.kind === "preview")).toBe(false);
    });

    it("closeSplit makes the restored rich tab active when the active tab was the preview", () => {
      seed({
        panes: [[codeTab(), previewTab("code-1")], []],
        splitMode: "horizontal",
        active: ["preview-1", null],
      });

      state().closeSplit();

      const s = state();
      expect(s.panes[0].tabs).toHaveLength(1);
      expect(s.panes[0].tabs[0]).toMatchObject({ path: PATH });
      expect(s.panes[0].tabs[0]?.kind).toBeUndefined();
      expect(s.activePaneIndex).toBe(0);
      expect(s.activeTabId).toBe(s.panes[0].tabs[0]!.id);
      expect(s.currentFile).toBe(PATH);
    });
  });

  describe("writes to tabs that share a path", () => {
    it("updateTabContent of a code tab leaves the rich and preview tabs on that path alone", () => {
      seed({
        panes: [[codeTab()], [richTab({ id: "rich-2", content: "<p>rich</p>" }), previewTab("code-1")]],
        splitMode: "horizontal",
      });

      state().updateTabContent("code-1", "# Nuovo\n");

      const s = state();
      expect(s.panes[0].tabs[0]?.content).toBe("# Nuovo\n");
      expect(s.panes[1].tabs[0]?.content).toBe("<p>rich</p>");
      expect(s.panes[1].tabs[1]?.content).toBe("");
    });

    it("updateTabContent still updates other code tabs on the same path", () => {
      seed({
        panes: [[codeTab()], [codeTab({ id: "code-2" })]],
        splitMode: "horizontal",
      });

      state().updateTabContent("code-1", "# Nuovo\n");

      expect(state().panes[1].tabs[0]?.content).toBe("# Nuovo\n");
    });

    it("updateActiveTabInPane with syncMatchingPath leaves the rich tab alone", () => {
      seed({ panes: [[codeTab()], [richTab({ id: "rich-2", content: "<p>rich</p>" })]], splitMode: "horizontal" });

      state().updateActiveTabInPane(0, { content: "X", isUnsaved: true }, { syncMatchingPath: true });

      const s = state();
      expect(s.panes[0].tabs[0]).toMatchObject({ content: "X", isUnsaved: true });
      expect(s.panes[1].tabs[0]?.content).toBe("<p>rich</p>");
    });
  });

  describe("session snapshot", () => {
    it("does not contain preview tabs", () => {
      seed({
        panes: [[richTab({ id: "alt", path: OTHER_PATH }), codeTab(), previewTab("code-1")], [previewTab("code-1", { id: "preview-2" })]],
        splitMode: "horizontal",
        active: ["code-1", "preview-2"],
      });

      const snapshot = buildSessionSnapshot(state());

      expect(snapshot.panes[0].paths).toEqual([OTHER_PATH, PATH]);
      expect(snapshot.panes[1].paths).toEqual([]);
      expect(snapshot.panes[1].activePath).toBeNull();
    });

    it("picks the first remaining path as active when the active tab is a preview", () => {
      seed({
        panes: [[richTab({ id: "alt", path: OTHER_PATH }), codeTab(), previewTab("code-1")], []],
        active: ["preview-1", null],
      });

      const snapshot = buildSessionSnapshot(state());

      expect(snapshot.panes[0].activePath).toBe(OTHER_PATH);
    });
  });
});
