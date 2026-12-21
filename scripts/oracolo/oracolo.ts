/**
 * L'oracolo TypeScript: l'uscita della pipeline di oggi per un documento del corpus e
 * un'operazione. Nessun codice di conversione nuovo: ogni passo è una funzione dell'app, le
 * stesse che usa `scripts/golden/congela.ts` (da cui si importano `apri`, `creaEditor` e
 * `assesta`). Come nel congela, tutto quello che segue `doc.json` parte dall'editor assestato.
 *
 * Operazioni (`OPERAZIONI`):
 *  - `apri`: `doc.json`, il JSON TipTap dopo l'apertura, e `doc-assestato.json` se la prima
 *    transazione lo cambia (vedi `assesta` in congela.ts); per i documenti Office anche
 *    `importato.md` e `importato-immagini/`;
 *  - `salva-md`: `documento.md`, la Markdown che l'app salva, e quello che serve alla strada Rust
 *    per rifarlo: `ingresso.json` (il JSON dell'editor assestato) e `frontmatter.txt` (se c'è);
 *  - `esporta-html`: `documento.html`;
 *  - `esporta-docx`, `esporta-odt`: `documento.zip` (il pacchetto grezzo, com'esce da
 *    `exportDocx`/`exportOdt`) e `normalizzato/…` (lo stesso, normalizzato da `normalizza.ts`);
 *    `esporta-odt` dà anche quello che serve alla strada Rust per rifarlo: `ingresso.json` e
 *    `opzioni.json` (le opzioni dell'esportazione, con le immagini già lette).
 */
import type { Editor } from "@tiptap/core";
import { composeMarkdownFile, htmlToMarkdown } from "@/lib/markdown";
import { Buffer } from "node:buffer";
import { exportDocx, exportHtml, exportOdt } from "@/lib/export";
import type { DocNode } from "@/lib/export-document";
import { loadExportImages } from "@/lib/export-images";
import { useAppStore, type DocxStyle } from "@/stores/app-store";
import { apri, assesta, creaEditor, jsonDi, type File } from "../golden/congela";
import { normalizzaPacchetto } from "../golden/normalizza";

export const OPERAZIONI = ["apri", "salva-md", "esporta-html", "esporta-docx", "esporta-odt"] as const;
export type Operazione = (typeof OPERAZIONI)[number];

/** Le opzioni che `exportOdt` passa a `buildOdt`, in JSON, con le immagini in esadecimale. */
async function opzioniOdt(editor: Editor, titolo: string, stile: DocxStyle): Promise<string> {
  const { settings, projectManifest } = useAppStore.getState();
  const images = Object.fromEntries(
    [...(await loadExportImages(editor.getJSON() as DocNode))].map(([src, i]) => [
      src,
      i && { type: i.type, width: i.width, height: i.height, hex: Buffer.from(i.data).toString("hex") },
    ]),
  );
  const variables = projectManifest?.compileConfig?.variables ?? {};
  return JSON.stringify({ title: titolo, style: stile, language: settings.spellcheckLanguage, variables, images });
}

export async function eseguiOperazione(nome: string, operazione: Operazione, stile: DocxStyle = "classic"): Promise<File[]> {
  const { html, frontmatter, importati } = await apri(nome);
  const editor = creaEditor(html);
  const docJson = jsonDi(editor);
  assesta(editor);
  try {
    switch (operazione) {
      case "apri": {
        const assestato = jsonDi(editor);
        return [
          ...importati,
          { percorso: "doc.json", contenuto: docJson },
          ...(assestato === docJson ? [] : [{ percorso: "doc-assestato.json", contenuto: assestato }]),
        ];
      }
      case "salva-md":
        return [
          { percorso: "documento.md", contenuto: composeMarkdownFile(htmlToMarkdown(editor.getHTML()), frontmatter) },
          { percorso: "ingresso.json", contenuto: jsonDi(editor) },
          ...(frontmatter ? [{ percorso: "frontmatter.txt", contenuto: frontmatter }] : []),
        ];
      case "esporta-html":
        return [{ percorso: "documento.html", contenuto: exportHtml(editor, nome) }];
      case "esporta-docx":
      case "esporta-odt": {
        const zip = operazione === "esporta-docx" ? await exportDocx(editor, nome, stile) : await exportOdt(editor, nome, stile);
        const normalizzato = (await normalizzaPacchetto(zip)).map((v) => ({ percorso: `normalizzato/${v.percorso}`, contenuto: v.contenuto }));
        const rifacimento =
          operazione === "esporta-odt"
            ? [
                { percorso: "ingresso.json", contenuto: jsonDi(editor) },
                { percorso: "opzioni.json", contenuto: await opzioniOdt(editor, nome, stile) },
              ]
            : [];
        return [{ percorso: "documento.zip", contenuto: zip }, ...normalizzato, ...rifacimento];
      }
    }
  } finally {
    editor.destroy();
  }
}

/** I pacchetti grezzi che il test Rust della normalizzazione legge: nome del file → zip. */
export async function zipGrezzi(nome: string, anche_moderno: boolean): Promise<Map<string, Uint8Array>> {
  const { html } = await apri(nome);
  const editor = creaEditor(html);
  assesta(editor);
  const zip = new Map<string, Uint8Array>();
  const stili: [DocxStyle, string][] = [["classic", ""]];
  if (anche_moderno) stili.push(["modern", "-moderno"]);
  for (const [stile, suffisso] of stili) {
    zip.set(`documento${suffisso}-docx.zip`, await exportDocx(editor, nome, stile));
    zip.set(`documento${suffisso}-odt.zip`, await exportOdt(editor, nome, stile));
  }
  editor.destroy();
  return zip;
}
