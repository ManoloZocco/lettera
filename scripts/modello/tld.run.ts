/**
 * Scrive in Rust l'elenco dei domini di primo livello che riconosce linkifyjs, la libreria con cui
 * l'app trasforma gli indirizzi in link. Si lancia con `bun run modello:tld`.
 */
import { readFileSync, writeFileSync } from "node:fs";
import { it } from "vitest";

/** I nomi sono scritti come un albero: un numero dice di quante lettere si torna indietro. */
function decodifica(testo: string): string[] {
  const nomi: string[] = [];
  let pila: string[] = [];
  for (const [, numero, lettera] of testo.matchAll(/(\d+)|(\D)/gu)) {
    if (numero === undefined) pila.push(...lettera!.split(""));
    else {
      nomi.push(pila.join(""));
      pila = pila.slice(0, pila.length - Number(numero));
    }
  }
  return nomi;
}

it("scrive tlds_generated.rs", () => {
  const sorgente = readFileSync("node_modules/linkifyjs/dist/linkify.mjs", "utf8");
  const nomi = ["encodedTlds", "encodedUtlds"].flatMap((nome) => decodifica(sorgente.match(new RegExp(`const ${nome} = '([^']+)'`))![1]!));
  // L'ordine dei byte, che è quello con cui Rust confronta i testi.
  nomi.sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
  const righe: string[] = [];
  let riga = "   ";
  for (const nome of nomi) {
    const voce = ` "${nome}",`;
    if (riga.length + voce.length > 100) { righe.push(riga); riga = "   "; }
    riga += voce;
  }
  righe.push(riga);
  writeFileSync("crates/lettera-doc/src/tlds_generated.rs", `//! The top-level domains, from linkifyjs. Written by \`bun run modello:tld\`: do not edit.\n\n/// In the order of their bytes.\n#[rustfmt::skip]\npub(crate) const TLDS: &[&str] = &[\n${righe.join("\n")}\n];\n`);
});
