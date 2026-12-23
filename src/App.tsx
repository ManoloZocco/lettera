import { useEffect, useRef, useState, lazy, Suspense } from "react";
import "@/i18n"; // Initialize i18n — actual language changes go through the store
import { installGlobalErrorHandlers } from "@/lib/crash-reporter";
import { isTauriDesktop } from "@/lib/tauri";
import { useCloseGuard } from "@/hooks/useCloseGuard";
import { useBackup } from "@/hooks/useBackup";
import { useSync } from "@/hooks/useSync";
import { useCommunityLocales } from "@/hooks/useCommunityLocales";
import { useSession } from "@/hooks/useSession";
import { useExternalChanges } from "@/hooks/useExternalChanges";
import { useVaultSync } from "@/hooks/useVaultSync";
import { useAudio } from "@/hooks/useAudio";
import { useAppConfiguration } from "@/hooks/useAppConfiguration";
import { useUpdateCheck } from "@/hooks/useUpdateCheck";
import { useAppStore } from "@/stores/app-store";
import { useSyncStore } from "@/stores/sync-store";
import { isSettingsWindow, openSettingsWindow, watchSettingsWindowRelease } from "@/lib/settings-window";
import { cn } from "@/lib/utils";
import { Titlebar } from "@/components/titlebar/Titlebar";
import { Sidebar } from "@/components/sidebar/Sidebar";
import { StartScreen } from "@/components/start-screen/StartScreen";
import { mainView } from "@/lib/main-view";
import { SplitContainer } from "@/components/editor/SplitContainer";
const SettingsDialog = lazy(() =>
  import("@/components/settings/SettingsDialog").then((m) => ({ default: m.SettingsDialog }))
);
const SettingsWindow = lazy(() =>
  import("@/components/settings/SettingsWindow").then((m) => ({ default: m.SettingsWindow }))
);
const CompileDialog = lazy(() =>
  import("@/components/compile/CompileDialog").then((m) => ({ default: m.CompileDialog }))
);
const ShortcutsPanel = lazy(() =>
  import("@/components/editor/ShortcutsPanel").then((m) => ({ default: m.ShortcutsPanel }))
);
const CommandPalette = lazy(() =>
  import("@/components/editor/CommandPalette").then((m) => ({ default: m.CommandPalette }))
);
const ImageInsertDialog = lazy(() =>
  import("@/components/editor/ImageInsertDialog").then((m) => ({ default: m.ImageInsertDialog }))
);
const WhatsNewDialog = lazy(() =>
  import("@/components/dialogs/WhatsNewDialog").then((m) => ({ default: m.WhatsNewDialog }))
);
const UpdateBanner = lazy(() =>
  import("@/components/dialogs/UpdateBanner").then((m) => ({ default: m.UpdateBanner }))
);
const WelcomeWindow = lazy(() =>
  import("@/components/welcome/WelcomeWindow").then((m) => ({ default: m.WelcomeWindow }))
);
import { ErrorBoundary } from "@/components/ErrorBoundary";
import { Toaster } from "sonner";
import { useTranslation } from "react-i18next";
import { tabLabel } from "@/lib/path-utils";
import { perfMonitor } from "@/lib/debug/perf-monitor";
import { markWriteReady } from "@/lib/write-ready";
import { AfterWriteReady } from "@/components/AfterWriteReady";

// Install crash reporting handlers once at module load (before React renders)
installGlobalErrorHandlers();

export default function App() {
  const configLoaded = useAppConfiguration();
  const windowLabel = useAppStore((s) => s.windowLabel);

  // Community translation bundles — registered here, above the settings-window
  // branch, because the settings window is a separate JS context: it needs the
  // bundles in its own i18n instance and the list in its own store, not just
  // the main window's.
  useCommunityLocales(configLoaded);

  if (isSettingsWindow(windowLabel)) {
    return (
      <Suspense fallback={null}>
        <SettingsWindow />
      </Suspense>
    );
  }

  return <MainApp configLoaded={configLoaded} />;
}

function MainApp({ configLoaded }: { configLoaded: boolean }) {
  const { t } = useTranslation();
  perfMonitor.mark("lettera:app-mount-start");
  useEffect(() => {
    perfMonitor.mark("lettera:app-mount-end");
    perfMonitor.measure("lettera:app-mount-duration", "lettera:app-mount-start", "lettera:app-mount-end");
  }, []);

  // Listen for file open requests from macOS "Open with" or double-click
  useEffect(() => {
    if (!configLoaded) return;

    let unlisten: (() => void) | undefined;
    let cancelled = false;

    async function setupFileOpenListener() {
      if (cancelled) return;

      // Listen for runtime file open events (macOS double-click / Open With when app is running)
      try {
        const { listen } = await import("@tauri-apps/api/event");
        const cleanup = await listen<string>("open-file", async (event) => {
          const store = useAppStore.getState();
          await store.openFile(event.payload);
        });
        if (cancelled) {
          cleanup();
        } else {
          unlisten = cleanup;
        }
      } catch (err) {
        console.error("Failed to setup runtime open-file listener:", err);
      }
    }

    setupFileOpenListener();

    return () => {
      cancelled = true;
      if (unlisten) unlisten();
    };
  }, [configLoaded]);

  // Global shortcut to prevent Cmd+W from closing the window natively.
  // We ALWAYS want Cmd+W to close the active tab, and never the application window.
  useEffect(() => {
    if (isTauriDesktop()) return;

    const handleGlobalKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "w") {
        e.preventDefault();
        const { activeTabId, safeCloseTab } = useAppStore.getState();
        if (activeTabId) {
          safeCloseTab(activeTabId);
        }
      }
    };
    window.addEventListener("keydown", handleGlobalKeyDown, { capture: true });
    return () => window.removeEventListener("keydown", handleGlobalKeyDown, { capture: true });
  }, []);

  // Global Mod+K opens the command palette, even when no editor is mounted
  // (Start Screen, image tabs, Card Mode without focus, etc.). We keep the
  // per-editor `view.commandPalette` keybinding as well — both call the same
  // store setter, so double-firing is a no-op.
  useEffect(() => {
    if (isTauriDesktop()) return;

    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        const { commandPaletteVisible, setCommandPaletteVisible, setCommandPaletteInitialQuery } = useAppStore.getState();
        setCommandPaletteInitialQuery("");
        setCommandPaletteVisible(!commandPaletteVisible);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT")
      ) {
        return;
      }

      if (!(e.metaKey || e.ctrlKey) || e.shiftKey || e.altKey || e.key !== ",") {
        return;
      }

      e.preventDefault();
      e.stopPropagation();
      void openSettingsWindow();
    };

    window.addEventListener("keydown", onKey, { capture: true });
    return () => window.removeEventListener("keydown", onKey, { capture: true });
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.tagName === "SELECT")
      ) {
        return;
      }

      if (!(e.metaKey || e.ctrlKey) || e.altKey) return;
      if (e.repeat) return;

      const store = useAppStore.getState();
      const activeTab = store.tabs.find((tab) => tab.id === store.activeTabId) ?? null;
      if (!activeTab || activeTab.isCardMode || activeTab.kind === "code" || activeTab.content.startsWith("__IMAGE__")) {
        return;
      }

      // Tauri's native CmdOrCtrl+= accelerator maps to the physical `=` key.
      // On some layouts `+` lives on a different physical key (for example the
      // key that also hosts `*` / `]`), so the native accelerator does not fire.
      // We catch only that desktop-specific gap here to avoid double-triggering
      // layouts where the native accelerator already works.
      if (isTauriDesktop() && e.key === "+" && e.code !== "Equal") {
        e.preventDefault();
        store.setEditorZoom(store.settings.editorZoom + 0.1);
        return;
      }

      if (isTauriDesktop()) return;

      if (e.key === "=" || e.key === "+") {
        e.preventDefault();
        store.setEditorZoom(store.settings.editorZoom + 0.1);
        return;
      }
      if (e.key === "0" && !e.shiftKey) {
        e.preventDefault();
        store.resetEditorZoom();
        return;
      }
      if (e.key === "-" && !e.shiftKey) {
        e.preventDefault();
        store.setEditorZoom(store.settings.editorZoom - 0.1);
      }
    };

    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // First-launch-per-version: compare the saved `lastSeenVersion` against
  // the current build. We wait for `configLoaded` so we read the persisted
  // value (not the default `null`) before deciding.
  //
  // ── Logic ────────────────────────────────────────────────────────────
  //   lastSeen === null                → fresh install; set silently, no dialog.
  //   lastSeen !== null && !== current → user upgraded; open the dialog if
  //                                      an entry was written since lastSeen,
  //                                      otherwise record the version silently.
  //   lastSeen === current             → nothing to do.
  //
  // Uses a ref guard so it runs at most once per app launch. Only the desktop
  // app has a version to ask for: in the website's demo there is no Tauri.
  const whatsNewHandledRef = useRef(false);
  useEffect(() => {
    if (!configLoaded || whatsNewHandledRef.current || !isTauriDesktop()) return;
    whatsNewHandledRef.current = true;

    const store = useAppStore.getState();
    const { lastSeenVersion } = store.settings;

    // Only the runtime Tauri version can drive this: the build-time constant is a
    // "0.1.0" placeholder in every build, and recording it as seen would
    // reopen the dialog on the next launch.
    const decide = async (current: string) => {
      if (lastSeenVersion === null) {
        store.setLastSeenVersion(current);
        return;
      }
      if (lastSeenVersion === current) return;
      const { RELEASE_NOTES, hasNotesSince } = await import("@/content/release-notes");
      if (hasNotesSince(RELEASE_NOTES, lastSeenVersion, current)) {
        store.setWhatsNewOpen(true);
      } else {
        store.setLastSeenVersion(current);
      }
    };

    import("@tauri-apps/api/app")
      .then((mod) => mod.getVersion())
      .then(decide)
      .catch((err) => console.error("What's New check failed:", err));
  }, [configLoaded]);

  const tabCount = useAppStore((s) => s.tabs.length);
  const activeEditor = useAppStore((s) => s.editor);
  const commandPaletteVisible = useAppStore((s) => s.commandPaletteVisible);
  const setCommandPaletteVisible = useAppStore((s) => s.setCommandPaletteVisible);
  const commandPaletteInitialQuery = useAppStore((s) => s.commandPaletteInitialQuery);
  const setCommandPaletteInitialQuery = useAppStore((s) => s.setCommandPaletteInitialQuery);
  const typewriterMode = useAppStore((s) => s.typewriterMode);
  const focusMode = useAppStore((s) => s.focusMode);
  const focusModeOpacity = useAppStore((s) => s.settings.focusModeOpacity);
  const distractionFree = useAppStore((s) => s.distractionFree);
  const dialogueFocus = useAppStore((s) => s.dialogueFocus);
  const dfBackground = useAppStore((s) => s.settings.distractionFreeBackground);
  const welcomeSeen = useAppStore((s) => s.settings.welcomeSeen);
  const sessionRestoring = useAppStore((s) => s.sessionRestoring);

  // (Removed skipStartScreen async tab creation as tabs are pre-populated synchronously in store initialization)

  const showEditor = tabCount > 0;
  const view = mainView({ showEditor, sessionRestoring, configLoaded });
  const activeTabTitle = useAppStore((s) => {
    const tab = s.tabs.find((candidate) => candidate.id === s.activeTabId);
    return tab ? tabLabel(tab, t("editor.untitled")) : null;
  });

  // The page title is what a screen reader says when the window is focused.
  useEffect(() => {
    document.title = activeTabTitle ? `${activeTabTitle} — Lettera` : "Lettera";
  }, [activeTabTitle]);

  // Edge-threshold reveal of chrome (titlebar / statusbar / sidebar) in distraction-free mode.
  // A mousemove listener toggles body-state classes when the cursor is within EDGE_THRESHOLD
  // of a window edge. Uses requestAnimationFrame to throttle state updates.
  const [dfReveal, setDfReveal] = useState({ top: false, bottom: false, left: false });
  useEffect(() => {
    if (!distractionFree) {
      setDfReveal({ top: false, bottom: false, left: false });
      return;
    }
    const EDGE_THRESHOLD = 24;
    let rafId: number | null = null;
    let pending: { x: number; y: number } | null = null;

    const flush = () => {
      rafId = null;
      if (!pending) return;
      const { x, y } = pending;
      pending = null;
      const next = {
        top: y <= EDGE_THRESHOLD,
        bottom: y >= window.innerHeight - EDGE_THRESHOLD,
        left: x <= EDGE_THRESHOLD,
      };
      setDfReveal((prev) =>
        prev.top === next.top && prev.bottom === next.bottom && prev.left === next.left
          ? prev
          : next,
      );
    };

    const onMouseMove = (e: MouseEvent) => {
      pending = { x: e.clientX, y: e.clientY };
      if (rafId === null) {
        rafId = requestAnimationFrame(flush);
      }
    };

    window.addEventListener("mousemove", onMouseMove);
    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      if (rafId !== null) cancelAnimationFrame(rafId);
    };
  }, [distractionFree]);

  return (
    <div
      className={cn(
        "flex flex-col h-screen overflow-hidden bg-background",
        typewriterMode && "typewriter-mode",
        focusMode && "focus-mode",
        dialogueFocus && "dialogue-focus",
        distractionFree && "distraction-free",
        distractionFree && dfReveal.top && "df-reveal-top",
        distractionFree && dfReveal.bottom && "df-reveal-bottom",
        distractionFree && dfReveal.left && "df-reveal-left",
      )}
      style={{ "--focus-dim-opacity": focusModeOpacity } as React.CSSProperties}
      {...(distractionFree && dfBackground !== "default" ? { "data-df-bg": dfBackground } : {})}
    >
      <Titlebar />

      <div className="flex flex-1 min-h-0">
        <Sidebar />

        <main className="flex-1 flex flex-col min-w-0" style={{ backgroundColor: "var(--background)" }}>
          {/* A document need not start with a heading; the page still gets a level one. */}
          {showEditor && <h1 className="sr-only">{activeTabTitle ?? "Lettera"}</h1>}
          <ErrorBoundary>
            {/* Nothing before the configuration or while the previous session
                is loading: no Start Screen flashing for users who will land in
                the editor (src/lib/main-view.ts). */}
            {view === "editor" ? <SplitContainer /> : view === "start" ? <StartScreen /> : null}
          </ErrorBoundary>
        </main>
      </div>

      {/* Closed dialogs load their code once the user can type: until then
          the page works on the editor alone. */}
      <AfterWriteReady>
        <Suspense fallback={null}>
          <ShortcutsPanel />
          <SettingsDialog />
          <CompileDialog />
          <WhatsNewDialog />
          <UpdateBanner />
          <CommandPalette
            editor={activeEditor}
            visible={commandPaletteVisible}
            mode="dialog"
            initialQuery={commandPaletteInitialQuery}
            onClose={() => {
              setCommandPaletteVisible(false);
              setCommandPaletteInitialQuery("");
            }}
          />
          <ImageInsertDialog />
        </Suspense>
      </AfterWriteReady>
      {/* Gated on configLoaded so we only decide AFTER persisted settings
          have hydrated — avoids a one-frame flash of the welcome window for
          returning users whose `welcomeSeen` is true on disk. */}
      {configLoaded && !welcomeSeen && (
        <Suspense fallback={null}>
          <WelcomeWindow />
        </Suspense>
      )}
      <DeferredServices configLoaded={configLoaded} />
      <Toaster position="bottom-center" richColors closeButton containerAriaLabel={t("toast.regionLabel")} />
    </div>
  );
}

function DeferredServices({ configLoaded }: { configLoaded: boolean }) {
  useEffect(() => {
    perfMonitor.mark("lettera:deferred-services-ready");
    perfMonitor.measure("lettera:deferred-services-mount", "lettera:app-mount-start", "lettera:deferred-services-ready");
  }, []);

  // Guard against closing with unsaved changes
  useCloseGuard();

  // Restore previous session on launch; keep session.json updated while working
  useSession(configLoaded);

  // Detect files changed outside Lettera (cloud sync, git, other editors)
  useExternalChanges();

  // A first view marks the moment the user can type. An image tab or Card
  // Mode does not: the rest starts anyway a little after the configuration.
  useEffect(() => {
    if (!configLoaded) return;
    const id = setTimeout(markWriteReady, 1500);
    return () => clearTimeout(id);
  }, [configLoaded]);

  return (
    <AfterWriteReady>
      <LateServices configLoaded={configLoaded} />
    </AfterWriteReady>
  );
}

/** What is not needed to write the first word: it starts once the user can type. */
function LateServices({ configLoaded }: { configLoaded: boolean }) {
  // Initialize audio experience
  useAudio();

  // Periodic backup to user-configured folder
  useBackup();

  // Vault documents arriving from other devices, and the pause states
  useVaultSync();

  // Silent update check on launch; result surfaced via UpdateBanner
  useUpdateCheck();

  // Sync config to/from cloud folder (depends on configLoaded state to re-trigger after local load)
  useSync(configLoaded);

  // Wire up P2P sync: backend event listeners, status polling, and resuming a
  // previously joined space.
  useEffect(() => {
    if (!configLoaded) return;

    let cleanup: (() => void) | undefined;
    let cancelled = false;

    void useSyncStore
      .getState()
      .initSync()
      .then((teardown) => {
        if (cancelled) {
          teardown();
        } else {
          cleanup = teardown;
        }
      })
      .catch((err) => console.error("Failed to initialize sync:", err));

    return () => {
      cancelled = true;
      if (cleanup) cleanup();
    };
  }, [configLoaded]);

  // The settings window is created when it is about to be opened (see
  // prewarmSettingsWindow) and released some time after it is closed.
  useEffect(() => {
    if (!configLoaded || !isTauriDesktop()) return;
    return watchSettingsWindowRelease();
  }, [configLoaded]);

  return null;
}
