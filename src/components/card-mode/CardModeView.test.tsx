import { act } from "react";
import i18n from "i18next";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { useAppStore, type PaneState, type Tab } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";
import { applyRestoredVersion } from "@/lib/history-store";
import { documentFileText } from "@/lib/tab-text";
import { editorWith } from "@/test/editor-with";
import { setShownTabId } from "@/lib/shown-tab";
import { CardModeView } from "./CardModeView";
import { DEFAULT_CARD_SETTINGS } from "./types";
import { serializeCardDocument } from "./useCardDocument";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: vi.fn(async () => null), convertFileSrc: (p: string) => p }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}), emit: vi.fn() }));

/** What the user types in the first card reaches the view through this. */
let typeInCard: (html: string) => void = () => {};
let shownInCard = "";
/** The texts of all the cards, as they are shown. */
const shownInCards: string[] = [];
vi.mock("./CardSlide", () => ({
  CardSlide: (props: { index: number; slide: { id: string; content: string }; onContentChange: (id: string, html: string) => void }) => {
    shownInCard = props.slide.content;
    shownInCards[props.index] = props.slide.content;
    if (props.index === 0) typeInCard = (html) => props.onContentChange(props.slide.id, html);
    return null;
  },
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const raw = serializeCardDocument({ settings: DEFAULT_CARD_SETTINGS, slides: [{ id: "s1", content: "<p>scheda</p>" }] } as never);
const sheet = (id: string, path: string, content: string): Tab => ({ id, path, title: id, content, isUnsaved: false });
const cards = (id: string, path: string): Tab => ({ ...sheet(id, path, raw), isCardMode: true });

function seed(left: PaneState, right: PaneState = { tabs: [], activeTabId: null }) {
  const active = left.tabs.find((t) => t.id === left.activeTabId)!;
  useAppStore.setState({ panes: [left, right], tabs: left.tabs, activeTabId: left.activeTabId, activePaneIndex: 0, currentFile: active.path });
}

const tabOf = (id: string) => useAppStore.getState().panes.flatMap((p) => p.tabs).find((t) => t.id === id)!;
const written = () => vi.mocked(invoke).mock.calls.filter(([, a]) => (a as { path?: string } | undefined)?.path === "/doc/carte.md" && "content" in (a as object)).map(([, a]) => (a as { content: string }).content);
const lastWritten = () => written().slice(-1)[0];

describe("Card Mode writes in its own tab", () => {
  let root: Root | null = null;
  let view: HTMLElement;
  const exitButton = () => view.querySelector<HTMLButtonElement>(`[title="${i18n.t("cardMode.exit", "Exit Card Mode")}"]`)!;

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    vi.mocked(invoke).mockClear();
    useAppStore.setState(useAppStore.getInitialState());
  });

  afterEach(() => {
    act(() => root?.unmount());
    root = null;
    vi.useRealTimers();
  });

  async function mount(tab: Tab) {
    view = document.createElement("div");
    root = createRoot(view);
    await act(async () => root!.render(<CardModeView tabId={tab.id} content={tab.content} />));
  }

  const type = (html: string) => act(async () => typeInCard(html));
  const wait = (ms: number) =>
    act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
      await vi.dynamicImportSettled();
    });

  it("leaves another untitled sheet alone", async () => {
    const card = cards("carte", NEW_FILE);
    seed({ tabs: [sheet("romanzo", NEW_FILE, "<p>romanzo</p>"), card], activeTabId: "carte" });
    await mount(card);
    await type("<p>nuova</p>");
    await wait(2500);
    expect(tabOf("romanzo")).toMatchObject({ content: "<p>romanzo</p>", isUnsaved: false });
    expect(tabOf("carte").content).toContain("nuova");
    expect(tabOf("carte").isUnsaved).toBe(true);
  });

  it("takes no changes while an update is being installed", async () => {
    const card = cards("carte", "/doc/carte.md");
    seed({ tabs: [card], activeTabId: "carte" });
    useAppStore.setState({ isUpdating: true });
    await mount(card);
    const container = view.querySelector<HTMLElement>(".card-mode-view")!;
    expect(container.inert).toBe(true);
    await act(async () => useAppStore.setState({ isUpdating: false }));
    expect(container.inert).toBe(false);
  });

  it("marks its tab saved in the pane that is not the active one", async () => {
    const card = cards("carte", "/doc/carte.md");
    seed({ tabs: [sheet("a", "/doc/a.md", "<p>uno</p>")], activeTabId: "a" }, { tabs: [card], activeTabId: "carte" });
    await mount(card);
    await type("<p>nuova</p>");
    expect(tabOf("carte").isUnsaved).toBe(true);
    await wait(2500);
    expect(lastWritten()).toContain("nuova");
    expect(tabOf("carte").isUnsaved).toBe(false);
    expect(tabOf("carte").content).toContain("nuova");
    expect(tabOf("a")).toMatchObject({ content: "<p>uno</p>", isUnsaved: false });
  });

  it("tries again by itself when the file could not be written, as when its disk is away", async () => {
    const card = cards("carte", "/doc/carte.md");
    seed({ tabs: [card], activeTabId: "carte" });
    await mount(card);
    const normal = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (args && "content" in args) throw new Error("no disk");
      return normal(command, args);
    });
    await type("<p>nuova</p>");
    await wait(2500);
    expect(tabOf("carte")).toMatchObject({ isUnsaved: true, saveFailed: true });
    await wait(10_000);
    expect(tabOf("carte").isUnsaved).toBe(true);
    vi.mocked(invoke).mockImplementation(normal);
    vi.mocked(invoke).mockClear();
    await wait(10_000);
    expect(lastWritten()).toContain("nuova");
    expect(tabOf("carte")).toMatchObject({ isUnsaved: false, saveFailed: false });
    await wait(20_000);
    expect(written()).toHaveLength(1);
  });

  it("saves what was just typed when the user goes to another tab", async () => {
    const card = cards("carte", "/doc/carte.md");
    seed({ tabs: [card, sheet("a", "/doc/a.md", "<p>uno</p>")], activeTabId: "carte" });
    await mount(card);
    await type("<p>nuova</p>");
    await act(async () => useAppStore.getState().switchTabInPane("a", 0));
    await act(async () => root!.unmount());
    root = null;
    await wait(2500);
    expect(tabOf("carte").content).toContain("nuova");
    expect(lastWritten()).toContain("nuova");
    expect(tabOf("carte").isUnsaved).toBe(false);
  });

  it("goes back to rich text with what was just typed", async () => {
    const card = cards("carte", "/doc/carte.md");
    seed({ tabs: [card], activeTabId: "carte" });
    await mount(card);
    await type("<p>nuova</p>");
    await act(async () => {
      useAppStore.getState().toggleCardMode();
      await vi.dynamicImportSettled();
    });
    await act(async () => root!.unmount());
    root = null;
    await wait(2500);
    expect(tabOf("carte")).toMatchObject({ isCardMode: false, isUnsaved: true });
    expect(tabOf("carte").content).toContain("nuova");
    expect(tabOf("carte").content).not.toContain("cardMode");
    expect(written()).toEqual([]);
  });

  it("keeps its own look when another card document is open beside it", async () => {
    const other = serializeCardDocument({ settings: { ...DEFAULT_CARD_SETTINGS, aspectRatio: "1:1", fontSize: 30 }, slides: [{ id: "s1", content: "<p>altra</p>" }] } as never);
    const card = cards("carte", "/doc/carte.md");
    const beside: Tab = { ...cards("altra", "/doc/altra.md"), content: other };
    seed({ tabs: [card], activeTabId: "carte" }, { tabs: [beside], activeTabId: "altra" });
    root = createRoot(document.createElement("div"));
    await act(async () =>
      root!.render(
        <>
          <CardModeView tabId="carte" content={card.content} />
          <CardModeView tabId="altra" content={other} />
        </>,
      ),
    );
    await wait(2500);
    await act(async () => useAppStore.getState().setActivePaneIndex(1));
    await wait(2500);
    expect(written()).toEqual([]);
    expect(tabOf("carte").content).toBe(raw);
    expect(tabOf("altra").content).toBe(other);
    expect(useAppStore.getState().activeCardSettings?.fontSize).toBe(30);
  });

  it("shows a restored version, and saves that one", async () => {
    const card = cards("carte", "/doc/carte.md");
    seed({ tabs: [card], activeTabId: "carte" });
    // As EditorPane mounts it: one view per tab id.
    function Shown() {
      const tab = useAppStore((s) => s.panes[0].tabs[0]!);
      return tab.isCardMode ? <CardModeView key={tab.id} tabId={tab.id} content={tab.content} /> : null;
    }
    root = createRoot(document.createElement("div"));
    await act(async () => root!.render(<Shown />));
    await act(async () => applyRestoredVersion("/doc/carte.md", raw.replace("scheda", "di prima")));
    const restored = () => useAppStore.getState().panes[0].tabs[0]!;
    expect(restored()).toMatchObject({ isCardMode: true, isUnsaved: true });
    expect(useAppStore.getState().activeTabId).toBe(restored().id);
    expect(shownInCard).toContain("di prima");
    await type("<p>di prima, e poi</p>");
    await wait(2500);
    expect(lastWritten()).toContain("di prima, e poi");
    expect(lastWritten()).toContain("cardMode: true");
    expect(restored().isUnsaved).toBe(false);
  });

  it("gives its latest cards to what reads the document, before they are saved", async () => {
    const card = cards("carte", "/doc/carte.md");
    seed({ tabs: [card], activeTabId: "carte" });
    await mount(card);
    await type("<p>appena scritta</p>");
    expect(documentFileText(tabOf("carte"))).toContain("appena scritta");
  });

  it("does not mix its text with a rich-text copy of the same file", async () => {
    const card = cards("carte", "/doc/carte.md");
    seed({ tabs: [card], activeTabId: "carte" }, { tabs: [sheet("copia", "/doc/carte.md", "<p>copia</p>")], activeTabId: "copia" });
    useAppStore.getState().updateTab("copia", { content: "<p>copia scritta</p>" }, { syncMatchingPath: true });
    expect(tabOf("carte").content).toBe(raw);
    await act(async () => applyRestoredVersion("/doc/carte.md", raw.replace("scheda", "di prima")));
    expect(tabOf("copia").content).toContain("di prima");
    expect(tabOf("copia").content).not.toContain("cardMode");
    expect(useAppStore.getState().panes[0].tabs[0]!.content).toContain("cardMode: true");
  });

  it("keeps what the frontmatter has that is not of the cards", async () => {
    const card = { ...cards("carte", "/doc/carte.md"), content: raw.replace("cardMode: true", "cardMode: true\ntitle: Diario\ntags:\n  - a") };
    seed({ tabs: [card], activeTabId: "carte" });
    await mount(card);
    await type("<p>nuova</p>");
    await wait(2500);
    expect(lastWritten()).toMatch(/title: Diario\ntags:\n {2}- a/);
    await act(async () => {
      useAppStore.getState().toggleCardMode();
      await vi.dynamicImportSettled();
    });
    expect(tabOf("carte").frontmatter).toBe("---\ntitle: Diario\ntags:\n  - a\n---");
    await act(async () => {
      useAppStore.getState().toggleCardMode();
      await vi.dynamicImportSettled();
    });
    expect(tabOf("carte").content).toMatch(/title: Diario\ntags:/);
  });

  describe("who leaves the cards of a document", () => {
    const html = `<h1>Titolo</h1>${`<p>${"parola ".repeat(120).trim()}</p>`.repeat(3)}`;
    // jsdom lays nothing out: a text is as high as it is long, or it would all be in one card.
    beforeEach(() => {
      vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
        return this.textContent!.length;
      });
    });
    afterEach(() => vi.restoreAllMocks());
    const toggle = () =>
      act(async () => {
        useAppStore.getState().toggleCardMode();
        await vi.dynamicImportSettled();
      });
    const enter = async (isUnsaved = false) => {
      seed({ tabs: [{ ...sheet("carte", "/doc/carte.md", html), frontmatter: "---\ntitle:   Diario\n---", isUnsaved }], activeTabId: "carte" });
      await toggle();
      // The frontmatter and four cards.
      expect(tabOf("carte").content.split("\n---\n")).toHaveLength(5);
      await mount(tabOf("carte"));
      await wait(2500);
    };

    it("finds it as it was, if they changed nothing", async () => {
      await enter();
      await toggle();
      expect(tabOf("carte")).toMatchObject({ content: html, frontmatter: "---\ntitle:   Diario\n---", isCardMode: false, isUnsaved: false });
      expect(tabOf("carte").beforeCards).toBeUndefined();
      expect(written()).toEqual([]);
    });

    it("finds it as it was with the button too, still to be saved if it was", async () => {
      await enter(true);
      await act(async () => exitButton().click());
      expect(tabOf("carte")).toMatchObject({ content: html, isCardMode: false, isUnsaved: true });
    });

    it("saves it again if its file has the cards", async () => {
      await enter();
      const first = shownInCards[0]!;
      await type("<p>altro</p>");
      await wait(2500);
      expect(lastWritten()).toContain("cardMode: true");
      await type(first);
      await wait(2500);
      expect(tabOf("carte").isUnsaved).toBe(false);
      await toggle();
      expect(tabOf("carte")).toMatchObject({ content: html, isCardMode: false, isUnsaved: true });
    });

    it("keeps the lines between the cards, if they worked on them", async () => {
      await enter();
      await type("<p>nuova</p>");
      await toggle();
      expect(tabOf("carte")).toMatchObject({ isCardMode: false, isUnsaved: true });
      expect(tabOf("carte").content).toContain("nuova");
      expect(tabOf("carte").content).toContain("<hr");
      expect(tabOf("carte").beforeCards).toBeUndefined();
    });
  });

  it("does not turn into cards a document whose frontmatter cannot be read", async () => {
    const doc = { ...sheet("a", "/doc/a.md", "<p>uno</p>"), frontmatter: "---\ntitolo: [a\n---" };
    seed({ tabs: [doc], activeTabId: "a" });
    await act(async () => {
      useAppStore.getState().toggleCardMode();
      await vi.dynamicImportSettled();
    });
    expect(tabOf("a")).toMatchObject({ content: "<p>uno</p>", frontmatter: doc.frontmatter });
    expect(tabOf("a").isCardMode).toBeFalsy();
  });

  it("leaves the editor of the other pane in use when it goes", async () => {
    const card = cards("carte", "/doc/carte.md");
    seed({ tabs: [sheet("a", "/doc/a.md", "<p>uno</p>")], activeTabId: "a" }, { tabs: [card], activeTabId: "carte" });
    await mount(card);
    const editor = editorWith("<p>uno</p>");
    useAppStore.setState({ editor: editor as never });
    await act(async () => root!.unmount());
    root = null;
    expect(useAppStore.getState().editor).toBe(editor);
  });

  it("goes back to rich text when the restored version is from before the cards", async () => {
    seed({ tabs: [cards("carte", "/doc/carte.md")], activeTabId: "carte" });
    await act(async () => applyRestoredVersion("/doc/carte.md", "---\ntitolo: x\n---\n\nprima delle card\n"));
    const [tab] = useAppStore.getState().panes[0].tabs;
    expect(tab).toMatchObject({ isCardMode: false, isUnsaved: true });
    expect(tab!.content).toContain("prima delle card");
    expect(tab!.content).not.toContain("titolo");
    expect(tab!.frontmatter).toContain("titolo: x");
  });

  it("turns into cards the document it was asked for, even if another tab is shown by then", async () => {
    seed({ tabs: [sheet("a", "/doc/a.md", "<p>uno</p>"), sheet("b", "/doc/b.md", "<p>altro</p>")], activeTabId: "a" });
    const editor = editorWith("<p>uno</p>");
    setShownTabId(editor, "a");
    useAppStore.setState({ editor: editor as never, editorsByPane: [editor as never, null] });
    await act(async () => {
      useAppStore.getState().toggleCardMode();
      useAppStore.getState().switchTabInPane("b", 0);
      editor.commands.setContent("<p>altro</p>");
      setShownTabId(editor, "b");
      await vi.dynamicImportSettled();
    });
    expect(tabOf("a").isCardMode).toBe(true);
    expect(tabOf("a").content).toContain("uno");
    expect(tabOf("a").content).not.toContain("altro");
    expect(tabOf("b")).toMatchObject({ content: "<p>altro</p>" });
    editor.destroy();
  });
});
