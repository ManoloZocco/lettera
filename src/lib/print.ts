import type { Editor } from "@tiptap/react";
import {
  documentContentCss,
  lineSpacingToNumber,
  marginsToCss,
  type PdfExportDefaults,
} from "./export";
import { sanitizeHtml } from "./sanitize";
import { useAppStore } from "@/stores/app-store";
import { getDesktopPlatform } from "./platform";

const ROOT_ID = "lettera-print-root";
const STYLE_ID = "lettera-print-style";
/** Marks a table too wide for the page, laid out in equal columns instead. */
const FIT_CLASS = "lettera-print-fit";

/** Page and text settings of a printed copy. */
export interface PrintLayout {
  /** CSS length of the page margin, e.g. "1in". */
  margin: string;
  /** CSS `font-family` value. */
  fontFamily: string;
  fontSizePt: number;
  lineHeight: number;
}

/** Points in a CSS length such as "1in" or "2cm"; 0 when it is not one. */
export function cssLengthToPt(length: string): number {
  const match = /^(\d*\.?\d+)(in|cm|mm|pt|px)$/.exec(length.trim());
  if (!match) return 0;
  const perUnit = { in: 72, cm: 72 / 2.54, mm: 72 / 25.4, pt: 1, px: 0.75 } as const;
  return Number(match[1]) * perUnit[match[2] as keyof typeof perUnit];
}

/** The layout of a single document printed with the PDF export settings. */
export function documentPrintLayout(defaults: PdfExportDefaults): PrintLayout {
  return {
    margin: marginsToCss(defaults.margins),
    fontFamily: "'Literata', Georgia, serif",
    fontSizePt: defaults.fontSizePt,
    lineHeight: lineSpacingToNumber(defaults.lineSpacing),
  };
}

/**
 * How the blocks of a document look on paper, inside the element `root`:
 * shared by printing, the PDF of the manuscript and its HTML page.
 */
export function printedContentCss(root: string): string {
  return `
    ${root} { overflow-wrap: break-word; }
    ${root} p { margin: 0 0 0.8em; }
    ${root} ul { list-style: disc; padding-left: 1.5em; margin: 0 0 0.8em; }
    ${root} ol { list-style: decimal; padding-left: 1.5em; margin: 0 0 0.8em; }
    ${root} li > p { margin: 0; }
    ${root} ul[data-type="taskList"] { list-style: none; padding-left: 0; }
    ${root} ul[data-type="taskList"] li { display: flex; gap: 0.5em; align-items: baseline; }
    ${root} ul[data-type="taskList"] li > div { flex: 1; }
    ${root} .lettera-callout {
      margin: 0 0 0.8em;
      padding: 0.5em 0.9em;
      border-left: 3px solid #9ca3af;
      border-radius: 4px;
      background: #f6f6f6;
    }
    ${root} .lettera-callout > :last-child { margin-bottom: 0; }
    ${root} .lettera-callout[data-callout-type="info"] { border-left-color: #3b82f6; }
    ${root} .lettera-callout[data-callout-type="tip"],
    ${root} .lettera-callout[data-callout-type="success"] { border-left-color: #22c55e; }
    ${root} .lettera-callout[data-callout-type="warning"],
    ${root} .lettera-callout[data-callout-type="caution"] { border-left-color: #f59e0b; }
    ${root} .lettera-callout[data-callout-type="error"] { border-left-color: #ef4444; }
    ${root} .lettera-callout[data-callout-type="important"] { border-left-color: #8b5cf6; }
    ${root} .lettera-math-block,
    ${root} .lettera-mermaid-diagram { display: block; margin: 1em 0; text-align: center; }
    ${root} .lettera-mermaid-diagram svg { max-width: 100%; height: auto; }
    ${root} :not(.lettera-footnote-content) + .lettera-footnote-content {
      margin-top: 1.5em;
      padding-top: 0.6em;
      border-top: 1px solid #e5e7eb;
    }
    ${root} .lettera-footnote-content { font-size: 0.85em; }
    ${documentContentCss(root)}
    ${root} > :first-child { margin-top: 0; }
    ${root} pre { white-space: pre-wrap; overflow: visible; }
    ${root} table { width: 100%; table-layout: auto; }
    ${root} col { width: auto !important; }
    ${root} table.${FIT_CLASS} { table-layout: fixed; }
    ${root} table.${FIT_CLASS} :is(td, th) { overflow-wrap: anywhere; }
    ${root} div[data-type="layout-row"] { display: flex; gap: 20px; width: 100%; break-inside: avoid; }
    ${root} div[data-type="layout-column"] { flex: 1; min-width: 0; }
    ${fitFormulasCss(root)}
  `;
}

/**
 * The stylesheet of the printed copy. On paper it hides the app and shows only
 * the copy. On screen the copy stays invisible and off-screen but is laid out
 * as on paper (same type, same text width): WebKit counts the pages on that
 * layout, and a copy laid out differently loses its last pages.
 *
 * With `pageMargin` false the page has no margin of its own: the native side
 * adds it (see `print_page`).
 */
export function printCss(layout: PrintLayout, pageMargin = true): string {
  const root = `#${ROOT_ID}`;
  return `
    ${root} {
      position: fixed;
      top: 0;
      left: -10000px;
      /* The width of the text on an A4 page, so the copy wraps on screen as on paper. */
      width: calc(8.27in - 2 * ${layout.margin});
      visibility: hidden;
      pointer-events: none;
      font-family: ${layout.fontFamily};
      font-size: ${layout.fontSizePt}pt;
      line-height: ${layout.lineHeight};
      color: #1a1a1a;
      background: #fff;
    }
    ${printedContentCss(root)}
    /* Nobody clicks a number on paper. */
    ${root} :is(.lettera-footnote-ref, .lettera-footnote-back) > a { color: inherit; text-decoration: none; }
    @media print {
      @page { margin: ${pageMargin ? layout.margin : "0"}; }
      html, body {
        height: auto !important;
        min-height: 0 !important;
        overflow: visible !important;
        background: #fff !important;
      }
      body > *:not(${root}) { display: none !important; }
      ${root} { position: static; width: auto; visibility: visible; }
    }
  `;
}

function ensureElement<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  id: string,
  parent: HTMLElement,
): HTMLElementTagNameMap[K] {
  const existing = document.getElementById(id);
  if (existing) return existing as HTMLElementTagNameMap[K];
  const el = document.createElement(tag);
  el.id = id;
  parent.appendChild(el);
  return el;
}

/** Image sources the copy may load: local files, app assets and the web. */
const PRINTABLE_SRC = /^(localfile:|asset:|https?:|data:image\/)/i;

/**
 * Puts back what the sanitizer drops but the page needs: local image sources
 * (it only keeps web URLs, the editor points local images at `localfile://`)
 * and the first number of an ordered list. `html` is the unsanitized source;
 * both have the same images and lists in the same order.
 */
function restoreDroppedAttributes(copy: HTMLElement, html: string): void {
  const template = document.createElement("template");
  template.innerHTML = html;
  const images = template.content.querySelectorAll("img");
  copy.querySelectorAll("img").forEach((img, i) => {
    const src = images[i]?.getAttribute("src");
    if (src && PRINTABLE_SRC.test(src)) img.setAttribute("src", src);
  });
  const lists = template.content.querySelectorAll("ol");
  copy.querySelectorAll("ol").forEach((list, i) => {
    const start = lists[i]?.getAttribute("start");
    if (start && Number.isInteger(Number(start))) list.start = Number(start);
  });
}

/**
 * Draws the copy's formulas with KaTeX: the HTML of a document only holds
 * their source, and a compiled manuscript has no editor that drew them. A
 * formula that fails to draw keeps its source.
 */
export async function drawFormulas(copy: HTMLElement): Promise<void> {
  const formulas = [...copy.querySelectorAll<HTMLElement>('[data-type="math-inline"], [data-type="math-block"]')];
  if (formulas.length === 0) return;
  const katex = (await import("katex")).default;
  for (const formula of formulas) {
    const source = formula.textContent ?? "";
    if (!source.trim()) continue;
    try {
      formula.innerHTML = katex.renderToString(source, {
        displayMode: formula.dataset.type === "math-block",
        throwOnError: true,
        strict: false,
      });
    } catch {
      // Keep the source.
    }
  }
}

/**
 * Draws the copy's diagrams again, in the light theme: the editor's drawing
 * follows the app theme, which may be dark. A diagram that fails to draw
 * keeps its source.
 */
export async function drawDiagrams(copy: HTMLElement): Promise<void> {
  const diagrams = [...copy.querySelectorAll<HTMLElement>('[data-type="mermaid-diagram"]')];
  if (diagrams.length === 0) return;
  const { renderMermaidForPrint } = await import("@/components/editor/extensions/MermaidDiagram");
  for (const diagram of diagrams) {
    const source = diagram.textContent ?? "";
    if (!source.trim()) continue;
    try {
      diagram.innerHTML = await renderMermaidForPrint(source);
    } catch {
      // Keep the source.
    }
  }
}

/**
 * Lays out in equal columns the tables that do not fit the text width: their
 * columns are as wide as their longest word, and a word that cannot break
 * (a long code or URL) pushes them past the margin.
 */
function fitWideTables(copy: HTMLElement): void {
  copy.querySelectorAll("table").forEach((table) => {
    if (table.scrollWidth > copy.clientWidth + 1) table.classList.add(FIT_CLASS);
  });
}

const MATH_WIDTH = "--lettera-math-width";

/**
 * Writes on each drawn display formula its width in em, which does not depend
 * on the font size: with `fitFormulasCss`, a formula wider than its column
 * would otherwise run past the margin and be cut off at the edge of the
 * paper. Measured in the app, with its KaTeX stylesheet and fonts, so it also
 * holds for a page printed elsewhere with the same ones; rounded up a little
 * so that a formula just as wide as its column still fits.
 */
export async function measureFormulas(copies: HTMLElement[]): Promise<void> {
  // A formula that did not draw keeps its source, which wraps.
  const formulas = copies
    .flatMap((copy) => [...copy.querySelectorAll<HTMLElement>('[data-type="math-block"]')])
    .filter((formula) => formula.querySelector(":scope > .katex-display"));
  if (formulas.length === 0) return;
  const probe = document.createElement("div");
  probe.setAttribute("aria-hidden", "true");
  probe.style.cssText = "position: absolute; left: -10000px; top: 0; visibility: hidden; font-size: 100px;";
  for (const formula of formulas) {
    const box = probe.appendChild(document.createElement("div"));
    box.style.width = "max-content";
    box.innerHTML = formula.innerHTML;
  }
  document.body.append(probe);
  // Laying the probe out asks for the fonts it uses; they must have arrived.
  void probe.offsetWidth;
  await document.fonts?.ready;
  const widths = [...probe.children].map((box) => box.getBoundingClientRect().width / 100);
  probe.remove();
  formulas.forEach((formula, i) => {
    if (widths[i]! > 0) formula.style.setProperty(MATH_WIDTH, (Math.ceil(widths[i]! * 1005) / 1000).toFixed(3));
  });
}

/**
 * Shrinks a display formula wider than its column (the text, or a list, a
 * callout or a layout column) to fit it: `100cqi` is the column's width, and
 * `measureFormulas` gives the formula's own in em.
 */
export function fitFormulasCss(scope = ""): string {
  return `
    ${scope} div[data-type="math-block"] { container-type: inline-size; }
    ${scope} div[data-type="math-block"] > .katex-display { font-size: min(1em, 100cqi / var(${MATH_WIDTH})); }
  `;
}

/** Optional extras for `printHtml`. */
export interface PrintOptions {
  /** Names the print job, and the file "Save as PDF" suggests. */
  title?: string;
}

/**
 * Opens the system print dialog for `html`, laid out with `layout`. Saving
 * as PDF goes through the same dialog.
 *
 * The content is printed from the app window itself (WKWebView ignores
 * `print()` called on an iframe): a copy is appended to `<body>` and a print
 * stylesheet shows only that copy. The native side (`print_page`) does the
 * rest; on macOS it lays the text area out into a PDF first and opens the
 * print panel on that PDF, which centers it on the paper. The copy is left
 * in place until the next print.
 */
export async function printHtml(
  html: string,
  layout: PrintLayout,
  options: PrintOptions = {},
): Promise<void> {
  // On macOS the native side prints the text area and adds the margins
  // around it: WebKit lays a page with `@page` margins out wrong there.
  const nativeMargin = (await getDesktopPlatform()) === "macos";
  ensureElement("style", STYLE_ID, document.head).textContent = printCss(layout, !nativeMargin);
  const root = ensureElement("div", ROOT_ID, document.body);
  root.setAttribute("aria-hidden", "true");
  root.innerHTML = sanitizeHtml(html);
  restoreDroppedAttributes(root, html);
  await drawFormulas(root);
  await drawDiagrams(root);
  await measureFormulas([root]);

  // WebKit counts the pages when printing starts: a font or an image that
  // arrives later makes the text longer and the end of it is cut off.
  await Promise.all([
    document.fonts?.ready,
    ...[...root.querySelectorAll("img")].map((img) => Promise.resolve().then(() => img.decode()).catch(() => {})),
  ]);
  fitWideTables(root);

  const { invoke } = await import("@tauri-apps/api/core");
  await invoke("print_page", {
    title: options.title ?? document.title,
    marginPt: nativeMargin ? cssLengthToPt(layout.margin) : 0,
  });
}

/** Opens the system print dialog for the document in `editor`. */
export function printDocument(
  editor: Editor,
  defaults: PdfExportDefaults,
  title?: string,
): Promise<void> {
  return printHtml(editor.getHTML(), documentPrintLayout(defaults), { title });
}

/** Prints `editor` with the page settings chosen for PDF export. */
export function printCurrentDocument(editor: Editor): Promise<void> {
  const { settings, documentTitle } = useAppStore.getState();
  return printDocument(
    editor,
    {
      margins: settings.exportPdfMargins,
      fontSizePt: settings.exportPdfFontSizePt,
      lineSpacing: settings.exportPdfLineSpacing,
    },
    documentTitle,
  );
}
