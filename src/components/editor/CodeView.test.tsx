import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { useAppStore, type Tab } from "@/stores/app-store";
import { getCodeView, liveCodeText, setPendingReveal } from "@/lib/code-view-registry";
import { detectLineSeparator } from "@/lib/line-separator";
import { applyRestoredVersion } from "@/lib/history-store";
import { documentFileText } from "@/lib/tab-text";
import { saveOrSaveAs } from "@/lib/tauri";
import { useCursorStore } from "@/stores/cursor-store";
import i18n from "@/i18n";
import { CodeView } from "./CodeView";

vi.mock("@/lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/tauri")>()),
  saveCodeFile: vi.fn(),
  saveOrSaveAs: vi.fn(),
  getFileMtime: vi.fn().mockResolvedValue(null),
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

describe("detectLineSeparator", () => {
  it("finds the file's line break", () => {
    expect(detectLineSeparator("a\r\nb")).toBe("\r\n");
    expect(detectLineSeparator("a\nb")).toBe("\n");
    expect(detectLineSeparator("a")).toBe("\n");
  });

  it.each(["a\r\nb\r\n", "a\nb", "x", "", "a\r\nb\nc"])("round-trips %j byte for byte", (s) => {
    const state = EditorState.create({ doc: s, extensions: [EditorState.lineSeparator.of(detectLineSeparator(s))] });
    expect(state.sliceDoc()).toBe(s);
  });
});

const tab: Tab = {
  id: "code-1",
  path: "/x/app.ini",
  title: "app",
  content: "[s]\nk=1\n",
  isUnsaved: false,
  kind: "code",
  codeLanguage: "ini",
  textEncoding: { encoding: "utf-8", bom: false },
};

function storedTab(): Tab {
  return useAppStore.getState().panes[0].tabs[0]!;
}

describe("CodeView", () => {
  let root: Root;
  let container: HTMLDivElement;

  beforeEach(() => {
    vi.mocked(saveOrSaveAs).mockClear();
    useAppStore.setState(useAppStore.getInitialState());
    useAppStore.setState({ panes: [{ tabs: [tab], activeTabId: tab.id }, { tabs: [], activeTabId: null }], tabs: [tab], activeTabId: tab.id });
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
  });

  afterEach(() => {
    act(() => root.unmount());
    container.remove();
  });

  function mount() {
    act(() => root.render(<CodeView tabId={tab.id} paneIndex={0} path={tab.path} content={tab.content} language="ini" />));
    return EditorView.findFromDOM(container.querySelector(".cm-editor") as HTMLElement)!;
  }

  it("tells the status bar where the caret is as soon as it opens", () => {
    // Left there by the file that was in this pane before.
    useCursorStore.getState().setPaneCursorPosition(0, { line: 40, col: 7 });
    mount();
    expect(useCursorStore.getState().positions[0]).toEqual({ line: 1, col: 1 });
  });

  it("has the search in the language of the app", async () => {
    await i18n.changeLanguage("it");
    mount();
    act(() => getCodeView(0)!.handle.openSearch(false));
    const panel = container.querySelector(".cm-search")!;
    const words = [...panel.querySelectorAll("button, label")].map((element) => element.textContent);
    expect(words).toEqual([
      "Successivo", "Precedente", "Tutti", "Maiuscole/minuscole", "Espressione regolare", "Parola intera",
      "Sostituisci", "Sostituisci tutto", "×",
    ]);
    expect(panel.querySelector("[name=close]")!.getAttribute("aria-label")).toBe("Chiudi");
    act(() => getCodeView(0)!.handle.gotoLine());
    expect(container.querySelector(".cm-dialog")!.textContent).toContain("Vai alla riga");
  });

  it("⌘S in the code view saves through saveOrSaveAs", () => {
    mount();
    const content = container.querySelector(".cm-content") as HTMLElement;
    content.dispatchEvent(new KeyboardEvent("keydown", { key: "s", metaKey: true, bubbles: true, cancelable: true }));
    expect(saveOrSaveAs).toHaveBeenCalledTimes(1);
  });

  it("on desktop ⌘S is left to the native menu, which runs the save", () => {
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    try {
      mount();
      const content = container.querySelector(".cm-content") as HTMLElement;
      const event = new KeyboardEvent("keydown", { key: "s", metaKey: true, bubbles: true, cancelable: true });
      content.dispatchEvent(event);
      expect(saveOrSaveAs).not.toHaveBeenCalled();
      expect(event.defaultPrevented).toBe(false);
    } finally {
      delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    }
  });

  it("on desktop a remapped save combo is handled here, since the menu only knows ⌘S", () => {
    (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    useAppStore.setState({ keybindings: { "file.save": "Mod+Shift+K" } });
    try {
      mount();
      const content = container.querySelector(".cm-content") as HTMLElement;
      const event = new KeyboardEvent("keydown", { key: "K", code: "KeyK", metaKey: true, shiftKey: true, bubbles: true, cancelable: true });
      content.dispatchEvent(event);
      expect(saveOrSaveAs).toHaveBeenCalledTimes(1);
      expect(event.defaultPrevented).toBe(true);
    } finally {
      delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    }
  });

  it("opens read-only while an update is being installed, and can be written in again", () => {
    useAppStore.setState({ isUpdating: true });
    const view = mount();
    expect([view.state.readOnly, view.contentDOM.getAttribute("contenteditable")]).toEqual([true, "false"]);
    act(() => getCodeView(0)!.handle.setReadOnly(false));
    expect([view.state.readOnly, view.contentDOM.getAttribute("contenteditable")]).toEqual([false, "true"]);
  });

  it("opens the search when it is asked for, and not for a request made before the view was there", () => {
    useAppStore.getState().requestFind(false);
    useAppStore.getState().requestGoToLine();
    mount();
    expect(container.querySelector(".cm-panel")).toBeNull();
    act(() => useAppStore.getState().requestFind(true));
    expect(container.querySelector(".cm-search")).not.toBeNull();
    act(() => useAppStore.getState().requestGoToLine());
    expect(container.querySelector(".cm-gotoLine, .cm-dialog")).not.toBeNull();
  });

  it("renders the text with line numbers and no spellcheck", () => {
    mount();
    expect(container.querySelector(".cm-lineNumbers")).not.toBeNull();
    expect(container.textContent).toContain("k=1");
    const content = container.querySelector(".cm-content")!;
    expect(content.getAttribute("spellcheck")).toBe("false");
    expect(content.getAttribute("contenteditable")).toBe("true");
  });

  it("typing marks the tab unsaved and exposes the live text", () => {
    const view = mount();
    act(() => view.dispatch({ changes: { from: 0, insert: "x" } }));
    expect(storedTab().isUnsaved).toBe(true);
    expect(liveCodeText(tab.id)).toBe("x[s]\nk=1\n");
  });

  it("unmount flushes the text to the store", () => {
    const view = mount();
    act(() => view.dispatch({ changes: { from: 0, insert: "x" } }));
    act(() => root.unmount());
    expect(storedTab().content).toBe("x[s]\nk=1\n");
    expect(storedTab().isUnsaved).toBe(true);
    root = createRoot(container);
  });

  it("a reload from disk replaces the text without marking the tab edited", () => {
    const view = mount();
    act(() => useAppStore.setState((s) => ({
      panes: [{ ...s.panes[0], tabs: [{ ...storedTab(), content: "[s]\nk=2\n", diskVersion: 1, isUnsaved: false }] }, s.panes[1]],
    })));
    expect(view.state.doc.toString()).toBe("[s]\nk=2\n");
    expect(storedTab().isUnsaved).toBe(false);
  });

  it("a save that lands after more typing leaves the tab edited", () => {
    const view = mount();
    act(() => view.dispatch({ changes: { from: 0, insert: "x" } }));
    act(() => view.dispatch({ changes: { from: 0, insert: "y" } }));
    // The save wrote "x…" while the view already holds "yx…".
    act(() => useAppStore.setState((s) => ({
      panes: [{ ...s.panes[0], tabs: [{ ...storedTab(), content: "x[s]\nk=1\n", isUnsaved: false }] }, s.panes[1]],
    })));
    expect(storedTab().isUnsaved).toBe(true);
    expect(view.state.doc.toString()).toBe("yx[s]\nk=1\n");
  });

  it("keeps CRLF line breaks", () => {
    act(() => root.render(<CodeView tabId={tab.id} paneIndex={0} path={tab.path} content={"a\r\nb\r\n"} language="plain" />));
    const view = EditorView.findFromDOM(container.querySelector(".cm-editor") as HTMLElement)!;
    act(() => view.dispatch({ changes: { from: view.state.doc.line(2).to, insert: "c" } }));
    expect(liveCodeText(tab.id)).toBe("a\r\nbc\r\n");
  });

  it("store updates that do not touch the tab never copy the document", () => {
    mount();
    // Copying a 50 MB file on every unrelated store update made typing lag in big files.
    const slices = vi.spyOn(EditorState.prototype, "sliceDoc");
    act(() => {
      for (let i = 1; i <= 50; i++) {
        useAppStore.getState().setSplitRatio(0.2 + i / 100);
      }
    });
    expect(slices).not.toHaveBeenCalled();
    slices.mockRestore();
  });

  it("typing copies the document only when the tab first turns unsaved", () => {
    const view = mount();
    const slices = vi.spyOn(EditorState.prototype, "sliceDoc");
    act(() => {
      for (let i = 0; i < 20; i++) view.dispatch({ changes: { from: 0, insert: "x" } });
    });
    expect(slices.mock.calls.length).toBeLessThanOrEqual(1);
    expect(storedTab().isUnsaved).toBe(true);
    slices.mockRestore();
  });

  it("restoring a version puts the raw text back and leaves the tab unsaved", async () => {
    const view = mount();
    // A code file is text: a version of it must not go through Markdown,
    // whose converter would read "---" as frontmatter and "#" as a heading.
    await act(async () => {
      await applyRestoredVersion(tab.path, "---\n# commento\nk=9\n");
    });
    expect(view.state.doc.toString()).toBe("---\n# commento\nk=9\n");
    expect(storedTab().isUnsaved).toBe(true);
    expect(storedTab().frontmatter).toBeUndefined();
  });

  it("can be made read-only and editable again", () => {
    const view = mount();
    const handle = getCodeView(0)!.handle;
    act(() => handle.setReadOnly(true));
    expect(view.state.readOnly).toBe(true);
    expect(container.querySelector(".cm-content")!.getAttribute("contenteditable")).toBe("false");
    act(() => handle.setReadOnly(false));
    expect(view.state.readOnly).toBe(false);
    expect(container.querySelector(".cm-content")!.getAttribute("contenteditable")).toBe("true");
  });

  it("the document is read for versions as raw text", () => {
    const view = mount();
    act(() => view.dispatch({ changes: { from: 0, insert: "# " } }));
    expect(documentFileText(storedTab())).toBe("# [s]\nk=1\n");
  });

  it("puts the cursor on a pending reveal line", () => {
    setPendingReveal(tab.path, 2);
    const view = mount();
    expect(view.state.doc.lineAt(view.state.selection.main.head).number).toBe(2);
  });

  // A file opened from the Finder: what the user types goes into it, as in
  // the Markdown editor, without a click first.
  it("takes the caret at the start of the file when it opens", () => {
    const view = mount();
    expect(document.activeElement).toBe(container.querySelector(".cm-content"));
    expect(view.state.selection.main.head).toBe(0);
  });

  it("leaves the caret where it is when its pane is not the active one", () => {
    useAppStore.setState({ activePaneIndex: 1 });
    mount();
    expect(document.activeElement).not.toBe(container.querySelector(".cm-content"));
  });

  it("does not take the caret from a field the user is typing in", () => {
    const field = document.createElement("input");
    document.body.appendChild(field);
    field.focus();
    try {
      mount();
      expect(document.activeElement).toBe(field);
    } finally {
      field.remove();
    }
  });
});
