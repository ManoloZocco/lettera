import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCodeView, type CodeViewHandle } from "@/lib/code-view-registry";
import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/stores/app-store";
import { saveDocumentAs, saveOrSaveAs, writeClipboardText } from "@/lib/tauri";
import { openSettingsWindow } from "@/lib/settings-window";
import { duplicateSelection, pastePlainText, runFormatAction } from "@/lib/format-actions";
import { checkForUpdates } from "@/lib/updater";
import { buildCrashReport, formatCrashReportForClipboard } from "@/lib/crash-reporter";
import { printCurrentDocument } from "@/lib/print";
import { canToggleMarkdownPreview, toggleMarkdownPreview } from "@/lib/markdown-preview";

// Guard against macOS native menu key-repeat: accelerators re-fire every ~50ms
// while the key is held, just like JS keydown. Block zoom calls < 200ms apart.
let _lastZoomMs = 0;

interface MenuCommandPayload {
  id: string;
}

interface MenuEnabledUpdate {
  id: string;
  enabled: boolean;
}

interface MenuAvailabilityState {
  hasOpenTabs: boolean;
  hasEditor: boolean;
  hasProject: boolean;
  hasSidebarSurface: boolean;
  hasWorkspace: boolean;
  isCardMode: boolean;
  isImageTab: boolean;
  isCodeTab: boolean;
  isSplit: boolean;
  canSave: boolean;
  canSaveAs: boolean;
  canTextEdit: boolean;
  /** Undo/redo, find/replace and go-to-line: available in the rich-text editor and the code view. */
  canCodeEdit: boolean;
  canToggleCardMode: boolean;
  canUseWritingModes: boolean;
  /** The active tab can enter the Markdown preview, or is part of an active preview pair. */
  canToggleMarkdownPreview: boolean;
}

const MENU_IDS_BY_CAPABILITY = {
  hasSidebarSurface: [
    "view.toggleSidebar",
    "tools.statistics",
  ],
  hasOpenTabs: [
    "file.close-tab",
    "view.toggleSplit",
  ],
  hasWorkspace: [
    "tools.workspaceSearch",
  ],
  hasProject: [
    "file.compile",
  ],
  isSplit: [
    "view.splitOrientation",
    "view.swapPanes",
  ],
  canToggleMarkdownPreview: [
    "view.markdownPreview",
  ],
  canSave: [
    "file.save",
  ],
  canSaveAs: [
    "file.save-as",
  ],
  canCodeEdit: [
    "edit.undo",
    "edit.redo",
    "edit.find",
    "edit.replace",
    "edit.gotoLine",
  ],
  canTextEdit: [
    "file.export",
    "file.print",
    "edit.duplicateSelection",
    "edit.pastePlainText",
    "edit.thesaurus",
    "format.bold",
    "format.italic",
    "format.underline",
    "format.strikethrough",
    "format.code",
    "format.highlight",
    "format.paragraph",
    "format.h1",
    "format.h2",
    "format.h3",
    "format.bulletList",
    "format.orderedList",
    "format.blockquote",
    "format.codeBlock",
    "format.alignLeft",
    "format.alignCenter",
    "format.alignRight",
    "format.alignJustify",
    "insert.table",
    "insert.horizontalRule",
    "insert.callout",
    "insert.footnote",
    "insert.mathInline",
    "insert.mathBlock",
    "insert.mermaidDiagram",
  ],
  canToggleCardMode: [
    "view.cardMode",
  ],
  canUseWritingModes: [
    "view.typewriter",
    "view.focus",
    "view.distractionFree",
    "view.dialogueFocus",
    "view.zoomIn",
    "view.zoomOut",
    "view.zoomReset",
  ],
} as const;

type MenuCapability = keyof typeof MENU_IDS_BY_CAPABILITY;

let lastMenuAvailabilitySignature: string | null = null;

/** The code view of the active pane, when the active tab is a code tab. */
function activeCodeView(): CodeViewHandle | null {
  const state = useAppStore.getState();
  const pane = state.panes[state.activePaneIndex];
  const tab = pane.tabs.find((t) => t.id === pane.activeTabId);
  if (tab?.kind !== "code") return null;
  const view = getCodeView(state.activePaneIndex);
  return view?.tabId === tab.id ? view.handle : null;
}

export function computeMenuAvailability(): MenuAvailabilityState {
  const state = useAppStore.getState();
  const activeTab = state.tabs.find((tab) => tab.id === state.activeTabId) ?? null;
  const hasOpenTabs = state.tabs.length > 0;
  const hasWorkspace = Boolean(state.currentFolder);
  const hasSidebarSurface = hasWorkspace || hasOpenTabs;
  const isCardMode = Boolean(activeTab?.isCardMode);
  const isImageTab = Boolean(activeTab?.content?.startsWith("__IMAGE__"));
  const isCodeTab = activeTab?.kind === "code";
  const hasEditor = Boolean(state.editor);
  const canTextEdit = hasEditor && !isCardMode && !isImageTab && !isCodeTab;
  // An untitled document can be saved too: Save asks where to put it (saveOrSaveAs).
  const canSave = (canTextEdit || isCodeTab) && state.isUnsaved && Boolean(state.currentFile);
  const canSaveAs = canTextEdit || isCodeTab;

  return {
    hasOpenTabs,
    hasEditor,
    hasProject: Boolean(state.activeProjectDir),
    hasSidebarSurface,
    hasWorkspace,
    isCardMode,
    isImageTab,
    isCodeTab,
    isSplit: state.splitMode !== "none",
    canSave,
    canSaveAs,
    canTextEdit,
    canCodeEdit: canTextEdit || isCodeTab,
    canToggleCardMode: Boolean(activeTab) && !isImageTab && !isCodeTab,
    canUseWritingModes: hasOpenTabs && !isCardMode && !isImageTab && !isCodeTab,
    canToggleMarkdownPreview: canToggleMarkdownPreview(state),
  };
}

function buildMenuEnabledUpdates(availability: MenuAvailabilityState): MenuEnabledUpdate[] {
  return (Object.entries(MENU_IDS_BY_CAPABILITY) as Array<[MenuCapability, readonly string[]]>)
    .flatMap(([capability, ids]) =>
      ids.map((id) => ({
        id,
        enabled: availability[capability],
      })),
    );
}

async function syncNativeMenuAvailability(): Promise<void> {
  const availability = computeMenuAvailability();
  const updates = buildMenuEnabledUpdates(availability);
  const signature = JSON.stringify(updates);
  if (signature === lastMenuAvailabilitySignature) return;
  lastMenuAvailabilitySignature = signature;
  await invoke("update_menu_enabled", { updates });
}

function initMenuAvailabilitySync(): () => void {
  const unsubscribe = useAppStore.subscribe(
    (state) => ({
      tabs: state.tabs,
      activeTabId: state.activeTabId,
      editor: state.editor,
      splitMode: state.splitMode,
      activeProjectDir: state.activeProjectDir,
      currentFolder: state.currentFolder,
      isUnsaved: state.isUnsaved,
      currentFile: state.currentFile,
      panes: state.panes,
      activePaneIndex: state.activePaneIndex,
    }),
    () => {
      void syncNativeMenuAvailability().catch((err) => {
        console.error("[menu-bridge] menu availability sync failed:", err);
      });
    },
    { fireImmediately: true },
  );

  return () => {
    unsubscribe();
    lastMenuAvailabilitySignature = null;
  };
}

/**
 * Registers a listener for `menu://command` events emitted by the native
 * Tauri menu bar and dispatches them to existing app-store actions.
 *
 * Call once from the main window (label === "main"). Returns an `unlisten`
 * function that must be invoked on teardown.
 */
export async function initMenuBridge(): Promise<UnlistenFn> {
  const stopSync = initMenuAvailabilitySync();
  const unlisten = await listen<MenuCommandPayload>("menu://command", async (evt) => {
    const id = evt.payload?.id;
    if (!id) return;

    try {
      await dispatchMenuCommand(id);
    } catch (err) {
      console.error(`[menu-bridge] ${id} failed:`, err);
    }
  });

  return () => {
    stopSync();
    unlisten();
  };
}

export async function dispatchMenuCommand(id: string): Promise<void> {
  const store = useAppStore.getState();

  switch (id) {
    // ── App / Window / Help ───────────────────────────────
    case "app.quit":
      // useCloseGuard listens to it: it asks about what is not saved.
      return;

    case "window.settings":
      await openSettingsWindow();
      return;

    case "window.shortcuts":
      store.setShortcutsOpen(true);
      return;

    case "help.whatsNew":
      store.setWhatsNewOpen(true);
      return;

    case "help.checkForUpdates": {
      const version = await checkForUpdates({ channel: store.settings.updateChannel });
      if (version) store.setPendingUpdate({ version });
      return;
    }

    case "help.about":
      await openSettingsWindow("about");
      return;

    // ── File ────────────────────────────────────────────────
    case "file.new":
      store.newFile();
      return;

    case "file.open":
    case "file.import": {
      const [{ handleOpenOrImportFlow }, i18nMod] = await Promise.all([
        import("@/lib/import"),
        import("i18next"),
      ]);
      await handleOpenOrImportFlow(i18nMod.default.t.bind(i18nMod.default));
      return;
    }

    case "file.open-folder": {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ directory: true });
      if (!selected) return;
      const path = selected as string;
      const { readDirectory } = await import("@/lib/tauri");
      useAppStore.getState().setCurrentFolder(path);
      const tree = await readDirectory(path);
      useAppStore.getState().setFileTree(tree);
      try {
        const { loadProjectManifest } = await import("@/lib/binder");
        const manifest = await loadProjectManifest(path);
        if (manifest) {
          await useAppStore.getState().openProject(path, manifest);
        }
      } catch {
        // Not a project — fine.
      }
      return;
    }

    case "file.save":
      await saveOrSaveAs();
      return;

    case "file.save-as":
      await saveDocumentAs();
      return;

    case "file.close-tab": {
      const { activeTabId, safeCloseTab } = useAppStore.getState();
      if (activeTabId) await safeCloseTab(activeTabId);
      return;
    }

    case "file.export": {
      // The palette matches translated labels, so the query must be translated
      // too: a hard-coded "export" finds nothing in "Esporta come…".
      const { default: i18n } = await import("i18next");
      store.setCommandPaletteInitialQuery(i18n.t("command.category.export"));
      store.setCommandPaletteVisible(true);
      return;
    }

    case "file.print":
      if (store.editor) await printCurrentDocument(store.editor);
      return;

    case "file.compile":
      if (store.activeProjectDir) {
        store.setCompileDialogOpen(true);
      }
      return;

    // ── Edit ────────────────────────────────────────────────
    case "edit.find":
      store.requestFind(false);
      return;
    case "edit.replace":
      store.requestFind(true);
      return;
    case "edit.gotoLine":
      store.requestGoToLine();
      return;
    case "edit.thesaurus":
      store.requestThesaurus();
      return;
    case "edit.undo": {
      const codeView = activeCodeView();
      if (codeView) return codeView.undo();
      const editor = store.editor;
      if (!editor) return;
      editor.chain().focus().undo().run();
      return;
    }
    case "edit.redo": {
      const codeView = activeCodeView();
      if (codeView) return codeView.redo();
      const editor = store.editor;
      if (!editor) return;
      editor.chain().focus().redo().run();
      return;
    }
    case "edit.duplicateSelection": {
      const editor = store.editor;
      if (!editor) return;
      duplicateSelection(editor);
      return;
    }
    case "edit.pastePlainText": {
      const editor = store.editor;
      if (!editor) return;
      await pastePlainText(editor);
      return;
    }

    // ── View ────────────────────────────────────────────────
    case "view.commandPalette":
      store.setCommandPaletteInitialQuery("");
      store.setCommandPaletteVisible(true);
      return;
    case "view.toggleSidebar":
      store.toggleSidebar();
      return;
    case "view.toggleSplit":
      store.toggleSplit();
      return;
    case "view.splitOrientation":
      store.toggleSplitOrientation();
      return;
    case "view.swapPanes":
      store.swapPanes();
      return;
    case "view.markdownPreview":
      void toggleMarkdownPreview();
      return;
    case "view.typewriter":
      store.toggleTypewriterMode();
      return;
    case "view.focus":
      store.toggleFocusMode();
      return;
    case "view.distractionFree":
      store.toggleDistractionFree();
      return;
    case "view.dialogueFocus":
      store.toggleDialogueFocus();
      return;
    case "view.cardMode":
      store.toggleCardMode();
      return;

    case "view.zoomIn": {
      const now = Date.now();
      if (now - _lastZoomMs < 200) return;
      _lastZoomMs = now;
      const current = useAppStore.getState().settings.editorZoom;
      useAppStore.getState().setEditorZoom(current + 0.1);
      return;
    }
    case "view.zoomOut": {
      const now = Date.now();
      if (now - _lastZoomMs < 200) return;
      _lastZoomMs = now;
      const current = useAppStore.getState().settings.editorZoom;
      useAppStore.getState().setEditorZoom(current - 0.1);
      return;
    }
    case "view.zoomReset":
      store.resetEditorZoom();
      return;

    // ── Format ──────────────────────────────────────────────
    case "format.bold":
    case "format.italic":
    case "format.underline":
    case "format.strikethrough":
    case "format.code":
    case "format.highlight":
    case "format.paragraph":
    case "format.h1":
    case "format.h2":
    case "format.h3":
    case "format.bulletList":
    case "format.orderedList":
    case "format.blockquote":
    case "format.codeBlock":
    case "format.alignLeft":
    case "format.alignCenter":
    case "format.alignRight":
    case "format.alignJustify":
      if (store.editor) runFormatAction(store.editor, id);
      return;

    // ── Insert ─────────────────────────────────────────────
    case "insert.table": {
      const editor = store.editor;
      if (!editor) return;
      editor.chain().focus().insertTable({ rows: 2, cols: 2, withHeaderRow: true }).run();
      requestAnimationFrame(() => {
        const tables = editor.view.dom.querySelectorAll("div.tableWrapper table, table.lettera-table");
        const last = tables[tables.length - 1] as HTMLTableElement | undefined;
        const firstCell = last?.querySelector("td,th") as HTMLElement | null;
        if (!firstCell) return;
        const r = firstCell.getBoundingClientRect();
        const pos = editor.view.posAtCoords({ left: r.left + 8, top: r.top + r.height / 2 })?.pos;
        if (pos) editor.chain().focus().setTextSelection(pos).run();
      });
      return;
    }
    case "insert.horizontalRule": {
      const editor = store.editor;
      if (!editor) return;
      editor.chain().focus().setHorizontalRule().run();
      return;
    }
    case "insert.callout": {
      const editor = store.editor;
      if (!editor) return;
      editor.chain().focus().toggleCallout({ type: "info" }).run();
      return;
    }
    case "insert.footnote": {
      const editor = store.editor;
      if (!editor) return;
      editor.commands.addFootnote();
      return;
    }
    case "insert.mathInline": {
      const editor = store.editor;
      if (!editor) return;
      editor.commands.setMathInline();
      return;
    }
    case "insert.mathBlock": {
      const editor = store.editor;
      if (!editor) return;
      editor.commands.setMathBlock();
      return;
    }
    case "insert.mermaidDiagram": {
      const editor = store.editor;
      if (!editor) return;
      editor.commands.setMermaidDiagram();
      return;
    }

    // ── Tools ──────────────────────────────────────────────
    case "tools.workspaceSearch":
      store.setSidebarOpen(true);
      store.setSidebarActiveTab("search");
      return;
    case "tools.statistics":
      store.setSidebarOpen(true);
      store.setSidebarActiveTab("stats");
      return;
    case "tools.snippets":
      await openSettingsWindow("snippets");
      return;
    case "tools.showWelcome":
      store.setWelcomeSeen(false);
      return;
    case "tools.copyCrashReport": {
      const report = await buildCrashReport();
      const text = formatCrashReportForClipboard(report);
      await writeClipboardText(text);
      return;
    }

    default:
      console.warn(`[menu-bridge] unhandled menu command: ${id}`);
  }
}
