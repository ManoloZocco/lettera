import { describe, it, expect, afterEach } from "vitest";
import { Editor } from "@tiptap/core";
import type { Extensions } from "@tiptap/core";
import { createDocumentExtensions } from "../document-extensions";
import { getCardExtensions } from "@/components/card-mode/cardExtensions";

let editor: Editor | null = null;

afterEach(() => {
  editor?.destroy();
  editor = null;
  document.body.innerHTML = "";
});

function mount(extensions: Extensions): Editor {
  const element = document.createElement("div");
  document.body.appendChild(element);
  editor = new Editor({ element, extensions, content: "" });
  return editor;
}

/** jsdom has no ClipboardEvent: any paste event will do. */
function paste(ed: Editor, html: string) {
  ed.view.pasteHTML(html, new Event("paste") as ClipboardEvent);
}

// What Chrome puts on the clipboard when copying a paragraph from Gemini.
const FROM_WEB =
  '<meta charset="utf-8"><span style="color: rgb(31, 31, 31); font-family: &quot;Google Sans Text&quot;, sans-serif; font-size: 16px; background-color: rgb(255, 255, 255);">Lo Stato italiano verserà </span><strong style="color: rgb(31, 31, 31);">330 milioni</strong>';

describe.each([
  ["card", () => getCardExtensions("")],
  ["document", () => createDocumentExtensions({ placeholder: "" })],
])("PasteColorCleaner in the %s editor", (_name, extensions) => {
  it("drops the text color pasted from a web page", () => {
    const ed = mount(extensions());
    paste(ed, FROM_WEB);

    expect(ed.getText()).toContain("Lo Stato italiano verserà 330 milioni");
    expect(ed.getHTML()).not.toMatch(/color/);
    expect(ed.getHTML()).toContain("<strong>330 milioni</strong>");
  });

  it("keeps the colors of text copied inside Lettera", () => {
    const ed = mount(extensions());
    paste(
      ed,
      '<p data-pm-slice="1 1 []"><span style="color: rgb(220, 38, 38);">rosso</span></p>',
    );

    expect(ed.getHTML()).toMatch(/color: rgb\(220, 38, 38\)/);
  });

  it("keeps a pasted highlight", () => {
    const ed = mount(extensions());
    paste(ed, '<mark data-color="#fef08a" style="background-color: #fef08a; color: inherit">evidenziato</mark>');

    expect(ed.getHTML()).toContain("<mark");
    expect(ed.getHTML()).toContain("fef08a");
  });
});
