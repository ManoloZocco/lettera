import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Editor } from "@tiptap/core";
import { invoke } from "@tauri-apps/api/core";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import { TextSelection } from "@tiptap/pm/state";
import { useAppStore, type Tab, type PaneState } from "@/stores/app-store";
import { flushEditorContent } from "@/lib/editor-content-flush";
import { applyRestoredVersion } from "@/lib/history-store";
import { saveAllDocuments, saveCurrentDocument, saveDocumentAs } from "@/lib/tauri";
import { TipTapEditor } from "./TipTapEditor";

vi.mock("@tauri-apps/api/core", () => ({
  // On disk every document still reads "uno".
  invoke: vi.fn(async (command: string) => (command === "read_file" ? "uno\n" : null)),
  convertFileSrc: (p: string) => p,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), ask: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}), emit: vi.fn() }));

// The editor no longer serializes the document into the store on every
// keystroke: it marks the tab unsaved at once and writes the HTML when typing
// pauses, or right away when something needs it.

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

function tab(id: string, path: string, content: string): Tab {
  return { id, path, content, title: id, isUnsaved: false };
}

function storeTab(paneIndex: 0 | 1, id: string): Tab {
  return useAppStore.getState().panes[paneIndex].tabs.find((t) => t.id === id)!;
}

describe("TipTapEditor deferred content sync", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;

  async function mount(panes: [PaneState, PaneState]) {
    useAppStore.setState({ panes, tabs: panes[0].tabs, activeTabId: panes[0].activeTabId, activePaneIndex: 0 });
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root!.render(<TipTapEditor content={panes[0].tabs[0]!.content} paneIndex={0} />);
    });
    // TipTap's autofocus puts the cursor at the start on a 0 ms timer: let it land before typing.
    await act(async () => {
      await sleep(20);
    });
    return useAppStore.getState().editorsByPane[0] ?? useAppStore.getState().editor!;
  }

  async function type(text: string) {
    const editor = useAppStore.getState().editor!;
    await act(async () => {
      editor.view.dispatch(editor.view.state.tr.insertText(text, editor.state.doc.content.size - 1));
      await sleep(0);
    });
  }

  /** Two panes, each with its editor on the active tab. */
  async function mountSplit(left: PaneState, right: PaneState) {
    useAppStore.setState({ panes: [left, right], tabs: left.tabs, activeTabId: left.activeTabId, activePaneIndex: 0, splitMode: "horizontal" });
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root!.render(
        <>
          <TipTapEditor content={left.tabs[0]!.content} paneIndex={0} />
          <TipTapEditor content={right.tabs[0]!.content} paneIndex={1} />
        </>,
      );
    });
    await pause(20);
    const { editorsByPane } = useAppStore.getState();
    return [editorsByPane[0]!, editorsByPane[1]!] as const;
  }

  function typeInto(editor: Editor, text: string) {
    editor.view.dispatch(editor.state.tr.insertText(text, editor.state.doc.content.size - 1));
  }

  const pause = (ms: number) => act(async () => void (await sleep(ms)));

  // React runs the tab effect when act() ends: waiting inside the same act()
  // would let the next step in before the swap. 400 ms also cover the pause
  // after which the HTML is written.
  async function show(id: string, waitMs = 0) {
    await act(async () => useAppStore.getState().switchTabInPane(id, 0));
    if (waitMs > 0) await pause(waitMs);
  }

  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  afterEach(() => {
    act(() => root?.unmount());
    container?.remove();
    root = null;
    container = null;
  });

  it("the typewriter follows the keys, and a click only if asked", async () => {
    const editor = await mount([{ tabs: [tab("a", "/doc/a.md", "<p>uno due</p>")], activeTabId: "a" }, { tabs: [], activeTabId: null }]);
    const scrollBy = vi.fn();
    Element.prototype.scrollBy = scrollBy;
    vi.spyOn(editor.view, "coordsAtPos").mockReturnValue({ top: 300, bottom: 320, left: 0, right: 0 });
    await act(async () => useAppStore.setState({ typewriterMode: true }));
    await pause(50);
    scrollBy.mockClear();
    const moveTo = (pos: number, pointer: boolean) => {
      const tr = editor.state.tr.setSelection(TextSelection.create(editor.state.doc, pos));
      editor.view.dispatch(pointer ? tr.setMeta("pointer", true) : tr);
      return pause(50);
    };
    await moveTo(3, true);
    expect(scrollBy).not.toHaveBeenCalled();
    await moveTo(5, false);
    expect(scrollBy).toHaveBeenCalledTimes(1);
  });

  it("marks the tab unsaved at once and writes the HTML once typing pauses", async () => {
    const a = tab("a", "/doc/a.md", "<p>uno</p>");
    await mount([{ tabs: [a], activeTabId: "a" }, { tabs: [], activeTabId: null }]);

    await type(" due");
    expect(storeTab(0, "a").isUnsaved).toBe(true);
    expect(storeTab(0, "a").content).toBe("<p>uno</p>");

    await act(async () => {
      await sleep(400);
    });
    expect(storeTab(0, "a").content).toBe("<p>uno due</p>");
  });

  it("writes pending HTML on demand", async () => {
    const a = tab("a", "/doc/a.md", "<p>uno</p>");
    await mount([{ tabs: [a], activeTabId: "a" }, { tabs: [], activeTabId: null }]);

    await type(" tre");
    flushEditorContent();
    expect(storeTab(0, "a").content).toBe("<p>uno tre</p>");
  });

  it("mirrors every keystroke when the same file is open in the other pane", async () => {
    const a = tab("a", "/doc/a.md", "<p>uno</p>");
    const twin = tab("twin", "/doc/a.md", "<p>uno</p>");
    await mount([{ tabs: [a], activeTabId: "a" }, { tabs: [twin], activeTabId: "twin" }]);

    await type("!");
    expect(storeTab(0, "a").content).toBe("<p>uno!</p>");
    expect(storeTab(1, "twin").content).toBe("<p>uno!</p>");
  });

  it("hands the pending HTML to the tab being left on a tab switch", async () => {
    const a = tab("a", "/doc/a.md", "<p>uno</p>");
    const b = tab("b", "/doc/b.md", "<p>altro</p>");
    await mount([{ tabs: [a, b], activeTabId: "a" }, { tabs: [], activeTabId: null }]);

    await type(" quattro");
    await act(async () => {
      useAppStore.getState().switchTabInPane("b", 0);
      await sleep(0);
    });
    expect(storeTab(0, "a").content).toBe("<p>uno quattro</p>");
    expect(storeTab(0, "b").content).toBe("<p>altro</p>");
  });

  describe("with the same file in both panes", () => {
    const mountBoth = () =>
      mountSplit(
        { tabs: [tab("a", "/doc/a.md", "<p>uno</p>")], activeTabId: "a" },
        { tabs: [tab("twin", "/doc/a.md", "<p>uno</p>")], activeTabId: "twin" },
      );

    it("the other pane catches up with keystrokes that land inside its sync pause", async () => {
      const [left, right] = await mountBoth();
      await act(async () => {
        for (const ch of " XYZ") typeInto(left, ch);
      });
      await act(async () => {
        await sleep(120);
      });
      expect(right.getHTML()).toBe("<p>uno XYZ</p>");
    });

    it("keeps the twin's last keystroke when the split closes right after it", async () => {
      const [left, right] = await mountBoth();
      await act(async () => {
        typeInto(right, " a");
        typeInto(right, "b");
        // Closing the split drops pane 1; its edits are already in pane 0's tab.
        useAppStore.setState((s) => ({ panes: [s.panes[0], { tabs: [], activeTabId: null }] }));
      });
      await act(async () => {
        await sleep(120);
      });
      expect(left.getHTML()).toBe("<p>uno ab</p>");
    });
  });

  // The left pane has two tabs, and the file of the first is open on the right
  // too. Switching to that file used to write its text into the view while it
  // still held the other tab, and came back to a tab with the document parsed
  // when it was first opened, without what was typed since.
  describe("with the file of one tab open in the other pane", () => {
    const mountShared = () =>
      mountSplit(
        { tabs: [tab("a", "/doc/a.md", "<p>uno</p>"), tab("b", "/doc/b.md", "<p>altro</p>")], activeTabId: "a" },
        { tabs: [tab("twin", "/doc/a.md", "<p>uno</p>")], activeTabId: "twin" },
      );

    it("comes back to a tab with what the other pane wrote in its file", async () => {
      const [left, right] = await mountShared();
      await show("b", 400);
      await act(async () => typeInto(right, " due"));
      await pause(400);
      await show("a", 400);
      expect(left.getHTML()).toBe("<p>uno due</p>");

      await act(async () => typeInto(left, " tre"));
      await pause(400);
      expect(right.getHTML()).toBe("<p>uno due tre</p>");
    });

    it("keeps the other tab's text and undo history across a visit to the shared file", async () => {
      const [left] = await mountShared();
      await show("b", 400);
      await act(async () => typeInto(left, " nuovo"));
      await pause(400);
      await show("a", 400);
      await show("b", 400);
      expect(left.getHTML()).toBe("<p>altro nuovo</p>");

      await act(async () => void left.commands.undo());
      expect(left.getHTML()).toBe("<p>altro</p>");
    });

    it("does not put the shared file's text in a tab left right after typing", async () => {
      const [left] = await mountShared();
      await show("b", 400);
      await act(async () => typeInto(left, " nuovo"));
      await show("a", 400);
      expect(storeTab(0, "b").content).toBe("<p>altro nuovo</p>");
      expect(left.getHTML()).toBe("<p>uno</p>");
    });
  });

  // A code tab, an image or Card Mode takes the place of the rich editor, which
  // comes back without its own cache: only the tab in the store is left.
  it("comes back to an edited tab after the editor was unmounted", async () => {
    const a = tab("a", "/doc/a.md", "<p>uno</p>");
    const b = tab("b", "/doc/b.md", "<p>altro</p>");
    await mount([{ tabs: [a, b], activeTabId: "a" }, { tabs: [], activeTabId: null }]);
    await type(" due");
    await show("b", 50);
    await act(async () => root!.render(null));
    await act(async () => root!.render(<TipTapEditor content="<p>altro</p>" paneIndex={0} />));
    await show("a", 50);
    expect(useAppStore.getState().editor!.getHTML()).toBe("<p>uno due</p>");
  });

  it.each([
    ["the tab bar", () => useAppStore.getState().openFileInPane("/doc/a.md", 1)],
    [
      "the sidebar",
      () => {
        useAppStore.getState().setActivePaneIndex(1);
        return useAppStore.getState().openFile("/doc/a.md");
      },
    ],
  ])("opens a file in the other pane from %s with the edits not saved yet", async (_from, open) => {
    const a = tab("a", "/doc/a.md", "<p>uno</p>");
    const b = tab("b", "/doc/b.md", "<p>altro</p>");
    const editor = await mount([{ tabs: [a], activeTabId: "a" }, { tabs: [b], activeTabId: "b" }]);
    await type(" due");
    await act(async () => open());

    const opened = useAppStore.getState().panes[1].tabs.find((t) => t.path === "/doc/a.md")!;
    expect(opened.content).toBe("<p>uno due</p>");
    expect(opened.isUnsaved).toBe(true);
    expect(useAppStore.getState().panes[1].activeTabId).toBe(opened.id);
    expect(editor.getHTML()).toBe("<p>uno due</p>");
  });

  // Where requestIdleCallback exists (Windows) the first parse of a tab can
  // still be waiting when the user types or moves on to the next one.
  describe("while a tab waits for its first parse", () => {
    const PARSE_MS = 400;
    beforeEach(() => {
      vi.stubGlobal("requestIdleCallback", (cb: () => void) => setTimeout(cb, PARSE_MS));
    });
    afterEach(() => {
      vi.unstubAllGlobals();
    });

    const parsed = () => pause(PARSE_MS + 50);

    it("does not write the previous tab's text into it", async () => {
      const a = tab("a", "/doc/a.md", "<p>uno</p>");
      const b = tab("b", "/doc/b.md", "<p>altro</p>");
      const editor = await mount([{ tabs: [a, b], activeTabId: "a" }, { tabs: [], activeTabId: null }]);
      await show("b");
      await type("x");
      await parsed();
      expect(storeTab(0, "b").content).toBe("<p>altro</p>");
      expect(editor.getHTML()).toBe("<p>altro</p>");
    });

    it("shows what the other pane writes in its file meanwhile", async () => {
      const [left, right] = await mountSplit(
        { tabs: [tab("a", "/doc/a.md", "<p>uno</p>"), tab("b", "/doc/b.md", "<p>altro</p>")], activeTabId: "a" },
        { tabs: [tab("twin", "/doc/b.md", "<p>altro</p>")], activeTabId: "twin" },
      );
      await show("b");
      await act(async () => typeInto(right, " nuovo"));
      await parsed();
      expect(left.getHTML()).toBe("<p>altro nuovo</p>");
    });

    it("does not keep the previous tab's text for it when it is passed over", async () => {
      const a = tab("a", "/doc/a.md", "<p>uno</p>");
      const b = tab("b", "/doc/b.md", "<p>altro</p>");
      const editor = await mount([{ tabs: [a, b], activeTabId: "a" }, { tabs: [], activeTabId: null }]);
      await show("b");
      await show("a");
      await parsed();
      await show("b");
      await parsed();
      expect(editor.getHTML()).toBe("<p>altro</p>");
    });
  });

  // A freshly mounted editor already holds the text it was created with: it
  // must not parse it again, which put the cursor back at the start and wiped
  // what was typed meanwhile (launch with a restored tab, first open after
  // closing the last tab, the second pane of a split).
  describe("on the first open of a tab", () => {
    // As in a browser: the idle callback comes well after the 0 ms timer of
    // TipTap's autofocus, so a second parse would land after the test acts.
    const IDLE_MS = 60;
    beforeEach(() => {
      vi.stubGlobal("requestIdleCallback", (cb: () => void) => setTimeout(cb, IDLE_MS));
    });
    afterEach(() => {
      vi.unstubAllGlobals();
    });

    it("keeps a cursor placed right after mounting, and caches the parsed tab", async () => {
      const a = tab("a", "/doc/a.md", "<h1>Lunedì</h1><p>Il tram delle sette arrivò in ritardo.</p>");
      const editor = await mount([{ tabs: [a], activeTabId: "a" }, { tabs: [], activeTabId: null }]);
      await act(async () => {
        editor.view.dispatch(editor.state.tr.setSelection(TextSelection.create(editor.state.doc, 20)));
        await sleep(IDLE_MS * 2);
      });
      expect(editor.state.selection.from).toBe(20);
      expect(storeTab(0, "a").parsedDoc).toBeDefined();
    });

    it("starts from the parsed document of an import, which keeps what HTML loses", async () => {
      const text = "due  spazi";
      const json = { type: "doc", content: [{ type: "paragraph", content: [{ type: "text", text }] }] };
      const a = { ...tab("a", "/doc/a.md", `<p>${text}</p>`), parsedDoc: { html: `<p>${text}</p>`, json } };
      const editor = await mount([{ tabs: [a], activeTabId: "a" }, { tabs: [], activeTabId: null }]);
      await act(async () => sleep(IDLE_MS * 2));
      expect(editor.getText()).toBe(text);
    });

    it("keeps what is typed in the first moments, with its undo history", async () => {
      const a = tab("a", "/doc/a.md", "<p>uno</p>");
      const editor = await mount([{ tabs: [a], activeTabId: "a" }, { tabs: [], activeTabId: null }]);
      await type(" due");
      await act(async () => {
        await sleep(IDLE_MS * 2);
      });
      expect(editor.getText()).toBe("uno due");
      await act(async () => {
        editor.commands.undo();
      });
      expect(editor.getText()).toBe("uno");
    });
  });

  it("a file reloaded from disk right after switching to it does not land in the tab being left", async () => {
    const a = tab("a", "/doc/a.md", "<p>vecchio</p>");
    const b = tab("b", "/doc/b.md", "<p>altro</p>");
    await mount([{ tabs: [a, b], activeTabId: "a" }, { tabs: [], activeTabId: null }]);
    await show("b", 30);
    await act(async () => {
      useAppStore.getState().switchTabInPane("a", 0);
      await useAppStore.getState().reloadTabFromDisk("/doc/a.md");
    });
    await pause(30);
    expect(useAppStore.getState().editor!.getText()).toBe("uno");
    await show("b", 30);
    expect(useAppStore.getState().editor!.getText()).toBe("altro");
  });

  it("a swap overtaken by another tab switch does not put its text in the view", async () => {
    const a = tab("a", "/doc/a.md", "<p>uno</p>");
    const b = tab("b", "/doc/b.md", "<p>altro</p>");
    const blank = tab("blank", "/doc/vuoto.md", "");
    await mount([{ tabs: [a, b, blank], activeTabId: "a" }, { tabs: [], activeTabId: null }]);
    await show("b", 30);
    // Holds the timer that swaps "a" in. A blank tab opened for the first time
    // does not wait for one: it is already shown when that timer goes off.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      await show("a");
      await show("blank");
      await act(async () => void vi.advanceTimersByTime(50));
    } finally {
      vi.useRealTimers();
    }
    expect(useAppStore.getState().editor!.getText()).toBe("");
  });

  // Saving takes time (the file's date, a question, the write itself), and the
  // active tab can change meanwhile. What was saved then went to the tab on
  // screen, and the text on screen could go to the file being saved.
  describe("while a document is being saved", () => {
    const diskInvoke = vi.mocked(invoke).getMockImplementation();
    let disk: Record<string, string> = {};
    let release: () => void = () => {};

    /** Every file written lands in `disk`; `heldCommand` answers only after `release()`. */
    function holdDisk(heldCommand?: "get_file_mtime" | "atomic_write_file") {
      disk = {};
      const held = new Promise<void>((resolve) => (release = resolve));
      vi.mocked(invoke).mockImplementation(async (command, args) => {
        if (command === heldCommand) await held;
        if (command === "get_file_mtime") return 1;
        if (command === "atomic_write_file") {
          const { path, content } = args as { path: string; content: string };
          disk[path] = content;
        }
        return null;
      });
    }

    const twoTabs = (): [PaneState, PaneState] => [
      { tabs: [{ ...tab("a", "/doc/a.md", "<p>uno</p>"), lastKnownMtime: 1 }, tab("b", "/doc/b.md", "<p>altro</p>")], activeTabId: "a" },
      { tabs: [], activeTabId: null },
    ];

    /** Leaving the window saves at once. */
    async function startAutoSave() {
      window.dispatchEvent(new Event("blur"));
      await pause(10);
    }

    async function finishSave() {
      release();
      // The first save loads the modules it needs, which takes longer on a busy machine.
      await act(async () => void (await vi.dynamicImportSettled()));
      await pause(30);
    }

    afterEach(() => {
      vi.mocked(invoke).mockImplementation(diskInvoke!);
    });

    it.each(["get_file_mtime", "atomic_write_file"] as const)(
      "each file and each tab keeps its own text when the tab changes during %s",
      async (heldCommand) => {
        holdDisk(heldCommand);
        await mount(twoTabs());
        await type(" due");
        await startAutoSave();
        await show("b", 30);
        await finishSave();

        expect(disk).toEqual({ "/doc/a.md": "uno due" });
        expect(storeTab(0, "a")).toMatchObject({ content: "<p>uno due</p>", isUnsaved: false });
        expect(storeTab(0, "b")).toMatchObject({ content: "<p>altro</p>", isUnsaved: false });

        await show("a", 30);
        expect(useAppStore.getState().editor!.getText()).toBe("uno due");
      },
    );

    it("does not write a tab closed while its date was being read", async () => {
      holdDisk("get_file_mtime");
      await mount(twoTabs());
      await type(" due");
      await startAutoSave();
      const { panes } = useAppStore.getState();
      await act(async () => useAppStore.setState({ panes: [{ tabs: [panes[0].tabs[1]!], activeTabId: "b" }, panes[1]] }));
      await finishSave();
      expect(disk).toEqual({});
    });

    it("keys typed during the write stay unsaved, and are saved after the next pause", async () => {
      useAppStore.setState((s) => ({ settings: { ...s.settings, autoSaveInterval: 150 } }));
      holdDisk("atomic_write_file");
      await mount(twoTabs());
      await type(" due");
      await startAutoSave();
      await type(" tre");
      // Longer than the interval: the timer of " tre" goes off during the write.
      await pause(200);
      release();
      await pause(30);
      expect(disk["/doc/a.md"]).toBe("uno due");
      expect(storeTab(0, "a").isUnsaved).toBe(true);

      await pause(250);
      expect(disk["/doc/a.md"]).toBe("uno due tre");
      expect(storeTab(0, "a").isUnsaved).toBe(false);
    });

    it.each([
      ["saveCurrentDocument", saveCurrentDocument],
      ["saveAllDocuments", saveAllDocuments],
    ])("%s before the view has changed tab writes the text of the new tab", async (_name, save) => {
      holdDisk();
      await mount(twoTabs());
      await type(" due");
      await show("b", 30);
      await act(async () => {
        useAppStore.getState().switchTabInPane("a", 0);
        await save();
      });
      await pause(30);
      expect(disk).toEqual({ "/doc/a.md": "uno due" });
      expect(storeTab(0, "a").content).toBe("<p>uno due</p>");
      expect(storeTab(0, "b").content).toBe("<p>altro</p>");
    });

    it("«Save as» saves the tab it was asked for, even if another one is shown when the dialog closes", async () => {
      holdDisk();
      let choose: (path: string) => void = () => {};
      vi.mocked(saveDialog).mockReturnValue(new Promise((resolve) => (choose = resolve)));
      await mount(twoTabs());
      await type(" due");
      const saved = saveDocumentAs();
      await pause(10);
      await show("b", 30);
      choose("/doc/nuovo.md");
      await act(async () => void (await saved));

      expect(disk).toEqual({ "/doc/nuovo.md": "uno due" });
      expect(storeTab(0, "a")).toMatchObject({ path: "/doc/nuovo.md", content: "<p>uno due</p>", isUnsaved: false });
      expect(storeTab(0, "b")).toMatchObject({ path: "/doc/b.md", content: "<p>altro</p>" });
    });

    it("a restored version goes to its file, not to the tab shown when it arrives", async () => {
      holdDisk();
      await mount(twoTabs());
      await show("b", 30);
      await act(async () => applyRestoredVersion("/doc/a.md", "prima\n"));
      expect(storeTab(0, "a")).toMatchObject({ content: "<p>prima</p>\n", isUnsaved: true });
      expect(storeTab(0, "b")).toMatchObject({ content: "<p>altro</p>", isUnsaved: false });
      expect(useAppStore.getState().editor!.getText()).toBe("altro");
    });
  });
});
