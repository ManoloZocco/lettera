/**
 * Backup utilities: timestamp formatting, retention policy, snapshot manifest.
 */

import { getFileName } from "@/lib/path-utils";

/** Name of the per-snapshot manifest file mapping copies to original paths. */
export const SNAPSHOT_MANIFEST_NAME = "lettera-manifest.json";

/**
 * In a snapshot that has not all it should: it is there from the start, and goes when all is copied. So also one
 * that the app was closed in the middle of has it. It lists what is missing, when that is known.
 */
export const SNAPSHOT_INCOMPLETE_NAME = "lettera-incompleto.txt";

/** Where guest files sit inside a snapshot, kept apart from the vault's own. */
export const SNAPSHOT_GUEST_DIR = "ospiti";

/** Which perimeter a snapshotted file came from. */
export type SnapshotSource = "vault" | "guest" | "scratch";

export interface SnapshotManifestFile {
  /**
   * Path inside the snapshot directory, with forward slashes. A vault file
   * keeps its own tree (`capitoli/uno.md`), a guest file lands under
   * `ospiti/`, and the two perimeters stay legible at a glance.
   */
  name: string;
  /** Absolute path the file was backed up from. Empty string for unsaved scratch files. */
  originalPath: string;
  /** True for NEW_FILE (unsaved) tabs; restore UI opens them as new files. */
  isScratch?: boolean;
  /** Vault-relative key, for files that came from the vault. */
  key?: string;
  /** Size and mtime at snapshot time: what the next snapshot compares against. */
  size?: number;
  modifiedAt?: number;
  source?: SnapshotSource;
}

export interface SnapshotManifest {
  createdAt: string; // ISO date
  files: SnapshotManifestFile[];
  /**
   * The snapshot unchanged files were linked from. Absent on the full ones,
   * and on every snapshot written before backups became incremental.
   */
  basedOn?: string;
}

/** A manifest read from disk, or null if it is not one: the next snapshot is then a full one. */
export function readableManifest(value: unknown): SnapshotManifest | null {
  const files = (value as SnapshotManifest | null)?.files;
  const isFile = (file: SnapshotManifestFile | null) => typeof file?.name === "string";
  return Array.isArray(files) && files.every(isFile) ? (value as SnapshotManifest) : null;
}

/** One vault file as the walker reports it. */
export interface SnapshotCandidate {
  key: string;
  size: number;
  modifiedAt: number;
}

export interface SnapshotStep {
  key: string;
  /**
   * `copy` reads the file out of the vault; `link` points at the copy the
   * previous snapshot already holds, which is what keeps a snapshot every few
   * minutes from costing a full duplicate of the vault each time.
   */
  action: "copy" | "link";
}

/**
 * What a new snapshot has to do, file by file.
 *
 * A file counts as unchanged when the previous snapshot holds it at the same
 * size and the same modification time. That is the pair a filesystem gives
 * cheaply; hashing every file to be sure would cost more than the copy it is
 * meant to avoid.
 */
export function incrementalSnapshotPlan(
  files: SnapshotCandidate[],
  previous: SnapshotManifest | null,
): SnapshotStep[] {
  const held = new Map<string, SnapshotManifestFile>();
  for (const entry of previous?.files ?? []) {
    if (entry.key) held.set(entry.key, entry);
  }

  return files.map((file) => {
    const before = held.get(file.key);
    const unchanged =
      before !== undefined &&
      before.size === file.size &&
      before.modifiedAt === file.modifiedAt;

    return { key: file.key, action: unchanged ? "link" : "copy" };
  });
}

/** Format current date/time as "YYYY-MM-DD_HHmm" for backup directory names */
export function formatBackupTimestamp(): string {
  const now = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}_${pad(now.getHours())}${pad(now.getMinutes())}`;
}

/** Parse a backup directory name back to a Date (returns null if invalid) */
export function parseBackupTimestamp(name: string): Date | null {
  const match = name.match(/^(\d{4})-(\d{2})-(\d{2})_(\d{2})(\d{2})$/);
  if (!match) return null;
  const [, year, month, day, hour, minute] = match;
  return new Date(
    parseInt(year!, 10),
    parseInt(month!, 10) - 1,
    parseInt(day!, 10),
    parseInt(hour!, 10),
    parseInt(minute!, 10),
  );
}

/**
 * The name a copy takes inside a snapshot: `name`, or the first of `name_1`,
 * `name_2`… that no other copy has. `taken` holds the names in use, in lower
 * case, since on macOS and Windows names that differ only in case are one file;
 * the chosen name is added to it.
 */
export function uniqueSnapshotName(name: string, taken: Set<string>): string {
  const slash = name.lastIndexOf("/");
  const dot = name.lastIndexOf(".");
  const [stem, extension] =
    dot > slash + 1 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
  let unique = name;
  for (let n = 1; taken.has(unique.toLowerCase()); n++) unique = `${stem}_${n}${extension}`;
  taken.add(unique.toLowerCase());
  return unique;
}

/**
 * Given a list of file paths, produce unique destination file names.
 * Duplicates get a numeric suffix: readme.md, readme_1.md, readme_2.md.
 */
export function disambiguateFileNames(
  filePaths: string[],
  folder = "",
  taken = new Set<string>(),
): string[] {
  return filePaths.map((path) => uniqueSnapshotName(`${folder}${getFileName(path)}`, taken));
}

const MAX_SNAPSHOTS = 50;
const RETENTION_DAYS = 30;

/**
 * What can go of `toPurge`: a complete snapshot only if {@link MAX_SNAPSHOTS} complete ones are newer, or a file that
 * cannot be copied would in time leave only snapshots without it.
 */
export async function withoutLastComplete(
  toPurge: string[],
  snapshotNames: string[],
  isComplete: (name: string) => Promise<boolean>,
): Promise<string[]> {
  if (toPurge.length === 0) return [];
  const wanted = new Set(toPurge);
  const newestFirst = snapshotNames
    .filter((name) => parseBackupTimestamp(name) !== null)
    .sort((a, b) => b.localeCompare(a));
  const purge: string[] = [];
  let complete = 0;
  for (const name of newestFirst) {
    // From here on there is nothing to ask: there can be thousands of them.
    const goes = complete >= MAX_SNAPSHOTS || !(await isComplete(name));
    if (!goes) complete++;
    else if (wanted.has(name)) purge.push(name);
  }
  return purge;
}

/**
 * Returns the list of snapshot directory names that should be purged.
 * Retention: keep a snapshot if it is among the newest 50 OR less than 30 days old.
 */
export function getSnapshotsToPurge(snapshotNames: string[]): string[] {
  const now = Date.now();
  const cutoff = now - RETENTION_DAYS * 24 * 60 * 60 * 1000;

  // Parse and sort newest-first
  const parsed = snapshotNames
    .map((name) => ({ name, date: parseBackupTimestamp(name) }))
    .filter((s): s is { name: string; date: Date } => s.date !== null)
    .sort((a, b) => b.date.getTime() - a.date.getTime());

  const toPurge: string[] = [];
  for (let i = 0; i < parsed.length; i++) {
    const entry = parsed[i]!;
    const isAmongNewest = i < MAX_SNAPSHOTS;
    const isRecent = entry.date.getTime() >= cutoff;

    // Keep if among newest 50 OR less than 30 days old
    if (!isAmongNewest && !isRecent) {
      toPurge.push(entry.name);
    }
  }

  return toPurge;
}
