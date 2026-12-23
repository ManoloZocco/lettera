/**
 * Ricava lo schema del documento da quello che l'editor costruisce davvero
 * (`createDocumentExtensions` → ProseMirror) e lo scrive come codice Rust in
 * `crates/lettera-model/src/schema_generated.rs`.
 *
 * Per ogni nodo e mark:
 *  - gli attributi nell'ordine di `type.attrs`, che è quello in cui `editor.getJSON()` li scrive
 *    (prima gli attributi globali, come `textAlign`, poi quelli del nodo), col loro default;
 *  - il contenuto ammesso, come l'automa che ProseMirror ricava dall'espressione di contenuto
 *    (`type.contentMatch`): lo stesso che usa `Node.check()`;
 *  - i mark ammessi nei figli (`markSet`) e quelli che un mark esclude (`excluded`).
 *
 * Un attributo il cui default è `undefined` non esiste nello schema Rust come default: nel JSON
 * `JSON.stringify` lo scarta. Oggi nessun attributo è così, e il generatore si ferma se ne trova uno.
 *
 * Si lancia con `bun run modello:schema`. Dopo una modifica alle estensioni, `git diff
 * crates/lettera-model` dice se lo schema è cambiato. Si chiama `.run.ts` e non `.test.ts`
 * perché `bun run test` non lo raccolga: riscrive un file del repository.
 */
import { Editor } from "@tiptap/core";
import type { ContentMatch, MarkType, NodeType } from "@tiptap/pm/model";
import { writeFileSync } from "node:fs";
import path from "node:path";
import { it } from "vitest";
import { createDocumentExtensions } from "@/components/editor/document-extensions";

/** `paragraph` → `Paragraph`: la variante Rust che porta il nome ProseMirror. */
const variante = (nome: string) => nome.charAt(0).toUpperCase() + nome.slice(1);
const rustStr = (s: string) => JSON.stringify(s);

function predefinito(nome: string, v: unknown): string {
  if (v === null) return "DefaultValue::Null";
  if (typeof v === "boolean") return `DefaultValue::Bool(${v})`;
  if (typeof v === "string") return `DefaultValue::Text(${rustStr(v)})`;
  if (typeof v === "number") {
    return Number.isInteger(v) ? `DefaultValue::Integer(${v})` : `DefaultValue::Decimal(${v})`;
  }
  throw new Error(`Default non gestito per l'attributo «${nome}»: ${JSON.stringify(v)}`);
}

function attributi(tipo: NodeType | MarkType, persi: Set<string>): string {
  const righe = Object.entries(tipo.attrs).map(([nome, a]) => {
    if (!a.hasDefault || a.default === undefined) {
      throw new Error(`«${tipo.name}.${nome}» non ha un default: lo schema Rust non lo sa rappresentare.`);
    }
    return `            AttrDef { name: ${rustStr(nome)}, default: ${predefinito(`${tipo.name}.${nome}`, a.default)}, keep_on_split: ${!persi.has(`${tipo.name}.${nome}`)} },`;
  });
  return righe.length ? `&[\n${righe.join("\n")}\n        ]` : "&[]";
}

/** L'automa del contenuto: stati numerati nell'ordine in cui si incontrano partendo dal primo. */
function automa(inizio: ContentMatch): string {
  const indice = new Map<ContentMatch, number>([[inizio, 0]]);
  const stati: ContentMatch[] = [inizio];
  for (let i = 0; i < stati.length; i++) {
    for (const arco of stati[i].next) {
      if (!indice.has(arco.next)) {
        indice.set(arco.next, stati.length);
        stati.push(arco.next);
      }
    }
  }
  const righe = stati.map((stato) => {
    const archi = stato.next.map((a) => `(NodeType::${variante(a.type.name)}, ${indice.get(a.next)})`).join(", ");
    return `            ContentState { valid_end: ${stato.validEnd}, edges: &[${archi}] },`;
  });
  return `&[\n${righe.join("\n")}\n        ]`;
}

it("scrive schema_generated.rs", () => {
  const editor = new Editor({ element: document.createElement("div"), extensions: createDocumentExtensions({ placeholder: "" }) });
  const schema = editor.schema;

  // Gli attributi che un nodo diviso non passa al nuovo (la spunta di una voce), e i mark che non
  // continuano nel nuovo paragrafo.
  const { attributes, splittableMarks } = editor.extensionManager;
  const persi = new Set(attributes.filter((a) => a.attribute.keepOnSplit === false).map((a) => `${a.type}.${a.name}`));

  const aCapo = schema.linebreakReplacement;
  if (!aCapo) throw new Error("Nessun nodo sostituisce l'a capo: lettera-doc se lo aspetta.");

  const nodi = Object.values(schema.nodes).map((t) => {
    // Proprietà di ProseMirror che lo schema Rust non rappresenta: se un'estensione le usa, si aggiungono.
    for (const p of ["definingAsContext", "definingForContent", "whitespace", "leafText"] as const) {
      if (t.spec[p] !== undefined) throw new Error(`«${t.name}» usa ${p}: lo schema Rust non lo rappresenta.`);
    }
    const gruppi = (t.spec.group ?? "").split(" ").filter(Boolean).map(rustStr).join(", ");
    const mark = t.markSet === null ? "None" : `Some(&[${t.markSet.map((m) => `MarkType::${variante(m.name)}`).join(", ")}])`;
    return `    NodeDef {
        kind: NodeType::${variante(t.name)},
        name: ${rustStr(t.name)},
        groups: &[${gruppi}],
        content: ${rustStr(t.spec.content ?? "")},
        inline_content: ${t.inlineContent},
        inline: ${t.isInline},
        atom: ${t.isAtom},
        code: ${!!t.spec.code},
        isolating: ${!!t.spec.isolating},
        defining: ${!!t.spec.defining},
        selectable: ${t.spec.selectable !== false},
        marks: ${mark},
        attrs: ${attributi(t, persi)},
        states: ${automa(t.contentMatch)},
    },`;
  });

  const mark = Object.values(schema.marks).map((t) => {
    const esclude = t.excluded.map((m) => `MarkType::${variante(m.name)}`).join(", ");
    return `    MarkDef {
        kind: MarkType::${variante(t.name)},
        name: ${rustStr(t.name)},
        excludes: &[${esclude}],
        inclusive: ${t.spec.inclusive !== false},
        keep_on_split: ${splittableMarks.includes(t.name)},
        attrs: ${attributi(t, persi)},
    },`;
  });

  const sorgente = `// @generated by scripts/modello/schema.run.ts (\`bun run modello:schema\`). Do not edit by hand.
//
// The schema of the Lettera editor, derived from \`createDocumentExtensions\`.

use crate::schema::{AttrDef, ContentState, DefaultValue, MarkDef, NodeDef};
use crate::{MarkType, NodeType};

/// The root node of the document.
pub(crate) const ROOT_NODE: NodeType = NodeType::${variante(schema.topNodeType.name)};

/// The node that stands for a newline where the text cannot contain one.
pub(crate) const LINEBREAK_NODE: NodeType = NodeType::${variante(aCapo.name)};

/// The nodes, in the order of the ProseMirror schema.
#[rustfmt::skip]
pub(crate) static NODES: &[NodeDef] = &[
${nodi.join("\n")}
];

/// The marks, in the order of the schema (which is also the order in which they appear in the
/// JSON of a node).
#[rustfmt::skip]
pub(crate) static MARKS: &[MarkDef] = &[
${mark.join("\n")}
];
`;
  writeFileSync(path.join(process.cwd(), "crates/lettera-model/src/schema_generated.rs"), sorgente);
  editor.destroy();
});
