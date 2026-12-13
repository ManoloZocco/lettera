import { afterEach, describe, expect, it } from "vitest";
import { Editor } from "@tiptap/core";
import { createDocumentExtensions } from "../document-extensions";

let editor: Editor | null = null;

afterEach(() => {
  editor?.destroy();
  editor = null;
});

/** The real editor setup: which keymap answers first depends on it. */
function mount(content: string): Editor {
  editor = new Editor({
    element: document.createElement("div"),
    extensions: createDocumentExtensions({
      placeholder: "",
      exitHints: { callout: "Invio per uscire dal callout", blockquote: "Invio per uscire dalla citazione" },
    }),
    content,
  });
  return editor;
}

function press(ed: Editor, key: string, mod = false): boolean {
  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
  const event = new KeyboardEvent("keydown", { key, metaKey: mod && mac, ctrlKey: mod && !mac, bubbles: true });
  return ed.view.someProp("handleKeyDown", (handle) => handle(ed.view, event)) ?? false;
}

function cursorOutside(ed: Editor, block: string): boolean {
  return !ed.isActive(block) && ed.state.selection.$from.parent.type.name === "paragraph";
}

const hint = (ed: Editor) => ed.view.dom.querySelector(".lettera-block-exit-hint")?.getAttribute("data-placeholder") ?? null;

const ERRORE = '<div data-type="callout" data-callout-type="error"><p>Errore!</p></div>';

describe("uscire da un riquadro con la tastiera", () => {
  it("Invio sulla riga vuota in fondo esce senza lasciare una riga vuota in più", () => {
    const ed = mount(ERRORE);
    ed.commands.setTextSelection(9); // dopo «Errore!»
    press(ed, "Enter");
    expect(ed.isActive("callout")).toBe(true);
    press(ed, "Enter");
    expect(cursorOutside(ed, "callout")).toBe(true);
    ed.commands.insertContent("dopo");
    expect(ed.getHTML()).toMatch(/<p>Errore!<\/p><\/div><p>dopo<\/p>$/);
  });

  it("Invio su una riga vuota in mezzo resta nel callout", () => {
    const ed = mount('<div data-type="callout" data-callout-type="info"><p>Uno</p><p></p><p>Due</p></div>');
    ed.commands.setTextSelection(7); // la riga vuota
    press(ed, "Enter");
    expect(ed.isActive("callout")).toBe(true);
  });

  it("⌘↩ porta sotto il callout da qualunque riga", () => {
    const ed = mount(`${ERRORE}<p>Già scritto</p>`);
    ed.commands.setTextSelection(4); // dentro «Errore!»
    expect(press(ed, "Enter", true)).toBe(true);
    expect(cursorOutside(ed, "callout")).toBe(true);
    ed.commands.insertContent("nuovo");
    expect(ed.getHTML()).toContain("<p>Errore!</p></div><p>nuovo</p><p>Già scritto</p>");
  });

  it("⌘↩ usa la riga vuota che c'è già sotto, senza aggiungerne", () => {
    const ed = mount(`${ERRORE}<p></p>`);
    ed.commands.setTextSelection(4);
    press(ed, "Enter", true);
    expect(ed.state.doc.childCount).toBe(2);
    expect(cursorOutside(ed, "callout")).toBe(true);
  });

  it("⌘↩ fuori da un callout lascia l'a capo", () => {
    const ed = mount("<p>Riga</p>");
    ed.commands.setTextSelection(3);
    press(ed, "Enter", true);
    expect(ed.getHTML()).toContain("<br>");
  });

  it("Backspace sulla riga vuota in fondo la cancella e torna alla fine del testo", () => {
    const ed = mount(ERRORE);
    ed.commands.setTextSelection(9);
    press(ed, "Enter");
    press(ed, "Backspace");
    expect(ed.isActive("callout")).toBe(true);
    expect(ed.getHTML()).toContain("<p>Errore!</p></div>");
    expect(ed.state.selection.from).toBe(9);
  });

  it("il suggerimento compare solo sulla riga vuota in fondo", () => {
    const ed = mount(ERRORE);
    ed.commands.setTextSelection(9);
    expect(hint(ed)).toBeNull();
    press(ed, "Enter");
    expect(hint(ed)).toBe("Invio per uscire dal callout");
    ed.commands.insertContent("x");
    expect(hint(ed)).toBeNull();
  });
});

describe("uscire da una citazione con la tastiera", () => {
  const CITAZIONE = "<blockquote><p>Così parlò.</p></blockquote>";

  it("Invio sulla riga vuota in fondo esce, con il suggerimento della citazione", () => {
    const ed = mount(CITAZIONE);
    ed.commands.setTextSelection(13); // dopo «Così parlò.»
    press(ed, "Enter");
    expect(ed.isActive("blockquote")).toBe(true);
    expect(hint(ed)).toBe("Invio per uscire dalla citazione");
    press(ed, "Enter");
    expect(cursorOutside(ed, "blockquote")).toBe(true);
    ed.commands.insertContent("dopo");
    expect(ed.getHTML()).toMatch(/<p>Così parlò\.<\/p><\/blockquote><p>dopo<\/p>$/);
  });

  it("⌘↩ porta sotto la citazione da qualunque riga", () => {
    const ed = mount(`${CITAZIONE}<p>Già scritto</p>`);
    ed.commands.setTextSelection(4);
    expect(press(ed, "Enter", true)).toBe(true);
    ed.commands.insertContent("nuovo");
    expect(ed.getHTML()).toContain("</blockquote><p>nuovo</p><p>Già scritto</p>");
  });

  it("⌘↩ in una citazione dentro un riquadro esce solo dalla citazione", () => {
    const ed = mount('<div data-type="callout" data-callout-type="info"><blockquote><p>Dentro</p></blockquote></div>');
    ed.commands.setTextSelection(4);
    press(ed, "Enter", true);
    expect(ed.isActive("blockquote")).toBe(false);
    expect(ed.isActive("callout")).toBe(true);
  });
});
