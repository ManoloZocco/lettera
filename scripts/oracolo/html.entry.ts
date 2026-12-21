/**
 * The TS side of the oracle for reading from HTML to the document, as one script for a web page: it
 * runs the app's own code (`markdownToRichTab`, `sanitizeStoredHtml`, ProseMirror's `DOMParser` with
 * the editor's extensions) in the engine that the app runs in, the system WebKit
 * (`scripts/oracolo/webkit.swift`). jsdom is not good enough here: it puts the text that falls out
 * of a table after the table and not before it, it follows an older parser for `<select>`, and it
 * loses `font-weight` after `font`.
 *
 * `readInputs` takes a JSON array of `{ k, t, c? }` and returns one of `{ out }`, or `{ error }` if
 * something throws. The kind `k` of the input:
 *  - `md`: a Markdown file (`t`), with `c` the document's folder (or `null`);
 *  - `html`: raw HTML `t` as a conversion (RTF, ODT, DOCX) would import it: the `img:` comments,
 *    DOMPurify and tabs, that is the tail of `markdownToHtml` (`marked.parse` is replaced);
 *  - `saved`: HTML of a document saved as HTML (`sanitizeStoredHtml`).
 *    For these three `out` is the document, `JSON.stringify(json, null, 2)`;
 *  - `sanitize`: DOMPurify alone (`sanitizeHtml(t)`), and `out` is the HTML.
 *
 * The strings that come out are well formed (`toWellFormed`): the JSON holds no lone surrogates.
 */
import { getSchema } from "@tiptap/core";
import { DOMParser as PMDOMParser } from "@tiptap/pm/model";
import { marked } from "marked";
import { tables } from "./html.tables";
import { createDocumentExtensions } from "@/components/editor/document-extensions";
import { sanitizeHtml } from "@/lib/sanitize";
import { extractFrontmatter, markdownToHtml, markdownToRichTab, sanitizeStoredHtml } from "@/lib/markdown";

type Input = { k: "md" | "html" | "saved" | "sanitize"; t: string; c?: string | null };
type Output = { out: string } | { error: string };

/** Every string of a JSON value made well formed (lone surrogates become U+FFFD). */
function wellFormed(v: unknown): unknown {
  if (typeof v === "string") return v.toWellFormed();
  if (Array.isArray(v)) return v.map(wellFormed);
  if (v && typeof v === "object") return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, wellFormed(x)]));
  return v;
}

const parser = PMDOMParser.fromSchema(getSchema(createDocumentExtensions({ placeholder: "" })));
const originalParse = marked.parse.bind(marked);

function toDocument(html: string): string {
  const el = document.createElement("div");
  el.innerHTML = html;
  return JSON.stringify(wellFormed(parser.parse(el).toJSON()), null, 2);
}

function finalHtml({ k, t, c }: Input): string {
  if (k === "saved") return sanitizeStoredHtml(t);
  if (k === "md") return c == null ? markdownToHtml(extractFrontmatter(t).body) : markdownToRichTab(t, `${c}/x.md`).content;
  try {
    (marked as { parse: unknown }).parse = () => t;
    return markdownToHtml("x");
  } finally {
    (marked as { parse: unknown }).parse = originalParse;
  }
}

Object.assign(globalThis, { readInputs, generatedTables: () => tables(parser) });

function readInputs(json: string): string {
  return JSON.stringify(
    (JSON.parse(json) as Input[]).map((input): Output => {
      try {
        return { out: (input.k === "sanitize" ? sanitizeHtml(input.t) : toDocument(finalHtml(input))).toWellFormed() };
      } catch (e) {
        return { error: String(e) };
      }
    }),
  );
}
