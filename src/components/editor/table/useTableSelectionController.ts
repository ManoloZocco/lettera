import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Editor } from "@tiptap/react";
import { CellSelection, TableMap, findTable, selectedRect } from "@tiptap/pm/tables";
import type { Node as PMNode } from "@tiptap/pm/model";

import type {
  TableSelectionModel,
} from "./TableSelectionModel";
import { getRectFromCells } from "./useTableDom";

type Matrix = string[][];

function matrixToTsv(matrix: Matrix): string {
  return matrix.map((r) => r.join("\t")).join("\n");
}

function matrixToHtml(matrix: Matrix): string {
  const rows = matrix
    .map((r) => `<tr>${r.map((c) => `<td>${c.replace(/</g, "&lt;").replace(/>/g, "&gt;")}</td>`).join("")}</tr>`)
    .join("");
  return `<table><tbody>${rows}</tbody></table>`;
}

function parseHtmlTable(html: string): Matrix | null {
  try {
    const doc = new DOMParser().parseFromString(html, "text/html");
    const table = doc.querySelector("table");
    if (!table) return null;
    const rows = Array.from(table.querySelectorAll("tr")).map((tr) =>
      Array.from(tr.querySelectorAll("td,th")).map((cell) =>
        (cell.textContent ?? "").trim(),
      ),
    );
    return rows.filter((r) => r.length > 0);
  } catch {
    return null;
  }
}

function parseTsv(text: string): Matrix {
  if (!text.trim()) return [];
  // Only the line breaks at the end go: an empty row in the middle keeps the
  // ones below it in their place.
  return text
    .replace(/[\r\n]+$/, "")
    .split(/\r?\n/)
    .map((line) => line.split("\t").map((v) => v.trim()));
}

/**
 * The cell that covers a place of the table. `TableMap.positionAt` is not the
 * same: under a cell merged downwards it gives the cell after it, or the end
 * of the row.
 */
function cellAt(map: TableMap, row: number, col: number): number {
  return map.map[row * map.width + col]!;
}

function getTableContext(editor: Editor) {
  const found = findTable(editor.state.selection.$from);
  if (!found) return null;
  const map = TableMap.get(found.node);
  return { found, map };
}

type CellText = { row: number; col: number; text: string };

/**
 * Replaces the text of several cells in a single transaction, so the whole
 * change is one undo step. Positions come from the table as it was before
 * any change and are applied from the last cell to the first: each
 * replacement only moves what comes after it, so the earlier positions stay
 * valid. A merged cell covers several (row, col) slots; its first text wins.
 * A cell that already holds exactly the new paragraph is left alone: replacing
 * it would still be a step, and clearing empty cells would leave an undo step
 * that changes nothing.
 */
function setCellsText(
  editor: Editor,
  table: { table: PMNode; tableStart: number; map: TableMap },
  cells: CellText[],
) {
  const { schema } = editor.state;
  const textByPos = new Map<number, string>();
  for (const { row, col, text } of cells) {
    const pos = table.tableStart + cellAt(table.map, row, col);
    if (!textByPos.has(pos)) textByPos.set(pos, text);
  }

  const tr = editor.state.tr;
  for (const pos of [...textByPos.keys()].sort((a, b) => b - a)) {
    const cellNode = tr.doc.nodeAt(pos);
    const text = textByPos.get(pos) ?? "";
    const paragraph = schema.nodes.paragraph?.create(null, text ? schema.text(text) : undefined);
    if (!cellNode || !paragraph) continue;
    if (cellNode.childCount === 1 && cellNode.firstChild!.eq(paragraph)) continue;
    tr.replaceWith(pos + 1, pos + cellNode.nodeSize - 1, paragraph);
  }
  if (tr.docChanged) editor.view.dispatch(tr);
}

export function useTableSelectionController(editor: Editor | null, viewReady = true) {
  const [selection, setSelection] = useState<TableSelectionModel | null>(null);
  const [selectionRect, setSelectionRect] = useState<DOMRect | null>(null);
  const dragRef = useRef<{ anchorCell: number } | null>(null);

  const refreshOverlayFromDom = useCallback(() => {
    if (!editor) return;
    const dom = editor.view.dom;
    const selectedCells = Array.from(
      dom.querySelectorAll("td.selectedCell, th.selectedCell"),
    ) as HTMLTableCellElement[];
    setSelectionRect(getRectFromCells(selectedCells));
  }, [editor]);

  const readSelectedMatrix = useCallback((): Matrix | null => {
    if (!editor || !(editor.state.selection instanceof CellSelection)) return null;
    const rect = selectedRect(editor.state);
    const matrix: Matrix = [];
    // A merged cell is written once, in its first place, as spreadsheets do.
    const seen = new Set<number>();
    for (let row = rect.top; row < rect.bottom; row++) {
      const rowValues: string[] = [];
      for (let col = rect.left; col < rect.right; col++) {
        const pos = cellAt(rect.map, row, col);
        rowValues.push(seen.has(pos) ? "" : (rect.table.nodeAt(pos)?.textContent ?? ""));
        seen.add(pos);
      }
      matrix.push(rowValues);
    }
    return matrix;
  }, [editor]);

  const clearCurrentArea = useCallback(() => {
    if (!editor || !(editor.state.selection instanceof CellSelection)) return;
    const rect = selectedRect(editor.state);
    const cells: CellText[] = [];
    for (let row = rect.top; row < rect.bottom; row++) {
      for (let col = rect.left; col < rect.right; col++) {
        cells.push({ row, col, text: "" });
      }
    }
    setCellsText(editor, rect, cells);
  }, [editor]);

  const pasteMatrixInCurrentArea = useCallback(
    (matrix: Matrix) => {
      if (!editor || matrix.length === 0 || matrix[0]?.length === 0) return;
      if (!(editor.state.selection instanceof CellSelection)) return;
      const rect = selectedRect(editor.state);
      const h = matrix.length;
      const w = Math.max(...matrix.map((r) => r.length));
      const cells: CellText[] = [];
      for (let row = rect.top; row < rect.bottom; row++) {
        for (let col = rect.left; col < rect.right; col++) {
          const srcRow = (row - rect.top) % h;
          const srcCol = (col - rect.left) % w;
          cells.push({ row, col, text: matrix[srcRow]?.[srcCol] ?? "" });
        }
      }
      setCellsText(editor, rect, cells);
    },
    [editor],
  );

  const copySelection = useCallback(async () => {
    const matrix = readSelectedMatrix();
    if (!matrix) return false;
    const tsv = matrixToTsv(matrix);
    const html = matrixToHtml(matrix);
    try {
      if ("ClipboardItem" in window && navigator.clipboard.write) {
        const item = new ClipboardItem({
          "text/plain": new Blob([tsv], { type: "text/plain" }),
          "text/html": new Blob([html], { type: "text/html" }),
        });
        await navigator.clipboard.write([item]);
      } else {
        await navigator.clipboard.writeText(tsv);
      }
      return true;
    } catch {
      return false;
    }
  }, [readSelectedMatrix]);

  const cutSelection = useCallback(async () => {
    const copied = await copySelection();
    if (!copied) return false;
    clearCurrentArea();
    return true;
  }, [clearCurrentArea, copySelection]);

  const handlePasteEvent = useCallback(
    (event: ClipboardEvent) => {
      if (!editor || !(editor.state.selection instanceof CellSelection)) return false;
      const data = event.clipboardData;
      if (!data) return false;
      const html = data.getData("text/html");
      const plain = data.getData("text/plain");
      const matrix = (html && parseHtmlTable(html)) || (plain ? parseTsv(plain) : null);
      if (!matrix || matrix.length === 0) return false;
      event.preventDefault();
      pasteMatrixInCurrentArea(matrix);
      return true;
    },
    [editor, pasteMatrixInCurrentArea],
  );

  const setRowSelection = useCallback(
    (rowIndex: number) => {
      if (!editor) return;
      const ctx = getTableContext(editor);
      if (!ctx) return;
      const { found, map } = ctx;
      const width = map.width;
      if (rowIndex < 0 || rowIndex >= map.height) return;
      const anchor = found.start + cellAt(map, rowIndex, 0);
      const head = found.start + cellAt(map, rowIndex, width - 1);
      editor.commands.setCellSelection({ anchorCell: anchor, headCell: head });
      setSelection({ type: "row", rowIndex });
      refreshOverlayFromDom();
    },
    [editor, refreshOverlayFromDom],
  );

  const setColumnSelection = useCallback(
    (columnIndex: number) => {
      if (!editor) return;
      const ctx = getTableContext(editor);
      if (!ctx) return;
      const { found, map } = ctx;
      const height = map.height;
      if (columnIndex < 0 || columnIndex >= map.width) return;
      const anchor = found.start + cellAt(map, 0, columnIndex);
      const head = found.start + cellAt(map, height - 1, columnIndex);
      editor.commands.setCellSelection({ anchorCell: anchor, headCell: head });
      setSelection({ type: "column", columnIndex });
      refreshOverlayFromDom();
    },
    [editor, refreshOverlayFromDom],
  );

  useEffect(() => {
    if (!editor || !viewReady) return;

    const onSelectionUpdate = () => {
      if (editor.state.selection instanceof CellSelection) {
        const sel = editor.state.selection;
        setSelection({
          type: "area",
          anchorCellPos: sel.$anchorCell.pos,
          headCellPos: sel.$headCell.pos,
        });
      } else {
        setSelection(null);
        setSelectionRect(null);
      }
      refreshOverlayFromDom();
    };

    const dom = editor.view.dom;
    const onMouseDown = (event: MouseEvent) => {
      if (event.button !== 0) return;
      const target = event.target as HTMLElement | null;
      if (!target) return;
      const cell = target.closest("td,th") as HTMLElement | null;
      const table = target.closest("div.tableWrapper table, table.lettera-table");
      if (!cell || !table) return;
      const rect = cell.getBoundingClientRect();
      const anchorPos = editor.view.posAtCoords({
        left: rect.left + rect.width / 2,
        top: rect.top + rect.height / 2,
      })?.pos;
      if (!anchorPos) return;
      dragRef.current = { anchorCell: anchorPos };
    };

    const onMouseMove = (event: MouseEvent) => {
      if (!dragRef.current || !(event.buttons & 1)) return;
      const pos = editor.view.posAtCoords({ left: event.clientX, top: event.clientY })?.pos;
      if (!pos) return;
      editor.commands.setCellSelection({
        anchorCell: dragRef.current.anchorCell,
        headCell: pos,
      });
      setSelection({
        type: "area",
        anchorCellPos: dragRef.current.anchorCell,
        headCellPos: pos,
      });
      refreshOverlayFromDom();
    };

    const onMouseUp = () => {
      dragRef.current = null;
    };

    editor.on("selectionUpdate", onSelectionUpdate);
    dom.addEventListener("mousedown", onMouseDown);
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);

    return () => {
      editor.off("selectionUpdate", onSelectionUpdate);
      dom.removeEventListener("mousedown", onMouseDown);
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
    };
  }, [editor, viewReady, refreshOverlayFromDom]);

  return useMemo(
    () => ({
      selection,
      selectionRect,
      setRowSelection,
      setColumnSelection,
      copySelection,
      cutSelection,
      clearCurrentArea,
      handlePasteEvent,
      pasteMatrixInCurrentArea,
    }),
    [
      clearCurrentArea,
      copySelection,
      cutSelection,
      handlePasteEvent,
      pasteMatrixInCurrentArea,
      selection,
      selectionRect,
      setColumnSelection,
      setRowSelection,
    ],
  );
}
