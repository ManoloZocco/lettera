import { describe, it, expect, beforeEach } from "vitest";
import { useAppStore, type Tab, type PaneState } from "../src/stores/app-store";

// ── Helpers ──────────────────────────────────────────────

function makeTab(overrides: Partial<Tab> = {}): Tab {
  return {
    id: `test-tab-${Math.random().toString(36).slice(2, 8)}`,
    path: `/test/file-${Math.random().toString(36).slice(2, 8)}.md`,
    content: "<p>test content</p>",
    title: "Test File",
    isUnsaved: false,
    ...overrides,
  };
}

function setupSinglePane(tabs: Tab[], activeTabId: string | null = null) {
  const panes: [PaneState, PaneState] = [
    { tabs, activeTabId: activeTabId ?? tabs[0]?.id ?? null },
    { tabs: [], activeTabId: null },
  ];
  useAppStore.setState({
    splitMode: "none",
    panes,
    activePaneIndex: 0,
    splitRatio: 0.5,
    tabs: panes[0].tabs,
    activeTabId: panes[0].activeTabId,
    currentFile: tabs.find((t) => t.id === (activeTabId ?? tabs[0]?.id))?.path ?? null,
    fileContent: tabs.find((t) => t.id === (activeTabId ?? tabs[0]?.id))?.content ?? null,
    isUnsaved: false,
    documentTitle: tabs.find((t) => t.id === (activeTabId ?? tabs[0]?.id))?.title ?? "Lettera",
  });
}

function setupSplitPanes(
  pane0Tabs: Tab[],
  pane1Tabs: Tab[],
  opts: { activePaneIndex?: 0 | 1; splitMode?: "horizontal" | "vertical" } = {},
) {
  const p0Active = pane0Tabs[0]?.id ?? null;
  const p1Active = pane1Tabs[0]?.id ?? null;
  const activePane = opts.activePaneIndex ?? 0;
  const panes: [PaneState, PaneState] = [
    { tabs: pane0Tabs, activeTabId: p0Active },
    { tabs: pane1Tabs, activeTabId: p1Active },
  ];
  const activeTab = panes[activePane].tabs.find(
    (t) => t.id === panes[activePane].activeTabId,
  );
  useAppStore.setState({
    splitMode: opts.splitMode ?? "horizontal",
    panes,
    activePaneIndex: activePane,
    splitRatio: 0.5,
    tabs: panes[activePane].tabs,
    activeTabId: panes[activePane].activeTabId,
    currentFile: activeTab?.path ?? null,
    fileContent: activeTab?.content ?? null,
    isUnsaved: activeTab?.isUnsaved ?? false,
    documentTitle: activeTab?.title ?? "Lettera",
  });
}

// ── Tests ────────────────────────────────────────────────

describe("Split View — toggleSplit", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("opens horizontal split from none, duplicating active tab", () => {
    const tab = makeTab({ id: "t1", path: "/a.md", title: "A" });
    setupSinglePane([tab]);

    useAppStore.getState().toggleSplit();

    const s = useAppStore.getState();
    expect(s.splitMode).toBe("horizontal");
    expect(s.panes[0].tabs).toHaveLength(1);
    expect(s.panes[0].tabs[0]!.path).toBe("/a.md");
    expect(s.panes[1].tabs).toHaveLength(1);
    expect(s.panes[1].tabs[0]!.path).toBe("/a.md");
    // Pane 1 tab should have a different id (it's a copy)
    expect(s.panes[1].tabs[0]!.id).not.toBe("t1");
    expect(s.panes[1].activeTabId).toBe(s.panes[1].tabs[0]!.id);
  });

  it("opens split with empty pane 1 when no tabs exist", () => {
    setupSinglePane([]);

    useAppStore.getState().toggleSplit();

    const s = useAppStore.getState();
    expect(s.splitMode).toBe("horizontal");
    expect(s.panes[1].tabs).toHaveLength(0);
    expect(s.panes[1].activeTabId).toBeNull();
  });

  it("closes split when already split (delegates to closeSplit)", () => {
    const tab0 = makeTab({ id: "t0", path: "/a.md" });
    const tab1 = makeTab({ id: "t1", path: "/b.md" });
    setupSplitPanes([tab0], [tab1]);

    useAppStore.getState().toggleSplit();

    const s = useAppStore.getState();
    expect(s.splitMode).toBe("none");
  });
});

describe("Split View — closeSplit", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("merges pane 1 unique tabs into pane 0", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B" });
    const tabC = makeTab({ id: "t-c", path: "/c.md", title: "C" });
    setupSplitPanes([tabA, tabB], [tabC]);

    useAppStore.getState().closeSplit();

    const s = useAppStore.getState();
    expect(s.splitMode).toBe("none");
    expect(s.panes[0].tabs).toHaveLength(3);
    expect(s.panes[0].tabs.map((t) => t.path)).toEqual(["/a.md", "/b.md", "/c.md"]);
    expect(s.panes[1].tabs).toHaveLength(0);
    expect(s.activePaneIndex).toBe(0);
  });

  it("deduplicates by path when merging", () => {
    const tabA0 = makeTab({ id: "t-a0", path: "/a.md", title: "A" });
    const tabA1 = makeTab({ id: "t-a1", path: "/a.md", title: "A" }); // same path
    setupSplitPanes([tabA0], [tabA1]);

    useAppStore.getState().closeSplit();

    const s = useAppStore.getState();
    // Only one /a.md tab (from pane 0)
    expect(s.panes[0].tabs).toHaveLength(1);
    expect(s.panes[0].tabs[0]!.id).toBe("t-a0");
  });

  it("preserves pane 0 active tab after merge", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B" });
    setupSplitPanes([tabA], [tabB]);
    // Set active tab in pane 0
    useAppStore.setState({
      panes: [
        { tabs: [tabA], activeTabId: "t-a" },
        { tabs: [tabB], activeTabId: "t-b" },
      ],
    });

    useAppStore.getState().closeSplit();

    const s = useAppStore.getState();
    expect(s.panes[0].activeTabId).toBe("t-a");
    expect(s.activeTabId).toBe("t-a");
  });

  it("updates backward-compat fields after merge", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A", content: "<p>A</p>" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B" });
    setupSplitPanes([tabA], [tabB]);

    useAppStore.getState().closeSplit();

    const s = useAppStore.getState();
    expect(s.currentFile).toBe("/a.md");
    expect(s.fileContent).toBe("<p>A</p>");
    expect(s.documentTitle).toBe("A");
  });
});

describe("Split View — toggleSplitOrientation", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("toggles horizontal to vertical", () => {
    setupSplitPanes([makeTab()], [makeTab()], { splitMode: "horizontal" });

    useAppStore.getState().toggleSplitOrientation();

    expect(useAppStore.getState().splitMode).toBe("vertical");
  });

  it("toggles vertical to horizontal", () => {
    setupSplitPanes([makeTab()], [makeTab()], { splitMode: "vertical" });

    useAppStore.getState().toggleSplitOrientation();

    expect(useAppStore.getState().splitMode).toBe("horizontal");
  });

  it("does nothing when splitMode is none", () => {
    setupSinglePane([makeTab()]);

    useAppStore.getState().toggleSplitOrientation();

    expect(useAppStore.getState().splitMode).toBe("none");
  });
});

describe("Split View — setActivePaneIndex", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("switches active pane and updates backward-compat fields", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A", content: "<p>A</p>" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B", content: "<p>B</p>" });
    setupSplitPanes([tabA], [tabB], { activePaneIndex: 0 });

    useAppStore.getState().setActivePaneIndex(1);

    const s = useAppStore.getState();
    expect(s.activePaneIndex).toBe(1);
    expect(s.currentFile).toBe("/b.md");
    expect(s.fileContent).toBe("<p>B</p>");
    expect(s.documentTitle).toBe("B");
    expect(s.tabs).toEqual(s.panes[1].tabs);
    expect(s.activeTabId).toBe("t-b");
  });

  it("handles empty pane gracefully", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md" });
    setupSplitPanes([tabA], []);

    useAppStore.getState().setActivePaneIndex(1);

    const s = useAppStore.getState();
    expect(s.activePaneIndex).toBe(1);
    expect(s.currentFile).toBeNull();
    expect(s.fileContent).toBeNull();
    expect(s.activeTabId).toBeNull();
  });
});

describe("Split View — setSplitRatio", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("sets the split ratio", () => {
    useAppStore.getState().setSplitRatio(0.7);
    expect(useAppStore.getState().splitRatio).toBe(0.7);
  });

  it("clamps to minimum 0.2", () => {
    useAppStore.getState().setSplitRatio(0.05);
    expect(useAppStore.getState().splitRatio).toBe(0.2);
  });

  it("clamps to maximum 0.8", () => {
    useAppStore.getState().setSplitRatio(0.95);
    expect(useAppStore.getState().splitRatio).toBe(0.8);
  });
});

describe("Split View — moveTabToOtherPane", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("moves tab from pane 0 to pane 1", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md" });
    const tabB = makeTab({ id: "t-b", path: "/b.md" });
    const tabC = makeTab({ id: "t-c", path: "/c.md" });
    setupSplitPanes([tabA, tabB], [tabC], { activePaneIndex: 0 });

    useAppStore.getState().moveTabToOtherPane("t-b");

    const s = useAppStore.getState();
    expect(s.panes[0].tabs.map((t) => t.id)).toEqual(["t-a"]);
    expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["t-c", "t-b"]);
    expect(s.panes[1].activeTabId).toBe("t-b");
  });

  it("updates source pane active tab when moving active tab", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md" });
    const tabB = makeTab({ id: "t-b", path: "/b.md" });
    setupSplitPanes([tabA, tabB], [], { activePaneIndex: 0 });
    // Set t-a as active in pane 0
    useAppStore.setState({
      panes: [
        { tabs: [tabA, tabB], activeTabId: "t-a" },
        useAppStore.getState().panes[1],
      ],
    });

    useAppStore.getState().moveTabToOtherPane("t-a");

    const s = useAppStore.getState();
    expect(s.panes[0].tabs.map((t) => t.id)).toEqual(["t-b"]);
    // Source pane should select a new active tab
    expect(s.panes[0].activeTabId).not.toBeNull();
  });

  it("does nothing when splitMode is none", () => {
    const tab = makeTab({ id: "t-a" });
    setupSinglePane([tab]);

    useAppStore.getState().moveTabToOtherPane("t-a");

    // Tab should still be in pane 0
    expect(useAppStore.getState().panes[0].tabs).toHaveLength(1);
  });

  it("does nothing when tab does not exist", () => {
    const tab = makeTab({ id: "t-a" });
    setupSplitPanes([tab], []);

    useAppStore.getState().moveTabToOtherPane("nonexistent");

    expect(useAppStore.getState().panes[0].tabs).toHaveLength(1);
    expect(useAppStore.getState().panes[1].tabs).toHaveLength(0);
  });

  it("keeps the moved tab visible when the source pane becomes empty", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A", content: "<p>A</p>" });
    setupSplitPanes([tabA], [], { activePaneIndex: 0 });

    useAppStore.getState().moveTabToOtherPane("t-a");

    const s = useAppStore.getState();
    expect(s.splitMode).toBe("horizontal");
    expect(s.activePaneIndex).toBe(1);
    expect(s.tabs).toHaveLength(1);
    expect(s.tabs[0]?.id).toBe("t-a");
    expect(s.activeTabId).toBe("t-a");
    expect(s.currentFile).toBe("/a.md");
    expect(s.panes[0].tabs).toHaveLength(0);
    expect(s.panes[1].tabs).toHaveLength(1);
  });
});

describe("Split View — switchTabInPane", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("switches active tab within the specified pane", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B" });
    setupSplitPanes([tabA, tabB], []);

    useAppStore.getState().switchTabInPane("t-b", 0);

    const s = useAppStore.getState();
    expect(s.panes[0].activeTabId).toBe("t-b");
  });

  it("updates backward-compat fields when switching in the active pane", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A", content: "<p>A</p>" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B", content: "<p>B</p>" });
    setupSplitPanes([tabA, tabB], [], { activePaneIndex: 0 });

    useAppStore.getState().switchTabInPane("t-b", 0);

    const s = useAppStore.getState();
    expect(s.currentFile).toBe("/b.md");
    expect(s.fileContent).toBe("<p>B</p>");
    expect(s.documentTitle).toBe("B");
  });

  it("does not update backward-compat fields when switching in non-active pane", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A", content: "<p>A</p>" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B", content: "<p>B</p>" });
    const tabC = makeTab({ id: "t-c", path: "/c.md", title: "C", content: "<p>C</p>" });
    setupSplitPanes([tabA], [tabB, tabC], { activePaneIndex: 0 });

    useAppStore.getState().switchTabInPane("t-c", 1);

    const s = useAppStore.getState();
    // Backward-compat fields should still reflect pane 0
    expect(s.currentFile).toBe("/a.md");
    expect(s.panes[1].activeTabId).toBe("t-c");
  });

  it("does nothing when tab ID does not exist in pane", () => {
    const tabA = makeTab({ id: "t-a" });
    setupSplitPanes([tabA], []);
    const before = useAppStore.getState().panes[0].activeTabId;

    useAppStore.getState().switchTabInPane("nonexistent", 0);

    expect(useAppStore.getState().panes[0].activeTabId).toBe(before);
  });
});

describe("Split View — updateActiveTabInPane", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("syncs a rename across panes when paths match", () => {
    const tabA0 = makeTab({ id: "t-a0", path: "/a.md", title: "A", content: "<p>A</p>" });
    const tabA1 = makeTab({ id: "t-a1", path: "/a.md", title: "A", content: "<p>A duplicate</p>" });
    setupSplitPanes([tabA0], [tabA1], { activePaneIndex: 0 });

    useAppStore.getState().updateActiveTabInPane(
      0,
      { path: "/renamed.md", title: "Renamed" },
      { syncMatchingPath: true },
    );

    const s = useAppStore.getState();
    expect(s.panes[0].tabs[0]?.path).toBe("/renamed.md");
    expect(s.panes[0].tabs[0]?.title).toBe("Renamed");
    expect(s.panes[1].tabs[0]?.path).toBe("/renamed.md");
    expect(s.panes[1].tabs[0]?.title).toBe("Renamed");
    expect(s.currentFile).toBe("/renamed.md");
  });
});

describe("Split View — renameTabPath", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("i recenti e i preferiti seguono il file, anche se nessuna scheda lo mostra", () => {
    const recent = (path: string) => ({ path, name: "a.md", folderPath: "/docs", lastOpened: "2026-01-01T00:00:00.000Z" });
    useAppStore.setState((s) => ({
      settings: { ...s.settings, recentFiles: [recent("/docs/a.md"), recent("/altro/a.md")], pinnedFiles: ["/docs/a.md"] },
    }));
    useAppStore.getState().renameTabPath("/docs", "/archivio");
    const { recentFiles, pinnedFiles } = useAppStore.getState().settings;
    expect(recentFiles.map((f) => [f.path, f.folderPath])).toEqual([["/archivio/a.md", "/archivio"], ["/altro/a.md", "/docs"]]);
    expect(pinnedFiles).toEqual(["/archivio/a.md"]);
  });

  it("updates matching file paths in all panes and legacy fields", () => {
    const tabA0 = makeTab({ id: "t-a0", path: "/docs/a.md", title: "a", content: "<p>A</p>" });
    const tabA1 = makeTab({ id: "t-a1", path: "/docs/a.md", title: "a", content: "<p>A duplicate</p>" });
    const tabB = makeTab({ id: "t-b", path: "/docs/b.md", title: "b", content: "<p>B</p>" });
    setupSplitPanes([tabA0, tabB], [tabA1], { activePaneIndex: 0 });

    useAppStore.getState().renameTabPath("/docs/a.md", "/docs/alpha.md");

    const s = useAppStore.getState();
    expect(s.panes[0].tabs.map((t) => t.path)).toEqual(["/docs/alpha.md", "/docs/b.md"]);
    expect(s.panes[1].tabs.map((t) => t.path)).toEqual(["/docs/alpha.md"]);
    expect(s.panes[0].tabs[0]?.title).toBe("alpha");
    expect(s.panes[1].tabs[0]?.title).toBe("alpha");
    expect(s.tabs.map((t) => t.path)).toEqual(["/docs/alpha.md", "/docs/b.md"]);
    expect(s.currentFile).toBe("/docs/alpha.md");
    expect(s.documentTitle).toBe("alpha");
  });

  it("updates child tab paths when a directory is moved", () => {
    const chapterA = makeTab({ id: "t-ch-a", path: "/Vault/Chapter/a.md", title: "a" });
    const notes = makeTab({ id: "t-notes", path: "/Vault/Notes.md", title: "Notes" });
    const chapterB = makeTab({ id: "t-ch-b", path: "/Vault/Chapter/b.md", title: "b" });
    setupSplitPanes([chapterA, notes], [chapterB], { activePaneIndex: 0 });

    useAppStore.getState().renameTabPath("/Vault/Chapter", "/Archive/Chapter");

    const s = useAppStore.getState();
    expect(s.panes[0].tabs.map((t) => t.path)).toEqual(["/Archive/Chapter/a.md", "/Vault/Notes.md"]);
    expect(s.panes[1].tabs.map((t) => t.path)).toEqual(["/Archive/Chapter/b.md"]);
    expect(s.panes[0].tabs[0]?.title).toBe("a");
    expect(s.tabs.map((t) => t.path)).toEqual(["/Archive/Chapter/a.md", "/Vault/Notes.md"]);
  });
});

describe("Split View — closeTab pane-aware", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("closes last tab in pane 1 and auto-closes the split", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md" });
    const tabB = makeTab({ id: "t-b", path: "/b.md" });
    setupSplitPanes([tabA], [tabB], { activePaneIndex: 1 });

    useAppStore.getState().closeTab("t-b");

    const s = useAppStore.getState();
    expect(s.splitMode).toBe("none");
    expect(s.activePaneIndex).toBe(0);
    expect(s.panes[1].tabs).toHaveLength(0);
  });

  it("selects adjacent tab when closing active tab in a multi-tab pane", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md" });
    const tabB = makeTab({ id: "t-b", path: "/b.md" });
    const tabC = makeTab({ id: "t-c", path: "/c.md" });
    setupSplitPanes([tabA, tabB, tabC], [], { activePaneIndex: 0 });
    // Set t-b as active
    useAppStore.setState({
      panes: [
        { tabs: [tabA, tabB, tabC], activeTabId: "t-b" },
        useAppStore.getState().panes[1],
      ],
      activeTabId: "t-b",
    });

    useAppStore.getState().closeTab("t-b");

    const s = useAppStore.getState();
    expect(s.panes[0].tabs).toHaveLength(2);
    expect(s.panes[0].activeTabId).not.toBeNull();
    expect(s.panes[0].activeTabId).not.toBe("t-b");
  });

  it("closes last tab in pane 0 and auto-closes the split, retaining pane 1's tabs in pane 0", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md" });
    const tabB = makeTab({ id: "t-b", path: "/b.md" });
    setupSplitPanes([tabA], [tabB], { activePaneIndex: 0 });

    useAppStore.getState().closeTab("t-a");

    const s = useAppStore.getState();
    expect(s.splitMode).toBe("none");
    expect(s.activePaneIndex).toBe(0);
    expect(s.panes[0].tabs).toHaveLength(1);
    expect(s.panes[0].tabs[0]!.id).toBe("t-b");
    expect(s.panes[1].tabs).toHaveLength(0);
  });

  it("closes a tab in pane 1 when active pane index is 0, closing the split if it was last tab", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md" });
    const tabB = makeTab({ id: "t-b", path: "/b.md" });
    setupSplitPanes([tabA], [tabB], { activePaneIndex: 0 });

    // Close tab B in Pane 1 (active is 0)
    useAppStore.getState().closeTab("t-b");

    const s = useAppStore.getState();
    expect(s.splitMode).toBe("none");
    expect(s.activePaneIndex).toBe(0);
    expect(s.panes[0].tabs).toHaveLength(1);
    expect(s.panes[0].tabs[0]!.id).toBe("t-a");
    expect(s.panes[1].tabs).toHaveLength(0);
  });

  it("closing a tab in split mode does not close split mode if the pane still has tabs", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md" });
    const tabB = makeTab({ id: "t-b", path: "/b.md" });
    const tabC = makeTab({ id: "t-c", path: "/c.md" });
    setupSplitPanes([tabA, tabB], [tabC], { activePaneIndex: 0 });

    useAppStore.getState().closeTab("t-a");

    const s = useAppStore.getState();
    expect(s.splitMode).toBe("horizontal");
    expect(s.panes[0].tabs).toHaveLength(1);
    expect(s.panes[0].tabs[0]!.id).toBe("t-b");
    expect(s.panes[1].tabs).toHaveLength(1);
    expect(s.panes[1].tabs[0]!.id).toBe("t-c");
  });
});

describe("Split View — reorderTabsInPane", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("reorders tabs within a pane", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md" });
    const tabB = makeTab({ id: "t-b", path: "/b.md" });
    const tabC = makeTab({ id: "t-c", path: "/c.md" });
    setupSplitPanes([tabA, tabB, tabC], []);

    useAppStore.getState().reorderTabsInPane(0, 2, 0); // move A to position 2

    const ids = useAppStore.getState().panes[0].tabs.map((t) => t.id);
    expect(ids).toEqual(["t-b", "t-c", "t-a"]);
  });

  it("updates backward-compat tabs when reordering the active pane", () => {
    const tabA = makeTab({ id: "t-a" });
    const tabB = makeTab({ id: "t-b" });
    setupSplitPanes([tabA, tabB], [], { activePaneIndex: 0 });

    useAppStore.getState().reorderTabsInPane(0, 1, 0);

    const s = useAppStore.getState();
    expect(s.tabs.map((t) => t.id)).toEqual(["t-b", "t-a"]);
  });

  it("does not update backward-compat tabs when reordering non-active pane", () => {
    const tabA = makeTab({ id: "t-a" });
    const tabB = makeTab({ id: "t-b" });
    const tabC = makeTab({ id: "t-c" });
    setupSplitPanes([tabA], [tabB, tabC], { activePaneIndex: 0 });

    useAppStore.getState().reorderTabsInPane(0, 1, 1);

    const s = useAppStore.getState();
    // Backward-compat tabs should still be pane 0's tabs
    expect(s.tabs.map((t) => t.id)).toEqual(["t-a"]);
    // But pane 1 should be reordered
    expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["t-c", "t-b"]);
  });
});

describe("Split View — handleTabClick pattern (setActivePaneIndex + switchTabInPane)", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("clicking the second tab in a 3-tab pane activates it (not the first)", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A", content: "<p>A</p>" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B", content: "<p>B</p>" });
    const tabC = makeTab({ id: "t-c", path: "/c.md", title: "C", content: "<p>C</p>" });
    setupSplitPanes([tabA, tabB, tabC], [makeTab()], { activePaneIndex: 0 });

    // Simulate PaneTabBar.handleTabClick: same call sequence
    const { setActivePaneIndex, switchTabInPane } = useAppStore.getState();
    setActivePaneIndex(0);
    switchTabInPane("t-b", 0);

    const s = useAppStore.getState();
    expect(s.panes[0].activeTabId).toBe("t-b");
    expect(s.activeTabId).toBe("t-b");
    expect(s.currentFile).toBe("/b.md");
  });

  it("no subscriber sees stale activeTabId between the two calls", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A", content: "<p>A</p>" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B", content: "<p>B</p>" });
    const tabC = makeTab({ id: "t-c", path: "/c.md", title: "C", content: "<p>C</p>" });
    setupSplitPanes([tabA, tabB, tabC], [makeTab()], { activePaneIndex: 0 });

    // Track all activeTabId values seen by a subscriber
    const seenActiveTabIds: (string | null)[] = [];
    const unsub = useAppStore.subscribe(
      (state) => state.panes[0].activeTabId,
      (activeTabId) => {
        seenActiveTabIds.push(activeTabId);
      },
    );

    // Simulate PaneTabBar.handleTabClick clicking tab B
    const { setActivePaneIndex, switchTabInPane } = useAppStore.getState();
    setActivePaneIndex(0);
    switchTabInPane("t-b", 0);

    unsub();

    // The subscriber should never have seen "t-a" again after we intend to select "t-b".
    // If setActivePaneIndex emits an intermediate state with the old activeTabId,
    // the subscriber would see "t-a" before "t-b" — that's the visual glitch.
    const lastSeen = seenActiveTabIds[seenActiveTabIds.length - 1];
    expect(lastSeen).toBe("t-b");
    // Critical: setActivePaneIndex should NOT emit "t-a" as an intermediate value
    expect(seenActiveTabIds).not.toContain("t-a");
  });

  it("clicking the second of 4 tabs activates it", () => {
    const tabA = makeTab({ id: "t-a", path: "/a.md", title: "A" });
    const tabB = makeTab({ id: "t-b", path: "/b.md", title: "B" });
    const tabC = makeTab({ id: "t-c", path: "/c.md", title: "C" });
    const tabD = makeTab({ id: "t-d", path: "/d.md", title: "D" });
    setupSplitPanes([tabA, tabB, tabC, tabD], [makeTab()], { activePaneIndex: 0 });

    const { setActivePaneIndex, switchTabInPane } = useAppStore.getState();
    setActivePaneIndex(0);
    switchTabInPane("t-b", 0);

    const s = useAppStore.getState();
    expect(s.panes[0].activeTabId).toBe("t-b");
  });
});
