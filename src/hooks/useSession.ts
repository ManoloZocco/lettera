import { useEffect, useRef } from "react";
import { useAppStore } from "@/stores/app-store";
import { getConfigDir, loadJsonFile, fileExists, readDirectory } from "@/lib/tauri";
import { joinPath } from "@/lib/path-utils";
import { draftsOf, keepDrafts, reopenDrafts } from "@/lib/drafts";
import {
  SESSION_FILE,
  isValidSession,
  sessionHasContent,
  persistSessionIfChanged,
} from "@/lib/session";

/** How often the documents without a file are put aside: what a crash can take away. */
const DRAFTS_INTERVAL_MS = 3000;

/**
 * Restores the previous session (open tabs, split layout, workspace folder,
 * sidebar) on launch, then keeps session.json up to date as the user works.
 *
 * Restore is skipped when:
 * - the user disabled it (settings.restoreSession);
 * - tabs are already open (e.g. a file arrived via macOS "Open with");
 * - there is no previous session worth restoring.
 */
export function useSession(configLoaded: boolean) {
  const restoreAttemptedRef = useRef(false);
  const readyToPersistRef = useRef(false);

  // ── Restore on startup ─────────────────────────────────
  useEffect(() => {
    if (!configLoaded || restoreAttemptedRef.current) return;
    restoreAttemptedRef.current = true;

    async function restore() {
      const store = useAppStore.getState();
      try {
        if (!store.settings.restoreSession) return;
        if (store.panes.some((p) => p.tabs.length > 0)) return;

        const dir = await getConfigDir();
        const raw = await loadJsonFile<unknown>(joinPath(dir, SESSION_FILE));
        if (!isValidSession(raw) || !sessionHasContent(raw)) return;
        const session = raw;

        useAppStore.getState().setSessionRestoring(true);

        // Workspace folder (and Binder project, when the folder is one).
        if (session.currentFolder) {
          try {
            const tree = await readDirectory(session.currentFolder);
            useAppStore.setState({ currentFolder: session.currentFolder });
            useAppStore.getState().setFileTree(tree);
            try {
              const { findProjectRoot } = await import("@/lib/binder");
              const project = await findProjectRoot(session.currentFolder);
              if (project) {
                await useAppStore.getState().openProject(project.dir, project.manifest);
              }
            } catch {
              // Not a project — that's fine.
            }
          } catch {
            // Folder was moved or deleted — restore the tabs anyway.
          }
        }

        // Split layout first, so pane 1 tabs land in a visible pane.
        if (session.splitMode !== "none") {
          useAppStore.setState({
            splitMode: session.splitMode,
            splitRatio: Math.max(0.2, Math.min(0.8, session.splitRatio ?? 0.5)),
          });
        }

        for (const paneIndex of [0, 1] as const) {
          if (paneIndex === 1 && session.splitMode === "none") break;
          const pane = session.panes[paneIndex];
          for (const path of pane.paths) {
            const exists = await fileExists(path).catch(() => false);
            if (!exists) continue;
            await useAppStore.getState().openFileInPane(path, paneIndex);
          }
          if (pane.activePath) {
            const st = useAppStore.getState();
            const tab = st.panes[paneIndex].tabs.find((t) => t.path === pane.activePath);
            if (tab) st.switchTabInPane(tab.id, paneIndex);
          }
        }

        // If every pane-1 file disappeared, don't leave an empty split open.
        const afterOpen = useAppStore.getState();
        if (afterOpen.splitMode !== "none" && afterOpen.panes[1].tabs.length === 0) {
          afterOpen.closeSplit();
        }

        const st = useAppStore.getState();
        const targetPane: 0 | 1 =
          session.activePaneIndex === 1 && st.splitMode !== "none" ? 1 : 0;
        st.setActivePaneIndex(targetPane);
        st.setSidebarOpen(session.sidebarOpen && st.currentFolder !== null);
      } catch (err) {
        console.error("Session restore failed:", err);
      } finally {
        useAppStore.getState().setSessionRestoring(false);
        // Whatever the settings say about the session: they are nowhere else.
        await reopenDrafts().catch((err: unknown) => console.error("The unsaved documents were not opened again:", err));
        readyToPersistRef.current = true;
      }
    }

    void restore();
  }, [configLoaded]);

  // ── Persist on change (debounced) ──────────────────────
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const persist = () => {
      if (!readyToPersistRef.current) return;
      clearTimeout(timer);
      timer = setTimeout(() => {
        persistSessionIfChanged(useAppStore.getState()).catch((err) =>
          console.error("Failed to persist session:", err),
        );
      }, 1000);
    };

    // Not at every change: a code view does not tell the store of each one.
    const drafts = setInterval(() => {
      if (readyToPersistRef.current) void keepDrafts(draftsOf(useAppStore.getState().panes));
    }, DRAFTS_INTERVAL_MS);

    const unsubs = [
      useAppStore.subscribe((s) => s.panes, persist),
      useAppStore.subscribe((s) => s.splitMode, persist),
      useAppStore.subscribe((s) => s.splitRatio, persist),
      useAppStore.subscribe((s) => s.activePaneIndex, persist),
      useAppStore.subscribe((s) => s.currentFolder, persist),
      useAppStore.subscribe((s) => s.sidebarOpen, persist),
    ];
    return () => {
      clearTimeout(timer);
      clearInterval(drafts);
      unsubs.forEach((u) => u());
    };
  }, []);
}
