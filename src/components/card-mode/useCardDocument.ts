import { parse, stringify } from "yaml";
import { markdownToHtml, htmlToMarkdown } from "@/lib/markdown";
import {
  CardDocument,
  CardSettings,
  SlideData,
  SlideOverrides,
  DEFAULT_CARD_SETTINGS,
} from "./types";
import type { ExportOptions, WatermarkOptions } from "./types";
import type { Tab } from "@/stores/app-store";

// --- Export options hydration (back-compat with older docs) ---

function mergeExportOptions(
  fromYaml: Partial<ExportOptions> | undefined,
): ExportOptions {
  const defaults = DEFAULT_CARD_SETTINGS.exportOptions;
  if (!fromYaml || typeof fromYaml !== "object") {
    return { ...defaults, watermark: { ...defaults.watermark } };
  }
  const watermark: WatermarkOptions = {
    ...defaults.watermark,
    ...((fromYaml.watermark as Partial<WatermarkOptions>) ?? {}),
  };
  return {
    ...defaults,
    ...fromYaml,
    watermark,
  };
}

// --- What is not of the cards ---

/** The entries of a frontmatter that are not settings of the cards. */
function otherEntries(yaml: unknown): Record<string, unknown> {
  if (!yaml || typeof yaml !== "object" || Array.isArray(yaml)) return {};
  return Object.fromEntries(Object.entries(yaml).filter(([key]) => !(key in DEFAULT_CARD_SETTINGS)));
}

/** The same for the frontmatter block (`---` included) of a document that becomes cards; null if it
 *  cannot be read, because the cards would lose it. */
export function othersOfFrontmatter(block: string | undefined): Record<string, unknown> | null {
  if (!block) return {};
  try {
    const yaml: unknown = parse(block.trimEnd().replace(/^---\n/, "").replace(/\n?---$/, ""));
    if (yaml != null && (typeof yaml !== "object" || Array.isArray(yaml))) return null;
    return otherEntries(yaml);
  } catch {
    return null;
  }
}

/** The frontmatter block of the document that some cards become, if there is something to put in it. */
function frontmatterOfOthers(others: Record<string, unknown> | undefined): string | undefined {
  return others && Object.keys(others).length > 0 ? `---\n${stringify(others)}---` : undefined;
}

// --- Parsing ---

export function parseCardDocument(raw: string): CardDocument {
  // Normalize Windows line endings
  const normalized = raw.replace(/\r\n/g, "\n");

  // Extract YAML frontmatter between leading --- delimiters
  const fmMatch = normalized.match(/^---\n([\s\S]*?)\n---\n?([\s\S]*)$/);

  let parsedYaml: Record<string, unknown> = {};
  let body = normalized;

  if (fmMatch) {
    try {
      parsedYaml = (parse(fmMatch[1]!) as Record<string, unknown>) ?? {};
    } catch {
      parsedYaml = {};
    }
    body = fmMatch[2] ?? "";
  }

  // Deep-merge parsed YAML into DEFAULT_CARD_SETTINGS (nested objects merged individually)
  const settings: CardSettings = {
    ...DEFAULT_CARD_SETTINGS,
    ...(parsedYaml as Partial<CardSettings>),
    cardMode: true,
    fonts: {
      ...DEFAULT_CARD_SETTINGS.fonts,
      ...((parsedYaml.fonts as Partial<CardSettings["fonts"]>) ?? {}),
    },
    spacing: {
      ...DEFAULT_CARD_SETTINGS.spacing,
      ...((parsedYaml.spacing as Partial<CardSettings["spacing"]>) ?? {}),
    },
    pageNumber: {
      ...DEFAULT_CARD_SETTINGS.pageNumber,
      ...((parsedYaml.pageNumber as Partial<CardSettings["pageNumber"]>) ?? {}),
    },
    header: {
      ...DEFAULT_CARD_SETTINGS.header,
      ...((parsedYaml.header as Partial<CardSettings["header"]>) ?? {}),
    },
    footer: {
      ...DEFAULT_CARD_SETTINGS.footer,
      ...((parsedYaml.footer as Partial<CardSettings["footer"]>) ?? {}),
    },
    safeMargins: {
      ...DEFAULT_CARD_SETTINGS.safeMargins,
      ...((parsedYaml.safeMargins as Partial<CardSettings["safeMargins"]>) ?? {}),
    },
    background: {
      ...DEFAULT_CARD_SETTINGS.background,
      ...((parsedYaml.background as Partial<CardSettings["background"]>) ?? {}),
      gradient:
        (parsedYaml.background as CardSettings["background"])?.gradient ??
        DEFAULT_CARD_SETTINGS.background.gradient,
    },
    exportOptions: mergeExportOptions(
      parsedYaml.exportOptions as Partial<ExportOptions> | undefined,
    ),
  };

  // Split body on raw \n---\n BEFORE any markdownToHtml conversion
  // This prevents marked from converting --- into <hr> tags
  const rawSlides = body.split("\n---\n");

  const slides: SlideData[] = rawSlides.map((slideRaw) => {
    const trimmed = slideRaw.trim();

    // Check for per-slide overrides comment at the start
    // Format: <!-- card: {"key":"value"} -->
    let overrides: SlideOverrides | undefined;
    let contentMd = trimmed;

    const overrideMatch = trimmed.match(/^<!--\s*card:\s*(\{[\s\S]*?\})\s*-->/);
    if (overrideMatch) {
      try {
        overrides = JSON.parse(overrideMatch[1]!) as SlideOverrides;
      } catch {
        overrides = undefined;
      }
      // Remove the override comment from the content
      contentMd = trimmed.slice(overrideMatch[0].length).trim();
    }

    const html = markdownToHtml(contentMd);

    const slide: SlideData = {
      id: crypto.randomUUID(),
      content: html,
    };
    if (overrides !== undefined) {
      slide.overrides = overrides;
    }
    return slide;
  });

  // Ensure at least one slide exists
  if (slides.length === 0) {
    slides.push({ id: crypto.randomUUID(), content: "" });
  }

  return { settings, slides, others: otherEntries(parsedYaml) };
}

// --- Serialization ---

export function serializeCardDocument(doc: CardDocument): string {
  const { settings, slides, others } = doc;

  // Build YAML frontmatter with explicit field list
  const frontmatterObj = {
    cardMode: settings.cardMode,
    aspectRatio: settings.aspectRatio,
    background: settings.background,
    fonts: settings.fonts,
    fontSize: settings.fontSize,
    fontSizeMin: settings.fontSizeMin,
    spacing: settings.spacing,
    alignment: settings.alignment,
    pageNumber: settings.pageNumber,
    header: settings.header,
    footer: settings.footer,
    safeMargins: settings.safeMargins,
    exportOptions: settings.exportOptions,
    ...others,
  };

  const frontmatter = stringify(frontmatterObj);

  // Serialize each slide
  const serializedSlides = slides.map((slide) => {
    const md = htmlToMarkdown(slide.content);

    if (slide.overrides && Object.keys(slide.overrides).length > 0) {
      return `<!-- card: ${JSON.stringify(slide.overrides)} -->\n\n${md}`;
    }
    return md;
  });

  const slidesText = serializedSlides.join("\n\n---\n\n");

  // Add extra newlines around frontmatter to prevent markdown parsers
  // from incorrectly rendering it as a Setext H2 when opened in HTML mode.
  return `---\n\n${frontmatter}\n---\n\n${slidesText}`;
}

// --- Exit ---

function cardSlidesToHtml(slides: SlideData[]): string {
  // Round-trip through markdown normalizes TipTap-internal HTML for the standard editor
  const markdownParts = slides.map((slide) => htmlToMarkdown(slide.content));
  const joinedMd = markdownParts.join("\n\n---\n\n");
  return markdownToHtml(joinedMd);
}

// --- Smart transition (auto-pagination by overflow) ---

import { LINE_HEIGHT_VALUES, PARAGRAPH_GAP_VALUES } from "./types";
import { getCardDimensions } from "./card-layout";
import type { CardZoneOptions } from "./card-layout";

export { getCardDimensions } from "./card-layout";

/** Split markdown on blank lines. Fenced code blocks are not treated specially (known limitation). */
export function splitMarkdownIntoParagraphBlocks(md: string): string[] {
  const normalized = md.replace(/\r\n/g, "\n").trim();
  if (!normalized) return [];
  return normalized
    .split(/\n\n+/)
    .map((p) => p.trim())
    .filter(Boolean);
}

/**
 * Measures HTML content height in a simulated card environment.
 * The measurement container replicates the card-zone-text styling.
 */
export function measureContentHeight(
  html: string,
  width: number,
  fontSize: number,
  lineHeight: number,
  paragraphGap: number,
  fontFamily: string
): number {
  if (typeof document === "undefined") return 0;

  // Crea un wrapper con la classe .card-zone-text per abbinare le regole CSS delle card reali.
  // Misuriamo alla scala di riferimento (--card-unit: 1px), la stessa a cui sono
  // espressi i margini di sicurezza e le dimensioni restituite da getCardDimensions.
  const wrapper = document.createElement("div");
  wrapper.className = "card-zone-text";
  wrapper.style.position = "absolute";
  wrapper.style.visibility = "hidden";
  wrapper.style.width = `${width}px`;
  wrapper.style.fontSize = `${fontSize}px`;
  wrapper.style.lineHeight = String(lineHeight);
  wrapper.style.fontFamily = fontFamily;
  wrapper.style.setProperty("--card-unit", "1px");
  wrapper.style.setProperty("--card-font-size", String(fontSize));
  wrapper.style.setProperty("--card-paragraph-gap", String(paragraphGap));

  const container = document.createElement("div");
  container.className = "tiptap ProseMirror";
  container.style.setProperty("padding-bottom", "0", "important"); // Forza a 0 sovrascrivendo il 50vh globale
  container.innerHTML = html;

  wrapper.appendChild(container);
  document.body.appendChild(wrapper);
  const height = wrapper.offsetHeight;
  document.body.removeChild(wrapper);
  return height;
}

/**
 * Split a markdown paragraph into sentences for sub-paragraph pagination.
 * Splits on sentence-ending punctuation followed by a space.
 */
function splitIntoSentences(text: string): string[] {
  // Split on sentence boundaries: period, question mark, exclamation mark followed by space
  const parts = text.split(/(?<=[.?!])\s+/);
  return parts.filter(Boolean);
}

/**
 * Effective lower bound for the auto-shrink: never above the base font size,
 * never below 1px (a zero or negative minimum would make the search meaningless).
 */
function effectiveMinFontSize(settings: CardSettings): number {
  const min = Number.isFinite(settings.fontSizeMin) ? settings.fontSizeMin : 7;
  return Math.max(1, Math.min(min, settings.fontSize));
}

/** True when `html` fits the card's text area at the given font size. */
export function contentFitsAtFontSize(
  html: string,
  settings: CardSettings,
  fontSize: number,
  opts: CardZoneOptions = {},
): boolean {
  const { availableWidth, availableHeight } = getCardDimensions(settings, opts);
  const height = measureContentHeight(
    html,
    availableWidth,
    fontSize,
    LINE_HEIGHT_VALUES[settings.spacing.lineHeight],
    PARAGRAPH_GAP_VALUES[settings.spacing.paragraphGap],
    settings.fonts.body,
  );
  return height <= availableHeight;
}

/**
 * Largest font size, between `fontSizeMin` and `fontSize`, at which the content
 * still fits inside the card's safe area.
 *
 * - `null` — the content already fits at the full `settings.fontSize`, so no
 *   per-slide override is needed.
 * - otherwise the size to apply, always within `[fontSizeMin, fontSize]`.
 *   When even `fontSizeMin` overflows, `fontSizeMin` is returned (the caller
 *   can detect that case with `contentFitsAtFontSize`).
 */
export function findBestFontSizeForContent(
  html: string,
  settings: CardSettings,
  opts: CardZoneOptions = {},
): number | null {
  const { availableWidth, availableHeight } = getCardDimensions(settings, opts);
  const lineHeight = LINE_HEIGHT_VALUES[settings.spacing.lineHeight];
  const paragraphGap = PARAGRAPH_GAP_VALUES[settings.spacing.paragraphGap];

  const measure = (fontSize: number) =>
    measureContentHeight(
      html, availableWidth, fontSize, lineHeight, paragraphGap, settings.fonts.body
    );

  if (measure(settings.fontSize) <= availableHeight) return null; // Fits at full size

  const min = effectiveMinFontSize(settings);
  // The minimum is the last resort: if not even that fits there is nothing to
  // search for, and returning it keeps the text as small as we are allowed to
  // make it rather than letting it spill out of the card.
  if (measure(min) > availableHeight) return min;

  // Binary search for the largest fontSize that still fits, i.e. shrink the
  // text by the smallest amount that avoids the overflow.
  let lo = min;         // always fits
  let hi = settings.fontSize; // never fits

  while (hi - lo > 0.25) {
    const mid = (lo + hi) / 2;
    if (measure(mid) <= availableHeight) {
      lo = mid; // Try a larger font size
    } else {
      hi = mid; // Need a smaller font size
    }
  }

  // Round down to a whole px, but never below the allowed minimum.
  return Math.max(min, Math.floor(lo));
}

/**
 * Auto-paginate a list of markdown blocks into slides that fit the card height.
 * Font size is auto-shrunk to fontSizeMin before creating new slides.
 * If a single paragraph exceeds the card height even at fontSizeMin, it is split at sentence boundaries.
 */
function paginateBlocks(
  blocks: string[],
  settings: CardSettings
): SlideData[] {
  if (blocks.length === 0) {
    return [{ id: crypto.randomUUID(), content: "" }];
  }

  const { availableWidth, availableHeight } = getCardDimensions(settings);
  const lineHeight = LINE_HEIGHT_VALUES[settings.spacing.lineHeight];
  const paragraphGap = PARAGRAPH_GAP_VALUES[settings.spacing.paragraphGap];

  const slides: SlideData[] = [];
  let currentSlideBlocks: string[] = [];

  const measureBlocks = (testBlocks: string[], fontSize: number = settings.fontSize): number => {
    const testHtml = markdownToHtml(testBlocks.join("\n\n"));
    return measureContentHeight(
      testHtml,
      availableWidth,
      fontSize,
      lineHeight,
      paragraphGap,
      settings.fonts.body
    );
  };

  const flushSlide = () => {
    if (currentSlideBlocks.length > 0) {
      slides.push({
        id: crypto.randomUUID(),
        content: markdownToHtml(currentSlideBlocks.join("\n\n")),
      });
      currentSlideBlocks = [];
    }
  };

  for (const block of blocks) {
    const testBlocks = [...currentSlideBlocks, block];
    const measuredHeight = measureBlocks(testBlocks);

    if (measuredHeight > availableHeight && currentSlideBlocks.length > 0) {
      // Adding this block causes overflow — flush current slide first
      flushSlide();

      // Now check if this block alone fits in an empty card
      const soloHeight = measureBlocks([block]);
      if (soloHeight > availableHeight) {
        // Block too tall for a single card — split at sentence boundaries
        const sentences = splitIntoSentences(block);
        let sentenceBuffer: string[] = [];

        for (const sentence of sentences) {
          const testSentences = [...sentenceBuffer, sentence];
          const testBlock = testSentences.join(" ");
          const h = measureBlocks([testBlock]);

          if (h > availableHeight && sentenceBuffer.length > 0) {
            // Flush current sentences as a card
            currentSlideBlocks.push(sentenceBuffer.join(" "));
            flushSlide();
            sentenceBuffer = [sentence];
          } else {
            sentenceBuffer.push(sentence);
          }
        }
        // Remaining sentences become the start of the next card
        if (sentenceBuffer.length > 0) {
          currentSlideBlocks.push(sentenceBuffer.join(" "));
        }
      } else {
        // Block fits alone — start a new slide with it
        currentSlideBlocks.push(block);
      }
    } else if (measuredHeight > availableHeight && currentSlideBlocks.length === 0) {
      // Single block in empty slide that overflows — split at sentences
      const sentences = splitIntoSentences(block);
      let sentenceBuffer: string[] = [];

      for (const sentence of sentences) {
        const testSentences = [...sentenceBuffer, sentence];
        const testBlock = testSentences.join(" ");
        const h = measureBlocks([testBlock]);

        if (h > availableHeight && sentenceBuffer.length > 0) {
          currentSlideBlocks.push(sentenceBuffer.join(" "));
          flushSlide();
          sentenceBuffer = [sentence];
        } else {
          sentenceBuffer.push(sentence);
        }
      }
      if (sentenceBuffer.length > 0) {
        currentSlideBlocks.push(sentenceBuffer.join(" "));
      }
    } else {
      // Fits — add to current slide
      currentSlideBlocks.push(block);
    }
  }

  flushSlide();

  if (slides.length === 0) {
    slides.push({ id: crypto.randomUUID(), content: "" });
  }

  // Auto-shrink: per ogni slide che sfora, riduciamo il font (fino a fontSizeMin)
  // invece di lasciare il testo uscire dai margini. Solo se nemmeno il minimo
  // basta si splitta a frasi.
  const minFontSize = effectiveMinFontSize(settings);

  /** Divide il contenuto in blocchi di frasi che entrano al font minimo. */
  const splitContentAtMinFontSize = (html: string): string[] => {
    const sentences = splitIntoSentences(htmlToMarkdown(html));
    if (sentences.length <= 1) return [];

    const parts: string[] = [];
    let buffer: string[] = [];

    for (const sentence of sentences) {
      const testHtml = markdownToHtml([...buffer, sentence].join(" "));
      const h = measureContentHeight(
        testHtml, availableWidth, minFontSize, lineHeight, paragraphGap, settings.fonts.body
      );
      if (h > availableHeight && buffer.length > 0) {
        parts.push(markdownToHtml(buffer.join(" ")));
        buffer = [sentence];
      } else {
        buffer.push(sentence);
      }
    }
    if (buffer.length > 0) parts.push(markdownToHtml(buffer.join(" ")));
    return parts;
  };

  const withFontSize = (slide: SlideData, fontSize: number | null): SlideData =>
    fontSize === null ? slide : { ...slide, overrides: { ...slide.overrides, fontSize } };

  const fitted: SlideData[] = [];

  for (const slide of slides) {
    const bestFontSize = findBestFontSizeForContent(slide.content, settings);

    if (bestFontSize === null || contentFitsAtFontSize(slide.content, settings, bestFontSize)) {
      // Entra così com'è, oppure entra rimpicciolendo il testo
      fitted.push(withFontSize(slide, bestFontSize));
      continue;
    }

    // Nemmeno a fontSizeMin il contenuto entra: proviamo a splittare a frasi
    const parts = splitContentAtMinFontSize(slide.content);
    if (parts.length <= 1) {
      // Frase singola troppo lunga: resta al minimo (overflow segnalato visivamente)
      fitted.push(withFontSize(slide, minFontSize));
      continue;
    }

    const { fontSize: _dropped, ...restOverrides } = slide.overrides ?? {};
    for (const part of parts) {
      const partFontSize = findBestFontSizeForContent(part, settings) ?? settings.fontSize;
      fitted.push({
        id: crypto.randomUUID(),
        content: part,
        overrides: { ...restOverrides, fontSize: partFontSize },
      });
    }
  }

  return fitted;
}

/**
 * Build a card document from editor HTML.
 *
 * Strategy:
 * 1. Convert HTML → markdown
 * 2. Split on `---` (hard breaks placed by the user) → sections
 * 3. Within each section, auto-paginate by overflow (auto-shrink font before splitting)
 */
export function buildCardDocumentFromHtmlByParagraphs(
  html: string,
  settings: CardSettings = DEFAULT_CARD_SETTINGS
): CardDocument {
  const md = htmlToMarkdown(html);
  const normalized = md.replace(/\r\n/g, "\n").trim();

  if (!normalized) {
    return {
      settings,
      slides: [{ id: crypto.randomUUID(), content: html }],
    };
  }

  // Step 1: Split on --- (hard breaks) → sections
  const sections = normalized.split(/\n---\n/);

  const allSlides: SlideData[] = [];

  for (const section of sections) {
    // Step 2: Split each section into paragraph blocks
    const blocks = splitMarkdownIntoParagraphBlocks(section);
    // Step 3: Auto-paginate each section independently
    const sectionSlides = paginateBlocks(blocks, settings);
    allSlides.push(...sectionSlides);
  }

  if (allSlides.length === 0) {
    allSlides.push({ id: crypto.randomUUID(), content: "" });
  }

  return { settings, slides: allSlides };
}

/**
 * Re-paginate existing slides with new settings.
 *
 * Merges all slide content back into a single HTML stream,
 * then re-runs the full pagination with the new settings.
 * Used when fontSize, spacing, margins, or aspectRatio change.
 */
export function repaginateSlides(
  slides: SlideData[],
  settings: CardSettings
): SlideData[] {
  // Reunify all slide content into a single markdown string,
  // preserving --- between slides that were originally hard-break separated.
  // Since we can't distinguish hard-break from auto-break after the fact,
  // we merge everything and re-paginate purely by overflow.
  const combinedHtml = slides.map((s) => s.content).join("");
  const doc = buildCardDocumentFromHtmlByParagraphs(combinedHtml, settings);
  return doc.slides;
}

// --- Quick detection ---

export function isCardModeDocument(raw: string): boolean {
  const normalized = raw.replace(/\r\n/g, "\n");
  // Check for frontmatter containing cardMode: true
  const fmMatch = normalized.match(/^---\n([\s\S]*?)\n---/);
  if (!fmMatch) return false;
  return /cardMode:\s*true/.test(fmMatch[1]!);
}

/**
 * Adjusts the font size override of each slide individually to fit the new layout settings,
 * preserving slide boundaries and user-defined card structure.
 */
export function adjustSlidesFontSizeForLayout(
  slides: SlideData[],
  settings: CardSettings
): SlideData[] {
  return slides.map((slide) => {
    const bestFontSize = findBestFontSizeForContent(slide.content, settings, {
      hideHeader: slide.overrides?.hideHeader ?? false,
      hideFooter: slide.overrides?.hideFooter ?? false,
      title: slide.overrides?.title ?? "",
    });
    const newOverrides = bestFontSize !== null
      ? { ...slide.overrides, fontSize: bestFontSize }
      : (() => {
          const { fontSize: _, ...rest } = slide.overrides ?? {};
          return Object.keys(rest).length > 0 ? rest : undefined;
        })();
    return { ...slide, overrides: newOverrides };
  });
}

/** What of the cards stays in the document they become: their texts and where they end, and the look that was chosen. */
function textsAndLook(raw: string): string {
  const { settings, slides } = parseCardDocument(raw);
  return JSON.stringify([settings, cardSlidesToHtml(slides)]);
}

/** The change that makes cards of a tab, whose text is now `html`. */
export function tabWithCards(tab: Tab, html: string, cards: string): Partial<Tab> {
  return {
    content: cards,
    isCardMode: true,
    beforeCards: { content: html, frontmatter: tab.frontmatter, isUnsaved: tab.isUnsaved, cards },
  };
}

/** The change that makes a document of a tab with cards: the one they were made of, if nobody changed them. */
export function documentOfCards(tab: Tab): Partial<Tab> {
  const before = documentBeforeCards(tab);
  if (before) return before;
  const { slides, others } = parseCardDocument(tab.content);
  const frontmatter = tab.frontmatter || frontmatterOfOthers(others);
  return { content: cardSlidesToHtml(slides), isCardMode: false, beforeCards: undefined, isUnsaved: true, ...(frontmatter ? { frontmatter } : {}) };
}

function documentBeforeCards(tab: Tab): Partial<Tab> | null {
  if (!tab.beforeCards) return null;
  const { cards, ...before } = tab.beforeCards;
  if (cards !== tab.content && textsAndLook(cards) !== textsAndLook(tab.content)) return null;
  return { ...before, isUnsaved: before.isUnsaved || tab.isUnsaved, isCardMode: false, beforeCards: undefined };
}
