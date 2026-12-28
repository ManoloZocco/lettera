import { useEffect, useRef } from "react";
import { useAppStore } from "@/stores/app-store";
import {
  atomicWriteFile,
  copyFile,
  createDirectory,
  deletePathPermanently,
  fileExists,
  hardLinkFile,
  listVaultFiles,
  loadJsonFile,
  readDirectory,
  registerTrustedScope,
  saveJsonFile,
} from "@/lib/tauri";
import { getFileName, joinPath, NEW_FILE } from "@/lib/path-utils";
import {
  formatBackupTimestamp,
  getSnapshotsToPurge,
  disambiguateFileNames,
  uniqueSnapshotName,
  incrementalSnapshotPlan,
  parseBackupTimestamp,
  readableManifest,
  withoutLastComplete,
  SNAPSHOT_GUEST_DIR,
  SNAPSHOT_INCOMPLETE_NAME,
  SNAPSHOT_MANIFEST_NAME,
  type SnapshotManifest,
  type SnapshotManifestFile,
} from "@/lib/backup";
import { vaultPathForKey } from "@/lib/vault-sync";
import { isInsideVault } from "@/lib/vault";
import { isGuestFile } from "@/lib/vault-selectors";
import { htmlToMarkdown } from "@/lib/markdown";
import { getDesktopPlatform } from "@/lib/platform";

/** One that cannot be asked about is there: better a word too many than a copy that is not. */
const isThere = (path: string) => fileExists(path).catch(() => true);

/** A toast, once per trouble: loaded when needed, as this runs from the start. */
async function warn(kind: "error" | "warning", title: string, description: string, values?: Record<string, unknown>) {
  const [{ toast }, { default: i18n }] = await Promise.all([import("sonner"), import("@/i18n")]);
  toast[kind](i18n.t(title), { description: i18n.t(description, values), duration: 12000 });
}

/** The most recent snapshot and its manifest, when there is one to build on. */
async function findPreviousSnapshot(
  backupDir: string,
): Promise<{ name: string; path: string; manifest: SnapshotManifest | null } | null> {
  try {
    const entries = await readDirectory(backupDir);
    const latest = entries
      .filter((entry) => entry.isDirectory && parseBackupTimestamp(entry.name) !== null)
      .sort((a, b) => b.name.localeCompare(a.name))[0];

    if (!latest) return null;

    const path = joinPath(backupDir, latest.name);
    const manifest = readableManifest(
      await loadJsonFile<unknown>(joinPath(path, SNAPSHOT_MANIFEST_NAME)).catch(() => null),
    );

    return { name: latest.name, path, manifest };
  } catch {
    // No backup folder yet, or nothing readable in it: the next snapshot is a
    // full one, which is the right answer either way.
    return null;
  }
}

/**
 * Periodic snapshots of the vault, into the configured backup folder.
 *
 * The perimeter is the whole vault, not just what happens to be open: a file
 * you have not touched in a month is exactly the one you will miss. Guest
 * files, the ones open from outside the vault, come along in `ospiti/` so the
 * two perimeters stay distinguishable inside the snapshot.
 *
 * Snapshots are incremental. Only files that changed since the last one are
 * copied; the rest are hard-linked from it, which is what makes a snapshot
 * every few minutes affordable on a vault of several hundred files. Deleting
 * an old snapshot stays safe, since the content lives until its last link
 * goes.
 *
 * Without a vault nothing changes: the open files are backed up as before.
 */
export function useBackup() {
  const backupFolder = useAppStore((s) => s.settings.backupFolder);
  const backupInterval = useAppStore((s) => s.settings.backupInterval);
  const runningRef = useRef(false);
  /** Set when the backup folder turned out to be unusable; cleared on change. */
  const disabledRef = useRef(false);
  /** Set when the user was told that something is not copied; cleared by a complete snapshot. */
  const warnedRef = useRef(false);

  useEffect(() => {
    disabledRef.current = false;
    warnedRef.current = false;
  }, [backupFolder]);

  useEffect(() => {
    if (!backupFolder || backupInterval <= 0) return;

    async function runBackup() {
      if (runningRef.current || disabledRef.current) return;
      runningRef.current = true;

      try {
        // Read current settings from the store to avoid stale closure values
        const { tabs, settings } = useAppStore.getState();
        const folder = settings.backupFolder;
        if (!folder) return;

        const vault = settings.vaultFolder;
        const caseInsensitive = (await getDesktopPlatform().catch(() => "linux")) !== "linux";

        // The first `backup` is made inside the folder itself, which nothing else opens.
        await registerTrustedScope(folder);
        const backupDir = joinPath(folder, "backup");
        const timestamp = formatBackupTimestamp();
        const snapshotDir = joinPath(backupDir, timestamp);
        const previous = await findPreviousSnapshot(backupDir);
        // Already done in this minute, by another window or before a change of the
        // settings: a snapshot is never made from itself.
        if (previous?.name === timestamp && previous.manifest) return;

        await createDirectory(snapshotDir);
        const incomplete = joinPath(snapshotDir, SNAPSHOT_INCOMPLETE_NAME);
        try {
          await atomicWriteFile(incomplete, "");
        } catch (err) {
          await deletePathPermanently(snapshotDir).catch(() => {});
          throw err;
        }
        /** What is there and could not be copied. */
        const missing: string[] = [];

        const manifestFiles: SnapshotManifestFile[] = [];
        // Every name of this snapshot, so that no copy lands on another.
        const taken = new Set([SNAPSHOT_MANIFEST_NAME, SNAPSHOT_INCOMPLETE_NAME]);

        // ── The vault ────────────────────────────────────
        if (vault) {
          await registerTrustedScope(vault);
          // The backups can be inside the vault: each one would hold all those before.
          const isBackup = (key: string) =>
            isInsideVault(backupDir, vaultPathForKey(vault, key) ?? "", caseInsensitive);
          // Of any kind, also those that the devices do not exchange. The files of this snapshot
          // itself go where those in the vault would, as when a snapshot is put back by hand.
          const own = new Set(taken);
          const entries = (await listVaultFiles(vault, true)).filter(
            (entry) => !own.has(entry.key.toLowerCase()) && !isBackup(entry.key),
          );
          const plan = incrementalSnapshotPlan(entries, previous?.manifest ?? null);
          const byKey = new Map(entries.map((entry) => [entry.key, entry]));
          const heldByPrevious = new Map(
            (previous?.manifest?.files ?? [])
              .filter((file) => file.key)
              .map((file) => [file.key as string, file]),
          );

          for (const step of plan) taken.add(step.key.toLowerCase());
          for (const step of plan) {
            const entry = byKey.get(step.key);
            const source = vaultPathForKey(vault, step.key);
            if (!entry) continue;
            if (!source) {
              missing.push(step.key);
              continue;
            }

            const destination = joinPath(snapshotDir, step.key);
            try {
              // Not always that of the list: the file may have been saved since.
              let size = entry.size;
              if (step.action === "link" && previous) {
                const held = heldByPrevious.get(step.key);
                // The copy in the last snapshot may be gone: the file itself is there.
                // The size tells a copy that an older version of Lettera emptied.
                await hardLinkFile(
                  joinPath(previous.path, held?.name ?? step.key),
                  destination,
                  held?.size,
                ).catch(async () => {
                  size = await copyFile(source, destination);
                });
              } else {
                size = await copyFile(source, destination);
              }
              manifestFiles.push({
                name: step.key,
                originalPath: source,
                key: step.key,
                size,
                modifiedAt: entry.modifiedAt,
                source: "vault",
              });
            } catch (err) {
              console.error("Backup failed for", step.key, err);
              // One that was deleted meanwhile is not missing, unless all the vault is gone.
              if ((await isThere(source)) || !(await isThere(vault))) missing.push(step.key);
            }
          }
        }

        // ── Guests, and files open without a vault ───────
        const openFiles = tabs.filter(
          (tab) =>
            tab.path !== NEW_FILE && !tab.isCardMode && !tab.content.startsWith("__IMAGE__"),
        );
        const guestPaths = openFiles
          .map((tab) => tab.path)
          .filter((path, index, all) => all.indexOf(path) === index)
          .filter((path) => (vault ? isGuestFile(vault, path, caseInsensitive) : true));

        // Without a vault the snapshot is flat, exactly as it has always been;
        // with one, guests are kept visibly apart from its own files.
        const guestNames = disambiguateFileNames(
          guestPaths,
          vault ? `${SNAPSHOT_GUEST_DIR}/` : "",
          taken,
        );
        for (let i = 0; i < guestPaths.length; i++) {
          const path = guestPaths[i]!;
          const name = guestNames[i]!;
          try {
            await copyFile(path, joinPath(snapshotDir, name));
            manifestFiles.push({ name, originalPath: path, source: "guest" });
          } catch (err) {
            console.error("Backup failed for", path, err);
            if (await isThere(path)) missing.push(getFileName(path));
          }
        }

        // ── Unsaved scratch tabs worth keeping ───────────
        const scratchTabs = tabs.filter((tab) => {
          if (tab.path !== NEW_FILE || tab.isCardMode || tab.content.startsWith("__IMAGE__")) {
            return false;
          }
          return htmlToMarkdown(tab.content).trim().length > 100;
        });

        for (let i = 0; i < scratchTabs.length; i++) {
          const tab = scratchTabs[i]!;
          const safeTitle = (tab.title || `untitled_${i + 1}`).replace(/[/\\:*?"<>|]/g, "_");
          const name = uniqueSnapshotName(`scratch_${safeTitle}.md`, taken);
          try {
            await atomicWriteFile(joinPath(snapshotDir, name), htmlToMarkdown(tab.content));
            manifestFiles.push({ name, originalPath: "", isScratch: true, source: "scratch" });
          } catch (err) {
            console.error("Backup failed for the scratch tab", tab.title, err);
            missing.push(tab.title || name);
          }
        }

        const warnOfMissing = async () => {
          if (warnedRef.current) return;
          warnedRef.current = true;
          await warn("warning", "backup.incomplete", "backup.incompleteDesc", { count: missing.length, name: missing[0] });
        };

        if (manifestFiles.length === 0) {
          if (missing.length > 0) await warnOfMissing();
          try {
            await deletePathPermanently(snapshotDir);
          } catch {
            /* The directory may never have been created. */
          }
          return;
        }

        const manifest: SnapshotManifest = {
          createdAt: new Date().toISOString(),
          files: manifestFiles,
          ...(previous ? { basedOn: previous.name } : {}),
        };
        try {
          await saveJsonFile(joinPath(snapshotDir, SNAPSHOT_MANIFEST_NAME), manifest);
        } catch {
          // The copies are there all the same, but Lettera cannot tell where they go back.
          missing.push(SNAPSHOT_MANIFEST_NAME);
        }
        if (missing.length === 0) {
          await deletePathPermanently(incomplete).catch(() => {});
          warnedRef.current = false;
        } else {
          // If there is no room for the list, the empty one says enough.
          await atomicWriteFile(incomplete, `${missing.join("\n")}\n`).catch(() => {});
          await warnOfMissing();
        }

        // ── Retention ────────────────────────────────────
        try {
          const entries = await readDirectory(backupDir);
          const names = entries.filter((entry) => entry.isDirectory).map((entry) => entry.name);
          const purge = await withoutLastComplete(
            getSnapshotsToPurge(names),
            names,
            async (name) => !(await fileExists(joinPath(backupDir, name, SNAPSHOT_INCOMPLETE_NAME))),
          );
          await Promise.allSettled(
            purge.map((name) =>
              deletePathPermanently(joinPath(backupDir, name)),
            ),
          );
        } catch {
          // No old snapshots to clear yet.
        }
      } catch (err) {
        // Reaching here means the backup folder itself is unusable: full, gone,
        // read-only. Say it once and stand down rather than failing every few
        // minutes for the rest of the session.
        console.error("Backup failed:", err);
        disabledRef.current = true;
        await warn("error", "backup.stopped", "backup.stoppedDesc");
      } finally {
        runningRef.current = false;
      }
    }

    // Run an initial backup after a short delay, then on interval
    const initialTimer = setTimeout(runBackup, 5000);
    const interval = setInterval(runBackup, backupInterval);

    return () => {
      clearTimeout(initialTimer);
      clearInterval(interval);
    };
  }, [backupFolder, backupInterval]);
}
