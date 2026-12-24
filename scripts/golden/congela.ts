/**
 * Congela il corpus golden: per ogni documento di `tests/golden/<nome>/` lo
 * apre come lo apre l'app, ne salva il JSON TipTap e ogni esportazione che
 * l'app offre, in `attesi/`. Non c'è codice di conversione qui: ogni passo è
 * una funzione dell'app (`markdownToRichTab`, `openImportedFile`, l'Editor con
 * `createDocumentExtensions`, `exportHtml`, `exportDocx`, `exportOdt`,
 * `htmlToMarkdown`). Quello che fa questo file è scegliere i documenti, e
 * scrivere il risultato.
 *
 * Si lancia con `bun run golden:congela` (vedi vitest.config.ts: il congela
 * riscrive gli attesi, quindi non fa parte di `bun run test`).
 *
 * Gli attesi di ogni documento:
 *  - `doc.json`: il JSON TipTap dopo l'apertura, cioè quello che l'editor riceve;
 *  - `doc-assestato.json`: il JSON dopo la prima transazione dell'editor (vedi `assesta`), solo
 *    quando differisce da `doc.json`. Gli attesi che seguono partono tutti da qui;
 *  - `documento.md`: la Markdown che l'app salva (frontmatter compreso);
 *  - `documento.html`: l'esportazione HTML;
 *  - `documento-docx/`, `documento-odt/`: l'esportazione Word e OpenDocument, scompattata
 *    e normalizzata (vedi normalizza.ts); `-moderno` è lo stesso con lo stile «moderno»;
 *  - per i documenti Office, anche `importato.md` (la Markdown che l'importazione
 *    produce) e `importato-immagini/` (le immagini che salva accanto al file).
 *
 * Non c'è l'esportazione PDF: stampa dalla WebView (`print_page` nativo).
 */
import { Editor } from "@tiptap/core";
import { existsSync, readdirSync } from "node:fs";
import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import path from "node:path";
import { vi } from "vitest";
import { createDocumentExtensions } from "@/components/editor/document-extensions";
import { exportDocx, exportHtml, exportOdt } from "@/lib/export";
import { openImportedFile } from "@/lib/import";
import { composeMarkdownFile, htmlToMarkdown, markdownToRichTab } from "@/lib/markdown";
import { useAppStore, type DocxStyle } from "@/stores/app-store";
import { CARTELLA_CORPUS, RADICE_VIRTUALE, registro } from "./finti";
import { normalizzaPacchetto, type VocePacchetto } from "./normalizza";

const SORGENTI = ["sorgente.md", "sorgente.docx", "sorgente.odt", "sorgente.rtf"];

/** I documenti esportati anche con lo stile «moderno» (basta uno: cambia solo il preset). */
const ANCHE_MODERNO = new Set(["testo-italiano"]);

/** Un file da scrivere in `attesi/`, con il percorso relativo. */
export type File = { percorso: string; contenuto: string | Uint8Array };

export function elencaDocumenti(): string[] {
  return readdirSync(CARTELLA_CORPUS, { withFileTypes: true })
    .filter((d) => d.isDirectory() && SORGENTI.some((s) => existsSync(path.join(CARTELLA_CORPUS, d.name, s))))
    .map((d) => d.name)
    .sort();
}

/** L'app com'è per chi scrive in italiano, e senza rete (i test non scaricano immagini). */
export function preparaAmbiente(): void {
  useAppStore.getState().setSpellcheckLanguage("it");
  // Gli attesi e l'oracolo sono quelli del TypeScript: il Rust si confronta con loro.
  const spento = { docx: false, odt: false, rtf: false };
  useAppStore.setState((s) => ({ settings: { ...s.settings, rustImport: spento, rustExport: spento, rustMarkdown: { read: false, write: false } } }));
  vi.stubGlobal("fetch", () => Promise.reject(new Error("rete spenta")));
}

/** Apre il sorgente come l'app: l'HTML che finisce nell'editor, e il frontmatter messo da parte. */
export async function apri(nome: string): Promise<{ html: string; frontmatter?: string; importati: File[] }> {
  const cartella = path.join(CARTELLA_CORPUS, nome);
  const sorgente = SORGENTI.find((s) => existsSync(path.join(cartella, s)))!;
  const virtuale = `${RADICE_VIRTUALE}/${nome}/${sorgente}`;

  if (sorgente === "sorgente.md") {
    const { content, frontmatter } = markdownToRichTab(await readFile(path.join(cartella, sorgente), "utf8"), virtuale);
    return { html: content, frontmatter, importati: [] };
  }

  // DOCX, ODT, RTF: il flusso di «Apri» (`openImportedFile`) apre una scheda nuova, ma non
  // più di una ogni 200 ms (`newFile`), e ne legge il contenuto dallo store.
  await new Promise((r) => setTimeout(r, 250));
  registro.markdownImportato = null;
  registro.immaginiSalvate.clear();
  await openImportedFile(virtuale, (chiave) => chiave);
  const html = useAppStore.getState().fileContent;
  if (html === null || registro.markdownImportato === null) throw new Error(`Importazione fallita: ${nome}`);
  const importati: File[] = [{ percorso: "importato.md", contenuto: registro.markdownImportato }];
  for (const [percorso, dati] of [...registro.immaginiSalvate].sort(([a], [b]) => (a < b ? -1 : 1))) {
    importati.push({ percorso: `importato-immagini/${path.posix.basename(percorso)}`, contenuto: dati });
  }
  return { html, importati };
}

function comeFile(cartella: string, voci: VocePacchetto[]): File[] {
  return voci.map((v) => ({ percorso: `${cartella}/${v.percorso}`, contenuto: v.contenuto }));
}

/** L'editor del documento, con le stesse estensioni dell'app (TipTapEditor.tsx). */
export function creaEditor(html: string): Editor {
  return new Editor({
    element: document.createElement("div"),
    extensions: createDocumentExtensions({ placeholder: "" }),
    content: html,
  });
}

/**
 * La prima transazione dell'editor, come quella del focus che l'app fa all'apertura del
 * documento (`TipTapEditor.tsx`). Alla prima transazione `TrailingNode` (nello StarterKit di
 * TipTap) aggiunge un paragrafo vuoto in fondo se l'ultimo blocco non è un paragrafo: un
 * blocco di codice, una lista, le note. Nell'app ogni salvataggio ed esportazione vede
 * l'editor dopo questo passo. Senza, gli attesi dipenderebbero da transazioni casuali: il
 * caricamento dell'evidenziazione del codice (`code-highlight.ts`) ne fa una, ma solo per il
 * primo documento con un blocco di codice, e solo dopo un giro dell'event loop.
 */
export function assesta(editor: Editor): void {
  editor.view.dispatch(editor.state.tr);
}

/** Il JSON TipTap dell'editor, come lo scrive il corpus. */
export const jsonDi = (editor: Editor): string => JSON.stringify(editor.getJSON(), null, 2) + "\n";

/** Congela un documento: ne riscrive la cartella `attesi/`. Restituisce quanti file ha scritto. */
export async function congelaDocumento(nome: string): Promise<number> {
  const { html, frontmatter, importati } = await apri(nome);

  const editor = creaEditor(html);
  const docJson = jsonDi(editor);
  assesta(editor);
  const assestato = jsonDi(editor);

  const file: File[] = [
    ...importati,
    { percorso: "doc.json", contenuto: docJson },
    ...(assestato === docJson ? [] : [{ percorso: "doc-assestato.json", contenuto: assestato }]),
    { percorso: "documento.md", contenuto: composeMarkdownFile(htmlToMarkdown(editor.getHTML()), frontmatter) },
    { percorso: "documento.html", contenuto: await exportHtml(editor, nome) },
  ];
  const stili: [DocxStyle, string][] = [["classic", ""]];
  if (ANCHE_MODERNO.has(nome)) stili.push(["modern", "-moderno"]);
  for (const [stile, suffisso] of stili) {
    file.push(...comeFile(`documento${suffisso}-docx`, await normalizzaPacchetto(await exportDocx(editor, nome, stile))));
    file.push(...comeFile(`documento${suffisso}-odt`, await normalizzaPacchetto(await exportOdt(editor, nome, stile))));
  }
  editor.destroy();

  const attesi = path.join(CARTELLA_CORPUS, nome, "attesi");
  await rm(attesi, { recursive: true, force: true });
  for (const { percorso, contenuto } of file) {
    const destinazione = path.join(attesi, percorso);
    await mkdir(path.dirname(destinazione), { recursive: true });
    await writeFile(destinazione, contenuto);
  }
  return file.length;
}
