/**
 * The backend of the demo build: what the Rust side of Lettera answers,
 * answered in the browser from a seed. Files live in memory and last as long
 * as the page; nothing is written anywhere.
 */
import type { AppSettings, FileEntry } from "@/stores/app-store";
import type { DemoHandler } from "./tauri-core";

export interface DemoSeed {
  /** Text files by absolute path. Folders are the ones these paths imply. */
  files: Record<string, string>;
  settings: Partial<AppSettings>;
  /** Recorded answers of the real `thesaurus_lookup`, by word, loaded on the first lookup. */
  thesaurus: () => Promise<Record<string, unknown>>;
}

/** Where the app keeps its configuration in the demo. */
export const DEMO_CONFIG_DIR = "/Lettera/config";

/** Every file is this old: the demo has no clock of its own. */
const MTIME = Date.parse("2026-10-25T10:30:00");

const parentOf = (path: string) => path.slice(0, path.lastIndexOf("/"));
const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);

export function createBackend(seed: DemoSeed): Record<string, DemoHandler> {
  const files = new Map(Object.entries(seed.files));
  const binaries = new Map<string, Uint8Array>();
  const dirs = new Set<string>();
  let settings: Partial<AppSettings> = { ...seed.settings };

  const addParents = (path: string) => {
    for (let dir = parentOf(path); dir.length > 0; dir = parentOf(dir)) dirs.add(dir);
  };
  files.forEach((_, path) => addParents(path));

  const exists = (path: string) => files.has(path) || binaries.has(path) || dirs.has(path);
  const read = (path: string) => {
    const text = files.get(path);
    if (text === undefined) throw new Error(`File not found: ${path}`);
    return text;
  };
  const write = (path: string, text: string) => {
    files.set(path, text);
    addParents(path);
  };

  const list = (dir: string): FileEntry[] =>
    [...new Set([...files.keys(), ...binaries.keys(), ...dirs])]
      .filter((path) => parentOf(path) === dir && !nameOf(path).startsWith("."))
      .map((path) =>
        dirs.has(path)
          ? { name: nameOf(path), path, isDirectory: true, children: list(path) }
          : { name: nameOf(path), path, isDirectory: false, modifiedAt: MTIME / 1000, size: files.get(path)?.length ?? binaries.get(path)?.length },
      )
      .sort((a, b) => Number(b.isDirectory) - Number(a.isDirectory) || a.name.localeCompare(b.name, "it"));

  const move = (from: string, to: string) => {
    for (const map of [files, binaries] as Map<string, unknown>[]) {
      for (const [path, value] of [...map]) {
        if (path === from || path.startsWith(`${from}/`)) {
          map.delete(path);
          map.set(to + path.slice(from.length), value);
        }
      }
    }
    for (const dir of [...dirs]) {
      if (dir === from || dir.startsWith(`${from}/`)) {
        dirs.delete(dir);
        dirs.add(to + dir.slice(from.length));
      }
    }
    addParents(to);
  };

  return {
    register_trusted_scope: () => null,
    get_config_dir: () => DEMO_CONFIG_DIR,
    get_pending_open_files: () => [],
    load_settings: () => settings,
    save_settings: ({ settings: next }: { settings: Partial<AppSettings> }) => {
      settings = next;
      return null;
    },

    read_directory: ({ path }: { path: string }) => {
      if (!dirs.has(path)) throw new Error(`Not a directory: ${path}`);
      return list(path);
    },
    file_exists: ({ path }: { path: string }) => exists(path),
    read_file: ({ path }: { path: string }) => read(path),
    read_text_file: ({ path }: { path: string }) => ({ text: read(path), encoding: "utf-8", bom: false }),
    get_file_previews: ({ paths }: { paths: string[] }) =>
      Object.fromEntries(paths.filter((p) => files.has(p)).map((p) => [p, read(p).replace(/^#.*\n+/, "").slice(0, 160)])),
    get_file_mtime: () => MTIME,
    get_file_size: ({ path }: { path: string }) => (binaries.get(path)?.length ?? new Blob([read(path)]).size),
    list_vault_files: () => [],
    sync_status: () => ({ space_id: null, peer_count: 0, running: false }),

    write_file: ({ path, content }: { path: string; content: string }) => (write(path, content), null),
    atomic_write_file: ({ path, content }: { path: string; content: string }) => (write(path, content), null),
    write_text_file: ({ path, text }: { path: string; text: string }) => (write(path, text), null),
    write_binary_file: (data: Uint8Array, headers: Record<string, string>) => {
      const path = decodeURIComponent(headers.path ?? "");
      binaries.set(path, data.slice());
      addParents(path);
      return null;
    },
    create_file: ({ path }: { path: string }) => (write(path, ""), null),
    create_directory: ({ path }: { path: string }) => {
      dirs.add(path);
      addParents(path);
      return null;
    },
    copy_file: ({ source, destination }: { source: string; destination: string }) => {
      const binary = binaries.get(source);
      if (binary) binaries.set(destination, binary);
      else write(destination, read(source));
      addParents(destination);
      return null;
    },
    rename_path: ({ oldPath, newPath }: { oldPath: string; newPath: string }) => {
      if (files.has(newPath) || binaries.has(newPath) || dirs.has(newPath)) throw "FILE_EXISTS";
      move(oldPath, newPath);
      return null;
    },
    delete_path: ({ path }: { path: string }) => {
      move(path, `/.Cestino/${nameOf(path)}`);
      return null;
    },

    thesaurus_lookup: async ({ word, lang }: { word: string; lang: string }) =>
      (await seed.thesaurus())[word.toLocaleLowerCase(lang)] ?? { lang, entries: [] },
  };
}
