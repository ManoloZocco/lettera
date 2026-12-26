import { useEffect, useRef, useCallback, useState } from "react";
import { sharesFileWith, useAppStore } from "@/stores/app-store";
import { dateToWriteOver } from "@/lib/conflict";
import { saveTab, reportSaveError } from "@/lib/tauri";
import { findTab } from "@/lib/tab-text";
import { NEW_FILE } from "@/lib/path-utils";

/** Continuous typing, without a pause as long as the interval, still saves this often. */
const MAX_WAIT_MS = 30_000;

/** A save that failed is tried again this often: the disk can be back, and nobody types. */
export const RETRY_MS = 10_000;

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
  const retryTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const savingRef = useRef(false);
  // Goes up when a save ends with text still to be saved: another one is due.
  const [round, setRound] = useState(0);

  const attempt = useCallback(async (isRetry: boolean) => {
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
      const known = await dateToWriteOver(tab);
      if (known === undefined) return;

      // Meanwhile the user may have gone to another tab, or closed this one.
      const current = findTab(tab.id);
      if (!current || current.path !== currentFile) return;

      state.setSaveState("saving");
      await saveTab(current, known);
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
      // The user knows since the first time.
      if (!isRetry) void reportSaveError(err, currentFile, tab.kind === "code" ? tab.textEncoding : undefined);
      useAppStore.getState().setSaveState("idle");
      if (retryTimerRef.current) clearTimeout(retryTimerRef.current);
      retryTimerRef.current = setTimeout(() => {
        // Who saves by hand decides when.
        if (useAppStore.getState().settings.autoSaveInterval > 0) void attempt(true);
      }, RETRY_MS);
    } finally {
      savingRef.current = false;
    }
  }, [paneIndex]);
  const save = useCallback(() => attempt(false), [attempt]);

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

  // Clean up the other timers on unmount
  useEffect(() => {
    return () => {
      if (flashTimerRef.current) clearTimeout(flashTimerRef.current);
      if (retryTimerRef.current) clearTimeout(retryTimerRef.current);
    };
  }, []);

  return { save };
}
