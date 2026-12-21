// @vitest-environment jsdom
/**
 * Entrata vitest dell'oracolo TS per la scrittura del DOCX (`bun run oracolo:docx`): la `buildDocx`
 * dell'app su molti documenti e opzioni in un colpo solo.
 *
 * Variabili d'ambiente:
 *  - `ORACOLO_DOCX_INGRESSO`: file JSON con un array di `{ doc, options }`: il JSON TipTap e le
 *    `DocumentExportOptions`, con `images` come `{ src: { type, width, height, hex } | null }` e
 *    `created`, l'ora che `core.xml` deve portare;
 *  - `ORACOLO_DOCX_USCITA`: file JSON da scrivere, un elemento per documento: `{ zip, docPr }` (il
 *    pacchetto in esadecimale), oppure `{ errore }` se l'esportazione fallisce.
 *
 * `docPr`: la libreria `docx` numera i disegni (`wp:docPr id`) con un contatore che vale per tutta la
 * sessione, non per il file. Qui si dice quanti ne sono già stati usati prima di ogni documento, e chi
 * confronta li sottrae; il Rust riparte da 1 a ogni file, come un'app appena aperta.
 */
import { Buffer } from "node:buffer";
import { readFile, writeFile } from "node:fs/promises";
import { docPropertiesUniqueNumericId } from "docx";
import { describe, expect, it, vi } from "vitest";
import type { DocNode, DocumentExportOptions } from "@/lib/export-document";
import type { EmbeddableImageType, ExportImage } from "@/lib/export-images";
import { buildDocx } from "@/lib/export-docx";

type Immagine = { type: EmbeddableImageType; width: number; height: number; hex: string };
type Ingresso = {
  doc: DocNode;
  options: Omit<DocumentExportOptions, "images"> & { images?: Record<string, Immagine | null>; created: string };
};

describe("oracolo TS: scrittura del DOCX", () => {
  it("esporta i documenti dati", async () => {
    const ingresso = process.env.ORACOLO_DOCX_INGRESSO;
    const uscita = process.env.ORACOLO_DOCX_USCITA;
    if (!ingresso || !uscita) throw new Error("Servono ORACOLO_DOCX_INGRESSO e ORACOLO_DOCX_USCITA");
    const casi = JSON.parse(await readFile(ingresso, "utf8")) as Ingresso[];

    vi.useFakeTimers({ toFake: ["Date"] });
    const risultati: ({ zip: string; docPr: number } | { errore: string })[] = [];
    for (const { doc, options } of casi) {
      const { images, created, ...resto } = options;
      const mappa = new Map<string, ExportImage | null>(
        Object.entries(images ?? {}).map(([src, i]) => [
          src,
          i && { type: i.type, width: i.width, height: i.height, data: new Uint8Array(Buffer.from(i.hex, "hex")) },
        ]),
      );
      vi.setSystemTime(new Date(`${created}Z`));
      // Consuma un identificativo: il primo disegno del documento avrà il successivo.
      const docPr = docPropertiesUniqueNumericId();
      try {
        const zip = await buildDocx(doc, { ...resto, images: mappa });
        risultati.push({ zip: Buffer.from(zip).toString("hex"), docPr });
      } catch (e) {
        risultati.push({ errore: e instanceof Error ? e.message : String(e) });
      }
    }
    vi.useRealTimers();
    await writeFile(uscita, JSON.stringify(risultati));
    expect(risultati.length).toBe(casi.length);
  }, 3_600_000);
});
