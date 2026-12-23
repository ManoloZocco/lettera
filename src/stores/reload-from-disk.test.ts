import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";

const readFile = vi.fn();
const getFileMtime = vi.fn();
vi.mock("@/lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/tauri")>()),
  readFile: (...args: unknown[]) => readFile(...args),
  getFileMtime: (...args: unknown[]) => getFileMtime(...args),
  registerTrustedScope: async () => {},
}));

import { useAppStore } from "./app-store";

const PATH = "/tmp/stampa-stress.md";

/**
 * A live editor wired like TipTapEditor: any update it emits marks the
 * active tab as edited, which is what arms the auto-save.
 */
function mountEditor() {
  return new Editor({
    extensions: [StarterKit],
    content: "<p>vecchio</p>",
    onUpdate: ({ editor }) => {
      useAppStore.getState().updateActiveTabInPane(
        0,
        { content: editor.getHTML(), isUnsaved: true },
        { syncMatchingPath: true },
      );
    },
  });
}

describe("reloadTabFromDisk", () => {
  let editor: Editor;

  beforeEach(() => {
    readFile.mockReset();
    getFileMtime.mockReset();
    const tab = {
      id: "tab-1",
      path: PATH,
      content: "<p>vecchio</p>",
      title: "stampa-stress",
      isUnsaved: false,
      lastKnownMtime: 1000,
    };
    editor = mountEditor();
    useAppStore.setState({
      panes: [
        { tabs: [tab], activeTabId: tab.id },
        { tabs: [], activeTabId: null },
      ] as never,
      tabs: [tab] as never,
      activeTabId: tab.id,
      activePaneIndex: 0,
      isUnsaved: false,
      editorsByPane: [editor, null] as never,
      editor: editor as never,
    } as never);
  });

  afterEach(() => editor.destroy());

  it("leaves a clean tab clean after loading the external version", async () => {
    readFile.mockResolvedValue("## 3. Elenchi\n\n7. sette\n8. otto\n");
    getFileMtime.mockResolvedValue(2000);

    await useAppStore.getState().reloadTabFromDisk(PATH);

    // The editor shows the new text…
    expect(editor.getText()).toContain("sette");
    // …but nothing marks the tab as edited, so auto-save won't rewrite the file.
    const state = useAppStore.getState();
    const tab = state.panes[0].tabs[0];
    expect(tab?.isUnsaved).toBe(false);
    expect(state.isUnsaved).toBe(false);
    expect(tab?.lastKnownMtime).toBe(2000);
  });

  // Reading takes time, and the document stays editable meanwhile.
  it("keeps what is typed while the external version is being read", async () => {
    readFile.mockImplementation(async () => {
      editor.commands.insertContentAt(1, "mio ");
      return "di fuori\n";
    });
    getFileMtime.mockResolvedValue(2000);

    await expect(useAppStore.getState().reloadTabFromDisk(PATH)).resolves.toBe(false);

    expect(editor.getText()).toBe("mio vecchio");
    // Still unsaved and still behind the disk: the next check asks which version to keep.
    expect(useAppStore.getState().panes[0].tabs[0]).toMatchObject({ isUnsaved: true, lastKnownMtime: 1000 });
  });

  it("replaces unsaved text when it is asked to", async () => {
    editor.commands.insertContentAt(1, "mio ");
    readFile.mockResolvedValue("di fuori\n");
    getFileMtime.mockResolvedValue(2000);

    await expect(useAppStore.getState().reloadTabFromDisk(PATH)).resolves.toBe(true);

    expect(editor.getText()).toBe("di fuori");
    expect(useAppStore.getState().panes[0].tabs[0]?.isUnsaved).toBe(false);
  });

  // Otherwise the tab would hold the old text with the new date, and the next save would overwrite the disk.
  it("knows only the version it has read, if the file changes again meanwhile", async () => {
    getFileMtime.mockResolvedValue(2000);
    readFile.mockImplementation(async () => {
      getFileMtime.mockResolvedValue(3000);
      return "di fuori\n";
    });

    await useAppStore.getState().reloadTabFromDisk(PATH);

    expect(useAppStore.getState().panes[0].tabs[0]?.lastKnownMtime).toBe(2000);
  });

  it("forgets the frontmatter that is no longer in the file", async () => {
    useAppStore.getState().updateActiveTabInPane(0, { frontmatter: "---\ntitle: vecchio\n---" });
    readFile.mockResolvedValue("di fuori\n");
    getFileMtime.mockResolvedValue(2000);

    await useAppStore.getState().reloadTabFromDisk(PATH);

    // Saving would write it back.
    expect(useAppStore.getState().panes[0].tabs[0]?.frontmatter).toBe("");
  });
});

describe("openFile", () => {
  beforeEach(() => {
    readFile.mockReset().mockResolvedValue("ciao\n");
    getFileMtime.mockReset().mockResolvedValue(2000);
    useAppStore.setState({
      panes: [{ tabs: [], activeTabId: null }, { tabs: [], activeTabId: null }],
      tabs: [], activeTabId: null, activePaneIndex: 0, editorsByPane: [null, null], editor: null,
    } as never);
  });

  it("knows only the version it has read, if the file changes meanwhile", async () => {
    readFile.mockImplementation(async () => {
      getFileMtime.mockResolvedValue(3000);
      return "ciao\n";
    });

    await useAppStore.getState().openFile(PATH);

    expect(useAppStore.getState().panes[0].tabs[0]).toMatchObject({ path: PATH, lastKnownMtime: 2000 });
  });

  it("opens one tab when the same file is asked for twice", async () => {
    const { openFile, openFileInPane } = useAppStore.getState();
    await Promise.all([openFile(PATH), openFile(PATH), openFileInPane(PATH, 0)]);

    expect(useAppStore.getState().panes[0].tabs).toHaveLength(1);
  });
});
