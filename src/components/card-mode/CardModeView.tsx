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

import { findTabInPanes, sharesFileWith, useAppStore, type Tab } from "@/stores/app-store";
import { RETRY_MS } from "@/hooks/useAutoSave";
import { reportSaveError, saveText } from "@/lib/tauri";
import { dateToWriteOver } from "@/lib/conflict";
import { open } from "@tauri-apps/plugin-dialog";
import { join } from "@tauri-apps/api/path";
import { writeBinaryFile, pickSavePath, registerTrustedScope } from "@/lib/tauri";
import { parseCardDocument, serializeCardDocument, documentOfCards, repaginateSlides } from "./useCardDocument";
import { cardTwin, hasPendingEdits, isLookShown, registerCardView, type Deck } from "./card-views";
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
    "flex shrink-0 items-center gap-1.5 whitespace-nowrap px-2.5 py-1.5 text-xs text-foreground rounded-md border cursor-pointer transition-colors",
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
  // The same file in the other pane is one deck: it can have edits that the tab has not.
  const [deck, setDeck] = useState<Deck>(() => cardTwin(tabId)?.deck() ?? { ...parseCardDocument(content), history: [] });
  const { settings: cardSettings, slides } = deck;
  /** The deck as it is now, before it is drawn. */
  const deckRef = useRef(deck);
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
    if (isActive) setActiveCardSettings(deckRef.current.settings);
  }, [isActive, setActiveCardSettings]);

  /** Set while there are edits the tab does not have yet. */
  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const writesRef = useRef(Promise.resolve());
  const retryTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  /** The editor of the last card the caret was in. */
  const cardEditorRef = useRef<Editor | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  // What is changed while an update is being installed would be lost at the restart.
  const isUpdating = useAppStore((s) => s.isUpdating);
  useEffect(() => {
    if (containerRef.current) containerRef.current.inert = isUpdating;
  }, [isUpdating]);

  // ── Cleanup on unmount ─────────────────────────────────

  useEffect(() => {
    return () => {
      if (useAppStore.getState().editor === cardEditorRef.current) setEditor(null);
      // Ensure the presenter overlay never outlives Card Mode
      useAppStore.getState().setPresenterMode(false);
    };
  }, [setEditor]);

  // ── Presenter mode helpers ─────────────────────────────

  const startPresenter = useCallback(() => {
    if (!CARD_PRESENTATION_ENABLED) return;
    const current = deckRef.current.slides;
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
      const ids = deckRef.current.slides.map((sl) => sl.id);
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
  // pane, or on another tab, by the time a save is due or done. The tab of the
  // same cards in the other pane has the same text, and is saved with it.
  const lastTabRef = useRef(findTab(tabId));
  /** The tab to save: with the view's own closed, another one with the same cards, if they are still to be saved. */
  const tabToSave = useCallback((): Tab | undefined => {
    const own = findTab(tabId);
    if (own) {
      lastTabRef.current = own;
      return own.isCardMode ? own : undefined;
    }
    const last = lastTabRef.current;
    return last && findTabInPanes(useAppStore.getState(), (other) => other.isUnsaved && sharesFileWith(other, last))?.tab;
  }, [tabId]);
  const patchTab = useCallback(
    (patch: Partial<Tab>) => {
      const tab = tabToSave();
      if (tab) useAppStore.getState().updateTab(tab.id, patch, { syncMatchingPath: true });
    },
    [tabToSave],
  );

  /** Writes the cards in the tab, if they changed since the last time. */
  const syncTab = useCallback(() => {
    if (!saveTimerRef.current || !findTab(tabId)?.isCardMode) return;
    patchTab({ content: serializeCardDocument(deckRef.current) });
  }, [tabId, patchTab]);

  const writeTab = useCallback(async (isRetry = false) => {
    const { setSaveState } = useAppStore.getState();
    let tab = tabToSave();
    try {
      let isWritten = false;
      while (!isWritten) {
        // An untitled document has no file: its cards stay in the tab, unsaved.
        if (!tab || tab.path === NEW_FILE) return;
        const known = await dateToWriteOver(tab);
        if (known === undefined) return;
        // Read again: by now it may be a document again, or have a newer text from the other pane.
        tab = tabToSave();
        if (!tab) return;
        setSaveState("saving");
        // From now on the file may have the cards: the document they were made of is to be saved again.
        if (tab.beforeCards) patchTab({ beforeCards: { ...tab.beforeCards, isUnsaved: true } });
        isWritten = await saveText(tab.path, tab.content, known);
        if (!isWritten) tab = tabToSave();
      }
      if (!tab) return;
      const now = tabToSave();
      if (now?.saveFailed) patchTab({ saveFailed: false });
      // Cards edited during the write are not on disk: the tab stays unsaved, and their own save is due.
      if (now && !hasPendingEdits(now) && now.content === tab.content) patchTab({ isUnsaved: false });

      setSaveState("saved");
      setTimeout(() => {
        useAppStore.getState().setSaveState("idle");
      }, 2000);
    } catch (err) {
      setSaveState("idle");
      if (!tabToSave()?.saveFailed) patchTab({ saveFailed: true });
      if (retryTimerRef.current) clearTimeout(retryTimerRef.current);
      // Also with the view gone: its last edits are in the tab.
      retryTimerRef.current = setTimeout(() => {
        if (tabToSave()?.saveFailed) writesRef.current = writesRef.current.then(() => writeTab(true));
      }, RETRY_MS);
      // The user knows since the first time.
      if (isRetry) console.error("Card mode save failed again:", err);
      else if (tab) await reportSaveError(err, tab.path);
    }
  }, [tabToSave, patchTab]);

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
    if (findTab(tabId)?.isUnsaved === false) patchTab({ isUnsaved: true });
    saveTimerRef.current = setTimeout(performSave, SAVE_DEBOUNCE_MS);
  }, [performSave, patchTab, tabId]);

  const show = useCallback((next: Deck) => {
    deckRef.current = next;
    setDeck(next);
  }, []);

  /** Every edit of the cards goes through here, and in the other view of the same file at once. */
  const change = useCallback(
    (patch: Partial<Deck>) => {
      const next = { ...deckRef.current, ...patch };
      show(next);
      cardTwin(tabId)?.show(next);
      scheduleSave();
    },
    [show, scheduleSave, tabId],
  );

  // What copies or converts the tab asks for its latest cards first; leaving
  // the tab saves them, instead of dropping the edits of the last two seconds.
  useEffect(() => registerContentFlusher(syncTab), [syncTab]);
  useEffect(() => {
    const unregister = registerCardView({
      tabId,
      deck: () => deckRef.current,
      show: (next) => {
        const { activeCardSettings: active, setActiveCardSettings: setActive } = useAppStore.getState();
        if (active === deckRef.current.settings) setActive(next.settings);
        show(next);
      },
      isPending: () => saveTimerRef.current !== null,
    });
    return () => {
      unregister();
      if (saveTimerRef.current) performSave();
      // Not the settings of the card document in the other pane.
      const { settings } = deckRef.current;
      if (useAppStore.getState().activeCardSettings === settings && !isLookShown(settings)) setActiveCardSettings(null);
    };
  }, [performSave, show, tabId, setActiveCardSettings]);

  // Cards that come with something to save, as those of a restored version: no edit would save them.
  useEffect(() => {
    const tab = findTab(tabId);
    if (tab?.isUnsaved && tab.path !== NEW_FILE && !tab.beforeCards && !hasPendingEdits(tab)) scheduleSave();
  }, [scheduleSave, tabId]);

  // Sync back from activeCardSettings if changed from external sources (e.g. Sidebar)
  useEffect(() => {
    if (!isActive) return;
    // Read now: on becoming the active tab, the effect above has just replaced the other document's settings.
    const settings = useAppStore.getState().activeCardSettings;
    if (settings && settings !== deckRef.current.settings) change({ settings });
  }, [isActive, activeCardSettings, change]);

  // Layout-affecting settings (font size, margins, aspect ratio, header/footer)
  // are handled by the per-card auto-fit in CardSlide, which measures the card
  // as actually rendered and reports the resulting size back through
  // handleFontSizeFit — no separate re-pagination pass is needed here.

  // ── Settings change handler ────────────────────────────

  const handleSettingsChange = useCallback(
    (newSettings: CardSettings) => {
      useAppStore.getState().setActiveCardSettings(newSettings);
      change({ settings: newSettings });
    },
    [change],
  );

  // ── Slide content change ───────────────────────────────

  const patchSlide = useCallback(
    (id: string, patch: Partial<SlideData>) =>
      change({ slides: deckRef.current.slides.map((s) => (s.id === id ? { ...s, ...patch } : s)) }),
    [change],
  );

  const handleContentChange = useCallback(
    // The auto-shrink runs inside CardSlide, measuring the real card, and
    // reports its result through handleFontSizeFit.
    (id: string, html: string) => patchSlide(id, { content: html }),
    [patchSlide],
  );

  // ── Auto-fitted font size (measured on the rendered card) ──

  const handleFontSizeFit = useCallback(
    (id: string, fontSize: number | null) => {
      // Two panes can measure two sizes: the one in use decides, or each would answer the other forever.
      if (!isActive && cardTwin(tabId)) return;
      const slide = deckRef.current.slides.find((s) => s.id === id);
      if (!slide || (slide.overrides?.fontSize ?? null) === fontSize) return;
      const { fontSize: _dropped, ...rest } = slide.overrides ?? {};
      if (fontSize !== null) patchSlide(id, { overrides: { ...slide.overrides, fontSize } });
      else patchSlide(id, { overrides: Object.keys(rest).length > 0 ? rest : undefined });
    },
    [patchSlide, isActive, tabId],
  );

  // ── Repaginate all slides ─────────────────────────────

  const handleRepaginate = useCallback(() => {
    change({ slides: repaginateSlides(deckRef.current.slides, deckRef.current.settings) });
  }, [change]);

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

  // ── Structural changes: they can be undone ─────────────

  const restructure = useCallback(
    (next: (slides: SlideData[]) => SlideData[]) => {
      const { slides: before, history } = deckRef.current;
      change({ slides: next(before), history: [...history.slice(-19), before] });
    },
    [change],
  );

  // ── Add card ───────────────────────────────────────────

  const addCard = useCallback(
    (afterIndex?: number) => {
      const newSlide: SlideData = {
        id: crypto.randomUUID(),
        content: "",
      };

      restructure((prev) => {
        const idx = afterIndex !== undefined ? afterIndex + 1 : prev.length;
        const next = [...prev];
        next.splice(idx, 0, newSlide);
        return next;
      });
    },
    [restructure],
  );

  // ── Delete card ────────────────────────────────────────

  const deleteCard = useCallback(
    async (id: string) => {
      const current = deckRef.current.slides;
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

      restructure((prev) => prev.filter((s) => s.id !== id));
    },
    [restructure, t],
  );

  // ── Reorder (DnD) ─────────────────────────────────────

  const handleDragEnd = useCallback(
    (event: DragEndEvent) => {
      const { active, over } = event;
      if (!over || active.id === over.id) return;

      const ids = deckRef.current.slides.map((s) => s.id);
      const oldIndex = ids.indexOf(String(active.id));
      const newIndex = ids.indexOf(String(over.id));
      if (oldIndex !== -1 && newIndex !== -1) restructure((prev) => arrayMove(prev, oldIndex, newIndex));
    },
    [restructure],
  );

  // ── Keyboard reorder ──────────────────────────────────

  const moveCard = useCallback(
    (direction: "up" | "down") => {
      if (!focusedSlideId) return;
      const current = deckRef.current.slides;
      const idx = current.findIndex((s) => s.id === focusedSlideId);
      if (idx === -1) return;

      const targetIdx = direction === "up" ? idx - 1 : idx + 1;
      if (targetIdx < 0 || targetIdx >= current.length) return;

      restructure((prev) => arrayMove(prev, idx, targetIdx));
    },
    [focusedSlideId, restructure],
  );

  // ── Structural undo ───────────────────────────────────

  const structuralUndo = useCallback(() => {
    const { slides: now, history } = deckRef.current;
    const last = history[history.length - 1];
    if (!last) return;
    // Which cards there are and their order: what was written in them meanwhile stays.
    change({ slides: last.map((s) => now.find((n) => n.id === s.id) ?? s), history: history.slice(0, -1) });
  }, [change]);

  // ── Exit card mode ────────────────────────────────────

  const exitCardMode = useCallback(() => {
    syncTab();
    const tab = findTab(tabId);
    if (tab) patchTab(documentOfCards(tab));
  }, [syncTab, patchTab, tabId]);

  // ── Export ───────────────────────────────────────────────

  const [isExporting, setIsExporting] = useState(false);
  /** The card as this view draws it: the other pane can have the same one. */
  const cardElement = (id: string | undefined) => containerRef.current?.querySelector<HTMLElement>(`#card-slide-${id}`) ?? null;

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
            .map((s) => cardElement(s.id))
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
          const el = cardElement(targetId);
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
            .map((s) => cardElement(s.id))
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
                .map((s) => cardElement(s.id))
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
    const el = cardElement(targetId);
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
    const slide = deckRef.current.slides[index];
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
      <div className="@container relative z-(--z-popover) flex items-center justify-between h-10 px-4 border-b border-border bg-background/85 backdrop-blur-md shrink-0 select-none">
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
            <span className="@max-lg:sr-only">{t("cardMode.editing", "Editing")}</span>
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
            <span className="@max-lg:sr-only">{t("cardMode.panorama", "Panorama")}</span>
          </button>
        </div>

        <div className="flex items-center gap-2">
          <span role="status" className="whitespace-nowrap text-xs text-muted-foreground tabular-nums">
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
