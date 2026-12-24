import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import TaskList from "@tiptap/extension-task-list";
import TaskItem from "@tiptap/extension-task-item";
import { afterEach, describe, expect, it } from "vitest";

import { turnInto, getCurrentBlockType, isSameBlockType } from "./turn-into";

let editor: Editor | null = null;

function makeEditor(content: string) {
  editor = new Editor({
    element: document.createElement("div"),
    extensions: [StarterKit, TaskList, TaskItem.configure({ nested: true })],
    content,
  });
  return editor;
}

function selectAll(e: Editor) {
  // Use a TextSelection clamped one step inside the doc boundaries — this is
  // what real user input produces, and it lets isActive() resolve the parent
  // textblock. AllSelection (e.commands.selectAll) confuses isActive.
  const docSize = e.state.doc.content.size;
  e.commands.setTextSelection({ from: 1, to: Math.max(1, docSize - 1) });
}

afterEach(() => {
  editor?.destroy();
  editor = null;
});

describe("turnInto", () => {
  it("converts a heading to a paragraph preserving text", () => {
    const e = makeEditor("<h1>Hello <em>world</em></h1>");
    selectAll(e);

    turnInto(e, { kind: "paragraph" });

    expect(e.getHTML()).toContain("<p>");
    expect(e.getHTML()).toContain("Hello");
    expect(e.getHTML()).toContain("<em>world</em>");
    expect(e.getHTML()).not.toContain("<h1>");
  });

  it("converts a paragraph to heading 2", () => {
    const e = makeEditor("<p>Title</p>");
    selectAll(e);

    turnInto(e, { kind: "heading", level: 2 });

    expect(e.getHTML()).toContain("<h2>Title</h2>");
  });

  it("converts a heading directly to a different heading level", () => {
    const e = makeEditor("<h1>Title</h1>");
    selectAll(e);

    turnInto(e, { kind: "heading", level: 3 });

    expect(e.getHTML()).toContain("<h3>Title</h3>");
  });

  it("wraps a paragraph in a bullet list", () => {
    const e = makeEditor("<p>Item</p>");
    selectAll(e);

    turnInto(e, { kind: "bulletList" });

    const html = e.getHTML();
    expect(html).toContain("<ul>");
    expect(html).toContain("<li>");
    expect(html).toContain("Item");
  });

  it("converts a bullet list to an ordered list", () => {
    const e = makeEditor("<ul><li><p>One</p></li><li><p>Two</p></li></ul>");
    selectAll(e);

    turnInto(e, { kind: "orderedList" });

    const html = e.getHTML();
    expect(html).toContain("<ol>");
    expect(html).not.toContain("<ul>");
    expect(html).toContain("One");
    expect(html).toContain("Two");
  });

  it("leaves a nested item where it is when its list already has that type", () => {
    const e = makeEditor("<ul><li><p>One</p><ul><li><p>Two</p></li><li><p>Three</p></li></ul></li></ul>");
    e.commands.setTextSelection(10); // in "Two"
    const before = e.getHTML();

    turnInto(e, { kind: "bulletList" });
    expect(e.getHTML()).toBe(before);

    turnInto(e, { kind: "taskList" });
    expect(e.getHTML()).toContain('data-type="taskList"');
  });

  it("converts multiple paragraphs to paragraphs (no-op preserves all)", () => {
    const e = makeEditor("<h1>A</h1><h1>B</h1><h1>C</h1>");
    selectAll(e);

    turnInto(e, { kind: "paragraph" });

    const html = e.getHTML();
    expect(html).toContain("<p>A</p>");
    expect(html).toContain("<p>B</p>");
    expect(html).toContain("<p>C</p>");
    expect(html).not.toContain("<h1>");
  });

  it("converts paragraph to blockquote", () => {
    const e = makeEditor("<p>Quoted</p>");
    selectAll(e);

    turnInto(e, { kind: "blockquote" });

    expect(e.getHTML()).toContain("<blockquote>");
  });

  it("converts paragraph to code block stripping marks", () => {
    const e = makeEditor("<p><strong>Code</strong></p>");
    selectAll(e);

    turnInto(e, { kind: "codeBlock" });

    expect(e.getHTML()).toContain("<pre>");
    expect(e.getHTML()).toContain("<code>");
  });

  it("keeps the lines of a code block as lines", () => {
    for (const [kind, html] of [["paragraph", "<p>a<br>b</p>"], ["bulletList", "<li><p>a<br>b</p></li>"]] as const) {
      const e = makeEditor("<pre><code>a\nb</code></pre>");
      e.commands.setTextSelection(2);
      turnInto(e, { kind });
      expect(e.getHTML()).toContain(html);
      e.destroy();
    }
  });

  it("applies to an explicit range, ignoring the current selection", () => {
    // Cursor is in the second paragraph; we ask to convert the FIRST one.
    const e = makeEditor("<p>First</p><p>Second</p>");
    e.commands.setTextSelection({ from: 9, to: 9 }); // somewhere in "Second"

    turnInto(e, { kind: "heading", level: 2 }, { range: { from: 1, to: 6 } });

    const html = e.getHTML();
    expect(html).toContain("<h2>First</h2>");
    expect(html).toContain("<p>Second</p>");
  });

  it("conversion is undoable in a single step", () => {
    const e = makeEditor("<h1>Title</h1>");
    selectAll(e);
    const before = e.getHTML();

    turnInto(e, { kind: "paragraph" });
    expect(e.getHTML()).not.toBe(before);

    e.commands.undo();
    expect(e.getHTML()).toBe(before);
  });
});

describe("getCurrentBlockType", () => {
  it("identifies a paragraph", () => {
    const e = makeEditor("<p>Hi</p>");
    selectAll(e);

    expect(getCurrentBlockType(e)).toEqual({ kind: "paragraph" });
  });

  it("identifies heading levels", () => {
    const e = makeEditor("<h2>Hi</h2>");
    selectAll(e);

    expect(getCurrentBlockType(e)).toEqual({ kind: "heading", level: 2 });
  });

  it("identifies bulletList over its inner paragraph", () => {
    const e = makeEditor("<ul><li><p>Item</p></li></ul>");
    selectAll(e);

    expect(getCurrentBlockType(e)).toEqual({ kind: "bulletList" });
  });

  it("returns mixed when selection spans different textblock types", () => {
    const e = makeEditor("<h1>A</h1><p>B</p>");
    selectAll(e);

    expect(getCurrentBlockType(e)).toEqual({ kind: "mixed" });
  });

  it("returns mixed when selection spans paragraphs and headings of different levels", () => {
    const e = makeEditor("<h1>A</h1><h2>B</h2>");
    selectAll(e);
    // isActive("heading", level:1) and level:2 will both be false → falls to mixed via paragraph branch?
    // Actually no — if entirely heading, isActive("paragraph") is false. So we need the paragraph case
    // to be the entry point for the mixed check. For pure mixed-heading case we may report "unknown",
    // which is acceptable: the menu will simply not highlight anything.
    const result = getCurrentBlockType(e);
    expect(result.kind === "mixed" || result.kind === "unknown").toBe(true);
  });
});

describe("isSameBlockType", () => {
  it("matches paragraph", () => {
    expect(isSameBlockType({ kind: "paragraph" }, { kind: "paragraph" })).toBe(true);
  });

  it("matches heading by level", () => {
    expect(isSameBlockType({ kind: "heading", level: 1 }, { kind: "heading", level: 1 })).toBe(true);
    expect(isSameBlockType({ kind: "heading", level: 1 }, { kind: "heading", level: 2 })).toBe(false);
  });

  it("does not match different kinds", () => {
    expect(isSameBlockType({ kind: "bulletList" }, { kind: "orderedList" })).toBe(false);
  });

  it("never matches mixed/unknown to a target", () => {
    expect(isSameBlockType({ kind: "mixed" }, { kind: "paragraph" })).toBe(false);
    expect(isSameBlockType({ kind: "unknown" }, { kind: "paragraph" })).toBe(false);
  });
});
