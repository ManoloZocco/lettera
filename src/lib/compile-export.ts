import { chapterHtml, type CompileDocument } from "@/lib/compile";
import type { CompileConfig } from "@/lib/binder";
import type { DocxStyle, SpellcheckLanguage } from "@/stores/app-store";
import type { DocNode } from "./export-document";
import { buildOfficeDocument, type OfficeFormat } from "./export-office";
import { htmlToExportJson } from "./export-schema";

export interface CompiledExportContext {
  /** Folder the binder paths are relative to; needed to find images. */
  projectDir?: string | null;
  style?: DocxStyle;
  language?: SpellcheckLanguage;
}

/**
 * Every chapter numbers its footnotes from 1 with ids like `fn-loaded-1`, so
 * the ids are made unique per chapter before the chapters are joined.
 */
function scopeFootnotes(node: DocNode, prefix: string): void {
  if ((node.type === "footnoteRef" || node.type === "footnoteContent") && node.attrs) {
    const id = node.attrs.id;
    node.attrs = { ...node.attrs, id: typeof id === "string" && id ? prefix + id : `${prefix}#${String(node.attrs.index)}` };
  }
  for (const child of node.content ?? []) scopeFootnotes(child, prefix);
}

function chapterContent(doc: CompileDocument, index: number, projectDir?: string | null): DocNode[] {
  const json = htmlToExportJson(chapterHtml(doc, projectDir));
  scopeFootnotes(json, `chapter-${index}:`);
  return json.content ?? [];
}

/** Joins the chapters into one editor document, with the separators and titles the config asks for. */
export function buildCompiledJson(
  docs: CompileDocument[],
  config: CompileConfig,
  projectDir?: string | null,
): DocNode {
  const content: DocNode[] = [];
  docs
    .filter((doc) => !doc.missing)
    .forEach((doc, i) => {
      if (i > 0) {
        if (config.separator === "pageBreak") content.push({ type: "pageBreak" });
        else if (config.separator === "horizontalRule") content.push({ type: "horizontalRule" });
        else content.push({ type: "paragraph" }, { type: "paragraph" }, { type: "paragraph" });
      }
      if (config.autoHeading && doc.title) {
        content.push({
          type: "heading",
          attrs: { level: config.headingLevel },
          content: [{ type: "text", text: doc.title }],
        });
      }
      content.push(...chapterContent(doc, i, projectDir));
    });
  return { type: "doc", content };
}

/** Exports a compiled manuscript as DOCX or ODT, honouring the compile page settings. */
export async function exportCompiledDocument(
  format: OfficeFormat,
  docs: CompileDocument[],
  config: CompileConfig,
  title: string,
  context: CompiledExportContext = {},
): Promise<Uint8Array> {
  return buildOfficeDocument(format, buildCompiledJson(docs, config, context.projectDir), {
    title,
    style: context.style,
    language: context.language,
    variables: config.variables ?? {},
    bodyFont: config.fontFamily || undefined,
    fontSizePt: config.fontSizePt,
    lineSpacing: config.lineSpacing,
    margins: config.margins,
    pageNumbers: config.pageNumbers && config.pageNumberPosition,
  });
}
