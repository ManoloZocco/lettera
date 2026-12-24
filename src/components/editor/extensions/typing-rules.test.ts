import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { Editor } from "@tiptap/core";
import { useAppStore } from "@/stores/app-store";
import { createDocumentExtensions } from "../document-extensions";

let editor: Editor;

/** Types like the browser does; ⏎ is Enter, ↵ is Shift+Enter. */
function typed(text: string): string {
  for (const ch of text) {
    if (ch === "⏎") {
      const event = new KeyboardEvent("keydown", { key: "Enter", cancelable: true });
      editor.view.someProp("handleKeyDown", (f) => f(editor.view, event));
    } else if (ch === "↵") {
      editor.commands.setHardBreak();
    } else {
      const { from, to } = editor.state.selection;
      const insert = () => editor.state.tr.insertText(ch);
      if (!editor.view.someProp("handleTextInput", (f) => f(editor.view, from, to, ch, insert))) {
        editor.view.dispatch(insert());
      }
    }
  }
  return editor.state.doc.toString();
}

beforeEach(() => {
  useAppStore.setState((s) => ({ settings: { ...s.settings, smartTypography: true, autoCloseBrackets: false } }));
  editor = new Editor({
    element: document.createElement("div"),
    extensions: createDocumentExtensions({ placeholder: "" }),
    content: "<p></p>",
  });
});

afterEach(() => editor.destroy());

describe("what typing changes by itself", () => {
  it.each([
    ["l'\"arco\"", "l’“arco”"],
    ["\"l'\"arco", "“l’”arco"],
    ["\"'ciao'\"", "“‘ciao’”"],
    ["—\"ciao\"", "—“ciao”"],
    ["\"no—\"", "“no—”"],
    ["«'a'»", "«‘a’»"],
  ])("curls the quotes of %s", (text, expected) => {
    typed(text);
    expect(editor.getText()).toBe(expected);
  });

  it("opens a quote after a line break", () => {
    expect(typed('a↵"ciao"')).toBe('doc(paragraph("a", hardBreak, "“ciao”"))');
  });

  it("makes marks after a line break", () => {
    expect(typed("a↵**b** ==c==")).toBe('doc(paragraph("a", hardBreak, bold("b"), " ", highlight("c")))');
  });

  it("makes signs after a line break", () => {
    expect(typed("a↵1/2 b")).toBe('doc(paragraph("a", hardBreak, "½ b"))');
  });

  it("does not make a mark across a line break", () => {
    expect(typed("**a↵b**")).toBe('doc(paragraph("**a", hardBreak, "b**"))');
  });

  it("starts a new paragraph with Enter after a fraction", () => {
    expect(typed("1/2⏎x")).toBe('doc(paragraph("1/2"), paragraph("x"))');
  });

  it("makes a task of - [ ]", () => {
    expect(typed("- [ ] fare⏎altro")).toBe(
      'doc(taskList(taskItem(paragraph("fare")), taskItem(paragraph("altro"))), paragraph)',
    );
  });

  it("makes a done task of - [x]", () => {
    typed("- [x] fatto");
    expect(editor.state.doc.firstChild!.firstChild!.attrs.checked).toBe(true);
  });

  it("does not make tasks of the other items of a list", () => {
    expect(typed("- a⏎[ ] b")).toBe('doc(bulletList(listItem(paragraph("a")), listItem(paragraph("[ ] b"))), paragraph)');
  });
});
