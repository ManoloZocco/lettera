/**
 * The rules that decide what the P2P layer carries, and how a file on this
 * disk maps onto the key every device knows it by.
 *
 * Pure on purpose: no Tauri, no store. The side of this that talks to the
 * backend lives in `vault-sync-bridge.ts`, and the remote-to-local flow in
 * `hooks/useVaultSync.ts`.
 */

import { MARKDOWN_EXTENSIONS, PROSE_TEXT_EXTENSIONS } from "./document-formats";
import { getExtension, getFileName } from "./path-utils";
import { normalizeVaultPath, toVaultRelativePath } from "./vault";

/**
 * Text formats the CRDT carries: every Markdown document, plain-text prose,
 * and Org and R Markdown, which open in the code view but are prose all the
 * same. Images and other binaries stay out: a character-level CRDT has
 * nothing useful to say about them, and the settings say so plainly rather
 * than letting it look like a defect.
 */
const SYNCABLE_EXTENSIONS: readonly string[] = [
  ...MARKDOWN_EXTENSIONS,
  ...PROSE_TEXT_EXTENSIONS,
  "org",
  "rmd",
];

/** The vault's own house-keeping folder, never a document. */
const VAULT_INTERNAL_DIR = ".lettera";

/** Where content that could not be written to disk is parked. */
const PENDING_DIR = `${VAULT_INTERNAL_DIR}/pending`;

/** Per-device version history, deliberately kept off the network. */
export const HISTORY_DIR = `${VAULT_INTERNAL_DIR}/history`;

/**
 * True when the file's extension is one the sync layer carries.
 *
 * A file with no extension is out: it is more often a lockfile or an editor
 * leftover than prose.
 */
export function isSyncableFileName(name: string): boolean {
  return SYNCABLE_EXTENSIONS.includes(getExtension(name));
}

/**
 * True when `key` is one this device is willing to join onto its vault.
 *
 * Mirrors `is_valid_vault_key` in `crates/sync-core/src/document.rs`. Both
 * sides check: the backend refuses a hostile key when the snapshot lands, and
 * this side refuses it again before the key becomes a path we write to.
 */
export function isValidVaultKey(key: string): boolean {
  if (!key || key.length > 1024) return false;
  if (/[\\\0]/.test(key)) return false;
  if (key.startsWith("/") || key.endsWith("/")) return false;
  if (key[1] === ":") return false;
  return key
    .split("/")
    .every((segment) => segment.length > 0 && segment !== "." && segment !== "..");
}

/** True when the key belongs to Lettera's own folder inside the vault. */
export function isInternalKey(key: string): boolean {
  // Whatever its capitals: on some disks it is the same folder.
  return key.split("/")[0]?.toLowerCase() === VAULT_INTERNAL_DIR;
}

/**
 * The key a saved file is known by across devices, or null when the file is
 * outside the perimeter: no vault, a guest file, a binary, or Lettera's own
 * folder inside the vault.
 */
export function vaultSyncKey(
  vaultFolder: string,
  filePath: string,
  caseInsensitive: boolean,
): string | null {
  if (!vaultFolder) return null;

  const relative = toVaultRelativePath(vaultFolder, filePath, caseInsensitive);
  if (!relative) return null;
  if (!isSyncableFileName(getFileName(relative))) return null;
  if (isInternalKey(relative)) return null;
  if (!isValidVaultKey(relative)) return null;

  return relative;
}

/**
 * The absolute path a key points at on this device, or null when the key is
 * one we refuse to write.
 *
 * Separators follow the vault path, so a Windows vault keeps backslashes on
 * disk while the key itself stays in the forward-slash form every device
 * agrees on.
 */
export function vaultPathForKey(vaultFolder: string, key: string): string | null {
  if (!vaultFolder || !isValidVaultKey(key)) return null;

  const vault = normalizeVaultPath(vaultFolder);
  const joined = vault === "/" ? `/${key}` : `${vault}/${key}`;

  return vaultFolder.includes("\\") ? joined.replace(/\//g, "\\") : joined;
}

/**
 * Where a remote change is parked when the file itself cannot be written —
 * a read-only folder, a permission the app no longer has. Losing somebody's
 * paragraph because a directory turned read-only would be the worse outcome.
 */
export function pendingPathForKey(vaultFolder: string, key: string): string | null {
  if (!isValidVaultKey(key)) return null;
  return vaultPathForKey(vaultFolder, `${PENDING_DIR}/${key}`);
}

/** Why the sync layer is not moving documents right now. */
export type SyncPauseReason = "no-vault" | "vault-missing";

/**
 * Whether document sync can run, given what we know about the vault.
 *
 * `vaultExists` is null while the check is still in flight: an unknown answer
 * is not a missing vault, and pausing on it would flash a warning at every
 * launch.
 */
export function syncPauseReason(
  vaultFolder: string,
  vaultExists: boolean | null,
): SyncPauseReason | null {
  if (!vaultFolder) return "no-vault";
  if (vaultExists === false) return "vault-missing";
  return null;
}
