import { useEffect, useRef } from "react";
import { useAppStore } from "@/stores/app-store";
import { getFileMtime } from "@/lib/tauri";
import { NEW_FILE, getFileName } from "@/lib/path-utils";
import { keepMine } from "@/lib/conflict";
import i18n from "@/i18n";
import { toast } from "sonner";

/**
 * Detects files changed outside Lettera (cloud sync, git, another editor).
 *
 * On every window focus / visibility gain, the mtime of each open text
 * document is compared with the one recorded at open/save time:
 * - clean tab → silently reloaded from disk;
 * - dirty tab → conflict toast: reload (discard local edits) or keep
 *   (acknowledge the disk version; the next save overwrites it).
 */
export function useExternalChanges() {
  const scanningRef = useRef(false);
  /** Conflicts already shown, keyed by `path:diskMtime`, to avoid toast spam. */
  const notifiedRef = useRef(new Set<string>());

  useEffect(() => {
    const scan = async () => {
      if (scanningRef.current) return;
      scanningRef.current = true;
      try {
        const state = useAppStore.getState();

        // Collapse tabs into unique paths; a path counts as dirty if ANY tab
        // bound to it has unsaved edits (split view can duplicate a file).
        const byPath = new Map<string, { dirty: boolean; known: number | undefined }>();
        for (const pane of state.panes) {
          for (const tab of pane.tabs) {
            if (tab.path === NEW_FILE || tab.isCardMode || tab.content.startsWith("__IMAGE__")) continue;
            const prev = byPath.get(tab.path);
            byPath.set(tab.path, {
              dirty: (prev?.dirty ?? false) || tab.isUnsaved,
              known: prev?.known ?? tab.lastKnownMtime,
            });
          }
        }

        for (const [path, info] of byPath) {
          const diskMtime = await getFileMtime(path);
          if (diskMtime === null) continue;

          if (info.known === undefined) {
            // No baseline yet (tab opened before this feature) — record one.
            void useAppStore.getState().refreshTabMtime(path);
            continue;
          }
          // Older too: a copy, an archive or a sync can keep the date of the original.
          if (diskMtime === info.known) continue;

          const fileName = getFileName(path);
          if (!info.dirty) {
            if (await useAppStore.getState().reloadTabFromDisk(path)) {
              toast.info(i18n.t("conflict.reloaded", "Updated from disk"), {
                description: fileName,
                duration: 4000,
              });
            }
            continue;
          }

          const conflictKey = `${path}:${diskMtime}`;
          if (notifiedRef.current.has(conflictKey)) continue;
          notifiedRef.current.add(conflictKey);

          toast.warning(i18n.t("conflict.externalChange", "File changed outside Lettera"), {
            description: i18n.t("conflict.externalChangeDesc", {
              defaultValue: "“{{name}}” was modified by another app while you have unsaved edits.",
              name: fileName,
            }),
            action: {
              label: i18n.t("conflict.reload", "Reload from disk"),
              onClick: () => void useAppStore.getState().reloadTabFromDisk(path),
            },
            cancel: {
              label: i18n.t("conflict.keepMine", "Keep mine"),
              onClick: () => void keepMine(path),
            },
            duration: Infinity,
            onDismiss: () => notifiedRef.current.delete(conflictKey),
          });
        }
      } finally {
        scanningRef.current = false;
      }
    };

    const onFocus = () => void scan();
    const onVisibility = () => {
      if (!document.hidden) void scan();
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);
}
