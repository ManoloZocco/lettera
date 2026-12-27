import { useRef, useMemo, useEffect, useLayoutEffect } from "react";
import { useEditor, EditorContent } from "@tiptap/react";
import { createDocument, type Editor } from "@tiptap/core";
import { GripVertical, Trash2 } from "lucide-react";
import { useTranslation } from "react-i18next";
import { BubbleToolbar } from "@/components/editor/BubbleToolbar";
import { cn } from "@/lib/utils";

import { getCardExtensions } from "./cardExtensions";
import type {
  CardSettings,
  SlideData,
  TextAlignment,
} from "./types";
import { LINE_HEIGHT_VALUES } from "./types";
import { cardLayoutVars, cardMetaZones } from "./card-layout";
import { useAutoFitFontSize } from "./useCardAutoFit";

import "./card-mode.css";

import { contrastText, cardBackground, dominantColor, selectionColor } from "./card-utils";
import { Button } from "@/components/ui/Button";

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface CardSlideProps {
  slide: SlideData;
  settings: CardSettings;
  index: number;
  totalSlides: number;
  onContentChange: (id: string, html: string) => void;
  onFocus: (id: string, editor: Editor) => void;
  onBlur: () => void;
  onDelete?: (id: string) => void;
  onRequestRepaginate?: () => void;
  /** Reports the auto-fitted font size (null = renders at the global size). */
  onFontSizeFit?: (id: string, fontSize: number | null) => void;
  dragHandleProps?: Record<string, unknown>;
}

/** Changes only what differs, so that the caret and what this editor can undo stay. */
function showText(editor: Editor, html: string): void {
  const { doc, schema, tr } = editor.state;
  // The space just typed at the end of a line is part of the text.
  const next = createDocument(html, schema, { preserveWhitespace: true });
  const start = doc.content.findDiffStart(next.content);
  const end = doc.content.findDiffEnd(next.content);
  if (start === null || !end) return;
  // With a repeated letter the two ends can cross.
  const crossed = Math.max(0, start - Math.min(end.a, end.b));
  tr.replace(start, end.a + crossed, next.slice(start, end.b + crossed));
  editor.view.dispatch(tr.setMeta("addToHistory", false).setMeta("preventUpdate", true));
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export function CardSlide({
  slide,
  settings,
  index,
  totalSlides,
  onContentChange,
  onFocus,
  onBlur,
  onDelete,
  onRequestRepaginate,
  onFontSizeFit,
  dragHandleProps,
}: CardSlideProps) {
  const { t } = useTranslation();
  const textZoneRef = useRef<HTMLDivElement>(null);

  // Effective values (per-slide overrides win)
  const alignment: TextAlignment =
    slide.overrides?.alignment ?? settings.alignment;
  const bodyFont = slide.overrides?.bodyFont ?? settings.fonts.body;
  const hideHeader = slide.overrides?.hideHeader ?? false;
  const hideFooter = slide.overrides?.hideFooter ?? false;
  const titleText = slide.overrides?.title ?? "";

  // ---- Auto-fit ----
  // The text always starts from the global size and is shrunk (never below
  // fontSizeMin) only as much as needed to stay inside the safe area.
  const zones = cardMetaZones(settings, { hideHeader, hideFooter, title: titleText });

  const fitSignature = [
    slide.content,
    settings.fontSize,
    settings.fontSizeMin,
    settings.aspectRatio,
    settings.spacing.lineHeight,
    settings.spacing.paragraphGap,
    settings.safeMargins.top,
    settings.safeMargins.bottom,
    settings.safeMargins.left,
    settings.safeMargins.right,
    bodyFont,
    zones.showHeader,
    zones.showFooter,
  ].join("|");

  const { fontSize: currentFontSize, isOverflowing } = useAutoFitFontSize(
    textZoneRef,
    settings.fontSize,
    settings.fontSizeMin,
    fitSignature,
    slide.overrides?.fontSize,
  );

  // Persist the fitted size so export, panorama and the saved file agree.
  useEffect(() => {
    if (!onFontSizeFit) return;
    const fitted = currentFontSize === settings.fontSize ? null : currentFontSize;
    if ((slide.overrides?.fontSize ?? null) === fitted) return;
    onFontSizeFit(slide.id, fitted);
  }, [currentFontSize, settings.fontSize, slide.id, slide.overrides?.fontSize, onFontSizeFit]);

  // Keep the card scrolled to the top while it is not being edited.
  useEffect(() => {
    const el = textZoneRef.current;
    if (!el) return;
    const editorEl = el.querySelector(".tiptap");
    if (editorEl?.classList.contains("ProseMirror-focused")) return;
    el.scrollTop = 0;
    if (editorEl) editorEl.scrollTop = 0;
  }, [currentFontSize, fitSignature]);

  // TipTap editor
  const extensions = useMemo(
    () => getCardExtensions(t("cardMode.placeholder", "Start writing…")),
    [t],
  );

  /** The text that the editor has, as it was given or as it gave it. */
  const editorTextRef = useRef(slide.content);
  const editor = useEditor({
    extensions,
    content: slide.content,
    editorProps: {
      attributes: {
        role: "textbox",
        "aria-multiline": "true",
        "aria-label": t("cardMode.cardText", { n: index + 1 }),
      },
    },
    onUpdate: ({ editor: ed }) => {
      editorTextRef.current = ed.getHTML();
      onContentChange(slide.id, editorTextRef.current);
    },
    onFocus: ({ editor: ed }) => {
      onFocus(slide.id, ed);
    },
    onBlur: () => {
      onBlur();
      // Ripristina lo scroll a 0 all'uscita dal focus per mostrare la card dall'inizio
      const el = textZoneRef.current;
      if (el) {
        el.scrollTop = 0;
        const editorEl = el.querySelector(".tiptap");
        if (editorEl) editorEl.scrollTop = 0;
      }
    },
  });

  // The text was changed elsewhere: by the same card in the other pane, or by undoing.
  useLayoutEffect(() => {
    if (!editor || editor.isDestroyed || slide.content === editorTextRef.current) return;
    editorTextRef.current = slide.content;
    showText(editor, slide.content);
  }, [editor, slide.content]);

  // The card moves when the deck is reordered: keep the field's name in step.
  useEffect(() => {
    if (!editor) return;
    try {
      editor.view.dom.setAttribute("aria-label", t("cardMode.cardText", { n: index + 1 }));
    } catch {
      // The view is not mounted yet: the name set at creation applies.
    }
  }, [editor, index, t]);

  // ---- Derived styles ----

  const aspectRatio = settings.aspectRatio.replace(":", "/");
  const background = cardBackground(settings.background);
  const textColor = contrastText(dominantColor(settings.background));
  const selColor = selectionColor(settings.background);
  const lineHeight = LINE_HEIGHT_VALUES[settings.spacing.lineHeight];

  // ---- Page number helpers ----

  const pageNumberStr =
    settings.pageNumber.format === "current/total"
      ? `${index + 1}/${totalSlides}`
      : `${index + 1}`;
  const {
    showHeader,
    showFooter,
    headerText,
    footerText,
    pnInHeader,
    pnInFooter,
    pnOnLeft,
    pageNumberEnabled,
  } = zones;

  // ---- Render helpers ----

  const renderPageNumber = (zone: "header" | "footer") => {
    if (!pageNumberEnabled) return null;
    if (zone === "header" && !pnInHeader) return null;
    if (zone === "footer" && !pnInFooter) return null;
    return <span className="card-page-number">{pageNumberStr}</span>;
  };

  const renderHeaderContent = () => {
    if (!settings.header.enabled || hideHeader || !headerText) return null;
    return (
      <span className="card-meta-text" style={{ fontFamily: settings.header.font }}>
        {headerText}
      </span>
    );
  };

  const renderFooterContent = () => {
    if (!settings.footer.enabled || hideFooter || !footerText) return null;
    return (
      <span className="card-meta-text" style={{ fontFamily: settings.footer.font }}>
        {footerText}
      </span>
    );
  };

  return (
    <div
      role="group"
      aria-label={t("cardMode.cardLabel", { n: index + 1, total: totalSlides })}
      className="card-slide-wrapper"
    >
      {/* Card number label (top-left, outside card): the group already carries it */}
      <div
        aria-hidden="true"
        className="text-muted-foreground"
        style={{
          position: "absolute",
          top: -18,
          left: 0,
          fontSize: 11,
          fontVariantNumeric: "tabular-nums",
          pointerEvents: "none",
          userSelect: "none",
        }}
      >
        {index + 1}
      </div>

      {/* Font size badge (outside card, right side) */}
      <div
        className="card-font-badge text-muted-foreground bg-foreground/10"
        aria-hidden="true"
        style={{
          position: "absolute",
          top: 4,
          right: -44,
          fontSize: 11,
          padding: "1px 5px",
          borderRadius: 3,
          pointerEvents: "none",
        }}
      >
        {Math.round(currentFontSize)}px
      </div>

      {/* Drag handle (outside card, left side): dnd-kit adds the role and the keyboard sensor */}
      <div
        className="card-drag-handle text-muted-foreground"
        {...dragHandleProps}
        aria-label={t("cardMode.dragHandle", { n: index + 1 })}
        title={t("cardMode.dragHandle", { n: index + 1 })}
        style={{
          position: "absolute",
          top: "50%",
          left: -30,
          transform: "translateY(-50%)",
          cursor: "grab",
        }}
      >
        <GripVertical size={16} aria-hidden="true" />
      </div>

      {/* Delete button (outside card, top-right) */}
      {onDelete && (
        <button
          type="button"
          className="card-delete-btn"
          aria-label={t("cardMode.deleteCard", "Delete card")}
          title={t("cardMode.deleteCard", "Delete card")}
          onClick={(e) => {
            e.stopPropagation();
            onDelete(slide.id);
          }}
        >
          <Trash2 size={14} aria-hidden="true" />
        </button>
      )}

      {/* Card */}
      <div
        id={`card-slide-${slide.id}`}
        className={cn(
          "card-slide",
          isOverflowing && "ring-2 ring-destructive shadow-[0_0_15px_rgba(239,68,68,0.3)] transition-all duration-300"
        )}
        style={{
          aspectRatio,
          background,
          color: textColor,
          ["--card-selection-bg" as string]: selColor,
          ...cardLayoutVars(settings, currentFontSize),
        }}
      >
        {/* Inner container: its padding is the safe area (Instagram-style),
            so header, text and footer are never glued to the card border. */}
        <div className="card-slide-inner">
          {/* Header zone */}
          {showHeader && (
            <div className="card-zone-header">
              {pnOnLeft && pageNumberEnabled && pnInHeader ? (
                <>
                  {renderPageNumber("header")}
                  {renderHeaderContent()}
                </>
              ) : (
                <>
                  {renderHeaderContent()}
                  {renderPageNumber("header")}
                </>
              )}
            </div>
          )}

          {/* Main text zone */}
          <div
            ref={textZoneRef}
            className="card-zone-text"
            data-alignment={alignment}
            style={{
              fontFamily: bodyFont,
              lineHeight,
              ["--card-font-size" as string]: currentFontSize,
            }}
          >
            {editor && (
              <>
                <BubbleToolbar editor={editor} />
                <EditorContent editor={editor} />
              </>
            )}
          </div>

          {/* Footer zone */}
          {showFooter && (
            <div className="card-zone-footer">
              {pnOnLeft && pageNumberEnabled && pnInFooter ? (
                <>
                  {renderPageNumber("footer")}
                  {renderFooterContent()}
                </>
              ) : (
                <>
                  {renderFooterContent()}
                  {renderPageNumber("footer")}
                </>
              )}
            </div>
          )}
        </div>
      </div>

      {/* Overflow: the text is already at the minimum size and still does not
          fit — offer to redistribute. Rendered outside the (clipped) card. */}
      {isOverflowing && (
        <div className="absolute -bottom-8 left-0 right-0 flex justify-center z-10">
          <span role="status" className="sr-only">{t("cardMode.overflowWarning")}</span>
          <Button variant="destructive-solid" size="md"
            onClick={onRequestRepaginate}
            className="uppercase font-medium px-3 py-1 shadow-sm"
          >
            {t("cardMode.redistribute", "Redistribuisci")}
          </Button>
        </div>
      )}
    </div>
  );
}
