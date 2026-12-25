import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { act } from "react";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { invoke } from "@tauri-apps/api/core";
import { ask, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { toast } from "sonner";
import { useAppStore, type Tab } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";
import { noteDocumentSaved } from "@/lib/document-saved";
import { registerCodeView, type CodeViewHandle } from "@/lib/code-view-registry";
import { saveCurrentDocument, saveAllDocuments, saveDocumentAs, saveOrSaveAs, saveTab, reportSaveError } from "@/lib/tauri";
import { useAutoSave } from "@/hooks/useAutoSave";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), ask: vi.fn() }));
vi.mock("@/lib/document-saved", () => ({ noteDocumentSaved: vi.fn() }));
vi.mock("sonner", () => ({
  toast: Object.assign(vi.fn(), { error: vi.fn(), warning: vi.fn(), success: vi.fn(), info: vi.fn() }),
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const invokeCalls = (cmd: string) => vi.mocked(invoke).mock.calls.filter(([c]) => c === cmd);

function codeTab(overrides: Partial<Tab> = {}): Tab {
  return {
    id: "code-1",
    path: "/x/a.ini",
    title: "a",
    content: "k = *v*\r\n",
    isUnsaved: true,
    kind: "code",
    codeLanguage: "ini",
    textEncoding: { encoding: "windows-1252", bom: false },
    ...overrides,
  };
}

function showTabs(tabs: Tab[], activeId: string) {
  const s = useAppStore.getState();
  const active = tabs.find((t) => t.id === activeId)!;
  useAppStore.setState({
    panes: [{ tabs, activeTabId: activeId }, s.panes[1]],
    tabs,
    activeTabId: activeId,
    activePaneIndex: 0,
    currentFile: active.path,
    isUnsaved: active.isUnsaved,
    editor: null,
  });
}

function fakeHandle(text: string): CodeViewHandle {
  return {
    getText: () => text,
    undo: vi.fn(),
    redo: vi.fn(),
    openSearch: vi.fn(),
    gotoLine: vi.fn(),
    revealLine: vi.fn(),
    replaceText: vi.fn(),
    setReadOnly: vi.fn(),
  };
}

describe("saving code tabs", () => {
  let unregister: (() => void) | null = null;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "get_file_mtime" ? 1 : undefined));
    unregister?.();
    unregister = null;
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("saveCurrentDocument writes raw text for a code tab", async () => {
    showTabs([codeTab()], "code-1");
    await expect(saveCurrentDocument()).resolves.toBe(true);
    expect(invokeCalls("write_text_file")).toEqual([
      ["write_text_file", { path: "/x/a.ini", text: "k = *v*\r\n", encoding: "windows-1252", bom: false }],
    ]);
    expect(invokeCalls("atomic_write_file")).toHaveLength(0);
    expect(noteDocumentSaved).not.toHaveBeenCalled();
    expect(useAppStore.getState().panes[0].tabs[0]!.isUnsaved).toBe(false);
  });

  it("prefers the live view text", async () => {
    showTabs([codeTab()], "code-1");
    unregister = registerCodeView(0, "code-1", fakeHandle("nuovo\n"));
    await saveCurrentDocument();
    expect(invokeCalls("write_text_file")[0]![1]).toMatchObject({ text: "nuovo\n" });
    expect(useAppStore.getState().panes[0].tabs[0]!.content).toBe("nuovo\n");
  });

  it("a UTF-8 code save notifies sync and history", async () => {
    showTabs([codeTab({ textEncoding: { encoding: "utf-8", bom: false } })], "code-1");
    await saveCurrentDocument();
    expect(noteDocumentSaved).toHaveBeenCalledWith("/x/a.ini", "k = *v*\r\n");
  });

  it("saveAllDocuments saves code tabs raw and TipTap tabs as markdown", async () => {
    const md: Tab = { id: "md-1", path: "/x/b.md", title: "b", content: "<p>ciao</p>", isUnsaved: true };
    showTabs([codeTab(), md], "md-1");
    await saveAllDocuments();
    expect(invokeCalls("write_text_file")).toHaveLength(1);
    expect(invokeCalls("atomic_write_file")).toHaveLength(1);
    expect(invokeCalls("atomic_write_file")[0]![1]).toMatchObject({ path: "/x/b.md" });
  });

  it("saveDocumentAs keeps the original extension", async () => {
    showTabs([codeTab({ path: "/x/run.bat", codeLanguage: "plain" })], "code-1");
    vi.mocked(saveDialog).mockResolvedValue("/y/run2.bat");
    await expect(saveDocumentAs()).resolves.toBe(true);
    const options = vi.mocked(saveDialog).mock.calls[0]![0]!;
    expect(options.defaultPath).toBe("run.bat");
    expect(options.filters?.[0]?.extensions).toEqual(["bat"]);
    const tab = useAppStore.getState().panes[0].tabs[0]!;
    expect(tab.path).toBe("/y/run2.bat");
    expect(tab.kind).toBe("code");
  });

  it("saving an untitled Markdown code tab proposes a .md name, and its preview takes the new path", async () => {
    showTabs(
      [
        codeTab({
          path: NEW_FILE,
          title: "Senza titolo",
          codeLanguage: "markdown",
          content: "# Titolo\n",
          textEncoding: { encoding: "utf-8", bom: false },
        }),
        { id: "prev-1", path: NEW_FILE, title: "Senza titolo", content: "", isUnsaved: false, kind: "preview", previewSourceId: "code-1" },
      ],
      "code-1",
    );
    vi.mocked(saveDialog).mockResolvedValue("/y/Nota.md");
    await expect(saveDocumentAs()).resolves.toBe(true);
    const options = vi.mocked(saveDialog).mock.calls[0]![0]!;
    expect(options.defaultPath).toBe("Senza titolo.md");
    expect(options.filters?.[0]?.extensions).toEqual(["md"]);
    const s = useAppStore.getState();
    expect(s.panes[0].tabs[0]).toMatchObject({ path: "/y/Nota.md", title: "Nota", isUnsaved: false, kind: "code" });
    expect(s.panes[0].tabs[1]).toMatchObject({ kind: "preview", path: "/y/Nota.md", title: "Nota" });
  });

  it("saveOrSaveAs writes a saved file in place, without asking where", async () => {
    showTabs([codeTab({ path: "/x/a.ini" })], "code-1");
    await expect(saveOrSaveAs()).resolves.toBe(true);
    expect(saveDialog).not.toHaveBeenCalled();
    expect(invokeCalls("write_text_file")).toHaveLength(1);
  });

  it("saveOrSaveAs asks where to save an untitled Markdown code tab, and writes it there", async () => {
    showTabs(
      [codeTab({ path: NEW_FILE, title: "Senza titolo", codeLanguage: "markdown", content: "# Titolo\n", textEncoding: { encoding: "utf-8", bom: false } })],
      "code-1",
    );
    vi.mocked(saveDialog).mockResolvedValue("/y/Nota.md");
    await expect(saveOrSaveAs()).resolves.toBe(true);
    expect(vi.mocked(saveDialog).mock.calls[0]![0]!.defaultPath).toBe("Senza titolo.md");
    expect(invokeCalls("write_text_file")[0]![1]).toMatchObject({ path: "/y/Nota.md", text: "# Titolo\n" });
    expect(useAppStore.getState().panes[0].tabs[0]).toMatchObject({ path: "/y/Nota.md", isUnsaved: false });
  });

  it("an unmappable character stops the save with a message", async () => {
    showTabs([codeTab()], "code-1");
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "write_text_file") throw "UNMAPPABLE_CHARACTER";
      return undefined;
    });
    await expect(saveCurrentDocument()).resolves.toBe(false);
    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/«a\.ini».*windows-1252/), expect.anything());
    expect(useAppStore.getState().panes[0].tabs[0]!.isUnsaved).toBe(true);
  });

  it("«Salva con nome» passa a UTF-8 se la codifica del file non ha un carattere", async () => {
    showTabs([codeTab({ content: "😀" })], "code-1");
    vi.mocked(saveDialog).mockResolvedValue("/y/b.ini");
    vi.mocked(invoke).mockImplementation(async (cmd, args) => {
      if (cmd === "write_text_file" && (args as { encoding: string }).encoding !== "utf-8") throw "UNMAPPABLE_CHARACTER";
      return undefined;
    });
    await expect(saveDocumentAs()).resolves.toBe(true);
    expect(useAppStore.getState().panes[0].tabs[0]).toMatchObject({
      path: "/y/b.ini", isUnsaved: false, textEncoding: { encoding: "utf-8", bom: false },
    });
  });

  it("un file di codice in sola lettura non si salva e lo dice", async () => {
    showTabs([codeTab()], "code-1");
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "write_text_file") throw "READ_ONLY_FILE";
      return undefined;
    });
    await expect(saveCurrentDocument()).resolves.toBe(false);
    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/«a\.ini».*sola lettura/), expect.anything());
    expect(useAppStore.getState().panes[0].tabs[0]!.isUnsaved).toBe(true);
  });

  it("useAutoSave saves a code tab raw", async () => {
    showTabs([codeTab({ lastKnownMtime: undefined, content: "x\n" })], "code-1");
    function Harness() {
      useAutoSave(0);
      return null;
    }
    const root = createRoot(document.createElement("div"));
    await act(async () => root.render(createElement(Harness)));
    await act(async () => {
      window.dispatchEvent(new Event("blur"));
      await new Promise((r) => setTimeout(r, 0));
    });
    expect(invokeCalls("write_text_file")[0]![1]).toMatchObject({ path: "/x/a.ini", text: "x\n" });
    expect(invokeCalls("atomic_write_file")).toHaveLength(0);
    await act(async () => root.unmount());
  });
});

describe("«Salva con nome» sopra un file aperto", () => {
  const rich = (id: string, path: string, text: string, isUnsaved = false): Tab =>
    ({ id, path, title: id, content: `<p>${text}</p>`, isUnsaved, lastKnownMtime: 1 });

  function show(left: Tab[], right: Tab[]) {
    showTabs(left, left[0]!.id);
    const { panes } = useAppStore.getState();
    useAppStore.setState({ panes: [panes[0], { tabs: right, activeTabId: right[0]?.id ?? null }] });
  }

  beforeEach(() => useAppStore.setState(useAppStore.getInitialState()));

  it("chi lo mostra senza modifiche mostra il file nuovo, una volta per riquadro", () => {
    show([rich("a", "/x/a.md", "nuovo"), rich("b", "/x/b.md", "vecchio")], [rich("b2", "/x/b.md", "vecchio")]);
    useAppStore.getState().savedAs("a", { path: "/x/b.md", title: "b" });
    const { panes, tabs } = useAppStore.getState();
    expect(tabs.map((t) => t.id)).toEqual(["a"]);
    expect(panes[1].tabs).toMatchObject([{ path: "/x/b.md", title: "b", content: "<p>nuovo</p>" }]);
    expect(panes[1].tabs[0]!.id).not.toBe("b2");
    expect(panes[1].activeTabId).toBe(panes[1].tabs[0]!.id);
  });

  it("le modifiche non salvate diventano un documento senza file, lo stesso nei due riquadri", () => {
    show([rich("a", "/x/a.md", "nuovo"), rich("b", "/x/b.md", "mio", true)], [rich("b2", "/x/b.md", "mio", true)]);
    useAppStore.getState().savedAs("a", { path: "/x/b.md" });
    const { panes } = useAppStore.getState();
    const [mine, twin] = [panes[0].tabs[1]!, panes[1].tabs[0]!];
    expect(mine).toMatchObject({ id: "b", path: NEW_FILE, content: "<p>mio</p>", isUnsaved: true, lastKnownMtime: undefined });
    expect(twin).toMatchObject({ id: "b2", path: NEW_FILE, twinKey: mine.twinKey });
  });

  it("uno script rimasto senza file tiene il suo nome, e si salva con quello", async () => {
    show([rich("a", "/x/a.md", "nuovo"), codeTab({ id: "b", path: "/x/b.py", title: "b", codeLanguage: "python", isUnsaved: true })], []);
    useAppStore.getState().savedAs("a", { path: "/x/b.py", title: "b" });
    expect(useAppStore.getState().tabs[1]).toMatchObject({ id: "b", path: NEW_FILE, title: "b.py" });
    useAppStore.getState().switchTab("b");
    vi.mocked(saveDialog).mockResolvedValue(null);
    await saveDocumentAs();
    expect(saveDialog).toHaveBeenCalledWith(expect.objectContaining({ defaultPath: "b.py" }));
  });

  it("salvare sul proprio file non tocca la gemella", () => {
    show([rich("a", "/x/a.md", "uno")], [rich("a2", "/x/a.md", "uno")]);
    useAppStore.getState().savedAs("a", { path: "/x/a.md", isUnsaved: false });
    expect(useAppStore.getState().panes[1].tabs[0]).toMatchObject({ id: "a2", path: "/x/a.md" });
  });
});

describe("saving documents that cannot be written", () => {
  const md: Tab = { id: "md-1", path: "/x/b.md", title: "b", content: "<p>ciao</p>", isUnsaved: true };
  let editor: Editor | null = null;
  let root: Root | null = null;

  beforeEach(() => {
    vi.clearAllMocks();
    useAppStore.setState(useAppStore.getInitialState());
  });

  afterEach(async () => {
    await act(async () => root?.unmount());
    root = null;
    editor?.destroy();
    editor = null;
  });

  function failWrites(error: string) {
    vi.mocked(invoke).mockImplementation(async (cmd) => {
      if (cmd === "atomic_write_file") throw error;
      return undefined;
    });
  }

  it("un documento in sola lettura non si salva e lo dice", async () => {
    showTabs([md], "md-1");
    editor = new Editor({ extensions: [StarterKit], content: md.content });
    useAppStore.setState({ editor: editor as never });
    failWrites("READ_ONLY_FILE");

    await expect(saveCurrentDocument()).resolves.toBe(false);

    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/«b\.md».*sola lettura/), expect.anything());
    expect(useAppStore.getState().panes[0].tabs[0]!.isUnsaved).toBe(true);
  });

  it("un documento che non si salva per un altro motivo lo dice comunque", async () => {
    showTabs([md], "md-1");
    editor = new Editor({ extensions: [StarterKit], content: md.content });
    useAppStore.setState({ editor: editor as never });
    failWrites("Failed to rename /x/b.md.1.0.tmp to /x/b.md: Input/output error");

    await expect(saveCurrentDocument()).resolves.toBe(false);

    // Which file: with several tabs, an anonymous message says nothing.
    expect(toast.error).toHaveBeenCalledWith("Impossibile salvare «b.md».", expect.anything());
  });

  it("l'autosalvataggio di un documento in sola lettura lo dice, con un avviso solo per file", async () => {
    showTabs([md], "md-1");
    failWrites("READ_ONLY_FILE");
    function Harness() {
      useAutoSave(0);
      return null;
    }
    root = createRoot(document.createElement("div"));
    await act(async () => root!.render(createElement(Harness)));

    for (const attempt of [1, 2]) {
      await act(async () => {
        window.dispatchEvent(new Event("blur"));
        await vi.waitFor(() => expect(toast.error).toHaveBeenCalledTimes(attempt));
      });
    }

    const [first, second] = vi.mocked(toast.error).mock.calls;
    expect(first![0]).toMatch(/«b\.md».*sola lettura/);
    // The same id: the second failure replaces the first message instead of stacking.
    expect(first![1]).toMatchObject({ id: expect.any(String) });
    expect(second![1]).toEqual(first![1]);
  });

  it("due file diversi hanno ciascuno il suo avviso", async () => {
    const other: Tab = { ...md, id: "md-2", path: "/x/c.md", title: "c" };
    showTabs([md, other], "md-1");
    editor = new Editor({ extensions: [StarterKit], content: md.content });
    useAppStore.setState({ editor: editor as never });
    failWrites("READ_ONLY_FILE");

    await saveCurrentDocument();
    showTabs([md, other], "md-2");
    useAppStore.setState({ editor: editor as never });
    await saveCurrentDocument();

    const [first, second] = vi.mocked(toast.error).mock.calls;
    expect(first![1]).not.toEqual(second![1]);
  });

  it("«Salva con nome» sopra un file in sola lettura lo dice", async () => {
    showTabs([md], "md-1");
    editor = new Editor({ extensions: [StarterKit], content: md.content });
    useAppStore.setState({ editor: editor as never });
    vi.mocked(saveDialog).mockResolvedValue("/y/nuovo.md");
    failWrites("READ_ONLY_FILE");

    await expect(saveDocumentAs()).resolves.toBe(false);

    expect(toast.error).toHaveBeenCalledWith(expect.stringMatching(/«nuovo\.md».*sola lettura/), expect.anything());
    expect(useAppStore.getState().panes[0].tabs[0]!.path).toBe("/x/b.md");
  });

  it("saveAllDocuments riporta una volta sola un file aperto nei due riquadri", async () => {
    const right: Tab = { ...md, id: "md-2" };
    useAppStore.setState({
      panes: [
        { tabs: [md], activeTabId: md.id },
        { tabs: [right], activeTabId: right.id },
      ],
      tabs: [md],
      activeTabId: md.id,
      activePaneIndex: 0,
      editor: null,
      editorsByPane: [null, null],
    });
    failWrites("READ_ONLY_FILE");

    const failures = await saveAllDocuments();

    expect(failures.map((f) => f.path)).toEqual(["/x/b.md"]);
  });
});

describe("a file that someone else wrote", () => {
  const tab = codeTab({ textEncoding: { encoding: "utf-8", bom: false }, lastKnownMtime: 1000 });
  let answer = false;

  beforeEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "get_file_mtime" ? 2000 : null));
    vi.mocked(ask).mockReset();
    vi.mocked(ask).mockImplementation(async () => answer);
    showTabs([tab], tab.id);
  });

  it("while its save was waiting is not written over, and the tab stays unsaved", async () => {
    // The date it had when the auto-save looked at it.
    expect(await saveTab(tab, 1000)).toBe(false);
    expect(invokeCalls("write_text_file")).toHaveLength(0);
    expect(useAppStore.getState().tabs[0]!.isUnsaved).toBe(true);
    expect(await saveTab(tab, 2000)).toBe(true);
    expect(invokeCalls("write_text_file")).toHaveLength(1);
    expect(ask).not.toHaveBeenCalled();
  });

  it("is written over by ⌘S only if the user says so", async () => {
    answer = false;
    expect(await saveCurrentDocument()).toBe(false);
    expect(invokeCalls("write_text_file")).toHaveLength(0);
    useAppStore.setState((s) => ({ panes: [{ ...s.panes[0], tabs: [tab] }, s.panes[1]], tabs: [tab] }));
    answer = true;
    expect(await saveCurrentDocument()).toBe(true);
    expect(ask).toHaveBeenCalledTimes(2);
    expect(invokeCalls("write_text_file")).toHaveLength(1);
  });

  it("keeps the window open, if the user does not write over it", async () => {
    answer = false;
    const failures = await saveAllDocuments();
    expect(failures.map((failure) => failure.path)).toEqual([tab.path]);
    expect(ask).toHaveBeenCalledTimes(1);
    expect(invokeCalls("write_text_file")).toHaveLength(0);
    // They have just said it: it is not an error to tell.
    vi.mocked(toast.error).mockClear();
    await reportSaveError(failures[0]!.error, tab.path);
    expect(toast.error).not.toHaveBeenCalled();
  });
});
