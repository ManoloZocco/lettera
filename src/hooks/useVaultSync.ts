import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { toast } from "sonner";
import { useAppStore } from "@/stores/app-store";
import { useSyncStore, type SyncDocumentMeta } from "@/stores/sync-store";
import { useCaseInsensitiveFs } from "@/hooks/useCaseInsensitiveFs";
import {
  atomicWriteFile,
  copyFile,
  createDirectory,
  deletePathPermanently,
  readDirectory,
  saveInOrder,
  deletePath,
  fileExists,
  listVaultFiles,
  readFile,
  registerTrustedScope,
  renamePath,
} from "@/lib/tauri";
import { keepMine } from "@/lib/conflict";
import { getFileName, getFolderPath, joinPath, stripExtension } from "@/lib/path-utils";
import { keepVersion } from "@/lib/history-store";
import {
  isSyncableFileName,
  pendingPathForKey,
  syncPauseReason,
  vaultPathForKey,
  vaultSyncKey,
} from "@/lib/vault-sync";
import { parseConfigKey } from "@/lib/config-location";
import { applyIncomingConfig } from "@/lib/config-sync";
import i18n from "@/i18n";

/** What the backend returns for one synced vault file. */
interface SyncFileData {
  id: string;
  path: string | null;
  content: string;
}

/** What a vault file has to be, once it and its document came together. */
interface MirroredFile {
  id: string;
  content: string;
  /** The file has a text that is not in this document: it gets a name of its own. */
  displaced: boolean;
  /** Both had something new. */
  merged: boolean;
  heads: string[];
}

/** Copies a file next to it, under a free name. */
async function copyBeside(target: string): Promise<string> {
  const base = stripExtension(getFileName(target));
  const extension = getFileName(target).slice(base.length);
  let copy: string;
  let copies = 0;
  do {
    const name = i18n.t(copies ? "fileMenu.copyNameN" : "fileMenu.copyName", { name: base, n: copies + 1 });
    copy = joinPath(getFolderPath(target), name + extension);
    copies++;
  } while (await fileExists(copy));
  await copyFile(target, copy);
  return copy;
}

/**
 * Whether the vault has a file with just this name. Where a disk makes no
 * difference between some letters, the file of another document can answer to
 * this name: its text is not to be taken for the one of this.
 */
async function hasThatName(vaultFolder: string, key: string): Promise<boolean> {
  let folder = vaultFolder;
  for (const part of key.split("/")) {
    if (!(await readDirectory(folder)).some((entry) => entry.name === part)) return false;
    folder = joinPath(folder, part);
  }
  return true;
}

/**
 * Gives the folders of a key the capitals that it has: to rename a file there
 * does not change them where the disk makes no difference.
 */
async function matchFolders(vaultFolder: string, key: string): Promise<void> {
  let folder = vaultFolder;
  for (const part of key.split("/").slice(0, -1)) {
    const names = (await readDirectory(folder)).map((entry) => entry.name);
    const wanted = joinPath(folder, part);
    const other = names.find((name) => name.toLowerCase() === part.toLowerCase());
    if (!names.includes(part) && other) await renamePath(joinPath(folder, other), wanted, { propagate: false });
    folder = wanted;
  }
}

/**
 * Brings a vault file and its document together. What only this device had is
 * kept: in a version where both changed the same file, in a file of its own
 * where the two had nothing in common. True when the file has changed.
 */
async function receiveFile(vaultFolder: string, key: string): Promise<boolean> {
  const target = vaultPathForKey(vaultFolder, key);
  if (!target) return false;
  let written = false;
  // With the saves of this file, and those of the other windows: these hear of the change too, and must
  // find it done instead of keeping another copy.
  await saveInOrder(target, async () => {
    written = await receiveInTurn(vaultFolder, key, target);
  });
  return written;
}

async function receiveInTurn(vaultFolder: string, key: string, target: string): Promise<boolean> {
  await invoke("sync_use_vault", { folder: vaultFolder });

  let onDisk: string | null = null;
  let unreadable = false;
  if (await fileExists(target)) {
    if (await hasThatName(vaultFolder, key)) onDisk = await readFile(target).catch(() => null);
    unreadable = onDisk === null;
  }
  const file = await invoke<MirroredFile | null>("sync_mirror_file", { key, onDisk, create: false, receive: true });
  if (!file) return false;
  const isWritten = () => invoke("sync_file_written", { id: file.id, heads: file.heads });
  if (onDisk === file.content) {
    await isWritten();
    return false;
  }

  let copy: string | null = null;
  if (onDisk !== null && file.displaced) copy = await copyBeside(target);
  else if (onDisk !== null && file.merged) await keepVersion(target, onDisk);

  try {
    // Nobody knows what is in it: it stays.
    if (unreadable) throw new Error("the file there cannot be read, or has another name");
    await createDirectory(getFolderPath(target));
    await atomicWriteFile(target, file.content);
  } catch (err) {
    // The file still has that text: a copy for each time that this is tried is of no use.
    if (copy) await deletePathPermanently(copy).catch(console.warn);
    // Somebody's paragraph is not worth losing to a read-only folder.
    const parked = pendingPathForKey(vaultFolder, key);
    console.warn("[Sync] Could not write", target, "—", err);
    if (parked) {
      try {
        await createDirectory(getFolderPath(parked));
        await atomicWriteFile(parked, file.content);
        toast.warning(i18n.t("sync.parked"), {
          description: i18n.t("sync.parkedDesc", { name: getFileName(key) }),
          duration: 10000,
        });
      } catch (parkErr) {
        console.error("[Sync] Could not park the incoming change either:", parkErr);
      }
    }
    return false;
  }
  await isWritten();
  if (copy) {
    const folder = key.slice(0, key.lastIndexOf("/") + 1);
    await invoke("sync_mirror_file", { key: folder + getFileName(copy), onDisk, create: true });
    toast.warning(i18n.t("sync.apart"), {
      description: i18n.t("sync.apartDesc", { name: getFileName(copy) }),
      duration: 10000,
    });
  }
  return true;
}

/**
 * Whether the vault is on this computer: the empty place of a disk that is not
 * there is not it. Null when nobody knows.
 *
 * Unknown is not the same as missing: pausing on a check that failed would
 * stop sync over a hiccup.
 */
const vaultIsThere = (vaultFolder: string): Promise<boolean | null> =>
  invoke<boolean | null>("sync_vault_is_there", { folder: vaultFolder }).catch(() => null);

/** How often a vault that is not there is looked for. */
const LOOK_MS = 5000;

/** Vault files read and pushed at once on the first pass after connecting. */
const RECONCILE_BATCH = 8;

/**
 * The network-to-local half of vault sync.
 *
 * A peer's change arrives as an event, and this is what turns it into a file
 * on this disk: written straight through when nobody is editing it, and
 * surfaced as the same conflict the app already shows for a file changed
 * outside Lettera when there are unsaved edits in the way.
 *
 * It also keeps the pause state honest. A vault that is not mounted must not
 * look like an empty one, or a deletion would travel out to every device.
 */
export function useVaultSync() {
  const vaultFolder = useAppStore((s) => s.settings.vaultFolder);
  const caseInsensitive = useCaseInsensitiveFs();
  const running = useSyncStore((s) => s.status.running);
  const paused = useSyncStore((s) => s.paused);
  const setPauseReason = useSyncStore((s) => s.setPauseReason);

  /** Conflicts already shown, keyed by path, to keep one file to one toast. */
  const notifiedRef = useRef(new Set<string>());
  /** Bring one file up to its document, after the changes that wait. */
  const applyRef = useRef<{
    update: (key: string) => Promise<void>;
    move: (from: string, to: string) => Promise<void>;
    /** What came while the vault was not there. */
    late: () => Promise<void>;
  } | null>(null);
  /** Which vault has already been reconciled in this session. */
  const reconciledRef = useRef<string | null>(null);

  // ── Pause: is there a vault, and is it actually there? ──
  useEffect(() => {
    let cancelled = false;

    const check = async () => {
      if (!vaultFolder) {
        if (!cancelled) setPauseReason(syncPauseReason("", null));
        return;
      }
      const exists = await vaultIsThere(vaultFolder);
      if (!cancelled) setPauseReason(syncPauseReason(vaultFolder, exists));
    };

    void check();
    const onFocus = () => void check();
    window.addEventListener("focus", onFocus);
    const timer = vaultFolder && paused ? setInterval(onFocus, LOOK_MS) : undefined;
    return () => {
      cancelled = true;
      clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [vaultFolder, paused, setPauseReason]);

  // ── Remote changes land on disk ────────────────────────
  useEffect(() => {
    if (!vaultFolder || caseInsensitive === null) return;

    let disposed = false;
    const unlisteners: UnlistenFn[] = [];

    const applyUpdate = async (meta: Pick<SyncDocumentMeta, "path">) => {
      const key = meta.path;
      if (!key) return; // A document from before the vault: no file to write.

      // Configuration is not a document: it has its own sedi and its own
      // rules about which device it is allowed to reconfigure.
      const config = parseConfigKey(key);
      if (config) {
        const data = await invoke<SyncFileData | null>("sync_get_file", { key });
        if (!data || disposed) return;
        await applyIncomingConfig(config.file, config.location, data.content);
        return;
      }

      // Only what this device would send itself: never Lettera's own folder in
      // the vault, nor a kind of file that no version of the app shares.
      const target = vaultPathForKey(vaultFolder, key);
      if (!target || !vaultSyncKey(vaultFolder, target, caseInsensitive)) return;

      const written = await receiveFile(vaultFolder, key);
      if (!written || disposed) return;

      const state = useAppStore.getState();
      const openTabs = state.panes.flatMap((pane) =>
        pane.tabs.filter((tab) => tab.path === target),
      );
      const dirty = openTabs.some((tab) => tab.isUnsaved);
      if (openTabs.length === 0) return;

      if (!dirty) {
        await useAppStore.getState().reloadTabFromDisk(target);
        toast.info(i18n.t("sync.updatedFromDevice"), {
          description: getFileName(target),
          duration: 4000,
        });
        return;
      }

      if (notifiedRef.current.has(target)) return;
      notifiedRef.current.add(target);

      toast.warning(i18n.t("sync.conflict"), {
        description: i18n.t("sync.conflictDesc", { name: getFileName(target) }),
        action: {
          label: i18n.t("conflict.reload", "Reload from disk"),
          onClick: () => void useAppStore.getState().reloadTabFromDisk(target),
        },
        cancel: {
          label: i18n.t("conflict.keepMine", "Keep mine"),
          onClick: () => void keepMine(target),
        },
        duration: Infinity,
        onDismiss: () => notifiedRef.current.delete(target),
      });
    };

    // The file follows the document, with the tabs that have it open. Left at
    // the old place it would go back to every device as a new document.
    const applyMove = async ({ from, to }: { from: string; to: string }) => {
      const [old, target] = [from, to].map((key) => vaultPathForKey(vaultFolder, key));
      if (!old || !target) return;
      if (!vaultSyncKey(vaultFolder, old, caseInsensitive)) return;
      if (!vaultSyncKey(vaultFolder, target, caseInsensitive)) return;

      const move = async () => {
        if (!(await fileExists(old))) {
          // Another window did it: only the tabs of this one are left. Or
          // the file is gone, and one that takes its name is not of this document.
          if (await fileExists(target)) useAppStore.getState().renameTabPath(old, target);
          await invoke("sync_file_moved", { from, to: null });
          return;
        }
        await createDirectory(getFolderPath(target));
        const sameFile = caseInsensitive && old.toLowerCase() === target.toLowerCase();
        if (!sameFile && (await fileExists(target))) {
          await applyDeletion(from);
          await invoke("sync_file_moved", { from, to: null });
          return;
        }
        await renamePath(old, target, { propagate: false });
        if (sameFile) await matchFolders(vaultFolder, to);
        await invoke("sync_file_moved", { from, to });
        useAppStore.getState().renameTabPath(old, target);
      };
      if (navigator.locks) await navigator.locks.request("lettera-sync:move", move);
      else await move();
    };

    const applyDeletion = async (key: string | null) => {
      if (!key) return;
      const target = vaultPathForKey(vaultFolder, key);
      if (!target || !vaultSyncKey(vaultFolder, target, caseInsensitive)) return;

      try {
        if (!(await fileExists(target))) return;
        // The trash, never a real delete: a mistake on one device must not be
        // irreversible on all of them.
        await deletePath(target, { propagate: false });
        useAppStore.getState().forgetFiles(target);
        toast.info(i18n.t("sync.deletedFromDevice"), {
          description: i18n.t("sync.deletedFromDeviceDesc", { name: getFileName(target) }),
          duration: 8000,
        });
      } catch (err) {
        console.warn("[Sync] Could not move the deleted file to the trash:", err);
        // It stays here, and could go back to the other devices: the user has to know.
        toast.warning(i18n.t("sync.notDeleted"), {
          description: i18n.t("sync.notDeletedDesc", { name: getFileName(target) }),
          duration: 8000,
        });
      }
    };

    // One after the other: an update must find the file where a move put it.
    let last: Promise<void> = Promise.resolve();
    const inTurn = (run: () => Promise<void>) => {
      last = last.then(run).catch((err) => console.warn("[Sync] Could not apply a remote change:", err));
      return last;
    };

    // Without the vault its folder must not be made again: what comes waits.
    const late: (() => Promise<void>)[] = [];
    const inVault = (run: () => Promise<void>) =>
      inTurn(async () => {
        if ((await vaultIsThere(vaultFolder)) !== false) return run();
        late.push(run);
        if (!disposed) setPauseReason(syncPauseReason(vaultFolder, false));
      });
    const update = (meta: Pick<SyncDocumentMeta, "path">) =>
      (meta.path && parseConfigKey(meta.path) ? inTurn : inVault)(() => applyUpdate(meta));

    const wire = async () => {
      const updated = await listen<SyncDocumentMeta>("sync://document-updated", (event) => {
        void update(event.payload);
      });
      const deleted = await listen<SyncDocumentMeta>("sync://document-deleted", (event) => {
        void inVault(() => applyDeletion(event.payload.path));
      });
      const moved = await listen<{ from: string; to: string }>("sync://document-moved", (event) => {
        void inVault(() => applyMove(event.payload));
      });
      if (disposed) {
        updated();
        deleted();
        moved();
        return;
      }
      unlisteners.push(updated, deleted, moved);
    };

    void wire();
    applyRef.current = {
      update: (key) => update({ path: key }),
      move: (from, to) => inVault(() => applyMove({ from, to })),
      late: async () => {
        for (const run of late.splice(0)) await inVault(run);
      },
    };

    return () => {
      disposed = true;
      applyRef.current = null;
      unlisteners.forEach((fn) => fn());
    };
  }, [vaultFolder, caseInsensitive, setPauseReason]);

  // ── First pass after connecting ────────────────────────
  useEffect(() => {
    if (!vaultFolder || !running || paused || caseInsensitive === null) return;
    if (reconciledRef.current === vaultFolder) return;
    reconciledRef.current = vaultFolder;

    let cancelled = false;

    const reconcile = async () => {
      try {
        await registerTrustedScope(vaultFolder);
        await applyRef.current?.late();
        await invoke("sync_use_vault", { folder: vaultFolder });
        // What was moved elsewhere goes there first: at the old place it would
        // be a new file for the other devices.
        for (const [from, to] of (await invoke<[string, string][] | null>("sync_pending_moves")) ?? []) {
          await applyRef.current?.move(from, to);
        }
        const entries = await listVaultFiles(vaultFolder);

        // Every file tells its document what it has now. Files are independent
        // of each other, so a few are read and pushed at once.
        const local = entries.flatMap((entry) => {
          if (!isSyncableFileName(entry.key)) return [];
          const target = vaultPathForKey(vaultFolder, entry.key);
          const key = target && vaultSyncKey(vaultFolder, target, caseInsensitive);
          return target && key ? [{ target, key }] : [];
        });
        // Those that another device has changed too are written after.
        const behind: string[] = [];
        for (let i = 0; i < local.length; i += RECONCILE_BATCH) {
          if (cancelled) return;
          await Promise.all(
            local.slice(i, i + RECONCILE_BATCH).map(async ({ target, key }) => {
              try {
                const onDisk = await readFile(target);
                const file = await invoke<MirroredFile | null>("sync_mirror_file", { key, onDisk, create: true });
                if (file && file.content !== onDisk) behind.push(key);
              } catch (err) {
                console.warn("[Sync] Could not mirror", key, err);
              }
            }),
          );
        }

        if (cancelled) return;

        // Then documents this device has never written: a file created on
        // another device, or one deleted here while the app was closed. It
        // reappears rather than vanishing everywhere — an unwanted file is an
        // annoyance, a lost chapter is not.
        const known = new Set(entries.map((entry) => entry.key));
        const documents = await invoke<SyncDocumentMeta[]>("sync_list_files");
        for (const { path: key } of documents) {
          if (!key || known.has(key) || parseConfigKey(key) || !isSyncableFileName(key)) continue;
          const target = vaultPathForKey(vaultFolder, key);
          // A name that changed only its capitals is still this file.
          if (target && !(await fileExists(target))) behind.push(key);
        }

        // As a change that comes now, with the tabs that have the file open.
        for (const key of new Set(behind)) {
          if (cancelled) return;
          await applyRef.current?.update(key);
        }
      } catch (err) {
        console.warn("[Sync] Reconciliation failed:", err);
      }
    };

    void reconcile();

    return () => {
      cancelled = true;
    };
  }, [vaultFolder, running, paused, caseInsensitive]);

  // A different vault (or none) means the next connection reconciles again, and
  // so does one that was away: what came meanwhile is not in its files.
  useEffect(() => {
    if (!running || paused) reconciledRef.current = null;
  }, [running, paused]);
}
