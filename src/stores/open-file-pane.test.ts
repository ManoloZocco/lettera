import { beforeEach, describe, expect, it, vi } from "vitest";

const readFile = vi.fn();
vi.mock("@/lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/tauri")>()),
  readFile: (...args: unknown[]) => readFile(...args),
  getFileMtime: async () => 1000,
  registerTrustedScope: async () => {},
}));

import { useAppStore, type Tab } from "./app-store";

const tab = (id: string): Tab => ({ id, path: `/tmp/${id}.md`, content: `<p>${id}</p>`, title: id, isUnsaved: false });

describe("openFile con lo schermo diviso", () => {
  let finishReading: (text: string) => void;

  beforeEach(() => {
    readFile.mockReset();
    readFile.mockReturnValue(new Promise<string>((resolve) => (finishReading = resolve)));
    const [left, right] = [tab("sinistra"), tab("destra")];
    useAppStore.setState({
      splitMode: "horizontal",
      panes: [
        { tabs: [left], activeTabId: left.id },
        { tabs: [right], activeTabId: right.id },
      ],
      activePaneIndex: 0,
      tabs: [left],
      activeTabId: left.id,
      currentFile: left.path,
      documentTitle: left.title,
      currentFolder: "/tmp",
    });
  });

  const paths = () => useAppStore.getState().panes.map((pane) => pane.tabs.map((t) => t.path));

  it.each([
    ["un testo", "ciao"],
    ["un documento a card", "---\ncardMode: true\n---\n\nciao"],
  ])("%s si apre nel riquadro in cui è stato chiesto, anche se intanto si passa all'altro", async (_, text) => {
    const opening = useAppStore.getState().openFile("/tmp/lento.md");
    await vi.waitFor(() => expect(readFile).toHaveBeenCalled());
    useAppStore.getState().setActivePaneIndex(1);
    finishReading(text);
    await opening;

    expect(paths()).toEqual([["/tmp/sinistra.md", "/tmp/lento.md"], ["/tmp/destra.md"]]);
    const state = useAppStore.getState();
    expect(state.panes[0].activeTabId).toBe(state.panes[0].tabs[1]?.id);
    // The pane in use is still the other, and so is what the window says.
    expect([state.activePaneIndex, state.currentFile, state.documentTitle, state.activeTabId]).toEqual([
      1,
      "/tmp/destra.md",
      "destra",
      "destra",
    ]);
  });

  it.each([
    ["aperto", () => useAppStore.getState().openFile("/tmp/lento.md")],
    ["aperto nell'altro riquadro", () => useAppStore.getState().openFileInPane("/tmp/lento.md", 1)],
  ])("%s, va in quello che resta se intanto lo schermo torna unico", async (_, open) => {
    useAppStore.getState().setActivePaneIndex(1);
    const opening = open();
    await vi.waitFor(() => expect(readFile).toHaveBeenCalled());
    useAppStore.getState().closeSplit();
    finishReading("ciao");
    await opening;

    const state = useAppStore.getState();
    expect(state.panes[0].tabs.map((t) => t.path)).toContain("/tmp/lento.md");
    expect(state.panes[1].tabs).toEqual([]);
    expect(state.currentFile).toBe("/tmp/lento.md");
  });

  it("un documento importato va nel riquadro in cui è stato chiesto", () => {
    useAppStore.getState().setActivePaneIndex(1);
    useAppStore.getState().newDocument("<p>da Word</p>", "Da Word", undefined, 0);
    const state = useAppStore.getState();
    expect(state.panes.map((pane) => pane.tabs[pane.tabs.length - 1]?.title)).toEqual(["Da Word", "destra"]);
    expect(state.documentTitle).toBe("destra");
  });
});
