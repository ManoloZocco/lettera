export type AspectRatio = "1:1" | "3:4" | "4:5" | "9:16" | "16:9";
export type SpacingLevel = "compact" | "normal" | "wide";
export type TextAlignment = "left" | "center" | "right" | "justify";
export type GradientDirection =
  | "to bottom" | "to top" | "to right" | "to left"
  | "to bottom-right" | "to bottom-left" | "to top-right" | "to top-left";
export type PageNumberFormat = "current" | "current/total";
export type PageNumberPosition = "top-left" | "top-right" | "bottom-left" | "bottom-right";
export type ExportFormat = "png" | "jpeg" | "pdf";
export type ExportResolution = "1x" | "2x";
export type WatermarkPosition =
  | "bottom-right"
  | "bottom-left"
  | "top-right"
  | "top-left"
  | "center";

export interface WatermarkOptions {
  enabled: boolean;
  text: string;
  position: WatermarkPosition;
  opacity: number; // 0.1 - 1.0
}

export interface CardBackground {
  type: "solid" | "gradient";
  color: string;
  gradient?: {
    from: string;
    to: string;
    direction: GradientDirection;
  };
}

export interface CardSafeMargins {
  top: number;
  bottom: number;
  left: number;
  right: number;
}

export interface ExportOptions {
  format: ExportFormat;
  resolution: ExportResolution;
  scope: "current" | "all";
  zip: boolean;
  jpegQuality: number; // 0-1, only for JPEG
  watermark: WatermarkOptions;
}

export interface CardSettings {
  cardMode: boolean;
  aspectRatio: AspectRatio;
  background: CardBackground;
  fonts: {
    title: string;
    body: string;
    footer: string;
  };
  fontSize: number;     // in px, independent from global editor fontSize
  fontSizeMin: number;  // in px, minimum before overflow
  spacing: {
    lineHeight: SpacingLevel;
    paragraphGap: SpacingLevel;
  };
  alignment: TextAlignment;
  pageNumber: {
    enabled: boolean;
    format: PageNumberFormat;
    position: PageNumberPosition;
  };
  header: {
    enabled: boolean;
    text: string;
    font: string;
  };
  footer: {
    enabled: boolean;
    text: string;
    font: string;
  };
  safeMargins: CardSafeMargins;
  exportOptions: ExportOptions;
}

export interface SlideOverrides {
  title?: string;
  alignment?: TextAlignment;
  hideHeader?: boolean;
  hideFooter?: boolean;
  bodyFont?: string;
  fontSize?: number;
}

export interface SlideData {
  id: string;
  content: string; // HTML content for TipTap
  overrides?: SlideOverrides;
}

export interface CardDocument {
  settings: CardSettings;
  slides: SlideData[];
  /** What the frontmatter has that is not of the cards, as a title: it goes back in the file as it is. */
  others?: Record<string, unknown>;
}

export interface CardPreset {
  id: string;
  name: string;
  settings: Omit<CardSettings, "cardMode">;
}

// Aspect ratio pixel sizes for export
export const ASPECT_RATIO_SIZES: Record<AspectRatio, { width: number; height: number }> = {
  "1:1": { width: 1080, height: 1080 },
  "3:4": { width: 1080, height: 1440 },
  "4:5": { width: 1080, height: 1350 },
  "9:16": { width: 1080, height: 1920 },
  "16:9": { width: 1920, height: 1080 },
};

// Default safe margins per aspect ratio, in reference px (a card 320 px wide —
// see card-layout.ts). Multiply by 3.375 to read them in 1080 px export pixels.
//
// 9:16 mirrors the Instagram story safe area: ~250 px of the 1920 px height are
// covered at the top (profile row) and at the bottom (reply bar / CTA), and
// ~80 px on each side — i.e. 74 / 74 / 24 / 24 reference px. Nothing important
// should ever sit outside that box.
export const DEFAULT_MARGINS: Record<AspectRatio, CardSafeMargins> = {
  "1:1": { top: 42, bottom: 42, left: 24, right: 24 },
  "3:4": { top: 56, bottom: 56, left: 24, right: 24 },
  "4:5": { top: 52, bottom: 52, left: 24, right: 24 },
  "9:16": { top: 74, bottom: 74, left: 24, right: 24 },
  "16:9": { top: 28, bottom: 28, left: 72, right: 72 },
};

// Spacing value maps
export const LINE_HEIGHT_VALUES: Record<SpacingLevel, number> = {
  compact: 1.2,
  normal: 1.5,
  wide: 1.8,
};

export const PARAGRAPH_GAP_VALUES: Record<SpacingLevel, number> = {
  compact: 8,
  normal: 16,
  wide: 28,
};

export const DEFAULT_CARD_SETTINGS: CardSettings = {
  cardMode: true,
  aspectRatio: "9:16",
  background: { type: "solid", color: "#ffffff" },
  fonts: { title: "Inter", body: "Literata", footer: "Inter" },
  fontSize: 18,
  fontSizeMin: 7,
  spacing: { lineHeight: "normal", paragraphGap: "normal" },
  alignment: "left",
  pageNumber: { enabled: false, format: "current/total", position: "bottom-right" },
  header: { enabled: false, text: "", font: "Inter" },
  footer: { enabled: false, text: "", font: "Inter" },
  safeMargins: { ...DEFAULT_MARGINS["9:16"] },
  exportOptions: {
    format: "png",
    resolution: "2x",
    scope: "current",
    zip: false,
    jpegQuality: 0.9,
    watermark: {
      enabled: false,
      text: "Lettera",
      position: "bottom-right",
      opacity: 0.8,
    },
  },
};

// Background color presets
export const BACKGROUND_PRESETS = [
  { nameKey: "cardSettings.color.white", color: "#ffffff" },
  { nameKey: "cardSettings.color.black", color: "#000000" },
  { nameKey: "cardSettings.color.darkGray", color: "#1a1a1a" },
  { nameKey: "cardSettings.color.lightGray", color: "#f5f5f5" },
  { nameKey: "cardSettings.color.cream", color: "#faf8f0" },
  { nameKey: "cardSettings.color.blue", color: "#e8f0fe" },
  { nameKey: "cardSettings.color.pink", color: "#fde8ef" },
  { nameKey: "cardSettings.color.green", color: "#e6f4ea" },
  { nameKey: "cardSettings.color.yellow", color: "#fef7e0" },
  { nameKey: "cardSettings.color.purple", color: "#f3e8fd" },
];
