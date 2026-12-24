import { act, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { TableRow } from "@tiptap/extension-table-row";
import { TableMap } from "@tiptap/pm/tables";
import { undoDepth } from "@tiptap/pm/history";
import type { Node as PMNode } from "@tiptap/pm/model";
import type { Content } from "@tiptap/core";
import { Table } from "@/components/editor/extensions/Table";
import { TableCell } from "@/components/editor/extensions/TableCell";
import { TableHeader } from "@/components/editor/extensions/TableHeader";
import { useTableSelectionController } from "./useTableSelectionController";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

type Controller = ReturnType<typeof useTableSelectionController>;

const THREE_BY_THREE =
  "<table><tbody>" +
  "<tr><th><p>H1</p></th><th><p>H2</p></th><th><p>H3</p></th></tr>" +
  "<tr><td><p>alfa lunga</p></td><td><p>beta</p></td><td><p>gamma</p></td></tr>" +
  "<tr><td><p>x</p></td><td><p>y</p></td><td><p>z</p></td></tr>" +
  "</tbody></table>";

let root: Root | null = null;
let container: HTMLDivElement | null = null;
let editor: Editor | null = null;

/** Hands the hook's latest value to the test after every render. */
function Probe({ editor, onValue }: { editor: Editor; onValue: (value: Controller) => void }) {
  const controller = useTableSelectionController(editor as never, true);
  useEffect(() => {
    onValue(controller);
  });
  return null;
}

afterEach(() => {
  act(() => root?.unmount());
  container?.remove();
  editor?.destroy();
  root = null;
  container = null;
  editor = null;
});

async function mount(content: Content): Promise<{ editor: Editor; controller: () => Controller }> {
  editor = new Editor({
    extensions: [StarterKit, Table, TableRow, TableCell, TableHeader],
    content,
  });
  let controller: Controller | null = null;
  const ed = editor;
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () =>
    root!.render(<Probe editor={ed} onValue={(value) => (controller = value)} />),
  );
  // Put the cursor inside the table, in the first cell.
  editor.commands.setTextSelection(4);
  return { editor, controller: () => controller! };
}

function findTable(doc: PMNode): { node: PMNode; start: number } {
  let found: { node: PMNode; start: number } | null = null;
  doc.descendants((node, pos) => {
    if (found) return false;
    if (node.type.name === "table") {
      found = { node, start: pos + 1 };
      return false;
    }
    return true;
  });
  if (!found) throw new Error("no table in document");
  return found;
}

/** Text of every cell, row by row, as the user sees it. */
function cellTexts(ed: Editor): string[][] {
  const { node } = findTable(ed.state.doc);
  const rows: string[][] = [];
  node.forEach((row) => {
    const cells: string[] = [];
    row.forEach((cell) => cells.push(cell.textContent));
    rows.push(cells);
  });
  return rows;
}

describe("table area actions", () => {
  it("svuotare una riga lascia vuote tutte le sue celle", async () => {
    const { editor: ed, controller } = await mount(THREE_BY_THREE);
    await act(async () => {
      controller().setRowSelection(1);
      controller().clearCurrentArea();
    });
    expect(cellTexts(ed)).toEqual([
      ["H1", "H2", "H3"],
      ["", "", ""],
      ["x", "y", "z"],
    ]);
  });

  it("incollare una riga mette ogni valore nella sua cella", async () => {
    const { editor: ed, controller } = await mount(THREE_BY_THREE);
    await act(async () => {
      controller().setRowSelection(2);
      controller().pasteMatrixInCurrentArea([["uno uno uno", "due", "tre"]]);
    });
    expect(cellTexts(ed)).toEqual([
      ["H1", "H2", "H3"],
      ["alfa lunga", "beta", "gamma"],
      ["uno uno uno", "due", "tre"],
    ]);
  });

  it("un'area con una cella unita viene scritta una volta sola", async () => {
    const { editor: ed, controller } = await mount(
      "<table><tbody>" +
        '<tr><td colspan="2"><p>unita</p></td></tr>' +
        "<tr><td><p>c</p></td><td><p>d</p></td></tr>" +
        "</tbody></table>",
    );
    const { node, start } = findTable(ed.state.doc);
    const map = TableMap.get(node);
    await act(async () => {
      ed.commands.setCellSelection({
        anchorCell: start + map.positionAt(0, 0, node),
        headCell: start + map.positionAt(1, 1, node),
      });
    });
    await act(async () => {
      controller().pasteMatrixInCurrentArea([
        ["A", "B"],
        ["C", "D"],
      ]);
    });
    expect(cellTexts(ed)).toEqual([["A"], ["C", "D"]]);
  });

  it("svuotare una riga già vuota non aggiunge passi all'annullamento", async () => {
    const { editor: ed, controller } = await mount(
      "<table><tbody>" +
        "<tr><th><p>H1</p></th><th><p>H2</p></th></tr>" +
        "<tr><td><p></p></td><td><p></p></td></tr>" +
        "</tbody></table>",
    );
    // Measured after the selection: the first transaction also lets the
    // trailing-node plugin add a paragraph after the table, an undo step of its own.
    await act(async () => controller().setRowSelection(1));
    const before = undoDepth(ed.state);
    await act(async () => controller().clearCurrentArea());
    expect(undoDepth(ed.state)).toBe(before);
  });

  it("svuotare una cella senza testo ma con un a capo la svuota davvero", async () => {
    const { editor: ed, controller } = await mount({
      type: "doc",
      content: [
        {
          type: "table",
          content: [
            {
              type: "tableRow",
              content: [
                { type: "tableCell", content: [{ type: "paragraph", content: [{ type: "hardBreak" }] }] },
                { type: "tableCell", content: [{ type: "paragraph" }] },
              ],
            },
          ],
        },
      ],
    });
    await act(async () => controller().setRowSelection(0));
    const before = undoDepth(ed.state);
    await act(async () => controller().clearCurrentArea());
    const cell = findTable(ed.state.doc).node.firstChild!.firstChild!;
    expect(cell.childCount).toBe(1);
    expect(cell.firstChild!.type.name).toBe("paragraph");
    expect(cell.firstChild!.childCount).toBe(0);
    expect(undoDepth(ed.state)).toBe(before + 1);
  });

  it("svuotare una cella con più paragrafi la svuota tutta, anche se il primo è vuoto", async () => {
    const { editor: ed, controller } = await mount({
      type: "doc",
      content: [
        {
          type: "table",
          content: [
            {
              type: "tableRow",
              content: [
                {
                  type: "tableCell",
                  content: [{ type: "paragraph" }, { type: "paragraph", content: [{ type: "text", text: "testo" }] }],
                },
                { type: "tableCell", content: [{ type: "paragraph", content: [{ type: "text", text: "b" }] }] },
              ],
            },
          ],
        },
      ],
    });
    await act(async () => controller().setRowSelection(0));
    await act(async () => controller().clearCurrentArea());
    expect(cellTexts(ed)).toEqual([["", ""]]);
  });

  it("svuotare l'area è un solo passo di annullamento", async () => {
    const { editor: ed, controller } = await mount(THREE_BY_THREE);
    await act(async () => {
      controller().setRowSelection(1);
      controller().clearCurrentArea();
    });
    await act(async () => {
      ed.commands.undo();
    });
    expect(cellTexts(ed)).toEqual([
      ["H1", "H2", "H3"],
      ["alfa lunga", "beta", "gamma"],
      ["x", "y", "z"],
    ]);
  });

  /** Prima colonna: "unita" su due righe. */
  const MERGED_DOWN =
    "<table><tbody>" +
    '<tr><td rowspan="2"><p>unita</p></td><td><p>b</p></td><td><p>c</p></td></tr>' +
    "<tr><td><p>e</p></td><td><p>f</p></td></tr>" +
    "</tbody></table>";

  function selectAll(ed: Editor) {
    const { node, start } = findTable(ed.state.doc);
    const { map } = TableMap.get(node);
    ed.commands.setCellSelection({ anchorCell: start + map[0]!, headCell: start + map[map.length - 1]! });
  }

  it("con una cella unita in verticale ogni valore incollato va nella sua cella", async () => {
    const { editor: ed, controller } = await mount(MERGED_DOWN);
    await act(async () => selectAll(ed));
    await act(async () => {
      controller().pasteMatrixInCurrentArea([
        ["A", "B", "C"],
        ["D", "E", "F"],
      ]);
    });
    expect(cellTexts(ed)).toEqual([["A", "B", "C"], ["E", "F"]]);
  });

  it("copiando, il testo di una cella unita compare una volta sola", async () => {
    const { editor: ed, controller } = await mount(MERGED_DOWN);
    const writeText = vi.fn(async () => {});
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    await act(async () => selectAll(ed));
    await act(async () => {
      await controller().copySelection();
    });
    vi.unstubAllGlobals();
    expect(writeText).toHaveBeenCalledWith("unita\tb\tc\n\te\tf");
  });

  it("si seleziona anche una riga che finisce in una cella unita dall'alto", async () => {
    const { editor: ed, controller } = await mount(
      "<table><tbody>" +
        '<tr><td><p>a</p></td><td rowspan="2"><p>unita</p></td></tr>' +
        "<tr><td><p>c</p></td></tr>" +
        "</tbody></table>",
    );
    await act(async () => controller().setRowSelection(1));
    expect(ed.state.selection.toJSON().type).toBe("cell");
  });

  it("incollando testo, una riga vuota in mezzo resta al suo posto", async () => {
    const { editor: ed, controller } = await mount(THREE_BY_THREE);
    await act(async () => controller().setColumnSelection(0));
    const event = {
      clipboardData: { getData: (type: string) => (type === "text/plain" ? "1\n\n3\n" : "") },
      preventDefault: () => {},
    } as unknown as ClipboardEvent;
    await act(async () => {
      controller().handlePasteEvent(event);
    });
    expect(cellTexts(ed).map((row) => row[0])).toEqual(["1", "", "3"]);
  });
});
