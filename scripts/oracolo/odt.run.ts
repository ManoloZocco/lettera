// @vitest-environment jsdom
/**
 * Entrata vitest dell'oracolo TS per la scrittura dell'ODT (`bun run oracolo:odt`): la `buildOdt`
 * dell'app su molti documenti e opzioni in un colpo solo.
 *
 * Variabili d'ambiente:
 *  - `ORACOLO_ODT_INGRESSO`: file JSON con un array di `{ doc, options }`: il JSON TipTap e le
 *    `DocumentExportOptions`, con `images` come `{ src: { type, width, height, hex } | null }` e
 *    `created`, l'ora che `meta.xml` deve portare;
 *  - `ORACOLO_ODT_USCITA`: file JSON da scrivere, un elemento per documento: `{ zip }` (il
 *    pacchetto in esadecimale), oppure `{ errore }` se l'esportazione fallisce.
 *
 * Un difetto di JSZip 3.10.2 non è riprodotto dal Rust, e qui viene tolto di mezzo: le stringhe
 * sono codificate in UTF-8 a blocchi di 16384 unità UTF-16, e un carattere fuori dal BMP a cavallo
 * di due blocchi si rompe (U+FFFD in Node; nella WebView due surrogati codificati a parte, cioè
 * UTF-8 non valido, e LibreOffice non apre il file). Per questo le parti arrivano a JSZip già
 * codificate, tutte intere.
 */
import { Buffer } from "node:buffer";
import { readFile, writeFile } from "node:fs/promises";
import JSZip from "jszip";
import { describe, expect, it, vi } from "vitest";
import type { DocNode, DocumentExportOptions } from "@/lib/export-document";
import type { EmbeddableImageType, ExportImage } from "@/lib/export-images";
import { buildOdt } from "@/lib/export-odt";

type Immagine = { type: EmbeddableImageType; width: number; height: number; hex: string };
type Ingresso = {
  doc: DocNode;
  options: Omit<DocumentExportOptions, "images"> & { images?: Record<string, Immagine | null>; created: string };
};

const aggiungi = JSZip.prototype.file as (this: JSZip, ...args: unknown[]) => unknown;
JSZip.prototype.file = function (this: JSZip, nome: unknown, dati?: unknown, opzioni?: unknown) {
  return aggiungi.call(this, nome, typeof dati === "string" ? new TextEncoder().encode(dati) : dati, opzioni);
} as typeof JSZip.prototype.file;

describe("oracolo TS: scrittura dell'ODT", () => {
  it("esporta i documenti dati", async () => {
    const ingresso = process.env.ORACOLO_ODT_INGRESSO;
    const uscita = process.env.ORACOLO_ODT_USCITA;
    if (!ingresso || !uscita) throw new Error("Servono ORACOLO_ODT_INGRESSO e ORACOLO_ODT_USCITA");
    const casi = JSON.parse(await readFile(ingresso, "utf8")) as Ingresso[];

    vi.useFakeTimers({ toFake: ["Date"] });
    const risultati: ({ zip: string } | { errore: string })[] = [];
    for (const { doc, options } of casi) {
      const { images, created, ...resto } = options;
      const mappa = new Map<string, ExportImage | null>(
        Object.entries(images ?? {}).map(([src, i]) => [
          src,
          i && { type: i.type, width: i.width, height: i.height, data: new Uint8Array(Buffer.from(i.hex, "hex")) },
        ]),
      );
      vi.setSystemTime(new Date(`${created}Z`));
      try {
        const zip = await buildOdt(doc, { ...resto, images: mappa });
        risultati.push({ zip: Buffer.from(zip).toString("hex") });
      } catch (e) {
        risultati.push({ errore: e instanceof Error ? e.message : String(e) });
      }
    }
    vi.useRealTimers();
    await writeFile(uscita, JSON.stringify(risultati));
    expect(risultati.length).toBe(casi.length);
  }, 3_600_000);
});
