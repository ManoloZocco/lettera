/**
 * Scrive in `crates/lettera-formats/src/markdown/marked/regole_generate.rs` le espressioni
 * regolari di `marked` già espanse, com'è l'oggetto che il lexer usa davvero (`Lexer.rules` e
 * `tokenizer.rules.other`): le grammatiche GFM di blocco e in linea e le piccole regole di
 * servizio. Il Rust le compila con `regress`, che segue la sintassi ECMAScript (i ritocchi per la
 * velocità li fa `Re::nuova` in `regole.rs`, anche sulle regole scritte a mano: qui restano com'è marked).
 *
 * Si lancia con `bun run marked:regole`. Dopo un aggiornamento di `marked`, `git diff crates/lettera-formats`
 * dice se le regole sono cambiate (in quel caso va rivisto anche il resto del porting). Le
 * regole che `marked` costruisce a ogni chiamata (`listItemRegex`, `nextBulletRegex`, …) non
 * sono qui: il Rust le ricostruisce dai loro modelli, scritti a mano in `regole.rs`.
 */
import { Lexer, marked } from "marked";
import { writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const radice = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const uscita = path.join(radice, "crates/lettera-formats/src/markdown/marked/regole_generate.rs");

// Il tokenizer di un Lexer nuovo ha `rules = { other, block, inline }`.
const lexer = new Lexer({ ...marked.defaults, tokenizer: null }) as unknown as {
  tokenizer: { rules: { other: Record<string, unknown>; block: Record<string, RegExp>; inline: Record<string, RegExp> } };
};
const { other, block, inline } = lexer.tokenizer.rules;

/** Una stringa letterale Rust "raw", con tanti `#` quanti servono. */
function raw(s: string): string {
  let hash = "";
  while (s.includes(`"${hash}`)) hash += "#";
  return `r${hash}"${s}"${hash}`;
}

const maiuscolo = (nome: string) => nome.replace(/([a-z0-9])([A-Z])/g, "$1_$2").replace(/^_/, "").toUpperCase();

let fuori = `// @generated da scripts/marked/regole.ts (\`bun run marked:regole\`). Non modificare a mano.
//
// Le espressioni regolari di marked già espanse (grammatica GFM: \`Lexer.rules.block.gfm\`,
// \`Lexer.rules.inline.gfm\`, \`tokenizer.rules.other\`), con i flag con cui marked le crea.

use super::regole::Regola;

`;

function gruppo(prefisso: string, regole: Record<string, unknown>) {
  for (const [nome, valore] of Object.entries(regole)) {
    if (!(valore instanceof RegExp)) continue; // le funzioni (listItemRegex…) e le regole nulle (`noopTest`)
    const id = `${prefisso}_${maiuscolo(nome)}`;
    fuori += `pub(super) const ${id}: Regola = Regola { nome: ${JSON.stringify(`${prefisso.toLowerCase()}.${nome}`)}, sorgente: ${raw(valore.source)}, flag: ${JSON.stringify(valore.flags)} };\n`;
  }
  fuori += "\n";
}

gruppo("BLOCK", block);
gruppo("INLINE", inline);
gruppo("OTHER", other);

writeFileSync(uscita, fuori);
console.log(`scritto ${uscita}`);
