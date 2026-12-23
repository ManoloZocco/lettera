import { describe, it, expect, afterEach } from "vitest";
import { Editor } from "@tiptap/core";
import { TextSelection } from "@tiptap/pm/state";
import { createDocumentExtensions } from "../document-extensions";

let editor: Editor | null = null;

afterEach(() => {
  editor?.destroy();
  editor = null;
  document.body.innerHTML = "";
});

function mount(html: string): Editor {
  const element = document.createElement("div");
  document.body.appendChild(element);
  editor = new Editor({
    element,
    extensions: createDocumentExtensions({ placeholder: "" }),
    content: html,
  });
  return editor;
}

/** Presses a key on the editor as the browser would; true when the editor kept it. */
function press(ed: Editor, key: string, init: KeyboardEventInit = {}): boolean {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  ed.view.dom.dispatchEvent(event);
  return event.defaultPrevented;
}

/** Puts the cursor right after the first occurrence of `text`. */
function cursorAfter(ed: Editor, text: string): void {
  let target = -1;
  ed.state.doc.descendants((node, pos) => {
    if (target >= 0 || !node.isText) return;
    const index = node.text!.indexOf(text);
    if (index >= 0) target = pos + index + text.length;
  });
  if (target < 0) throw new Error(`text not found: ${text}`);
  ed.view.dispatch(ed.state.tr.setSelection(TextSelection.create(ed.state.doc, target)));
}

describe("Tab in the editor", () => {
  it("inserts a tab character in a paragraph and keeps the focus in the editor", () => {
    const ed = mount("<p>ciao mondo</p>");
    cursorAfter(ed, "ciao");
    expect(press(ed, "Tab")).toBe(true);
    expect(ed.state.doc.textContent).toBe("ciao\t mondo");
  });

  it("inserts a tab character in a heading", () => {
    const ed = mount("<h2>Titolo</h2>");
    cursorAfter(ed, "Tit");
    expect(press(ed, "Tab")).toBe(true);
    expect(ed.state.doc.textContent).toBe("Tit\tolo");
  });

  it("replaces the selected text with a tab", () => {
    const ed = mount("<p>uno due tre</p>");
    ed.commands.setTextSelection({ from: 5, to: 8 });
    expect(press(ed, "Tab")).toBe(true);
    expect(ed.state.doc.textContent).toBe("uno \t tre");
  });

  it("Shift-Tab removes the tab before the cursor", () => {
    const ed = mount("<p>a</p>");
    cursorAfter(ed, "a");
    press(ed, "Tab");
    expect(press(ed, "Tab", { shiftKey: true })).toBe(true);
    expect(ed.state.doc.textContent).toBe("a");
  });

  it("Shift-Tab removes the tab at the start of the line", () => {
    const ed = mount("<p>rientro</p>");
    ed.commands.setTextSelection(1);
    press(ed, "Tab");
    cursorAfter(ed, "rientro");
    expect(press(ed, "Tab", { shiftKey: true })).toBe(true);
    expect(ed.state.doc.textContent).toBe("rientro");
  });

  it("Shift-Tab leaves alone what comes before a tab at the start of the line", () => {
    const ed = mount("<p>x</p>");
    ed.commands.setContent({
      type: "doc",
      content: [{ type: "paragraph", content: [{ type: "variable", attrs: { key: "nome" } }, { type: "text", text: "\tciao" }] }],
    });
    cursorAfter(ed, "ciao");
    press(ed, "Tab", { shiftKey: true });
    expect(ed.state.doc.firstChild!.firstChild!.type.name).toBe("variable");
    expect(ed.state.doc.textContent).toContain("\tciao");
  });

  it("Tab with a selection that goes past a code block changes nothing", () => {
    const ed = mount("<pre><code>let a</code></pre><p>dopo</p>");
    const before = ed.state.doc;
    ed.view.dispatch(ed.state.tr.setSelection(TextSelection.create(before, 2, before.content.size - 2)));
    expect(press(ed, "Tab")).toBe(true);
    expect(press(ed, "Tab", { shiftKey: true })).toBe(true);
    expect(ed.state.doc.eq(before)).toBe(true);
  });

  it("Shift-Tab with no tab to remove stays in the editor and changes nothing", () => {
    const ed = mount("<p>testo</p>");
    cursorAfter(ed, "te");
    expect(press(ed, "Tab", { shiftKey: true })).toBe(true);
    expect(ed.state.doc.textContent).toBe("testo");
  });

  it("still nests a list item", () => {
    const ed = mount("<ul><li><p>uno</p></li><li><p>due</p></li></ul>");
    cursorAfter(ed, "due");
    expect(press(ed, "Tab")).toBe(true);
    expect(ed.getHTML()).toContain("<ul><li><p>due</p></li></ul>");
    expect(ed.state.doc.textContent).not.toContain("\t");
  });

  it("does nothing on the first list item, which cannot be nested, but keeps the focus", () => {
    const ed = mount("<ul><li><p>uno</p></li></ul>");
    cursorAfter(ed, "uno");
    const before = ed.getHTML();
    expect(press(ed, "Tab")).toBe(true);
    expect(ed.getHTML()).toBe(before);
  });

  it("still moves to the next table cell", () => {
    const ed = mount("<table><tbody><tr><td><p>a</p></td><td><p>b</p></td></tr></tbody></table>");
    cursorAfter(ed, "a");
    expect(press(ed, "Tab")).toBe(true);
    expect(ed.state.selection.$from.parent.textContent).toBe("b");
    expect(ed.state.doc.textContent).toBe("ab");
  });

  it("indents a code block with spaces", () => {
    const ed = mount("<pre><code>x = 1</code></pre>");
    ed.commands.setTextSelection(1);
    expect(press(ed, "Tab")).toBe(true);
    expect(ed.state.doc.textContent).toBe("    x = 1");
  });

  it("Escape then Tab leaves the editor to the browser", () => {
    const ed = mount("<p>testo</p>");
    cursorAfter(ed, "testo");
    press(ed, "Escape");
    expect(press(ed, "Tab")).toBe(false);
    expect(ed.state.doc.textContent).toBe("testo");
  });

  it("Escape then Shift-Tab leaves the editor too", () => {
    const ed = mount("<p>testo</p>");
    cursorAfter(ed, "testo");
    press(ed, "Escape");
    press(ed, "Shift", { shiftKey: true });
    expect(press(ed, "Tab", { shiftKey: true })).toBe(false);
  });

  it("a key pressed after Escape makes Tab insert a tab again", () => {
    const ed = mount("<p>testo</p>");
    cursorAfter(ed, "testo");
    press(ed, "Escape");
    press(ed, "ArrowLeft");
    expect(press(ed, "Tab")).toBe(true);
    expect(ed.state.doc.textContent).toContain("\t");
  });
});

describe("tab characters in the editor's HTML", () => {
  it("survive setContent of the editor's own HTML", () => {
    const ed = mount("<p>a</p><h2>b</h2>");
    cursorAfter(ed, "a");
    press(ed, "Tab");
    cursorAfter(ed, "b");
    press(ed, "Tab");
    ed.commands.setContent(ed.getHTML(), { emitUpdate: false });
    expect(ed.state.doc.child(0).textContent).toBe("a\t");
    expect(ed.state.doc.child(1).textContent).toBe("b\t");
  });

  it("leave paragraphs without tabs as they were", () => {
    const ed = mount("<p>a</p>");
    expect(ed.getHTML()).toBe("<p>a</p>");
  });
});
