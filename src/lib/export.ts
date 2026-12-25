import { linkFootnotes } from "@/lib/footnote-links";
import type { Editor } from "@tiptap/react";
import type { DocxStyle, ExportPdfLineSpacing, PdfMargins } from "@/stores/app-store";
import { useAppStore } from "@/stores/app-store";
import type { DocNode } from "./export-document";
import { buildOfficeDocument, type OfficeFormat } from "./export-office";
import { escapeHtml } from "@/lib/html-content";
import { embedLocalImages, writingLanguage } from "@/lib/standalone-html";

export interface PdfExportDefaults {
  margins: PdfMargins;
  fontSizePt: number; // 10-14
  lineSpacing: ExportPdfLineSpacing;
}

export function marginsToCss(margins: PdfMargins): string {
  switch (margins) {
    case "narrow":
      return "0.7in";
    case "wide":
      return "1.3in";
    case "normal":
    default:
      return "1in";
  }
}

export function lineSpacingToNumber(lineSpacing: ExportPdfLineSpacing): number {
  switch (lineSpacing) {
    case "single":
      return 1;
    case "double":
      return 2;
    case "onePointFive":
    default:
      return 1.5;
  }
}

// --- HTML Export ---

/**
 * The stylesheet of the document body, shared by the HTML export and by
 * printing. `scope` prefixes every selector, so printing can apply it inside
 * the app window without restyling the app itself.
 */
export function documentContentCss(scope = ""): string {
  const s = scope ? `${scope} ` : "";
  return `
    ${s}h1 { font-size: 2rem; font-weight: 700; margin-top: 2.5rem; }
    ${s}h2 { font-size: 1.5rem; font-weight: 600; margin-top: 2rem; }
    ${s}h3 { font-size: 1.25rem; font-weight: 600; margin-top: 1.5rem; }
    ${s}blockquote { border-left: 3px solid #e5e7eb; padding-left: 1rem; color: #6b7280; font-style: italic; }
    ${s}code { background: #f5f5f5; padding: 0.15em 0.35em; border-radius: 4px; font-family: 'JetBrains Mono', monospace; font-size: 0.85em; }
    ${s}pre { background: #f5f5f5; padding: 1rem; border-radius: 8px; overflow-x: auto; }
    ${s}pre code { background: none; padding: 0; }
    ${s}table { border-collapse: collapse; width: 100%; margin: 1.5rem 0; }
    ${s}td, ${s}th {
      border: var(--table-border-width, 1px) solid var(--table-border-color, #e5e7eb);
      padding: var(--table-padding, 0.5rem);
      text-align: var(--table-align, left);
      vertical-align: var(--table-valign, top);
    }
    ${s}th { background: #f5f5f5; font-weight: 600; }
    ${s}td > *, ${s}th > * { margin: 0; line-height: var(--table-line-height, 1.4); }
    ${s}table[data-border-style="horizontal"] td, ${s}table[data-border-style="horizontal"] th { border-left: none; border-right: none; }
    ${s}table[data-border-style="none"] td, ${s}table[data-border-style="none"] th { border: none; }
    ${s}img { max-width: 100%; height: auto; border-radius: 6px; }
    ${s}mark { background-color: rgba(255, 213, 79, 0.4); border-radius: 2px; padding: 0.05em 0.1em; }
    ${s}hr { border: none; border-top: 1px solid #e5e7eb; margin: 2rem 0; }
    ${s}a { color: #3b82f6; }
  `;
}

export async function exportHtml(editor: Editor, title: string): Promise<string> {
  const html = linkFootnotes(await embedLocalImages(editor.getHTML()));
  return `<!DOCTYPE html>
<html lang="${writingLanguage()}">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>${escapeHtml(title)}</title>
  <style>
    body {
      font-family: 'Literata', Georgia, serif;
      max-width: 65ch;
      margin: 2rem auto;
      padding: 0 1rem;
      line-height: 1.7;
      color: #1a1a1a;
    }
    ${documentContentCss()}
  </style>
</head>
<body>
${html}
</body>
</html>`;
}

// --- DOCX / ODT Export ---

function exportOffice(format: OfficeFormat, editor: Editor, title: string, style: DocxStyle): Promise<Uint8Array> {
  const state = useAppStore.getState();
  return buildOfficeDocument(format, editor.getJSON() as DocNode, {
    title,
    style,
    language: state.settings.spellcheckLanguage,
    variables: state.projectManifest?.compileConfig?.variables ?? {},
  });
}

export function exportDocx(editor: Editor, title: string, style: DocxStyle = "classic"): Promise<Uint8Array> {
  return exportOffice("docx", editor, title, style);
}

export function exportOdt(editor: Editor, title: string, style: DocxStyle = "classic"): Promise<Uint8Array> {
  return exportOffice("odt", editor, title, style);
}
