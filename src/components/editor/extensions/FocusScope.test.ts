import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import type { DecorationSet } from "@tiptap/pm/view";
import { afterEach, describe, expect, it } from "vitest";

import { FocusScope } from "./FocusScope";
import { Variable } from "./Variable";

const PARAGRAPH = "Can be the sentence. This is the one I am on, and it is lit.";

/** The text the sentence scope keeps lit with the caret at `offset` of the paragraph. */
function litWith(editor: Editor, offset: number): string[] {
  editor.commands.setTextSelection(1 + offset);
  const set = editor.state.plugins
    .map((p) => p.getState(editor.state) as DecorationSet | undefined)
    .find((s) => typeof s?.find === "function" && s.find().some((d) => (d as { type?: { attrs?: { class?: string } } }).type?.attrs?.class === "focus-sentence-active"));
  return (set?.find() ?? []).map((d) => editor.state.doc.textBetween(d.from, d.to));
}

describe("FocusScope, sentence", () => {
  let editor: Editor | null = null;
  afterEach(() => {
    editor?.destroy();
    editor = null;
  });
  const make = () =>
    (editor = new Editor({
      extensions: [StarterKit, FocusScope.configure({ getScope: () => "sentence" })],
      content: `<p>${PARAGRAPH}</p>`,
    }));

  it("lights the sentence the caret is in", () => {
    expect(litWith(make(), 5)).toEqual(["Can be the sentence. "]);
  });

  it("keeps the sentence just finished lit, with the caret after its full stop", () => {
    expect(litWith(make(), PARAGRAPH.length)).toEqual(["This is the one I am on, and it is lit."]);
    expect(litWith(editor!, "Can be the sentence.".length)).toEqual(["Can be the sentence. "]);
  });

  it("moves on to the next sentence once a space follows the full stop", () => {
    expect(litWith(make(), "Can be the sentence. ".length)).toEqual(["This is the one I am on, and it is lit."]);
  });

  it("does not slip after a line break or a variable", () => {
    editor = new Editor({
      extensions: [StarterKit, Variable, FocusScope.configure({ getScope: () => "sentence" })],
      content: '<p>Uno<br>due. <span data-type="variable" data-key="k"></span> tre. Fine.</p>',
    });
    expect(litWith(editor, 2)).toEqual(["Unodue. "]);
    expect(litWith(editor, 11)).toEqual([" tre. "]);
    expect(litWith(editor, 17)).toEqual(["Fine."]);
  });
});
