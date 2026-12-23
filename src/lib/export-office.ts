/**
 * The one way to a DOCX or ODT file, for a single document and for a compiled
 * project: it loads the pictures and hands everything to the Rust writer, or
 * to the TypeScript one if that fails.
 */
import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/stores/app-store";
import type { DocNode, DocumentExportOptions } from "./export-document";
import { loadExportImages } from "./export-images";

export type OfficeFormat = "docx" | "odt";

export async function buildOfficeDocument(
  format: OfficeFormat,
  doc: DocNode,
  options: Omit<DocumentExportOptions, "images">,
): Promise<Uint8Array> {
  const withImages = { ...options, images: await loadExportImages(doc) };
  // On unless the hidden setting turns the format off.
  if (useAppStore.getState().settings.rustExport?.[format] !== false) {
    try {
      const body = requestBody(format, doc, withImages);
      return new Uint8Array(await invoke<ArrayBuffer>("export_document", body));
    } catch (err) {
      console.warn("The Rust writer could not export the document, trying the TypeScript one:", err);
    }
  }
  if (format === "odt") return (await import("./export-odt")).buildOdt(doc, withImages);
  return (await import("./export-docx")).buildDocx(doc, withImages);
}

/** One line of JSON, then the bytes of the pictures: see `export_document` in src-tauri. */
function requestBody(format: OfficeFormat, document: DocNode, options: DocumentExportOptions): Uint8Array<ArrayBuffer> {
  const { images: loaded, language, pageNumbers, ...rest } = options;
  const pictures = [...(loaded ?? [])].flatMap(([src, image]) => (image ? [{ src, ...image }] : []));
  const line = JSON.stringify({
    format,
    options: {
      ...rest,
      language: language === "disabled" ? undefined : language,
      pageNumbers: pageNumbers || undefined,
      created: new Date().toISOString().slice(0, 19),
    },
    images: pictures.map(({ data, ...picture }) => ({ ...picture, bytes: data.length })),
    document,
  });
  const json = new TextEncoder().encode(`${line}\n`);
  const body = new Uint8Array(pictures.reduce((size, { data }) => size + data.length, json.length));
  body.set(json);
  let at = json.length;
  for (const { data } of pictures) {
    body.set(data, at);
    at += data.length;
  }
  return body;
}
