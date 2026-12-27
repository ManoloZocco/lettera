import TurndownService from "turndown";
import mammoth from "mammoth";
import { parseRTF, toHTML } from "@jonahschulte/rtf-toolkit";
import { readFile as readBinaryFile, stat } from "@tauri-apps/plugin-fs";
import { readFile, writeBinaryFile, createDirectory } from "@/lib/tauri";
import { parseOdt } from "@/lib/import-odt";
import { getFileName, getFolderPath, stripExtension, getExtension, joinPath } from "@/lib/path-utils";
import { MARKDOWN_EXTENSIONS, IMPORT_EXTENSIONS, CODE_EXTENSIONS } from "@/lib/document-formats";
import { sanitizeHtml } from "@/lib/sanitize";
import { importWithRust, usesRustImport } from "@/lib/import-rust";

// ── Shared types ──────────────────────────────────────────

export interface ExtractedImage {
  filename: string;
  data: Uint8Array;
}

export interface ParseResult {
  html: string;
  images: ExtractedImage[];
  warnings: string[];
}

export interface ImportResult {
  markdown: string;
  title: string;
  warnings: string[];
  assetsDir?: string;
}

const MAX_FILE_SIZE = 50 * 1024 * 1024; // 50 MB
export const IMG_PLACEHOLDER_PREFIX = "__IMPORT_IMG__";

// ── Dedicated Turndown instance for import ────────────────

const importTurndown = new TurndownService({
  headingStyle: "atx",
  hr: "---",
  bulletListMarker: "-",
  codeBlockStyle: "fenced",
  fence: "```",
  emDelimiter: "*",
  strongDelimiter: "**",
  linkStyle: "inlined",
});

importTurndown.addRule("strikethrough", {
  filter: ["s", "del"],
  replacement: (content) => `~~${content}~~`,
});

importTurndown.addRule("highlight", {
  filter: "mark",
  replacement: (content) => `==${content}==`,
});

importTurndown.addRule("underline", {
  filter: "u",
  replacement: (content) => `<u>${content}</u>`,
});

/**
 * Convert HTML to Markdown using the import-dedicated Turndown instance.
 * This instance does NOT have TipTap-specific rules (callout, math, footnote).
 */
function importHtmlToMarkdown(html: string): string {
  if (!html || html === "<p></p>") return "";
  return importTurndown.turndown(html);
}

// ── Format parsers ────────────────────────────────────────

function parseTxt(content: string): ParseResult {
  const paragraphs = content
    .split(/\r?\n\r?\n/)
    .filter((p) => p.trim())
    .map((p) => `<p>${p.replace(/\r?\n/g, "<br>")}</p>`)
    .join("\n");

  return { html: paragraphs, images: [], warnings: [] };
}

function parseHtml(content: string): ParseResult {
  const bodyMatch = content.match(/<body[^>]*>([\s\S]*?)<\/body>/i);
  const html = bodyMatch ? bodyMatch[1]! : content;
  return { html, images: [], warnings: [] };
}

async function parseDocx(data: Uint8Array): Promise<ParseResult> {
  const images: ExtractedImage[] = [];
  let imageCounter = 0;

  const result = await mammoth.convertToHtml(
    { arrayBuffer: data.buffer as ArrayBuffer },
    {
      convertImage: mammoth.images.imgElement((image) => {
        imageCounter++;
        const ext = image.contentType.split("/")[1] || "png";
        const filename = `img${String(imageCounter).padStart(3, "0")}.${ext}`;

        return image.read("base64").then((base64Data) => {
          const bytes = Uint8Array.from(atob(base64Data), (c) => c.charCodeAt(0));
          images.push({ filename, data: bytes });
          return { src: `${IMG_PLACEHOLDER_PREFIX}${filename}` };
        });
      }),
    }
  );

  const warnings = (result.messages ?? [])
    .filter((msg) => msg.type === "warning")
    .map((msg) => msg.message);

  return { html: result.value, images, warnings };
}

async function parseRtf(content: string): Promise<ParseResult> {
  const warnings: string[] = [];

  try {
    const doc = parseRTF(content);
    const html = toHTML(doc);
    return { html, images: [], warnings };
  } catch (err) {
    warnings.push(`RTF parsing error: ${err instanceof Error ? err.message : String(err)}`);
    return parseTxt(content);
  }
}

// ── Image handling ────────────────────────────────────────

async function saveImages(
  images: ExtractedImage[],
  sourceFilePath: string,
): Promise<{ assetsDir: string; pathMap: Map<string, string> }> {
  const baseName = stripExtension(getFileName(sourceFilePath));
  const dir = getFolderPath(sourceFilePath);
  const assetsDir = joinPath(dir, `${baseName}_assets`);
  const pathMap = new Map<string, string>();

  // Create assets directory (ignore "already exists" errors)
  try {
    await createDirectory(assetsDir);
  } catch {
    // Directory already exists — safe to continue
  }

  // Save all images in parallel
  await Promise.all(
    images.map(async (image) => {
      const imagePath = joinPath(assetsDir, image.filename);
      await writeBinaryFile(imagePath, image.data);
      pathMap.set(
        `${IMG_PLACEHOLDER_PREFIX}${image.filename}`,
        `${baseName}_assets/${image.filename}`,
      );
    }),
  );

  return { assetsDir, pathMap };
}

function replaceImagePlaceholders(
  html: string,
  pathMap: Map<string, string>,
): string {
  let result = html;
  for (const [placeholder, relativePath] of pathMap) {
    // `String.prototype.replaceAll` depends on TS/lib target; keep it compatible
    // by using split/join with the placeholder as a plain string.
    result = result.split(placeholder).join(relativePath);
  }
  return result;
}

// ── Main import function ──────────────────────────────────

async function importFile(filePath: string): Promise<ImportResult> {
  const fileName = getFileName(filePath);
  const ext = getExtension(filePath);
  const title = stripExtension(fileName);

  const fileInfo = await stat(filePath);
  if (fileInfo.size > MAX_FILE_SIZE) {
    throw new Error("FILE_TOO_LARGE");
  }

  let parseResult: ParseResult;

  switch (ext) {
    case "txt": {
      const content = await readFile(filePath);
      parseResult = parseTxt(content);
      break;
    }
    case "html":
    case "htm": {
      const content = await readFile(filePath);
      parseResult = parseHtml(content);
      break;
    }
    case "docx": {
      const data = await readBinaryFile(filePath);
      parseResult = await parseDocx(data);
      break;
    }
    case "rtf": {
      const content = await readFile(filePath);
      parseResult = await parseRtf(content);
      break;
    }
    case "odt": {
      const data = await readBinaryFile(filePath);
      parseResult = await parseOdt(data);
      break;
    }
    default:
      throw new Error("UNSUPPORTED_FORMAT");
  }

  // The same DOMPurify allow-list the editor's own HTML goes through. The
  // result is only ever parsed inertly by Turndown, and the Markdown it yields
  // is sanitized again on its way into the editor (markdownToHtml); this pass
  // keeps the intermediate HTML clean as well.
  const sanitizedHtml = sanitizeHtml(parseResult.html);

  let assetsDir: string | undefined;
  let finalHtml = sanitizedHtml;

  if (parseResult.images.length > 0) {
    const { assetsDir: dir, pathMap } = await saveImages(
      parseResult.images,
      filePath,
    );
    assetsDir = dir;
    finalHtml = replaceImagePlaceholders(sanitizedHtml, pathMap);
  }

  const markdown = importHtmlToMarkdown(finalHtml);

  return {
    markdown,
    title,
    warnings: parseResult.warnings,
    assetsDir,
  };
}

// ── Supported import extensions ───────────────────────────

const ALL_SUPPORTED_EXTENSIONS = [...MARKDOWN_EXTENSIONS, ...IMPORT_EXTENSIONS, ...CODE_EXTENSIONS];

// ── Shared open/import UI flow ───────────────────────────

/**
 * Unified "Open file" workflow: opens a file dialog that accepts ALL supported
 * formats and hands the choice to `openFile`, which decides by extension:
 * Markdown opens in the editor, plain text and code in the code view, and
 * docx/odt/rtf go through `openImportedFile`.
 */
export async function handleOpenOrImportFlow(
  t: (key: string, opts?: Record<string, string>) => string,
): Promise<void> {
  const { open } = await import("@tauri-apps/plugin-dialog");
  const { useAppStore } = await import("@/stores/app-store");

  const selected = await open({
    multiple: false,
    filters: [
      { name: t("dialog.allSupportedFormats"), extensions: ALL_SUPPORTED_EXTENSIONS },
      { name: t("dialog.markdown"), extensions: [...MARKDOWN_EXTENSIONS] },
      { name: t("dialog.codeFormats"), extensions: [...CODE_EXTENSIONS] },
      { name: t("dialog.importFormats"), extensions: [...IMPORT_EXTENSIONS] },
      { name: t("dialog.allFiles"), extensions: ["*"] },
    ],
    title: t("dialog.openTitle"),
  });

  if (!selected) return;
  await useAppStore.getState().openFile(selected as string);
}

/**
 * Converts a docx/odt/rtf file to Markdown and opens it as a new, unsaved tab;
 * the original file is never written. It opens in the pane that `pane` says once
 * it is read, or in the one in use.
 */
export async function openImportedFile(
  filePath: string,
  t: (key: string, opts?: Record<string, string>) => string,
  pane?: () => 0 | 1,
): Promise<void> {
  const { useAppStore } = await import("@/stores/app-store");
  const { markdownToHtml } = await import("@/lib/markdown");
  const { toast } = await import("sonner");

  useAppStore.getState().setImportState("importing");

  try {
    const { settings, newDocument } = useAppStore.getState();
    const fromRust = usesRustImport(filePath, settings.rustImport) ? await importWithRust(filePath) : null;

    let warnings: string[];
    if (fromRust) {
      const { parsedDoc } = fromRust;
      newDocument(parsedDoc.html, stripExtension(getFileName(filePath)), parsedDoc, pane?.());
      warnings = fromRust.warnings.map(({ kind, count }) =>
        t(`import.lost.${kind}`, count === undefined ? {} : { count: String(count) }),
      );
    } else {
      const result = await importFile(filePath);
      newDocument(markdownToHtml(result.markdown), result.title, undefined, pane?.());
      warnings = result.warnings;
    }

    if (warnings.length > 0) {
      toast.warning(
        t("import.warnings", { list: warnings.join(", ") }),
        { duration: 8000 },
      );
    } else {
      toast.success(t("import.success"), { duration: 3000 });
    }
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    if (msg === "FILE_TOO_LARGE") {
      toast.error(t("import.fileTooLarge"));
    } else if (msg === "ENCRYPTED") {
      toast.error(t("import.encrypted"));
    } else if (msg === "UNSUPPORTED_FORMAT") {
      toast.error(t("import.unsupportedFormat"));
    } else {
      toast.error(t("import.error"));
      console.error("Import failed:", err);
    }
  } finally {
    useAppStore.getState().setImportState("idle");
  }
}
