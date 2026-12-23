import { invoke } from "@tauri-apps/api/core";
import type { JSONContent } from "@tiptap/core";
import { exportJsonToHtml } from "@/lib/export-schema";
import { toLocalFileUrl } from "@/lib/local-file-url";
import { IMPORT_EXTENSIONS, type ImportExtension } from "@/lib/document-formats";
import { getExtension, getFolderPath, joinPath } from "@/lib/path-utils";

export interface RustImport {
  /** The document for the editor, and the HTML that the tab keeps for it. */
  parsedDoc: { html: string; json: Record<string, unknown> };
  /** What could not be kept: `import.lost.<kind>` says it to the user. */
  warnings: { kind: string; count?: number }[];
}

/** The errors of `import_document` that say something to the user. After any other one, TypeScript has a try. */
const FINAL_ERRORS = ["ENCRYPTED", "FILE_TOO_LARGE"];

/** Whether the Rust reader takes this file: yes, unless the hidden setting `rustImport` turns its format off. */
export function usesRustImport(
  path: string,
  enabled: Partial<Record<ImportExtension, boolean>> | undefined,
): boolean {
  const extension = getExtension(path) as ImportExtension;
  return IMPORT_EXTENSIONS.includes(extension) && enabled?.[extension] !== false;
}

/**
 * Reads an RTF, ODT or DOCX file with the Rust reader, which also writes its
 * pictures next to it. Returns null if it cannot: the caller falls back to the
 * TypeScript importer. Throws the errors that the user has to know about.
 */
export async function importWithRust(path: string): Promise<RustImport | null> {
  try {
    const bytes = await invoke<ArrayBuffer>("import_document", { path });
    const { assetsFolder, warnings, document } = JSON.parse(new TextDecoder().decode(bytes)) as {
      assetsFolder: string;
      warnings: RustImport["warnings"];
      document: JSONContent;
    };
    placeImages(document, getFolderPath(path), assetsFolder);
    return { parsedDoc: { html: exportJsonToHtml(document), json: document }, warnings };
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    if (FINAL_ERRORS.includes(message)) throw new Error(message);
    console.warn("The Rust reader could not import the file, trying the TypeScript one:", err);
    return null;
  }
}

/**
 * The document has only the names of its pictures: this makes them visible now,
 * and relative to the folder of the file in the Markdown that will be saved.
 */
function placeImages(node: JSONContent, folder: string, assetsFolder: string): void {
  if (node.type === "image" && node.attrs) {
    const name = String(node.attrs.src);
    node.attrs.relativeSrc = `${assetsFolder}/${name}`;
    node.attrs.src = toLocalFileUrl(joinPath(folder, assetsFolder, name));
  }
  for (const child of node.content ?? []) placeImages(child, folder, assetsFolder);
}
