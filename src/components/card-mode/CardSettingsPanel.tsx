import { useState, useCallback, useId } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "@/stores/app-store";
import {
  ChevronDown,
  ChevronRight,
  AlignLeft,
  AlignCenter,
  AlignRight,
  AlignJustify,
  Trash2,
  RotateCcw,
  Save,
  Check,
  Settings2,
} from "lucide-react";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { cn } from "@/lib/utils";
import type {
  CardSettings,
  AspectRatio,
  SpacingLevel,
  TextAlignment,
  GradientDirection,
  PageNumberFormat,
  PageNumberPosition,
  CardSafeMargins,
  ExportFormat,
  WatermarkPosition,
} from "./types";
import { ASPECT_RATIO_SIZES, DEFAULT_MARGINS, BACKGROUND_PRESETS } from "./types";
import { CARD_REF_WIDTH, cardRefHeight } from "./card-layout";
import { ColorPicker } from "@/components/ui/ColorPicker";
import { Button } from "@/components/ui/Button";
import { Toggle } from "@/components/ui/Toggle";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { NumberStepper } from "@/components/ui/NumberStepper";

// ── Helpers ──────────────────────────────────────────────


const ASPECT_RATIOS: AspectRatio[] = [
  "1:1",
  "3:4",
  "4:5",
  "9:16",
  // "16:9", // Temporarily disabled from UI; keep code support for later re-enable.
];
const FONT_OPTIONS = ["Inter", "Literata", "JetBrains Mono", "Special Elite"];

const GRADIENT_DIRECTION_KEYS: Record<GradientDirection, string> = {
  "to top": "cardSettings.direction.up",
  "to top-right": "cardSettings.direction.upRight",
  "to right": "cardSettings.direction.right",
  "to bottom-right": "cardSettings.direction.downRight",
  "to bottom": "cardSettings.direction.down",
  "to bottom-left": "cardSettings.direction.downLeft",
  "to left": "cardSettings.direction.left",
  "to top-left": "cardSettings.direction.upLeft",
};

const GRADIENT_DIRECTIONS: { value: GradientDirection; label: string }[] = [
  { value: "to top", label: "\u2191" },
  { value: "to top-right", label: "\u2197" },
  { value: "to right", label: "\u2192" },
  { value: "to bottom-right", label: "\u2198" },
  { value: "to bottom", label: "\u2193" },
  { value: "to bottom-left", label: "\u2199" },
  { value: "to left", label: "\u2190" },
  { value: "to top-left", label: "\u2196" },
];

const PAGE_NUMBER_POSITIONS: { value: PageNumberPosition; label: string; tooltipKey: string }[] = [
  { value: "top-left", label: "\u2196", tooltipKey: "cardSettings.position.topLeft" },
  { value: "top-right", label: "\u2197", tooltipKey: "cardSettings.position.topRight" },
  { value: "bottom-left", label: "\u2199", tooltipKey: "cardSettings.position.bottomLeft" },
  { value: "bottom-right", label: "\u2198", tooltipKey: "cardSettings.position.bottomRight" },
];

// Margin presets (Fix #4) — expressed as a factor of the safe area of the
// current aspect ratio, so "normal" on 9:16 is exactly the Instagram story
// safe zone and the other levels stay proportional to it.
const MARGIN_PRESET_FACTORS: Record<SpacingLevel, number> = {
  compact: 0.6,
  normal: 1,
  wide: 1.5,
};

const MARGIN_PRESET_LEVELS: SpacingLevel[] = ["compact", "normal", "wide"];

function marginsForPreset(level: SpacingLevel, aspectRatio: AspectRatio): CardSafeMargins {
  const base = DEFAULT_MARGINS[aspectRatio];
  const factor = MARGIN_PRESET_FACTORS[level];
  return {
    top: Math.round(base.top * factor),
    bottom: Math.round(base.bottom * factor),
    left: Math.round(base.left * factor),
    right: Math.round(base.right * factor),
  };
}

function scaleMarginsForAspectRatio(
  margins: CardSafeMargins,
  from: AspectRatio,
  to: AspectRatio,
): CardSafeMargins {
  const fromSize = ASPECT_RATIO_SIZES[from];
  const toSize = ASPECT_RATIO_SIZES[to];
  if (!fromSize || !toSize) return margins;

  const hScale = toSize.height / fromSize.height;
  const wScale = toSize.width / fromSize.width;

  const clamp = (value: number) => Math.max(0, Math.min(500, Math.round(value)));

  const blend = (a: number, b: number, t: number) => a + (b - a) * t;

  const scaled: CardSafeMargins = {
    top: clamp(margins.top * hScale),
    bottom: clamp(margins.bottom * hScale),
    left: clamp(margins.left * wScale),
    right: clamp(margins.right * wScale),
  };

  // Horizontal cards need a different visual balance:
  // keep text higher and constrain side margins to avoid central drift.
  if (to === "16:9") {
    const target = DEFAULT_MARGINS["16:9"];
    return {
      top: clamp(blend(scaled.top, target.top, 0.65)),
      bottom: clamp(blend(scaled.bottom, target.bottom, 0.65)),
      left: clamp(blend(scaled.left, target.left, 0.65)),
      right: clamp(blend(scaled.right, target.right, 0.65)),
    };
  }

  // Coming back from 16:9 to vertical/square formats: bias to target defaults
  // to avoid carrying over overly wide horizontal side margins.
  if (from === "16:9") {
    const target = DEFAULT_MARGINS[to];
    return {
      top: clamp(blend(scaled.top, target.top, 0.45)),
      bottom: clamp(blend(scaled.bottom, target.bottom, 0.45)),
      left: clamp(blend(scaled.left, target.left, 0.55)),
      right: clamp(blend(scaled.right, target.right, 0.55)),
    };
  }

  return scaled;
}

function closestMarginPreset(
  margins: CardSafeMargins,
  aspectRatio: AspectRatio,
): SpacingLevel | null {
  for (const level of MARGIN_PRESET_LEVELS) {
    const preset = marginsForPreset(level, aspectRatio);
    if (
      preset.top === margins.top &&
      preset.bottom === margins.bottom &&
      preset.left === margins.left &&
      preset.right === margins.right
    ) {
      return level;
    }
  }
  return null;
}

// ── Collapsible Section ──────────────────────────────────

function Section({
  title,
  defaultOpen = true,
  children,
}: {
  title: string;
  defaultOpen?: boolean;
  children: React.ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  const panelId = useId();
  return (
    <div className="border-b border-border/50 last:border-b-0">
      <h3>
        <button
          onClick={() => setOpen(!open)}
          aria-expanded={open}
          aria-controls={panelId}
          className="flex items-center gap-1.5 w-full px-3 py-2 text-xs font-semibold text-foreground hover:bg-foreground/5 transition-colors"
        >
          {open ? <ChevronDown size={12} aria-hidden="true" /> : <ChevronRight size={12} aria-hidden="true" />}
          {title}
        </button>
      </h3>
      {open && <div id={panelId} className="px-3 pb-3 space-y-2.5">{children}</div>}
    </div>
  );
}

// ── Compact Label Row ────────────────────────────────────

function Label({
  text,
  children,
}: {
  text: string;
  children?: React.ReactNode;
}) {
  return (
    <div className="flex items-center justify-between gap-2">
      <span className="text-xs text-muted-foreground shrink-0">{text}</span>
      {children}
    </div>
  );
}

// ── Number stepper, named after what it sets ────────────

function Stepper({
  label,
  ...rest
}: {
  label: string;
  value: number;
  onChange: (v: number) => void;
  min: number;
  max: number;
  step?: number;
}) {
  const { t } = useTranslation();
  return (
    <NumberStepper
      {...rest}
      fieldLabel={label}
      decreaseLabel={t("cardSettings.decrease", { label })}
      increaseLabel={t("cardSettings.increase", { label })}
    />
  );
}

// ── Font Dropdown (a radio menu, with the keyboard and roles of one) ──

function FontSelect({
  value,
  onChange,
  label,
}: {
  value: string;
  onChange: (v: string) => void;
  label: string;
}) {
  const { t } = useTranslation();
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <Button variant="outline" size="md"
          aria-label={`${t("cardSettings.fontFor", { label })}: ${value}`}
          className="w-full justify-between text-xs px-2 py-1.5"
        >
          <span style={{ fontFamily: value }}>{value}</span>
          <ChevronDown size={12} aria-hidden="true" className="text-muted-foreground" />
        </Button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="start"
          sideOffset={4}
          className="z-(--z-popover) min-w-[var(--radix-dropdown-menu-trigger-width)] bg-popover border border-border rounded-sm shadow-lg overflow-hidden"
        >
          <DropdownMenu.RadioGroup value={value} onValueChange={onChange}>
            {FONT_OPTIONS.map((f) => (
              <DropdownMenu.RadioItem
                key={f}
                value={f}
                className={cn(
                  "flex items-center justify-between gap-2 w-full text-left px-2 py-1.5 text-xs cursor-pointer outline-hidden",
                  "text-foreground data-[highlighted]:bg-foreground/10 data-[state=checked]:text-primary data-[state=checked]:font-medium"
                )}
                style={{ fontFamily: f }}
              >
                {f}
                <DropdownMenu.ItemIndicator>
                  <Check size={12} aria-hidden="true" />
                </DropdownMenu.ItemIndicator>
              </DropdownMenu.RadioItem>
            ))}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

// ═══════════════════════════════════════════════════════════
// Main Panel
// ═══════════════════════════════════════════════════════════

interface CardSettingsPanelProps {
  settings: CardSettings;
  onChange: (settings: CardSettings) => void;
}

export function CardSettingsPanel({ settings, onChange }: CardSettingsPanelProps) {
  const { t } = useTranslation();
  const cardPresets = useAppStore((s) => s.cardPresets);
  const addCardPreset = useAppStore((s) => s.addCardPreset);
  const removeCardPreset = useAppStore((s) => s.removeCardPreset);

  // Preset save UI state
  const [presetName, setPresetName] = useState("");
  const [showPresetInput, setShowPresetInput] = useState(false);

  // Fix #4 & #8: Advanced toggles
  const [showAdvancedMargins, setShowAdvancedMargins] = useState(false);
  const [showAdvancedTypo, setShowAdvancedTypo] = useState(false);

  // Patch helper — merges partial updates into settings
  const patch = useCallback(
    (updates: Partial<CardSettings>) => {
      onChange({ ...settings, ...updates });
    },
    [settings, onChange]
  );

  // ── Section 1: Canvas + Margins (Fix #5: merged) ────────

  const spacingLabels: Record<SpacingLevel, string> = {
    compact: t("cardSettings.compact", "Compact"),
    normal: t("cardSettings.normal", "Normal"),
    wide: t("cardSettings.wide", "Wide"),
  };

  const currentMarginPreset = closestMarginPreset(
    settings.safeMargins,
    settings.aspectRatio,
  );

  // A margin can never eat more than 40% of the card on its axis, otherwise
  // there would be no usable text area left inside the safe zone.
  const marginMax = (key: keyof CardSafeMargins) =>
    Math.round(
      0.4 *
        (key === "left" || key === "right"
          ? CARD_REF_WIDTH
          : cardRefHeight(settings.aspectRatio)),
    );

  const marginFields: { key: keyof CardSafeMargins; label: string }[] = [
    { key: "top", label: t("cardSettings.top", "Top") },
    { key: "bottom", label: t("cardSettings.bottom", "Bottom") },
    { key: "left", label: t("cardSettings.left", "Left") },
    { key: "right", label: t("cardSettings.right", "Right") },
  ];

  const canvasSection = (
    <Section title={t("cardSettings.canvas", "Canvas")} defaultOpen>
      {/* Aspect Ratio */}
      <Label text={t("cardSettings.aspectRatio", "Aspect ratio")}>
        <div role="group" aria-label={t("cardSettings.aspectRatio", "Aspect ratio")} className="flex gap-1">
          {ASPECT_RATIOS.map((ratio) => (
            <button
              key={ratio}
              onClick={() => {
                if (ratio === settings.aspectRatio) return;
                // Margins sitting on a preset (e.g. the story safe area) move
                // to the same preset of the new format; custom ones are scaled.
                const preset = currentMarginPreset;
                patch({
                  aspectRatio: ratio,
                  safeMargins: preset
                    ? marginsForPreset(preset, ratio)
                    : scaleMarginsForAspectRatio(
                        settings.safeMargins,
                        settings.aspectRatio,
                        ratio,
                      ),
                });
              }}
              aria-pressed={settings.aspectRatio === ratio}
              className={cn(
                "px-2 py-1 text-caption rounded-sm transition-colors",
                settings.aspectRatio === ratio
                  ? "bg-primary text-primary-foreground font-medium"
                  : "bg-foreground/5 text-muted-foreground hover:text-foreground"
              )}
            >
              {ratio}
            </button>
          ))}
        </div>
      </Label>

      {/* Background — Fix #10: label separates presets from custom picker */}
      <div className="space-y-1.5">
        <Label text={t("cardSettings.background", "Background")} />
        <div className="flex flex-wrap gap-1.5 items-center">
          {BACKGROUND_PRESETS.map((preset) => (
            <button
              key={preset.color}
              onClick={() =>
                patch({
                  background: { ...settings.background, color: preset.color },
                })
              }
              title={t(preset.nameKey)}
              aria-label={t(preset.nameKey)}
              aria-pressed={
                settings.background.type === "solid" &&
                settings.background.color === preset.color
              }
              className={cn(
                "w-6 h-6 rounded-full border-2 transition-all shrink-0",
                settings.background.type === "solid" &&
                  settings.background.color === preset.color
                  ? "border-primary scale-110"
                  : "border-border hover:border-foreground/30"
              )}
              style={{ backgroundColor: preset.color }}
            />
          ))}
        </div>
        <div className="relative flex items-center gap-2">
          <span className="text-caption text-muted-foreground">
            {t("cardSettings.custom", "Custom")}
          </span>
          <ColorPicker
            label={t("cardSettings.background", "Background")}
            value={settings.background.color}
            onChange={(color) =>
              patch({
                background: { ...settings.background, color },
              })
            }
          />
        </div>
      </div>

      {/* Gradient Toggle */}
      <Label text={t("cardSettings.gradient", "Gradient")}>
        <Toggle
          label={t("cardSettings.gradient", "Gradient")}
          checked={settings.background.type === "gradient"}
          onChange={(on) => {
            if (on) {
              patch({
                background: {
                  type: "gradient",
                  color: settings.background.color,
                  gradient: settings.background.gradient ?? {
                    from: settings.background.color,
                    to: "#000000",
                    direction: "to bottom",
                  },
                },
              });
            } else {
              patch({
                background: {
                  type: "solid",
                  color: settings.background.color,
                },
              });
            }
          }}
        />
      </Label>

      {/* Gradient controls — Fix #9: tooltips on direction arrows */}
      {settings.background.type === "gradient" && settings.background.gradient && (
        <div className="space-y-2 pl-1">
          <div className="relative flex items-center gap-2">
            <span className="text-caption text-muted-foreground w-8">
              {t("cardSettings.from", "From")}
            </span>
            <ColorPicker
              label={t("cardSettings.from", "From")}
              value={settings.background.gradient.from}
              onChange={(color) =>
                patch({
                  background: {
                    ...settings.background,
                    gradient: {
                      ...settings.background.gradient!,
                      from: color,
                    },
                  },
                })
              }
            />
            <span className="text-caption text-muted-foreground w-5">
              {t("cardSettings.to", "To")}
            </span>
            <ColorPicker
              label={t("cardSettings.to", "To")}
              value={settings.background.gradient.to}
              onChange={(color) =>
                patch({
                  background: {
                    ...settings.background,
                    gradient: {
                      ...settings.background.gradient!,
                      to: color,
                    },
                  },
                })
              }
            />
          </div>
          <div role="group" aria-label={t("cardSettings.gradientDirection")} className="flex flex-wrap gap-1">
            {GRADIENT_DIRECTIONS.map((dir) => (
              <button
                key={dir.value}
                onClick={() =>
                  patch({
                    background: {
                      ...settings.background,
                      gradient: {
                        ...settings.background.gradient!,
                        direction: dir.value,
                      },
                    },
                  })
                }
                title={t(GRADIENT_DIRECTION_KEYS[dir.value])}
                aria-label={t(GRADIENT_DIRECTION_KEYS[dir.value])}
                aria-pressed={settings.background.gradient?.direction === dir.value}
                className={cn(
                  "w-6 h-6 text-caption rounded-sm flex items-center justify-center transition-colors",
                  settings.background.gradient?.direction === dir.value
                    ? "bg-primary text-primary-foreground"
                    : "bg-foreground/5 text-muted-foreground hover:text-foreground"
                )}
              >
                <span aria-hidden="true">{dir.label}</span>
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Padding / Margins — Fix #4: simple 3-level picker + advanced toggle */}
      <Label text={t("cardSettings.padding", "Padding")} />
      <SegmentedControl fill
        label={t("cardSettings.padding", "Padding")}
        options={MARGIN_PRESET_LEVELS.map((level) => ({
          value: level,
          label: spacingLabels[level],
        }))}
        value={currentMarginPreset}
        onChange={(v) =>
          patch({ safeMargins: marginsForPreset(v, settings.aspectRatio) })
        }
      />
      <button
        onClick={() => setShowAdvancedMargins((v) => !v)}
        aria-expanded={showAdvancedMargins}
        className="flex items-center gap-1 text-caption text-muted-foreground hover:text-foreground transition-colors"
      >
        <Settings2 size={10} aria-hidden="true" />
        {t("cardSettings.advanced", "Advanced")}
      </button>
      {showAdvancedMargins && (
        <div className="space-y-2">
          <div className="grid grid-cols-2 gap-2">
            {marginFields.map(({ key, label }) => (
              <div key={key} className="flex items-center gap-1.5">
                <span className="text-caption text-muted-foreground w-10 shrink-0">
                  {label}
                </span>
                <input
                  type="number"
                  value={settings.safeMargins[key]}
                  aria-label={`${t("cardSettings.padding", "Padding")}: ${label}`}
                  min={0}
                  max={marginMax(key)}
                  onChange={(e) => {
                    const n = parseInt(e.target.value);
                    if (!isNaN(n))
                      patch({
                        safeMargins: {
                          ...settings.safeMargins,
                          [key]: Math.max(0, Math.min(marginMax(key), n)),
                        },
                      });
                  }}
                  className="w-full text-xs bg-foreground/5 border border-control rounded-sm px-2 py-0.5 text-foreground tabular-nums [appearance:textfield] [&::-webkit-inner-spin-button]:appearance-none [&::-webkit-outer-spin-button]:appearance-none"
                />
              </div>
            ))}
          </div>
          <button
            onClick={() =>
              patch({ safeMargins: { ...DEFAULT_MARGINS[settings.aspectRatio] } })
            }
            className="flex items-center gap-1 text-caption text-muted-foreground hover:text-foreground transition-colors"
          >
            <RotateCcw size={10} aria-hidden="true" />
            {t("cardSettings.resetDefaults", "Reset to defaults")}
          </button>
        </div>
      )}
    </Section>
  );

  // ── Section 2: Typography (Fix #2, #3, #8) ────────────

  const spacingOptions: { value: SpacingLevel; label: string }[] = [
    { value: "compact", label: spacingLabels.compact },
    { value: "normal", label: spacingLabels.normal },
    { value: "wide", label: spacingLabels.wide },
  ];

  const alignmentOptions: {
    value: TextAlignment;
    icon: React.ElementType;
  }[] = [
    { value: "left", icon: AlignLeft },
    { value: "center", icon: AlignCenter },
    { value: "right", icon: AlignRight },
    { value: "justify", icon: AlignJustify },
  ];

  const typographySection = (
    <Section title={t("cardSettings.typography", "Typography")} defaultOpen>
      {/* Font Size */}
      <Label text={t("cardSettings.fontSize", "Font size")}>
        <Stepper
          label={t("cardSettings.fontSize", "Font size")}
          value={settings.fontSize}
          onChange={(v) => patch({ fontSize: v })}
          min={7}
          max={48}
        />
      </Label>

      {/* Body font — the main font control */}
      <Label text={t("cardSettings.bodyFont", "Body font")} />
      <FontSelect
        label={t("cardSettings.bodyFont", "Body font")}
        value={settings.fonts.body}
        onChange={(v) => patch({ fonts: { ...settings.fonts, body: v } })}
      />

      {/* Line height */}
      <Label text={t("cardSettings.lineHeight", "Line height")} />
      <SegmentedControl fill
        label={t("cardSettings.lineHeight", "Line height")}
        options={spacingOptions}
        value={settings.spacing.lineHeight}
        onChange={(v) => patch({ spacing: { ...settings.spacing, lineHeight: v } })}
      />

      {/* Paragraph gap */}
      <Label text={t("cardSettings.paragraphGap", "Paragraph gap")} />
      <SegmentedControl fill
        label={t("cardSettings.paragraphGap", "Paragraph gap")}
        options={spacingOptions}
        value={settings.spacing.paragraphGap}
        onChange={(v) => patch({ spacing: { ...settings.spacing, paragraphGap: v } })}
      />

      {/* Alignment */}
      <Label text={t("cardSettings.alignment", "Alignment")} />
      <div role="group" aria-label={t("cardSettings.alignment", "Alignment")} className="flex gap-1">
        {alignmentOptions.map(({ value, icon: Icon }) => (
          <button
            key={value}
            onClick={() => patch({ alignment: value })}
            aria-pressed={settings.alignment === value}
            aria-label={t(`cardSettings.alignment.${value}`)}
            title={t(`cardSettings.alignment.${value}`)}
            className={cn(
              "p-1.5 rounded-sm transition-colors",
              settings.alignment === value
                ? "bg-primary text-primary-foreground"
                : "bg-foreground/5 text-muted-foreground hover:text-foreground"
            )}
          >
            <Icon size={14} aria-hidden="true" />
          </button>
        ))}
      </div>

      {/* Fix #8: Min font size behind Advanced toggle */}
      <button
        onClick={() => setShowAdvancedTypo((v) => !v)}
        aria-expanded={showAdvancedTypo}
        className="flex items-center gap-1 text-caption text-muted-foreground hover:text-foreground transition-colors"
      >
        <Settings2 size={10} aria-hidden="true" />
        {t("cardSettings.advanced", "Advanced")}
      </button>
      {showAdvancedTypo && (
        <div className="space-y-2.5">
          <Label text={t("cardSettings.minFontSize", "Min font size")}>
            <Stepper
              label={t("cardSettings.minFontSize", "Min font size")}
              value={settings.fontSizeMin}
              onChange={(v) => patch({ fontSizeMin: v })}
              min={5}
              max={settings.fontSize}
            />
          </Label>
        </div>
      )}
    </Section>
  );

  // ── Section 3: Elements (Fix #2: no duplicate font selectors) ──

  const elementsSection = (
    <Section title={t("cardSettings.elements", "Elements")} defaultOpen={false}>
      {/* Header */}
      <Label text={t("cardSettings.header", "Header")}>
        <Toggle
          label={t("cardSettings.header", "Header")}
          checked={settings.header.enabled}
          onChange={(v) =>
            patch({ header: { ...settings.header, enabled: v } })
          }
        />
      </Label>
      {settings.header.enabled && (
        <div className="space-y-1.5 pl-1">
          <input
            type="text"
            value={settings.header.text}
            onChange={(e) =>
              patch({ header: { ...settings.header, text: e.target.value } })
            }
            placeholder={t("cardSettings.headerPlaceholder", "Header text...")}
            aria-label={t("cardSettings.headerText")}
            className="w-full text-xs bg-foreground/5 border border-control rounded-sm px-2 py-1 text-foreground placeholder:text-muted-foreground"
          />
          <Label text={t("cardSettings.headerFont", "Font")}>
            <span className="text-caption text-muted-foreground" style={{ fontFamily: settings.header.font }}>
              {settings.header.font}
            </span>
          </Label>
          <FontSelect
            label={t("cardSettings.header", "Header")}
            value={settings.header.font}
            onChange={(v) =>
              patch({
                header: { ...settings.header, font: v },
                fonts: { ...settings.fonts, title: v },
              })
            }
          />
        </div>
      )}

      {/* Footer */}
      <Label text={t("cardSettings.footer", "Footer")}>
        <Toggle
          label={t("cardSettings.footer", "Footer")}
          checked={settings.footer.enabled}
          onChange={(v) =>
            patch({ footer: { ...settings.footer, enabled: v } })
          }
        />
      </Label>
      {settings.footer.enabled && (
        <div className="space-y-1.5 pl-1">
          <input
            type="text"
            value={settings.footer.text}
            onChange={(e) =>
              patch({ footer: { ...settings.footer, text: e.target.value } })
            }
            placeholder={t("cardSettings.footerPlaceholder", "Footer text...")}
            aria-label={t("cardSettings.footerText")}
            className="w-full text-xs bg-foreground/5 border border-control rounded-sm px-2 py-1 text-foreground placeholder:text-muted-foreground"
          />
          <FontSelect
            label={t("cardSettings.footer", "Footer")}
            value={settings.footer.font}
            onChange={(v) =>
              patch({
                footer: { ...settings.footer, font: v },
                fonts: { ...settings.fonts, footer: v },
              })
            }
          />
        </div>
      )}

      {/* Page numbers */}
      <Label text={t("cardSettings.pageNumbers", "Page numbers")}>
        <Toggle
          label={t("cardSettings.pageNumbers", "Page numbers")}
          checked={settings.pageNumber.enabled}
          onChange={(v) =>
            patch({ pageNumber: { ...settings.pageNumber, enabled: v } })
          }
        />
      </Label>
      {settings.pageNumber.enabled && (
        <div className="space-y-2 pl-1">
          {/* Format */}
          <div className="flex items-center gap-2">
            <span className="text-caption text-muted-foreground">
              {t("cardSettings.format", "Format")}
            </span>
            <div role="group" aria-label={t("cardSettings.format", "Format")} className="flex bg-foreground/5 rounded-sm p-0.5">
              {(
                [
                  { value: "current" as PageNumberFormat, label: "3" },
                  { value: "current/total" as PageNumberFormat, label: "3/7" },
                ] as const
              ).map((opt) => (
                <button
                  key={opt.value}
                  onClick={() =>
                    patch({
                      pageNumber: {
                        ...settings.pageNumber,
                        format: opt.value,
                      },
                    })
                  }
                  aria-pressed={settings.pageNumber.format === opt.value}
                  className={cn(
                    "px-2 py-1 text-caption rounded-sm transition-colors",
                    settings.pageNumber.format === opt.value
                      ? "bg-primary text-primary-foreground font-medium"
                      : "text-muted-foreground hover:text-foreground"
                  )}
                >
                  {opt.label}
                </button>
              ))}
            </div>
          </div>

          {/* Position */}
          <div className="flex items-center gap-2">
            <span className="text-caption text-muted-foreground">
              {t("cardSettings.position", "Position")}
            </span>
            <div role="group" aria-label={t("cardSettings.position", "Position")} className="grid grid-cols-4 gap-1">
              {PAGE_NUMBER_POSITIONS.map((pos) => (
                <button
                  key={pos.value}
                  onClick={() =>
                    patch({
                      pageNumber: {
                        ...settings.pageNumber,
                        position: pos.value,
                      },
                    })
                  }
                  title={t(pos.tooltipKey)}
                  aria-label={t(pos.tooltipKey)}
                  aria-pressed={settings.pageNumber.position === pos.value}
                  className={cn(
                    "w-6 h-6 text-caption rounded-sm flex items-center justify-center transition-colors",
                    settings.pageNumber.position === pos.value
                      ? "bg-primary text-primary-foreground"
                      : "bg-foreground/5 text-muted-foreground hover:text-foreground"
                  )}
                >
                  <span aria-hidden="true">{pos.label}</span>
                </button>
              ))}
            </div>
          </div>
        </div>
      )}
    </Section>
  );

  // ── Section: Export (format + watermark) ────────────────

  const exportOpts = settings.exportOptions;
  const watermark = exportOpts.watermark;

  const patchExport = (partial: Partial<typeof exportOpts>) => {
    patch({ exportOptions: { ...exportOpts, ...partial } });
  };

  const patchWatermark = (partial: Partial<typeof watermark>) => {
    patchExport({ watermark: { ...watermark, ...partial } });
  };

  const formatLabels: Record<ExportFormat, string> = {
    png: "PNG",
    jpeg: "JPEG",
    pdf: t("cardMode.export.pdf", "PDF"),
  };

  const watermarkPositionLabels: Record<WatermarkPosition, string> = {
    "bottom-right": t("cardMode.watermark.position.bottomRight", "Bottom right"),
    "bottom-left": t("cardMode.watermark.position.bottomLeft", "Bottom left"),
    "top-right": t("cardMode.watermark.position.topRight", "Top right"),
    "top-left": t("cardMode.watermark.position.topLeft", "Top left"),
    center: t("cardMode.watermark.position.center", "Center"),
  };

  const exportSection = (
    <Section title={t("cardSettings.export", "Export")} defaultOpen={false}>
      {/* Format: PNG / JPEG / PDF */}
      <Label text={t("cardMode.exportFormat", "Format")} />
      <div role="group" aria-label={t("cardMode.exportFormat", "Format")} className="flex bg-foreground/5 rounded-sm p-0.5">
        {(["png", "jpeg", "pdf"] as ExportFormat[]).map((fmt) => (
          <button
            key={fmt}
            onClick={() => patchExport({ format: fmt })}
            aria-pressed={exportOpts.format === fmt}
            className={cn(
              "flex-1 px-2 py-1 text-caption rounded-md transition-colors",
              exportOpts.format === fmt
                ? "bg-primary text-primary-foreground font-medium"
                : "text-muted-foreground hover:text-foreground"
            )}
          >
            {formatLabels[fmt]}
          </button>
        ))}
      </div>

      {/* ── Watermark ─────────────────────────────────── */}
      <div className="pt-2 mt-1 border-t border-border/50 space-y-2">
        <Label text={t("cardMode.watermark.title", "Watermark")}>
          <Toggle
            label={t("cardMode.watermark.title", "Watermark")}
            checked={watermark.enabled}
            onChange={(v) => patchWatermark({ enabled: v })}
          />
        </Label>

        {watermark.enabled && (
          <div className="space-y-2 pl-1">
            <Label text={t("cardMode.watermark.text", "Text")} />
            <input
              type="text"
              value={watermark.text}
              onChange={(e) => patchWatermark({ text: e.target.value })}
              placeholder={t("app.name", "Lettera")}
              aria-label={t("cardMode.watermark.text", "Text")}
              className="w-full text-xs bg-foreground/5 border border-control rounded-sm px-2 py-1 text-foreground placeholder:text-muted-foreground"
            />

            <Label text={t("cardMode.watermark.position", "Position")} />
            <div role="group" aria-label={t("cardMode.watermark.position", "Position")} className="grid grid-cols-3 gap-1">
              {(
                [
                  "top-left",
                  "top-right",
                  "center",
                  "bottom-left",
                  "bottom-right",
                ] as WatermarkPosition[]
              ).map((pos) => (
                <button
                  key={pos}
                  onClick={() => patchWatermark({ position: pos })}
                  title={watermarkPositionLabels[pos]}
                  aria-pressed={watermark.position === pos}
                  className={cn(
                    "px-1.5 py-1.5 text-caption rounded-sm transition-colors truncate",
                    watermark.position === pos
                      ? "bg-primary text-primary-foreground font-medium"
                      : "bg-foreground/5 text-muted-foreground hover:text-foreground"
                  )}
                >
                  {watermarkPositionLabels[pos]}
                </button>
              ))}
            </div>

            <Label text={t("cardMode.watermark.opacity", "Opacity")}>
              <span className="text-caption text-muted-foreground tabular-nums">
                {Math.round(watermark.opacity * 100)}%
              </span>
            </Label>
            <input
              type="range"
              aria-label={t("cardMode.watermark.opacity", "Opacity")}
              aria-valuetext={`${Math.round(watermark.opacity * 100)}%`}
              min={0.1}
              max={1}
              step={0.05}
              value={watermark.opacity}
              onChange={(e) =>
                patchWatermark({ opacity: parseFloat(e.target.value) })
              }
              className="w-full accent-primary cursor-pointer"
            />
          </div>
        )}
      </div>
    </Section>
  );

  // ── Section 4: Presets (Fix #6) ───────────────────────────

  const handleSavePreset = () => {
    const name = presetName.trim();
    if (!name) return;
    const { cardMode: _, ...rest } = settings;
    addCardPreset({
      id: crypto.randomUUID(),
      name,
      settings: rest,
    });
    setPresetName("");
    setShowPresetInput(false);
  };

  const handleLoadPreset = (presetSettings: Omit<CardSettings, "cardMode">) => {
    onChange({ ...presetSettings, cardMode: true });
  };

  const handleDeletePreset = async (id: string) => {
    try {
      const { ask } = await import("@tauri-apps/plugin-dialog");
      const confirmed = await ask(
        t("cardSettings.deletePresetConfirm", "Delete this preset?"),
        { title: "Lettera", kind: "warning", okLabel: t("common.delete", "Delete"), cancelLabel: t("common.cancel", "Cancel") },
      );
      if (!confirmed) return;
    } catch {
      // Dev mode — fall through without confirm
    }
    removeCardPreset(id);
  };

  const presetsSection = (
    <Section title={t("cardSettings.presets", "Presets")} defaultOpen={false}>
      {/* Save button / inline input */}
      {showPresetInput ? (
        <div className="flex items-center gap-1">
          <input
            type="text"
            value={presetName}
            onChange={(e) => setPresetName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") handleSavePreset();
              if (e.key === "Escape") setShowPresetInput(false);
            }}
            placeholder={t("cardSettings.presetName", "Preset name...")}
            aria-label={t("cardSettings.presetName", "Preset name...")}
            className="flex-1 text-xs bg-foreground/5 border border-control rounded-sm px-2 py-1 text-foreground placeholder:text-muted-foreground"
            // eslint-disable-next-line jsx-a11y/no-autofocus -- the field opens on the user's own action
            autoFocus
          />
          <button
            onClick={handleSavePreset}
            disabled={!presetName.trim()}
            aria-label={t("cardSettings.savePresetConfirm")}
            className="p-1.5 rounded-sm hover:bg-foreground/10 transition-colors text-primary disabled:opacity-40"
          >
            <Check size={14} aria-hidden="true" />
          </button>
        </div>
      ) : (
        <button
          onClick={() => setShowPresetInput(true)}
          className="flex items-center gap-1 text-xs text-muted-foreground hover:text-foreground transition-colors"
        >
          <Save size={12} aria-hidden="true" />
          {t("cardSettings.savePreset", "Save as preset")}
        </button>
      )}

      {/* Preset list */}
      {cardPresets.length === 0 ? (
        <p className="text-caption text-muted-foreground italic">
          {t("cardSettings.noPresets", "No saved presets")}
        </p>
      ) : (
        <div className="space-y-1">
          {cardPresets.map((preset) => (
            <div
              key={preset.id}
              className="flex items-center justify-between gap-1 group"
            >
              <span className="text-xs text-foreground truncate flex-1">
                {preset.name}
              </span>
              <div className="flex items-center gap-0.5 opacity-0 group-hover:opacity-100 focus-within:opacity-100 transition-opacity">
                {/* Fix #6: Check icon instead of Download for "apply" */}
                <Button variant="ghost" size="icon"
                  onClick={() => handleLoadPreset(preset.settings)}
                 
                  aria-label={t("cardSettings.presetApply", { name: preset.name })}
                  title={t("cardSettings.applyPreset", "Apply")}
                >
                  <Check size={12} aria-hidden="true" />
                </Button>
                {/* Fix #6: Delete with confirmation */}
                <Button variant="ghost" size="icon"
                  onClick={() => handleDeletePreset(preset.id)}
                  className="hover:text-destructive"
                  aria-label={t("cardSettings.presetDelete", { name: preset.name })}
                  title={t("cardSettings.deletePreset", "Delete")}
                >
                  <Trash2 size={12} aria-hidden="true" />
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}
    </Section>
  );

  // ── Render (Fix #5: new order — Canvas+Margins, Typography, Elements, Presets)

  return (
    <div
      className="h-full overflow-y-auto bg-background/95 scrollbar-auto-hide"
    >
      <div
        className="px-3 py-2.5 text-xs font-semibold text-muted-foreground border-b border-border tracking-wide"
      >
        {t("cardSettings.title", "Card Settings")}
      </div>
      {canvasSection}
      {typographySection}
      {elementsSection}
      {exportSection}
      {presetsSection}
    </div>
  );
}
