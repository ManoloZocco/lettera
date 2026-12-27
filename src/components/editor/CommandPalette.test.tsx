import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { CommandPalette } from "./CommandPalette";
import { useAppStore, type Tab } from "@/stores/app-store";
import { registerCodeView, takePendingReveal } from "@/lib/code-view-registry";
import { printCurrentDocument } from "@/lib/print";

vi.mock("@/lib/print", () => ({ printCurrentDocument: vi.fn() }));

vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, opts?: unknown) =>
      opts && typeof opts === "object" && "count" in opts ? `${key}:${(opts as { count: number }).count}` : key,
  }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));

beforeAll(() => {
  // jsdom has no scrollIntoView, which the palette uses to follow the selection.
  Element.prototype.scrollIntoView ??= () => {};
});

describe("CommandPalette semantics", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;

  afterEach(() => {
    act(() => root?.unmount());
    container?.remove();
    root = null;
    container = null;
  });

  function render(onClose = vi.fn()) {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(<CommandPalette visible onClose={onClose} editor={null} />);
    });
    return onClose;
  }

  const input = () => document.querySelector<HTMLInputElement>('input[role="combobox"]')!;
  const key = (el: Element, k: string) =>
    act(() => {
      el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true }));
    });

  it("is a modal dialog around a combobox that controls a listbox of options", () => {
    render();
    const dialog = document.querySelector('[role="dialog"]')!;
    expect(dialog.getAttribute("aria-modal")).toBe("true");
    const listbox = document.querySelector('[role="listbox"]')!;
    expect(input().getAttribute("aria-controls")).toBe(listbox.id);
    expect(input().getAttribute("aria-expanded")).toBe("true");
    expect(listbox.querySelectorAll('[role="option"]').length).toBeGreaterThan(0);
  });

  it("tells the screen reader which option the arrow keys selected", () => {
    render();
    const options = () => Array.from(document.querySelectorAll('[role="option"]'));
    const first = options()[0]!;
    expect(first.getAttribute("aria-selected")).toBe("true");
    expect(input().getAttribute("aria-activedescendant")).toBe(first.id);

    key(input(), "ArrowDown");
    const second = options()[1]!;
    expect(second.getAttribute("aria-selected")).toBe("true");
    expect(first.getAttribute("aria-selected")).toBe("false");
    expect(input().getAttribute("aria-activedescendant")).toBe(second.id);
  });

  it("announces the number of results", () => {
    render();
    const count = options();
    expect(document.querySelector('[role="dialog"] [role="status"]')?.textContent).toBe(
      `command.resultsCount:${count}`,
    );

    function options() {
      return document.querySelectorAll('[role="option"]').length;
    }
  });

  it("lists first the commands that contain the text as typed", () => {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(<CommandPalette visible onClose={vi.fn()} editor={{} as never} />);
    });
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input(), "sinon");
      input().dispatchEvent(new Event("input", { bubbles: true }));
    });
    const first = document.querySelector('[role="option"]')!;
    expect(first.textContent).toContain("command.thesaurus");
  });

  it("closes on Escape", () => {
    const onClose = render();
    key(input(), "Escape");
    expect(onClose).toHaveBeenCalled();
  });

  it("plays and pauses the ambient sounds", () => {
    const onClose = render();
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input(), "ambient.togglePlayback");
      input().dispatchEvent(new Event("input", { bubbles: true }));
    });
    const before = useAppStore.getState().settings.ambientPlaying;
    key(input(), "Enter");
    expect(useAppStore.getState().settings.ambientPlaying).toBe(!before);
    expect(onClose).toHaveBeenCalled();
  });

  it("exports to PDF through the print dialog of the app window", () => {
    const editor = {} as never;
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(<CommandPalette visible onClose={vi.fn()} editor={editor} />);
    });
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input(), "command.exportPDF");
      input().dispatchEvent(new Event("input", { bubbles: true }));
    });
    key(input(), "Enter");
    expect(printCurrentDocument).toHaveBeenCalledWith(editor);
  });
});

describe("CommandPalette go to line", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;
  let editor: Editor | null = null;

  afterEach(() => {
    act(() => root?.unmount());
    container?.remove();
    editor?.destroy();
    root = null;
    container = null;
    editor = null;
  });

  const input = () => document.querySelector<HTMLInputElement>('input[role="combobox"]')!;

  function openWith(query: string) {
    editor = new Editor({ extensions: [StarterKit], content: "<p>uno</p><p>due</p><p>tre</p>" });
    editor.commands.setTextSelection(1);
    const onClose = vi.fn();
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(<CommandPalette visible onClose={onClose} editor={editor as never} initialQuery=":" />);
    });
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input(), query);
      input().dispatchEvent(new Event("input", { bubbles: true }));
    });
    return { ed: editor, onClose };
  }

  const pressEnter = () =>
    act(() => {
      input().dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    });

  it("«:3» e Invio portano il cursore alla terza riga e chiudono la palette", () => {
    const { ed, onClose } = openWith(":3");
    pressEnter();
    expect(ed.state.selection.from).toBe(11);
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("«:abc» e Invio non spostano il cursore", () => {
    const { ed, onClose } = openWith(":abc");
    expect(() => pressEnter()).not.toThrow();
    expect(ed.state.selection.from).toBe(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  const code: Tab = {
    id: "code-1",
    path: "/x/a.py",
    title: "a",
    content: "uno\ndue\ntre\n",
    isUnsaved: false,
    kind: "code",
    codeLanguage: "python",
    textEncoding: { encoding: "utf-8", bom: false },
  };

  /** Opens the palette on `query` with the code tab active: the store has no TipTap editor then. */
  function openOnCodeTab(query: string) {
    const s = useAppStore.getState();
    useAppStore.setState({
      panes: [{ tabs: [code], activeTabId: code.id }, s.panes[1]],
      tabs: [code],
      activeTabId: code.id,
      activePaneIndex: 0,
      editor: null,
    });
    const onClose = vi.fn();
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(<CommandPalette visible onClose={onClose} editor={null} initialQuery=":" />);
    });
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input(), query);
      input().dispatchEvent(new Event("input", { bubbles: true }));
    });
    return onClose;
  }

  let unregister: (() => void) | null = null;

  afterEach(() => {
    unregister?.();
    unregister = null;
    takePendingReveal(code.path);
    useAppStore.setState(useAppStore.getInitialState());
  });

  /** Registers a code view in pane 0 for `tabId`; returns its revealLine spy. */
  function mountCodeView(tabId: string) {
    const revealLine = vi.fn();
    unregister = registerCodeView(0, tabId, {
      getText: () => code.content,
      undo: vi.fn(),
      redo: vi.fn(),
      openSearch: vi.fn(),
      gotoLine: vi.fn(),
      revealLine,
      replaceText: vi.fn(),
      setReadOnly: vi.fn(),
    });
    return revealLine;
  }

  it("con una scheda codice attiva «:3» e Invio portano la vista codice alla riga 3", () => {
    const revealLine = mountCodeView(code.id);
    const onClose = openOnCodeTab(":3");

    pressEnter();

    expect(revealLine).toHaveBeenCalledExactlyOnceWith(3);
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("con una scheda codice attiva ci sono Vai alla riga, Trova e Sostituisci, e arrivano alla sua vista", () => {
    for (const [name, asked] of [
      ["command.goToLine", () => useAppStore.getState().goToLineRequest],
      ["command.findReplace", () => useAppStore.getState().findRequest?.showReplace === true],
      ["command.find", () => useAppStore.getState().findRequest?.showReplace === false],
    ] as const) {
      openOnCodeTab(name);
      const option = document.querySelector('[role="option"]');
      expect(option?.textContent).toContain(name);
      pressEnter();
      expect(asked()).toBeTruthy();
      act(() => root?.unmount());
      container?.remove();
    }
  });

  it("con una scheda codice attiva i comandi del testo formattato restano fuori", () => {
    openOnCodeTab("toolbar.bold");
    expect(document.querySelector('[role="option"]')).toBeNull();
  });

  it("se la vista codice non è ancora montata, la riga la aspetta", () => {
    // The code view is loaded lazily: it may not be registered yet.
    const onClose = openOnCodeTab(":3");

    pressEnter();

    expect(takePendingReveal(code.path)).toBe(3);
    expect(onClose).toHaveBeenCalledOnce();
  });

  it("se la vista montata mostra ancora un'altra scheda, la riga aspetta quella giusta", () => {
    const otherView = mountCodeView("scheda-precedente");
    const onClose = openOnCodeTab(":3");

    pressEnter();

    expect(otherView).not.toHaveBeenCalled();
    expect(takePendingReveal(code.path)).toBe(3);
    expect(onClose).toHaveBeenCalledOnce();
  });
});

describe("CommandPalette Markdown preview", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;

  afterEach(() => {
    act(() => root?.unmount());
    container?.remove();
    root = null;
    container = null;
    useAppStore.setState(useAppStore.getInitialState());
  });

  function renderWithQuery(query: string) {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(<CommandPalette visible onClose={vi.fn()} editor={null} />);
    });
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(
        document.querySelector<HTMLInputElement>('input[role="combobox"]'),
        query,
      );
      document.querySelector<HTMLInputElement>('input[role="combobox"]')!.dispatchEvent(new Event("input", { bubbles: true }));
    });
    return container.textContent ?? "";
  }

  it("lists the Markdown preview command for a Markdown tab, without an editor", () => {
    const md: Tab = { id: "md-p", path: "/x/notes.md", title: "notes", content: "<p>a</p>", isUnsaved: false };
    useAppStore.setState({ tabs: [md], activeTabId: md.id, panes: [{ tabs: [md], activeTabId: md.id }, { tabs: [], activeTabId: null }], activePaneIndex: 0 });
    expect(renderWithQuery("markdown")).toContain("keybindings.action.view.markdownPreview");
  });

  it("hides the Markdown preview command when the active tab is not a Markdown document", () => {
    const txt: Tab = { id: "txt-p", path: "/x/notes.txt", title: "notes", content: "a", isUnsaved: false };
    useAppStore.setState({ tabs: [txt], activeTabId: txt.id, panes: [{ tabs: [txt], activeTabId: txt.id }, { tabs: [], activeTabId: null }], activePaneIndex: 0 });
    expect(renderWithQuery("markdown")).not.toContain("keybindings.action.view.markdownPreview");
  });

  /** A code tab of a Markdown file and its preview beside it, as the preview mode leaves them. */
  function previewPair(): void {
    const source: Tab = { id: "src-s", path: "/x/notes.md", title: "notes", content: "# Titolo", isUnsaved: false, kind: "code", codeLanguage: "markdown" };
    const preview: Tab = { id: "prev-s", path: "/x/notes.md", title: "notes", content: "", isUnsaved: false, kind: "preview", previewSourceId: source.id };
    useAppStore.setState({
      tabs: [source],
      activeTabId: source.id,
      panes: [{ tabs: [source], activeTabId: source.id }, { tabs: [preview], activeTabId: preview.id }],
      activePaneIndex: 0,
    });
  }

  it("lists the scroll sync command while a preview pair is active", () => {
    previewPair();
    expect(renderWithQuery("scrollsync")).toContain("markdownPreview.scrollSync");
  });

  it("hides the scroll sync command when no preview is active", () => {
    const md: Tab = { id: "md-s", path: "/x/notes.md", title: "notes", content: "<p>a</p>", isUnsaved: false };
    useAppStore.setState({ tabs: [md], activeTabId: md.id, panes: [{ tabs: [md], activeTabId: md.id }, { tabs: [], activeTabId: null }], activePaneIndex: 0 });
    expect(renderWithQuery("scrollsync")).not.toContain("markdownPreview.scrollSync");
  });

  it("runs the scroll sync command with Enter, flipping the setting", () => {
    previewPair();
    renderWithQuery("scrollsync");
    const before = useAppStore.getState().settings.markdownPreviewScrollSync;
    act(() => {
      document.querySelector<HTMLInputElement>('input[role="combobox"]')!.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
      );
    });
    expect(useAppStore.getState().settings.markdownPreviewScrollSync).toBe(!before);
  });
});
