// Lettura e scrittura di specs/parity-matrix.toml, condivise da inventario.ts e conta.ts.
// Il formato è fisso (tabelle `[[voce]]` con soli valori stringa): niente libreria TOML,
// i valori sono stringhe in sintassi JSON, che per questo sottoinsieme coincide con TOML.
import { readFileSync, existsSync } from "node:fs";
import { resolve } from "node:path";

export const MATRICE = resolve(import.meta.dirname, "../../specs/parity-matrix.toml");

export const CAMPI = ["id", "gruppo", "origine", "destinazione", "stato", "motivo", "classificato_da"] as const;
export type Voce = Record<(typeof CAMPI)[number], string>;

const INTESTAZIONE = `# Matrice di parità: tutto quello che la versione nativa deve fare prima di sostituire quella di oggi.
# Le voci \`test:\` sono i casi dei test vitest, generate da scripts/parity/inventario.ts.
# Gruppi: A logica pura, B comando dell'editor, C flusso d'interfaccia, D obsoleto (serve il motivo),
# W cosa dava gratis la WebView, S difetto nato dalla WebView da provare come scenario. W e S si scrivono a mano.
# Stati: aperta; portata, scenario e obsoleta sono chiuse; rimossa esce dal totale.

`;

export function leggiMatrice(percorso = MATRICE): Voce[] {
  if (!existsSync(percorso)) return [];
  const voci: Voce[] = [];
  readFileSync(percorso, "utf8").split("\n").forEach((riga, i) => {
    const r = riga.trim();
    if (r === "" || r.startsWith("#")) return;
    if (r === "[[voce]]") {
      voci.push(Object.fromEntries(CAMPI.map((c) => [c, ""])) as Voce);
      return;
    }
    const m = /^([a-z_]+) = (".*")$/.exec(r);
    const campo = m?.[1] as keyof Voce | undefined;
    if (!m || !campo || !CAMPI.includes(campo) || voci.length === 0) {
      throw new Error(`${percorso}:${i + 1}: riga non riconosciuta: ${riga}`);
    }
    voci[voci.length - 1][campo] = JSON.parse(m[2]) as string;
  });
  return voci;
}

export function formatta(voci: Voce[]): string {
  return INTESTAZIONE + voci
    .map((v) => ["[[voce]]", ...CAMPI.map((c) => `${c} = ${JSON.stringify(v[c])}`)].join("\n"))
    .join("\n\n")
    .concat("\n");
}
