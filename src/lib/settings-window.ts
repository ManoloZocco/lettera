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
/** Sent by the settings window to the editor window when it hides itself on close. */
export const SETTINGS_HIDDEN_EVENT = "settings://hidden";
/**
 * Sent by the settings window to the editor window once its first screen is
 * rendered. The window is created hidden and shown only then: shown at once, it
 * stayed empty for about 115 ms while the page loaded.
 */
export const SETTINGS_READY_EVENT = "settings://ready";
/** How long to wait for `SETTINGS_READY_EVENT` before showing the window anyway. */
export const SETTINGS_READY_TIMEOUT_MS = 1500;
/**
 * How long a hidden settings window is kept before it is destroyed. The window
 * runs in a WebKit process of its own (about 37 MB on macOS): kept for a quick
 * reopen, released when nobody comes back to it.
 */
export const SETTINGS_RELEASE_AFTER_MS = 2 * 60_000;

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
let releaseTimer: ReturnType<typeof setTimeout> | null = null;
let releasing: Promise<void> | null = null;
/** Settles when the current settings window has its first screen, or has timed out. */
let settingsWindowReady: Promise<void> | null = null;

/**
 * Start waiting for the settings window to be ready. Call it before creating the
 * window, so the signal cannot arrive before anyone listens.
 */
async function waitForSettingsWindowReady(): Promise<void> {
  const { once } = await import("@tauri-apps/api/event");
  let markReady!: () => void;
  const ready = new Promise<void>((resolve) => {
    markReady = resolve;
  });
  const unlisten = await once(SETTINGS_READY_EVENT, () => markReady());
  const timeout = setTimeout(() => markReady(), SETTINGS_READY_TIMEOUT_MS);
  settingsWindowReady = ready.finally(() => {
    clearTimeout(timeout);
    unlisten();
  });
}

function cancelSettingsWindowRelease(): void {
  if (releaseTimer) clearTimeout(releaseTimer);
  releaseTimer = null;
}

/** Destroy the settings window unless it is visible or being opened. */
async function releaseSettingsWindow(): Promise<void> {
  if (openingSettingsWindow) return;
  const { WebviewWindow } = await getWebviewWindowModule();
  const existing = await WebviewWindow.getByLabel(SETTINGS_WINDOW_LABEL);
  if (!existing || openingSettingsWindow || (await existing.isVisible())) return;
  // Wait for the window to be gone before a later open creates a new one with
  // the same label; the timeout keeps a lost event from blocking every open.
  const gone = new Promise<void>((resolve) => {
    const timeout = setTimeout(resolve, 2000);
    void existing.once("tauri://destroyed", () => {
      clearTimeout(timeout);
      resolve();
    });
  });
  await existing.destroy();
  await gone;
  prewarmPromise = null;
  settingsWindowReady = null;
}

/**
 * Release the hidden settings window after `SETTINGS_RELEASE_AFTER_MS`, unless
 * it is opened again before then.
 */
export function scheduleSettingsWindowRelease(): void {
  cancelSettingsWindowRelease();
  releaseTimer = setTimeout(() => {
    releaseTimer = null;
    releasing = releaseSettingsWindow()
      .catch((err) => console.error("Failed to release the settings window:", err))
      .finally(() => {
        releasing = null;
      });
  }, SETTINGS_RELEASE_AFTER_MS);
}

/**
 * In the editor window: release the settings window some time after it hides
 * itself. Returns the cleanup.
 */
export function watchSettingsWindowRelease(): () => void {
  let unlisten: (() => void) | undefined;
  let stopped = false;
  import("@tauri-apps/api/event")
    .then(({ listen }) => listen(SETTINGS_HIDDEN_EVENT, () => scheduleSettingsWindowRelease()))
    .then((cleanup) => {
      if (stopped) cleanup();
      else unlisten = cleanup;
    })
    .catch(() => {});
  return () => {
    stopped = true;
    unlisten?.();
    cancelSettingsWindowRelease();
  };
}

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
    // Created hidden: shown once its page is ready (SETTINGS_READY_EVENT), or
    // never if it was only prepared for a click that did not come.
    visible: false,
    focus: false,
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
 * Create the settings window hidden when the user is about to open it (the
 * pointer on the settings button, or keyboard focus on it), so the click finds
 * it ready. Safe to call many times. A window nobody shows is released after
 * `SETTINGS_RELEASE_AFTER_MS`.
 *
 * The window intercepts its own close event and hides instead of destroying,
 * so a reopen soon after reuses the webview.
 */
export function prewarmSettingsWindow(): void {
  if (prewarmPromise || !isTauriDesktop()) return;

  prewarmPromise = (async () => {
    try {
      const { WebviewWindow } = await getWebviewWindowModule();
      const existing = await WebviewWindow.getByLabel(SETTINGS_WINDOW_LABEL);
      if (existing) return;

      await waitForSettingsWindowReady();
      const webview = new WebviewWindow(
        SETTINGS_WINDOW_LABEL,
        getSettingsWindowOptions(SETTINGS_TRAFFIC_LIGHT_POSITION),
      );

      await new Promise<void>((resolve) => {
        let settled = false;
        const settle = () => { if (settled) return; settled = true; resolve(); };
        void webview.once("tauri://created", settle);
        void webview.once("tauri://error", settle);
      });
      if (!openingSettingsWindow) scheduleSettingsWindowRelease();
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

  cancelSettingsWindowRelease();
  openingSettingsWindow = (async () => {
    // Wait for a release or a prewarm in progress to finish.
    if (releasing) await releasing;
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
        // Prepared a moment ago, when the pointer reached the button: it may still be loading.
        if (settingsWindowReady) await settingsWindowReady;
        await existing.show();
        await existing.setFocus();
        if (initialTab) {
          const { emitTo } = await import("@tauri-apps/api/event");
          await emitTo(SETTINGS_WINDOW_LABEL, SETTINGS_OPEN_TAB_EVENT, initialTab);
        }
        return;
      }

      await waitForSettingsWindowReady();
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
      await settingsWindowReady;
      await webview.show();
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
