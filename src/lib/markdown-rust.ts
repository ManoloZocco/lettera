import { invoke } from "@tauri-apps/api/core";
import { composeMarkdownFile, htmlToMarkdown } from "@/lib/markdown";
import { useAppStore } from "@/stores/app-store";

/** A document in the two forms the app has of it: `json` is missing when nobody holds it for this very `html`. */
export interface DocumentSource {
  html: string;
  json?: Record<string, unknown>;
}

/** A novel takes some 10 ms. A save that never ends would hold up all the next ones of its file. */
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
