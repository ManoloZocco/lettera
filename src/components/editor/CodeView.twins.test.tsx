import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { undo } from "@codemirror/commands";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const readTextFile = vi.fn();
vi.mock("@/lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/tauri")>()),
  readTextFile: (...args: unknown[]) => readTextFile(...args),
  getFileMtime: async () => 1000,
  registerTrustedScope: async () => {},
}));
vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: vi.fn() }));
vi.mock("@/lib/document-saved", () => ({ noteDocumentSaved: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { applyRestoredVersion } from "@/lib/history-store";
import { saveTab } from "@/lib/tauri";
import { findTab, liveTabText } from "@/lib/tab-text";
import { useAppStore, type Tab } from "@/stores/app-store";
import { CodeView } from "./CodeView";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const code = (id: string, path = "/x/app.ini"): Tab => ({
  id,
  path,
  title: "app",
  content: "uno\r\ndue\r\n",
  isUnsaved: false,
  kind: "code",
  codeLanguage: "ini",
  textEncoding: { encoding: "utf-8", bom: false },
});

describe("lo stesso file di codice nei due riquadri", () => {
  let root: Root;
  let container: HTMLDivElement;

  /** The two panes, each with the view of its active tab. */
  function Panes() {
    const panes = useAppStore((s) => s.panes);
    return panes.map((pane, index) => {
      const tab = pane.tabs.find((t) => t.id === pane.activeTabId);
      return (
        <section key={index}>
          {tab?.kind === "code" && (
            <CodeView key={tab.id} tabId={tab.id} paneIndex={index as 0 | 1} path={tab.path} content={tab.content} language="ini" />
          )}
        </section>
      );
    });
  }

  const view = (pane: 0 | 1) => EditorView.findFromDOM(container.querySelectorAll("section")[pane]!.querySelector(".cm-editor") as HTMLElement)!;
  const shown = (pane: 0 | 1) => view(pane).state.sliceDoc();
  const type = (pane: 0 | 1, at: number, insert: string) => act(() => view(pane).dispatch({ changes: { from: at, insert } }));
  const unsaved = () => useAppStore.getState().panes.map((pane) => pane.tabs.find((t) => t.path === "/x/app.ini")?.isUnsaved);

  function start(left: Tab[], right: Tab[]) {
    useAppStore.setState({
      splitMode: "horizontal",
      panes: [{ tabs: left, activeTabId: left[0]!.id }, { tabs: right, activeTabId: right[0]!.id }],
      activePaneIndex: 0,
      tabs: left,
      activeTabId: left[0]!.id,
    });
    act(() => root.render(<Panes />));
  }

  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
    vi.mocked(invoke).mockReset();
    readTextFile.mockReset();
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
  });
  afterEach(() => {
    act(() => root.unmount());
    container.remove();
  });

  it("quello che si scrive in uno si vede nell'altro", () => {
    start([code("a")], [code("b")]);
    type(0, 0, "zero ");
    type(1, view(1).state.doc.length, "tre");
    expect([shown(0), shown(1)]).toEqual(["zero uno\r\ndue\r\ntre", "zero uno\r\ndue\r\ntre"]);
    expect(unsaved()).toEqual([true, true]);
  });

  it("annullare toglie solo quello che si è scritto in quel riquadro", () => {
    start([code("a")], [code("b")]);
    type(0, 0, "zero ");
    type(1, view(1).state.doc.length, "tre");
    act(() => void undo(view(1)));
    expect([shown(0), shown(1)]).toEqual(["zero uno\r\ndue\r\n", "zero uno\r\ndue\r\n"]);
  });

  it("dopo il salvataggio di uno, l'altro non ha un testo vecchio da scrivere", async () => {
    start([code("a")], [code("b")]);
    type(0, 0, "zero ");
    await act(async () => void (await saveTab(findTab("a")!, null)));
    expect(unsaved()).toEqual([false, false]);
    expect([shown(0), shown(1)]).toEqual(["zero uno\r\ndue\r\n", "zero uno\r\ndue\r\n"]);
    expect(findTab("b")!.content).toBe("zero uno\r\ndue\r\n");
  });

  it("una copia che non è sullo schermo prende il testo di quella che lo è", () => {
    start([code("a")], [code("altro", "/x/altro.ini"), code("b")]);
    type(0, 0, "zero ");
    expect(unsaved()).toEqual([true, true]);
    expect(liveTabText(findTab("b")!)).toBe("zero uno\r\ndue\r\n");
    act(() => useAppStore.getState().switchTabInPane("b", 1));
    expect(shown(1)).toBe("zero uno\r\ndue\r\n");
    // The other way round too: the view that goes leaves its text to both.
    type(1, 0, "meno uno ");
    act(() => useAppStore.getState().switchTabInPane("altro", 1));
    type(0, 0, "! ");
    act(() => useAppStore.getState().switchTabInPane("b", 1));
    expect([shown(0), shown(1)]).toEqual(["! meno uno zero uno\r\ndue\r\n", "! meno uno zero uno\r\ndue\r\n"]);
  });

  it("una modifica arrivata dal disco non li segna da salvare", () => {
    start([code("a")], [code("b")]);
    act(() =>
      useAppStore.setState((s) => ({
        panes: s.panes.map((pane) => ({ ...pane, tabs: pane.tabs.map((t) => ({ ...t, content: "nuovo\r\n", diskVersion: 1 })) })) as typeof s.panes,
      })),
    );
    expect([shown(0), shown(1)]).toEqual(["nuovo\r\n", "nuovo\r\n"]);
    expect(unsaved()).toEqual([false, false]);
  });

  it("aprirlo nell'altro riquadro con modifiche non salvate porta lì quelle, non il file", async () => {
    start([code("a")], [code("altro", "/x/altro.ini")]);
    type(0, 0, "zero ");
    await act(() => useAppStore.getState().openFileInPane("/x/app.ini", 1));
    expect(readTextFile).not.toHaveBeenCalled();
    expect(shown(1)).toBe("zero uno\r\ndue\r\n");
    expect(unsaved()).toEqual([true, true]);
  });

  it("una versione ripristinata va in tutti e due, e si annulla in un colpo", async () => {
    start([code("a")], [code("b")]);
    await act(() => applyRestoredVersion("/x/app.ini", "vecchia\r\n"));
    expect([shown(0), shown(1)]).toEqual(["vecchia\r\n", "vecchia\r\n"]);
    expect(unsaved()).toEqual([true, true]);
    act(() => void undo(view(0)));
    expect([shown(0), shown(1)]).toEqual(["uno\r\ndue\r\n", "uno\r\ndue\r\n"]);
  });

  it("una scheda spostata prende il posto della sua copia", () => {
    start([code("a"), code("c", "/x/c.ini")], [code("b")]);
    type(1, 0, "zero ");
    act(() => useAppStore.getState().moveTabToOtherPane("a"));
    expect(useAppStore.getState().panes[1].tabs.map((t) => t.id)).toEqual(["a"]);
    expect(shown(1)).toBe("zero uno\r\ndue\r\n");
    expect(findTab("a")!.isUnsaved).toBe(true);
  });

  it("file diversi restano separati", () => {
    start([code("a")], [code("altro", "/x/altro.ini")]);
    type(0, 0, "zero ");
    expect(shown(1)).toBe("uno\r\ndue\r\n");
    expect(findTab("altro")!.isUnsaved).toBe(false);
  });
});
