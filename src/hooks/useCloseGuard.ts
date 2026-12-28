import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { findTabInPanes, isCodeTab, isDiscardableDraft, isPreviewTab, useAppStore, type Tab } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";
import { liveTabText } from "@/lib/tab-text";
import { reportSaveError, saveAllDocuments, saveDocumentAs } from "@/lib/tauri";
import { unsavedWorkBeforeRestart } from "@/lib/updater";
import { dropDrafts } from "@/lib/drafts";
import { persistSessionNow } from "@/lib/session";
import { getDesktopPlatform } from "@/lib/platform";
import { reloadPage } from "@/lib/reload-page";

/** An unsaved sheet with no file and something in it, if any: a preview is of its source. */
function nextUntitledSheet(): { id: string; pane: 0 | 1 } | null {
  const isWaiting = (tab: Tab) => {
    if (!tab.isUnsaved || tab.path !== NEW_FILE || isPreviewTab(tab)) return false;
    const content = liveTabText(tab);
    return isCodeTab(tab) ? content.trim() !== "" : !isDiscardableDraft({ ...tab, content }, null, false);
  };
  const found = findTabInPanes(useAppStore.getState(), isWaiting);
  return found && { id: found.tab.id, pane: found.pane };
}

/**
 * Intercepts the window close event and Quit in the menu. If there are unsaved changes in any
 * tab, asks whether to save them, and goes only once nothing that exists
 * only in memory would be lost.
 *
 * On a Mac, as in the other Mac apps, closing the window does not quit
 * Lettera: the window hides and the page starts over out of sight, in the
 * state a new launch would give, so a click on the Dock icon shows it at
 * once (RunEvent::Reopen in src-tauri/src/lib.rs). Quitting is Lettera › Quit,
 * that comes here as long as `guard_quit` says so (src-tauri/src/menu.rs).
 */
export function useCloseGuard() {
  const { t } = useTranslation();

  useEffect(() => {
    const unlisten: (() => void)[] = [];
    let isGone = false;
    /** Runs `stop` when the hook goes, or now if it is gone already. */
    const onGone = (stop: () => void) => (isGone ? stop() : unlisten.push(stop));

    async function setup() {
      try {
        const [{ getCurrentWindow }, { listen }, { exit }, { message }, platform] = await Promise.all([
          import("@tauri-apps/api/window"),
          import("@tauri-apps/api/event"),
          import("@tauri-apps/plugin-process"),
          import("@tauri-apps/plugin-dialog"),
          getDesktopPlatform(),
        ]);
        const appWindow = getCurrentWindow();
        const close = async () => {
          if (platform !== "macos") return appWindow.destroy();
          await appWindow.hide();
          reloadPage();
        };

        /** True if nothing would be lost, or the user says so. */
        const mayLeave = async (): Promise<boolean> => {
          // Any tab counts, whatever the panes show: with a code view or an
          // image in front there is no TipTap editor, and the other tabs'
          // changes are still only in memory.
          const hasUnsaved = useAppStore.getState().panes.some((pane) => pane.tabs.some((t) => t.isUnsaved));

          // Nothing to lose: the window goes straight away.
          if (!hasUnsaved) return true;

          const saveLabel = t("closeGuard.saveAndClose");
          const discardLabel = t("closeGuard.discard");
          const choice = await message(t("closeGuard.message"), {
            title: "Lettera",
            kind: "warning",
            buttons: { yes: saveLabel, no: discardLabel, cancel: t("common.cancel", "Cancel") },
          });
          // Only an explicit answer acts. Esc and the close box come back as
          // "Cancel" or as the cancel label: the window stays as it is.
          const save = choice === saveLabel || choice === "Yes";
          const discard = choice === discardLabel || choice === "No";
          if (!save && !discard) return false;

          if (save) {
            // Listed before saving: a save marks every tab of the same file
            // saved, a Card Mode one included, whose cards it did not write.
            const { cardMode } = unsavedWorkBeforeRestart(useAppStore.getState().panes);
            for (;;) {
              const failures = await saveAllDocuments();
              if (failures.length > 0 || cardMode.length > 0) {
                // What is not on disk exists nowhere else: closing now would
                // lose it. The window stays open and says what is left: files
                // that could not be written, and Card Mode documents, which
                // save themselves.
                for (const failure of failures) {
                  await reportSaveError(failure.error, failure.path, failure.encoding);
                }
                if (cardMode.length > 0) {
                  const documents = cardMode.map((name) => t("common.quotedName", { name }));
                  // Keyed, so that another attempt replaces the message.
                  toast.error(t("closeGuard.cardModeBlocks", { documents }), { id: "close-guard:card-mode" });
                }
                return false;
              }
              // A sheet without a file asks for one, and the user sees which. What
              // is written meanwhile, there or elsewhere, is saved on the next round.
              const sheet = nextUntitledSheet();
              if (!sheet) break;
              useAppStore.getState().setActivePaneIndex(sheet.pane);
              useAppStore.getState().switchTab(sheet.id);
              if (!(await saveDocumentAs(sheet.id))) return false;
            }
          }

          // Everything saved, or the user chose to discard it.
          return true;
        };

        // One question at a time: ⌘Q held down, or pressed again, asks once.
        let isLeaving = false;
        const leave = async (go: () => Promise<void>) => {
          if (isLeaving) return;
          isLeaving = true;
          try {
            if (!(await mayLeave())) return;
            await persistSessionNow(useAppStore.getState()).catch(() => {});
            // The user has decided about each document: none has to come back.
            await dropDrafts();
            await go();
          } finally {
            isLeaving = false;
          }
        };

        onGone(
          await appWindow.onCloseRequested(async (event) => {
            // The guard decides when and how the window goes, through close().
            event.preventDefault();
            await leave(close);
          }),
        );
        onGone(
          await listen<{ id: string }>("menu://command", ({ payload }) => {
            if (payload.id !== "app.quit") return;
            leave(() => exit(0)).catch((err: unknown) => console.error("Failed to quit:", err));
          }),
        );
        if (isGone) return;
        onGone(() => void invoke("guard_quit", { isGuarded: false }));
        await invoke("guard_quit", { isGuarded: true });
      } catch {
        // Dev mode without Tauri — no-op
      }
    }

    setup();
    return () => {
      isGone = true;
      unlisten.forEach((stop) => stop());
    };
  }, [t]);
}
