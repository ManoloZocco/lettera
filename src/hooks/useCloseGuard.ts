import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { useAppStore } from "@/stores/app-store";
import { reportSaveError, saveAllDocuments } from "@/lib/tauri";
import { unsavedWorkBeforeRestart } from "@/lib/updater";
import { dropDrafts } from "@/lib/drafts";
import { persistSessionNow } from "@/lib/session";
import { getDesktopPlatform } from "@/lib/platform";
import { reloadPage } from "@/lib/reload-page";

/**
 * Intercepts the window close event. If there are unsaved changes in any
 * tab, asks whether to save them, and closes only once nothing that exists
 * only in memory would be lost.
 *
 * On a Mac, as in the other Mac apps, closing the window does not quit
 * Lettera: the window hides and the page starts over out of sight, in the
 * state a new launch would give, so a click on the Dock icon shows it at
 * once (RunEvent::Reopen in src-tauri/src/lib.rs). Quitting is Lettera › Quit.
 */
export function useCloseGuard() {
  const { t } = useTranslation();

  useEffect(() => {
    let unlisten: (() => void) | null = null;

    async function setup() {
      try {
        const [{ getCurrentWindow }, { message }, platform] = await Promise.all([
          import("@tauri-apps/api/window"),
          import("@tauri-apps/plugin-dialog"),
          getDesktopPlatform(),
        ]);
        const appWindow = getCurrentWindow();
        const close = async () => {
          await persistSessionNow(useAppStore.getState()).catch(() => {});
          // The user has decided about each document: none has to come back.
          await dropDrafts();
          if (platform !== "macos") return appWindow.destroy();
          await appWindow.hide();
          reloadPage();
        };

        unlisten = await appWindow.onCloseRequested(async (event) => {
          // The guard decides when and how the window goes, through close().
          event.preventDefault();
          // Any tab counts, whatever the panes show: with a code view or an
          // image in front there is no TipTap editor, and the other tabs'
          // changes are still only in memory.
          const hasUnsaved = useAppStore.getState().panes.some((pane) => pane.tabs.some((t) => t.isUnsaved));

          // Nothing to lose: the window goes straight away.
          if (!hasUnsaved) return close();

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
          if (!save && !discard) return;

          if (save) {
            // Counted before saving: a save marks every tab of the same file
            // saved, a Card Mode one included, whose cards it did not write.
            const { untitled, cardMode } = unsavedWorkBeforeRestart(useAppStore.getState().panes);
            const failures = await saveAllDocuments();
            if (failures.length > 0 || untitled > 0 || cardMode.length > 0) {
              // What is not on disk exists nowhere else: closing now would
              // lose it. The window stays open and says what is left: files
              // that could not be written, untitled sheets, which have no
              // file to go to, and Card Mode documents, which save themselves.
              for (const failure of failures) {
                await reportSaveError(failure.error, failure.path, failure.encoding);
              }
              // Keyed, so that another attempt replaces the message.
              if (untitled > 0) toast.error(t("closeGuard.untitledBlocks"), { id: "close-guard:untitled" });
              if (cardMode.length > 0) {
                const documents = cardMode.map((name) => t("common.quotedName", { name }));
                toast.error(t("closeGuard.cardModeBlocks", { documents }), { id: "close-guard:card-mode" });
              }
              return;
            }
          }

          // Everything saved, or the user chose to discard it.
          await close();
        });
      } catch {
        // Dev mode without Tauri — no-op
      }
    }

    setup();
    return () => unlisten?.();
  }, [t]);
}
