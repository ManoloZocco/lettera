/**
 * Entrata vitest dell'oracolo TS per la scrittura del Markdown (`bun run oracolo:md`), su molti
 * documenti in un colpo solo: un solo processo vitest, un solo editor (serve a ricavare lo
 * schema), e per ogni documento le stesse funzioni dell'app (`getHTMLFromFragment` come
 * `editor.getHTML()`, poi `htmlToMarkdown` e `composeMarkdownFile`).
 *
 * Variabili d'ambiente:
 *  - `ORACOLO_MD_INGRESSO`: file JSON con un array di `{ doc, frontmatter? }`, dove `doc` è il
 *    JSON TipTap (`editor.getJSON()`);
 *  - `ORACOLO_MD_USCITA`: file JSON da scrivere, un elemento per documento: `{ md }`, oppure
 *    `{ errore }` se il documento non è valido per lo schema (`Node.check`). Con
 *    `ORACOLO_MD_HTML=1` c'è anche `html`, l'HTML da cui turndown parte (serve per capire un
 *    caso, non per il confronto).
 *
 * Il documento non passa da `setContent`: una transazione farebbe girare `TrailingNode` e
 * `FootnoteRenumber`, che cambiano il documento. Qui l'ingresso è esattamente quello che
 * riceve il Rust.
 */
import { Editor } from "@tiptap/core";
import { readFile, writeFile } from "node:fs/promises";
import { beforeAll, describe, expect, it } from "vitest";
import { createDocumentExtensions } from "@/components/editor/document-extensions";
import { documentHtml } from "@/lib/document-html";
import { composeMarkdownFile, htmlToMarkdown } from "@/lib/markdown";
import { preparaAmbiente } from "../golden/congela";

type Ingresso = { doc: unknown; frontmatter?: string };
type Uscita = { md: string; html?: string } | { errore: string };

describe("oracolo TS: scrittura del Markdown", () => {
  beforeAll(preparaAmbiente);

  it("converte i documenti dati", async () => {
    const ingresso = process.env.ORACOLO_MD_INGRESSO;
    const uscita = process.env.ORACOLO_MD_USCITA;
    if (!ingresso || !uscita) throw new Error("Servono ORACOLO_MD_INGRESSO e ORACOLO_MD_USCITA");
    const conHtml = process.env.ORACOLO_MD_HTML === "1";
    const documenti = JSON.parse(await readFile(ingresso, "utf8")) as Ingresso[];

    const editor = new Editor({ element: document.createElement("div"), extensions: createDocumentExtensions({ placeholder: "" }) });
    const risultati: Uscita[] = documenti.map(({ doc, frontmatter }, i) => {
      if (i % 1000 === 0) process.stderr.write(`oracolo md: ${i}/${documenti.length}, heap ${Math.round(process.memoryUsage().heapUsed / 1e6)} MB\n`);
      try {
        const nodo = editor.schema.nodeFromJSON(doc);
        nodo.check();
        const html = documentHtml(nodo);
        const md = composeMarkdownFile(htmlToMarkdown(html), frontmatter);
        return conHtml ? { md, html } : { md };
      } catch (e) {
        return { errore: e instanceof Error ? e.message : String(e) };
      }
    });
    editor.destroy();
    await writeFile(uscita, JSON.stringify(risultati));
    expect(risultati.length).toBe(documenti.length);
  }, 3_600_000);
});
