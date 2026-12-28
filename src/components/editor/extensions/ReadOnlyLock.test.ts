import { afterEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/core";
import { getCardExtensions } from "@/components/card-mode/cardExtensions";
import { createDocumentExtensions } from "../document-extensions";

describe("ReadOnlyLock", () => {
  let editor: Editor;
  afterEach(() => editor.destroy());

  it.each([
    ["a document", () => createDocumentExtensions({ placeholder: "" })],
    ["a card", () => getCardExtensions("")],
  ])("keeps the text of %s from the commands while it is read-only", (_, extensions) => {
    const onUpdate = vi.fn();
    editor = new Editor({ extensions: extensions(), content: "<p>uno</p>", onUpdate });
    editor.chain().selectAll().toggleBold().run();
    const bold = editor.getHTML();
    expect(bold).toContain("<strong>uno</strong>");
    onUpdate.mockClear();

    editor.setEditable(false, false);
    editor.chain().selectAll().toggleItalic().run();
    editor.chain().undo().run();
    editor.view.dispatch(editor.state.tr.insertText("due", 1));
    expect(editor.getHTML()).toBe(bold);
    expect(onUpdate).not.toHaveBeenCalled();

    editor.setEditable(true, false);
    editor.chain().undo().run();
    expect(editor.getHTML()).not.toContain("<strong>");
  });

  it("lets through what the app loads, and what the extensions add to it", () => {
    editor = new Editor({ extensions: createDocumentExtensions({ placeholder: "" }), content: "<p>uno</p>" });
    editor.setEditable(false, false);
    editor.commands.setContent("<p>due</p>", { emitUpdate: false });
    expect(editor.getText()).toBe("due");
  });
});
