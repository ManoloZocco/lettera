import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/core";
import { invoke } from "@tauri-apps/api/core";
import { createDocumentExtensions } from "@/components/editor/document-extensions";
import { documentFromFile, documentToMarkdownFile } from "@/lib/markdown-rust";
import { liveTabDocument } from "@/lib/tab-text";
import { deletePath, renamePath, saveAllDocuments, saveDocument, saveTab } from "@/lib/tauri";
import { useAppStore, type Tab } from "@/stores/app-store";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), convertFileSrc: (p: string) => p }));
vi.mock("@/lib/document-saved", () => ({ noteDocumentSaved: vi.fn() }));

const JSON_DOC = { type: "doc", content: [{ type: "paragraph", content: [{ type: "text", text: "Perché" }] }] };
const SOURCE = { html: "<p>Perché</p>", json: JSON_DOC };
const bytes = (text: string) => new TextEncoder().encode(text).buffer;
const initial = useAppStore.getState();

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.spyOn(console, "warn").mockImplementation(() => {});
});
afterEach(() => {
  useAppStore.setState(initial, true);
  vi.restoreAllMocks();
});

const tab = (over: Partial<Tab>): Tab => ({ id: "t1", path: "/a.md", content: "", title: "a", isUnsaved: true, ...over });
const show = (t: Tab, editor: Editor | null) =>
  useAppStore.setState({ panes: [{ tabs: [t], activeTabId: "t1" }, { tabs: [], activeTabId: null }], activePaneIndex: 0, editor, editorsByPane: [editor, null] });

describe("Markdown written in Rust", () => {
  it("sends the document as raw bytes, with its frontmatter, and returns the text of the file", async () => {
    vi.mocked(invoke).mockResolvedValue(bytes("\uFEFFda Rust 😀"));
    expect(await documentToMarkdownFile(SOURCE, "---\na: 1\n---")).toBe("\uFEFFda Rust 😀");
    const [command, body] = vi.mocked(invoke).mock.calls[0]!;
    expect(command).toBe("document_to_markdown");
    expect(JSON.parse(new TextDecoder().decode(body as Uint8Array))).toEqual({ frontmatter: "---\na: 1\n---", document: JSON_DOC });
  });

  it("falls back to TypeScript, frontmatter included, when Rust cannot write the document", async () => {
    vi.mocked(invoke).mockRejectedValue("no");
    expect(await documentToMarkdownFile(SOURCE, "---\na: 1\n---")).toBe("---\na: 1\n---\n\nPerché");
  });

  it.each([undefined, new ArrayBuffer(0)])("does not take an answer without text for an empty document (%s)", async (answer) => {
    vi.mocked(invoke).mockResolvedValue(answer);
    expect(await documentToMarkdownFile(SOURCE)).toBe("Perché");
    expect(await documentToMarkdownFile({ html: "<p></p>", json: { type: "doc", content: [{ type: "paragraph" }] } })).toBe("");
  });

  it("does not wait for Rust forever", async () => {
    vi.useFakeTimers();
    vi.mocked(invoke).mockReturnValue(new Promise(() => {}));
    const text = documentToMarkdownFile(SOURCE);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(await text).toBe("Perché");
    vi.useRealTimers();
  });

  it("uses TypeScript when the JSON is missing or the hidden setting says so", async () => {
    expect(await documentToMarkdownFile({ html: SOURCE.html })).toBe("Perché");
    useAppStore.setState((s) => ({ settings: { ...s.settings, rustMarkdown: { write: false } } }));
    expect(await documentToMarkdownFile(SOURCE)).toBe("Perché");
    expect(invoke).not.toHaveBeenCalled();
  });
});

describe("Markdown read in Rust", () => {
  const FILE = "---\na: 1\n---\n\nPerché";

  it("sends the file and its folder, and keeps the document next to its own HTML", async () => {
    vi.mocked(invoke).mockResolvedValue(bytes(JSON.stringify(JSON_DOC)));
    expect(await documentFromFile(FILE, "/note/a.md")).toEqual({ content: SOURCE.html, parsedDoc: SOURCE, frontmatter: "---\na: 1\n---" });
    const [command, body] = vi.mocked(invoke).mock.calls[0]!;
    expect(command).toBe("markdown_to_document");
    expect(JSON.parse(new TextDecoder().decode(body as Uint8Array))).toEqual({ text: FILE, folder: "/note" });
  });

  it.each([
    ["an error", () => Promise.reject(new Error("too deep"))],
    ["no answer", () => Promise.resolve(undefined)],
    ["something that is not a document", () => Promise.resolve(bytes('{"type":"doc","content":[{"type":"sconosciuto"}]}'))],
  ])("still opens the file with TypeScript after %s", async (_what, answer) => {
    vi.mocked(invoke).mockImplementation(answer);
    const { content, frontmatter } = await documentFromFile(FILE, "/note/a.md");
    expect([content.trim(), frontmatter]).toEqual([SOURCE.html, "---\na: 1\n---"]);
  });

  it("leaves to TypeScript an empty file, one that holds HTML, and all of them if the hidden setting says so", async () => {
    expect((await documentFromFile("---\na: 1\n---\n", "/a.md")).content).toBe("");
    expect((await documentFromFile("<p>Uno<script>x</script></p>", "/a.md")).content).toBe("<p>Uno</p>");
    useAppStore.setState((s) => ({ settings: { ...s.settings, rustMarkdown: { read: false } } }));
    expect((await documentFromFile("Perché", "/a.md")).content.trim()).toBe(SOURCE.html);
    expect(invoke).not.toHaveBeenCalled();
  });
});

describe("a save under way", () => {
  /** The files written, in order; each conversion ends when the test says so. */
  function disk() {
    const written: string[] = [];
    const conversions: ((text: string) => void)[] = [];
    vi.mocked(invoke).mockImplementation(async (command, args) => {
      if (command === "document_to_markdown") return new Promise((resolve) => conversions.push((t) => resolve(bytes(t))));
      if (command === "rename_path" || command === "delete_path") return void written.push(command);
      if (command !== "atomic_write_file") return null;
      const { path, content } = args as { path: string; content: string };
      if (content === "rotto") throw new Error("disco pieno");
      written.push(`${path}: ${content}`);
    });
    return { written, conversions };
  }

  it("does not let an older text land over a newer one", async () => {
    const { written, conversions } = disk();
    const first = saveDocument("/a.md", SOURCE);
    const second = saveDocument("/a.md", SOURCE);
    const other = saveDocument("/b.md", SOURCE);
    // The second save of a.md waits for the first one; b.md does not.
    await vi.waitFor(() => expect(conversions).toHaveLength(2));
    conversions[1]!("altro");
    await other;
    conversions[0]!("vecchio");
    await first;
    await vi.waitFor(() => expect(conversions).toHaveLength(3));
    conversions[2]!("nuovo");
    await second;
    expect(written).toEqual(["/b.md: altro", "/a.md: vecchio", "/a.md: nuovo"]);
  });

  it("goes on after a save that failed, which still reports its error", async () => {
    const { written, conversions } = disk();
    const first = saveDocument("/a.md", SOURCE);
    const second = saveDocument("/a.md", SOURCE);
    await vi.waitFor(() => expect(conversions).toHaveLength(1));
    conversions[0]!("rotto");
    await expect(first).rejects.toThrow("disco pieno");
    await vi.waitFor(() => expect(conversions).toHaveLength(2));
    conversions[1]!("nuovo");
    await second;
    expect(written).toEqual(["/a.md: nuovo"]);
  });

  it.each([
    ["rename_path", () => renamePath("/note", "/altro")],
    ["delete_path", () => deletePath("/note", { propagate: false })],
  ])("ends before its file, or the folder, goes away (%s)", async (command, leave) => {
    const { written, conversions } = disk();
    const saving = saveDocument("/note/a.md", SOURCE);
    const leaving = leave();
    await vi.waitFor(() => expect(conversions).toHaveLength(1));
    conversions[0]!("testo");
    await Promise.all([saving, leaving]);
    expect(written).toEqual(["/note/a.md: testo", command]);
  });

  it("does not mark as saved a tab that has another name by then", async () => {
    const { written, conversions } = disk();
    const open = tab({ content: SOURCE.html, parsedDoc: SOURCE });
    show(open, null);
    const saving = saveTab(open);
    await vi.waitFor(() => expect(conversions).toHaveLength(1));
    useAppStore.getState().updateTab("t1", { path: "/b.md" });
    conversions[0]!("testo");
    expect(await saving).toBe(false);
    expect(written).toEqual(["/a.md: testo"]);
    expect(useAppStore.getState().panes[0].tabs[0]!.isUnsaved).toBe(true);
  });

  it("is followed by another one, before closing, for what was typed meanwhile", async () => {
    const { written, conversions } = disk();
    show(tab({ content: SOURCE.html, parsedDoc: SOURCE }), null);
    const saving = saveAllDocuments();
    await vi.waitFor(() => expect(conversions).toHaveLength(1));
    const html = "<p>Perché sì</p>";
    useAppStore.getState().updateTab("t1", { content: html, parsedDoc: { html, json: JSON_DOC } });
    conversions[0]!("prima");
    await vi.waitFor(() => expect(conversions).toHaveLength(2));
    conversions[1]!("dopo");
    expect(await saving).toEqual([]);
    expect(written).toEqual(["/a.md: prima", "/a.md: dopo"]);
    expect(useAppStore.getState().panes[0].tabs[0]!.isUnsaved).toBe(false);
  });
});

describe("liveTabDocument", () => {
  it("takes text and JSON from the same document of the view", () => {
    const editor = new Editor({ extensions: createDocumentExtensions({ placeholder: "" }), content: "<p>Nuovo</p>" });
    const t = tab({ content: "<p>Vecchio</p>", parsedDoc: { html: "<p>Vecchio</p>", json: JSON_DOC } });
    show(t, editor);
    expect(liveTabDocument(t)).toEqual({ html: editor.getHTML(), json: editor.getJSON() });
    editor.destroy();
  });

  it("takes the JSON kept in a background tab only if it is that of its text", () => {
    const t = tab({ content: SOURCE.html, parsedDoc: SOURCE });
    show(t, null);
    expect(liveTabDocument(t)).toEqual(SOURCE);
    const edited = tab({ content: "<p>Dopo</p>", parsedDoc: SOURCE });
    show(edited, null);
    expect(liveTabDocument(edited)).toEqual({ html: "<p>Dopo</p>", json: undefined });
  });
});
