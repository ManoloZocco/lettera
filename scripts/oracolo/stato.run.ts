// @vitest-environment jsdom
/**
 * Entrata vitest dell'oracolo di stato, comandi e cronologia di `lettera-doc`: come `doc.run.ts`, ma
 * le operazioni le fa l'editor vero dell'app (TipTap con le sue estensioni), che scrive anche un
 * carattere alla volta. Restano fuori solo i link messi da soli e il riconoscimento degli snippet.
 *
 * Si lancia con `scripts/oracolo/doc.sh <seme> <documenti> stato`.
 */
import { writeFileSync } from "node:fs";
import { Editor } from "@tiptap/core";
import type { Mark, Node, NodeType } from "@tiptap/pm/model";
import { closeHistory, redoDepth, undoDepth } from "@tiptap/pm/history";
import * as pm from "@tiptap/pm/commands";
import { AllSelection, EditorState, NodeSelection, Selection, TextSelection, type Transaction } from "@tiptap/pm/state";
import { CellSelection, fixTables, handlePaste } from "@tiptap/pm/tables";
import { it } from "vitest";
import { createDocumentExtensions } from "@/components/editor/document-extensions";
import { insertBlocks } from "@/components/editor/extensions/SnippetExpander";
import { duplicateSelection, insertPlainText } from "@/lib/format-actions";
import { turnInto, type TurnIntoTarget } from "@/lib/turn-into";
import { useAppStore } from "@/stores/app-store";
import * as C from "./doc.casuali";

type Oggetto = Record<string, unknown>;

const LISTE = [["bulletList", "listItem"], ["orderedList", "listItem"], ["taskList", "taskItem"]] as const;
const TASTI = ["Enter", "Mod-Enter", "Backspace", "Delete", "Tab", "Shift-Tab"];
/** I comandi senza argomenti che TipTap ha con lo stesso nome. */
const SEMPLICI = [
  "deleteSelection", "joinBackward", "joinForward", "joinTextblockBackward", "joinTextblockForward",
  "selectNodeBackward", "selectNodeForward", "selectParentNode", "selectTextblockStart", "selectTextblockEnd",
  "selectAll", "liftEmptyBlock", "newlineInCode", "exitCode", "createParagraphNear", "splitBlock",
  "clearNodes", "deleteCurrentNode", "unsetAllMarks", "exitBlock",
];

/** Testi che, scritti un carattere alla volta, cambiano da soli. ⏎ è Invio, ⌫ cancella. */
const TESTI = [
  "# T", "## ", "###### a", "####### a", "- a", "+ ", "* b", "- a⏎b", "1. uno⏎due", "3. ", "2. due", "> cit", "> - a", "[ ] f", "[x] f", "[] f",
  "- [ ] f", "- [x] f⏎g", "- a⏎[ ] b", "1. [ ] f", "``` ", "```js a", "~~~⏎a", "```⏎", "---", "*** ", "___⏎", "- ---", "#⏎", "-⏎", ">⏎", "1.⏎", "[ ]⏎",
  "**gr**", "a **gr** b", "__g__", "*c* d", "_c_", "~~b~~", "==e== ", "`c` d", "**a b**", "** **", "***a***", "a**b**", "**`c`**", "`**a**`",
  "\"ciao\"", "l'\"arco\"", "\"'a'\"", "'a' ", "po' \"a\"", "—\"a\"", "a -- b", "a...", "---- ", "<- ->", "(c) (r)", "(tm)", "(sm)", "+/-", "!=", "<<a>>", "3x4", "3 * 45", "x^2", "y^3 ",
  "1/2 ", "1/4⏎", "a 3/4 b", "11/2 ", "![a](b.png)", "a ![](b.png \"t\")", "![a b](c d)", "f(x)", "a[1]", "{b}", "(⌫", "([{⌫⌫⌫", "((a)", "(a(", "[a](b)",
  "# ⌫", "- ⌫", "**a**⌫", "\"⌫", "1/2 ⌫", "--⌫⌫", "> ⌫⌫", "``` ⌫", "[ ] ⌫", "---⌫", "1. ⌫a", "- [ ] ⌫", "==a==⌫⌫", "😀\"a\"", "è--",
  "a.it ", "vedi a.it⏎", "https://a.it/b?c=d ", "(a.it) ", "[a.it] ", "me@a.it ", "a.it, ", "1.2.3.4 ", "file://a ", "a.it:80 ", "è.it ", "`a.it` ", "**a.it** ", "a.it ⌫ ", "a.it b.it ",
  "a.it b⌫⌫⌫ ", "\"a.it\" ", "a.it⏎⌫",
];

/** I comandi delle tabelle senza argomenti. */
const TABELLE = [
  "addColumnBefore", "addColumnAfter", "deleteColumn", "addRowBefore", "addRowAfter", "deleteRow",
  "deleteTable", "mergeCells", "mergeCells", "splitCell", "splitCell", "mergeOrSplit", "toggleHeaderRow",
  "toggleHeaderColumn", "toggleHeaderCell", "goToNextCell", "goToPreviousCell",
];

/** Le posizioni delle celle, tabella per tabella. */
function celle(doc: Node): number[][] {
  const tabelle: number[][] = [];
  doc.descendants((node, pos) => {
    if (node.type.name !== "table") return;
    const sue: number[] = [];
    node.forEach((riga, dove) => riga.forEach((_, qui) => { sue.push(pos + 1 + dove + 1 + qui); }));
    if (sue.length) tabelle.push(sue);
  });
  return tabelle;
}

function selezioneCelle(r: C.Caso, doc: Node): CellSelection | null {
  const tabelle = celle(doc);
  if (!tabelle.length) return null;
  const sue = C.uno(r, tabelle);
  const caso = r();
  const cella = () => (caso < 0.1 ? sue[0] : C.uno(r, sue));
  return CellSelection.create(doc, cella(), caso < 0.1 ? sue[sue.length - 1] : caso < 0.3 ? sue[0] : cella());
}

/** Una selezione: di solito il cursore, spesso al bordo del suo blocco, dove i comandi fanno di più. */
function selezione(r: C.Caso, doc: Node): Selection {
  const caso = r();
  if (caso < 0.03) return new AllSelection(doc);
  const tabelle = r() < 0.5 ? celle(doc) : [];
  if (tabelle.length) {
    if (caso < 0.6) return selezioneCelle(r, doc)!;
    const cella = C.uno(r, C.uno(r, tabelle));
    return caso < 0.65 ? NodeSelection.create(doc, cella) : Selection.near(doc.resolve(cella + 1), r() < 0.5 ? 1 : -1);
  }
  if (caso < 0.12) {
    const $p = doc.resolve(C.posizione(r, doc));
    if ($p.nodeAfter && NodeSelection.isSelectable($p.nodeAfter)) return NodeSelection.create(doc, $p.pos);
  }
  const punto = () => {
    const $p = doc.resolve(C.posizioneTesto(r, doc));
    if (!$p.parent.inlineContent) return null;
    const dove = r();
    return doc.resolve(dove < 0.3 ? $p.start() : dove < 0.6 ? $p.end() : $p.pos);
  };
  const a = punto(), b = caso < 0.65 ? a : punto();
  return a && b ? new TextSelection(a, b) : Selection.atStart(doc);
}

const selezioneJson = (s: Selection): Oggetto => s.toJSON();
const chiave = (p: unknown) => (p as { key: string }).key;
/** Incollando fra celle unite in verticale ProseMirror sbaglia posto e misure: lì non si confronta. */
const unite = (n: Node) => { let si = false; n.descendants((f) => { si ||= f.attrs.rowspan > 1; }); return si; };
function cellaDi($p: Selection["$from"]) {
  for (let d = $p.depth; d > 0; d--) if (/^table(Cell|Header)$/.test($p.node(d).type.name)) return { node: $p.node(d), pos: $p.before(d) };
  return null;
}
/** Due celle copiate sono lo stesso oggetto, e ProseMirror crede che la selezione da una all'altra stia in una sola. */
function stessaCella({ $from, $to }: Selection): boolean {
  const a = cellaDi($from), b = cellaDi($to);
  return !!a && !!b && a.node === b.node && a.pos !== b.pos;
}
const segniJson = (m: readonly Mark[] | null) => m?.map((x) => x.toJSON()) ?? null;

function premi(editor: Editor, tasto: string): boolean {
  const parti = tasto.split("-");
  const key = parti.pop()!;
  const event = new KeyboardEvent("keydown", {
    key, code: key, bubbles: true, cancelable: true, shiftKey: parti.includes("Shift"),
    // prosemirror-keymap legge `Mod` come Cmd sul Mac e come Ctrl altrove; jsdom non è un Mac.
    ctrlKey: parti.includes("Mod"),
  });
  return !!editor.view.someProp("handleKeyDown", (f) => f(editor.view, event) || undefined);
}

function operazioneTabella(r: C.Caso, editor: Editor): { op: Oggetto; fai: () => unknown } {
  const comandi = editor.commands as unknown as Record<string, (...a: unknown[]) => boolean>;
  const { schema, doc } = editor.state;
  const caso = r();
  if (caso < 0.05) {
    const rows = 1 + C.intero(r, 3), cols = 1 + C.intero(r, 3), withHeaderRow = r() < 0.5;
    return { op: { op: "insertTable", rows, cols, withHeaderRow }, fai: () => comandi.insertTable({ rows, cols, withHeaderRow }) };
  }
  if (caso < 0.12) {
    const value = C.uno(r, [null, "#ff0", "red"]);
    return { op: { op: "setCellAttribute", name: "backgroundColor", value }, fai: () => comandi.setCellAttribute("backgroundColor", value) };
  }
  if (caso < 0.35) {
    const altro = r() < 0.5 ? doc : C.conTabella(r, doc);
    const s = (r() < 0.75 && selezioneCelle(r, altro)?.content()) || C.fetta(r, doc);
    const slice = { content: s.content.toJSON() ?? [], openStart: s.openStart, openEnd: s.openEnd };
    return { op: { op: "pasteCells", slice }, fai: () => handlePaste(editor.view, null as never, s) };
  }
  if (caso < 0.42) {
    const node = C.tabella(r, schema);
    return { op: { op: "replaceSelectionWith", node: node.toJSON(), inherit: true }, fai: () => (editor.view.dispatch(editor.state.tr.replaceSelectionWith(node)), true) };
  }
  const name = C.uno(r, TABELLE);
  return { op: { op: name }, fai: () => comandi[name]() };
}

const BLOCCHI: TurnIntoTarget[] = [
  { kind: "paragraph" }, { kind: "heading", level: 2 }, { kind: "bulletList" }, { kind: "orderedList" }, { kind: "taskList" },
  { kind: "blockquote" }, { kind: "codeBlock" },
];

/** I comandi dei menu che lavorano su interi blocchi. */
function operazioneMenu(r: C.Caso, editor: Editor): { op: Oggetto; fai: () => unknown } {
  const text = C.uno(r, ["tip", "warning"] as const);
  switch (C.intero(r, 7)) {
    case 0: case 1: {
      const target = C.uno(r, BLOCCHI);
      return { op: { op: "turnInto", ...target }, fai: () => { const prima = editor.state.doc; turnInto(editor, target); return !editor.state.doc.eq(prima); } };
    }
    case 2: return { op: { op: "toggleCallout", text }, fai: () => editor.commands.toggleCallout({ type: text }) };
    case 3: return { op: { op: "setCalloutType", text }, fai: () => editor.commands.setCalloutType(text) };
    case 4: {
      const testo = C.uno(r, ["uno", "uno\r\ndue\n\ntre", "\nuno\n", "<b>x</b>"]);
      return { op: { op: "insertPlainText", text: testo }, fai: () => (insertPlainText(editor, testo), true) };
    }
    case 5: {
      const { selection: s } = editor.state;
      return { op: { op: "duplicateSelection" }, fai: () => (duplicateSelection(editor), !s.empty && !(s instanceof CellSelection)) };
    }
    default: {
      const { doc, schema, selection } = editor.state;
      const content = C.nodo(r, schema.topNodeType).content;
      const to = selection.to, from = Math.max(selection.$to.start(), to - 2);
      const spazio = C.uno(r, ["", " "]);
      if (!doc.resolve(to).parent.inlineContent) return operazioneMenu(r, editor);
      return {
        op: { op: "insertBlocks", from, to, text: spazio, slice: { content: content.toJSON(), openStart: 0, openEnd: 0 } },
        fai: () => (editor.view.dispatch(insertBlocks(editor.state, from, to, content, spazio)), true),
      };
    }
  }
}

/** Un tasto o un carattere, come arrivano dal browser. */
function scrivi(text: string, editor: Editor): { op: Oggetto; fai: () => unknown } {
  const tasto = { "⏎": "Enter", "⌫": "Backspace" }[text];
  if (tasto) return { op: { op: "key", name: tasto }, fai: () => premi(editor, tasto) };
  const fai = () => {
    const { view } = editor;
    const { selection: s } = view.state;
    const { from, to } = s;
    const scritto = () => (s instanceof TextSelection && s.$from.sameParent(s.$to) ? view.state.tr.insertText(text, from, to) : view.state.tr.insertText(text));
    if (!view.someProp("handleTextInput", (f) => f(view, from, to, text, scritto))) view.dispatch(scritto());
    return true;
  };
  return { op: { op: "type", text }, fai };
}

function operazione(r: C.Caso, editor: Editor): { op: Oggetto; fai: () => unknown } {
  const { schema, doc } = editor.state;
  const comandi = editor.commands as unknown as Record<string, (...a: unknown[]) => boolean>;
  const tipi = Object.values(schema.nodes).filter((t) => !t.isText && t !== schema.topNodeType);
  const attributi = (t: NodeType) => C.attributi(r, t) ?? {};
  const manda = (tr: typeof editor.state.tr) => (editor.view.dispatch(tr), true);
  const { $from: $inizio, $to: $fine } = editor.state.selection;
  // Tab nelle tabelle passa da una cella all'altra.
  const inTabella = [$inizio, $fine].some(($p) => Array.from({ length: $p.depth + 1 }, (_, d) => $p.node(d).type.name).includes("tableRow"));
  if (r() < (inTabella ? 0.4 : 0.02)) return operazioneTabella(r, editor);
  if (r() < 0.12) return operazioneMenu(r, editor);
  const caso = C.intero(r, 34);
  if (caso < 8) {
    const name = C.uno(r, TASTI);
    return { op: { op: "key", name }, fai: () => premi(editor, name) };
  }
  if (caso < 15) {
    const name = C.uno(r, SEMPLICI);
    return { op: { op: name }, fai: () => comandi[name]() };
  }
  switch (caso) {
    case 15: case 16: {
      const text = C.uno(r, ["a", "due parole", "😀", "è"]);
      return { op: { op: "insertText", text }, fai: () => manda(editor.state.tr.insertText(text)) };
    }
    case 17: {
      const [from, to] = C.intervallo(r, doc);
      return { op: { op: "insertTextAt", text: "xy", from, to }, fai: () => manda(editor.state.tr.insertText("xy", from, to)) };
    }
    case 18: {
      const s = C.fetta(r, doc);
      const slice = { content: s.content.toJSON() ?? [], openStart: s.openStart, openEnd: s.openEnd };
      return { op: { op: "replaceSelection", slice }, fai: () => manda(editor.state.tr.replaceSelection(s)) };
    }
    case 19: {
      const node = C.nodo(r, C.uno(r, tipi), 2);
      const inherit = r() < 0.5;
      return { op: { op: "replaceSelectionWith", node: node.toJSON(), inherit }, fai: () => manda(editor.state.tr.replaceSelectionWith(node, inherit)) };
    }
    case 20: case 21: case 22: {
      const mark = C.segno(r, schema);
      const name = C.uno(r, ["toggleMark", "toggleMark", "setMark", "unsetMark", "extendMarkRange"]);
      const attrs = r() < 0.5 ? {} : mark.attrs;
      return { op: { op: name, mark: { type: mark.type.name, attrs } }, fai: () => (name === "extendMarkRange" ? comandi[name](mark.type.name) : comandi[name](mark.type.name, attrs)) };
    }
    case 23: case 24: {
      // Dentro una formula TipTap legge gli attributi della formula, non quelli del suo blocco.
      if (editor.state.selection.$from.parent.isInline) return operazione(r, editor);
      const type = C.uno(r, tipi.filter((t) => t.isTextblock));
      const attrs = attributi(type);
      if (r() < 0.5) return { op: { op: "setNode", type: type.name, attrs }, fai: () => comandi.setNode(type.name, attrs) };
      return { op: { op: "toggleNode", type: type.name, attrs }, fai: () => comandi.toggleNode(type.name, "paragraph", attrs) };
    }
    case 25: {
      const type = C.uno(r, tipi.filter((t) => !t.isLeaf && !t.isTextblock));
      const attrs = attributi(type);
      const name = C.uno(r, ["wrapIn", "toggleWrap"]);
      return { op: { op: name, type: type.name, attrs }, fai: () => comandi[name](type.name, attrs) };
    }
    case 26: return { op: { op: "lift" }, fai: () => pm.lift(editor.state, editor.view.dispatch) };
    case 27: {
      const type = C.uno(r, tipi);
      const attrs = attributi(type);
      return { op: { op: "updateAttributes", type: type.name, attrs }, fai: () => comandi.updateAttributes(type.name, attrs) };
    }
    case 28: case 29: {
      const [type, item] = C.uno(r, LISTE);
      if (r() < 0.8) return { op: { op: "toggleList", type, item }, fai: () => comandi.toggleList(type, item) };
      return { op: { op: "wrapInList", type }, fai: () => comandi.wrapInList(type) };
    }
    case 30: {
      const name = C.uno(r, ["splitListItem", "liftListItem", "sinkListItem"]);
      const [, item] = C.uno(r, LISTE);
      return { op: { op: name, item }, fai: () => comandi[name](item) };
    }
    case 31: {
      // Una modifica che arriva da altrove: non si annulla.
      const [from, to] = C.intervallo(r, doc);
      return { op: { op: "elsewhere", from, to }, fai: () => manda(editor.state.tr.delete(from, to).setMeta("addToHistory", false)) };
    }
    case 32: return { op: { op: "closeGroup" }, fai: () => manda(closeHistory(editor.state.tr)) };
    default: {
      const name = r() < 0.65 ? "undo" : "redo";
      return { op: { op: name }, fai: () => comandi[name]() };
    }
  }
}

it("scrive i casi", () => {
  const editor = new Editor({ element: document.createElement("div"), extensions: createDocumentExtensions({ placeholder: "" }) });
  const plugins = editor.state.plugins.filter((p) => !/^snippetExpander\$/.test(chiave(p)));
  const cambi: Transaction[] = [];
  editor.on("transaction", ({ transaction }) => transaction.docChanged && cambi.push(transaction));
  const { schema } = editor;
  const seme = Number(process.env.ORACOLO_DOC_SEME ?? 1);
  const righe: string[] = [];
  let ora = 1_000_000;
  Date.now = () => ora;
  for (let i = 0; i < Number(process.env.ORACOLO_DOC_NUMERO ?? 200); i++) {
    const r = C.generatore(seme * 7_000_003 + i);
    const semplice = C.nodo(r, schema.topNodeType);
    const misto = i % 2 ? C.conTabella(r, semplice) : semplice;
    // Le tabelle del generatore possono avere righe vuote o storte: si parte da un documento in ordine.
    const inOrdine = fixTables(EditorState.create({ doc: misto }))?.doc ?? misto;
    const { paragraph } = schema.nodes;
    const doc = inOrdine.lastChild?.type === paragraph ? inOrdine : inOrdine.copy(inOrdine.content.addToEnd(paragraph.create()));
    const typography = r() < 0.7, brackets = r() < 0.4;
    useAppStore.setState((s) => ({ settings: { ...s.settings, smartTypography: typography, autoCloseBrackets: brackets } }));
    let coda: string[] = [];
    let convertito: Node | null = null;
    let convertitoDaInvio = false;
    editor.view.updateState(EditorState.create({ doc, plugins }));
    const caso = { doc: doc.toJSON(), typography, brackets, ops: [] as unknown[] };
    for (let j = 0; j < 24; j++) {
      ora += r() < 0.6 ? 100 : 1000;
      const prima = editor.state;
      if (r() < 0.1) coda = [];
      const scrive = coda.length > 0;
      let scelta = !scrive && r() < 0.6 ? selezione(r, prima.doc) : null;
      if (scelta && stessaCella(scelta)) scelta = null;
      try {
        if (scelta) editor.view.dispatch(prima.tr.setSelection(scelta));
      } catch {
        // Una riga di sole celle unite dall'alto non si può selezionare: ProseMirror dà errore.
        scelta = null;
      }
      const inizio = editor.state;
      if (!scrive && inizio.selection instanceof TextSelection && inizio.selection.$from.parent.inlineContent && r() < 0.3) {
        coda = [...C.uno(r, TESTI)];
      }
      const { op, fai } = coda.length ? scrivi(coda.shift()!, editor) : operazione(r, editor);
      if (scelta) op.select = selezioneJson(scelta);
      op.time = ora;
      let out: Oggetto;
      let torna = false;
      cambi.length = 0;
      try {
        const answer = fai();
        // Qui TipTap aggiunge alla cronologia qualcosa che non serve: passi che lasciano tutto com'era (un
        // blocco rifatto uguale), o un comando che ha detto di no a metà. Si confronta solo il documento.
        const sciolto = !["undo", "redo", "type"].includes(op.op as string) && !(convertito && op.name === "Backspace")
          && (cambi.length > 1 || cambi.some((tr) => tr.doc.eq(tr.docs[0]) || tr.docs.some((d, n) => d.eq(tr.docs[n + 1] ?? tr.doc))));
        const s = editor.state;
        s.doc.check();
        if (op.op === "pasteCells" && /"type":"table(Cell|Header)","attrs":\{[^}]*\}\}/.test(JSON.stringify(op.slice))) throw new Error("celle senza contenuto");
        if (op.op === "pasteCells" && answer && (unite(inizio.doc)
          || /"rowspan":(?!1\b)|"colspan":(?!1\b)\d+,"rowspan":\d+,"colwidth":\[/.test(JSON.stringify(op.slice)))) throw new Error("celle unite");
        const conCelle = inizio.selection instanceof CellSelection;
        if (["setNode", "toggleNode", "turnInto"].includes(op.op as string)) {
          // Con più celle selezionate ProseMirror cambia tipo ai blocchi senza tener conto di ciò che ha appena tolto, e
          // confronta gli attributi dei blocchi con quelli della cella.
          if (cambi.length && s.doc.eq(inizio.doc)) throw new Error("niente di fatto");
          if (conCelle && (sciolto || s.doc.content.size !== inizio.doc.content.size)) throw new Error("posizioni spostate");
          // Rifà uguali anche i blocchi che sono già del tipo giusto, e intanto converte gli a capo rimasti nel testo.
          let aCapo = false;
          inizio.doc.descendants((n, _, p) => { aCapo ||= !!n.text?.includes("\n") && !p?.type.spec.code; });
          if ((sciolto || op.op === "turnInto") && aCapo) throw new Error("a capo nel testo");
        }
        // Una voce annidata vuota seguita da altro nella stessa voce: ProseMirror confonde due indici e lascia un elenco vuoto in più.
        const { $from: qui } = inizio.selection;
        if (["splitListItem", "Enter"].includes((op.name ?? op.op) as string) && qui.depth >= 4 && !qui.parent.content.size
          && /Item$/.test(qui.node(-3).type.name) && qui.indexAfter(-3) < qui.node(-3).childCount) throw new Error("elenco in più");
        // Dopo una scorciatoia completata da Invio, Backspace lascia nel testo un a capo grezzo.
        if (convertitoDaInvio && op.name === "Backspace") throw new Error("a capo grezzo");
        // La virgoletta dopo una formula guarda l'ultimo carattere della formula.
        if (op.op === "type" && inizio.selection.$from.nodeBefore?.type.name === "mathInline") throw new Error("formula");
        // La regola delle immagini non funziona dopo un a capo.
        if (op.text === ")" && inizio.selection.$from.parent.textContent.includes("![") && inizio.selection.$from.parent.textContent !== inizio.selection.$from.parent.textBetween(0, inizio.selection.$from.parent.content.size, "", "\n")) throw new Error("immagine dopo a capo");
        // ⌘Invio converte le scorciatoie come Invio: in Rust esce dal blocco e basta.
        if (op.name === "Mod-Enter" && cambi.some((tr) => tr.getMeta("inputRule"))) throw new Error("scorciatoia con ⌘Invio");
        // Invio su una formula selezionata: un comando la cancella, dice di no, e il seguente lavora su ciò che resta.
        if (op.name === "Enter" && cambi.length > 1) throw new Error("comandi a metà");
        // Le celle selezionate in una tabella che la modifica ha lasciato storta, prima che venga corretta.
        if (conCelle && cambi.length && cambi[cambi.length - 1].doc !== s.doc) throw new Error("celle in una tabella storta");
        // Con un testo selezionato da una cella all'altra, o da fuori, questi guardano una volta un capo e una volta l'altro.
        const { selection } = inizio;
        if (["splitCell", "mergeOrSplit", "deleteRow", "deleteColumn"].includes(op.op as string)
          && selection instanceof TextSelection && cellaDi(selection.$from)?.pos !== cellaDi(selection.$to)?.pos) throw new Error("fra due celle");
        // Dopo una cella unita nei due versi, aggiungendo una riga o togliendola, ProseMirror perde il conto delle colonne.
        if (["addRowBefore", "addRowAfter", "deleteRow"].includes(op.op as string) || op.name === "Tab") {
          let due = false;
          inizio.doc.descendants((n) => { due ||= n.attrs.colspan > 1 && n.attrs.rowspan > 1; });
          if (due) throw new Error("colonne perse");
        }
        // ProseMirror guarda ogni tabella una volta sola, e a volte non basta: Rust insiste finché è in ordine.
        if (fixTables(s, inizio)) throw new Error("tabella ancora storta");
        // Con una riga intera selezionata, Tab dopo l'ultima cella aggiunge la riga ma non ci entra.
        if (op.name === "Tab" && s.doc.content.size > inizio.doc.content.size && conCelle) throw new Error("Tab a metà");
        if (!s.doc.textBetween(0, s.doc.content.size, " ", " ").isWellFormed()) throw new Error("mezzo carattere");
        // Un comando che risponde di no può aver lasciato qualcosa a metà: qui conta la risposta.
        torna = !answer || sciolto || s.doc.content.size > 600;
        // Backspace dopo una scorciatoia riscrive il testo con i segni di ciò che ha intorno, non con i suoi.
        if (cambi.length) convertitoDaInvio = op.name === "Enter" && cambi.some((tr) => tr.getMeta("inputRule"));
        const riscritto = convertito && op.name === "Backspace" && cambi.length === 1 && convertito.textContent === s.doc.textContent;
        if (riscritto && !convertito!.eq(s.doc)) throw new Error("segni persi");
        convertito = !torna && cambi.some((tr) => tr.getMeta("inputRule")) ? (cambi.length > 1 ? cambi[0].doc : inizio.doc) : null;
        out = {
          answer, doc: s.doc.toJSON(), selection: selezioneJson(s.selection), marks: segniJson(s.storedMarks),
          depths: [undoDepth(s), redoDepth(s)],
        };
        if (answer && sciolto) out = { loose: true, doc: s.doc.toJSON() };
        else if (torna && answer) op.back = true;
      } catch {
        out = { broken: true };
        torna = true;
      }
      if (torna) editor.view.updateState(inizio);
      caso.ops.push({ op, out });
    }
    righe.push(JSON.stringify(caso));
  }
  editor.destroy();
  writeFileSync(process.env.ORACOLO_DOC_USCITA ?? "target/oracolo-stato.jsonl", righe.join("\n") + "\n");
}, 600_000);
