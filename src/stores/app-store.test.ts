import { beforeEach, describe, expect, it } from "vitest";
import { useAppStore, findTabInPanes, sharesFileWith, type AppSettings, type PaneState, type RecentFile, type Tab } from "./app-store";
import { NEW_FILE } from "@/lib/path-utils";

function tab(id: string, overrides: Partial<Tab> = {}): Tab {
  return { id, path: `/notes/${id}.md`, title: id, content: "", isUnsaved: false, ...overrides };
}

const RECENT: RecentFile = {
  name: "recent.md",
  path: "/local/recent.md",
  folderPath: "/local",
  lastOpened: "2026-08-02T00:00:00.000Z",
};

describe("resetSettings", () => {
  it("keeps the vault, recent and pinned files, and nothing else", () => {
    const { loadSettings, resetSettings } = useAppStore.getState();
    loadSettings({
      vaultFolder: "/Users/qui/Scrittura",
      configLocation: "vault",
      syncPromptDismissed: true,
      recentFiles: [RECENT],
      pinnedFiles: ["/local/pinned.md"],
      fontSize: 21,
    });
    resetSettings();

    const { settings } = useAppStore.getState();
    expect(settings).toMatchObject({
      vaultFolder: "/Users/qui/Scrittura",
      configLocation: "vault",
      syncPromptDismissed: true,
      recentFiles: [RECENT],
      pinnedFiles: ["/local/pinned.md"],
    });
    expect(settings.fontSize).not.toBe(21);
  });
});

describe("importSettings", () => {
  beforeEach(() => {
    useAppStore.getState().loadSettings({
      syncFolder: "",
      syncFolderMigrated: true,
      recentFiles: [RECENT],
      pinnedFiles: ["/local/pinned.md"],
      fontSize: 16,
    });
  });

  it("ignores the retired cloud folder carried by a pre-upgrade export", () => {
    useAppStore.getState().importSettings({
      syncFolder: "/Dropbox/Lettera",
      fontSize: 20,
    });

    const settings = useAppStore.getState().settings;
    expect(settings.syncFolder).toBe("");
    expect(settings.syncFolderMigrated).toBe(true);
    expect(settings.fontSize).toBe(20);
  });

  it("keeps the migrated flag even when the import explicitly clears it", () => {
    useAppStore.getState().importSettings({
      syncFolder: "/Dropbox/Lettera",
      syncFolderMigrated: false,
    });

    expect(useAppStore.getState().settings.syncFolderMigrated).toBe(true);
  });

  it("still protects recent and pinned files", () => {
    useAppStore.getState().importSettings({
      recentFiles: [{ ...RECENT, path: "/imported/other.md" }],
      pinnedFiles: [],
    });

    const settings = useAppStore.getState().settings;
    expect(settings.recentFiles).toEqual([RECENT]);
    expect(settings.pinnedFiles).toEqual(["/local/pinned.md"]);
  });

  it("does not take the vault of the computer that made the export", () => {
    const { loadSettings, importSettings } = useAppStore.getState();
    loadSettings({ vaultFolder: "/Users/qui/Scrittura", configLocation: "vault", syncPromptDismissed: true });
    importSettings({
      vaultFolder: "C:\\Altrove",
      configLocation: "app",
      syncPromptDismissed: false,
      fontSize: 21,
    });

    expect(useAppStore.getState().settings).toMatchObject({
      vaultFolder: "/Users/qui/Scrittura",
      configLocation: "vault",
      syncPromptDismissed: true,
      fontSize: 21,
    });
  });

  it("keeps the ambient sound of an export from before the mixer", () => {
    useAppStore.getState().importSettings({
      ambientSound: "rain",
      typingSound: "topre",
    } as unknown as Partial<AppSettings>);

    const { settings } = useAppStore.getState();
    expect(settings.ambientMix.rain.on).toBe(true);
    expect(settings.ambientPlaying).toBe(true);
    expect(settings.typingSound).toBe("cherry-mx-brown");
    expect(settings).not.toHaveProperty("ambientSound");
  });
});

describe("setCurrentFolder", () => {
  const manifest = { binderVersion: "1.0", title: "Il libro", tree: [] };

  beforeEach(() => {
    useAppStore.setState({ currentFolder: "/Libro", activeProjectDir: "/Libro", projectManifest: manifest });
  });

  it("closes the project when the new folder is outside it", () => {
    useAppStore.getState().setCurrentFolder("/Appunti");

    const state = useAppStore.getState();
    expect(state.currentFolder).toBe("/Appunti");
    expect(state.activeProjectDir).toBeNull();
    expect(state.projectManifest).toBeNull();
  });

  it("does not take a sibling with the same prefix for a folder inside the project", () => {
    useAppStore.getState().setCurrentFolder("/Libro secondo");

    expect(useAppStore.getState().activeProjectDir).toBeNull();
  });

  it("keeps the project for its own folder and the folders inside it", () => {
    useAppStore.getState().setCurrentFolder("/Libro/");
    expect(useAppStore.getState().activeProjectDir).toBe("/Libro");

    useAppStore.getState().setCurrentFolder("/Libro/Capitoli");
    expect(useAppStore.getState().activeProjectDir).toBe("/Libro");
    expect(useAppStore.getState().projectManifest).toBe(manifest);
  });
});

describe("markdownPreviewScrollSync", () => {
  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("is on by default", () => {
    expect(useAppStore.getState().settings.markdownPreviewScrollSync).toBe(true);
  });

  it("is switched by its setter", () => {
    useAppStore.getState().setMarkdownPreviewScrollSync(false);
    expect(useAppStore.getState().settings.markdownPreviewScrollSync).toBe(false);
    useAppStore.getState().setMarkdownPreviewScrollSync(true);
    expect(useAppStore.getState().settings.markdownPreviewScrollSync).toBe(true);
  });

  it("is on when a settings file saved before the field existed is loaded", () => {
    useAppStore.getState().loadSettings({ fontSize: 18 });
    expect(useAppStore.getState().settings.markdownPreviewScrollSync).toBe(true);
  });

  it("keeps the value stored in a settings file that has it", () => {
    useAppStore.getState().loadSettings({ markdownPreviewScrollSync: false });
    expect(useAppStore.getState().settings.markdownPreviewScrollSync).toBe(false);
  });
});

describe("findTabInPanes", () => {
  const panes: [PaneState, PaneState] = [
    { tabs: [tab("a")], activeTabId: "a" },
    { tabs: [tab("b")], activeTabId: "b" },
  ];

  it("finds the tab in pane 1 when pane 0 does not hold it", () => {
    const found = findTabInPanes({ panes }, (t) => t.id === "b");
    expect(found?.pane).toBe(1);
    expect(found?.tab.id).toBe("b");
  });

  it("is null when no pane holds a matching tab", () => {
    expect(findTabInPanes({ panes }, (t) => t.id === "z")).toBeNull();
  });
});

describe("sharesFileWith", () => {
  it("is true for a tab of the same file and kind", () => {
    expect(sharesFileWith(tab("x"), tab("y", { path: "/notes/x.md" }))).toBe(true);
  });

  it("is false for a twin of another kind: a code tab and its rich-text tab keep their own text", () => {
    expect(sharesFileWith(tab("x", { kind: "code" }), tab("y", { path: "/notes/x.md" }))).toBe(false);
  });

  it("is false for two unrelated untitled documents", () => {
    expect(sharesFileWith(tab("x", { path: NEW_FILE }), tab("y", { path: NEW_FILE }))).toBe(false);
    expect(sharesFileWith(tab("x", { path: NEW_FILE, twinKey: "k1" }), tab("y", { path: NEW_FILE, twinKey: "k2" }))).toBe(false);
  });

  it("is true for an untitled document and its copy, linked by a twin key", () => {
    expect(sharesFileWith(tab("x", { path: NEW_FILE, twinKey: "k" }), tab("y", { path: NEW_FILE, twinKey: "k" }))).toBe(true);
  });
});

describe("split view of an untitled document", () => {
  beforeEach(() => {
    const draft = tab("draft", { path: NEW_FILE, content: "<p>ciao</p>", isUnsaved: true });
    useAppStore.setState({
      splitMode: "none",
      activePaneIndex: 0,
      panes: [{ tabs: [draft], activeTabId: "draft" }, { tabs: [], activeTabId: null }],
      tabs: [draft],
      activeTabId: "draft",
    });
  });

  it("opens a copy linked to the original, so an edit in one pane reaches the other", () => {
    useAppStore.getState().toggleSplit();
    const { panes } = useAppStore.getState();
    const [original, copy] = [panes[0].tabs[0]!, panes[1].tabs[0]!];
    expect(copy.id).not.toBe(original.id);
    expect(sharesFileWith(copy, original)).toBe(true);

    useAppStore.getState().updateTabContent(original.id, "<p>ciao, come stai?</p>");
    expect(useAppStore.getState().panes[1].tabs[0]!.content).toBe("<p>ciao, come stai?</p>");
  });

  it("does not link the copy to another untitled document", () => {
    const other = tab("other", { path: NEW_FILE, content: "<p>altro</p>" });
    useAppStore.setState((s) => ({ panes: [{ ...s.panes[0], tabs: [...s.panes[0].tabs, other] }, s.panes[1]] }));
    useAppStore.getState().toggleSplit();
    useAppStore.getState().updateTabContent("draft", "<p>nuovo</p>");
    expect(useAppStore.getState().panes[0].tabs.find((t) => t.id === "other")!.content).toBe("<p>altro</p>");
  });
});

describe("swapPanes", () => {
  beforeEach(() => {
    const code = tab("code", { kind: "code", content: "# Titolo" });
    const preview = tab("preview", { path: "/notes/code.md", kind: "preview", previewSourceId: "code" });
    useAppStore.setState({
      splitMode: "horizontal",
      splitRatio: 0.6,
      activePaneIndex: 0,
      panes: [{ tabs: [code], activeTabId: "code" }, { tabs: [preview], activeTabId: "preview" }],
      tabs: [code],
      activeTabId: "code",
    });
  });

  it("puts each pane's tabs in the other, and the focus with its tab", () => {
    useAppStore.getState().swapPanes();
    const s = useAppStore.getState();
    expect(s.panes[0].tabs.map((t) => t.id)).toEqual(["preview"]);
    expect(s.panes[1].tabs.map((t) => t.id)).toEqual(["code"]);
    expect(s.activePaneIndex).toBe(1);
    expect(s.activeTabId).toBe("code");
    expect(s.splitRatio).toBeCloseTo(0.4);
  });

  it("does nothing without a split", () => {
    useAppStore.setState({ splitMode: "none" });
    useAppStore.getState().swapPanes();
    expect(useAppStore.getState().panes[0].tabs[0]!.id).toBe("code");
  });
});
