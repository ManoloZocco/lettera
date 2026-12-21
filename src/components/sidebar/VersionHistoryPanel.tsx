import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { History, RotateCcw } from "lucide-react";
import { toast } from "sonner";
import { useAppStore } from "@/stores/app-store";
import {
  applyRestoredVersion,
  listVersions,
  readVersion,
  restoreVersion,
  type DocumentVersion,
} from "@/lib/history-store";
import { NEW_FILE } from "@/lib/path-utils";
import { documentFileText } from "@/lib/tab-text";
import { Button } from "@/components/ui/Button";

/**
 * Earlier versions of the document in front of you.
 *
 * Comparison is deliberately plain: the lines this version has and the current
 * text does not, and the other way round. A word-level diff would read better
 * on a screenshot and worse at four in the morning, when the only question is
 * which paragraph went missing.
 */
export function VersionHistoryPanel() {
  const { t, i18n } = useTranslation();
  const currentFile = useAppStore((s) => s.currentFile);
  const versionHistory = useAppStore((s) => s.settings.versionHistory);
  const vaultFolder = useAppStore((s) => s.settings.vaultFolder);

  const [versions, setVersions] = useState<DocumentVersion[]>([]);
  const [loading, setLoading] = useState(false);
  const [openVersion, setOpenVersion] = useState<string | null>(null);
  const [comparison, setComparison] = useState<{ added: string[]; removed: string[] } | null>(null);

  const refresh = useCallback(async () => {
    if (!currentFile || currentFile === NEW_FILE) {
      setVersions([]);
      return;
    }
    setLoading(true);
    try {
      const list = await listVersions(currentFile);
      // The panel may be on another document by now, which must not get this list.
      if (useAppStore.getState().currentFile === currentFile) setVersions(list);
    } finally {
      setLoading(false);
    }
  }, [currentFile]);

  useEffect(() => {
    setOpenVersion(null);
    setComparison(null);
    void refresh();
  }, [refresh]);

  /**
   * The document in front of the user, to follow while a version is read or a
   * question is asked: by the end another one may be on screen. Its text is
   * read as a file (documentFileText), which is how versions are written:
   * anything less would show the frontmatter as a change, or lose it.
   */
  const documentInFront = () => {
    const { tabs, activeTabId } = useAppStore.getState();
    return tabs.find((tab) => tab.id === activeTabId);
  };

  const handleToggle = async (version: DocumentVersion) => {
    if (openVersion === version.name) {
      setOpenVersion(null);
      setComparison(null);
      return;
    }

    const doc = documentInFront();
    if (!doc) return;
    setOpenVersion(version.name);
    setComparison(null);
    try {
      const past = (await readVersion(version)).split("\n").map((line) => line.trim());
      const now = documentFileText(doc).split("\n").map((line) => line.trim());

      const nowSet = new Set(now);
      const pastSet = new Set(past);
      setComparison({
        removed: past.filter((line) => line.length > 0 && !nowSet.has(line)).slice(0, 12),
        added: now.filter((line) => line.length > 0 && !pastSet.has(line)).slice(0, 12),
      });
    } catch {
      toast.error(t("versions.readFailed"));
    }
  };

  const handleRestore = async (version: DocumentVersion) => {
    const doc = documentInFront();
    if (!doc) return;
    try {
      const { ask } = await import("@tauri-apps/plugin-dialog");
      const confirmed = await ask(
        t("versions.restoreConfirm", {
          date: version.date.toLocaleString(i18n.language),
        }),
        {
          title: "Lettera",
          kind: "warning",
          okLabel: t("versions.restore"),
          cancelLabel: t("common.cancel", "Cancel"),
        },
      );
      if (!confirmed) return;

      const restored = await restoreVersion(doc.path, version, documentFileText(doc));
      await applyRestoredVersion(doc.path, restored);
      toast.success(t("versions.restored"), { description: t("versions.restoredDesc") });
      await refresh();
    } catch (err) {
      console.error("Restore failed:", err);
      toast.error(t("versions.restoreFailed"));
    }
  };

  if (!vaultFolder || !versionHistory) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center text-muted-foreground gap-2 px-4">
        <History size={32} strokeWidth={1.5} className="opacity-40" aria-hidden="true" />
        <p className="text-xs text-center">
          {vaultFolder ? t("versions.disabled") : t("versions.needsVault")}
        </p>
      </div>
    );
  }

  if (!loading && versions.length === 0) {
    return (
      <div className="flex-1 flex flex-col items-center justify-center text-muted-foreground gap-2 px-4">
        <History size={32} strokeWidth={1.5} className="opacity-40" aria-hidden="true" />
        <p className="text-xs text-center">{t("versions.empty")}</p>
      </div>
    );
  }

  return (
    <div className="flex-1 overflow-y-auto scrollbar-auto-hide px-2 pb-3">
      <p className="px-1 pt-1 pb-2 text-caption uppercase tracking-wider text-muted-foreground">
        {t("versions.title")}
      </p>

      <ul className="space-y-1">
        {versions.map((version) => (
          <li key={version.name}>
            <div className="flex items-center gap-1">
              <Button variant="ghost" size="md"
                onClick={() => void handleToggle(version)}
                aria-expanded={openVersion === version.name}
                className="flex-1 text-left px-2 py-1 text-xs"
              >
                {version.date.toLocaleString(i18n.language, {
                  day: "2-digit",
                  month: "short",
                  hour: "2-digit",
                  minute: "2-digit",
                })}
              </Button>
              <Button variant="ghost" size="icon"
                onClick={() => void handleRestore(version)}
                aria-label={t("versions.restore")}
                title={t("versions.restore")}
               
              >
                <RotateCcw size={12} aria-hidden="true" />
              </Button>
            </div>

            {openVersion === version.name && comparison && (
              <div className="mx-2 mb-2 mt-1 rounded-md border border-border/60 p-2 space-y-1">
                {comparison.removed.length === 0 && comparison.added.length === 0 ? (
                  <p className="text-caption text-muted-foreground">{t("versions.identical")}</p>
                ) : (
                  <>
                    {comparison.removed.map((line, index) => (
                      <p
                        key={`removed-${index}`}
                        className="text-caption text-destructive line-clamp-2"
                      >
                        − {line}
                      </p>
                    ))}
                    {comparison.added.map((line, index) => (
                      <p
                        key={`added-${index}`}
                        className="text-caption text-success line-clamp-2"
                      >
                        + {line}
                      </p>
                    ))}
                  </>
                )}
              </div>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}
