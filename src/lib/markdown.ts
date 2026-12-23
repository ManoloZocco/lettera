import TurndownService from "turndown";
import { marked } from "marked";
import type { TokenizerThis, RendererThis, Tokens, Token } from "marked";
import { toLocalFileUrl } from "@/lib/local-file-url";
import { sanitizeHtml } from "./sanitize";
import { keepTabsInHtml, protectTabs, restoreTabs } from "./tab-characters";
import { escapeHtml } from "@/lib/html-content";
import { getFolderPath } from "@/lib/path-utils";
import { CALLOUT_TYPES } from "@/components/editor/extensions/Callout";

// --- HTML → Markdown (for saving) ---

const turndown = new TurndownService({
  headingStyle: "atx",
  hr: "---",
  bulletListMarker: "-",
  codeBlockStyle: "fenced",
  fence: "```",
  emDelimiter: "*",
  strongDelimiter: "**",
  linkStyle: "inlined",
  blankReplacement: (_content, node) => {
    if (node.nodeName === "SPAN" && node.getAttribute("data-type") === "variable") {
      const key = (node as HTMLElement).getAttribute("data-key") || "";
      return `{{${key}}}`;
    }
    // `isBlock` is set at runtime by turndown itself while walking the DOM;
    // it isn't part of the standard DOM (or turndown's public) types.
    return (node as HTMLElement & { isBlock?: boolean }).isBlock ? "\n\n" : "";
  }
});

// Task list items
turndown.addRule("taskListItem", {
  filter: (node) => {
    return (
      node.nodeName === "LI" &&
      node.parentElement?.getAttribute("data-type") === "taskList"
    );
  },
  replacement: (content, node) => {
    const checkbox = (node as HTMLElement).querySelector(
      'input[type="checkbox"]'
    );
    const checked = checkbox?.hasAttribute("checked") ?? false;
    const prefix = checked ? "- [x] " : "- [ ] ";
    // Indent everything after the first line so a nested list (or a second
    // paragraph) stays inside this item instead of becoming a sibling.
    return prefix + content.trim().replace(/\n(?=.)/g, "\n  ") + "\n";
  },
});

// Variables
turndown.addRule("variable", {
  filter: (node) => {
    return (
      node.nodeName === "SPAN" &&
      node.getAttribute("data-type") === "variable"
    );
  },
  replacement: (_content, node) => {
    const key = (node as HTMLElement).getAttribute("data-key") || "";
    return `{{${key}}}`;
  },
});

// Strikethrough
turndown.addRule("strikethrough", {
  filter: ["s", "del"],
  replacement: (content) => `~~${content}~~`,
});

// Highlight/mark
turndown.addRule("highlight", {
  filter: "mark",
  replacement: (content) => `==${content}==`,
});

// Layout Row
turndown.addRule("layoutRow", {
  filter: (node) => {
    return (
      node.nodeName === "DIV" &&
      node.getAttribute("data-type") === "layout-row"
    );
  },
  replacement: (content) => {
    return `\n::: layout-row\n${content.trim()}\n:::\n\n`;
  },
});

// Layout Column
turndown.addRule("layoutColumn", {
  filter: (node) => {
    return (
      node.nodeName === "DIV" &&
      node.getAttribute("data-type") === "layout-column"
    );
  },
  replacement: (content, node) => {
    const width = (node as HTMLElement).getAttribute("data-width");
    const widthAttr = width ? ` {width="${width}"}` : "";
    return `\n::: layout-column${widthAttr}\n${content.trim()}\n:::\n\n`;
  },
});

/** A callout's first line, `> [!type] Title`, and the quote lines of its body. */
const CALLOUT_LINE = new RegExp(
  String.raw`^> \[!(${CALLOUT_TYPES.join("|")})\](?: +([^\n]*))?(?:\n|$)((?:>(?: .*)?(?:\n|$))*)`,
  "i",
);

// Callout blocks
turndown.addRule("callout", {
  filter: (node) => {
    return (
      node.nodeName === "DIV" &&
      node.getAttribute("data-type") === "callout"
    );
  },
  replacement: (content, node) => {
    const type =
      (node as HTMLElement).getAttribute("data-callout-type") || "info";
    const body = content
      .trim()
      .split("\n")
      .map((line) => (line ? `> ${line}` : ">"))
      .join("\n");
    return `\n> [!${type}]\n${body}\n\n`;
  },
});

// Mermaid diagrams — use raw textContent to preserve diagram source
turndown.addRule("mermaidDiagram", {
  filter: (node) => {
    return (
      node.nodeName === "DIV" &&
      node.getAttribute("data-type") === "mermaid-diagram"
    );
  },
  replacement: (_content, node) => {
    const el = node as HTMLElement;
    const code = el.querySelector("code");
    const source = (code ?? el).textContent?.trim() ?? "";
    return `\n\`\`\`mermaid\n${source}\n\`\`\`\n\n`;
  },
});

// Math blocks — use raw textContent to preserve LaTeX backslashes
turndown.addRule("mathBlock", {
  filter: (node) => {
    return (
      node.nodeName === "DIV" &&
      node.getAttribute("data-type") === "math-block"
    );
  },
  replacement: (_content, node) => {
    // Extract raw LaTeX from the DOM node to avoid Turndown escaping backslashes
    const el = node as HTMLElement;
    const code = el.querySelector("code");
    const latex = (code ?? el).textContent?.trim() ?? "";
    return `\n$$\n${latex}\n$$\n\n`;
  },
});

// Math inline — use raw textContent to preserve LaTeX backslashes
turndown.addRule("mathInline", {
  filter: (node) => {
    return (
      node.nodeName === "SPAN" &&
      node.getAttribute("data-type") === "math-inline"
    );
  },
  replacement: (_content, node) => {
    const latex = (node as HTMLElement).textContent?.trim() ?? "";
    return `$${latex}$`;
  },
});

// Footnote references
turndown.addRule("footnoteRef", {
  filter: (node) => {
    return (
      node.nodeName === "SUP" && node.hasAttribute("data-footnote-ref")
    );
  },
  replacement: (_content, node) => {
    const index = (node as HTMLElement).textContent || "1";
    return `[^${index}]`;
  },
});

// Footnote content
turndown.addRule("footnoteContent", {
  filter: (node) => {
    return (
      node.nodeName === "DIV" && node.hasAttribute("data-footnote-content")
    );
  },
  replacement: (content, node) => {
    const el = node as HTMLElement;
    const backRef = el.querySelector(".lettera-footnote-back");
    const index = backRef?.textContent?.replace(/\.\s*$/, "").trim() || "1";
    // Convert just the note body through turndown (not .textContent) so
    // bold/code/links survive the round-trip instead of being flattened.
    const textEl = el.querySelector(".lettera-footnote-text");
    const text = textEl ? turndown.turndown(textEl.innerHTML).trim() : content.trim();
    return `\n[^${index}]: ${text}\n`;
  },
});

// Superscript
turndown.addRule("superscript", {
  filter: (node) => {
    return node.nodeName === "SUP" && !node.hasAttribute("data-footnote-ref");
  },
  replacement: (content) => `^${content}^`,
});

// Subscript
turndown.addRule("subscript", {
  filter: "sub",
  replacement: (content) => `~${content}~`,
});

// Underline
turndown.addRule("underline", {
  filter: "u",
  replacement: (content) => `<u>${content}</u>`,
});

// GFM Tables: serialize <table> → pipe-table markdown
// We handle the full <table> in one rule to keep header-separator-body together.
turndown.addRule("gfmTable", {
  filter: "table",
  replacement: (_content, node) => {
    const el = node as HTMLElement;
    const rows = Array.from(el.querySelectorAll("tr"));
    if (rows.length === 0) return "";

    const matrix: string[][] = [];
    for (const row of rows) {
      const cells = Array.from(row.querySelectorAll("th, td"));
      matrix.push(
        cells.map((c) => {
          // Use turndown to convert cell HTML → inline markdown
          // A bare "|" would end the cell early and shift the rest of the row.
          const cellMd = turndown
            .turndown(c.innerHTML)
            .replace(/\n/g, " ")
            .replace(/\|/g, "\\|")
            .trim();
          return cellMd;
        }),
      );
    }

    // Ensure all rows have the same column count
    const colCount = Math.max(...matrix.map((r) => r.length));
    for (const row of matrix) {
      while (row.length < colCount) row.push("");
    }

    // Calculate column widths for alignment
    const widths: number[] = [];
    for (let c = 0; c < colCount; c++) {
      widths.push(Math.max(3, ...matrix.map((r) => (r[c] ?? "").length)));
    }

    const formatRow = (row: string[]) =>
      "| " + row.map((cell, i) => cell.padEnd(widths[i]!)).join(" | ") + " |";

    // Detect header: if first row uses <th> cells
    const firstRowCells = rows[0]!.querySelectorAll("th, td");
    const hasHeader = firstRowCells.length > 0 && firstRowCells[0]!.nodeName === "TH";

    const lines: string[] = [];
    if (hasHeader && matrix.length >= 1) {
      lines.push(formatRow(matrix[0]!));
      lines.push("| " + widths.map((w) => "-".repeat(w)).join(" | ") + " |");
      for (let i = 1; i < matrix.length; i++) {
        lines.push(formatRow(matrix[i]!));
      }
    } else {
      // No header — create an empty header row for valid GFM
      const emptyHeader = new Array(colCount).fill("");
      lines.push(formatRow(emptyHeader));
      lines.push("| " + widths.map((w) => "-".repeat(w)).join(" | ") + " |");
      for (const row of matrix) {
        lines.push(formatRow(row));
      }
    }

    return "\n\n" + lines.join("\n") + "\n\n";
  },
});

// Prevent turndown from processing table sub-elements individually
// (they are handled by the gfmTable rule above)
turndown.addRule("tableSection", {
  filter: ["thead", "tbody", "tfoot", "tr", "th", "td", "caption", "colgroup", "col"],
  replacement: () => "",
});

// Images: serialize with relative src + metadata as JSON comment
turndown.addRule("imageWithMetadata", {
  filter: "img",
  replacement: (_content, node) => {
    const el = node as HTMLElement;
    const src = el.getAttribute("data-relative-src") || el.getAttribute("src") || "";
    const alt = el.getAttribute("alt") || "";
    const title = el.getAttribute("title");

    // Build base markdown image
    const imgMd = title
      ? `![${alt}](${src} "${title}")`
      : `![${alt}](${src})`;

    // Collect metadata for JSON comment
    const meta: Record<string, string | number | boolean> = {};
    const w = el.getAttribute("data-width");
    if (w) meta.width = Number(w);
    const wp = el.getAttribute("data-width-preset");
    if (wp) meta.widthPreset = wp;
    const cap = el.getAttribute("data-caption");
    if (cap) meta.caption = cap;
    if (el.getAttribute("data-placeholder") === "true") {
      meta.placeholder = true;
      const phW = el.getAttribute("data-ph-width");
      if (phW) meta.phWidth = Number(phW);
      const phH = el.getAttribute("data-ph-height");
      if (phH) meta.phHeight = Number(phH);
    }

    if (Object.keys(meta).length === 0) return imgMd;
    return `${imgMd}<!-- img:${JSON.stringify(meta)} -->`;
  },
});

/**
 * Where a block extension could start in `src`, looked for only up to the first
 * blank line. marked asks every block extension this once per block, passing
 * the whole rest of the document: an unanchored search there read the rest of
 * the document at every block, and opening a novel became quadratic (2,000
 * paragraphs, 0.9 MB: 428 ms instead of 43). marked uses the index only to cut
 * the paragraph it is reading, which ends at the first blank line anyway.
 */
export function startInParagraph(src: string, mark: RegExp): number | undefined {
  const blank = src.search(/\n[ \t]*\n/);
  return (blank === -1 ? src : src.slice(0, blank)).match(mark)?.index;
}

export function htmlToMarkdown(html: string): string {
  if (!html || html === "<p></p>") return "";
  return restoreTabs(turndown.turndown(protectTabs(prepareForTurndown(html))));
}

/**
 * Two things turndown gets wrong on the editor's HTML, fixed before it runs:
 * - a variable is an empty <span>, so a mark or table cell holding only a
 *   variable looks blank and is dropped whole (`**{{titolo}}**` → nothing);
 *   giving the span its key as text keeps it, and the variable rule still
 *   writes `{{key}}` from `data-key`.
 * - turndown collapses whitespace everywhere but inside <pre>, which flattens
 *   a multi-line math block onto one line.
 */
function prepareForTurndown(html: string): string {
  return html
    .replace(
      /<span([^>]*\bdata-type="variable"[^>]*\bdata-key="([^"]*)"[^>]*)><\/span>/g,
      (_m, attrs: string, key: string) => `<span${attrs}>{{${key}}}</span>`,
    )
    .replace(
      /(<div[^>]*\bdata-type="math-block"[^>]*>)([\s\S]*?)<\/div>/g,
      (_m, open: string, latex: string) => `${open}<pre>${latex}</pre></div>`,
    );
}

// --- Markdown → HTML (for loading) ---


// Maps a footnote label (arbitrary text, e.g. "rischio") to the sequential
// integer shown to the reader and stored in the TipTap node's `index` attr.
// The label itself only ever travels as `data-footnote-id`; the visible
// number must always be a real integer or downstream `parseInt` (in
// FootnoteRef/FootnoteContent parseHTML) turns it into NaN. Cleared at the
// start of each markdownToHtml() call.
const footnoteLabelIndex = new Map<string, number>();
function footnoteDisplayIndex(label: string): number {
  if (!footnoteLabelIndex.has(label)) {
    footnoteLabelIndex.set(label, footnoteLabelIndex.size + 1);
  }
  return footnoteLabelIndex.get(label)!;
}

// Configure marked for our extensions
marked.use({
  renderer: {
    // Intercept fenced code blocks with lang "mermaid" → emit diagram div
    code({ text, lang }: { text: string; lang?: string | undefined }) {
      if (lang === "mermaid") {
        return `<div data-type="mermaid-diagram" class="lettera-mermaid-diagram"><pre><code>${escapeHtml(text)}</code></pre></div>\n`;
      }
      // Default: return false to let marked handle it
      return false;
    },
    // GFM checkbox list items: marked's default output is a bare <li> with a
    // plain <input type="checkbox">, which TipTap's TaskItem.parseHTML never
    // matches (it requires `li[data-type="taskItem"]`). Without this, every
    // "- [ ]"/"- [x]" item silently degrades to a plain bullet on import,
    // at any nesting depth, since list() below recurses into this same method.
    listitem(item: Tokens.ListItem) {
      if (!item.task) return false;
      const rawContent = this.parser.parse(item.tokens);
      // Marked already rendered its own (disabled, unstyled) checkbox inline
      // as part of the content; strip it once so it isn't duplicated next to
      // the taskItem's own <label><input> below.
      const content = rawContent.replace(/<input[^>]*type="checkbox"[^>]*>\s*/, "");
      return `<li data-type="taskItem" data-checked="${item.checked ? "true" : "false"}"><label><input type="checkbox"${item.checked ? " checked" : ""}><span></span></label><div>${content}</div></li>\n`;
    },
    list(token: Tokens.List) {
      if (!token.items.some((item) => item.task)) return false;
      const body = token.items.map((item) => this.listitem(item)).join("");
      return `<ul data-type="taskList">\n${body}</ul>\n`;
    },
  },
  extensions: [
    // Callout blocks: > [!type]
    {
      name: "callout",
      level: "block",
      start(src: string) {
        return src.match(/^> \[!/)?.index;
      },
      tokenizer(this: TokenizerThis, src: string) {
        // Body lines are any quote line, blank ones (a bare ">") included,
        // so a callout can hold several paragraphs, lists and code blocks.
        const match = src.match(CALLOUT_LINE);
        if (match) {
          const title = match[2]?.trim();
          const body = match[3]!.replace(/^> ?/gm, "").trim();
          // The title is a bold paragraph of its own, as GitHub and Obsidian
          // show it: glued to the body, it swallowed a leading list item or
          // turned a leading code block into inline code. The callout node
          // has no title attribute, so this is also how it is saved.
          const content = title ? `**${title}**\n\n${body}` : body;
          const token = {
            type: "callout",
            raw: match[0],
            calloutType: match[1]!.toLowerCase(),
            text: content,
            tokens: [] as Token[],
          };
          this.lexer.blockTokens(content, token.tokens);
          return token;
        }
        return undefined;
      },
      renderer(this: RendererThis, token: Tokens.Generic) {
        const body = this.parser.parse(token.tokens ?? []) || "<p></p>";
        return `<div data-type="callout" class="lettera-callout" data-callout-type="${token.calloutType}">${body}</div>\n`;
      },
    },
    // Math blocks: $$...$$
    {
      name: "mathBlock",
      level: "block",
      start(src: string) {
        return src.match(/^\$\$/)?.index;
      },
      tokenizer(src: string) {
        const match = src.match(/^\$\$\n([\s\S]*?)\n\$\$/);
        if (match) {
          return {
            type: "mathBlock",
            raw: match[0],
            text: match[1]!.trim(),
          };
        }
        return undefined;
      },
      renderer(token: Tokens.Generic) {
        return `<div data-type="math-block" class="lettera-math-block">${escapeHtml(token.text)}</div>\n`;
      },
    },
    // Inline math: $...$
    {
      name: "mathInline",
      level: "inline",
      start(src: string) {
        return src.match(/\$/)?.index;
      },
      tokenizer(src: string) {
        // Match $...$ but not $$...$$ (block) and not escaped \$. As in
        // Pandoc, the opening $ must be followed by a non-space, the closing
        // one preceded by a non-space and not followed by a digit, so that
        // "costa 5$ oggi e 10$ domani" stays plain text.
        const match = src.match(/^\$(?=[^\s$])([^$\n]*?[^\s\\])\$(?!\d)/);
        if (match) {
          return {
            type: "mathInline",
            raw: match[0],
            text: match[1],
          };
        }
        return undefined;
      },
      renderer(token: Tokens.Generic) {
        return `<span data-type="math-inline" class="lettera-math-inline">${escapeHtml(token.text)}</span>`;
      },
    },
    // Highlight: ==text==
    {
      name: "highlight",
      level: "inline",
      start(src: string) {
        return src.match(/==/)?.index;
      },
      tokenizer(this: TokenizerThis, src: string) {
        const match = src.match(/^==([^=]+)==/);
        if (match) {
          const token = {
            type: "highlight",
            raw: match[0],
            text: match[1]!,
            tokens: [] as Token[],
          };
          this.lexer.inlineTokens(token.text, token.tokens);
          return token;
        }
        return undefined;
      },
      renderer(this: RendererThis, token: Tokens.Generic) {
        return `<mark>${this.parser.parseInline(token.tokens ?? [])}</mark>`;
      },
    },
    // Superscript: ^text^
    {
      name: "superscript",
      level: "inline",
      start(src: string) {
        return src.match(/\^/)?.index;
      },
      tokenizer(src: string) {
        // Match ^text^ but not ^^, not ^^ at start, and don't match inside math $...$
        const match = src.match(/^\^([^^\s]+?)\^/);
        if (match) {
          return {
            type: "superscript",
            raw: match[0],
            text: match[1],
          };
        }
        return undefined;
      },
      renderer(token: Tokens.Generic) {
        return `<sup>${escapeHtml(token.text)}</sup>`;
      },
    },
    // Subscript: ~text~
    {
      name: "subscript",
      level: "inline",
      start(src: string) {
        return src.match(/~/)?.index;
      },
      tokenizer(src: string) {
        // Match ~text~ but not ~~text~~ (strikethrough)
        const match = src.match(/^~([^~\s]+?)~(?!~)/);
        if (match) {
          return {
            type: "subscript",
            raw: match[0],
            text: match[1],
          };
        }
        return undefined;
      },
      renderer(token: Tokens.Generic) {
        return `<sub>${escapeHtml(token.text)}</sub>`;
      },
    },
    // Footnote references: [^1]
    {
      name: "footnoteRef",
      level: "inline",
      start(src: string) {
        return src.match(/\[\^/)?.index;
      },
      tokenizer(src: string) {
        const match = src.match(/^\[\^([\w-]+)\](?!:)/);
        if (match) {
          return {
            type: "footnoteRef",
            raw: match[0],
            label: match[1],
          };
        }
        return undefined;
      },
      renderer(token: Tokens.Generic) {
        const id = `fn-loaded-${escapeHtml(token.label)}`;
        const displayIndex = footnoteDisplayIndex(token.label);
        return `<sup data-footnote-ref data-footnote-id="${id}" class="lettera-footnote-ref">${displayIndex}</sup>`;
      },
    },
    // Footnote definitions: [^1]: text
    // Must be registered before marked's built-in list tokenizer can
    // interpret "[^N]: text" as the start of an ordered list.
    {
      name: "footnoteDef",
      level: "block",
      start(src: string) {
        return startInParagraph(src, /\[\^[\w-]+\]:/);
      },
      tokenizer(this: TokenizerThis, src: string) {
        // Match [^label]: followed by text, consuming continuation lines
        // that are indented or part of the same paragraph
        const match = src.match(/^\[\^([\w-]+)\]:\s+([^\n]+(?:\n(?!\[\^[\w-]+\]:|\n)[^\n]+)*)/);
        if (match) {
          const text = match[2]!.replace(/\n\s*/g, " ").trim();
          const token = {
            type: "footnoteDef",
            raw: match[0],
            label: match[1],
            text,
            tokens: [] as Token[],
          };
          // Parse inline tokens so bold/italic/code/links render inside the note
          this.lexer.inlineTokens(text, token.tokens);
          return token;
        }
        return undefined;
      },
      renderer(this: RendererThis, token: Tokens.Generic) {
        const id = `fn-loaded-${escapeHtml(token.label)}`;
        const displayIndex = footnoteDisplayIndex(token.label);
        const body = this.parser.parseInline(token.tokens ?? []);
        return `<div data-footnote-content data-footnote-id="${id}" class="lettera-footnote-content"><span class="lettera-footnote-back">${displayIndex}. </span><span class="lettera-footnote-text">${body}</span></div>\n`;
      },
    },
    // Variables: {{key}}
    {
      name: "variable",
      level: "inline",
      start(src: string) {
        return src.match(/\{\{/)?.index;
      },
      tokenizer(src: string) {
        const match = src.match(/^\{\{\s*([a-zA-Z0-9_-]+)\s*\}\}/);
        if (match) {
          return {
            type: "variable",
            raw: match[0],
            key: match[1]!,
          };
        }
        return undefined;
      },
      renderer(token: Tokens.Generic) {
        return `<span data-type="variable" data-key="${escapeHtml(token.key)}"></span>`;
      },
    },
    // Layout Row: ::: layout-row
    {
      name: "layoutRow",
      level: "block",
      start(src: string) {
        return startInParagraph(src, /:::/);
      },
      tokenizer(this: TokenizerThis, src: string) {
        const match = src.match(/^:::\s+layout-row[^\n]*\n/);
        if (!match) return undefined;

        const lines = src.split("\n");
        let depth = 0;
        let matchIndex = -1;

        for (let i = 0; i < lines.length; i++) {
          const line = lines[i]!.trim();
          if (line.startsWith("::: layout-row")) {
            depth++;
          } else if (line.startsWith("::: layout-column")) {
            depth++;
          } else if (line === ":::") {
            depth--;
            if (depth === 0) {
              matchIndex = i;
              break;
            }
          }
        }

        if (matchIndex === -1) return undefined;

        const raw = lines.slice(0, matchIndex + 1).join("\n");
        const content = lines.slice(1, matchIndex).join("\n");

        const token = {
          type: "layoutRow",
          raw: raw,
          text: content,
          tokens: [] as Token[],
        };

        this.lexer.blockTokens(content, token.tokens);
        return token;
      },
      renderer(this: RendererThis, token: Tokens.Generic) {
        const body = this.parser.parse(token.tokens ?? []);
        return `<div data-type="layout-row">${body}</div>\n`;
      },
    },
    // Layout Column: ::: layout-column {width="50%"}
    {
      name: "layoutColumn",
      level: "block",
      start(src: string) {
        return startInParagraph(src, /:::/);
      },
      tokenizer(this: TokenizerThis, src: string) {
        const match = src.match(/^:::\s+layout-column(?:\s+\{width="([^"]+)"\})?[^\n]*\n/);
        if (!match) return undefined;
        const width = match[1] || "";

        const lines = src.split("\n");
        let depth = 0;
        let matchIndex = -1;

        for (let i = 0; i < lines.length; i++) {
          const line = lines[i]!.trim();
          if (line.startsWith("::: layout-row")) {
            depth++;
          } else if (line.startsWith("::: layout-column")) {
            depth++;
          } else if (line === ":::") {
            depth--;
            if (depth === 0) {
              matchIndex = i;
              break;
            }
          }
        }

        if (matchIndex === -1) return undefined;

        const raw = lines.slice(0, matchIndex + 1).join("\n");
        const content = lines.slice(1, matchIndex).join("\n");

        const token = {
          type: "layoutColumn",
          raw: raw,
          width: width,
          text: content,
          tokens: [] as Token[],
        };

        this.lexer.blockTokens(content, token.tokens);
        return token;
      },
      renderer(this: RendererThis, token: Tokens.Generic) {
        const body = this.parser.parse(token.tokens ?? []);
        const widthAttr = token.width ? ` data-width="${token.width}"` : "";
        return `<div data-type="layout-column"${widthAttr}>${body}</div>\n`;
      },
    },
  ],
});

export function extractFrontmatter(md: string): { frontmatter: string; body: string } {
  const match = md.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n?([\s\S]*)$/);
  if (match) {
    return { frontmatter: `---\n${match[1]!}\n---`, body: match[2]! };
  }
  return { frontmatter: "", body: md };
}

/**
 * Inverse of `extractFrontmatter`: the text to write to disk for a document
 * whose frontmatter was set aside when it was opened. The frontmatter never
 * reaches the editor, so any save path that skips this drops it from the file.
 */
export function composeMarkdownFile(markdown: string, frontmatter?: string): string {
  return frontmatter ? `${frontmatter}\n\n${markdown}` : markdown;
}

/**
 * The rich-text fields of the Markdown document `text` read from `path`: the
 * frontmatter is set aside, and the body is rendered with its relative image
 * paths resolved against the document's folder.
 */
export function markdownToRichTab(text: string, path: string): { content: string; frontmatter?: string } {
  const extracted = extractFrontmatter(text);
  const content = resolveImagePaths(markdownToHtml(extracted.body), getFolderPath(path));
  return extracted.frontmatter ? { content, frontmatter: extracted.frontmatter } : { content };
}

export function markdownToHtml(md: string): string {
  if (!md.trim()) return "";
  footnoteLabelIndex.clear();
  const rawHtml = marked.parse(md, { async: false }) as string;
  // Must run before sanitizeHtml: DOMPurify strips HTML comments unconditionally,
  // so the <!-- img:{...} --> metadata comment has to be consumed into data-*
  // attributes (which the sanitizer's allow-list preserves) before that happens.
  return keepTabsInHtml(sanitizeHtml(mergeImageMetadataComments(rawHtml)));
}

/**
 * Sanitize HTML that is loaded verbatim into the editor/preview (i.e. a document
 * whose on-disk content is already HTML rather than Markdown). Passing it through
 * the same DOMPurify allow-list as generated Markdown ensures externally-authored
 * or tampered files cannot inject active content when rendered in the webview.
 */
export function sanitizeStoredHtml(html: string): string {
  if (!html.trim()) return "";
  return sanitizeHtml(html);
}

// --- File format detection ---

export function isMarkdownContent(content: string): boolean {
  // If it starts with HTML tags, it's likely HTML from a previous save
  const trimmed = content.trimStart();
  return !trimmed.startsWith("<");
}

// --- Image path resolution (for loading) ---

/**
 * Parses <!-- img:{...} --> metadata comments emitted by the `imageWithMetadata`
 * turndown rule and merges them into the preceding <img> tag as data-* attributes.
 * Must run on raw (pre-sanitize) HTML: DOMPurify strips HTML comments
 * unconditionally, so by the time sanitizeHtml() has run the comment is gone.
 */
function mergeImageMetadataComments(html: string): string {
  return html.replace(
    /(<img\s[^>]*>)\s*<!--\s*img:(.*?)-->/g,
    (_match, imgTag: string, jsonStr: string) => {
      try {
        const meta = JSON.parse(jsonStr.trim());
        let attrs = "";
        if (meta.width != null) attrs += ` data-width="${meta.width}"`;
        if (meta.widthPreset) attrs += ` data-width-preset="${meta.widthPreset}"`;
        if (meta.caption) attrs += ` data-caption="${meta.caption.replace(/"/g, "&quot;")}"`;
        if (meta.placeholder) {
          attrs += ` data-placeholder="true"`;
          if (meta.phWidth != null) attrs += ` data-ph-width="${meta.phWidth}"`;
          if (meta.phHeight != null) attrs += ` data-ph-height="${meta.phHeight}"`;
        }
        // Insert attrs before the closing >
        return imgTag.replace(/>$/, `${attrs}>`);
      } catch {
        // Invalid JSON — return original img without modification
        return imgTag;
      }
    }
  );
}

/**
 * The path in the `src` attribute of a relative image. In the HTML it has its
 * entities, and marked writes accents and spaces as in a web address
 * (`Perch%C3%A9/a%20b.png`): the file on disk has neither.
 */
function pathInSrc(src: string): string {
  const path = src
    .replace(/&nbsp;/g, "\u00a0")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&amp;/g, "&");
  try {
    return decodeURIComponent(path);
  } catch {
    // A "%" that stands for itself, as in "100%.png".
    return path;
  }
}

/**
 * Resolves relative image paths in HTML to localfile:// URLs for webview rendering.
 * Adds data-relative-src to preserve the original relative path for round-trip.
 *
 * Must run AFTER sanitizeHtml (i.e. on markdownToHtml's output, not before):
 * DOMPurify's URI-scheme allow-list doesn't recognize the custom localfile://
 * protocol and would strip the attribute if this ran first.
 *
 * @param html - The HTML string from markdownToHtml
 * @param docDir - The absolute directory of the current document
 */
export function resolveImagePaths(html: string, docDir: string): string {
  const sep = docDir.includes("/") ? "/" : "\\";

  const result = html.replace(
    /<img(\s[^>]*?)src="([^"]+)"([^>]*?)>/g,
    (_match, before: string, src: string, after: string) => {
      // Skip absolute URLs / data URIs / already-resolved protocol URLs
      if (/^(https?:|data:|blob:|asset:|localfile:)/.test(src)) {
        return `<img${before}src="${src}"${after}>`;
      }

      // Resolve relative path to absolute, then to localfile:// URL
      const absolutePath = [docDir, ...pathInSrc(src).split("/")].join(sep);
      const localUrl = toLocalFileUrl(absolutePath);

      return `<img${before}src="${localUrl}" data-relative-src="${src}"${after}>`;
    }
  );

  return result;
}
