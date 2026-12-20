// Regole che assegnano la destinazione alle voci della matrice (`bun scripts/parity/regole.ts`).
// Si applicano anche alla fine di `inventario.ts`, così i casi nuovi di questi file entrano
// già con la destinazione giusta.
//
// Fase 1 (modello e formati in Rust): le voci aperte dei gruppi A e B dei test di formati,
// conversioni e schema. Si riconoscono dal file di test in `origine`, con l'elenco esplicito
// qui sotto: una voce con una destinazione già scritta (a mano o da un'altra regola) non si tocca.
import { writeFileSync } from "node:fs";
import { relative, resolve } from "node:path";
import { MATRICE, formatta, leggiMatrice, type Voce } from "./matrice";

const RADICE = resolve(import.meta.dirname, "../..");

export const FASE_1 = "Fase 1";

/** I file di test delle voci di Fase 1. */
export const FILE_FASE_1: ReadonlySet<string> = new Set([
  // Markdown, HTML e conversioni
  "src/lib/markdown.test.ts",
  "src/lib/markdown-repair.test.ts",
  "src/lib/html-content.test.ts",
  "src/lib/document-html.test.ts",
  "src/lib/bare-latex.test.ts",
  "src/lib/sanitize.test.ts",
  "src/lib/tab-characters.test.ts",
  "tests/save-frontmatter.test.ts",
  // Esportazione e formati dei documenti
  "src/lib/export.test.ts",
  "src/lib/export-office.test.ts",
  "src/lib/document-formats.test.ts",
  // Schema dell'editor e nodi dell'estensione
  "src/components/editor/document-extensions.test.ts",
  "src/components/editor/extensions/Table.test.ts",
  "src/components/editor/extensions/TableCell.test.ts",
  "src/components/editor/extensions/Callout.test.ts",
  "src/components/editor/extensions/Layout.test.ts",
  "src/components/editor/extensions/Footnote.test.ts",
  "src/components/editor/extensions/MermaidDiagram.test.ts",
  "src/components/editor/extensions/Variable.test.ts",
  // La normalizzazione dei pacchetti, portata in Rust da lettera-golden
  "scripts/golden/normalizza.test.ts",
]);

/** Assegna "Fase 1" alle voci aperte A e B di quei file. Restituisce quante ne ha cambiate. */
export function assegnaFase1(voci: Voce[]): Voce[] {
  return voci.filter((v) => {
    if (!v.id.startsWith("test:") || !FILE_FASE_1.has(v.origine)) return false;
    if (v.stato !== "aperta" || (v.gruppo !== "A" && v.gruppo !== "B") || v.destinazione !== "") return false;
    v.destinazione = FASE_1;
    return true;
  });
}

if (import.meta.main) {
  const voci = leggiMatrice();
  const cambiate = assegnaFase1(voci);
  writeFileSync(MATRICE, formatta(voci));
  const per = new Map<string, number>();
  for (const v of cambiate) per.set(`${v.origine} (${v.gruppo})`, (per.get(`${v.origine} (${v.gruppo})`) ?? 0) + 1);
  for (const [k, n] of [...per].sort()) console.log(`  ${k}: ${n}`);
  console.log(`${cambiate.length} voci assegnate a "${FASE_1}" in ${relative(RADICE, MATRICE)}`);
}
