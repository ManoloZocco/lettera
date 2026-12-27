import type { Extension } from "@codemirror/state";
import i18n from "@/i18n";
import { getExtension } from "@/lib/path-utils";
import { MARKDOWN_EXTENSIONS } from "@/lib/document-formats";

/** "markdown" is a document that can go back to the rich-text editor; "mdx", with the same colors, never does. */
export type CodeLanguageId =
  | "javascript" | "typescript" | "jsx" | "tsx"
  | "python" | "rust" | "cpp" | "json" | "html" | "css" | "xml" | "yaml"
  | "sql" | "java" | "go" | "shell" | "toml" | "ini" | "powershell" | "markdown" | "mdx" | "plain";

/** The Markdown extensions, each highlighted as Markdown. */
const MARKDOWN_LANGUAGE: Record<string, CodeLanguageId> = Object.fromEntries(
  MARKDOWN_EXTENSIONS.map((ext) => [ext, "markdown" as const] as const),
);

const EXTENSION_LANGUAGE: Record<string, CodeLanguageId> = {
  ...MARKDOWN_LANGUAGE, mdx: "mdx",
  js: "javascript", mjs: "javascript", cjs: "javascript",
  ts: "typescript", jsx: "jsx", tsx: "tsx",
  py: "python", rs: "rust",
  c: "cpp", h: "cpp", cpp: "cpp", cc: "cpp", cxx: "cpp", hpp: "cpp", hh: "cpp",
  json: "json", jsonc: "json",
  html: "html", htm: "html",
  css: "css", scss: "css", less: "css",
  xml: "xml", svg: "xml", plist: "xml",
  yaml: "yaml", yml: "yaml",
  sql: "sql", java: "java", go: "go",
  sh: "shell", bash: "shell", zsh: "shell", fish: "shell",
  toml: "toml",
  ini: "ini", conf: "ini", cfg: "ini", env: "ini", properties: "ini",
  ps1: "powershell",
  // txt, text, log, csv, tsv, bat, cmd and unknown extensions: plain
};

export function codeLanguageForPath(path: string): CodeLanguageId {
  return EXTENSION_LANGUAGE[getExtension(path)] ?? "plain";
}

const LANGUAGE_LABELS: Record<Exclude<CodeLanguageId, "plain">, string> = {
  javascript: "JavaScript",
  typescript: "TypeScript",
  jsx: "JSX",
  tsx: "TSX",
  python: "Python",
  rust: "Rust",
  cpp: "C / C++",
  json: "JSON",
  html: "HTML",
  css: "CSS",
  xml: "XML",
  yaml: "YAML",
  sql: "SQL",
  java: "Java",
  go: "Go",
  shell: "Shell",
  toml: "TOML",
  ini: "INI",
  powershell: "PowerShell",
  markdown: "Markdown",
  mdx: "MDX",
};

export function codeLanguageLabel(id: CodeLanguageId): string {
  if (id === "plain") return i18n.t("code.language.plain", "Plain text");
  return LANGUAGE_LABELS[id];
}

async function legacy(
  load: () => Promise<Record<string, unknown>>,
  name: string,
): Promise<Extension> {
  const [{ StreamLanguage }, mod] = await Promise.all([
    import("@codemirror/language"),
    load(),
  ]);
  return StreamLanguage.define(mod[name] as Parameters<typeof StreamLanguage.define>[0]);
}

/** Loads the CodeMirror language extension for `id` (one dynamic import each). */
export async function loadCodeLanguage(id: CodeLanguageId): Promise<Extension | null> {
  switch (id) {
    case "javascript": return (await import("@codemirror/lang-javascript")).javascript();
    case "typescript": return (await import("@codemirror/lang-javascript")).javascript({ typescript: true });
    case "jsx": return (await import("@codemirror/lang-javascript")).javascript({ jsx: true });
    case "tsx": return (await import("@codemirror/lang-javascript")).javascript({ jsx: true, typescript: true });
    case "python": return (await import("@codemirror/lang-python")).python();
    case "rust": return (await import("@codemirror/lang-rust")).rust();
    case "cpp": return (await import("@codemirror/lang-cpp")).cpp();
    case "json": return (await import("@codemirror/lang-json")).json();
    case "html": return (await import("@codemirror/lang-html")).html();
    case "css": return (await import("@codemirror/lang-css")).css();
    case "xml": return (await import("@codemirror/lang-xml")).xml();
    case "yaml": return (await import("@codemirror/lang-yaml")).yaml();
    case "sql": return (await import("@codemirror/lang-sql")).sql();
    case "java": return (await import("@codemirror/lang-java")).java();
    case "go": return (await import("@codemirror/lang-go")).go();
    case "shell": return legacy(() => import("@codemirror/legacy-modes/mode/shell"), "shell");
    case "toml": return legacy(() => import("@codemirror/legacy-modes/mode/toml"), "toml");
    case "ini": return legacy(() => import("@codemirror/legacy-modes/mode/properties"), "properties");
    case "powershell": return legacy(() => import("@codemirror/legacy-modes/mode/powershell"), "powerShell");
    case "markdown":
    case "mdx": return (await import("@codemirror/lang-markdown")).markdown();
    case "plain": return null;
  }
}
