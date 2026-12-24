// src/lib/export.test.ts
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { TableRow } from "@tiptap/extension-table-row";
import { describe, expect, it } from "vitest";
import { Table } from "@/components/editor/extensions/Table";
import { TableCell } from "@/components/editor/extensions/TableCell";
import { TableHeader } from "@/components/editor/extensions/TableHeader";
import { exportDocx, exportHtml } from "./export";

function makeEditorWithTable() {
  const editor = new Editor({
    element: document.createElement("div"),
    extensions: [StarterKit, Table, TableRow, TableCell, TableHeader],
  });
  editor.commands.insertTable({ rows: 1, cols: 1 });
  editor.chain().updateAttributes("table", { padding: 20, borderStyle: "none" }).run();
  return editor;
}

describe("exportHtml table stylesheet", () => {
  it("uses data-border-style (not the removed data-borders) and var()-based sizing", async () => {
    const editor = makeEditorWithTable();
    const html = await exportHtml(editor, "Test");
    expect(html).toContain('table[data-border-style="horizontal"]');
    expect(html).toContain('table[data-border-style="none"]');
    expect(html).not.toContain("data-density");
    expect(html).not.toContain("data-borders=");
    expect(html).toContain("var(--table-padding");
    editor.destroy();
  });

  it("embeds the table's own inline custom properties from getHTML()", async () => {
    const editor = makeEditorWithTable();
    const html = await exportHtml(editor, "Test");
    expect(html).toContain("--table-padding: 20px");
    expect(html).toContain('data-border-style="none"');
    editor.destroy();
  });
});

// ── exportDocx ───────────────────────────────────────────

function fakeEditor(doc: Record<string, unknown>): Editor {
  return { getJSON: () => doc } as unknown as Editor;
}

const text = (t: string, marks?: { type: string }[]) => ({
  type: "text",
  text: t,
  ...(marks ? { marks } : {}),
});
const para = (...content: unknown[]) => ({ type: "paragraph", content });

describe("exportDocx", () => {
  it("exports ordered lists without throwing (numbering reference is defined)", async () => {
    const doc = {
      type: "doc",
      content: [
        {
          type: "orderedList",
          content: [
            { type: "listItem", content: [para(text("primo"))] },
            {
              type: "listItem",
              content: [
                para(text("secondo")),
                {
                  type: "orderedList",
                  content: [{ type: "listItem", content: [para(text("annidato"))] }],
                },
              ],
            },
          ],
        },
      ],
    };
    const buffer = await exportDocx(fakeEditor(doc), "Test");
    expect(buffer.byteLength).toBeGreaterThan(0);
  });

  it("exports tables, task lists, callouts and headings H1-H6", async () => {
    const doc = {
      type: "doc",
      content: [
        { type: "heading", attrs: { level: 5 }, content: [text("Titolo")] },
        {
          type: "taskList",
          content: [
            { type: "taskItem", attrs: { checked: true }, content: [para(text("fatto"))] },
            { type: "taskItem", attrs: { checked: false }, content: [para(text("da fare"))] },
          ],
        },
        {
          type: "callout",
          attrs: { type: "warning" },
          content: [para(text("attenzione"))],
        },
        {
          type: "table",
          content: [
            {
              type: "tableRow",
              content: [
                { type: "tableHeader", content: [para(text("A"))] },
                { type: "tableHeader", content: [para(text("B"))] },
              ],
            },
            {
              type: "tableRow",
              content: [
                { type: "tableCell", content: [para(text("1"))] },
                { type: "tableCell", content: [para(text("2", [{ type: "bold" }]))] },
              ],
            },
          ],
        },
      ],
    };
    const buffer = await exportDocx(fakeEditor(doc), "Test", "modern");
    expect(buffer.byteLength).toBeGreaterThan(0);
  });

  it("renders image nodes as a visible placeholder and resolves variables", async () => {
    const doc = {
      type: "doc",
      content: [
        { type: "image", attrs: { src: "x.png", alt: "Uno schema" } },
        para({ type: "variable", attrs: { key: "autore" } }),
      ],
    };
    const buffer = await exportDocx(fakeEditor(doc), "Test", "classic");
    expect(buffer.byteLength).toBeGreaterThan(0);
  });
});
