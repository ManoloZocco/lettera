import { readFile, fileExists, readDirectory, saveJsonFile, registerTrustedScope } from "@/lib/tauri";
import { joinPath } from "@/lib/path-utils";
import { MARKDOWN_EXTENSIONS, PROSE_TEXT_EXTENSIONS } from "@/lib/document-formats";

const MANIFEST_FILENAME = "lettera.json";
const BINDER_VERSION = "1";

/** Text formats included when building a project tree from a folder. */
const PROJECT_TEXT_EXTENSIONS = new Set<string>([...MARKDOWN_EXTENSIONS, ...PROSE_TEXT_EXTENSIONS]);

export interface BinderItem {
  id: string;
  type: "file" | "folder";
  path?: string;
  title: string;
  children?: BinderItem[];
}

export type CompileSeparator = "pageBreak" | "horizontalRule" | "extraSpace";
export type CompilePageNumberPosition = "bottomCenter" | "bottomRight";

export interface CompileConfig {
  separator: CompileSeparator;
  autoHeading: boolean;
  headingLevel: 1 | 2 | 3;
  fontFamily: string;
  fontSizePt: number;
  lineSpacing: "single" | "onePointFive" | "double";
  margins: "narrow" | "normal" | "wide";
  pageNumbers: boolean;
  pageNumberPosition: CompilePageNumberPosition;
  /** IDs of documents to include (subset of tree). Empty = all. */
  selectedDocIds: string[];
  /** Custom ordering of document IDs for compilation. Empty = tree order. */
  docOrder: string[];
  variables?: Record<string, string>;
}

export const DEFAULT_COMPILE_CONFIG: CompileConfig = {
  separator: "pageBreak",
  autoHeading: true,
  headingLevel: 1,
  fontFamily: "Literata",
  fontSizePt: 11,
  lineSpacing: "onePointFive",
  margins: "normal",
  pageNumbers: true,
  pageNumberPosition: "bottomCenter",
  selectedDocIds: [],
  docOrder: [],
  variables: {},
};

export interface BinderManifest {
  binderVersion: string;
  title: string;
  tree: BinderItem[];
  compileConfig?: CompileConfig;
}

export function parseManifest(raw: string): BinderManifest {
  return JSON.parse(raw) as BinderManifest;
}

export function serializeManifest(manifest: BinderManifest): string {
  return JSON.stringify(manifest, null, 2);
}

export async function loadProjectManifest(projectDir: string): Promise<BinderManifest | null> {
  await registerTrustedScope(projectDir);
  const manifestPath = joinPath(projectDir, MANIFEST_FILENAME);
  const exists = await fileExists(manifestPath);
  if (!exists) return null;
  try {
    const raw = await readFile(manifestPath);
    return parseManifest(raw);
  } catch {
    return null;
  }
}

export async function saveProjectManifest(projectDir: string, manifest: BinderManifest): Promise<void> {
  const manifestPath = joinPath(projectDir, MANIFEST_FILENAME);
  await saveJsonFile(manifestPath, manifest);
}

function generateItemId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `item-${Date.now()}-${Math.floor(Math.random() * 1e9)}`;
}

function stripTextExtension(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(0, dot) : name;
}

/** Minimal structural shape of the entries returned by readDirectory. */
interface DirEntry {
  name: string;
  isDirectory: boolean;
  children?: DirEntry[];
}

/**
 * Convert a directory listing into a BinderItem tree, keeping only text
 * documents (and the folders that contain them). Paths are relative to the
 * project root, as expected by `loadCompileDocuments`.
 */
export function buildBinderTree(entries: DirEntry[], parentPath = ""): BinderItem[] {
  const items: BinderItem[] = [];
  for (const entry of entries) {
    const relPath = parentPath ? `${parentPath}/${entry.name}` : entry.name;
    if (entry.isDirectory) {
      const children = buildBinderTree(entry.children ?? [], relPath);
      if (children.length > 0) {
        items.push({
          id: generateItemId(),
          type: "folder",
          title: entry.name,
          children,
        });
      }
    } else {
      const ext = entry.name.slice(entry.name.lastIndexOf(".") + 1).toLowerCase();
      if (!PROJECT_TEXT_EXTENSIONS.has(ext)) continue;
      items.push({
        id: generateItemId(),
        type: "file",
        path: relPath,
        title: stripTextExtension(entry.name),
      });
    }
  }
  return items;
}

function collectFilePaths(tree: BinderItem[], into = new Set<string>()): Set<string> {
  for (const item of tree) {
    if (item.type === "file" && item.path) into.add(item.path);
    if (item.children) collectFilePaths(item.children, into);
  }
  return into;
}

/**
 * Re-scan the project folder and append any text documents that are not yet
 * in the manifest tree (new files created after the project was set up).
 * Existing items, ids and ordering are left untouched. Returns the original
 * manifest instance when nothing changed.
 */
export async function syncManifestWithFolder(
  projectDir: string,
  manifest: BinderManifest,
): Promise<{ manifest: BinderManifest; changed: boolean }> {
  let entries;
  try {
    entries = await readDirectory(projectDir);
  } catch {
    return { manifest, changed: false };
  }

  const known = collectFilePaths(manifest.tree);
  const fresh = buildBinderTree(entries);
  const newFiles: BinderItem[] = [];
  const walk = (items: BinderItem[]) => {
    for (const item of items) {
      if (item.type === "file" && item.path && !known.has(item.path)) newFiles.push(item);
      if (item.children) walk(item.children);
    }
  };
  walk(fresh);

  if (newFiles.length === 0) return { manifest, changed: false };
  return {
    manifest: { ...manifest, tree: [...manifest.tree, ...newFiles] },
    changed: true,
  };
}

/** The folder already has a `lettera.json`, readable or not. */
export class ProjectExistsError extends Error {}

/**
 * Turn `projectDir` into a Binder project: scan its text documents, build the
 * manifest tree and write `lettera.json` at the folder root.
 *
 * Fails if the folder already contains a manifest — callers should load the
 * existing project instead of overwriting it.
 */
export async function createProjectFromFolder(
  projectDir: string,
  title: string,
): Promise<BinderManifest> {
  await registerTrustedScope(projectDir);
  // Also when it cannot be read: writing it again would lose the order and the
  // titles of the chapters.
  if (await fileExists(joinPath(projectDir, MANIFEST_FILENAME))) {
    throw new ProjectExistsError(`A Lettera project already exists in ${projectDir}`);
  }

  const entries = await readDirectory(projectDir);
  const manifest: BinderManifest = {
    binderVersion: BINDER_VERSION,
    title,
    tree: buildBinderTree(entries),
    compileConfig: { ...DEFAULT_COMPILE_CONFIG },
  };
  await saveProjectManifest(projectDir, manifest);
  return manifest;
}

/**
 * Starting from `startDir`, walk up to `maxDepth` parent directories looking
 * for a `lettera.json` manifest.  Returns the project root path and parsed
 * manifest on the first hit, or `null` if no project is found.
 */
export async function findProjectRoot(
  startDir: string,
  maxDepth = 2,
): Promise<{ dir: string; manifest: BinderManifest } | null> {
  let dir = startDir;
  for (let i = 0; i < maxDepth; i++) {
    try {
      const manifest = await loadProjectManifest(dir);
      if (manifest) return { dir, manifest };
    } catch {
      // Not a project at this level
    }
    // Go up one directory
    const parent = dir.replace(/[/\\][^/\\]+$/, "");
    if (parent === dir) break; // Reached filesystem root
    dir = parent;
  }
  return null;
}
