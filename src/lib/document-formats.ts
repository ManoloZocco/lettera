import { getExtension, getFolderPath, joinPath, nameInFolder, renamedPath } from "@/lib/path-utils";

/**
 * Markdown documents, opened in the rich-text (TipTap) editor. The one list
 * every module asks; the "Markdown Document" file association in
 * tauri.conf.json and MARKDOWN_EXTENSIONS in src-tauri/src/document_formats.rs
 * must say the same, and tests check it (document-formats.test.ts, and the
 * Rust module's own). MDX, R Markdown and Org stay out: TipTap would drop the
 * components, or rewrite the syntax it does not know.
 */
export const MARKDOWN_EXTENSIONS = ["md", "markdown", "mdown", "mkd"] as const;

/**
 * Plain-text files that may hold prose: chapters of a project, notes. The
 * same as PROSE_TEXT_EXTENSIONS in src-tauri/src/document_formats.rs.
 */
export const PROSE_TEXT_EXTENSIONS = ["txt", "text"] as const;

/**
 * What is read as a written document, however it opens: the search, the sync,
 * the previews in the sidebar and the projects take these. MDX is one of them,
 * though it opens as code. `is_text_document` in
 * src-tauri/src/document_formats.rs says the same.
 */
export const TEXT_DOCUMENT_EXTENSIONS: readonly string[] = [...MARKDOWN_EXTENSIONS, ...PROSE_TEXT_EXTENSIONS, "mdx"];

/** Documents converted to Markdown on open (import pipeline). */
export const IMPORT_EXTENSIONS = ["docx", "odt", "rtf"] as const;
export type ImportExtension = (typeof IMPORT_EXTENSIONS)[number];

/**
 * Extensions opened verbatim in the code view. Used for dialog filters and
 * file associations; any unknown or missing extension is also treated as code.
 */
export const CODE_EXTENSIONS: readonly string[] = [
  "txt", "text", "mdx", "log", "csv", "tsv", "ini", "conf", "cfg", "env", "properties",
  "bat", "cmd", "ps1", "sh", "bash", "zsh", "fish",
  "py", "c", "h", "cpp", "cc", "cxx", "hpp", "hh", "rs", "go", "java", "kt",
  "js", "mjs", "cjs", "jsx", "ts", "tsx",
  "json", "jsonc", "yaml", "yml", "toml", "xml", "svg", "plist",
  "css", "scss", "less", "sql", "html", "htm",
  "php", "rb", "lua", "swift", "r", "pl",
];

/** What else a file next to the documents may be: only a name that ends so can change the extension of a file. */
const OTHER_EXTENSIONS: readonly string[] = [
  "org", "rmd", "qmd", "tex", "bib", "pdf", "epub", "doc", "xls", "xlsx",
  "jpg", "jpeg", "png", "gif", "webp", "avif", "bmp", "ico", "heic", "tif", "tiff",
];

const KNOWN_EXTENSIONS = new Set<string>([
  ...MARKDOWN_EXTENSIONS, ...PROSE_TEXT_EXTENSIONS, ...IMPORT_EXTENSIONS, ...CODE_EXTENSIONS, ...OTHER_EXTENSIONS,
]);

/**
 * The path of a file or folder after the user rewrote its whole name, extension
 * included. «uno.txt» changes the extension of a file; «Capitolo 1.2» does not
 * have one, and the file keeps its own: without it, it would leave the backups
 * and the sync.
 */
export function renamedEntryPath(path: string, name: string, isDirectory: boolean): string {
  const clean = nameInFolder(name);
  return isDirectory || KNOWN_EXTENSIONS.has(getExtension(clean))
    ? joinPath(getFolderPath(path), clean)
    : renamedPath(path, clean);
}

/**
 * The path of a new file: «appunti» is Markdown, or it would open as plain
 * text. «uno.txt» and a hidden file such as «.gitignore» are what they say.
 */
export function newEntryPath(folder: string, name: string, isDirectory: boolean): string {
  const clean = nameInFolder(name);
  return isDirectory || clean.startsWith(".")
    ? joinPath(folder, clean)
    : renamedEntryPath(joinPath(folder, "x.md"), clean, false);
}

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
    { name: t("dialog.filter.txt", { defaultValue: "Text Document (*.txt)" }), extensions: ["txt"] },
  ];
}
