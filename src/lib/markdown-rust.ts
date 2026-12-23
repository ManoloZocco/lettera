import { invoke } from "@tauri-apps/api/core";
import type { JSONContent } from "@tiptap/core";
import { composeMarkdownFile, extractFrontmatter, htmlToMarkdown, isMarkdownContent, markdownToRichTab, resolveImagePaths, sanitizeStoredHtml } from "@/lib/markdown";
import { getFolderPath } from "@/lib/path-utils";
import { useAppStore, type Tab } from "@/stores/app-store";

/** A document in the two forms the app has of it: `json` is missing when nobody holds it for this very `html`. */
export interface DocumentSource {
  html: string;
  json?: Record<string, unknown>;
}

/** A novel takes some tens of ms. A save that never ends would hold up all the next ones of its file. */
const MAX_CONVERSION_MS = 5_000;

function withinTime<T>(conversion: Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout>;
  const late = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error("no answer in time")), MAX_CONVERSION_MS);
  });
  return Promise.race([conversion, late]).finally(() => clearTimeout(timer));
}

/**
 * The text of the Markdown file for a document. The Rust writer makes it, off
 * the main thread; the TypeScript one steps in if Rust cannot, if the JSON of
 * the document is not at hand, or if the hidden setting `rustMarkdown` says so.
 */
export async function documentToMarkdownFile({ html, json }: DocumentSource, frontmatter?: string): Promise<string> {
  if (json && useAppStore.getState().settings.rustMarkdown?.write !== false) {
    try {
      const body = new TextEncoder().encode(JSON.stringify({ frontmatter, document: json }));
      const bytes = await withinTime(invoke<ArrayBuffer | undefined>("document_to_markdown", body));
      const text = bytes && new TextDecoder("utf-8", { ignoreBOM: true }).decode(bytes);
      if (text) return text;
      // This text replaces the file. An empty one is right for an empty document, and TypeScript says if it is.
    } catch (err) {
      console.warn("The Rust writer could not write the document, trying the TypeScript one:", err);
    }
  }
  return composeMarkdownFile(htmlToMarkdown(html), frontmatter);
}

/**
 * The rich-text fields of a tab for the text of a file, Markdown or HTML. The
 * Rust reader gives Markdown already parsed, so the editor does not parse the
 * HTML again; the TypeScript one steps in as in `documentToMarkdownFile`.
 */
export async function documentFromFile(text: string, path: string): Promise<Pick<Tab, "content" | "frontmatter" | "parsedDoc">> {
  const folder = getFolderPath(path);
  if (!isMarkdownContent(text)) return { content: resolveImagePaths(sanitizeStoredHtml(text), folder) };
  const { frontmatter, body } = extractFrontmatter(text);
  if (body.trim() && useAppStore.getState().settings.rustMarkdown?.read !== false) {
    try {
      const request = new TextEncoder().encode(JSON.stringify({ text, folder }));
      const [bytes, { exportJsonToHtml }] = await Promise.all([
        withinTime(invoke<ArrayBuffer>("markdown_to_document", request)),
        import("@/lib/export-schema"),
      ]);
      const json = JSON.parse(new TextDecoder().decode(bytes)) as JSONContent;
      const html = exportJsonToHtml(json);
      return { content: html, parsedDoc: { html, json }, ...(frontmatter ? { frontmatter } : {}) };
    } catch (err) {
      console.warn("The Rust reader could not read the document, trying the TypeScript one:", err);
    }
  }
  return markdownToRichTab(text, path);
}
