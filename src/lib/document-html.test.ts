import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { Editor } from "@tiptap/core";
import { DOMSerializer } from "@tiptap/pm/model";
import { createDocumentExtensions } from "@/components/editor/document-extensions";
import { markdownToHtml } from "@/lib/markdown";
import { documentHtml } from "./document-html";

const EDITOR_STRESS = "docs/test-documents/editor-stress.md";
const FIXTURES = [EDITOR_STRESS, "docs/test-documents/stampa-stress.md"];

let editors: Editor[] = [];
function editorWith(html: string): Editor {
  const editor = new Editor({ extensions: createDocumentExtensions({ placeholder: "" }), content: html });
  editors.push(editor);
  return editor;
}

afterEach(() => {
  editors.forEach((e) => e.destroy());
  editors = [];
  vi.restoreAllMocks();
});

describe("documentHtml", () => {
  it.each(FIXTURES)("gives the same HTML as editor.getHTML() for %s", (path) => {
    const editor = editorWith(markdownToHtml(readFileSync(path, "utf8")));
    expect(documentHtml(editor.state.doc)).toBe(editor.getHTML());
  });

  it("gives the same HTML for an empty document", () => {
    const editor = editorWith("");
    expect(documentHtml(editor.state.doc)).toBe(editor.getHTML());
  });

  it("stays the same as getHTML() after typing, deleting and adding blocks", () => {
    const editor = editorWith(markdownToHtml(readFileSync(EDITOR_STRESS, "utf8")));
    documentHtml(editor.state.doc);
    editor.commands.setTextSelection(40);
    editor.commands.insertContent("parole nuove");
    expect(documentHtml(editor.state.doc)).toBe(editor.getHTML());
    editor.commands.setTextSelection({ from: 10, to: 120 });
    editor.commands.deleteSelection();
    expect(documentHtml(editor.state.doc)).toBe(editor.getHTML());
    editor.commands.focus("end");
    editor.commands.insertContent("<ul><li><p>uno</p></li><li><p>due</p></li></ul><h2>Titolo</h2>");
    expect(documentHtml(editor.state.doc)).toBe(editor.getHTML());
  });

  it("serializes again only the block that changed", () => {
    const paragraphs = Array.from({ length: 100 }, (_, i) => `<p>Paragrafo ${i} con <em>corsivo</em>.</p>`).join("");
    const editor = editorWith(paragraphs);
    documentHtml(editor.state.doc);
    const spy = vi.spyOn(DOMSerializer.prototype, "serializeFragment");
    editor.commands.setTextSelection(30);
    editor.commands.insertContent("x");
    documentHtml(editor.state.doc);
    // serializeFragment also runs on each block's own content: count the blocks
    const blocks = spy.mock.calls.filter(([fragment]) => fragment.firstChild?.isBlock);
    expect(blocks).toHaveLength(1);
  });
});
