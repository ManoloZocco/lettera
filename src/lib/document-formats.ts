import { getExtension } from "@/lib/path-utils";

/**
 * Markdown documents, opened in the rich-text (TipTap) editor. The one list
 * every module asks; the "Markdown Document" file association in
 * tauri.conf.json and MARKDOWN_EXTENSIONS in src-tauri/src/document_formats.rs
 * must say the same, and tests check it (document-formats.test.ts, and the
 * Rust module's own). R Markdown and Org stay out: TipTap would rewrite the
 * syntax it does not know.
 */
export const MARKDOWN_EXTENSIONS = ["md", "markdown", "mdx", "mdown", "mkd"] as const;

/**
 * Plain-text files that may hold prose: chapters of a project, notes. The
 * same as PROSE_TEXT_EXTENSIONS in src-tauri/src/document_formats.rs.
 */
export const PROSE_TEXT_EXTENSIONS = ["txt", "text"] as const;

/** Documents converted to Markdown on open (import pipeline). */
export const IMPORT_EXTENSIONS = ["docx", "odt", "rtf"] as const;
export type ImportExtension = (typeof IMPORT_EXTENSIONS)[number];

/**
 * Extensions opened verbatim in the code view. Used for dialog filters and
 * file associations; any unknown or missing extension is also treated as code.
 */
export const CODE_EXTENSIONS: readonly string[] = [
  "txt", "text", "log", "csv", "tsv", "ini", "conf", "cfg", "env", "properties",
  "bat", "cmd", "ps1", "sh", "bash", "zsh", "fish",
  "py", "c", "h", "cpp", "cc", "cxx", "hpp", "hh", "rs", "go", "java", "kt",
  "js", "mjs", "cjs", "jsx", "ts", "tsx",
  "json", "jsonc", "yaml", "yml", "toml", "xml", "svg", "plist",
  "css", "scss", "less", "sql", "html", "htm",
  "php", "rb", "lua", "swift", "r", "pl",
];

export type OpenKind = "rich" | "import" | "code";

/** Decides how a (non-image) file is opened, based on its extension alone. */
export function classifyByExtension(path: string): OpenKind {
  if (isMarkdownPath(path)) return "rich";
  const ext = getExtension(path);
  if ((IMPORT_EXTENSIONS as readonly string[]).includes(ext)) return "import";
  return "code";
}

/** A Markdown file, which opens in the rich-text editor. */
export function isMarkdownPath(path: string): boolean {
  return (MARKDOWN_EXTENSIONS as readonly string[]).includes(getExtension(path));
}

/** Plain-text files that may be prose inside a Lettera project. */
export function isProjectProseCandidate(path: string): boolean {
  return (PROSE_TEXT_EXTENSIONS as readonly string[]).includes(getExtension(path));
}

export interface SaveDialogFilter {
  name: string;
  extensions: string[];
}

export function getSaveDialogFilters(
  t: (key: string, options?: { defaultValue?: string }) => string,
): SaveDialogFilter[] {
  return [
    { name: t("dialog.filter.md", { defaultValue: "Markdown (*.md)" }), extensions: ["md"] },
    { name: t("dialog.filter.markdown", { defaultValue: "Markdown (*.markdown)" }), extensions: ["markdown"] },
    { name: t("dialog.filter.mdx", { defaultValue: "MDX (*.mdx)" }), extensions: ["mdx"] },
    { name: t("dialog.filter.txt", { defaultValue: "Text Document (*.txt)" }), extensions: ["txt"] },
  ];
}
