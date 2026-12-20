/**
 * Ricava lo schema del documento da quello che l'editor costruisce davvero
 * (`createDocumentExtensions` → ProseMirror) e lo scrive come codice Rust in
 * `crates/lettera-model/src/schema_generato.rs`.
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
  if (v === null) return "Predefinito::Null";
  if (typeof v === "boolean") return `Predefinito::Bool(${v})`;
  if (typeof v === "string") return `Predefinito::Testo(${rustStr(v)})`;
  if (typeof v === "number") {
    return Number.isInteger(v) ? `Predefinito::Intero(${v})` : `Predefinito::Decimale(${v})`;
  }
  throw new Error(`Default non gestito per l'attributo «${nome}»: ${JSON.stringify(v)}`);
}

function attributi(tipo: NodeType | MarkType): string {
  const righe = Object.entries(tipo.attrs).map(([nome, a]) => {
    if (!a.hasDefault || a.default === undefined) {
      throw new Error(`«${tipo.name}.${nome}» non ha un default: lo schema Rust non lo sa rappresentare.`);
    }
    return `            DefAttr { nome: ${rustStr(nome)}, predefinito: ${predefinito(`${tipo.name}.${nome}`, a.default)} },`;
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
    return `            Stato { valido_in_fine: ${stato.validEnd}, archi: &[${archi}] },`;
  });
  return `&[\n${righe.join("\n")}\n        ]`;
}

it("scrive schema_generato.rs", () => {
  const editor = new Editor({ element: document.createElement("div"), extensions: createDocumentExtensions({ placeholder: "" }) });
  const schema = editor.schema;

  const nodi = Object.values(schema.nodes).map((t) => {
    const gruppi = (t.spec.group ?? "").split(" ").filter(Boolean).map(rustStr).join(", ");
    const mark = t.markSet === null ? "None" : `Some(&[${t.markSet.map((m) => `MarkType::${variante(m.name)}`).join(", ")}])`;
    return `    DefNodo {
        tipo: NodeType::${variante(t.name)},
        nome: ${rustStr(t.name)},
        gruppi: &[${gruppi}],
        contenuto: ${rustStr(t.spec.content ?? "")},
        contenuto_inline: ${t.inlineContent},
        inline: ${t.isInline},
        atom: ${t.isAtom},
        codice: ${!!t.spec.code},
        isolante: ${!!t.spec.isolating},
        definente: ${!!t.spec.defining},
        mark: ${mark},
        attrs: ${attributi(t)},
        stati: ${automa(t.contentMatch)},
    },`;
  });

  const mark = Object.values(schema.marks).map((t) => {
    const esclude = t.excluded.map((m) => `MarkType::${variante(m.name)}`).join(", ");
    return `    DefMark {
        tipo: MarkType::${variante(t.name)},
        nome: ${rustStr(t.name)},
        esclude: &[${esclude}],
        attrs: ${attributi(t)},
    },`;
  });

  const sorgente = `// @generated da scripts/modello/schema.run.ts (\`bun run modello:schema\`). Non modificare a mano.
//
// Lo schema dell'editor di Lettera, ricavato da \`createDocumentExtensions\`.

use crate::schema::{DefAttr, DefMark, DefNodo, Predefinito, Stato};
use crate::{MarkType, NodeType};

/// Il nodo radice del documento.
pub(crate) const NODO_RADICE: NodeType = NodeType::${variante(schema.topNodeType.name)};

/// I nodi, nell'ordine dello schema ProseMirror.
#[rustfmt::skip]
pub(crate) static NODI: &[DefNodo] = &[
${nodi.join("\n")}
];

/// I mark, nell'ordine dello schema (è anche l'ordine in cui compaiono nel JSON di un nodo).
#[rustfmt::skip]
pub(crate) static MARK: &[DefMark] = &[
${mark.join("\n")}
];
`;
  writeFileSync(path.join(process.cwd(), "crates/lettera-model/src/schema_generato.rs"), sorgente);
  editor.destroy();
});
