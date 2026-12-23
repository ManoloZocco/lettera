import { afterEach, describe, expect, it } from "vitest";
import { Editor, type JSONContent } from "@tiptap/core";
import { TextSelection } from "@tiptap/pm/state";
import { createDocumentExtensions } from "../document-extensions";

let editor: Editor | null = null;

afterEach(() => {
  editor?.destroy();
  editor = null;
});

const p = (text: string): JSONContent => ({ type: "paragraph", content: [{ type: "text", text }] });
const item = (...content: JSONContent[]): JSONContent => ({ type: "listItem", content });
const bullets = (...content: JSONContent[]): JSONContent => ({ type: "bulletList", content });

/** An editor with the cursor at the start of `text`. */
function mount(content: JSONContent[], text: string): Editor {
  editor = new Editor({
    element: document.createElement("div"),
    extensions: createDocumentExtensions({ placeholder: "" }),
    content: { type: "doc", content },
  });
  let at = -1;
  editor.state.doc.descendants((node, pos) => {
    if (node.text === text) at = pos;
  });
  editor.view.dispatch(editor.state.tr.setSelection(TextSelection.create(editor.state.doc, at)));
  return editor;
}

function press(ed: Editor, key: string, init: KeyboardEventInit = {}): void {
  ed.view.dom.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }));
}

/** The document as nested type names and texts. */
const shape = (ed: Editor): string => ed.state.doc.toString();

describe("The keys of lists", () => {
  it("Backspace on the first bullet after a task list only takes it out of its list", () => {
    const task = { type: "taskItem", attrs: { checked: false }, content: [p("fatto")] };
    const ed = mount([{ type: "taskList", content: [task] }, bullets(item(p("uno")), item(p("due")))], "uno");
    press(ed, "Backspace");
    expect(shape(ed)).toContain('taskList(taskItem(paragraph("fatto"))), paragraph("uno"), bulletList(listItem(paragraph("due")))');
  });

  it("Backspace right after a task list still joins the line to the last task", () => {
    const task = { type: "taskItem", attrs: { checked: false }, content: [p("fatto")] };
    const ed = mount([{ type: "taskList", content: [task] }, p("uno")], "uno");
    press(ed, "Backspace");
    expect(shape(ed)).toContain('taskList(taskItem(paragraph("fattouno")))');
  });

  it("Shift-Tab on an item that cannot move out leaves the items after it where they are", () => {
    const inner = bullets(item(p("uno")), item(p("due")), item(p("tre")));
    const formula = { type: "mathBlock", content: [{ type: "text", text: "x" }] };
    const ed = mount([bullets(item(p("fuori"), inner, formula))], "due");
    const before = ed.state.doc;
    press(ed, "Tab", { shiftKey: true });
    expect(ed.state.doc.eq(before)).toBe(true);
  });

  it("Shift-Tab still moves an item to the outer list, with the ones after it inside", () => {
    const inner = bullets(item(p("uno")), item(p("due")), item(p("tre")));
    const ed = mount([bullets(item(p("fuori"), inner))], "due");
    press(ed, "Tab", { shiftKey: true });
    expect(shape(ed)).toContain(
      'bulletList(listItem(paragraph("fuori"), bulletList(listItem(paragraph("uno")))), listItem(paragraph("due"), bulletList(listItem(paragraph("tre")))))',
    );
  });
});
