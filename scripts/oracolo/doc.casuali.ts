/** Documenti, frammenti e attributi casuali per l'oracolo di `lettera-doc`, ricavati dallo schema dell'editor. */
import { Fragment, Mark, type ContentMatch, type Node, type NodeType, type Schema, type Slice } from "@tiptap/pm/model";

export type Caso = () => number;

/** Generatore deterministico (mulberry32): lo stesso seme dà gli stessi casi. */
export function generatore(seme: number): Caso {
  let a = seme >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const intero = (r: Caso, n: number) => Math.floor(r() * n);
export const uno = <T>(r: Caso, lista: readonly T[]): T => lista[intero(r, lista.length)];

const PAROLE = ["a", "perché", "due parole", " ", "😀", "x😀y", "uno due tre", ".", "é", "**", "fine. "];

export function segni(r: Caso, schema: Schema, tipo: NodeType): readonly Mark[] {
  let insieme: readonly Mark[] = Mark.none;
  const quanti = r() < 0.5 ? 0 : 1 + intero(r, 3);
  for (let i = 0; i < quanti; i++) {
    const m = segno(r, schema);
    if (tipo.allowsMarkType(m.type)) insieme = m.addToSet(insieme);
  }
  return insieme;
}

export function segno(r: Caso, schema: Schema): Mark {
  const tipo = uno(r, Object.values(schema.marks));
  if (tipo.name === "link") return tipo.create({ href: uno(r, ["https://a.it", "https://b.it"]) });
  if (tipo.name === "highlight") return tipo.create({ color: uno(r, [null, "#ff0"]) });
  if (tipo.name === "textStyle") return tipo.create({ color: uno(r, ["red", "blue"]) });
  return tipo.create();
}

export function attributi(r: Caso, tipo: NodeType): Record<string, unknown> | null {
  if (r() < 0.4) return null;
  const a: Record<string, unknown> = {};
  if ("textAlign" in tipo.attrs) a.textAlign = uno(r, [null, "center"]);
  if ("level" in tipo.attrs) a.level = 1 + intero(r, 3);
  if ("checked" in tipo.attrs) a.checked = r() < 0.5;
  if ("start" in tipo.attrs) a.start = 1 + intero(r, 3);
  if ("language" in tipo.attrs) a.language = uno(r, [null, "js"]);
  if ("src" in tipo.attrs) a.src = "a.png";
  return a;
}

const contenitore = (t: NodeType) => !t.isLeaf && !t.inlineContent;

/** Figli casuali ma validi: un cammino a caso nell'automa del contenuto. */
function figli(r: Caso, tipo: NodeType, profondita: number): Fragment {
  const nodi: Node[] = [];
  let stato: ContentMatch = tipo.contentMatch;
  const quanti = intero(r, tipo.name === "doc" ? 6 : 4);
  for (let i = 0; i < quanti || !stato.validEnd; i++) {
    if (i > 12 || !stato.edgeCount) break;
    const archi = Array.from({ length: stato.edgeCount }, (_, j) => stato.edge(j));
    const comuni = archi.filter((a) => ["paragraph", "text", "listItem", "taskItem", "bulletList"].includes(a.type.name));
    const bassi = archi.filter((a) => !contenitore(a.type));
    const scelta = profondita <= 0 && bassi.length ? bassi : r() < 0.5 && comuni.length ? comuni : archi;
    const arco = uno(r, scelta);
    nodi.push(nodo(r, arco.type, profondita - 1, tipo));
    stato = arco.next;
  }
  return Fragment.from(nodi);
}

export function nodo(r: Caso, tipo: NodeType, profondita = 3, genitore?: NodeType): Node {
  const marks = genitore ? segni(r, tipo.schema, genitore) : Mark.none;
  if (tipo.isText) {
    const testo = uno(r, PAROLE) + (genitore?.spec.code && r() < 0.4 ? "\nriga" : "");
    return tipo.schema.text(testo, marks);
  }
  const n = tipo.create(attributi(r, tipo), figli(r, tipo, profondita), tipo.isInline ? marks : undefined);
  return tipo.validContent(n.content) ? n : (tipo.createAndFill() as Node);
}

/** Vero se la posizione non taglia in due un carattere: Rust non può rappresentarlo. */
export function intera(doc: Node, pos: number): boolean {
  const $p = doc.resolve(pos);
  if (!$p.textOffset) return true;
  const c = $p.parent.child($p.index()).text!.charCodeAt($p.textOffset);
  return c < 0xdc00 || c > 0xdfff;
}

export function posizione(r: Caso, doc: Node, da = 0, a = doc.content.size): number {
  let p = da + intero(r, a - da + 1);
  while (!intera(doc, p)) p--;
  return p;
}

/** Una posizione dove si può scrivere, se c'è. */
export function posizioneTesto(r: Caso, doc: Node): number {
  for (let i = 0; i < 12; i++) {
    const p = posizione(r, doc);
    if (doc.resolve(p).parent.inlineContent) return p;
  }
  return posizione(r, doc);
}

export function intervallo(r: Caso, doc: Node): [number, number] {
  const p = r() < 0.6 ? posizioneTesto(r, doc) : posizione(r, doc);
  if (r() < 0.25) return [p, p];
  const q = r() < 0.5 ? posizione(r, doc, Math.max(0, p - 12), Math.min(doc.content.size, p + 12)) : posizioneTesto(r, doc);
  return p < q ? [p, q] : [q, p];
}

export function fetta(r: Caso, doc: Node): Slice {
  const altro = r() < 0.5 ? doc : nodo(r, doc.type.schema.topNodeType);
  const [da, a] = intervallo(r, altro);
  return altro.slice(da, a);
}

/** Una tabella in ordine, con celle unite, intestazioni e larghezze di colonna a caso. */
export function tabella(r: Caso, schema: Schema): Node {
  const { table, tableRow, tableCell, tableHeader, paragraph } = schema.nodes;
  const larghezza = 1 + intero(r, 4), altezza = 1 + intero(r, 4);
  const misure = Array.from({ length: larghezza }, () => (r() < 0.2 ? 100 + 10 * intero(r, 5) : 0));
  const conMisure = r() < 0.3;
  const prese = new Set<string>();
  const righe: Node[] = [];
  const intestazione = r() < 0.5, colonna = r() < 0.2;
  for (let y = 0; y < altezza; y++) {
    const celle: Node[] = [];
    for (let x = 0; x < larghezza; x++) {
      if (prese.has(`${x},${y}`)) continue;
      let colspan = 1;
      while (r() < 0.2 && x + colspan < larghezza && !prese.has(`${x + colspan},${y}`)) colspan++;
      const rowspan = r() < 0.2 ? 1 + intero(r, altezza - y) : 1;
      for (let i = 0; i < colspan; i++) for (let j = 0; j < rowspan; j++) prese.add(`${x + i},${y + j}`);
      const sue = misure.slice(x, x + colspan);
      const attrs = {
        colspan, rowspan, colwidth: conMisure && sue.some(Boolean) ? sue : null,
        backgroundColor: r() < 0.15 ? "#ff0" : null,
      };
      const testo = r() < 0.3 ? null : schema.text(uno(r, PAROLE), segni(r, schema, paragraph));
      const contenuto = r() < 0.12 ? figli(r, tableCell, 1) : Fragment.from(paragraph.create(null, testo));
      const tipo = (intestazione && y === 0) || (colonna && x === 0) || r() < 0.05 ? tableHeader : tableCell;
      celle.push(tipo.createChecked(attrs, tipo.validContent(contenuto) ? contenuto : paragraph.create()));
    }
    righe.push(tableRow.create(null, celle));
  }
  return table.create(null, righe);
}

/** Lo stesso documento con una tabella in più, fra due blocchi. */
export function conTabella(r: Caso, doc: Node): Node {
  const nodi = [...doc.children];
  nodi.splice(intero(r, nodi.length + 1), 0, tabella(r, doc.type.schema));
  const nuovo = doc.copy(Fragment.from(nodi));
  return doc.type.validContent(nuovo.content) ? nuovo : doc;
}
