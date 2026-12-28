import { useState, useCallback } from "react";
import { useTranslation } from "react-i18next";
import { motion, AnimatePresence } from "@/lib/motion";
import { toast } from "sonner";
import { ChevronRight, History, FolderOpen, RotateCcw, Loader2 } from "lucide-react";
import { useAppStore } from "@/stores/app-store";
import { readDirectory, readFile, restoreFile, isReadOnlyError, DAMAGED_COPY, loadJsonFile, revealPath, registerTrustedScope } from "@/lib/tauri";
import { joinPath, getFileName, getFolderPath } from "@/lib/path-utils";
import { parseBackupTimestamp, readableManifest, SNAPSHOT_INCOMPLETE_NAME, SNAPSHOT_MANIFEST_NAME, type SnapshotManifest } from "@/lib/backup";
import { cn } from "@/lib/utils";
import { usePlatform } from "@/hooks/usePlatform";
import { revealLabelKey } from "@/lib/platform";
import { Button } from "@/components/ui/Button";

interface SnapshotInfo {
  name: string; // directory name (timestamp)
  date: Date;
  path: string;
  fileNames: string[];
  manifest: SnapshotManifest | null;
}

/**
 * Browse & restore backup snapshots, inline in Settings → Saving.
 * Snapshots with a manifest can restore files in place (the original path is
 * known); older snapshots without one fall back to "reveal in file manager".
 */
export function BackupRestorePanel() {
  const { t, i18n } = useTranslation();
  const platform = usePlatform();
  const backupFolder = useAppStore((s) => s.settings.backupFolder);
  const [open, setOpen] = useState(false);
  const [loading, setLoading] = useState(false);
  const [snapshots, setSnapshots] = useState<SnapshotInfo[]>([]);
  const [expanded, setExpanded] = useState<string | null>(null);
  const [restoring, setRestoring] = useState<string | null>(null); // snapshot/file key

  const loadSnapshots = useCallback(async () => {
    if (!backupFolder) return;
    setLoading(true);
    try {
      const backupDir = joinPath(backupFolder, "backup");
      await registerTrustedScope(backupDir).catch(() => {});
      const entries = await readDirectory(backupDir);
      const dirs = entries
        .filter((e) => e.isDirectory && parseBackupTimestamp(e.name) !== null)
        .sort((a, b) => b.name.localeCompare(a.name));

      const infos = await Promise.all(
        dirs.map(async (dir): Promise<SnapshotInfo> => {
          const snapshotPath = joinPath(backupDir, dir.name);
          // One that cannot be read must not hide the other snapshots.
          const manifest = readableManifest(
            await loadJsonFile<unknown>(joinPath(snapshotPath, SNAPSHOT_MANIFEST_NAME)).catch(() => null),
          );
          // The manifest is the authority: since the snapshot mirrors the
          // vault's own tree, its files can sit several folders down, where a
          // listing of the top level would never find them. Snapshots written
          // before the manifest existed still fall back to that listing.
          const fileNames =
            manifest?.files.map((file) => file.name) ??
            (dir.children ?? [])
              .filter((child) => !child.isDirectory && child.name !== SNAPSHOT_MANIFEST_NAME && child.name !== SNAPSHOT_INCOMPLETE_NAME)
              .map((child) => child.name);
          return {
            name: dir.name,
            date: parseBackupTimestamp(dir.name)!,
            path: snapshotPath,
            fileNames,
            manifest,
          };
        }),
      );
      setSnapshots(infos.filter((s) => s.fileNames.length > 0));
    } catch (err) {
      console.error("Failed to list backup snapshots:", err);
      setSnapshots([]);
    } finally {
      setLoading(false);
    }
  }, [backupFolder]);

  const handleToggleOpen = async () => {
    const next = !open;
    setOpen(next);
    if (next) await loadSnapshots();
  };

  const handleOpenScratch = async (snapshot: SnapshotInfo, fileName: string) => {
    const key = `${snapshot.name}/${fileName}`;
    setRestoring(key);
    try {
      const { markdownToHtml } = await import("@/lib/markdown");
      const raw = await readFile(joinPath(snapshot.path, fileName));
      const html = markdownToHtml(raw);
      useAppStore.getState().newDocument(html, fileName.replace(/^scratch_/, "").replace(/\.md$/, ""));
      toast.success(t("settings.saving.scratchOpened", "Opened as new document"));
    } catch (err) {
      console.error("Failed to open scratch backup:", err);
      toast.error(t("settings.saving.restoreFailed", "Could not restore the file"));
    } finally {
      setRestoring(null);
    }
  };

  const handleRestoreFile = async (snapshot: SnapshotInfo, fileName: string) => {
    const entry = snapshot.manifest?.files.find((f) => f.name === fileName);
    const originalPath = entry?.originalPath;
    if (!originalPath) return;

    try {
      const { ask } = await import("@tauri-apps/plugin-dialog");
      const confirmed = await ask(
        t("settings.saving.restoreConfirm", {
          defaultValue: "Overwrite “{{name}}” with the backup copy from {{date}}?",
          name: getFileName(originalPath),
          date: snapshot.date.toLocaleString(i18n.language),
        }),
        {
          title: "Lettera",
          kind: "warning",
          okLabel: t("settings.saving.restore", "Restore"),
          cancelLabel: t("common.cancel", "Cancel"),
        },
      );
      if (!confirmed) return;

      const key = `${snapshot.name}/${fileName}`;
      setRestoring(key);
      await registerTrustedScope(getFolderPath(originalPath)).catch(() => {});
      await restoreFile(joinPath(snapshot.path, fileName), originalPath, entry.size);
      // If the file is open in this window, refresh it. The main window picks
      // the change up via external-change detection on focus.
      await useAppStore.getState().reloadTabFromDisk(originalPath);
      toast.success(t("settings.saving.restored", "File restored"), {
        description: getFileName(originalPath),
      });
    } catch (err) {
      console.error("Restore failed:", err);
      toast.error(t("settings.saving.restoreFailed", "Could not restore the file"), {
        description:
          err === DAMAGED_COPY ? t("settings.saving.damagedCopy")
          : isReadOnlyError(err) ? t("settings.saving.protectedFile", { name: getFileName(originalPath) })
          : undefined,
      });
    } finally {
      setRestoring(null);
    }
  };

  if (!backupFolder) return null;

  return (
    <div className="space-y-2">
      <Button variant="outline" size="md"
        aria-expanded={open}
        aria-controls="backup-snapshots"
        onClick={() => void handleToggleOpen()}
        className="gap-1.5 px-2.5 text-caption"
      >
        <History aria-hidden="true" size={12} />
        {t("settings.saving.browseBackups", "Browse backups…")}
        <ChevronRight aria-hidden="true" size={12} className={cn("transition-transform", open && "rotate-90")} />
      </Button>

      <AnimatePresence>
        {open && (
          <motion.div
            initial={{ opacity: 0, height: 0 }}
            animate={{ opacity: 1, height: "auto" }}
            exit={{ opacity: 0, height: 0 }}
            className="overflow-hidden"
          >
            <div id="backup-snapshots" className="rounded-md border border-border max-h-64 overflow-y-auto divide-y divide-border">
              {loading && (
                <div role="status" className="flex items-center gap-2 px-3 py-2 text-caption text-muted-foreground">
                  <Loader2 aria-hidden="true" size={12} className="animate-spin" />
                  {t("common.loading", "Loading…")}
                </div>
              )}
              {!loading && snapshots.length === 0 && (
                <div role="status" className="px-3 py-2 text-caption text-muted-foreground">
                  {t("settings.saving.noSnapshots", "No snapshots yet. Backups appear here as you write.")}
                </div>
              )}
              {!loading &&
                snapshots.map((snapshot) => (
                  <div key={snapshot.name}>
                    <button
                      type="button"
                      aria-expanded={expanded === snapshot.name}
                      onClick={() =>
                        setExpanded(expanded === snapshot.name ? null : snapshot.name)
                      }
                      className="flex w-full items-center justify-between px-3 py-2 text-left hover:bg-foreground/5 transition-colors"
                    >
                      <span className="text-xs text-foreground">
                        {snapshot.date.toLocaleString(i18n.language, {
                          dateStyle: "medium",
                          timeStyle: "short",
                        })}
                      </span>
                      <span className="text-caption text-muted-foreground">
                        {t("settings.saving.snapshotFiles", {
                          defaultValue: "{{count}} files",
                          count: snapshot.fileNames.length,
                        })}
                      </span>
                    </button>

                    {expanded === snapshot.name && (
                      <div className="px-3 pb-2 space-y-1">
                        {snapshot.fileNames.map((fileName) => {
                          const manifestEntry = snapshot.manifest?.files.find((f) => f.name === fileName);
                          const isScratch = manifestEntry?.isScratch === true;
                          const canRestore = !!manifestEntry && !isScratch;
                          const key = `${snapshot.name}/${fileName}`;
                          return (
                            <div
                              key={fileName}
                              className="flex items-center justify-between gap-2 text-caption text-muted-foreground"
                            >
                              <span className="truncate" title={isScratch ? t("settings.saving.scratchLabel", "Unsaved document") : fileName}>
                                {isScratch ? (
                                  <>
                                    <span aria-hidden="true">✎ </span>
                                    {fileName.replace(/^scratch_/, "").replace(/\.md$/, "")}
                                  </>
                                ) : (
                                  fileName
                                )}
                              </span>
                              {isScratch ? (
                                <button
                                  type="button"
                                  onClick={() => void handleOpenScratch(snapshot, fileName)}
                                  disabled={restoring === key}
                                  aria-label={`${t("settings.saving.open", "Open")}: ${fileName.replace(/^scratch_/, "").replace(/\.md$/, "")}`}
                                  className="flex h-6 items-center gap-1 px-1.5 rounded-sm text-caption text-primary hover:bg-primary/10 transition-colors disabled:opacity-50 shrink-0"
                                >
                                  {restoring === key ? <Loader2 aria-hidden="true" size={10} className="animate-spin" /> : null}
                                  {t("settings.saving.open", "Open")}
                                </button>
                              ) : canRestore ? (
                                <button
                                  type="button"
                                  onClick={() => void handleRestoreFile(snapshot, fileName)}
                                  disabled={restoring === key}
                                  aria-label={`${t("settings.saving.restore", "Restore")}: ${fileName}`}
                                  className="flex h-6 items-center gap-1 px-1.5 rounded-sm text-caption text-primary hover:bg-primary/10 transition-colors disabled:opacity-50 shrink-0"
                                >
                                  {restoring === key ? (
                                    <Loader2 aria-hidden="true" size={10} className="animate-spin" />
                                  ) : (
                                    <RotateCcw aria-hidden="true" size={10} />
                                  )}
                                  {t("settings.saving.restore", "Restore")}
                                </button>
                              ) : (
                                <Button variant="ghost" size="icon"
                                  onClick={() => void revealPath(joinPath(snapshot.path, fileName))}
                                  className="shrink-0"
                                  aria-label={`${t(revealLabelKey(platform))}: ${fileName}`}
                                  title={t(revealLabelKey(platform))}
                                >
                                  <FolderOpen aria-hidden="true" size={10} />
                                </Button>
                              )}
                            </div>
                          );
                        })}
                      </div>
                    )}
                  </div>
                ))}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
