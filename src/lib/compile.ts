import { readFile, fileExists } from "@/lib/tauri";
import { getFolderPath, joinPath } from "@/lib/path-utils";
import { bundledFontsCss } from "@/lib/bundled-fonts";
import { extractFrontmatter, markdownToHtml, isMarkdownContent, resolveImagePaths } from "@/lib/markdown";
import { escapeHtml } from "@/lib/html-content";
import { fromLocalFileUrl, toFileUrl } from "@/lib/local-file-url";
import type { BinderItem, CompileConfig } from "@/lib/binder";
import { drawDiagrams, drawFormulas, measureFormulas, printedContentCss, type PrintLayout } from "@/lib/print";

export interface CompileDocument {
  id: string;
  title: string;
  path: string;
  markdown: string;
  html: string;
  wordCount: number;
  missing: boolean;
}

/**
 * Flatten a BinderItem tree into an ordered list of file items (no folders).
 */
export function flattenBinderTree(tree: BinderItem[]): BinderItem[] {
  const result: BinderItem[] = [];
  for (const item of tree) {
    if (item.type === "file") {
      result.push(item);
    }
    if (item.children) {
      result.push(...flattenBinderTree(item.children));
    }
  }
  return result;
}

/**
 * The chapters of the manuscript in their order, and the ones it takes in,
 * from what was chosen last time. A chapter written since then goes at the
 * end, chosen; one that is gone drops out of the order.
 */
export function compileSelection(
  docs: CompileDocument[],
  saved: Partial<Pick<CompileConfig, "docOrder" | "selectedDocIds">>,
): { order: string[]; selected: Set<string> } {
  const ids = docs.map((d) => d.id);
  const savedOrder = saved.docOrder ?? [];
  const savedSelection = saved.selectedDocIds ?? [];
  if (savedOrder.length === 0) return { order: ids, selected: new Set(savedSelection.length > 0 ? savedSelection : ids) };
  const added = ids.filter((id) => !savedOrder.includes(id));
  return {
    order: [...savedOrder.filter((id) => ids.includes(id)), ...added],
    selected: new Set(savedSelection.length > 0 ? [...savedSelection, ...added] : ids),
  };
}

/**
 * Load all documents from disk, returning CompileDocument[].
 */
export async function loadCompileDocuments(
  projectDir: string,
  items: BinderItem[],
): Promise<CompileDocument[]> {
  const docs: CompileDocument[] = [];

  for (const item of items) {
    if (item.type !== "file" || !item.path) continue;

    const fullPath = joinPath(projectDir, item.path);
    const exists = await fileExists(fullPath);

    if (!exists) {
      docs.push({
        id: item.id,
        title: item.title,
        path: item.path,
        markdown: "",
        html: "",
        wordCount: 0,
        missing: true,
      });
      continue;
    }

    try {
      const raw = await readFile(fullPath);
      const html = isMarkdownContent(raw) ? markdownToHtml(raw) : `<p>${escapeHtml(raw)}</p>`;
      const wordCount = raw.split(/\s+/).filter(Boolean).length;

      docs.push({
        id: item.id,
        title: item.title,
        path: item.path,
        markdown: raw,
        html,
        wordCount,
        missing: false,
      });
    } catch {
      docs.push({
        id: item.id,
        title: item.title,
        path: item.path,
        markdown: "",
        html: "",
        wordCount: 0,
        missing: true,
      });
    }
  }

  return docs;
}

/**
 * The HTML of a chapter as it goes into the manuscript: without its front
 * matter, which would print as a line and a heading, and, when `projectDir` is
 * known, with its images pointed at their files instead of at paths relative
 * to the chapter, which the printed page cannot resolve.
 */
export function chapterHtml(doc: CompileDocument, projectDir?: string | null): string {
  let html = isMarkdownContent(doc.markdown) ? markdownToHtml(extractFrontmatter(doc.markdown).body) : doc.html;
  if (projectDir) html = resolveImagePaths(html, getFolderPath(joinPath(projectDir, doc.path)));
  return html;
}

/**
 * Build the compiled HTML from selected documents and config.
 */
export function buildCompiledHtml(
  docs: CompileDocument[],
  config: CompileConfig,
  projectDir?: string | null,
): string {
  const parts: string[] = [];

  for (let i = 0; i < docs.length; i++) {
    const doc = docs[i]!
    if (doc.missing) continue;

    // Add separator before each chapter (except the first)
    if (i > 0) {
      switch (config.separator) {
        case "pageBreak":
          parts.push('<div style="break-before: page;"></div>');
          break;
        case "horizontalRule":
          parts.push("<hr />");
          break;
        case "extraSpace":
          parts.push('<div style="height: 3em;"></div>');
          break;
      }
    }

    // Optional auto heading
    if (config.autoHeading) {
      const tag = `h${config.headingLevel}`;
      parts.push(`<${tag}>${escapeHtml(doc.title)}</${tag}>`);
    }

    parts.push(chapterHtml(doc, projectDir));
  }

  return parts.join("\n");
}

/** The manuscript as `compile_project_to_pdf` takes it. */
export interface PdfManuscript {
  documents: CompileDocument[];
  /** The page's stylesheet for the formulas, or "" when there are none. */
  stylesheet: string;
}

/**
 * The chapters as the PDF of the manuscript needs them: that page is printed
 * by Chrome, outside the app, and runs no scripts, so its images point at
 * `file://` URLs, its diagrams are drawn in SVG and its formulas with KaTeX,
 * as in the editor, with KaTeX's stylesheet and fonts (Chrome's MathML would
 * lose the alignment of equation systems, boxed results and the rules of
 * arrays). The stylesheet also has the app's fonts and the look of the blocks,
 * as when printing.
 */
export async function preparePdfDocuments(
  docs: CompileDocument[],
  projectDir?: string | null,
): Promise<PdfManuscript> {
  const pages: { doc: CompileDocument; page: HTMLElement }[] = [];
  for (const doc of docs) {
    if (doc.missing) continue;
    // An inert document: in the app's own, the images would start loading.
    const page = document.implementation.createHTMLDocument().body;
    page.innerHTML = chapterHtml(doc, projectDir);
    page.querySelectorAll("img").forEach((img) => {
      const path = fromLocalFileUrl(img.getAttribute("src") ?? "");
      if (path) img.setAttribute("src", toFileUrl(path));
    });
    await drawFormulas(page);
    await drawDiagrams(page);
    pages.push({ doc, page });
  }
  await measureFormulas(pages.map(({ page }) => page));
  const hasFormulas = pages.some(({ page }) => page.querySelector(".katex"));
  const formulas = hasFormulas ? (await import("@/lib/katex-assets")).katexCssWithFonts : "";
  return {
    documents: pages.map(({ doc, page }) => ({ ...doc, html: page.innerHTML })),
    stylesheet: (await bundledFontsCss()) + formulas + printedContentCss("body"),
  };
}

/**
 * Build the compiled markdown from selected documents and config.
 */
export function buildCompiledMarkdown(
  docs: CompileDocument[],
  config: CompileConfig,
): string {
  const parts: string[] = [];

  for (let i = 0; i < docs.length; i++) {
    const doc = docs[i]!
    if (doc.missing) continue;

    if (i > 0) {
      switch (config.separator) {
        case "pageBreak":
        case "horizontalRule":
          parts.push("\n\n---\n\n");
          break;
        case "extraSpace":
          parts.push("\n\n\n");
          break;
      }
    }

    if (config.autoHeading) {
      const prefix = "#".repeat(config.headingLevel);
      parts.push(`${prefix} ${doc.title}\n\n`);
    }

    parts.push(doc.markdown);
  }

  return parts.join("\n");
}

/**
 * Page and text settings of the compiled manuscript, shared by the HTML page
 * and by printing.
 */
export function compilePrintLayout(config: CompileConfig): PrintLayout {
  return {
    margin: config.margins === "narrow" ? "0.7in"
      : config.margins === "wide" ? "1.3in"
      : "1in",
    fontFamily: `'${config.fontFamily}', Georgia, serif`,
    fontSizePt: config.fontSizePt,
    lineHeight: config.lineSpacing === "single" ? 1.4
      : config.lineSpacing === "double" ? 2
      : 1.6,
  };
}

/**
 * Build a full standalone HTML page for the compiled manuscript.
 */
export function buildCompiledHtmlPage(
  compiledHtml: string,
  title: string,
  config: CompileConfig,
  language: string,
): string {
  const layout = compilePrintLayout(config);

  return `<!DOCTYPE html>
<html lang="${escapeHtml(language)}">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>${escapeHtml(title)}</title>
  <style>
    @page { margin: ${layout.margin}; }
    body {
      font-family: ${layout.fontFamily};
      font-size: ${layout.fontSizePt}pt;
      line-height: ${layout.lineHeight};
      color: #1a1a1a;
      max-width: 65ch;
      margin: 2rem auto;
      padding: 0 1rem;
    }
    ${printedContentCss("body")}
    @media print {
      body { margin: 0 !important; padding: 0 !important; max-width: none !important; }
    }
  </style>
</head>
<body>
${compiledHtml}
</body>
</html>`;
}

