/**
 * The local-to-network half of vault sync.
 *
 * Every local change enters here and nowhere else: a save, a rename, a
 * deletion. Keeping it to one door is what stops the file on disk and the
 * document in the CRDT from becoming two sources of truth.
 *
 * All of it is best-effort and silent. A device that cannot reach its peers is
 * still a working editor, so a failure here is logged and never surfaces as an
 * error over someone's writing.
 */

import { invoke } from "@tauri-apps/api/core";
import { getDesktopPlatform } from "@/lib/platform";
import { isInternalKey, vaultSyncKey } from "@/lib/vault-sync";
import { toVaultRelativePath } from "@/lib/vault";

/**
 * Case sensitivity of this filesystem, resolved once.
 *
 * The React side has `useCaseInsensitiveFs` for the same question; this is the
 * same answer for code that runs outside a component.
 */
let caseInsensitivePromise: Promise<boolean> | null = null;

function isCaseInsensitiveFs(): Promise<boolean> {
  caseInsensitivePromise ??= getDesktopPlatform()
    .then((platform) => platform !== "linux")
    .catch(() => true);
  return caseInsensitivePromise;
}

/** Test seam: forget the cached platform answer. */
export function resetVaultSyncBridge() {
  caseInsensitivePromise = null;
}

/**
 * Whether documents should be moving right now: a vault is set and the P2P
 * layer is up. Without both, a local save is just a local save.
 */
async function syncTarget(filePath: string): Promise<string | null> {
  return (await syncPlace(filePath)).key;
}

/** Where a path is in the vault, and the key it is synced by if it is a file that travels. */
interface SyncPlace {
  key: string | null;
  /** Set for folders too, which have no document of their own. */
  relative: string | null;
}

const NOWHERE: SyncPlace = { key: null, relative: null };

async function syncPlace(filePath: string): Promise<SyncPlace> {
  const [{ useAppStore }, { useSyncStore }] = await Promise.all([
    import("@/stores/app-store"),
    import("@/stores/sync-store"),
  ]);

  const { vaultFolder } = useAppStore.getState().settings;
  const { status, paused } = useSyncStore.getState();
  if (!vaultFolder || !status.running || paused) return NOWHERE;

  const caseInsensitive = await isCaseInsensitiveFs();
  const relative = toVaultRelativePath(vaultFolder, filePath, caseInsensitive);
  if (!relative || isInternalKey(relative)) return NOWHERE;
  // Where the vault is another one than before, the documents are not of its
  // files: what the user does to these must not change them.
  await invoke("sync_use_vault", { folder: vaultFolder });
  return { key: vaultSyncKey(vaultFolder, filePath, caseInsensitive), relative };
}

/**
 * Mirror a file that was just written to disk into its synced document.
 *
 * The content is the markdown that landed on disk. What the document has more,
 * from another device, comes to the file with the event of that change.
 */
export async function pushSavedFile(filePath: string, content: string): Promise<void> {
  try {
    const key = await syncTarget(filePath);
    if (!key) return;
    await invoke("sync_mirror_file", { key, onDisk: content, create: true });
  } catch (err) {
    console.warn("[Sync] Could not mirror the saved file:", err);
  }
}

/**
 * Move a document to the key its file just took.
 *
 * The document keeps its identity, so the history survives the rename instead
 * of restarting under a new name.
 */
export async function pushRenamedFile(oldPath: string, newPath: string): Promise<void> {
  try {
    const [before, after] = await Promise.all([syncPlace(oldPath), syncPlace(newPath)]);
    const [from, to] = [before.key, after.key];

    // Perhaps a folder: the files inside it have moved with it. For any other
    // file there is no document inside it, and nothing happens.
    if (!from && !to) {
      if (before.relative && after.relative) {
        await invoke("sync_rename_folder", { from: before.relative, to: after.relative });
      } else if (before.relative) {
        await invoke("sync_delete_folder", { key: before.relative });
      }
      return;
    }

    if (from && to) {
      const { readFile } = await import("@/lib/tauri");
      const onDisk = await readFile(newPath);
      // Before the vault has been compared nobody knows yet that the file is the one of its document.
      await invoke("sync_mirror_file", { key: from, onDisk, create: false });
      await invoke("sync_rename_file", { from, to });
      // It can have been saved a moment ago, at the old place.
      await invoke("sync_mirror_file", { key: to, onDisk, create: true });
      return;
    }

    // A file renamed out of the perimeter (moved outside the vault, or given a
    // non-text extension) leaves the swarm; one renamed into it joins.
    if (from && !to) {
      await invoke("sync_delete_file", { key: from });
      return;
    }
    if (to) {
      const { readFile } = await import("@/lib/tauri");
      await invoke("sync_mirror_file", { key: to, onDisk: await readFile(newPath), create: true });
    }
  } catch (err) {
    console.warn("[Sync] Could not follow the rename:", err);
  }
}

/** Tell peers a vault file, or everything in a vault folder, is gone. */
export async function pushDeletedFile(filePath: string): Promise<void> {
  try {
    const { key, relative } = await syncPlace(filePath);
    if (key) await invoke("sync_delete_file", { key });
    else if (relative) await invoke("sync_delete_folder", { key: relative });
  } catch (err) {
    console.warn("[Sync] Could not propagate the deletion:", err);
  }
}
