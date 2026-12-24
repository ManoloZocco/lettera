import { useEditor, EditorContent } from "@tiptap/react";
import type { Editor } from "@tiptap/react";
import { CellSelection, selectedRect } from "@tiptap/pm/tables";
import { EditorState, Selection, type Transaction } from "@tiptap/pm/state";
import { DOMParser, Node as ProseMirrorNode } from "@tiptap/pm/model";
import "katex/dist/katex.min.css";
import { createDocumentExtensions } from "./document-extensions";
import { useEditorSurfaceStyle } from "./useEditorSurfaceStyle";
import { setDialogueFocusEnabled } from "./extensions/DialogueFocus";
import { useAppStore, sharesFileWith } from "@/stores/app-store";
import { useCursorStore } from "@/stores/cursor-store";
import { resolveEditorFontCss } from "@/lib/themes";
import { useEffect, useCallback, useState, useRef, lazy, Suspense } from "react";
import { useTranslation } from "react-i18next";
import { useAutoSave } from "@/hooks/useAutoSave";
import { findTab } from "@/lib/tab-text";
import { holdsActiveTab, setShownTabId, shownTabId } from "@/lib/shown-tab";
import { useAutoLanguageDetect } from "@/hooks/useAutoLanguageDetect";
import { useKeybindings } from "@/hooks/useKeybindings";
import type { ActionId } from "@/lib/keybindings";
import { isTauriDesktop, saveOrSaveAs } from "@/lib/tauri";
import { duplicateSelection, pastePlainText, runFormatAction } from "@/lib/format-actions";
import { toggleMarkdownPreview } from "@/lib/markdown-preview";
import { isBlankHtml } from "@/lib/html-content";
import { cursorLineCol } from "@/lib/doc-stats";
import { registerContentFlusher } from "@/lib/editor-content-flush";
import { BubbleToolbar } from "./BubbleToolbar";
import { BlockHandle } from "./BlockHandle";
import { TableHandles } from "./TableHandles";
import { FindReplace } from "./FindReplace";
const CommandPalette = lazy(() =>
  import("./CommandPalette").then((m) => ({ default: m.CommandPalette }))
);
// Loaded the first time the thesaurus opens, like its data on the Rust side.
const ThesaurusPopover = lazy(() =>
  import("./ThesaurusPopover").then((m) => ({ default: m.ThesaurusPopover }))
);
import type { ThesaurusChoice } from "./ThesaurusPopover";
import {
  getThesaurusTarget,
  replaceTarget,
  thesaurusLanguageFor,
  type ThesaurusLanguage,
  type ThesaurusTarget,
} from "@/lib/thesaurus";
import { toast } from "sonner";
import { DistractionFreeControls } from "./DistractionFreeControls";
import { TableSelectionLayer } from "./table/TableSelectionLayer";
import { useTableSelectionController } from "./table/useTableSelectionController";
import { perfMonitor } from "@/lib/debug/perf-monitor";
import { markWriteReadyAfterPaint } from "@/lib/write-ready";
import { deliverEarlyKeys, mayTakeCaret, proseMirrorKeySink } from "@/lib/early-keys";
import { documentHtml } from "@/lib/document-html";

/** Pause in typing after which the editor's HTML is written into the store. */
const CONTENT_SETTLE_MS = 300;
/** Longest the store may lag behind the editor during uninterrupted typing. */
const CONTENT_MAX_WAIT_MS = 2000;

interface TipTapEditorProps {
  content?: string;
  onUpdate?: (content: string) => void;
  paneIndex?: 0 | 1;
}

function isEditorViewReady(editor: Editor | null | undefined): boolean {
  try {
    return !!(editor && !editor.isDestroyed && editor.view && editor.view.dom);
  } catch {
    return false;
  }
}

/**
 * The tab-switch cache/restore paths replace the document via
 * `editor.view.updateState(...)`, a raw ProseMirror API that bypasses
 * TipTap's `dispatchTransaction` — so no `"update"` event fires and anything
 * listening for it (document outline, word-frequency stats, heading DOM-id
 * sync) goes stale after a tab switch. Emit the event manually so those
 * listeners see the swap the same way they see a real edit.
 */
function notifyEditorContentSwapped(editor: Editor) {
  const transaction = editor.state.tr;
  editor.view.dispatch(transaction);
  editor.emit("update", { editor, transaction, appendedTransactions: [] });
}

export function TipTapEditor({ content = "", onUpdate, paneIndex }: TipTapEditorProps) {
  const { t, i18n } = useTranslation();
  const setEditorForPane = useAppStore((s) => s.setEditorForPane);
  const typewriterMode = useAppStore((s) => s.typewriterMode);
  const typewriterPosition = useAppStore((s) => s.settings.typewriterPosition);
  const typewriterScrollOnClick = useAppStore((s) => s.settings.typewriterScrollOnClick);
  const spellcheck = useAppStore((s) => s.settings.spellcheck);
  const spellcheckLanguage = useAppStore((s) => s.settings.spellcheckLanguage);
  const focusMode = useAppStore((s) => s.focusMode);
  const focusModeScope = useAppStore((s) => s.settings.focusModeScope);
  const setActiveHeadingId = useAppStore((s) => s.setActiveHeadingId);
  const fontFamily = useAppStore((s) => s.settings.fontFamily);
  const distractionFree = useAppStore((s) => s.distractionFree);
  const dfFontSize = useAppStore((s) => s.settings.distractionFreeFontSize);
  const dfWidth = useAppStore((s) => s.settings.distractionFreeWidth);
  const setDfFontSize = useAppStore((s) => s.setDistractionFreeFontSize);
  const setDfWidth = useAppStore((s) => s.setDistractionFreeWidth);
  const [findVisible, setFindVisible] = useState(false);
  const [thesaurus, setThesaurus] = useState<{ target: ThesaurusTarget; language: ThesaurusLanguage | null } | null>(null);
  // Read out after a replacement: the popover is gone by then.
  const [thesaurusAnnouncement, setThesaurusAnnouncement] = useState("");
  const thesaurusRequest = useAppStore((s) => s.thesaurusRequest);
  const [findShowReplace, setFindShowReplace] = useState(false);
  // Slash-triggered palette is scoped to this editor instance. The global
  // Mod+K dialog palette lives in App.tsx and is driven by the store.
  const [slashPaletteVisible, setSlashPaletteVisible] = useState(false);
  const [slashAnchor, setSlashAnchor] = useState<{ top: number; left: number } | null>(null);
  const findRequest = useAppStore((s) => s.findRequest);
  const goToLineRequest = useAppStore((s) => s.goToLineRequest);
  const scrollRef = useRef<HTMLDivElement>(null);

  // Local cache for tab states (ProseMirror state, scroll, and content)
  const tabCacheRef = useRef<Record<string, { state: EditorState; scrollTop: number; content: string }>>({});
  const lastSavedContentRef = useRef<string>(content);
  const isSwitchingRef = useRef<boolean>(false);
  const editorRef = useRef<ReturnType<typeof useEditor> | null>(null);
  const syncTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  // ── Deferred HTML sync ──────────
  // Serializing the whole document is the most expensive thing an edit sets
  // off, so the store gets the HTML once typing pauses (and at least every
  // CONTENT_MAX_WAIT_MS during a long burst), not on every keystroke. Only the
  // "unsaved" flag is set at once. Saves read the live editor, so they never
  // see the lag; actions that copy or move tabs flush first (editor-content-flush).
  const editorInstanceRef = useRef<Editor | null>(null);
  const pendingTabIdRef = useRef<string | null>(null);
  const pendingSinceRef = useRef(0);
  const pendingTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const flushPendingContent = useCallback(() => {
    if (pendingTimerRef.current) {
      clearTimeout(pendingTimerRef.current);
      pendingTimerRef.current = null;
    }
    const tabId = pendingTabIdRef.current;
    const ed = editorInstanceRef.current;
    pendingTabIdRef.current = null;
    if (!tabId || !ed || ed.isDestroyed) return;

    const html = documentHtml(ed.state.doc);
    lastSavedContentRef.current = html;
    if (paneIndex !== undefined) {
      useAppStore.getState().updateTabContent(tabId, html);
    } else {
      useAppStore.getState().setFileContent(html);
    }
  }, [paneIndex]);

  // Two-phase rendering: HTML preview shown while DOMParser runs async
  const [htmlPreview, setHtmlPreview] = useState<string | null>(null);
  const parseGenRef = useRef(0);

  // Monitor active tab ID and all open tab IDs for this pane
  const activeTabId = useAppStore((s) => {
    if (paneIndex !== undefined) {
      return s.panes[paneIndex].activeTabId;
    }
    return s.activeTabId;
  });
  // Only the ids, joined: the tab objects are replaced on every keystroke (the
  // active one carries the content), and subscribing to the array would
  // re-render the whole editor each time just to garbage-collect the cache.
  const openTabIds = useAppStore((s) => {
    const tabs = paneIndex !== undefined ? s.panes[paneIndex].tabs : s.tabs;
    return tabs.map((t) => t.id).join("\n");
  });

  const [viewReady, setViewReady] = useState(false);

  const { style: editorStyles, className: editorClassName } = useEditorSurfaceStyle();

  // DF local sizing remains available, but global Cmd+=/- is reserved for editor zoom.
  useEffect(() => {
    if (!distractionFree) return;
    const handler = (e: KeyboardEvent) => {
      const meta = e.metaKey || e.ctrlKey;
      if (!meta) return;
      if (e.repeat) return;

      if (e.altKey && e.shiftKey && (e.key === "=" || e.key === "+")) {
        e.preventDefault();
        const next = Math.min(1200, dfWidth + 40);
        setDfWidth(next);
        import("sonner").then(({ toast }) => toast(`${next}px`, { duration: 1500 }));
      } else if (e.altKey && e.shiftKey && e.key === "-") {
        e.preventDefault();
        const next = Math.max(500, dfWidth - 40);
        setDfWidth(next);
        import("sonner").then(({ toast }) => toast(`${next}px`, { duration: 1500 }));
      } else if (e.altKey && !e.shiftKey && (e.key === "=" || e.key === "+")) {
        e.preventDefault();
        const next = Math.min(36, dfFontSize + 2);
        setDfFontSize(next);
        import("sonner").then(({ toast }) => toast(`${next}px`, { duration: 1500 }));
      } else if (e.altKey && !e.shiftKey && e.key === "-") {
        e.preventDefault();
        const next = Math.max(14, dfFontSize - 2);
        setDfFontSize(next);
        import("sonner").then(({ toast }) => toast(`${next}px`, { duration: 1500 }));
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [distractionFree, dfFontSize, dfWidth, setDfFontSize, setDfWidth]);

  // A tab may come with its document already parsed (an import): made from it,
  // the editor keeps what HTML would lose, like two spaces in a row.
  const [initialContent] = useState(() => {
    const s = useAppStore.getState();
    const { tabs, activeTabId } = paneIndex !== undefined ? s.panes[paneIndex] : s;
    const parsedDoc = tabs.find((tab) => tab.id === activeTabId)?.parsedDoc;
    return parsedDoc?.html === content ? parsedDoc.json : content;
  });

  const editor = useEditor({
    extensions: createDocumentExtensions({ placeholder: t("editor.placeholder"), exitHints: { callout: t("editor.calloutExitHint"), blockquote: t("editor.blockquoteExitHint") } }),
    content: initialContent,
    autofocus: "start",
    editorProps: {
      handleClick: (view, _pos, _event) => {
        if (view.state.doc.textContent.trim() === "" && view.state.doc.childCount <= 1) {
          const tr = view.state.tr.setSelection(Selection.atStart(view.state.doc));
          view.dispatch(tr);
          view.focus();
          return true;
        }
        return false;
      },
      handleKeyDown: (view, event) => {
        const ed = editorRef.current;
        if (event.key === "Backspace" && (event.metaKey || event.ctrlKey) && ed?.isActive("table")) {
          const chain = ed.chain().focus();
          if (event.altKey && event.shiftKey && ed.can().deleteTable()) {
            chain.deleteTable().run();
            event.preventDefault();
            return true;
          }
          if (event.shiftKey && ed.can().deleteRow()) {
            chain.deleteRow().run();
            event.preventDefault();
            return true;
          }
          if (event.altKey && ed.can().deleteColumn()) {
            chain.deleteColumn().run();
            event.preventDefault();
            return true;
          }
        }

        if (event.key !== "/" || event.metaKey || event.ctrlKey || event.altKey) {
          return false;
        }
        const { selection } = view.state;
        if (!selection.empty) return false;
        const parent = selection.$from.parent;
        const isEmptyParagraph = parent.type.name === "paragraph" && parent.content.size === 0;
        if (!isEmptyParagraph) return false;

        const coords = view.coordsAtPos(selection.$from.pos);
        setSlashAnchor({ top: coords.bottom + 8, left: coords.left });
        setSlashPaletteVisible(true);
        event.preventDefault();
        return true;
      },
      attributes: {
        class:
          "prose prose-lg max-w-none focus:outline-hidden min-h-[calc(100vh-8rem)]",
        spellcheck: spellcheck ? "true" : "false",
      },
    },
    onUpdate: ({ editor: e }) => {
      if (onUpdate) onUpdate(e.getHTML());
      // A tab swap re-emits "update" (notifyEditorContentSwapped): nothing was typed.
      if (isSwitchingRef.current) return;

      const s = useAppStore.getState();
      const tab = paneIndex !== undefined
        ? s.panes[paneIndex].tabs.find((t) => t.id === s.panes[paneIndex].activeTabId)
        : s.tabs.find((t) => t.id === s.activeTabId);
      if (!tab) return;
      // The new tab is still being parsed and the view holds the one being
      // left: this text must not be written into the new tab. Null is the time
      // before the first tab effect, when the view holds the tab it was made for.
      if (!holdsActiveTab(e, tab.id)) return;

      if (!tab.isUnsaved) {
        if (paneIndex !== undefined) {
          s.updateActiveTabInPane(paneIndex, { isUnsaved: true }, { syncMatchingPath: true });
        } else {
          s.setUnsaved(true);
        }
      }

      if (pendingTabIdRef.current !== tab.id) {
        flushPendingContent();
        pendingTabIdRef.current = tab.id;
        pendingSinceRef.current = Date.now();
      }

      // The same file open in the other pane mirrors every keystroke, as before.
      const twinOpen = paneIndex !== undefined &&
        s.panes[paneIndex === 0 ? 1 : 0].tabs.some((t) => sharesFileWith(t, tab));
      if (twinOpen || Date.now() - pendingSinceRef.current >= CONTENT_MAX_WAIT_MS) {
        flushPendingContent();
        return;
      }
      if (pendingTimerRef.current) clearTimeout(pendingTimerRef.current);
      pendingTimerRef.current = setTimeout(flushPendingContent, CONTENT_SETTLE_MS);
    },
  });

  useEffect(() => {
    editorInstanceRef.current = editor;
    if (!editor) return;
    const unregister = registerContentFlusher(flushPendingContent);
    // Leaving the window is a natural pause: hand over what's pending, so
    // backups and anything else reading the store see the latest text.
    const handleBlur = () => flushPendingContent();
    const handleVisibility = () => {
      if (document.hidden) flushPendingContent();
    };
    window.addEventListener("blur", handleBlur);
    document.addEventListener("visibilitychange", handleVisibility);
    return () => {
      flushPendingContent();
      unregister();
      window.removeEventListener("blur", handleBlur);
      document.removeEventListener("visibilitychange", handleVisibility);
    };
  }, [editor, flushPendingContent]);

  useEffect(() => {
    if (!editor) return;
    if (isEditorViewReady(editor)) {
      setViewReady(true);
      return;
    }
    const handleMount = () => setViewReady(true);
    editor.on("mount", handleMount);
    return () => {
      editor.off("mount", handleMount);
    };
  }, [editor]);

  useEffect(() => {
    if (viewReady) {
      perfMonitor.mark("lettera:editor-ready");
      perfMonitor.measure("lettera:editor-load-duration", "lettera:bootstrap-start", "lettera:editor-ready");
      
      if (import.meta.env.DEV) {
        import("@/lib/debug/debug-bridge").then((bridge) => {
          bridge.sendPerformanceReport();
        });
      }
    }
  }, [viewReady]);

  // Keep editorRef current so editorProps closures always have latest instance.
  useEffect(() => {
    editorRef.current = editor;
  }, [editor]);

  // Register editor instance in store, scoped to this pane.
  // setEditorForPane keeps the global `editor` in sync with the active pane.
  useEffect(() => {
    if (paneIndex === undefined) {
      useAppStore.getState().setEditor(editor);
      return () => useAppStore.getState().setEditor(null);
    }
    setEditorForPane(paneIndex, editor);
    return () => setEditorForPane(paneIndex, null);
  }, [editor, paneIndex, setEditorForPane]);

  // Auto-detect writing language and keep spellcheckLanguage in sync
  useAutoLanguageDetect(editor);

  // Sync dialogue focus state with TipTap extension
  const dialogueFocus = useAppStore((s) => s.dialogueFocus);
  useEffect(() => {
    if (editor) setDialogueFocusEnabled(editor, dialogueFocus);
  }, [editor, dialogueFocus]);

  // ── Split View: same-file sync between panes ──────────
  const syncLockRef = useRef(false);

  // Watch other pane for content changes to same file
  useEffect(() => {
    if (!editor || paneIndex === undefined) return;

    const otherPaneIdx = paneIndex === 0 ? 1 : 0;
    const twinContent = (state: ReturnType<typeof useAppStore.getState>) => {
      const myPane = state.panes[paneIndex];
      const myTab = myPane.tabs.find((t) => t.id === myPane.activeTabId);
      if (!myTab) return null;

      const otherPane = state.panes[otherPaneIdx];
      // Code and preview tabs of the same file are not twins: they show other text.
      const otherTab = otherPane.tabs.find((t) => sharesFileWith(t, myTab));
      return otherTab?.content ?? null;
    };

    // After applying a change, further ones are held for 50 ms so two panes
    // can't bounce the same document back and forth. A change that arrives in
    // that window used to be dropped for good, leaving this pane behind (and
    // its next edit overwriting the other pane's text): now the latest one is
    // applied as soon as the window closes.
    let missedWhileLocked = false;
    const apply = (otherContent: string | null) => {
      if (!otherContent || editor.isDestroyed) return;
      // On a tab switch this runs before the view changes tab: the text would
      // land in the tab being left. The switch itself loads the current one.
      if (useAppStore.getState().panes[paneIndex].activeTabId !== shownTabId(editor)) return;
      if (syncLockRef.current) {
        missedWhileLocked = true;
        return;
      }
      // Typing here writes the same HTML into the twin tab, which echoes back
      // through this subscription: skip it without serializing the document again.
      if (otherContent === lastSavedContentRef.current) return;
      if (otherContent === editor.getHTML()) return;

      syncLockRef.current = true;
      editor.commands.setContent(otherContent, { emitUpdate: false });
      lastSavedContentRef.current = otherContent;
      if (syncTimerRef.current) clearTimeout(syncTimerRef.current);
      syncTimerRef.current = setTimeout(() => {
        syncLockRef.current = false;
        if (missedWhileLocked) {
          missedWhileLocked = false;
          // The twin may be gone by now (split closed right after typing in
          // it); its last edit was already copied into this pane's own tab.
          const state = useAppStore.getState();
          const myPane = state.panes[paneIndex];
          const ownContent = myPane.tabs.find((t) => t.id === myPane.activeTabId)?.content ?? null;
          apply(twinContent(state) ?? ownContent);
        }
      }, 50);
    };

    const unsub = useAppStore.subscribe(twinContent, apply);

    return () => {
      unsub();
      if (syncTimerRef.current) clearTimeout(syncTimerRef.current);
    };
  }, [editor, paneIndex]);

  // Auto-save
  const onEdit = useCallback(
    (listener: () => void) => {
      if (!editor) return () => {};
      editor.on("update", listener);
      return () => void editor.off("update", listener);
    },
    [editor],
  );
  useAutoSave(paneIndex, onEdit);

  // ── Tab Switching Cache and Restore Effect ──────────
  useEffect(() => {
    if (!editor || !viewReady || !activeTabId) return;

    const prevTabId = shownTabId(editor);

    // 1. Save state of the previous tab. The view still shows it, so this is
    // the last moment its pending HTML can be written to the right tab.
    if (prevTabId && prevTabId !== activeTabId) {
      flushPendingContent();
      const scrollEl = scrollRef.current;
      const scrollTop = scrollEl ? scrollEl.scrollTop : 0;
      tabCacheRef.current[prevTabId] = {
        state: editor.state,
        scrollTop,
        content: lastSavedContentRef.current,
      };
    }

    // 2. Get new tab data
    const store = useAppStore.getState();
    const currentTab = paneIndex !== undefined
      ? store.panes[paneIndex].tabs.find((t) => t.id === activeTabId)
      : store.tabs.find((t) => t.id === activeTabId);
    const tabContent = currentTab?.content ?? "";
    // The HTML the view shows: until this first run, the text useEditor was created with.
    const shownHtml = lastSavedContentRef.current;

    const markShown = (html: string) => {
      setShownTabId(editor, activeTabId);
      lastSavedContentRef.current = html;
    };

    const stillActive = () => {
      const s = useAppStore.getState();
      return (paneIndex !== undefined ? s.panes[paneIndex] : s).activeTabId === activeTabId;
    };

    // The one place where the view changes tab: what says which tab it holds
    // changes with it, not before. A swap that comes late, when the user is
    // already on another tab, would leave that one showing this text.
    const showInView = (state: EditorState, html = tabContent, scrollTop = 0) => {
      if (!stillActive()) return;
      isSwitchingRef.current = true;
      try {
        editor.view.updateState(state);
        markShown(html);
        if (scrollRef.current) scrollRef.current.scrollTop = scrollTop;
        notifyEditorContentSwapped(editor);
      } finally {
        isSwitchingRef.current = false;
      }
    };

    // Keeps the parsed tab, so the next time it is opened 3c can skip the DOMParser.
    const cacheParsedDoc = (doc: ProseMirrorNode, html = tabContent) => {
      const s = useAppStore.getState();
      s.updateActiveTabInPane(paneIndex ?? s.activePaneIndex, {
        parsedDoc: { html, json: doc.toJSON() as Record<string, unknown> },
      });
    };

    // 3a. First run after mounting, on the text the editor was created with:
    // the view already holds it. Parsing it again (3e) would reset the cursor
    // and the undo history, and resetting a blank sheet (3d) would wipe what
    // was typed since the editor took the caret, the keys kept from before
    // it existed included: on a launch this run can come after both.
    if (prevTabId === null && tabContent === shownHtml) {
      markShown(tabContent);
      // Keys typed before this run are in the view and not in `tabContent` yet: not the same document.
      if (!isBlankHtml(tabContent) && pendingTabIdRef.current === null) cacheParsedDoc(editor.state.doc);
      return;
    }

    // 3b. Cache hit: restore full EditorState (instant, includes undo history & selection)
    const cached = tabCacheRef.current[activeTabId];
    if (cached && cached.content === tabContent) {
      setTimeout(() => showInView(cached.state, tabContent, cached.scrollTop), 0);
      return;
    }

    // 3c. JSON fast path: this same text was parsed earlier this session — Node.fromJSON is ~10x faster than DOMParser
    if (currentTab?.parsedDoc?.html === tabContent) {
      const { json } = currentTab.parsedDoc;
      setTimeout(() => {
        const doc = ProseMirrorNode.fromJSON(editor.schema, json);
        showInView(EditorState.create({ doc, plugins: editor.state.plugins }));
      }, 0);
      return;
    }

    // 3d. Nothing to parse, but the view still has to be reset: it is showing
    // the tab we just switched away from. Doing it synchronously is what
    // matters — the deferred path below leaves a window of up to 500 ms in
    // which the first characters typed into a brand-new sheet are wiped by
    // `updateState`, while skipping the swap altogether strands the previous
    // tab's DOM in an editable state that ProseMirror no longer tracks.
    if (isBlankHtml(tabContent)) {
      parseGenRef.current++;
      setHtmlPreview(null);
      showInView(EditorState.create({ schema: editor.schema, plugins: editor.state.plugins }));
      requestAnimationFrame(() => {
        if (!editor.isDestroyed) {
          editor.commands.focus("start");
        }
      });
      return;
    }

    // 3e. Full DOMParser needed (tab not parsed yet in this editor): show HTML preview immediately, parse async
    const gen = ++parseGenRef.current;
    setHtmlPreview(tabContent);

    const doParse = () => {
      // Bail if a newer parse was requested (user switched tabs again)
      if (gen !== parseGenRef.current) return;

      // Bail if this tab is no longer active
      if (!stillActive()) {
        setHtmlPreview(null);
        return;
      }

      // The other pane may have written in this file while the parse waited.
      const html = findTab(activeTabId)?.content ?? tabContent;
      const element = document.createElement("div");
      element.innerHTML = html;
      const newDoc = DOMParser.fromSchema(editor.schema).parse(element);
      showInView(EditorState.create({ doc: newDoc, plugins: editor.state.plugins }), html);

      setHtmlPreview(null);
      cacheParsedDoc(newDoc, html);
    };

    if (typeof requestIdleCallback !== "undefined") {
      requestIdleCallback(doParse, { timeout: 500 });
    } else {
      setTimeout(doParse, 0);
    }
  }, [editor, viewReady, activeTabId, paneIndex, flushPendingContent]);

  // Keys typed before this editor existed (src/lib/early-keys.ts) go in where
  // the caret lands: TipTap puts it there just before "create". From then on
  // the user can type, and what waits for that may start (write-ready): not
  // before, or the kept keys would be dropped on the way. After the tab
  // effect above, so that its first run cannot undo them.
  useEffect(() => {
    if (!viewReady || !editor) return;
    const ready = () => {
      if (editor.isDestroyed) return;
      // The caret goes in at once, not one frame later as TipTap does, so
      // that the keys typed from here on reach the editor and not the page.
      // As in the code view: not in the other pane, nor away from a field
      // the user is typing in.
      if (useAppStore.getState().activePaneIndex === (paneIndex ?? 0) && mayTakeCaret(editor.view.dom)) {
        editor.view.focus();
        deliverEarlyKeys(proseMirrorKeySink(editor.view));
      }
      markWriteReadyAfterPaint();
    };
    if (editor.isInitialized) {
      ready();
      return;
    }
    editor.once("create", ready);
    return () => {
      editor.off("create", ready);
    };
  }, [viewReady, editor, paneIndex]);

  // Garbage Collection: clean up cache entries for tabs that are no longer open
  useEffect(() => {
    const openIds = new Set(openTabIds.split("\n"));
    const cachedIds = Object.keys(tabCacheRef.current);
    cachedIds.forEach((id) => {
      if (!openIds.has(id)) {
        delete tabCacheRef.current[id];
      }
    });
  }, [openTabIds]);

  // Thesaurus: the selection or the word under the cursor, in the document's language.
  const openThesaurus = useCallback(() => {
    if (!editor) return;
    const language = thesaurusLanguageFor(useAppStore.getState().settings.spellcheckLanguage, i18n.language);
    const target = getThesaurusTarget(editor.state, language);
    if (!target) {
      toast.message(t("thesaurus.noWord"));
      return;
    }
    setThesaurusAnnouncement("");
    setThesaurus({ target, language });
  }, [editor, i18n, t]);

  const closeThesaurus = useCallback(
    (refocus: boolean) => {
      setThesaurus(null);
      if (refocus) editor?.view.focus();
    },
    [editor],
  );

  const chooseSynonym = useCallback(
    ({ item, text }: ThesaurusChoice) => {
      if (!editor || !thesaurus) return;
      const from = thesaurus.target.text;
      const replaced = replaceTarget(editor, thesaurus.target, text);
      setThesaurus(null);
      editor.view.focus();
      if (!replaced) {
        toast.message(t("thesaurus.changed"));
        return;
      }
      setThesaurusAnnouncement(
        t(item.form === "base" ? "thesaurus.replacedBase" : "thesaurus.replaced", { from, to: text }),
      );
    },
    [editor, thesaurus, t],
  );

  // Action handler for keybindings
  const handleAction = useCallback(
    (actionId: ActionId) => {
      if (!editor) return;

      switch (actionId) {
        case "file.new":
          if (!isTauriDesktop()) {
            useAppStore.getState().newFile();
          }
          break;
        case "file.save":
          void saveOrSaveAs();
          break;
        case "file.closeTab": {
          const { activeTabId } = useAppStore.getState();
          if (activeTabId) useAppStore.getState().safeCloseTab(activeTabId);
          break;
        }
        case "edit.find":
          setFindShowReplace(false);
          setFindVisible(true);
          break;
        case "edit.findReplace":
          setFindShowReplace(true);
          setFindVisible(true);
          break;
        case "edit.thesaurus":
          openThesaurus();
          break;
        case "edit.undo":
          editor.chain().focus().undo().run();
          break;
        case "edit.redo":
          editor.chain().focus().redo().run();
          break;
        case "view.commandPalette": {
          const store = useAppStore.getState();
          store.setCommandPaletteInitialQuery("");
          store.setCommandPaletteVisible(!store.commandPaletteVisible);
          break;
        }
        case "view.shortcuts":
          useAppStore.getState().setShortcutsOpen(true);
          break;
        case "view.toggleSidebar":
          useAppStore.getState().toggleSidebar();
          break;
        case "format.highlight":
          if (!findVisible) editor.chain().focus().toggleHighlight().run();
          break;
        case "edit.duplicateSelection":
          duplicateSelection(editor);
          break;
        case "edit.pastePlainText":
          pastePlainText(editor).catch((err) => {
            console.warn("Plain text paste failed:", err);
          });
          break;
        case "mode.typewriter":
          useAppStore.getState().toggleTypewriterMode();
          break;
        case "mode.focus":
          useAppStore.getState().toggleFocusMode();
          break;
        case "mode.distractionFree":
          useAppStore.getState().toggleDistractionFree();
          break;
        case "mode.dialogueFocus":
          useAppStore.getState().toggleDialogueFocus();
          break;
        case "view.splitToggle":
          useAppStore.getState().toggleSplit();
          break;
        case "view.splitOrientation":
          useAppStore.getState().toggleSplitOrientation();
          break;
        case "view.swapPanes":
          useAppStore.getState().swapPanes();
          break;
        case "view.markdownPreview":
          void toggleMarkdownPreview();
          break;
        // Their default combos are also StarterKit keymaps, which mark the
        // event handled and so never get here; what arrives is a combo the
        // user remapped.
        case "format.bold":
        case "format.italic":
        case "format.underline":
        case "format.strikethrough":
        case "format.code":
        case "format.h1":
        case "format.h2":
        case "format.h3":
          runFormatAction(editor, actionId);
          break;
        default:
          break;
      }
    },
    [editor, findVisible, openThesaurus],
  );

  const isActivePane = useCallback(
    () => paneIndex === undefined || useAppStore.getState().activePaneIndex === paneIndex,
    [paneIndex],
  );
  useKeybindings({ editor, onAction: handleAction, isActive: isActivePane });

  // Respond to find/replace requests dispatched via the store (e.g. from CommandPalette)
  useEffect(() => {
    if (!findRequest) return;
    if (paneIndex !== undefined && useAppStore.getState().activePaneIndex !== paneIndex) return;
    setFindShowReplace(findRequest.showReplace);
    setFindVisible(true);
  }, [findRequest, paneIndex]);

  // Respond to go-to-line requests by opening the global palette prefilled
  // with ":" so the user can just type the line number and press Enter.
  useEffect(() => {
    if (!goToLineRequest) return;
    if (paneIndex !== undefined && useAppStore.getState().activePaneIndex !== paneIndex) return;
    const store = useAppStore.getState();
    store.setCommandPaletteInitialQuery(":");
    store.setCommandPaletteVisible(true);
  }, [goToLineRequest, paneIndex]);

  // Thesaurus requests from the menu, the palette and the bubble toolbar.
  useEffect(() => {
    if (!thesaurusRequest) return;
    if (paneIndex !== undefined && useAppStore.getState().activePaneIndex !== paneIndex) return;
    openThesaurus();
    // Only a new request opens it, not a new openThesaurus.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [thesaurusRequest, paneIndex]);

  // The word it was opened on belongs to the tab that was showing.
  useEffect(() => {
    setThesaurus(null);
  }, [activeTabId]);

  // Typewriter mode: scroll cursor to configured vertical position
  useEffect(() => {
    if (!editor || !viewReady || !typewriterMode || !scrollRef.current) return;

    let rafId: number | null = null;

    const handleSelectionUpdate = (event?: { transaction: Transaction }) => {
      // A click moves the page only if "Center on click" is on: the effect below does it.
      if (event?.transaction.getMeta("pointer")) return;
      if (rafId !== null) return;
      rafId = requestAnimationFrame(() => {
        rafId = null;
        const { view } = editor;
        const { from } = view.state.selection;
        const coords = view.coordsAtPos(from);
        const container = scrollRef.current;
        if (!container) return;

        const containerRect = container.getBoundingClientRect();
        const targetY = containerRect.height * typewriterPosition;
        const delta = (coords.top - containerRect.top) - targetY;
        container.scrollBy({ top: delta, behavior: "instant" });
      });
    };

    editor.on("selectionUpdate", handleSelectionUpdate);

    // Scroll immediately on mount/activation so the cursor starts at the right position
    handleSelectionUpdate();

    return () => {
      editor.off("selectionUpdate", handleSelectionUpdate);
      if (rafId !== null) cancelAnimationFrame(rafId);
    };
  }, [editor, viewReady, typewriterMode, typewriterPosition]);

  // Typewriter mode: scroll on click (optional)
  useEffect(() => {
    if (!editor || !typewriterMode || !typewriterScrollOnClick || !scrollRef.current) return;

    const container = scrollRef.current;

    const handleClick = () => {
      const { view } = editor;
      const { from } = view.state.selection;
      const coords = view.coordsAtPos(from);
      const containerRect = container.getBoundingClientRect();
      const targetY = containerRect.height * typewriterPosition;
      const delta = (coords.top - containerRect.top) - targetY;
      container.scrollBy({ top: delta, behavior: "smooth" });
    };

    container.addEventListener("click", handleClick);
    return () => container.removeEventListener("click", handleClick);
  }, [editor, typewriterMode, typewriterScrollOnClick, typewriterPosition]);

  const handleEditorClick = useCallback((e: React.MouseEvent) => {
    // A click on the text places the cursor by itself; taking the focus back
    // here would also pull it out of a formula's or a diagram's source field.
    if (!editor || editor.view.dom.contains(e.target as Node)) return;
    if (editor.isEmpty) {
      editor.commands.focus("start");
    } else {
      editor.commands.focus();
    }
  }, [editor]);

  const tableController = useTableSelectionController(editor, viewReady);

  useEffect(() => {
    if (!editor || !viewReady) return;
    const dom = editor.view.dom;

    const onCopy = (event: ClipboardEvent) => {
      if (tableController.selection?.type !== "area") return;
      event.preventDefault();
      void tableController.copySelection();
    };

    const onCut = (event: ClipboardEvent) => {
      if (tableController.selection?.type !== "area") return;
      event.preventDefault();
      void tableController.cutSelection();
    };

    const onPaste = (event: ClipboardEvent) => {
      tableController.handlePasteEvent(event);
    };

    dom.addEventListener("copy", onCopy);
    dom.addEventListener("cut", onCut);
    dom.addEventListener("paste", onPaste);
    return () => {
      dom.removeEventListener("copy", onCopy);
      dom.removeEventListener("cut", onCut);
      dom.removeEventListener("paste", onPaste);
    };
  }, [editor, viewReady, tableController]);

  // #region table backspace/delete hotkeys (AFFiNE parity)
  useEffect(() => {
    if (!editor || !viewReady) return;

    const dom = editor.view.dom;

    const onKeyDown = (event: KeyboardEvent) => {
      // Let the existing mod+backspace/table deletion logic handle shortcuts.
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      if (event.key !== "Backspace" && event.key !== "Delete") return;
      if (!editor.isActive("table")) return;

      const selection = editor.state.selection;
      if (!(selection instanceof CellSelection)) return;

      const rect = selectedRect(editor.state);
      const rowCount = rect.bottom - rect.top; // bottom is exclusive
      const colCount = rect.right - rect.left; // right is exclusive
      const isFullRowSelection =
        rowCount === 1 && rect.left === 0 && colCount === rect.map.width;

      if (isFullRowSelection) {
        if (!editor.can().deleteRow()) return;
        event.preventDefault();
        event.stopPropagation();
        editor.chain().focus().deleteRow().run();
      } else {
        event.preventDefault();
        event.stopPropagation();
        tableController.clearCurrentArea();
      }
    };

    dom.addEventListener("keydown", onKeyDown);
    return () => {
      dom.removeEventListener("keydown", onKeyDown);
    };
  }, [editor, viewReady, tableController]);
  // #endregion

  // Track selection line/col for StatusBar
  useEffect(() => {
    if (!editor) return;
    // A keystroke emits both events on the same state: compute it once.
    let measured: typeof editor.state | null = null;
    const update = () => {
      if (paneIndex === undefined || editor.state === measured) return;
      measured = editor.state;
      useCursorStore.getState().setPaneCursorPosition(paneIndex, cursorLineCol(editor.state));
    };
    update();
    editor.on("selectionUpdate", update);
    editor.on("update", update);
    return () => {
      editor.off("selectionUpdate", update);
      editor.off("update", update);
    };
  }, [editor, paneIndex]);

  // Track whether the selection is inside a table, driving the conditional
  // "tableSettings" sidebar tab. Only the pane matching activePaneIndex
  // should own the global flag (same guard used for cursor line/col above).
  useEffect(() => {
    if (!editor) return;
    const update = () => {
      if (paneIndex !== undefined && useAppStore.getState().activePaneIndex !== paneIndex) return;
      useAppStore.getState().setIsCursorInTable(editor.isActive("table"));
    };
    update();
    editor.on("selectionUpdate", update);
    editor.on("update", update);
    return () => {
      editor.off("selectionUpdate", update);
      editor.off("update", update);
    };
  }, [editor, paneIndex]);

  // Apply dynamic spellcheck language directly to the ProseMirror DOM.
  // The useEditor `attributes` option is evaluated on creation; setting it on
  // the live DOM ensures the browser spellchecker picks up the current value,
  // and the empty transaction refreshes language-aware dialogue decorations.
  useEffect(() => {
    if (!editor || !viewReady) return;
    const dom = editor.view.dom;
    const enabled = spellcheck && spellcheckLanguage !== "disabled";
    dom.setAttribute("spellcheck", enabled ? "true" : "false");
    if (spellcheckLanguage === "disabled") {
      dom.removeAttribute("lang");
    } else {
      dom.setAttribute("lang", spellcheckLanguage);
    }
    editor.view.dispatch(editor.state.tr);
  }, [editor, viewReady, spellcheck, spellcheckLanguage]);

  // The chosen font goes on the ProseMirror element itself: the `.tiptap` and
  // `.prose` rules (globals.css) give that element a font of its own, which
  // wins over the one inherited from the container.
  useEffect(() => {
    if (!editor || !viewReady) return;
    editor.view.dom.style.fontFamily = resolveEditorFontCss(fontFamily);
  }, [editor, viewReady, fontFamily]);

  // The writing surface is a bare contenteditable: give it the role and the
  // name a text field would have, named after the document when it has one.
  const activeTitle = useAppStore((st) => {
    const pane = st.panes[paneIndex ?? st.activePaneIndex];
    return pane.tabs.find((tab) => tab.id === pane.activeTabId)?.title ?? "";
  });
  useEffect(() => {
    if (!editor || !viewReady) return;
    const dom = editor.view.dom;
    dom.setAttribute("role", "textbox");
    dom.setAttribute("aria-multiline", "true");
    dom.setAttribute(
      "aria-label",
      activeTitle ? t("editor.surfaceLabelNamed", { title: activeTitle }) : t("editor.surfaceLabel"),
    );
  }, [editor, viewReady, activeTitle, t]);

  // Reflect focus-mode scope on the editor root so CSS can branch, and nudge
  // the FocusScope plugin to recompute its decorations (it reads the scope via
  // a live getter, so an empty transaction is enough to re-run `apply`).
  useEffect(() => {
    if (!editor || !viewReady) return;
    const dom = editor.view.dom;
    if (focusMode) dom.setAttribute("data-focus-scope", focusModeScope);
    else dom.removeAttribute("data-focus-scope");
    editor.view.dispatch(editor.state.tr);
  }, [editor, viewReady, focusMode, focusModeScope]);

  // Headings are known by their document position (`heading-<pos>`, the ids
  // the outline uses). Nothing is written onto the rendered headings: ProseMirror
  // takes any change to its DOM for an outside edit and redraws those nodes, so
  // setting an id on every update redrew every heading, and with it most of the
  // document, at each keystroke. Here we only drop an active id whose heading
  // is gone.
  useEffect(() => {
    if (!editor || !viewReady) return;
    const sync = () => {
      const { activeHeadingId } = useAppStore.getState();
      if (!activeHeadingId) return;
      const pos = Number(activeHeadingId.slice("heading-".length));
      const { doc } = editor.state;
      const node = Number.isInteger(pos) && pos >= 0 && pos < doc.content.size ? doc.nodeAt(pos) : null;
      if (node?.type.name !== "heading") setActiveHeadingId(null);
    };
    sync();
    editor.on("update", sync);
    return () => {
      editor.off("update", sync);
    };
  }, [editor, viewReady, setActiveHeadingId]);

  // Scroll-spy: track the heading closest to the top of the viewport.
  useEffect(() => {
    if (!editor || !viewReady || !scrollRef.current) return;
    const container = scrollRef.current;
    let rafId: number | null = null;

    const compute = () => {
      rafId = null;
      const headings = editor.view.dom.querySelectorAll<HTMLElement>(
        "h1, h2, h3, h4, h5, h6"
      );
      const idOf = (h: HTMLElement) => {
        try {
          return `heading-${editor.view.posAtDOM(h, 0) - 1}`;
        } catch {
          return null;
        }
      };
      const threshold = 120;
      let activeId: string | null = null;
      for (const h of headings) {
        const top = h.getBoundingClientRect().top;
        if (top < threshold) {
          activeId = idOf(h);
        } else {
          break;
        }
      }
      if (activeId === null && headings.length > 0) {
        activeId = idOf(headings[0]!);
      }
      setActiveHeadingId(activeId);
    };

    const onScroll = () => {
      if (rafId !== null) return;
      rafId = requestAnimationFrame(compute);
    };

    compute();
    container.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      container.removeEventListener("scroll", onScroll);
      if (rafId !== null) cancelAnimationFrame(rafId);
    };
  }, [editor, viewReady, setActiveHeadingId]);

  if (!editor) return null;

  return (
    <div className="flex-1 flex flex-col min-h-0 relative">
      {viewReady && (
        <FindReplace
          editor={editor}
          visible={findVisible}
          onClose={() => setFindVisible(false)}
          showReplace={findShowReplace}
        />
      )}
      {thesaurus && (
        <Suspense fallback={null}>
          <ThesaurusPopover
            editor={editor}
            target={thesaurus.target}
            language={thesaurus.language}
            documentLanguage={spellcheckLanguage}
            onChoose={chooseSynonym}
            onClose={closeThesaurus}
          />
        </Suspense>
      )}
      <div role="status" className="sr-only">
        {thesaurusAnnouncement}
      </div>
      <Suspense fallback={null}>
        <CommandPalette
          editor={editor}
          visible={slashPaletteVisible}
          mode="slash"
          slashAnchor={slashAnchor}
          onClose={() => {
            setSlashPaletteVisible(false);
            setSlashAnchor(null);
          }}
        />
      </Suspense>
      {viewReady && <BlockHandle editor={editor} />}
      {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions -- a click on the empty page area focuses the editor; the editor itself is the keyboard target */}
      <div
        ref={scrollRef}
        className="flex-1 overflow-y-auto scrollbar-auto-hide cursor-text relative"
        onClick={handleEditorClick}
      >
        {htmlPreview !== null && (
          // eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/no-static-element-interactions -- only stops the click reaching the editor surface
          <div
            className="absolute top-0 left-0 right-0 z-10 bg-background"
            onClick={(e) => e.stopPropagation()}
          >
            <div
              className={editorClassName}
              style={editorStyles}
            >
              <div
                className="prose prose-lg max-w-none min-h-[calc(100vh-8rem)]"
                dangerouslySetInnerHTML={{ __html: htmlPreview }}
              />
            </div>
          </div>
        )}
        <div
          className={editorClassName}
          style={editorStyles}
        >
          {viewReady && <BubbleToolbar editor={editor} />}
          <TableSelectionLayer rect={tableController.selectionRect} />
          {viewReady && (
            <TableHandles editor={editor} tableController={tableController} />
          )}
          <EditorContent editor={editor} />
        </div>
      </div>
      {/* The text fades out above the status bar. An overlay, not a mask on the
          scroller: a masked scroll container repaints the whole visible text on
          every scroll frame in WebKit. */}
      <div aria-hidden="true" className="editor-fade" />
      <DistractionFreeControls />
    </div>
  );
}
