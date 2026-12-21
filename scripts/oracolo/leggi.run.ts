/**
 * Entrata vitest dell'oracolo TS per la lettura del Markdown (`bun run oracolo:leggi`), fino
 * all'HTML: per ogni Markdown dato, la stringa che `marked.parse` dà con le estensioni di Lettera
 * (le registra l'import di `@/lib/markdown`, come nell'app). È la prima metà della lettura
 * (task 5a): niente DOMPurify, niente DOMParser.
 *
 * Variabili d'ambiente:
 *  - `ORACOLO_LEGGI_INGRESSO`: file JSON con un array di stringhe (i Markdown);
 *  - `ORACOLO_LEGGI_USCITA`: file JSON da scrivere, un elemento per Markdown: `{ html }`, oppure
 *    `{ errore }` se `marked` lancia un'eccezione.
 *
 * L'indice delle note si azzera in `markdownToHtml`, non in `marked.parse`: prima di ogni
 * documento si chiama `markdownToHtml("x")`, come fa l'app prima di ogni apertura.
 *
 * Una stringa JavaScript può contenere mezzi surrogati (`marked` taglia per unità UTF-16), che
 * il JSON non porta senza escape e il Rust non rappresenta: l'uscita li dà come U+FFFD, e il
 * lato Rust fa lo stesso (`String::from_utf16_lossy`).
 */
import { marked } from "marked";
import { readFile, writeFile } from "node:fs/promises";
import { beforeAll, describe, expect, it } from "vitest";
import { markdownToHtml } from "@/lib/markdown";
import { preparaAmbiente } from "../golden/congela";

type Uscita = { html: string } | { errore: string };

describe("oracolo TS: lettura del Markdown fino all'HTML", () => {
  beforeAll(preparaAmbiente);

  it("converte i Markdown dati", async () => {
    const ingresso = process.env.ORACOLO_LEGGI_INGRESSO;
    const uscita = process.env.ORACOLO_LEGGI_USCITA;
    if (!ingresso || !uscita) throw new Error("Servono ORACOLO_LEGGI_INGRESSO e ORACOLO_LEGGI_USCITA");
    const documenti = JSON.parse(await readFile(ingresso, "utf8")) as string[];

    const risultati: Uscita[] = documenti.map((md, i) => {
      if (i % 2000 === 0) process.stderr.write(`oracolo leggi: ${i}/${documenti.length}\n`);
      try {
        markdownToHtml("x");
        return { html: (marked.parse(md, { async: false }) as string).toWellFormed() };
      } catch (e) {
        return { errore: e instanceof Error ? e.message : String(e) };
      }
    });
    await writeFile(uscita, JSON.stringify(risultati));
    expect(risultati.length).toBe(documenti.length);
  }, 3_600_000);
});
