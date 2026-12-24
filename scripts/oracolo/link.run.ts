// @vitest-environment jsdom
/**
 * Entrata vitest dell'oracolo degli indirizzi: testi casuali e gli indirizzi che ci trova linkifyjs, come li chiede
 * l'app, e le formule senza dollari che ci trova l'app. Si lancia con `sh scripts/oracolo/link.sh <seme> <testi>`.
 */
import { writeFileSync } from "node:fs";
import { find } from "linkifyjs";
import { it } from "vitest";
import { findBareLatexRuns } from "@/lib/bare-latex";
import * as C from "./doc.casuali";

const PEZZI = [
  "http", "https", "ftp", "mailto", "file", "localhost", "HTTP", "a", "b1", "1", "22", "www", "esempio", "perché", "è", "città1", "日本",
  "it", "com", "IT", "рф", "museum", "md", "co", "uk", ".", ".", ".", ":", "/", "/", "//", "://", "://", "?", "#", "@", "@", "-", "--", "_", "~",
  "%20", "&", "=", "+", "'", "\"", ",", ";", "!", "(", ")", "[", "]", "{", "}", "<", ">", "«", "»", "’", "…", "😀", " ", "\n", "*", "|", "\\", "^", "$",
  "$$", " ", " ", "E", "AD", "CO", "=", "\\times", "Δ", "×", "_{2}", "^{a", "x_", "_f", "2021",
];

it("scrive i testi", () => {
  const r = C.generatore(Number(process.env.ORACOLO_LINK_SEME ?? 1));
  const righe = Array.from({ length: Number(process.env.ORACOLO_LINK_NUMERO ?? 1000) }, () => {
    const testo = Array.from({ length: 1 + C.intero(r, 12) }, () => C.uno(r, PEZZI)).join("")
      // Dopo l'inizio di un dominio non latino, linkifyjs prende con sé anche una lettera latina («рфl|ocalhost»).
      .replace(/([^\0-\x7f])(?=[a-z])/gi, (c) => (/\p{L}/u.test(c) ? `${c} ` : c))
      // Per linkifyjs anche le cifre sono emoji: dopo una vera, si perdono dentro di lei.
      .replace(/😀(?=[0-9#*])/g, "😀 ");
    return JSON.stringify({ text: testo, found: find(testo).map((l) => [l.start, l.end, l.href]), latex: findBareLatexRuns(testo).map((f) => [f.index, f.index + f.text.length]) });
  });
  writeFileSync(process.env.ORACOLO_LINK_USCITA ?? "target/oracolo-link.jsonl", righe.join("\n") + "\n");
});
