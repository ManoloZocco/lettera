import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Editor } from "@tiptap/core";
import { TextSelection } from "@tiptap/pm/state";
import { useAppStore, type Tab, type PaneState } from "@/stores/app-store";
import { flushEditorContent } from "@/lib/editor-content-flush";
import { TipTapEditor } from "./TipTapEditor";

vi.mock("@tauri-apps/api/core", () => ({
  // On disk every document still reads "uno".
  invoke: vi.fn(async (command: string) => (command === "read_file" ? "uno\n" : null)),
  convertFileSrc: (p: string) => p,
}));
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
});
