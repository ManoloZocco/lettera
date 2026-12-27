import i18n from "@/i18n";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import Superscript from "@tiptap/extension-superscript";
import { describe, expect, it } from "vitest";
import { htmlToMarkdown, markdownToHtml, sanitizeStoredHtml } from "@/lib/markdown";
import { FootnoteContent, FootnoteRef, FootnoteRenumber } from "./Footnote";

// The editor registers Superscript too, whose plain `sup` rule used to win.
const load = (md: string) =>
  new Editor({
    element: document.createElement("div"),
    extensions: [StarterKit, Superscript, FootnoteRef, FootnoteContent, FootnoteRenumber],
    content: markdownToHtml(md),
  });

describe("FootnoteRef parsing", () => {

  it("loads a reference as a footnote node, not as a superscript number", () => {
    const editor = load("Testo[^1].\n\n[^1]: Nota.");
    const inline = editor.getJSON().content![0]!.content!;
    expect(inline.some((n) => n.type === "footnoteRef")).toBe(true);
    expect(inline.some((n) => n.marks?.some((m) => m.type === "superscript"))).toBe(false);
    editor.destroy();
  });

  it("saves a reference back as [^1] and leaves ordinary superscript alone", () => {
    const editor = load("Testo[^1] e x^2^.\n\n[^1]: Nota.");
    expect(htmlToMarkdown(editor.getHTML())).toBe("Testo[^1] e x^2^.\n\n[^1]: Nota.");
    editor.destroy();
  });
});

describe("FootnoteRenumber", () => {
  const numbers = (editor: Editor, type: string) => {
    const found: number[] = [];
    editor.state.doc.descendants((node) => {
      if (node.type.name === type) found.push(node.attrs.index as number);
    });
    return found;
  };

  it("gives every citation of the same note the same number", () => {
    const editor = load("Prima[^a], seconda[^b], di nuovo la prima[^a].\n\n[^a]: Uno.\n[^b]: Due.");
    editor.commands.insertContentAt(1, "Ecco: "); // any edit renumbers
    expect(numbers(editor, "footnoteRef")).toEqual([1, 2, 1]);
    expect(numbers(editor, "footnoteContent")).toEqual([1, 2]);
    const md = htmlToMarkdown(editor.getHTML());
    expect(md).toContain("Ecco: Prima[^1], seconda[^2], di nuovo la prima[^1].");
    expect(md).toContain("[^1]: Uno.");
    expect(md).toContain("[^2]: Due.");
    editor.destroy();
  });

  it("keeps each citation tied to its note when the document is reopened from its HTML", () => {
    const first = load("Uno[^a] e due[^b].\n\n[^a]: A.\n[^b]: B.");
    const editor = new Editor({
      element: document.createElement("div"),
      extensions: [StarterKit, Superscript, FootnoteRef, FootnoteContent, FootnoteRenumber],
      content: sanitizeStoredHtml(first.getHTML()),
    });
    expect(editor.getJSON()).toEqual(first.getJSON());
    editor.commands.insertContentAt(1, "Ecco: ");
    expect(numbers(editor, "footnoteRef")).toEqual([1, 2]);
    expect(htmlToMarkdown(editor.getHTML())).toContain("Ecco: Uno[^1] e due[^2].");
    first.destroy();
    editor.destroy();
  });

  it("numbers notes in the order they are first cited", () => {
    const editor = load("Uno[^a] e due[^b].\n\n[^a]: A.\n[^b]: B.");
    // Cite b before a: b becomes note 1 and a note 2, definitions included.
    editor.commands.insertContentAt(1, { type: "footnoteRef", attrs: { id: "fn-loaded-b", index: 9 } });
    expect(numbers(editor, "footnoteRef")).toEqual([1, 2, 1]);
    expect(numbers(editor, "footnoteContent")).toEqual([2, 1]);
    editor.destroy();
  });

  it("numbers a new footnote after the notes already cited, not after every citation", () => {
    const editor = load("Prima[^a] e ancora[^a].\n\n[^a]: A.");
    editor.commands.setTextSelection(editor.state.doc.firstChild!.nodeSize - 1); // end of the text
    editor.commands.addFootnote();
    expect(numbers(editor, "footnoteRef")).toEqual([1, 1, 2]);
    expect(numbers(editor, "footnoteContent")).toEqual([1, 2]);
    editor.destroy();
  });

  it("writes the text of a new footnote in the language of the app", async () => {
    await i18n.changeLanguage("it");
    const editor = load("Prima.");
    editor.commands.addFootnote();
    expect(htmlToMarkdown(editor.getHTML())).toContain("[^1]: Testo della nota");
    editor.destroy();
  });
});
