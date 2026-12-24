import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { toast } from "sonner";
import { useAppStore } from "@/stores/app-store";
import { useSyncStore, type SyncDocumentMeta } from "@/stores/sync-store";
import { useCaseInsensitiveFs } from "@/hooks/useCaseInsensitiveFs";
import {
  atomicWriteFile,
  createDirectory,
  deletePath,
  fileExists,
  listVaultFiles,
  readFile,
  registerTrustedScope,
  renamePath,
} from "@/lib/tauri";
import { getFileName, getFolderPath } from "@/lib/path-utils";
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
      let exists: boolean | null = null;
      try {
        exists = await fileExists(vaultFolder);
      } catch {
        // The check itself failed: unknown is not the same as missing, and
        // pausing on a failed stat would stop sync over a hiccup.
        exists = null;
      }
      if (!cancelled) setPauseReason(syncPauseReason(vaultFolder, exists));
    };

    void check();
    const onFocus = () => void check();
    window.addEventListener("focus", onFocus);
    return () => {
      cancelled = true;
      window.removeEventListener("focus", onFocus);
    };
  }, [vaultFolder, setPauseReason]);

  // ── Remote changes land on disk ────────────────────────
  useEffect(() => {
    if (!vaultFolder || caseInsensitive === null) return;

    let disposed = false;
    const unlisteners: UnlistenFn[] = [];

    const write = async (key: string, content: string): Promise<boolean> => {
      const target = vaultPathForKey(vaultFolder, key);
      if (!target) return false;

      try {
        await createDirectory(getFolderPath(target));
        await atomicWriteFile(target, content);
        return true;
      } catch (err) {
        // Somebody's paragraph is not worth losing to a read-only folder.
        const parked = pendingPathForKey(vaultFolder, key);
        console.warn("[Sync] Could not write", target, "—", err);
        if (parked) {
          try {
            await createDirectory(getFolderPath(parked));
            await atomicWriteFile(parked, content);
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
    };

    const applyUpdate = async (meta: SyncDocumentMeta) => {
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

      const data = await invoke<SyncFileData | null>("sync_get_file", { key });
      if (!data || disposed) return;

      const state = useAppStore.getState();
      const openTabs = state.panes.flatMap((pane) =>
        pane.tabs.filter((tab) => tab.path === target),
      );
      const dirty = openTabs.some((tab) => tab.isUnsaved);

      // A renamed file, or what this device sent itself: there is nothing to
      // write, and nothing to ask who is typing.
      if ((await fileExists(target)) && (await readFile(target)) === data.content) return;
      if (!(await write(key, data.content))) return;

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
          onClick: () => void useAppStore.getState().refreshTabMtime(target),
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
      if (!(await fileExists(old))) return;

      await createDirectory(getFolderPath(target));
      const sameFile = caseInsensitive && old.toLowerCase() === target.toLowerCase();
      if (!sameFile && (await fileExists(target))) {
        await applyDeletion(from);
        return;
      }
      await renamePath(old, target, { propagate: false });
      useAppStore.getState().renameTabPath(old, target);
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
    };

    const wire = async () => {
      const updated = await listen<SyncDocumentMeta>("sync://document-updated", (event) => {
        inTurn(() => applyUpdate(event.payload));
      });
      const deleted = await listen<SyncDocumentMeta>("sync://document-deleted", (event) => {
        inTurn(() => applyDeletion(event.payload.path));
      });
      const moved = await listen<{ from: string; to: string }>("sync://document-moved", (event) => {
        inTurn(() => applyMove(event.payload));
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

    return () => {
      disposed = true;
      unlisteners.forEach((fn) => fn());
    };
  }, [vaultFolder, caseInsensitive]);

  // ── First pass after connecting: the disk wins ─────────
  useEffect(() => {
    if (!vaultFolder || !running || paused || caseInsensitive === null) return;
    if (reconciledRef.current === vaultFolder) return;
    reconciledRef.current = vaultFolder;

    let cancelled = false;

    const reconcile = async () => {
      try {
        await registerTrustedScope(vaultFolder);
        const entries = await listVaultFiles(vaultFolder);

        // Local files first: where a document and its file disagree, the file
        // is the one the user last saw, so it is the one that wins. Files are
        // independent of each other, so a few are read and pushed at once.
        const local = entries.flatMap((entry) => {
          if (!isSyncableFileName(entry.key)) return [];
          const target = vaultPathForKey(vaultFolder, entry.key);
          const key = target && vaultSyncKey(vaultFolder, target, caseInsensitive);
          return target && key ? [{ target, key }] : [];
        });
        for (let i = 0; i < local.length; i += RECONCILE_BATCH) {
          if (cancelled) return;
          await Promise.all(
            local.slice(i, i + RECONCILE_BATCH).map(async ({ target, key }) => {
              try {
                const content = await readFile(target);
                await invoke("sync_upsert_file", { key, content });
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

        for (const meta of documents) {
          if (cancelled) return;
          const key = meta.path;
          if (!key || known.has(key) || parseConfigKey(key) || !isSyncableFileName(key)) continue;

          const data = await invoke<SyncFileData | null>("sync_get_file", { key });
          const target = vaultPathForKey(vaultFolder, key);
          if (!data || !target) continue;
          // A name that changed only its capitals is still this file: what is
          // on the disk must not be written over.
          if (await fileExists(target)) continue;

          try {
            await createDirectory(getFolderPath(target));
            await atomicWriteFile(target, data.content);
          } catch (err) {
            console.warn("[Sync] Could not materialise", key, err);
          }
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

  // A different vault (or none) means the next connection reconciles again.
  useEffect(() => {
    if (!running) reconciledRef.current = null;
  }, [running]);
}
