import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/tauri")>()),
  saveCodeFile: vi.fn(async () => {}),
  getFileMtime: async () => 1000,
}));

import { toggleMarkdownPreview } from "@/lib/markdown-preview";
import { useAppStore, type Tab } from "@/stores/app-store";

const code = (id: string): Tab => ({
  id,
  path: "/x/nota.md",
  title: "nota",
  content: "nuovo\n",
  isUnsaved: true,
  kind: "code",
  codeLanguage: "markdown",
  textEncoding: { encoding: "utf-8", bom: false },
});
const other: Tab = { id: "altra", path: "/x/altra.md", title: "altra", content: "<p>altra</p>", isUnsaved: false };

const kinds = () => useAppStore.getState().panes.map((pane) => pane.tabs.map((t) => `${t.title}:${t.kind ?? "testo"}`));

describe("l'anteprima con il codice dello stesso documento nei due riquadri", () => {
  beforeEach(() => {
    const tab = code("a");
    useAppStore.setState({
      ...useAppStore.getInitialState(),
      splitMode: "horizontal",
      panes: [{ tabs: [tab], activeTabId: tab.id }, { tabs: [other, code("b")], activeTabId: "b" }],
      tabs: [tab],
      activeTabId: tab.id,
    });
  });

  it("entrando, la copia con lo stesso testo lascia il posto all'anteprima", async () => {
    await toggleMarkdownPreview();
    expect(kinds()).toEqual([["nota:code"], ["altra:testo", "nota:preview"]]);
  });

  it("uscendo, non resta una copia del codice con il testo di prima", async () => {
    await toggleMarkdownPreview();
    // Opened again beside the preview, and in front of it.
    useAppStore.setState((s) => ({ panes: [s.panes[0], { tabs: [...s.panes[1].tabs, code("b")], activeTabId: "b" }] }));
    await toggleMarkdownPreview();
    expect(kinds()).toEqual([["nota:testo"], ["altra:testo"]]);
    expect(useAppStore.getState().panes[1].activeTabId).toBe("altra");
  });
});
