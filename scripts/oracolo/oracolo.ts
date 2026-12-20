/**
 * L'oracolo TypeScript: l'uscita della pipeline di oggi per un documento del corpus e
 * un'operazione. Nessun codice di conversione nuovo: ogni passo è una funzione dell'app, le
 * stesse che usa `scripts/golden/congela.ts` (da cui si importano `apri` e `creaEditor`).
 *
 * Operazioni (`OPERAZIONI`):
 *  - `apri`: `doc.json`, il JSON TipTap dopo l'apertura (per i documenti Office anche
 *    `importato.md` e `importato-immagini/`);
 *  - `salva-md`: `documento.md`, la Markdown che l'app salva;
 *  - `esporta-html`: `documento.html`;
 *  - `esporta-docx`, `esporta-odt`: `documento.zip` (il pacchetto grezzo, com'esce da
 *    `exportDocx`/`exportOdt`) e `normalizzato/…` (lo stesso, normalizzato da `normalizza.ts`).
 */
import type { Editor } from "@tiptap/core";
import { composeMarkdownFile, htmlToMarkdown } from "@/lib/markdown";
import { exportDocx, exportHtml, exportOdt } from "@/lib/export";
import type { DocxStyle } from "@/stores/app-store";
import { apri, creaEditor, type File } from "../golden/congela";
import { normalizzaPacchetto } from "../golden/normalizza";

export const OPERAZIONI = ["apri", "salva-md", "esporta-html", "esporta-docx", "esporta-odt"] as const;
export type Operazione = (typeof OPERAZIONI)[number];

/**
 * Gli stessi passi che il congela fa sull'editor prima di esportare in Word e OpenDocument
 * (JSON, Markdown, HTML). Non sono inutili: l'editor di TipTap cambia dopo il primo uso (a fine
 * documento compare un paragrafo vuoto dopo un blocco di codice), e gli attesi sono fatti così.
 * Senza, i pacchetti grezzi non darebbero gli attesi.
 */
function comeNelCongela(editor: Editor, nome: string, frontmatter: string | undefined): void {
  editor.getJSON();
  composeMarkdownFile(htmlToMarkdown(editor.getHTML()), frontmatter);
  exportHtml(editor, nome);
}

/**
 * Lascia girare i timer: l'editor di TipTap si assesta poco dopo la creazione (vedi sopra). Nel
 * congela il primo export (il DOCX classico) parte prima, e fra un export e l'altro passano i
 * timer di JSZip (`normalizzaPacchetto`): quindi tutti gli export tranne il primo vedono
 * l'editor assestato. Qui lo stesso, con una pausa esplicita.
 */
const assesta = () => new Promise<void>((r) => setTimeout(r, 50));

export async function eseguiOperazione(nome: string, operazione: Operazione, stile: DocxStyle = "classic"): Promise<File[]> {
  const { html, frontmatter, importati } = await apri(nome);
  const editor = creaEditor(html);
  comeNelCongela(editor, nome, frontmatter);
  try {
    switch (operazione) {
      case "apri":
        return [...importati, { percorso: "doc.json", contenuto: JSON.stringify(editor.getJSON(), null, 2) + "\n" }];
      case "salva-md":
        return [{ percorso: "documento.md", contenuto: composeMarkdownFile(htmlToMarkdown(editor.getHTML()), frontmatter) }];
      case "esporta-html":
        return [{ percorso: "documento.html", contenuto: exportHtml(editor, nome) }];
      case "esporta-docx":
      case "esporta-odt": {
        if (operazione === "esporta-odt") await assesta();
        const zip = operazione === "esporta-docx" ? await exportDocx(editor, nome, stile) : await exportOdt(editor, nome, stile);
        const normalizzato = (await normalizzaPacchetto(zip)).map((v) => ({ percorso: `normalizzato/${v.percorso}`, contenuto: v.contenuto }));
        return [{ percorso: "documento.zip", contenuto: zip }, ...normalizzato];
      }
    }
  } finally {
    editor.destroy();
  }
}

/** I pacchetti grezzi che il test Rust della normalizzazione legge: nome del file → zip. */
export async function zipGrezzi(nome: string, anche_moderno: boolean): Promise<Map<string, Uint8Array>> {
  const { html, frontmatter } = await apri(nome);
  const editor = creaEditor(html);
  comeNelCongela(editor, nome, frontmatter);
  const zip = new Map<string, Uint8Array>();
  const stili: [DocxStyle, string][] = [["classic", ""]];
  if (anche_moderno) stili.push(["modern", "-moderno"]);
  for (const [stile, suffisso] of stili) {
    if (suffisso !== "") await assesta();
    zip.set(`documento${suffisso}-docx.zip`, await exportDocx(editor, nome, stile));
    await assesta();
    zip.set(`documento${suffisso}-odt.zip`, await exportOdt(editor, nome, stile));
  }
  editor.destroy();
  return zip;
}
