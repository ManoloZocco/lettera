/**
 * Il solo pezzo che non è il codice dell'app: al posto dei comandi Tauri che
 * leggono e scrivono file (la WebView non c'è), le stesse operazioni sul disco di
 * Node, dentro una cartella virtuale. I documenti vedono `/golden/<nome>/…`,
 * quindi nessun percorso della macchina entra negli attesi.
 */
import { readFile, stat } from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const RADICE_VIRTUALE = "/golden";
export const CARTELLA_CORPUS = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../tests/golden");

/** Quello che l'app scrive o passa lungo la strada e che il corpus congela. */
export const registro = {
  /** Il Markdown che l'importazione di un DOCX/ODT/RTF ha prodotto. */
  markdownImportato: null as string | null,
  /** Le immagini che l'importazione ha salvato accanto al file, per percorso virtuale. */
  immaginiSalvate: new Map<string, Uint8Array>(),
};

function percorsoReale(virtuale: string): string {
  if (!virtuale.startsWith(`${RADICE_VIRTUALE}/`)) throw new Error(`File fuori dal corpus: ${virtuale}`);
  return path.join(CARTELLA_CORPUS, virtuale.slice(RADICE_VIRTUALE.length + 1));
}

const MIME: Record<string, string> = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", bmp: "image/bmp" };

/** Al posto di `@tauri-apps/plugin-fs`. */
export const pluginFs = {
  stat: async (p: string) => ({ size: (await stat(percorsoReale(p))).size }),
  readFile: async (p: string) => new Uint8Array(await readFile(percorsoReale(p))),
};

/**
 * Al posto di `invoke` di `@tauri-apps/api/core`: i comandi Rust che il corpus attraversa
 * (lettura di un testo, di un'immagine, scrittura delle immagini importate). Il resto del
 * codice (`@/lib/tauri` compreso) è quello dell'app. Un comando che qui non c'è è un errore:
 * vuol dire che il corpus ha toccato qualcosa che dipende dalla WebView.
 */
export async function invokeFinto(
  comando: string,
  args?: Record<string, unknown> | Uint8Array,
  opzioni?: { headers: { path: string } },
): Promise<unknown> {
  if (args instanceof Uint8Array) {
    if (comando !== "write_binary_file") throw new Error(`Comando Tauri non previsto nel congela: ${comando}`);
    registro.immaginiSalvate.set(decodeURIComponent(opzioni!.headers.path), args.slice());
    return undefined;
  }
  const percorso = String(args?.path ?? "");
  switch (comando) {
    case "read_file":
      return readFile(percorsoReale(percorso), "utf8");
    case "read_image_base64": {
      // Come Rust: un data URL, e un errore se il file non c'è o non è un'immagine.
      const ext = path.extname(percorso).slice(1).toLowerCase();
      const mime = MIME[ext];
      if (!mime) throw new Error(`Unsupported image format: ${ext}`);
      return `data:${mime};base64,${(await readFile(percorsoReale(percorso))).toString("base64")}`;
    }
    case "create_directory":
      return undefined;
    default:
      throw new Error(`Comando Tauri non previsto nel congela: ${comando}`);
  }
}
