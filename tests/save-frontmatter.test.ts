import { describe, it, expect, beforeEach, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { useAppStore, type Tab } from "../src/stores/app-store";
import { composeMarkdownFile, extractFrontmatter } from "../src/lib/markdown";
import { saveAllDocuments, saveCurrentDocument } from "../src/lib/tauri";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue(undefined),
}));

const FRONTMATTER = "---\ntitle: Capitolo uno\ntags: [bozza]\n---";

function editorWith(html: string): Editor {
  return new Editor({ extensions: [StarterKit], content: html });
}

function writesTo(path: string): string[] {
  return vi
    .mocked(invoke)
    .mock.calls.filter(([cmd, args]) => cmd === "atomic_write_file" && (args as { path: string }).path === path)
    .map(([, args]) => (args as { content: string }).content);
}

function openTab(tab: Tab, editor: Editor) {
  useAppStore.setState((s) => ({
    panes: [{ tabs: [tab], activeTabId: tab.id }, s.panes[1]],
    tabs: [tab],
    activeTabId: tab.id,
    activePaneIndex: 0,
    currentFile: tab.path,
    isUnsaved: tab.isUnsaved,
    editor: editor as never,
    editorsByPane: [editor as never, null],
  }));
}

describe("composeMarkdownFile", () => {
  it("puts back what extractFrontmatter set aside", () => {
    const { frontmatter, body } = extractFrontmatter(`${FRONTMATTER}\n\nTesto.\n`);
    expect(composeMarkdownFile(body, frontmatter)).toContain(FRONTMATTER);
    expect(extractFrontmatter(composeMarkdownFile(body, frontmatter)).frontmatter).toBe(FRONTMATTER);
  });

  it("leaves a document without frontmatter untouched", () => {
    expect(composeMarkdownFile("Testo.")).toBe("Testo.");
  });
});

describe("manual saves", () => {
  beforeEach(() => {
    vi.mocked(invoke).mockClear();
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("Save keeps the frontmatter of the open file", async () => {
    const tab: Tab = {
      id: "t1",
      path: "/vault/uno.md",
      title: "uno",
      content: "<p>Vecchio</p>",
      isUnsaved: true,
      frontmatter: FRONTMATTER,
    };
    openTab(tab, editorWith("<p>Nuovo</p>"));

    expect(await saveCurrentDocument()).toBe(true);
    const [written] = writesTo("/vault/uno.md");
    expect(written?.startsWith(FRONTMATTER)).toBe(true);
    expect(written).toContain("Nuovo");
  });

  it("Save and close writes the live editor text, frontmatter included", async () => {
    const tab: Tab = {
      id: "t1",
      path: "/vault/uno.md",
      title: "uno",
      // Stale: only refreshed on save and on tab switches.
      content: "<p>Ultimo salvataggio</p>",
      isUnsaved: true,
      frontmatter: FRONTMATTER,
    };
    openTab(tab, editorWith("<p>Scritto dopo</p>"));

    await saveAllDocuments();
    const [written] = writesTo("/vault/uno.md");
    expect(written?.startsWith(FRONTMATTER)).toBe(true);
    expect(written).toContain("Scritto dopo");
    expect(written).not.toContain("Ultimo salvataggio");
    expect(useAppStore.getState().panes[0].tabs[0]?.isUnsaved).toBe(false);
  });
});
