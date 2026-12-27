import {
  useState,
  useEffect,
  useRef,
  useCallback,
  useMemo,
} from "react";
import type { Editor } from "@tiptap/core";
import {
  DndContext,
  closestCenter,
  PointerSensor,
  KeyboardSensor,
  useSensor,
  useSensors,
} from "@dnd-kit/core";
import type { DragEndEvent } from "@dnd-kit/core";
import {
  SortableContext,
  verticalListSortingStrategy,
  useSortable,
  arrayMove,
  sortableKeyboardCoordinates,
} from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { LayoutGrid, List, Plus, X, Settings, PlayCircle } from "lucide-react";
import { useTranslation } from "react-i18next";
import { motion, AnimatePresence } from "@/lib/motion";
import { cn } from "@/lib/utils";
import { NEW_FILE } from "@/lib/path-utils";
import { registerContentFlusher } from "@/lib/editor-content-flush";
import { findTab } from "@/lib/tab-text";

import { useAppStore } from "@/stores/app-store";
import { RETRY_MS } from "@/hooks/useAutoSave";
import { saveText } from "@/lib/tauri";
import { dateToWriteOver } from "@/lib/conflict";
import { open } from "@tauri-apps/plugin-dialog";
import { join } from "@tauri-apps/api/path";
import { writeBinaryFile, pickSavePath, registerTrustedScope } from "@/lib/tauri";
import { parseCardDocument, serializeCardDocument, cardSlidesToHtml, documentBeforeCards, repaginateSlides } from "./useCardDocument";
import { CardSlide } from "./CardSlide";
import { CardPanorama } from "./CardPanorama";
import { CardDeck } from "./CardDeck";
import {
  exportCardAsImage,
  exportAllCards,
  exportAsZip,
  exportToPdf,
  copyCardToClipboard,
} from "./CardExport";
import { toast } from "sonner";
import { CardExportPopover } from "./CardExportPopover";
import type { SlideData, CardSettings } from "./types";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const SAVE_DEBOUNCE_MS = 2000;
const CARD_PRESENTATION_ENABLED = false;

function topBarBtn(active?: boolean): string {
  return cn(
    "flex items-center gap-1.5 px-2.5 py-1.5 text-xs text-foreground rounded-md border cursor-pointer transition-colors",
    active
      ? "bg-primary/15 border-primary/40"
      : "bg-foreground/10 border-border hover:bg-foreground/15"
  );
}

// ---------------------------------------------------------------------------
// SortableItem wrapper
// ---------------------------------------------------------------------------

interface SortableItemProps {
  id: string;
  children: (dragHandleProps: Record<string, unknown>) => React.ReactNode;
}

function SortableItem({ id, children }: SortableItemProps) {
  const {
    attributes,
    listeners,
    setNodeRef,
    transform,
    transition,
    isDragging,
  } = useSortable({ id });

  const style: React.CSSProperties = {
    transform: CSS.Transform.toString(transform),
    transition,
    opacity: isDragging ? 0.5 : 1,
    position: "relative" as const,
  };

  // listeners + attributes go on the drag handle only, not the whole wrapper
  return (
    <div ref={setNodeRef} style={style}>
      {children({ ...listeners, ...attributes })}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface CardModeViewProps {
  tabId: string;
  content: string;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export function CardModeView({ tabId, content }: CardModeViewProps) {
  const { t } = useTranslation();

  // ── Zustand selectors ──────────────────────────────────
  const activeCardSettings = useAppStore((s) => s.activeCardSettings);
  const setActiveCardSettings = useAppStore((s) => s.setActiveCardSettings);
  const setEditor = useAppStore((s) => s.setEditor);

  // ── Parse content synchronously on first render ────────
  // We use stable initial states rather than mutating a ref during render
  const [{ settings: parsedSettings, slides: parsedSlides, others }] = useState(() =>
    parseCardDocument(content)
  );

  // ── LOCAL settings state — decoupled from Zustand store ──
  const [cardSettings, setCardSettings] = useState<CardSettings>(parsedSettings);
  const [slides, setSlides] = useState<SlideData[]>(parsedSlides);
  const [viewMode, setViewMode] = useState<"editing" | "panorama">("editing");
  const [focusedSlideId, setFocusedSlideId] = useState<string | null>(null);
  const setSidebarOpen = useAppStore((s) => s.setSidebarOpen);
  const settingsPanelOpen = useAppStore((s) => s.sidebarOpen && s.sidebarActiveTab === "card");
  const setSidebarActiveTab = useAppStore((s) => s.setSidebarActiveTab);
  const presenterMode = useAppStore((s) => s.presenterMode);
  const setPresenterMode = useAppStore((s) => s.setPresenterMode);
  const [presenterStartIndex, setPresenterStartIndex] = useState(0);

  // `activeCardSettings` belongs to the active tab: the sidebar edits it, and
  // a card document in the other pane keeps its own look.
  const isActive = useAppStore((s) => s.activeTabId === tabId);
  useEffect(() => {
    if (isActive) setActiveCardSettings(settingsRef.current);
  }, [isActive, setActiveCardSettings]);

  // Structural undo history (snapshots of slides array)
  const [, setStructuralHistory] = useState<SlideData[][]>([]);

  // Refs for latest values (used in save without stale closures)
  const slidesRef = useRef<SlideData[]>(slides);
  const settingsRef = useRef<CardSettings>(cardSettings);
  /** Set while there are edits the tab does not have yet. */
  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const writesRef = useRef(Promise.resolve());
  const retryTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  /** The editor of the last card the caret was in. */
  const cardEditorRef = useRef<Editor | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  // Keep refs in sync
  useEffect(() => {
    slidesRef.current = slides;
  }, [slides]);
  useEffect(() => {
    settingsRef.current = cardSettings;
  }, [cardSettings]);

  // ── Cleanup on unmount ─────────────────────────────────

  useEffect(() => {
    return () => {
      // Not the settings of the card document in the other pane.
      if (useAppStore.getState().activeCardSettings === settingsRef.current) setActiveCardSettings(null);
      if (useAppStore.getState().editor === cardEditorRef.current) setEditor(null);
      // Ensure the presenter overlay never outlives Card Mode
      useAppStore.getState().setPresenterMode(false);
    };
  }, [setActiveCardSettings, setEditor]);

  // ── Presenter mode helpers ─────────────────────────────

  const startPresenter = useCallback(() => {
    if (!CARD_PRESENTATION_ENABLED) return;
    const current = slidesRef.current;
    if (current.length === 0) return;
    const idx = focusedSlideId
      ? Math.max(0, current.findIndex((s) => s.id === focusedSlideId))
      : 0;
    setPresenterStartIndex(idx);
    setPresenterMode(true);
  }, [focusedSlideId, setPresenterMode]);

  const exitPresenter = useCallback(() => {
    setPresenterMode(false);
  }, [setPresenterMode]);

  useEffect(() => {
    if (!CARD_PRESENTATION_ENABLED && presenterMode) {
      setPresenterMode(false);
    }
  }, [presenterMode, setPresenterMode]);

  // ── DnD sensors ────────────────────────────────────────

  // dnd-kit speaks English by default; these say the same things in the app's language.
  const dndAccessibility = useMemo(() => {
    const info = (id: string | number, overId?: string | number | null) => {
      const ids = slidesRef.current.map((sl) => sl.id);
      const from = ids.indexOf(String(id)) + 1;
      const position = (overId != null ? ids.indexOf(String(overId)) : ids.indexOf(String(id))) + 1;
      return { n: from, position, total: ids.length };
    };
    return {
      screenReaderInstructions: { draggable: t("cardMode.dnd.instructions") },
      announcements: {
        onDragStart: ({ active }: { active: { id: string | number } }) =>
          t("cardMode.dnd.pickup", info(active.id)),
        onDragOver: ({ active, over }: { active: { id: string | number }; over: { id: string | number } | null }) =>
          t("cardMode.dnd.over", info(active.id, over?.id)),
        onDragEnd: ({ active, over }: { active: { id: string | number }; over: { id: string | number } | null }) =>
          t("cardMode.dnd.drop", info(active.id, over?.id)),
        onDragCancel: ({ active }: { active: { id: string | number } }) =>
          t("cardMode.dnd.cancel", info(active.id)),
      },
    };
  }, [t]);

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 8 } }),
    // Without this getter an arrow key moves the card 25 px: it takes a score of presses to pass one card.
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  // ── Save logic ─────────────────────────────────────────

  // Everything goes in the view's own tab, by id: the user may be in the other
  // pane, or on another tab, by the time a save is due or done.

  /** Writes the cards in the tab, if they changed since the last time. */
  const syncTab = useCallback(() => {
    if (!saveTimerRef.current || !findTab(tabId)?.isCardMode) return;
    const raw = serializeCardDocument({ settings: settingsRef.current, slides: slidesRef.current, others });
    useAppStore.getState().updateTab(tabId, { content: raw });
  }, [tabId, others]);

  const writeTab = useCallback(async (isRetry = false) => {
    const tab = findTab(tabId);
    // An untitled document has no file: its cards stay in the tab, unsaved.
    if (!tab?.isCardMode || tab.path === NEW_FILE) return;
    const { path, content: raw } = tab;
    const { setSaveState, updateTab } = useAppStore.getState();
    try {
      let written = false;
      while (!written) {
        const known = await dateToWriteOver(findTab(tabId) ?? tab);
        if (known === undefined) return;
        setSaveState("saving");
        // From now on the file may have the cards: the document they were made of is to be saved again.
        const before = findTab(tabId)?.beforeCards;
        if (before) updateTab(tabId, { beforeCards: { ...before, isUnsaved: true } });
        written = await saveText(path, raw, known);
      }
      if (findTab(tabId)?.saveFailed) updateTab(tabId, { saveFailed: false });
      // Cards edited during the write are not on disk: the tab stays unsaved, and their own save is due.
      if (!saveTimerRef.current && findTab(tabId)?.content === raw) updateTab(tabId, { isUnsaved: false });

      setSaveState("saved");
      setTimeout(() => {
        useAppStore.getState().setSaveState("idle");
      }, 2000);
    } catch (err) {
      console.error("Card mode save failed:", err);
      setSaveState("idle");
      if (!findTab(tabId)?.saveFailed) updateTab(tabId, { saveFailed: true });
      if (retryTimerRef.current) clearTimeout(retryTimerRef.current);
      // Also with the view gone: its last edits are in the tab.
      retryTimerRef.current = setTimeout(() => {
        if (findTab(tabId)?.saveFailed) writesRef.current = writesRef.current.then(() => writeTab(true));
      }, RETRY_MS);
      // The user knows since the first time.
      if (isRetry) return;
      toast.error(t("cardMode.saveFailed"), {
        description: err instanceof Error ? err.message : String(err),
      });
    }
  }, [tabId, t]);

  const performSave = useCallback(() => {
    syncTab();
    if (saveTimerRef.current) clearTimeout(saveTimerRef.current);
    saveTimerRef.current = null;
    // One write at a time: an older one must not land after a newer one.
    writesRef.current = writesRef.current.then(() => writeTab());
  }, [syncTab, writeTab]);

  const scheduleSave = useCallback(() => {
    if (saveTimerRef.current) {
      clearTimeout(saveTimerRef.current);
    }
    if (findTab(tabId)?.isUnsaved === false) useAppStore.getState().updateTab(tabId, { isUnsaved: true });
    saveTimerRef.current = setTimeout(performSave, SAVE_DEBOUNCE_MS);
  }, [performSave, tabId]);

  // What copies or converts the tab asks for its latest cards first; leaving
  // the tab saves them, instead of dropping the edits of the last two seconds.
  useEffect(() => registerContentFlusher(syncTab), [syncTab]);
  useEffect(
    () => () => {
      if (saveTimerRef.current) performSave();
    },
    [performSave],
  );

  // Sync back from activeCardSettings if changed from external sources (e.g. Sidebar)
  useEffect(() => {
    if (!isActive) return;
    // Read now: on becoming the active tab, the effect above has just replaced the other document's settings.
    const settings = useAppStore.getState().activeCardSettings;
    if (settings && settings !== cardSettings) {
      setCardSettings(settings);
      scheduleSave();
    }
  }, [isActive, activeCardSettings, cardSettings, scheduleSave]);

  // Layout-affecting settings (font size, margins, aspect ratio, header/footer)
  // are handled by the per-card auto-fit in CardSlide, which measures the card
  // as actually rendered and reports the resulting size back through
  // handleFontSizeFit — no separate re-pagination pass is needed here.

  // ── Settings change handler ────────────────────────────

  const handleSettingsChange = useCallback(
    (newSettings: CardSettings) => {
      setCardSettings(newSettings);
      useAppStore.getState().setActiveCardSettings(newSettings);
      scheduleSave();
    },
    [scheduleSave],
  );

  // ── Slide content change ───────────────────────────────

  const handleContentChange = useCallback(
    (id: string, html: string) => {
      // The auto-shrink runs inside CardSlide, measuring the real card, and
      // reports its result through handleFontSizeFit.
      setSlides((prev) =>
        prev.map((s) => (s.id === id ? { ...s, content: html } : s)),
      );
      scheduleSave();
    },
    [scheduleSave],
  );

  // ── Auto-fitted font size (measured on the rendered card) ──

  const handleFontSizeFit = useCallback(
    (id: string, fontSize: number | null) => {
      let changed = false;
      setSlides((prev) =>
        prev.map((s) => {
          if (s.id !== id) return s;
          if ((s.overrides?.fontSize ?? null) === fontSize) return s;
          changed = true;
          if (fontSize === null) {
            const { fontSize: _dropped, ...rest } = s.overrides ?? {};
            return { ...s, overrides: Object.keys(rest).length > 0 ? rest : undefined };
          }
          return { ...s, overrides: { ...s.overrides, fontSize } };
        }),
      );
      if (changed) scheduleSave();
    },
    [scheduleSave],
  );

  // ── Repaginate all slides ─────────────────────────────

  const handleRepaginate = useCallback(() => {
    setSlides((prev) => {
      const newSlides = repaginateSlides(prev, settingsRef.current);
      return newSlides;
    });
    scheduleSave();
  }, [scheduleSave]);

  // ── Focus / Blur ───────────────────────────────────────

  const handleFocus = useCallback(
    (slideId: string, editor: Editor) => {
      setFocusedSlideId(slideId);
      cardEditorRef.current = editor;
      useAppStore.getState().setEditor(editor);
    },
    [],
  );

  const handleBlur = useCallback(() => {
    useAppStore.getState().setEditor(null);
  }, []);

  // ── Structural history snapshot ────────────────────────

  const pushHistory = useCallback(() => {
    setStructuralHistory((prev) => [...prev.slice(-19), slidesRef.current]);
  }, []);

  // ── Add card ───────────────────────────────────────────

  const addCard = useCallback(
    (afterIndex?: number) => {
      pushHistory();
      const newSlide: SlideData = {
        id: crypto.randomUUID(),
        content: "",
      };

      setSlides((prev) => {
        const idx = afterIndex !== undefined ? afterIndex + 1 : prev.length;
        const next = [...prev];
        next.splice(idx, 0, newSlide);
        return next;
      });
      scheduleSave();
    },
    [pushHistory, scheduleSave],
  );

  // ── Delete card ────────────────────────────────────────

  const deleteCard = useCallback(
    async (id: string) => {
      const current = slidesRef.current;
      if (current.length <= 1) return;

      const slide = current.find((s) => s.id === id);
      const hasContent = slide?.content && slide.content.trim().length > 0;

      if (hasContent) {
        const message = t("cardMode.deleteConfirm", "Delete this card? Its content will be lost.");
        let confirmed = false;
        try {
          const { ask } = await import("@tauri-apps/plugin-dialog");
          confirmed = await ask(message, { title: "Lettera" });
        } catch {
          confirmed = window.confirm(message);
        }
        if (!confirmed) return;
      }

      pushHistory();
      setSlides((prev) => prev.filter((s) => s.id !== id));
      scheduleSave();
    },
    [pushHistory, scheduleSave, t],
  );

  // ── Reorder (DnD) ─────────────────────────────────────

  const handleDragEnd = useCallback(
    (event: DragEndEvent) => {
      const { active, over } = event;
      if (!over || active.id === over.id) return;

      pushHistory();
      setSlides((prev) => {
        const oldIndex = prev.findIndex((s) => s.id === active.id);
        const newIndex = prev.findIndex((s) => s.id === over.id);
        if (oldIndex === -1 || newIndex === -1) return prev;
        return arrayMove(prev, oldIndex, newIndex);
      });
      scheduleSave();
    },
    [pushHistory, scheduleSave],
  );

  // ── Keyboard reorder ──────────────────────────────────

  const moveCard = useCallback(
    (direction: "up" | "down") => {
      if (!focusedSlideId) return;
      const current = slidesRef.current;
      const idx = current.findIndex((s) => s.id === focusedSlideId);
      if (idx === -1) return;

      const targetIdx = direction === "up" ? idx - 1 : idx + 1;
      if (targetIdx < 0 || targetIdx >= current.length) return;

      pushHistory();
      setSlides((prev) => arrayMove(prev, idx, targetIdx));
      scheduleSave();
    },
    [focusedSlideId, pushHistory, scheduleSave],
  );

  // ── Structural undo ───────────────────────────────────

  const structuralUndo = useCallback(() => {
    setStructuralHistory((prev) => {
      if (prev.length === 0) return prev;
      const last = prev[prev.length - 1]!;
      setSlides(last);
      scheduleSave();
      return prev.slice(0, -1);
    });
  }, [scheduleSave]);

  // ── Exit card mode ────────────────────────────────────

  const exitCardMode = useCallback(() => {
    syncTab();
    const tab = findTab(tabId);
    const before = tab && documentBeforeCards(tab);
    if (before) {
      useAppStore.getState().updateTab(tabId, before);
      return;
    }
    const currentSlides = slidesRef.current;
    const html = cardSlidesToHtml(currentSlides);

    useAppStore.getState().updateTab(tabId, { content: html, isCardMode: false, beforeCards: undefined, isUnsaved: true });
  }, [syncTab, tabId]);

  // ── Export ───────────────────────────────────────────────

  const [isExporting, setIsExporting] = useState(false);

  const handleExport = useCallback(
    async () => {
      try {
        const options = cardSettings.exportOptions;
        useAppStore.getState().setSaveState("saving");
        setIsExporting(true);

        // ---- PDF branch: one file for current slide or all slides ----
        if (options.format === "pdf") {
          const targetSlides =
            options.scope === "current"
              ? slides.filter((s) => s.id === (focusedSlideId || slides[0]?.id))
              : slides;

          const elements = targetSlides
            .map((s) => document.getElementById(`card-slide-${s.id}`))
            .filter(Boolean) as HTMLElement[];

          if (elements.length === 0) {
            throw new Error("No slide elements found for PDF export");
          }

          const blob = await exportToPdf(elements, cardSettings.aspectRatio, options);
          const buffer = await blob.arrayBuffer();
          const uint8Array = new Uint8Array(buffer);

          const savePath = await pickSavePath({
            title: t("cardMode.savePdf", "Save PDF"),
            defaultPath: options.scope === "current" ? "card.pdf" : "cards.pdf",
            filters: [{ name: "PDF", extensions: ["pdf"] }],
          });

          if (savePath) {
            await writeBinaryFile(savePath, uint8Array);
          }

          useAppStore.getState().setSaveState("idle");
          return;
        }

        const ext = options.format === "jpeg" ? "jpg" : "png";

        // Single file export
        if (options.scope === "current" || (!options.zip && slides.length === 1)) {
          const targetId = options.scope === "current" ? focusedSlideId || slides[0]?.id : slides[0]?.id;
          if (!targetId) {
            throw new Error("No slide found to export");
          }
          const el = document.getElementById(`card-slide-${targetId}`);
          if (!el) {
            throw new Error("Slide element not found");
          }

          const blob = await exportCardAsImage(el, cardSettings.aspectRatio, options);
          const buffer = await blob.arrayBuffer();
          const uint8Array = new Uint8Array(buffer);

          const defaultPath = `card.${ext}`;

          const savePath = await pickSavePath({
            title: t("cardMode.saveFile", "Save Card"),
            defaultPath,
            filters: [
              {
                name: "Images",
                extensions: [ext],
              },
            ],
          });

          if (savePath) {
             await writeBinaryFile(savePath, uint8Array);
          }
        }
        // Multiple files (ZIP)
        else if (options.zip) {
          const elements = slides
            .map((s) => document.getElementById(`card-slide-${s.id}`))
            .filter(Boolean) as HTMLElement[];

          const results = await exportAllCards(
            elements,
            cardSettings.aspectRatio,
            options
          );

          const blob = await exportAsZip(results);
          const buffer = await blob.arrayBuffer();
          const uint8Array = new Uint8Array(buffer);

          const savePath = await pickSavePath({
            title: t("cardMode.saveZip", "Save Cards ZIP"),
            defaultPath: "cards.zip",
            filters: [
              {
                name: "Archives",
                extensions: ["zip"],
              },
            ],
          });

          if (savePath) {
             await writeBinaryFile(savePath, uint8Array);
          }
        }
        // Multiple files (folder selection via Tauri save/pick folder)
        else {
           // For multiple files without ZIP, the most reliable way in Tauri is to let them pick a folder using dialog.open as directory selector
           const selectedDir = await open({
             directory: true,
             multiple: false,
             title: t("cardMode.selectExportFolder", "Select Export Folder"),
           });

           if (selectedDir && typeof selectedDir === 'string') {
              await registerTrustedScope(selectedDir);
              const elements = slides
                .map((s) => document.getElementById(`card-slide-${s.id}`))
                .filter(Boolean) as HTMLElement[];

              const results = await exportAllCards(
                elements,
                cardSettings.aspectRatio,
                options
              );

              await Promise.all(results.map(async (res) => {
                 const buffer = await res.blob.arrayBuffer();
                 const uint8Array = new Uint8Array(buffer);
                 const filePath = await join(selectedDir, res.name);
                 await writeBinaryFile(filePath, uint8Array);
              }));
           }
        }

        useAppStore.getState().setSaveState("idle");
      } catch (err) {
        console.error("Export failed:", err);
        useAppStore.getState().setSaveState("idle");
        toast.error(t("cardMode.exportFailed"), {
          description: err instanceof Error ? err.message : String(err),
        });
      } finally {
        setIsExporting(false);
      }
    },
    [focusedSlideId, slides, cardSettings.aspectRatio, cardSettings.exportOptions, t]
  );


  // ── Copy current card image to clipboard ──────────────

  const copyFocusedCardToClipboard = useCallback(async () => {
    const targetId = focusedSlideId || slides[0]?.id;
    if (!targetId) return;
    const el = document.getElementById(`card-slide-${targetId}`);
    if (!el) return;
    try {
      await copyCardToClipboard(
        el,
        cardSettings.aspectRatio,
        cardSettings.exportOptions,
      );
      toast.success(t("cardMode.copiedToClipboard", "Copied to clipboard"));
    } catch (err) {
      console.error("Copy to clipboard failed:", err);
      toast.error(t("cardMode.copyFailed", "Could not copy to clipboard"));
    }
  }, [focusedSlideId, slides, cardSettings.aspectRatio, cardSettings.exportOptions, t]);

  // ── Panorama: select slide ─────────────────────────────

  const handlePanoramaSelect = useCallback((index: number) => {
    setViewMode("editing");
    const slide = slidesRef.current[index];
    if (slide) {
      setFocusedSlideId(slide.id);
    }
  }, []);

  // ── Keyboard shortcuts ────────────────────────────────

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;

      if (mod && e.key === "s") {
        e.preventDefault();
        performSave();
        return;
      }

      // Shift+F5 → start presenter mode (standard presenter shortcut)
      if (CARD_PRESENTATION_ENABLED && e.shiftKey && e.key === "F5") {
        e.preventDefault();
        startPresenter();
        return;
      }

      if (mod && e.shiftKey && e.key === "Enter") {
        e.preventDefault();
        const focusIdx = focusedSlideId
          ? slides.findIndex((s) => s.id === focusedSlideId)
          : undefined;
        addCard(focusIdx !== undefined && focusIdx !== -1 ? focusIdx : undefined);
        return;
      }

      if (mod && e.shiftKey && e.key === "ArrowUp") {
        e.preventDefault();
        moveCard("up");
        return;
      }

      if (mod && e.shiftKey && e.key === "ArrowDown") {
        e.preventDefault();
        moveCard("down");
        return;
      }

      if (mod && e.altKey && e.key === "z") {
        e.preventDefault();
        structuralUndo();
        return;
      }

      // Mod+Shift+C → copy current card image to clipboard
      if (mod && e.shiftKey && (e.key === "c" || e.key === "C")) {
        e.preventDefault();
        copyFocusedCardToClipboard();
        return;
      }

      if (
        mod &&
        (e.key === "Backspace" || e.key === "Delete") &&
        focusedSlideId
      ) {
        e.preventDefault();
        deleteCard(focusedSlideId);
        return;
      }
    },
    [
      performSave,
      addCard,
      moveCard,
      structuralUndo,
      deleteCard,
      copyFocusedCardToClipboard,
      startPresenter,
      focusedSlideId,
      slides,
    ],
  );

  // ── Slide IDs for DnD ─────────────────────────────────

  const slideIds = useMemo(() => slides.map((s) => s.id), [slides]);

  // ── Render ─────────────────────────────────────────────

  return (
    // eslint-disable-next-line jsx-a11y/no-static-element-interactions -- container-level shortcuts for the card view
    <div
      ref={containerRef}
      className="card-mode-view"
      onKeyDown={handleKeyDown}
      tabIndex={-1}
      style={{
        display: "flex",
        flexDirection: "column",
        height: "100%",
        outline: "none",
      }}
    >
      {/* Top bar: its blur makes a layer of its own, which has to be above the
          cards or what opens from it ends up behind them. */}
      <div className="relative z-(--z-popover) flex items-center justify-between h-10 px-4 border-b border-border bg-background/85 backdrop-blur-md shrink-0 select-none">
        <div
          role="group"
          aria-label={t("cardMode.viewMode")}
          className="flex items-center gap-0.5 rounded-md border border-border bg-foreground/5 p-0.5"
        >
          <button
            type="button"
            onClick={() => setViewMode("editing")}
            aria-pressed={viewMode === "editing"}
            title={t("cardMode.editingView", "Editing view")}
            className={cn(
              "flex items-center gap-1.5 px-2.5 py-1.5 text-xs rounded-sm cursor-pointer transition-colors",
              viewMode === "editing"
                ? "bg-background text-foreground shadow-sm"
                : "text-muted-foreground hover:text-foreground"
            )}
          >
            <List size={14} aria-hidden="true" />
            {t("cardMode.editing", "Editing")}
          </button>
          <button
            type="button"
            onClick={() => setViewMode("panorama")}
            aria-pressed={viewMode === "panorama"}
            title={t("cardMode.panoramaView", "Panorama view")}
            className={cn(
              "flex items-center gap-1.5 px-2.5 py-1.5 text-xs rounded-sm cursor-pointer transition-colors",
              viewMode === "panorama"
                ? "bg-background text-foreground shadow-sm"
                : "text-muted-foreground hover:text-foreground"
            )}
          >
            <LayoutGrid size={14} aria-hidden="true" />
            {t("cardMode.panorama", "Panorama")}
          </button>
        </div>

        <div className="flex items-center gap-2">
          <span role="status" className="text-xs text-muted-foreground tabular-nums">
            {t("cardMode.slideCount", "{{current}} / {{total}}", {
              current: focusedSlideId
                ? slides.findIndex((s) => s.id === focusedSlideId) + 1 || "–"
                : "–",
              total: slides.length,
            })}
          </span>
          {CARD_PRESENTATION_ENABLED && (
            <button
              type="button"
              onClick={startPresenter}
              disabled={slides.length === 0}
              title={t("cardMode.present", "Start presenter (Shift+F5)")}
              className={topBarBtn()}
            >
              <PlayCircle size={14} aria-hidden="true" />
              {t("cardMode.present", "Present")}
            </button>
          )}
          <CardExportPopover
            options={cardSettings.exportOptions}
            onChange={(options) => handleSettingsChange({ ...cardSettings, exportOptions: options })}
            onExport={handleExport}
            isExporting={isExporting}
          />
          {CARD_PRESENTATION_ENABLED && (
            <button
              type="button"
              onClick={startPresenter}
              disabled={slides.length === 0}
              title={t("cardMode.present", "Start presenter")}
              className={cn(topBarBtn(), slides.length === 0 && "opacity-40 cursor-not-allowed")}
            >
              <PlayCircle size={14} aria-hidden="true" />
              {t("cardMode.present", "Start presenter")}
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              const store = useAppStore.getState();
              if (store.sidebarActiveTab === "card" && store.sidebarOpen) {
                setSidebarOpen(false);
              } else {
                setSidebarActiveTab("card");
                setSidebarOpen(true);
              }
            }}
            aria-pressed={settingsPanelOpen}
            aria-label={t("cardMode.settingsToggle")}
            title={t("cardMode.toggleSettings", "Toggle settings")}
            className={topBarBtn(settingsPanelOpen)}
          >
            <Settings size={14} aria-hidden="true" />
          </button>
          <button
            type="button"
            onClick={exitCardMode}
            title={t("cardMode.exit", "Exit Card Mode")}
            className={topBarBtn()}
          >
            <X size={14} aria-hidden="true" />
            {t("cardMode.exitShort", "Esci")}
          </button>
        </div>
      </div>

      {/* Main content area: canvas + settings panel */}
      <div className="flex flex-1 overflow-hidden">
        {/* Canvas area */}
        {viewMode === "editing" ? (
          <div
            role="region"
            aria-label={t("cardMode.canvasLabel")}
            className="flex-1 overflow-y-auto py-12 flex flex-col items-center bg-muted"
          >
            <DndContext
              accessibility={dndAccessibility}
              sensors={sensors}
              collisionDetection={closestCenter}
              onDragEnd={handleDragEnd}
            >
              <SortableContext
                items={slideIds}
                strategy={verticalListSortingStrategy}
              >
                <div className="flex flex-col gap-6 w-full max-w-[380px] px-[30px]">
                  <AnimatePresence initial={false}>
                    {slides.map((slide, index) => (
                      <motion.div
                        key={slide.id}
                        initial={{ opacity: 0, y: 20 }}
                        animate={{ opacity: 1, y: 0 }}
                        exit={{ opacity: 0, y: -20 }}
                        transition={{ duration: 0.2 }}
                      >
                        <SortableItem id={slide.id}>
                          {(dragHandleProps) => (
                            <CardSlide
                              slide={slide}
                              settings={cardSettings}
                              index={index}
                              totalSlides={slides.length}
                              onContentChange={handleContentChange}
                              onFocus={handleFocus}
                              onBlur={handleBlur}
                              onDelete={deleteCard}
                              onRequestRepaginate={handleRepaginate}
                              onFontSizeFit={handleFontSizeFit}
                              dragHandleProps={dragHandleProps}
                            />
                          )}
                        </SortableItem>
                      </motion.div>
                    ))}
                  </AnimatePresence>
                </div>
              </SortableContext>
            </DndContext>

            {/* Add Card button */}
            <button
              type="button"
              onClick={() => addCard()}
              className="mt-6 mb-12 w-full max-w-[320px] aspect-[3/4] border-2 border-dashed border-border rounded-sm bg-transparent cursor-pointer flex flex-col items-center justify-center gap-2 text-muted-foreground text-[13px] font-medium transition-colors hover:border-primary/50 hover:text-foreground"
            >
              <Plus size={24} aria-hidden="true" />
              {t("cardMode.addCard", "Add Card")}
            </button>
          </div>
        ) : (
          /* Panorama view */
          <div role="region" aria-label={t("cardMode.panoramaLabel")} className="flex-1 overflow-y-auto bg-muted">
            <CardPanorama
              slides={slides}
              settings={cardSettings}
              onSelectSlide={handlePanoramaSelect}
            />
          </div>
        )}

      </div>

      {CARD_PRESENTATION_ENABLED && presenterMode && (
        <CardDeck
          slides={slides}
          startIndex={presenterStartIndex}
          onExit={exitPresenter}
          documentSettings={cardSettings}
        />
      )}
    </div>
  );
}
