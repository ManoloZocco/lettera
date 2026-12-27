import { act } from "react";
import i18n from "i18next";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { findTab } from "@/lib/tab-text";
import { applyRestoredVersion } from "@/lib/history-store";
import { useAppStore, type Tab } from "@/stores/app-store";
import { CardModeView } from "./CardModeView";
import { DEFAULT_CARD_SETTINGS } from "./types";
import { serializeCardDocument } from "./useCardDocument";

const PATH = "/doc/carte.md";
/** The disk: the text of the file and its date. */
let disk = { text: "", date: 1 };

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: vi.fn(), convertFileSrc: (p: string) => p }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}), emit: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: vi.fn(async () => false), open: vi.fn(), save: vi.fn() }));

interface Shown {
  slide: { id: string; content: string };
  settings: { fontSize: number };
  onContentChange: (id: string, html: string) => void;
  onFontSizeFit: (id: string, size: number | null) => void;
}
/** What each view gives to its cards, by tab and place. */
const shown: Record<string, Shown[]> = {};
vi.mock("./CardSlide", async () => {
  const { useContext } = await import("react");
  return {
    CardSlide: (props: Shown & { index: number }) => {
      (shown[useContext(ViewOf)] ??= [])[props.index] = props;
      return null;
    },
  };
});
const { createContext } = await vi.importActual<typeof import("react")>("react");
const ViewOf = createContext("");

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const raw = serializeCardDocument({
  settings: DEFAULT_CARD_SETTINGS,
  slides: [{ id: "s1", content: "<p>una</p>" }, { id: "s2", content: "<p>due</p>" }],
});
const cards = (id: string, patch: Partial<Tab> = {}): Tab => ({
  id, path: PATH, title: "carte", content: raw, isUnsaved: false, isCardMode: true, lastKnownMtime: 1, ...patch,
});
const rich = (id: string): Tab => ({ id, path: PATH, title: "carte", content: "<p>uno</p>", isUnsaved: false, lastKnownMtime: 1 });
const other: Tab = { id: "x", path: "/doc/x.md", title: "x", content: "<p>x</p>", isUnsaved: false };

/** The card tab in front in each pane, as EditorPane shows it. */
function Panes() {
  const panes = useAppStore((s) => s.panes);
  return panes.map((pane, index) => {
    const tab = pane.tabs.find((t) => t.id === pane.activeTabId);
    return tab?.isCardMode ? (
      <ViewOf.Provider key={`${index}-${tab.id}`} value={tab.id}>
        <CardModeView tabId={tab.id} content={tab.content} />
      </ViewOf.Provider>
    ) : null;
  });
}

describe("le card dello stesso file nei due riquadri", () => {
  let root: Root;
  let page: HTMLElement;

  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    disk = { text: raw, date: 1 };
    vi.mocked(ask).mockClear();
    vi.mocked(invoke).mockReset().mockImplementation(async (command, args) => {
      const { path, content } = (args ?? {}) as { path?: string; content?: string };
      if (path !== PATH) return null;
      if (command === "get_file_mtime") return disk.date;
      if (command === "read_file") return disk.text;
      if (command === "file_exists") return true;
      if (content !== undefined) disk = { text: content, date: disk.date + 1 };
      return null;
    });
    for (const id of Object.keys(shown)) delete shown[id];
    useAppStore.setState(useAppStore.getInitialState());
    page = document.createElement("div");
    document.body.append(page);
    root = createRoot(page);
  });
  afterEach(() => {
    act(() => root.unmount());
    page.remove();
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  const start = async (left: Tab[], right: Tab[]) => {
    useAppStore.setState({
      splitMode: "horizontal",
      panes: [{ tabs: left, activeTabId: left[0]!.id }, { tabs: right, activeTabId: right[0]?.id ?? null }],
      tabs: left,
      activeTabId: left[0]!.id,
      activePaneIndex: 0,
    });
    await act(async () => root.render(<Panes />));
  };
  const settle = () => act(async () => void (await vi.dynamicImportSettled()));
  const wait = (ms = 2500) =>
    act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
      await vi.dynamicImportSettled();
    });
  const type = (id: string, index: number, text: string) =>
    act(async () => shown[id]![index]!.onContentChange(shown[id]![index]!.slide.id, `<p>${text}</p>`));
  const texts = (id: string) => shown[id]!.map((s) => s.slide.content.trim());
  const store = () => useAppStore.getState();
  const all = () => store().panes.flatMap((p) => p.tabs);

  it("quello che si scrive in uno si vede subito nell'altro, e il file ha tutto", async () => {
    await start([cards("a")], [cards("b")]);
    await type("a", 0, "di a");
    expect(texts("b")).toEqual(["<p>di a</p>", "<p>due</p>"]);
    await type("b", 1, "di b");
    expect(texts("a")).toEqual(["<p>di a</p>", "<p>di b</p>"]);
    await wait();
    expect(disk.text).toContain("di a");
    expect(disk.text).toContain("di b");
    expect(all().map((t) => t.isUnsaved)).toEqual([false, false]);
  });

  it("anche l'aspetto è uno solo", async () => {
    await start([cards("a")], [cards("b")]);
    await act(async () => store().setActiveCardSettings({ ...store().activeCardSettings!, fontSize: 55 }));
    expect(shown.b![0]!.settings.fontSize).toBe(55);
    await act(async () => store().setActivePaneIndex(1));
    expect(store().activeCardSettings!.fontSize).toBe(55);
    await wait();
    expect(disk.text).toContain("fontSize: 55");
  });

  it("la misura del testo la decide il riquadro in uso, senza rimpalli", async () => {
    await start([cards("a")], [cards("b")]);
    await act(async () => shown.b![0]!.onFontSizeFit(shown.b![0]!.slide.id, 20));
    expect(all().map((t) => t.isUnsaved)).toEqual([false, false]);
  });

  it("chi chiude una scheda appena scritta lascia il salvataggio all'altra", async () => {
    await start([cards("a"), other], [cards("b")]);
    await type("a", 0, "appena scritta");
    await act(async () => store().closeTab("a"));
    await wait();
    expect(disk.text).toContain("appena scritta");
    expect(findTab("b")!.isUnsaved).toBe(false);
  });

  it("una scheda spostata sull'altra porta con sé il salvataggio", async () => {
    await start([cards("a")], [cards("b")]);
    await type("b", 0, "appena scritta");
    await act(async () => store().moveTabToOtherPane("a"));
    await wait();
    expect(all()).toHaveLength(1);
    expect(disk.text).toContain("appena scritta");
    expect(all()[0]!.isUnsaved).toBe(false);
  });

  it("se il salvataggio non riesce, riprova anche con quella scheda chiusa", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    await start([cards("a"), other], [cards("b")]);
    const usual = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "atomic_write_file") throw new Error("disco assente");
      return usual(command, args);
    });
    await type("a", 0, "da salvare");
    await wait();
    expect(findTab("b")).toMatchObject({ isUnsaved: true, saveFailed: true });
    await act(async () => store().closeTab("a"));
    vi.mocked(invoke).mockImplementation(usual);
    await wait(60_000);
    expect(disk.text).toContain("da salvare");
    expect(findTab("b")).toMatchObject({ isUnsaved: false, saveFailed: false });
  });

  it("chi esce mentre il salvataggio aspetta non si trova l'HTML nel file", async () => {
    await start([cards("a")], []);
    const usual = vi.mocked(invoke).getMockImplementation()!;
    let answer = () => {};
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "get_file_mtime") await new Promise<void>((done) => (answer = done));
      return usual(command, args);
    });
    await type("a", 0, "scritta");
    await wait();
    await act(async () => store().toggleCardMode());
    await settle();
    expect(findTab("a")!.isCardMode).toBe(false);
    vi.mocked(invoke).mockImplementation(usual);
    await act(async () => answer());
    await wait();
    expect(disk.text).toBe(raw);
    expect(findTab("a")!.isUnsaved).toBe(true);
  });

  it("chi lascia le card non ne lascia l'aspetto agli altri documenti", async () => {
    await start([cards("a"), other], []);
    expect(store().activeCardSettings).not.toBeNull();
    await act(async () => store().switchTabInPane("x", 0));
    expect(store().activeCardSettings).toBeNull();
  });

  it("annullare una card aggiunta tiene quello che si è scritto dopo", async () => {
    await start([cards("a")], [cards("b")]);
    const add = [...page.querySelectorAll("button")].find((b) => b.textContent === i18n.t("cardMode.addCard", "Add Card"))!;
    await act(async () => add.click());
    expect(shown.b).toHaveLength(3);
    await type("b", 0, "scritta dopo");
    const undo = new KeyboardEvent("keydown", { key: "z", altKey: true, ctrlKey: true, bubbles: true });
    await act(async () => void page.querySelector(".card-mode-view")!.dispatchEvent(undo));
    // The card that goes is drawn until its animation ends.
    expect([...page.querySelectorAll('[role="status"]')].flatMap((n) => n.textContent || [])).toEqual(["– / 2", "– / 2"]);
    expect(texts("a").slice(0, 2)).toEqual(["<p>scritta dopo</p>", "<p>due</p>"]);
  });

  it("chiuderne una non toglie l'aspetto all'altra", async () => {
    await start([cards("a")], [cards("b")]);
    await act(async () => useAppStore.setState((s) => ({ panes: [s.panes[0], { tabs: [other], activeTabId: "x" }] })));
    expect(store().activeCardSettings).not.toBeNull();
  });

  it("aprire nell'altro riquadro card non salvate porta quelle", async () => {
    await start([cards("a")], [other]);
    await type("a", 0, "non salvata");
    await act(async () => store().openFileInPane(PATH, 1));
    await settle();
    const [, twin] = store().panes[1].tabs;
    expect(twin).toMatchObject({ isCardMode: true, isUnsaved: true });
    expect(texts(twin!.id)[0]).toBe("<p>non salvata</p>");
  });

  it("diventano card tutti e due i riquadri, e insieme tornano testo", async () => {
    disk.text = "uno\n";
    await start([rich("a")], [rich("b")]);
    await act(async () => store().toggleCardMode());
    await settle();
    expect(all().map((t) => t.isCardMode)).toEqual([true, true]);
    await type("a", 0, "cambiata");
    const exit = `[title="${i18n.t("cardMode.exit", "Exit Card Mode")}"]`;
    await act(async () => page.querySelector<HTMLButtonElement>(exit)!.click());
    expect(all().map((t) => t.isCardMode)).toEqual([false, false]);
    expect(all().every((t) => t.content.includes("cambiata") && t.isUnsaved)).toBe(true);
  });

  it("uscire con il pulsante tiene quello che l'intestazione ha di suo", async () => {
    await start([cards("a", { content: raw.replace("cardMode: true", "cardMode: true\ntitle: Diario") })], []);
    const exit = `[title="${i18n.t("cardMode.exit", "Exit Card Mode")}"]`;
    await act(async () => page.querySelector<HTMLButtonElement>(exit)!.click());
    expect(findTab("a")!.frontmatter).toBe("---\ntitle: Diario\n---");
  });

  it("una versione ripristinata va in tutte e due", async () => {
    await start([cards("a")], [cards("b")]);
    await act(async () => applyRestoredVersion(PATH, raw.replace("una", "di prima")));
    await wait();
    expect(disk.text).toContain("di prima");
    const [a, b] = all().map((t) => t.id);
    await type(a!, 1, "dopo");
    expect(texts(b!)).toEqual(["<p>di prima</p>", "<p>dopo</p>"]);
  });

  describe("quando il file cambia da fuori", () => {
    const change = () => void (disk = { text: raw.replace("due", "da fuori"), date: 9 });

    it("un file appena aperto chiede prima di scriverci sopra", async () => {
      await start([other], []);
      await act(async () => store().openFile(PATH));
      await settle();
      const id = store().activeTabId!;
      change();
      await type(id, 0, "mia");
      await wait();
      expect(ask).toHaveBeenCalledTimes(1);
      expect(disk.text).toContain("da fuori");
    });

    it("le card senza modifiche si ricaricano, in tutti e due", async () => {
      await start([cards("a")], [cards("b")]);
      change();
      let reloaded = false;
      await act(async () => void (reloaded = await store().reloadTabFromDisk(PATH)));
      expect(reloaded).toBe(true);
      for (const tab of all()) expect(texts(tab.id)[1]).toBe("<p>da fuori</p>");
      expect(all().map((t) => [t.isUnsaved, t.lastKnownMtime])).toEqual([[false, 9], [false, 9]]);
      await wait();
      expect(disk.date).toBe(9);
    });

    it("se non sono più card, si riapre come testo", async () => {
      await start([cards("a")], []);
      disk = { text: "solo testo\n", date: 9 };
      await act(async () => void (await store().reloadTabFromDisk(PATH)));
      expect(all()[0]).toMatchObject({ isCardMode: false, isUnsaved: false, lastKnownMtime: 9 });
      expect(all()[0]!.content).toContain("solo testo");
    });
  });

  it("il file si scrive in un colpo solo", async () => {
    await start([cards("a")], []);
    await type("a", 0, "nuova");
    await wait();
    const commands = vi.mocked(invoke).mock.calls.filter(([, a]) => a && "content" in (a as object) && (a as { path?: string }).path === PATH).map(([c]) => c);
    expect(commands).toEqual(["atomic_write_file"]);
  });
});
