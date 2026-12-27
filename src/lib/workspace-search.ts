import { readDirectory, readFile } from "@/lib/tauri";
import { TEXT_DOCUMENT_EXTENSIONS } from "@/lib/document-formats";
import { getExtension } from "@/lib/path-utils";
import type { FileEntry } from "@/stores/app-store";

export interface SearchHit {
  path: string;
  line: number;
  snippet: string;
  matchStart: number;
  matchLength: number;
}

export interface SearchOptions {
  caseSensitive: boolean;
  wholeWord: boolean;
  regex: boolean;
}

function hasTextExtension(name: string): boolean {
  return TEXT_DOCUMENT_EXTENSIONS.includes(getExtension(name));
}

/**
 * Recursively walk a directory tree and collect paths of markdown/text files.
 * `read_directory` returns the tree only down to a fixed depth and leaves
 * deeper folders without `children`; those are listed again on their own.
 */
export async function listMarkdownFiles(root: string): Promise<string[]> {
  const out: string[] = [];
  const walk = async (entries: FileEntry[]) => {
    for (const entry of entries) {
      if (entry.isDirectory) {
        await walk(entry.children ?? (await readDirectory(entry.path)));
      } else if (hasTextExtension(entry.name)) {
        out.push(entry.path);
      }
    }
  };
  await walk(await readDirectory(root));
  return out;
}

/** Thin wrapper so callers don't need to import Tauri directly. */
export async function readMarkdownFile(path: string): Promise<string> {
  return readFile(path);
}

/**
 * Build a user-facing snippet for a match on a single line, centered around
 * the match with up to `pad` characters of context on each side. Inserts an
 * ellipsis when truncating. Returns a `SearchHit` with `matchStart` /
 * `matchLength` expressed as offsets into the *snippet* (not the original line).
 */
export function buildSnippet(
  path: string,
  line: number,
  lineText: string,
  matchIndex: number,
  matchLength: number,
  pad = 20,
): SearchHit {
  const ell = "…";
  const startRaw = matchIndex - pad;
  const endRaw = matchIndex + matchLength + pad;
  const start = Math.max(0, startRaw);
  const end = Math.min(lineText.length, endRaw);
  const prefix = start > 0 ? ell : "";
  const suffix = end < lineText.length ? ell : "";
  const core = lineText.slice(start, end);
  const snippet = `${prefix}${core}${suffix}`;
  const snippetMatchStart = prefix.length + (matchIndex - start);
  return {
    path,
    line,
    snippet,
    matchStart: snippetMatchStart,
    matchLength,
  };
}

/**
 * Escape a string for safe inclusion in a RegExp. Handles all standard
 * metacharacters so plain-text queries don't accidentally become patterns.
 */
function escapeRegExp(source: string): string {
  return source.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/** Build a RegExp from a query + options. Returns null on invalid regex. */
export function buildSearchRegex(
  query: string,
  options: SearchOptions,
): RegExp | null {
  if (!query) return null;
  const flags = options.caseSensitive ? "g" : "gi";
  try {
    let source = options.regex ? query : escapeRegExp(query);
    if (options.wholeWord) source = `\\b${source}\\b`;
    return new RegExp(source, flags);
  } catch {
    return null;
  }
}
