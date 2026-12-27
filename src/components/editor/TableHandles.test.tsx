// src/components/editor/TableHandles.test.tsx
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { TableRow } from "@tiptap/extension-table-row";
import { describe, expect, it, afterEach, vi } from "vitest";
import { useAppStore } from "@/stores/app-store";
import { Table } from "./extensions/Table";
import { TableCell } from "./extensions/TableCell";
import { TableHeader } from "./extensions/TableHeader";
import { TableHandles } from "./TableHandles";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string) => key }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));

describe("TableHandles table settings entry point", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;
  let editor: Editor | null = null;
  const originalElementFromPoint = document.elementFromPoint;

  afterEach(() => {
    if (root) {
      act(() => {
        root?.unmount();
      });
    }
    container?.remove();
    editor?.destroy();
    document.elementFromPoint = originalElementFromPoint;
    root = null;
    container = null;
    editor = null;
    useAppStore.setState({ sidebarOpen: false, sidebarActiveTab: "files" });
  });

  // Mounts TableHandles with a real table under the cursor. The floating
  // "..." menu only becomes visible once TableHandles resolves a table
  // element from `document.elementFromPoint` (jsdom's real implementation
  // always returns null, so it must be stubbed), and the table must use the
  // same `resizable` + `lettera-table` class config as TipTapEditor.tsx —
  // without it there's no `.tableWrapper` in the DOM and the selector
  // TableHandles queries for never matches, silently rendering nothing.
  function mountWithTable() {
    const el = document.createElement("div");
    document.body.appendChild(el);
    editor = new Editor({
      element: el,
      extensions: [
        StarterKit,
        Table.configure({ resizable: true, HTMLAttributes: { class: "lettera-table" } }),
        TableRow,
        TableCell,
        TableHeader,
      ],
    });
    editor.commands.insertTable({ rows: 1, cols: 1, withHeaderRow: false });

    const cell = editor.view.dom.querySelector("td");
    document.elementFromPoint = () => cell as Element;

    const tableController = {
      setRowSelection: () => {},
      setColumnSelection: () => {},
      clearCurrentArea: () => {},
      pasteMatrixInCurrentArea: () => {},
    };

    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(<TableHandles editor={editor!} tableController={tableController} />);
    });
  }

  function openActionsMenu() {
    const trigger = Array.from(container?.querySelectorAll("button") ?? []).find(
      (b) => b.getAttribute("aria-label") === "table.actions",
    ) as HTMLButtonElement;
    expect(trigger).toBeTruthy();
    act(() => {
      trigger.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true }));
      trigger.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
      trigger.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    });
  }

  it("acts on the table under the pointer when the cursor is elsewhere", () => {
    mountWithTable();
    const rows = () => editor!.view.dom.querySelectorAll("tr").length;
    act(() => {
      editor!.commands.setContent(
        "<p>prima</p><table><tr><th>a</th></tr><tr><td>b</td></tr></table><p>dopo</p>",
      );
      editor!.commands.setTextSelection(2);
    });
    const cell = editor!.view.dom.querySelector("td")!;
    act(() => {
      cell.dispatchEvent(new MouseEvent("mousemove", { bubbles: true }));
    });
    const addRow = Array.from(container!.querySelectorAll("button")).find(
      (b) => b.getAttribute("aria-label") === "table.addRow",
    )!;
    act(() => addRow.click());
    expect(rows()).toBe(3);

    act(() => {
      editor!.commands.setTextSelection(2);
    });
    openActionsMenu();
    const remove = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
      (item) => item.textContent === "table.deleteRow",
    )!;
    expect(remove.hasAttribute("data-disabled")).toBe(false);
    act(() => remove.click());
    expect(rows()).toBe(2);
    expect(editor!.getText()).not.toContain("b");
  });

  it("replaces the density/borders appearance submenu with a single settings entry", () => {
    mountWithTable();
    openActionsMenu();

    expect(document.body.textContent).not.toContain("table.appearance");
    expect(document.body.textContent).not.toContain("table.density");
    expect(document.body.textContent).not.toContain("table.borders");
    expect(document.body.textContent).toContain("table.tableSettings");
  });

  it("opens the sidebar on the tableSettings tab when the entry is selected", () => {
    mountWithTable();
    openActionsMenu();

    const entry = Array.from(document.body.querySelectorAll('[role="menuitem"]')).find(
      (el) => el.textContent === "table.tableSettings",
    ) as HTMLElement;
    expect(entry).toBeTruthy();
    act(() => {
      entry.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, cancelable: true }));
      entry.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
    });

    expect(useAppStore.getState().sidebarOpen).toBe(true);
    expect(useAppStore.getState().sidebarActiveTab).toBe("tableSettings");
  });
});
