// @vitest-environment jsdom
/**
 * Entrata vitest dell'oracolo di `lettera-doc`: genera documenti e operazioni casuali, le fa fare a
 * ProseMirror (quello dell'app, con il suo schema) e scrive operazioni e risultati. Le rifà poi
 * `lettera-doc` con `oracle_doc`, che confronta. Di solito si lancia con `scripts/oracolo/doc.sh`.
 *
 * Variabili d'ambiente:
 *  - `ORACOLO_DOC_SEME`: il primo seme (1); `ORACOLO_DOC_NUMERO`: quanti documenti (200);
 *  - `ORACOLO_DOC_USCITA`: il file da scrivere, un caso JSON per riga.
 */
import { writeFileSync } from "node:fs";
import { getSchema } from "@tiptap/core";
import { type Slice, type Node, type NodeType, type Schema } from "@tiptap/pm/model";
import {
  Transform, canJoin, canSplit, dropPoint, findWrapping, insertPoint, joinPoint, liftTarget,
} from "@tiptap/pm/transform";
import { it } from "vitest";
import { createDocumentExtensions } from "@/components/editor/document-extensions";
import * as C from "./doc.casuali";

type Oggetto = Record<string, unknown>;
type Prova = { op: Oggetto; out: Oggetto };

const fettaJson = (s: Slice) => ({ content: s.content.toJSON() ?? [], openStart: s.openStart, openEnd: s.openEnd });

/** Tipi e attributi dei nodi dopo una divisione, o niente. */
function tipiDopo(r: C.Caso, schema: Schema, profondita: number) {
  if (r() < 0.6) return undefined;
  return Array.from({ length: profondita }, () => {
    if (r() < 0.5) return null;
    const type = C.uno(r, Object.values(schema.nodes).filter((t) => !t.isText && !t.isLeaf));
    return { type, attrs: C.attributi(r, type) };
  });
}
const tipiJson = (t: ReturnType<typeof tipiDopo>) => t?.map((x) => x && { type: x.type.name, attrs: x.attrs }) ?? [];

function operazione(r: C.Caso, doc: Node): { op: Oggetto; fai: (tr: Transform) => unknown } {
  const schema = doc.type.schema;
  const tipi = Object.values(schema.nodes).filter((t) => !t.isText && t !== schema.topNodeType);
  const [from, to] = C.intervallo(r, doc);
  const nodoCaso = (): Node => C.nodo(r, C.uno(r, tipi), 2);
  switch (C.intero(r, 20)) {
    case 0: case 1: {
      const slice = C.fetta(r, doc);
      return { op: { op: "replace", from, to, slice: fettaJson(slice) }, fai: (tr) => tr.replace(from, to, slice) };
    }
    case 2: case 3: {
      const slice = C.fetta(r, doc);
      return { op: { op: "replaceRange", from, to, slice: fettaJson(slice) }, fai: (tr) => tr.replaceRange(from, to, slice) };
    }
    case 4: {
      const node = nodoCaso();
      return { op: { op: "replaceRangeWith", from, to, node: node.toJSON() }, fai: (tr) => tr.replaceRangeWith(from, to, node) };
    }
    case 5: return { op: { op: "delete", from, to }, fai: (tr) => tr.delete(from, to) };
    case 6: return { op: { op: "deleteRange", from, to }, fai: (tr) => tr.deleteRange(from, to) };
    case 7: case 8: {
      const mark = C.segno(r, schema);
      return { op: { op: "addMark", from, to, mark: mark.toJSON() }, fai: (tr) => tr.addMark(from, to, mark) };
    }
    case 9: {
      const mark = C.segno(r, schema);
      const come = C.uno(r, ["all", "kind", "exactly"]);
      return {
        op: { op: "removeMark", from, to, how: come, mark: mark.toJSON() },
        fai: (tr) => tr.removeMark(from, to, come === "all" ? undefined : come === "kind" ? mark.type : mark),
      };
    }
    case 10: case 11: {
      const depth = 1 + C.intero(r, 3);
      const types = tipiDopo(r, schema, depth);
      return {
        op: { op: "split", pos: from, depth, types: tipiJson(types) },
        fai: (tr) => (canSplit(doc, from, depth, types) ? (tr.split(from, depth, types), true) : false),
      };
    }
    case 12: {
      const dir = r() < 0.5 ? -1 : 1;
      return {
        op: { op: "join", pos: from, dir },
        fai: (tr) => {
          const punto = joinPoint(doc, from, dir);
          const qui = canJoin(doc, from);
          if (qui) tr.join(from);
          else if (punto != null) tr.join(punto);
          return [punto ?? null, qui];
        },
      };
    }
    case 13: return {
      op: { op: "lift", from, to },
      fai: (tr) => {
        const range = doc.resolve(from).blockRange(doc.resolve(to));
        const target = range && liftTarget(range);
        if (range && target != null) tr.lift(range, target);
        return target ?? null;
      },
    };
    case 14: {
      const type = C.uno(r, tipi.filter((t) => !t.isLeaf));
      const attrs = C.attributi(r, type);
      return {
        op: { op: "wrap", from, to, type: type.name, attrs },
        fai: (tr) => {
          const range = doc.resolve(from).blockRange(doc.resolve(to));
          const intorno = range && findWrapping(range, type, attrs);
          if (range && intorno) tr.wrap(range, intorno);
          return intorno?.map((w) => w.type.name) ?? null;
        },
      };
    }
    case 15: case 16: {
      const type = C.uno(r, tipi.filter((t) => t.isTextblock));
      // Tutti gli attributi: con una parte, ProseMirror rifà anche i blocchi che sono già così.
      const { attrs } = type.create(C.attributi(r, type));
      return { op: { op: "setBlockType", from, to, type: type.name, attrs }, fai: (tr) => tr.setBlockType(from, to, type, attrs) };
    }
    case 17: {
      const type: NodeType | null = r() < 0.4 ? null : C.uno(r, tipi);
      const attrs = C.attributi(r, type ?? tipi[0]);
      return {
        op: { op: "setNodeMarkup", pos: from, type: type?.name ?? null, attrs },
        fai: (tr) => tr.setNodeMarkup(from, type, attrs),
      };
    }
    case 18: {
      const attr = C.uno(r, ["textAlign", "checked", "level"]);
      const value = C.uno<unknown>(r, ["right", true, 2]);
      return { op: { op: "setNodeAttribute", pos: from, attr, value }, fai: (tr) => tr.setNodeAttribute(from, attr, value) };
    }
    default: {
      const type = C.uno(r, tipi);
      const slice = C.fetta(r, doc);
      return {
        op: { op: "points", pos: from, type: type.name, slice: fettaJson(slice) },
        fai: () => [insertPoint(doc, from, type) ?? null, dropPoint(doc, from, slice) ?? null, doc.textBetween(0, doc.content.size, "\n")],
      };
    }
  }
}

function prova(r: C.Caso, doc: Node): [Prova, Node] {
  const { op, fai } = operazione(r, doc);
  const tr = new Transform(doc);
  let valore: unknown;
  try {
    valore = fai(tr);
  } catch {
    return [{ op, out: { error: true } }, doc];
  }
  try {
    tr.doc.check();
    // Un cambiamento che poi non si annulla (un blocco di codice vuoto che diventa un'immagine).
    let prima = tr.doc;
    for (let i = tr.steps.length - 1; i >= 0; i--) prima = tr.steps[i].invert(tr.docs[i]).apply(prima).doc!;
    if (!prima.eq(doc)) throw new Error("non si annulla");
    // Mezzo carattere: ProseMirror sa tagliarne uno in due, Rust no.
    if (!tr.doc.textBetween(0, tr.doc.content.size, " ", " ").isWellFormed()) throw new Error("mezzo carattere");
  } catch {
    // ProseMirror ha lasciato un documento non valido: Rust può fare come vuole, ma non quello.
    return [{ op, out: { invalid: true } }, doc];
  }
  const mappe = Array.from({ length: 4 }, () => {
    const pos = C.posizione(r, doc);
    const bias = r() < 0.5 ? -1 : 1;
    const m = tr.mapping.mapResult(pos, bias);
    return [pos, bias, m.pos, m.deleted, m.deletedBefore, m.deletedAfter, m.deletedAcross];
  });
  const out: Oggetto = { doc: tr.doc.toJSON(), steps: tr.steps.map((s) => s.toJSON()), maps: mappe };
  if (valore !== tr) out.value = valore ?? null;
  const inizio = doc.content.findDiffStart(tr.doc.content);
  const fine = doc.content.findDiffEnd(tr.doc.content as never);
  out.diff = [inizio, fine ? [fine.a, fine.b] : null];
  return [{ op, out }, tr.doc];
}

it("scrive i casi", () => {
  const schema = getSchema(createDocumentExtensions({ placeholder: "" }));
  const seme = Number(process.env.ORACOLO_DOC_SEME ?? 1);
  const righe: string[] = [];
  for (let i = 0; i < Number(process.env.ORACOLO_DOC_NUMERO ?? 200); i++) {
    const r = C.generatore(seme * 1_000_003 + i);
    let doc = C.nodo(r, schema.topNodeType);
    const caso = { doc: doc.toJSON(), ops: [] as Prova[] };
    for (let j = 0; j < 12; j++) {
      const [p, dopo] = prova(r, doc);
      caso.ops.push(p);
      // Un documento che cresce troppo rallenta tutto senza provare di più.
      doc = dopo.content.size > 400 ? doc : dopo;
      if (doc !== dopo) p.op.back = true;
    }
    righe.push(JSON.stringify(caso));
  }
  writeFileSync(process.env.ORACOLO_DOC_USCITA ?? "target/oracolo-doc.jsonl", righe.join("\n") + "\n");
}, 600_000);
