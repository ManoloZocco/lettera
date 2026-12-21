import { useEffect, useRef, useCallback, useState } from "react";
import { sharesFileWith, useAppStore } from "@/stores/app-store";
import { saveDocumentHtml, saveCodeFile, reportSaveError, getFileMtime } from "@/lib/tauri";
import { findTab, liveTabText, markTabSaved } from "@/lib/tab-text";
import { NEW_FILE } from "@/lib/path-utils";
import i18n from "@/i18n";

/** Continuous typing, without a pause as long as the interval, still saves this often. */
const MAX_WAIT_MS = 30_000;

/**
 * Saves the document a while after the last edit. `onEdit` lets the editor
 * report each edit, so that the save waits for a pause in the typing, as the
 * setting describes it; without it the save comes one interval after the
 * first unsaved edit. Saving converts the whole document to Markdown: in a
 * 150,000-word novel that is about 45 ms, a visible hitch every 2 s if it
 * happens while the user is still typing.
 */
export function useAutoSave(
  paneIndex?: 0 | 1,
  onEdit?: (listener: () => void) => () => void,
) {
  const isUnsaved = useAppStore((s) => {
    if (paneIndex === undefined) return s.isUnsaved;
    const pane = s.panes[paneIndex];
    return pane.tabs.find((t) => t.id === pane.activeTabId)?.isUnsaved ?? false;
  });
  const autoSaveInterval = useAppStore((s) => s.settings.autoSaveInterval);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const flashTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const savingRef = useRef(false);
  // Goes up when a save ends with text still to be saved: another one is due.
  const [round, setRound] = useState(0);

  const save = useCallback(async () => {
    if (savingRef.current) return;
    const state = useAppStore.getState();
    const activePaneIndex = paneIndex ?? state.activePaneIndex;
    const pane = state.panes[activePaneIndex];
    const tab = pane.tabs.find((t) => t.id === pane.activeTabId);
    if (!tab || tab.path === NEW_FILE || !tab.isUnsaved || tab.isCardMode) return;
    // The same document open in both panes is saved by the pane it is written
    // in. The other pane only mirrors it, a step behind, without the trailing
    // space just typed: saving its copy put that copy back in the pane being
    // written in, and the space or the last keystrokes were lost.
    if (paneIndex !== undefined && paneIndex !== state.activePaneIndex) {
      const twin = state.panes[paneIndex === 0 ? 1 : 0].tabs.some((t) => sharesFileWith(t, tab));
      if (twin) return;
    }
    const currentFile = tab.path;

    savingRef.current = true;
    try {
      // External-change guard: if the file on disk is newer than the version
      // we loaded, someone else wrote it — ask before overwriting their work.
      if (tab.lastKnownMtime) {
        const diskMtime = await getFileMtime(currentFile);
        if (diskMtime !== null && diskMtime > tab.lastKnownMtime) {
          const { ask } = await import("@tauri-apps/plugin-dialog");
          const overwrite = await ask(
            i18n.t("conflict.overwritePrompt", "This file was changed outside Lettera. Overwrite it with your version?"),
            {
              title: "Lettera",
              kind: "warning",
              okLabel: i18n.t("conflict.overwrite", "Overwrite"),
              cancelLabel: i18n.t("common.cancel", "Cancel"),
            },
          );
          if (!overwrite) {
            // Acknowledge the disk version so the prompt doesn't repeat on
            // every auto-save tick (the user chose to keep their edits), and
            // offer the opposite resolution — reload the external version.
            void state.refreshTabMtime(currentFile);
            const { toast } = await import("sonner");
            toast.warning(i18n.t("conflict.keptLocal", "Keeping your version"), {
              description: i18n.t("conflict.keptLocalDesc", "The next save will overwrite the external changes."),
              action: {
                label: i18n.t("conflict.reload", "Reload from disk"),
                onClick: () => void useAppStore.getState().reloadTabFromDisk(currentFile),
              },
              duration: 20000,
            });
            return;
          }
        }
      }

      // Meanwhile the user may have gone to another tab, or closed this one.
      const current = findTab(tab.id);
      if (!current || current.path !== currentFile) return;

      state.setSaveState("saving");
      const html = liveTabText(current);
      if (current.kind === "code") await saveCodeFile(currentFile, html, current.textEncoding);
      else await saveDocumentHtml(currentFile, html, current.frontmatter);
      markTabSaved(tab.id, html);
      await state.refreshTabMtime(currentFile);
      state.setSaveState("saved");

      // Keys typed during the write, or another tab whose turn came while this
      // one was being saved: nothing else would set the timer again.
      const shown = useAppStore.getState().panes[activePaneIndex];
      if (shown.tabs.find((t) => t.id === shown.activeTabId)?.isUnsaved) setRound((n) => n + 1);

      // Flash "Saved" for 2 seconds then return to idle
      if (flashTimerRef.current) clearTimeout(flashTimerRef.current);
      flashTimerRef.current = setTimeout(() => {
        useAppStore.getState().setSaveState("idle");
      }, 2000);
    } catch (err) {
      void reportSaveError(err, currentFile, tab.kind === "code" ? tab.textEncoding : undefined);
      useAppStore.getState().setSaveState("idle");
    } finally {
      savingRef.current = false;
    }
  }, [paneIndex]);

  // Debounced auto-save: configurable interval after the last edit (0 = disabled),
  // at the latest MAX_WAIT_MS after the first unsaved one
  useEffect(() => {
    if (!isUnsaved || autoSaveInterval <= 0) return;

    const firstEdit = Date.now();
    const schedule = () => {
      if (timerRef.current) clearTimeout(timerRef.current);
      const deadline = firstEdit + Math.max(MAX_WAIT_MS, autoSaveInterval) - Date.now();
      timerRef.current = setTimeout(save, Math.max(0, Math.min(autoSaveInterval, deadline)));
    };
    schedule();
    const stopListening = onEdit?.(schedule);

    return () => {
      stopListening?.();
      if (timerRef.current) clearTimeout(timerRef.current);
    };
  }, [isUnsaved, save, autoSaveInterval, onEdit, round]);

  // Save on window blur (focus loss) — always active regardless of interval setting
  useEffect(() => {
    const handleBlur = () => save();

    window.addEventListener("blur", handleBlur);
    return () => window.removeEventListener("blur", handleBlur);
  }, [save]);

  // Save on visibility change (tab switch) — always active
  useEffect(() => {
    const handleVisibilityChange = () => {
      if (document.hidden) save();
    };

    document.addEventListener("visibilitychange", handleVisibilityChange);
    return () =>
      document.removeEventListener("visibilitychange", handleVisibilityChange);
  }, [save]);

  // Clean up flash timer on unmount
  useEffect(() => {
    return () => {
      if (flashTimerRef.current) clearTimeout(flashTimerRef.current);
    };
  }, []);

  return { save };
}
