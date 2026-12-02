import { useAppStore, type AppSettings } from "@/stores/app-store";
import { isTauriDesktop } from "@/lib/tauri";
import { browserPlatform } from "@/lib/platform";
import type { WindowOptions } from "@tauri-apps/api/window";
import {
  SETTINGS_TAB_IDS,
  type SettingsTabId,
} from "@/components/settings/settings-tab-ids";

/** The editor window: the one tauri.conf.json declares, which Tauri labels "main". */
export const MAIN_WINDOW_LABEL = "main";
export const SETTINGS_WINDOW_LABEL = "settings";
const SETTINGS_WINDOW_PARAM = "window";
const SETTINGS_WINDOW_TAB_PARAM = "tab";
export const SETTINGS_CHANGED_EVENT = "settings://changed";
export const SETTINGS_OPEN_TAB_EVENT = "settings://open-tab";

export interface SettingsChangedPayload {
  source: string;
  settings: AppSettings;
}

const SETTINGS_TRAFFIC_LIGHT_POSITION: NonNullable<WindowOptions["trafficLightPosition"]> = {
  x: 14,
  y: 20,
} as unknown as NonNullable<WindowOptions["trafficLightPosition"]>;

export function isSettingsWindow(
  windowLabel: string | null | undefined,
  search = typeof window === "undefined" ? "" : window.location.search,
): boolean {
  if (windowLabel === SETTINGS_WINDOW_LABEL) return true;
  return new URLSearchParams(search).get(SETTINGS_WINDOW_PARAM) === SETTINGS_WINDOW_LABEL;
}

/**
 * Tab ids that no longer exist, mapped to where their settings went:
 * "Saving" and "Sync" merged into "Vault & data"; later the writing modes
 * gathered in one tab, Experience became Sounds, and Statistics and Pomodoro
 * merged into Daily writing.
 */
const RETIRED_TAB_IDS: Record<string, SettingsTabId> = {
  saving: "vaultData",
  sync: "vaultData",
  typewriter: "writingModes",
  experience: "sounds",
  statistics: "dailyWriting",
  pomodoro: "dailyWriting",
};

/**
 * Map a persisted or deep-linked tab id onto a tab that still exists.
 * Returns null when the id belongs to no known tab.
 */
export function normalizeSettingsTabId(value: string): SettingsTabId | null {
  const retired = RETIRED_TAB_IDS[value];
  if (retired) return retired;
  return SETTINGS_TAB_IDS.includes(value as SettingsTabId)
    ? (value as SettingsTabId)
    : null;
}

export function getSettingsWindowInitialTab(
  search = typeof window === "undefined" ? "" : window.location.search,
): SettingsTabId | null {
  const value = new URLSearchParams(search).get(SETTINGS_WINDOW_TAB_PARAM);
  if (!value) return null;
  return normalizeSettingsTabId(value);
}

export function getSettingsWindowUrl(
  currentUrl = typeof window === "undefined"
    ? "/"
    : `${window.location.pathname}${window.location.search}`,
  initialTab?: SettingsTabId,
): string {
  const url = new URL(currentUrl, "http://lettera.local");
  url.searchParams.set(SETTINGS_WINDOW_PARAM, SETTINGS_WINDOW_LABEL);
  if (initialTab) {
    url.searchParams.set(SETTINGS_WINDOW_TAB_PARAM, initialTab);
  } else {
    url.searchParams.delete(SETTINGS_WINDOW_TAB_PARAM);
  }
  return `${url.pathname}${url.search}`;
}

type SettingsWindowOptions = WindowOptions & { url: string };

// Cached module import — resolved once, reused for all subsequent calls.
let webviewWindowModule: typeof import("@tauri-apps/api/webviewWindow") | null = null;
async function getWebviewWindowModule() {
  if (!webviewWindowModule) {
    webviewWindowModule = await import("@tauri-apps/api/webviewWindow");
  }
  return webviewWindowModule;
}

let openingSettingsWindow: Promise<void> | null = null;
let prewarmPromise: Promise<void> | null = null;

function getSettingsWindowOptions(
  trafficLightPosition: NonNullable<WindowOptions["trafficLightPosition"]>,
  initialTab?: SettingsTabId,
): SettingsWindowOptions {
  return {
    url: getSettingsWindowUrl(undefined, initialTab),
    title: "Impostazioni",
    width: 860,
    height: 640,
    minWidth: 760,
    minHeight: 520,
    center: true,
    focus: true,
    resizable: true,
    decorations: true,
    titleBarStyle: "overlay" as const,
    trafficLightPosition,
    hiddenTitle: true,
    // Opaque on macOS, as the main window (tauri.macos.conf.json): a transparent
    // window costs CPU at every blink of the caret and shows nothing more.
    transparent: browserPlatform() !== "macos",
    shadow: true,
    preventOverflow: true,
  };
}

/**
 * Pre-create the settings window hidden in background so the first open is instant.
 * Called once after app loads; safe to call multiple times (idempotent).
 *
 * The window intercepts its own close event and hides instead of destroying,
 * so it can be reused on subsequent opens without recreating the webview.
 */
export function prewarmSettingsWindow(): void {
  if (prewarmPromise) return;

  prewarmPromise = (async () => {
    try {
      const { WebviewWindow } = await getWebviewWindowModule();
      const existing = await WebviewWindow.getByLabel(SETTINGS_WINDOW_LABEL);
      if (existing) return;

      const webview = new WebviewWindow(SETTINGS_WINDOW_LABEL, {
        ...getSettingsWindowOptions(SETTINGS_TRAFFIC_LIGHT_POSITION),
        visible: false,
        focus: false,
      });

      await new Promise<void>((resolve) => {
        let settled = false;
        const settle = () => { if (settled) return; settled = true; resolve(); };
        void webview.once("tauri://created", settle);
        void webview.once("tauri://error", settle);
      });
    } catch {
      prewarmPromise = null;
    }
  })();
}

/** The settings as a dialog inside the editor window, on `initialTab` when given. */
function openSettingsDialog(initialTab?: SettingsTabId): void {
  if (initialTab) useAppStore.getState().setSettingsInitialTab(initialTab);
  useAppStore.getState().setSettingsOpen(true);
}

export async function openSettingsWindow(initialTab?: SettingsTabId): Promise<void> {
  // In a plain browser, the website's demo, there is no window to open: the dialog is the settings.
  if (!isTauriDesktop()) return openSettingsDialog(initialTab);
  if (openingSettingsWindow) {
    await openingSettingsWindow;
    if (initialTab) {
      try {
        const { emitTo } = await import("@tauri-apps/api/event");
        await emitTo(SETTINGS_WINDOW_LABEL, SETTINGS_OPEN_TAB_EVENT, initialTab);
      } catch (err) {
        console.error("Failed to target settings tab after waiting for existing window:", err);
      }
    }
    return;
  }

  openingSettingsWindow = (async () => {
    // Wait for prewarm to finish if it's in progress.
    if (prewarmPromise) await prewarmPromise;

    let nativeWindowReady = false;
    const closeFallbackDialog = () => {
      useAppStore.getState().setSettingsInitialTab(null);
      useAppStore.getState().setSettingsOpen(false);
    };

    try {
      const { WebviewWindow } = await getWebviewWindowModule();
      const existing = await WebviewWindow.getByLabel(SETTINGS_WINDOW_LABEL);

      if (existing) {
        nativeWindowReady = true;
        closeFallbackDialog();
        await existing.show();
        await existing.setFocus();
        if (initialTab) {
          const { emitTo } = await import("@tauri-apps/api/event");
          await emitTo(SETTINGS_WINDOW_LABEL, SETTINGS_OPEN_TAB_EVENT, initialTab);
        }
        return;
      }

      const webview = new WebviewWindow(
        SETTINGS_WINDOW_LABEL,
        getSettingsWindowOptions(SETTINGS_TRAFFIC_LIGHT_POSITION, initialTab),
      );
      await new Promise<void>((resolve, reject) => {
        let settled = false;
        const settle = (callback: () => void) => {
          if (settled) return;
          settled = true;
          callback();
        };

        void webview.once("tauri://created", () => settle(resolve));
        void webview.once("tauri://error", (event) =>
          settle(() => reject(event.payload ?? new Error("Failed to create settings window"))),
        );
      });
      nativeWindowReady = true;
      closeFallbackDialog();
      await webview.setFocus();
    } catch (err) {
      if (nativeWindowReady) {
        console.error("Settings window opened, but a follow-up action failed:", err);
        return;
      }

      console.error("Failed to open settings window, falling back to dialog:", err);
      openSettingsDialog(initialTab);
    }
  })();

  try {
    await openingSettingsWindow;
  } finally {
    openingSettingsWindow = null;
  }
}
