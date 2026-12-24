import { afterEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { TableRow } from "@tiptap/extension-table-row";
import { TableMap } from "@tiptap/pm/tables";
import { Table } from "@/components/editor/extensions/Table";
import { TableCell } from "@/components/editor/extensions/TableCell";
import { TableHeader } from "@/components/editor/extensions/TableHeader";
import { setShownTabId } from "@/lib/shown-tab";
import { useAppStore } from "@/stores/app-store";
import { editorWith } from "@/test/editor-with";
import { duplicateSelection, insertPlainText, pastePlainText } from "./format-actions";

const readClipboardText = vi.hoisted(() => vi.fn());
vi.mock("@/lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/tauri")>()),
  readClipboardText,
}));

let editor: Editor | null = null;

afterEach(() => {
  editor?.destroy();
  editor = null;
});

function make(html: string): Editor {
  editor = new Editor({ extensions: [StarterKit], content: html });
  return editor;
}

/** Each top-level block as [type, text, bold?] so the shape is visible at a glance. */
function blocks(ed: Editor): Array<[string, string, boolean]> {
  const out: Array<[string, string, boolean]> = [];
  ed.state.doc.forEach((node) => {
    let bold = false;
    node.descendants((child) => {
      if (child.marks.some((m) => m.type.name === "bold")) bold = true;
    });
    out.push([node.type.name, node.textContent, bold]);
  });
  return out;
}

describe("insertPlainText", () => {
  it("il testo con tag HTML arriva come testo", () => {
    const ed = make("<p></p>");
    insertPlainText(ed, "<b>uno</b> <h1>due</h1>");
    expect(blocks(ed)).toEqual([["paragraph", "<b>uno</b> <h1>due</h1>", false]]);
  });

  it("ogni riga diventa un paragrafo, come in un normale incolla di testo", () => {
    const ed = make("<p></p>");
    insertPlainText(ed, "uno\r\ndue\n\ntre");
    expect(blocks(ed)).toEqual([
      ["paragraph", "uno", false],
      ["paragraph", "due", false],
      ["paragraph", "tre", false],
    ]);
  });

  it("in un blocco di codice il testo resta nel blocco, con i suoi a capo", () => {
    const ed = make("<pre><code>let a;</code></pre>");
    ed.commands.setTextSelection(7);
    insertPlainText(ed, "\nlet b;\r\nlet c;");
    const [first, ...rest] = blocks(ed);
    expect(first).toEqual(["codeBlock", "let a;\nlet b;\nlet c;", false]);
    // StarterKit keeps an empty paragraph after a trailing code block.
    expect(rest.every(([type, text]) => type === "paragraph" && text === "")).toBe(true);
  });

  it("una riga sola entra nel paragrafo dove si trova il cursore", () => {
    const ed = make("<p>ab</p>");
    ed.commands.setTextSelection(2);
    insertPlainText(ed, "XY");
    expect(blocks(ed)).toEqual([["paragraph", "aXYb", false]]);
  });

  it("il testo prende il formato di quello dove si incolla", () => {
    const ed = make("<p><strong>ab</strong></p>");
    ed.commands.setTextSelection(2);
    insertPlainText(ed, "XY");
    expect(ed.getHTML()).toBe("<p><strong>aXYb</strong></p>");
  });
});

describe("duplicateSelection", () => {
  it("duplicare conserva la formattazione e i paragrafi", () => {
    const ed = make("<p><strong>uno</strong></p><p>due</p>");
    ed.commands.selectAll();
    duplicateSelection(ed);
    expect(blocks(ed)).toEqual([
      ["paragraph", "uno", true],
      ["paragraph", "due", false],
      ["paragraph", "uno", true],
      ["paragraph", "due", false],
    ]);
  });

  it("una selezione di celle non cambia la forma della tabella", () => {
    editor = new Editor({
      extensions: [StarterKit, Table, TableRow, TableCell, TableHeader],
      content: "<table><tbody><tr><td><p>a</p></td><td><p>b</p></td></tr><tr><td><p>c</p></td><td><p>d</p></td></tr></tbody></table>",
    });
    const ed = editor;
    let tableStart = 0;
    ed.state.doc.descendants((node, pos) => {
      if (node.type.name === "table") tableStart = pos + 1;
    });
    const table = ed.state.doc.nodeAt(tableStart - 1)!;
    const map = TableMap.get(table);
    ed.commands.setCellSelection({
      anchorCell: tableStart + map.positionAt(0, 0, table),
      headCell: tableStart + map.positionAt(0, 0, table),
    });
    const before = ed.getHTML();
    duplicateSelection(ed);
    expect(ed.getHTML()).toBe(before);
  });

  it("dentro un paragrafo la copia segue la selezione", () => {
    const ed = make("<p>xaby</p>");
    ed.commands.setTextSelection({ from: 2, to: 4 });
    duplicateSelection(ed);
    expect(blocks(ed)).toEqual([["paragraph", "xababy", false]]);
  });
});

describe("pastePlainText", () => {
  // Reading the clipboard takes a moment: the text must not land in the document the user went to.
  it("pastes in the document it was asked in, and in no other", async () => {
    let read!: (text: string) => void;
    readClipboardText.mockImplementation(() => new Promise((r) => (read = r)));
    const ed = editorWith("<p></p>");
    const tabs = ["a", "b"].map((id) => ({ id, path: `/doc/${id}.md`, title: id, content: "", isUnsaved: false }));
    const show = (id: string) => {
      setShownTabId(ed, id);
      useAppStore.setState({ panes: [{ tabs, activeTabId: id }, { tabs: [], activeTabId: null }] });
    };
    show("a");
    const first = pastePlainText(ed);
    read("uno");
    await first;
    expect(ed.getText()).toBe("uno");

    const second = pastePlainText(ed);
    show("b");
    read("due");
    await second;
    expect(ed.getText()).toBe("uno");
    ed.destroy();
  });
});
