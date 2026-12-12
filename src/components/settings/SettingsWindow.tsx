import { useCallback, useEffect, useState } from "react";
import { Toaster } from "sonner";
import { useTranslation } from "react-i18next";
import { usePlatform } from "@/hooks/usePlatform";
import { SettingsSurface } from "./SettingsSurface";
import {
  MAIN_WINDOW_LABEL,
  SETTINGS_HIDDEN_EVENT,
  SETTINGS_OPEN_TAB_EVENT,
  SETTINGS_READY_EVENT,
  getSettingsWindowInitialTab,
} from "@/lib/settings-window";
import type { SettingsTabId } from "./settings-sections";

export function SettingsWindow() {
  const { t } = useTranslation();
  const platform = usePlatform();
  const isMac = platform === "macos";
  const [activeTab, setActiveTab] = useState<SettingsTabId | null>(() =>
    getSettingsWindowInitialTab(),
  );

  const handleHeaderMouseDown = useCallback(
    async (event: React.MouseEvent<HTMLDivElement>) => {
      const target = event.target as HTMLElement;
      if (target.closest("button, a, input, select, textarea, [role='button']")) return;
      if (event.buttons !== 1) return;

      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const win = getCurrentWindow();
        if (event.detail === 2) {
          await win.toggleMaximize();
        } else {
          await win.startDragging();
        }
      } catch {
        // Browser fallback: nothing to drag outside the tab.
      }
    },
    [],
  );

  // The window's name is what a screen reader announces when it opens.
  useEffect(() => {
    document.title = `${t("settings.title")} — Lettera`;
  }, [t]);

  // The window is created hidden: the editor window shows it once its first
  // screen is here, so it never opens empty.
  useEffect(() => {
    import("@tauri-apps/api/event")
      .then(({ emitTo }) => emitTo(MAIN_WINDOW_LABEL, SETTINGS_READY_EVENT))
      .catch(() => {});
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen<SettingsTabId>(SETTINGS_OPEN_TAB_EVENT, (event) => {
          setActiveTab(event.payload);
        }),
      )
      .then((cleanup) => {
        unlisten = cleanup;
      })
      .catch(() => {});

    return () => {
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let unlistenClose: (() => void) | undefined;
    async function setupClose() {
      try {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const win = getCurrentWindow();
        unlistenClose = await win.onCloseRequested(async (event) => {
          console.log("SettingsWindow: onCloseRequested triggered");
          event.preventDefault();
          try {
            await win.hide();
            console.log("SettingsWindow: successfully hidden");
            // The editor window releases this window if it is not reopened soon.
            const { emitTo } = await import("@tauri-apps/api/event");
            await emitTo(MAIN_WINDOW_LABEL, SETTINGS_HIDDEN_EVENT);
          } catch (hideErr) {
            console.error("SettingsWindow: failed to hide window:", hideErr);
          }
        });
      } catch (err) {
        console.error("Failed to setup settings window close interceptor:", err);
      }
    }
    setupClose();
    return () => {
      unlistenClose?.();
    };
  }, []);

  return (
    <main className="h-screen overflow-hidden rounded-[10px] bg-background text-foreground">
      {/* The window's own title, so the headings below start from a level one. */}
      <h1 className="sr-only">{t("settings.title")}</h1>
      <SettingsSurface
        key={activeTab ?? "general"}
        className="h-full"
        showCloseButton={false}
        titlebarInset={isMac}
        onHeaderMouseDown={handleHeaderMouseDown}
        initialTab={activeTab ?? "general"}
      />
      <Toaster position="bottom-center" richColors closeButton containerAriaLabel={t("toast.regionLabel")} />
    </main>
  );
}
