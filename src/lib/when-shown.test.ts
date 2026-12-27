import type { Editor } from "@tiptap/core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setShownTabId } from "@/lib/shown-tab";
import { whenShown } from "@/lib/when-shown";
import { useAppStore, type Tab } from "@/stores/app-store";

const tab = (id: string): Tab => ({ id, path: `/tmp/${id}.md`, content: `<p>${id}</p>`, title: id, isUnsaved: false });

describe("whenShown", () => {
  const editor = { isDestroyed: false } as Editor;
  const run = vi.fn();

  beforeEach(() => {
    vi.useFakeTimers();
    run.mockReset();
    const [old, big] = [tab("prima"), tab("grande")];
    setShownTabId(editor, old.id);
    useAppStore.setState({
      panes: [{ tabs: [old, big], activeTabId: big.id }, { tabs: [], activeTabId: null }],
      activePaneIndex: 0,
      editorsByPane: [editor, null],
    });
  });
  afterEach(() => vi.useRealTimers());

  it("aspetta che l'editor mostri il file, senza toccare il documento di prima", () => {
    whenShown("/tmp/grande.md", run);
    vi.advanceTimersByTime(1000);
    expect(run).not.toHaveBeenCalled();

    setShownTabId(editor, "grande");
    vi.advanceTimersByTime(100);
    expect(run).toHaveBeenCalledExactlyOnceWith(editor);
    vi.advanceTimersByTime(60_000);
    expect(run).toHaveBeenCalledOnce();
  });

  it("lascia stare se intanto si va su un'altra scheda", () => {
    whenShown("/tmp/grande.md", run);
    useAppStore.getState().switchTab("prima");
    vi.advanceTimersByTime(300);
    useAppStore.getState().switchTab("grande");
    setShownTabId(editor, "grande");
    vi.advanceTimersByTime(60_000);
    expect(run).not.toHaveBeenCalled();
  });

  it.each<[string, Partial<Tab>]>([
    ["un'anteprima", { kind: "preview" }],
    ["un documento a card", { isCardMode: true }],
    ["un documento che non si riesce a mostrare", {}],
  ])("non aspetta per sempre con %s", (_, patch) => {
    useAppStore.getState().updateTab("grande", patch);
    whenShown("/tmp/grande.md", run);
    vi.advanceTimersByTime(60_000);
    expect(vi.getTimerCount()).toBe(0);
    expect(run).not.toHaveBeenCalled();
  });
});
