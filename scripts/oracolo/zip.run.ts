/**
 * Rigenera i pacchetti grezzi (DOCX e ODT, non normalizzati) che il test Rust della
 * normalizzazione legge: `crates/lettera-golden/tests/dati/<nome>/documento[-moderno]-{docx,odt}.zip`.
 * Si lancia con `bun run oracolo:zip`. Gli zip portano date e identificativi diversi a ogni
 * esportazione: rigenerarli cambia i file, ma non il risultato della normalizzazione. Il
 * romanzo si salta se i suoi pacchetti superano il tetto (`TETTO_BYTE`).
 */
import { mkdir, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { beforeAll, describe, expect, it } from "vitest";
import { elencaDocumenti, preparaAmbiente } from "../golden/congela";
import { zipGrezzi } from "./oracolo";

const DATI = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../crates/lettera-golden/tests/dati");
const ANCHE_MODERNO = new Set(["testo-italiano"]);
/** Un pacchetto più grande di così non entra nel repository. */
const TETTO_BYTE = 1_000_000;

describe("zip grezzi per il test Rust", () => {
  beforeAll(preparaAmbiente);

  it("li scrive", async () => {
    await rm(DATI, { recursive: true, force: true });
    let scritti = 0;
    for (const nome of elencaDocumenti()) {
      const zip = await zipGrezzi(nome, ANCHE_MODERNO.has(nome));
      const totale = [...zip.values()].reduce((s, z) => s + z.length, 0);
      if (totale > TETTO_BYTE) {
        console.log(`salto ${nome}: ${totale} byte oltre il tetto`);
        continue;
      }
      for (const [file, dati] of zip) {
        await mkdir(path.join(DATI, nome), { recursive: true });
        await writeFile(path.join(DATI, nome, file), dati);
        scritti++;
      }
    }
    expect(scritti).toBeGreaterThan(0);
  }, 600_000);
});
