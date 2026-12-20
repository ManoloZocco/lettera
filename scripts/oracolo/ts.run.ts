/**
 * Entrata vitest dell'oracolo TS (`bun run oracolo:ts`), per UN documento e UN'operazione,
 * dati con variabili d'ambiente (vitest non passa argomenti allo script):
 *  - `ORACOLO_SORGENTE`: percorso di `tests/golden/<nome>/sorgente.*`;
 *  - `ORACOLO_OPERAZIONE`: una di `OPERAZIONI` (oracolo.ts);
 *  - `ORACOLO_USCITA`: cartella dove scrivere l'uscita (si svuota prima);
 *  - `ORACOLO_STILE`: `classic` (predefinito) o `modern`, per le esportazioni Word e OpenDocument.
 * Di solito lo lancia `confronta` (crates/lettera-golden), non a mano.
 */
import { mkdir, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { beforeAll, describe, expect, it } from "vitest";
import { preparaAmbiente } from "../golden/congela";
import type { DocxStyle } from "@/stores/app-store";
import { eseguiOperazione, OPERAZIONI, type Operazione } from "./oracolo";

describe("oracolo TS", () => {
  beforeAll(preparaAmbiente);

  it("esegue l'operazione richiesta", async () => {
    const sorgente = process.env.ORACOLO_SORGENTE;
    const operazione = process.env.ORACOLO_OPERAZIONE as Operazione | undefined;
    const uscita = process.env.ORACOLO_USCITA;
    if (!sorgente || !operazione || !uscita) throw new Error("Servono ORACOLO_SORGENTE, ORACOLO_OPERAZIONE e ORACOLO_USCITA");
    if (!OPERAZIONI.includes(operazione)) throw new Error(`Operazione sconosciuta: ${operazione} (valide: ${OPERAZIONI.join(", ")})`);
    const nome = path.basename(path.dirname(path.resolve(sorgente)));
    const stile = (process.env.ORACOLO_STILE ?? "classic") as DocxStyle;

    const file = await eseguiOperazione(nome, operazione, stile);
    await rm(uscita, { recursive: true, force: true });
    for (const { percorso, contenuto } of file) {
      const destinazione = path.join(uscita, percorso);
      await mkdir(path.dirname(destinazione), { recursive: true });
      await writeFile(destinazione, contenuto);
    }
    expect(file.length).toBeGreaterThan(0);
  }, 600_000);
});
