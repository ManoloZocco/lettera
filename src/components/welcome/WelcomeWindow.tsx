import { memo, useCallback, useEffect, useMemo, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { motion } from "@/lib/motion";
import { displayShortcut, resolveKeybindings, type ActionId } from "@/lib/keybindings";
import { useTranslation } from "react-i18next";
import {
  AlignCenter,
  ArrowLeft,
  ArrowRight,
  Check,
  Columns2,
  Command,
  Eye,
  FileDown,
  FileText,
  FolderOpen,
  Keyboard,
  LayoutTemplate,
  Maximize,
  MessageSquareQuote,
  Monitor,
  Pen,
  PenLine,
  Search,
  Timer,
  Wand2,
} from "lucide-react";
import { useAppStore } from "@/stores/app-store";
import type { EditorWidth, SpacingScale } from "@/stores/app-store";
import {
  ALL_THEME_OPTIONS,
  EDITOR_WIDTH_VALUES,
  FONT_FAMILIES,
  LINE_HEIGHT_VALUES,
  PRIMARY_COLORS,
  SPACING_MULTIPLIERS,
  resolveEditorFontCss,
} from "@/lib/themes";
import { usePlatform } from "@/hooks/usePlatform";
import { buildPreviewHtml, countPreview, type PreviewCounts } from "./welcome-preview";
import "./welcome.css";

/* ── Step definitions ─────────────────────────────────────────────── */

type StepId = "hello" | "look" | "type" | "study" | "modes" | "ready";

const STEP_IDS: readonly StepId[] = ["hello", "look", "type", "study", "modes", "ready"];

/** The writing modes, exactly as the status bar models them: one of these at
 *  a time (picking one drops the previous), with Typewriter layered on top. */
type DemoWritingMode = "normal" | "focus" | "dialogue" | "distraction";

const SPRING = { type: "spring" as const, stiffness: 460, damping: 38 };

/** Bundled UI languages, mirroring the Language settings section. */
const BUNDLED_LANGUAGES = [
  { code: "it", name: "Italiano" },
  { code: "en", name: "English" },
];

const WORD_GOALS = [0, 300, 500, 1000];

/* ── Small building blocks ────────────────────────────────────────── */

function Segmented<T extends string | number>({
  id,
  options,
  value,
  onChange,
  label,
  disabled,
}: {
  /** Unique per control — drives the sliding pill's shared layout animation. */
  id: string;
  options: { value: T; label: string; icon?: React.ReactNode }[];
  value: T;
  onChange: (value: T) => void;
  label?: string;
  disabled?: boolean;
}) {
  // A radio group answers to the arrows: they move the choice and the focus, and
  // only the chosen option is a tab stop.
  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const keys = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"];
    if (disabled || !keys.includes(e.key)) return;
    e.preventDefault();
    const index = options.findIndex((o) => o.value === value);
    const last = options.length - 1;
    const next =
      e.key === "Home"
        ? 0
        : e.key === "End"
          ? last
          : e.key === "ArrowLeft" || e.key === "ArrowUp"
            ? (index <= 0 ? last : index - 1)
            : (index >= last ? 0 : index + 1);
    const option = options[next];
    if (!option) return;
    onChange(option.value);
    const group = e.currentTarget;
    requestAnimationFrame(() => {
      const radios = group.querySelectorAll<HTMLElement>('[role="radio"]');
      radios[next]?.focus();
    });
  };

  return (
    <div
      className={`wc-segment${disabled ? " wc-segment--disabled" : ""}`}
      role="radiogroup"
      aria-label={label}
      onKeyDown={handleKeyDown}
    >
      {options.map((option) => {
        const active = option.value === value;
        return (
          <button
            key={String(option.value)}
            type="button"
            role="radio"
            aria-checked={active}
            tabIndex={active ? 0 : -1}
            disabled={disabled}
            onClick={() => onChange(option.value)}
            className={`wc-segment__btn${active ? " wc-segment__btn--active" : ""}`}
          >
            {active && (
              <motion.span
                layoutId={`wc-pill-${id}`}
                className="wc-segment__pill"
                transition={SPRING}
              />
            )}
            <span className="wc-segment__label">
              {option.icon}
              {option.label}
            </span>
          </button>
        );
      })}
    </div>
  );
}

function Field({
  label,
  value,
  hint,
  children,
}: {
  label: string;
  value?: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="welcome-field">
      <div className="welcome-field__label">
        <span>{label}</span>
        {value && <span className="welcome-field__value">{value}</span>}
      </div>
      {children}
      {hint && <p className="welcome-field__hint">{hint}</p>}
    </div>
  );
}

function Feature({
  icon,
  title,
  body,
  shortcut,
}: {
  icon: React.ReactNode;
  title: string;
  body: string;
  shortcut?: string;
}) {
  return (
    <div className="wc-feature">
      <span className="wc-feature__icon" aria-hidden="true">
        {icon}
      </span>
      <div className="min-w-0">
        <p className="wc-feature__title">
          {title}
          {shortcut && <kbd className="wc-kbd">{shortcut}</kbd>}
        </p>
        <p className="wc-feature__body">{body}</p>
      </div>
    </div>
  );
}

/** A switchable row: an explained mode the reader can turn on and watch. */
function ModeSwitch({
  icon,
  title,
  body,
  shortcut,
  checked,
  onChange,
  disabled,
}: {
  icon: React.ReactNode;
  title: string;
  body: string;
  shortcut?: string;
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`wc-mode${checked ? " wc-mode--on" : ""}`}
    >
      <span className="wc-feature__icon" aria-hidden="true">
        {icon}
      </span>
      <span className="wc-mode__text">
        <span className="wc-feature__title">
          {title}
          {shortcut && <kbd className="wc-kbd">{shortcut}</kbd>}
        </span>
        <span className="wc-feature__body">{body}</span>
      </span>
      <span className="wc-switch" aria-hidden="true">
        <motion.span className="wc-switch__knob" animate={{ x: checked ? 12 : 0 }} transition={SPRING} />
      </span>
    </button>
  );
}

/**
 * The editable preview sheet.
 *
 * Content is injected once via `dangerouslySetInnerHTML` (built from escaped
 * i18n strings) and is never re-rendered while that string is unchanged, so
 * anything the user types into the sheet survives every settings change.
 * Typography comes from the parent's inline custom properties.
 */
const PreviewSheet = memo(function PreviewSheet({
  html,
  onInput,
  attachRef,
  ariaLabel,
}: {
  html: string;
  onInput: () => void;
  /** Callback ref: fires when the sheet mounts, which is when its text can
   *  first be measured (Radix portals mount after the parent's effects). */
  attachRef: (node: HTMLDivElement | null) => void;
  ariaLabel: string;
}) {
  return (
    <div
      ref={attachRef}
      className="welcome-sheet"
      contentEditable
      suppressContentEditableWarning
      spellCheck={false}
      role="textbox"
      aria-multiline="true"
      aria-label={ariaLabel}
      onInput={onInput}
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
});

/* ── Welcome window ───────────────────────────────────────────────── */

export function WelcomeWindow() {
  const { t, i18n } = useTranslation();
  const platform = usePlatform();
  // The keys as the reader has them now: any of them can be reassigned.
  const keybindings = useAppStore((s) => s.keybindings);
  const keys = useMemo(() => {
    const resolved = resolveKeybindings(keybindings);
    return (action: ActionId) =>
      displayShortcut(resolved[action].replace("Mod", "Ctrl"), platform).replace(/Enter$/, "↩");
  }, [keybindings, platform]);

  const setWelcomeSeen = useAppStore((s) => s.setWelcomeSeen);

  // Settings this window configures — read live, so the preview mirrors them.
  const language = useAppStore((s) => s.settings.language);
  const themeMode = useAppStore((s) => s.settings.themeMode);
  const accentColor = useAppStore((s) => s.settings.accentColor);
  const fontFamily = useAppStore((s) => s.settings.fontFamily);
  const fontSize = useAppStore((s) => s.settings.fontSize);
  const lineHeight = useAppStore((s) => s.settings.lineHeight);
  const headingSpacing = useAppStore((s) => s.settings.headingSpacing);
  const paragraphSpacing = useAppStore((s) => s.settings.paragraphSpacing);
  const editorWidth = useAppStore((s) => s.settings.editorWidth);
  const vaultFolder = useAppStore((s) => s.settings.vaultFolder);
  const dailyWordGoal = useAppStore((s) => s.settings.dailyWordGoal);
  const focusModeOpacity = useAppStore((s) => s.settings.focusModeOpacity);
  const communityLanguages = useAppStore((s) => s.communityLanguages);

  const setLanguage = useAppStore((s) => s.setLanguage);
  const setThemeMode = useAppStore((s) => s.setThemeMode);
  const setAccentColor = useAppStore((s) => s.setAccentColor);
  const setFontFamily = useAppStore((s) => s.setFontFamily);
  const setFontSize = useAppStore((s) => s.setFontSize);
  const setLineHeight = useAppStore((s) => s.setLineHeight);
  const setParagraphSpacing = useAppStore((s) => s.setParagraphSpacing);
  const setEditorWidth = useAppStore((s) => s.setEditorWidth);
  const setDailyWordGoal = useAppStore((s) => s.setDailyWordGoal);

  const [index, setIndex] = useState(0);
  const [counts, setCounts] = useState<PreviewCounts>({ words: 0, characters: 0, minutes: 0 });
  const [sheetFocused, setSheetFocused] = useState(false);
  // Writing-mode demo (the "modes" step only). Mirrors the real model: one
  // exclusive writing mode, Typewriter layered on top, Card Mode as a
  // separate view that suspends both.
  const [demoMode, setDemoMode] = useState<DemoWritingMode>("normal");
  const [demoTypewriter, setDemoTypewriter] = useState(false);
  const [demoCard, setDemoCard] = useState(false);
  const sheetRef = useRef<HTMLDivElement | null>(null);
  const primaryRef = useRef<HTMLButtonElement | null>(null);

  const stepId = STEP_IDS[index] ?? "hello";
  const total = STEP_IDS.length;
  const isLast = index === total - 1;

  const finish = useCallback(() => {
    setWelcomeSeen(true);
  }, [setWelcomeSeen]);

  const goNext = useCallback(() => {
    setIndex((i) => (i >= total - 1 ? i : i + 1));
  }, [total]);

  const goBack = useCallback(() => {
    setIndex((i) => Math.max(0, i - 1));
  }, []);

  const advance = useCallback(() => {
    if (isLast) finish();
    else goNext();
  }, [isLast, finish, goNext]);

  // Keyboard navigation. Anything typed inside the preview sheet, a slider or
  // a focused control belongs to that control, not to the wizard.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const inControl =
        !!target &&
        (target.isContentEditable ||
          ["INPUT", "TEXTAREA", "SELECT", "BUTTON"].includes(target.tagName));

      if (e.key === "Escape") {
        e.preventDefault();
        finish();
        return;
      }
      if (inControl) return;

      if (e.key === "Enter") {
        e.preventDefault();
        advance();
      } else if (e.key === "ArrowRight") {
        e.preventDefault();
        goNext();
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        goBack();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [finish, advance, goNext, goBack]);

  /* ── Preview ────────────────────────────────────────────────────── */

  const previewHtml = useMemo(
    () =>
      buildPreviewHtml({
        title: t("welcome.preview.title"),
        lead: t("welcome.preview.lead"),
        leadEmphasis: t("welcome.preview.leadEmphasis"),
        body: t("welcome.preview.body"),
        dialogueQuote: t("welcome.preview.dialogueQuote"),
        dialogueTail: t("welcome.preview.dialogueTail"),
        quote: t("welcome.preview.quote"),
        quoteAuthor: t("welcome.preview.quoteAuthor"),
        listIntro: t("welcome.preview.listIntro"),
        listItems: [
          t("welcome.preview.item1"),
          t("welcome.preview.item2"),
          t("welcome.preview.item3"),
        ],
        closing: t("welcome.preview.closing"),
      }),
    [t],
  );

  const refreshCounts = useCallback(() => {
    setCounts(countPreview(sheetRef.current?.innerText ?? ""));
  }, []);

  /* Counting has to wait for the sheet to exist: Radix mounts portal content
     after this component's own effects, so an effect here would measure a ref
     that is still null. A callback ref fires at exactly the right moment —
     on mount, and again on the remount that a language switch triggers. */
  const attachSheet = useCallback((node: HTMLDivElement | null) => {
    sheetRef.current = node;
    if (node) setCounts(countPreview(node.innerText));
  }, []);

  const paperStyle = useMemo(
    () =>
      ({
        "--wc-font": resolveEditorFontCss(fontFamily),
        "--wc-font-size": `${fontSize}px`,
        "--wc-line-height": LINE_HEIGHT_VALUES[lineHeight] ?? 1.65,
        "--wc-paragraph-gap": SPACING_MULTIPLIERS[paragraphSpacing] ?? 1,
        "--wc-heading-gap": SPACING_MULTIPLIERS[headingSpacing] ?? 1,
        "--wc-sheet-width": EDITOR_WIDTH_VALUES[editorWidth] ?? "65ch",
        // Focus and Dialogue Focus dim by the user's own setting, not a
        // hardcoded value, so the demo shows the contrast they'll get.
        "--wc-focus-dim": focusModeOpacity,
      }) as React.CSSProperties,
    [
      fontFamily,
      fontSize,
      lineHeight,
      paragraphSpacing,
      headingSpacing,
      editorWidth,
      focusModeOpacity,
    ],
  );

  /* ── Writing-mode demo ──────────────────────────────────────────── */

  // Only the "modes" step demos anything; every other step shows a plain sheet.
  const demoActive = stepId === "modes";
  const showCardDemo = demoActive && demoCard;
  // Card Mode replaces the editor, so the writing modes are suspended while
  // it is on — the same rule the status bar and the menu enforce.
  const activeWritingDemo = demoActive && !demoCard ? demoMode : "normal";
  const showTypewriter = demoActive && !demoCard && demoTypewriter;

  // Typewriter keeps the line you're on at a fixed height; bring the stand-in
  // active block to the guide instead of describing it.
  useEffect(() => {
    if (!showTypewriter) return;
    const block = sheetRef.current?.querySelector(".wc-block--active");
    if (!block) return;
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    block.scrollIntoView({ block: "center", behavior: reduced ? "auto" : "smooth" });
  }, [showTypewriter]);

  /* ── Option lists ───────────────────────────────────────────────── */

  const spacingOptions = useMemo<{ value: SpacingScale; label: string }[]>(
    () => [
      { value: "compact", label: t("settings.editor.compact") },
      { value: "normal", label: t("settings.editor.normal") },
      { value: "airy", label: t("settings.editor.airy") },
    ],
    [t],
  );

  const widthOptions = useMemo<{ value: EditorWidth; label: string }[]>(
    () => [
      { value: "narrow", label: t("settings.editor.narrow") },
      { value: "normal", label: t("settings.editor.normal") },
      { value: "wide", label: t("settings.editor.wide") },
      { value: "full", label: t("settings.editor.full") },
    ],
    [t],
  );

  const languageOptions = useMemo(
    () => [
      ...BUNDLED_LANGUAGES.map((l) => ({ value: l.code, label: l.name })),
      ...communityLanguages.map((l) => ({ value: l.code, label: l.name })),
    ],
    [communityLanguages],
  );

  const wordGoalOptions = useMemo(
    () =>
      WORD_GOALS.map((goal) => ({
        value: goal,
        label:
          goal === 0
            ? t("welcome.study.goalNone", "Nessuno")
            : t("welcome.study.goalWords", "{{count}} parole", { count: goal }),
      })),
    [t],
  );

  const writingModeOptions = useMemo<
    { value: DemoWritingMode; label: string; icon: React.ReactNode }[]
  >(
    () => [
      { value: "normal", label: t("welcome.modes.normalShort", "Normale"), icon: <Pen size={11} aria-hidden="true" /> },
      { value: "focus", label: t("welcome.modes.focusShort", "Focus"), icon: <Eye size={11} aria-hidden="true" /> },
      {
        value: "dialogue",
        label: t("welcome.modes.dialogueShort", "Dialoghi"),
        icon: <MessageSquareQuote size={11} aria-hidden="true" />,
      },
      {
        value: "distraction",
        label: t("welcome.modes.distractionShort", "Zen"),
        icon: <Maximize size={11} aria-hidden="true" />,
      },
    ],
    [t],
  );

  const handlePickVault = async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ directory: true, multiple: false });
      if (selected) await (await import("@/lib/change-vault")).changeVault(selected as string);
    } catch (err) {
      console.error("Welcome: vault folder picker failed:", err);
    }
  };

  /* ── Step bodies ────────────────────────────────────────────────── */

  const renderStep = () => {
    switch (stepId) {
      case "hello":
        return (
          <>
            <Field
              label={t("welcome.hello.language")}
              hint={t("welcome.hello.languageHint")}
            >
              <Segmented
                id="language"
                label={t("welcome.hello.language")}
                options={languageOptions}
                value={language}
                onChange={setLanguage}
              />
            </Field>

            <div className="wc-features">
              <Feature
                icon={<PenLine size={14} aria-hidden="true" />}
                title={t("welcome.hello.point1.title")}
                body={t("welcome.hello.point1.body")}
              />
              <Feature
                icon={<Wand2 size={14} aria-hidden="true" />}
                title={t("welcome.hello.point2.title")}
                body={t("welcome.hello.point2.body")}
              />
            </div>
          </>
        );

      case "look":
        return (
          <>
            <Field label={t("welcome.look.theme")}>
              <div className="wc-theme-grid">
                {ALL_THEME_OPTIONS.map((theme) => {
                  const active = themeMode === theme.value;
                  return (
                    <button
                      key={theme.value}
                      type="button"
                      aria-pressed={active}
                      title={t(theme.labelKey)}
                      onClick={() => setThemeMode(theme.value)}
                      className={`wc-theme${active ? " wc-theme--active" : ""}`}
                    >
                      {/* `data-theme` makes each swatch resolve that theme's own
                          custom properties, so previews can never drift from
                          the palettes defined in globals.css. */}
                      {theme.value === "auto" ? (
                        <span className="wc-theme__swatch wc-theme__swatch--auto">
                          <span className="wc-theme__half" data-theme="light" />
                          <span className="wc-theme__half" data-theme="dark">
                            <Monitor size={11} aria-hidden="true" />
                          </span>
                        </span>
                      ) : (
                        <span className="wc-theme__swatch" data-theme={theme.value}>
                          <span className="wc-theme__line" />
                          <span className="wc-theme__line" />
                          <span className="wc-theme__line" />
                        </span>
                      )}
                      <span className="wc-theme__label">{t(theme.labelKey)}</span>
                    </button>
                  );
                })}
              </div>
            </Field>

            <Field label={t("welcome.look.accent")} hint={t("welcome.look.hint")}>
              <div className="wc-accents">
                {PRIMARY_COLORS.map((color) => {
                  const active = accentColor === color.id;
                  return (
                    <button
                      key={color.id}
                      type="button"
                      aria-pressed={active}
                      aria-label={t(color.labelKey)}
                      title={t(color.labelKey)}
                      onClick={() => setAccentColor(color.id)}
                      className="wc-accent"
                      style={{ backgroundColor: color.value }}
                    >
                      {active && (
                        <>
                          <motion.span
                            layoutId="wc-accent-ring"
                            className="wc-accent__ring"
                            style={{ color: color.value }}
                            transition={SPRING}
                          />
                          <Check size={13} strokeWidth={3} aria-hidden="true" />
                        </>
                      )}
                    </button>
                  );
                })}
              </div>
            </Field>
          </>
        );

      case "type":
        return (
          <>
            <Field label={t("welcome.type.font")}>
              <div className="grid grid-cols-2 gap-1.5">
                {FONT_FAMILIES.map((font) => {
                  const active = fontFamily === font.id;
                  return (
                    <button
                      key={font.id}
                      type="button"
                      aria-pressed={active}
                      onClick={() => setFontFamily(font.id)}
                      className={`wc-btn${active ? " wc-btn--primary" : ""}`}
                      style={{ justifyContent: "flex-start" }}
                    >
                      {active && <Check size={12} strokeWidth={3} aria-hidden="true" />}
                      <span style={{ fontFamily: font.css }}>
                        {font.labelKey ? t(font.labelKey) : font.label}
                      </span>
                    </button>
                  );
                })}
              </div>
            </Field>

            <Field label={t("welcome.type.size")} value={`${fontSize}px`}>
              <input
                type="range"
                className="wc-slider"
                min={14}
                max={24}
                step={1}
                value={fontSize}
                onChange={(e) => setFontSize(Number(e.target.value))}
                aria-label={t("welcome.type.size")}
              />
            </Field>

            <Field label={t("welcome.type.lineHeight")}>
              <Segmented
                id="line-height"
                label={t("welcome.type.lineHeight")}
                options={spacingOptions}
                value={lineHeight}
                onChange={setLineHeight}
              />
            </Field>

            <Field label={t("welcome.type.paragraphSpacing")}>
              <Segmented
                id="paragraph-spacing"
                label={t("welcome.type.paragraphSpacing")}
                options={spacingOptions}
                value={paragraphSpacing}
                onChange={setParagraphSpacing}
              />
            </Field>

            <Field label={t("welcome.type.width")} hint={t("welcome.type.hint")}>
              <Segmented
                id="editor-width"
                label={t("welcome.type.width")}
                options={widthOptions}
                value={editorWidth}
                onChange={setEditorWidth}
              />
            </Field>
          </>
        );

      case "study":
        return (
          <>
            <Field label={t("welcome.study.vault")} hint={t("welcome.study.vaultHint")}>
              <div className="wc-folder">
                <span
                  className={`wc-folder__path${vaultFolder ? "" : " wc-folder__path--empty"}`}
                  title={vaultFolder || undefined}
                >
                  {/* The box runs right to left to cut the start of a long path; the path itself does not. */}
                  <bdi dir="ltr">{vaultFolder || t("welcome.study.noFolder")}</bdi>
                </span>
                <button type="button" className="wc-btn" onClick={handlePickVault}>
                  <FolderOpen size={13} aria-hidden="true" />
                  {vaultFolder ? t("welcome.study.change") : t("welcome.study.choose")}
                </button>
              </div>
            </Field>

            <Field label={t("welcome.study.goal")} hint={t("welcome.study.goalHint")}>
              <Segmented
                id="word-goal"
                label={t("welcome.study.goal")}
                options={wordGoalOptions}
                value={WORD_GOALS.includes(dailyWordGoal) ? dailyWordGoal : 0}
                onChange={setDailyWordGoal}
              />
            </Field>
          </>
        );

      case "modes":
        return (
          <>
            <Field
              label={t("welcome.modes.writingMode")}
              hint={
                demoCard
                  ? t("welcome.modes.suspended")
                  : t(`welcome.modes.explain.${demoMode}`)
              }
            >
              <Segmented
                id="demo-writing-mode"
                label={t("welcome.modes.writingMode")}
                options={writingModeOptions}
                value={demoMode}
                onChange={setDemoMode}
                disabled={demoCard}
              />
              <div className="wc-shortcuts">
                <kbd className="wc-kbd">{keys("mode.focus")}</kbd>
                <kbd className="wc-kbd">{keys("mode.dialogueFocus")}</kbd>
                <kbd className="wc-kbd">{keys("mode.distractionFree")}</kbd>
              </div>
            </Field>

            <div className="wc-modes">
              <ModeSwitch
                icon={<AlignCenter size={14} aria-hidden="true" />}
                title={t("welcome.modes.typewriter.title")}
                body={t("welcome.modes.typewriter.body")}
                shortcut={keys("mode.typewriter")}
                checked={demoTypewriter}
                onChange={setDemoTypewriter}
                disabled={demoCard}
              />
              <ModeSwitch
                icon={<LayoutTemplate size={14} aria-hidden="true" />}
                title={t("welcome.modes.cards.title")}
                body={t("welcome.modes.cards.body")}
                checked={demoCard}
                onChange={setDemoCard}
              />
            </div>

            <p className="welcome-field__hint">
              {t("welcome.modes.howTo", { shortcut: keys("view.commandPalette") })}
            </p>
          </>
        );

      case "ready":
        return (
          <div className="wc-features">
            <Feature
              icon={<Command size={14} aria-hidden="true" />}
              title={t("welcome.ready.palette.title")}
              body={t("welcome.ready.palette.body")}
              shortcut={keys("view.commandPalette")}
            />
            <Feature
              icon={<Columns2 size={14} aria-hidden="true" />}
              title={t("welcome.ready.split.title")}
              body={t("welcome.ready.split.body")}
              shortcut={keys("view.splitToggle")}
            />
            <Feature
              icon={<Timer size={14} aria-hidden="true" />}
              title={t("welcome.ready.pomodoro.title")}
              body={t("welcome.ready.pomodoro.body")}
            />
            <Feature
              icon={<Search size={14} aria-hidden="true" />}
              title={t("welcome.ready.search.title")}
              body={t("welcome.ready.search.body")}
            />
            <Feature
              icon={<FileDown size={14} aria-hidden="true" />}
              title={t("welcome.ready.export.title")}
              body={t("welcome.ready.export.body")}
            />
            <Feature
              icon={<Keyboard size={14} aria-hidden="true" />}
              title={t("welcome.ready.shortcuts.title")}
              body={t("welcome.ready.shortcuts.body", { shortcut: displayShortcut("Ctrl+,", platform) })}
              shortcut={keys("view.shortcuts")}
            />
          </div>
        );
    }
  };

  /* ── Render ─────────────────────────────────────────────────────── */

  return (
    <Dialog.Root open modal>
      <Dialog.Portal>
        <Dialog.Overlay asChild>
          <motion.div
            className="welcome-overlay"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: 0.22 }}
          />
        </Dialog.Overlay>
        <Dialog.Content
          asChild
          aria-describedby={undefined}
          // A first-run window is finished, not dismissed by accident: clicking
          // the backdrop does nothing, and Esc is handled by the keydown
          // listener above (which also records the window as seen).
          onOpenAutoFocus={(e) => {
            e.preventDefault();
            primaryRef.current?.focus();
          }}
          onPointerDownOutside={(e) => e.preventDefault()}
          onInteractOutside={(e) => e.preventDefault()}
          onEscapeKeyDown={(e) => e.preventDefault()}
        >
          <motion.div
            className="welcome-window"
            initial={{ opacity: 0, scale: 0.97, x: "-50%", y: "-48%" }}
            animate={{ opacity: 1, scale: 1, x: "-50%", y: "-50%" }}
            transition={{ type: "spring", stiffness: 300, damping: 30 }}
          >
            {/* ── Left: guided setup ── */}
            <section className="welcome-side">
              <div className="welcome-brand">
                <span className="welcome-brand__mark">
                  Lettera
                  <span className="welcome-brand__dot" aria-hidden="true" />
                </span>
                <button type="button" className="welcome-brand__skip" onClick={finish}>
                  {t("welcome.skip")}
                </button>
              </div>

              {/* Keyed on the step: React remounts on every change, so the
                  enter animation replays. Deliberately no AnimatePresence —
                  a wizard that waits for an exit animation risks showing an
                  empty pane if that exit never reports back. */}
              <motion.div
                key={stepId}
                className="welcome-step"
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.24, ease: [0.32, 0.72, 0, 1] }}
              >
                <header className="welcome-head">
                  <p className="welcome-head__eyebrow">
                    <span className="welcome-head__index">
                      {String(index + 1).padStart(2, "0")}
                    </span>
                    {t(`welcome.${stepId}.eyebrow`)}
                  </p>
                  <Dialog.Title asChild>
                    <h2 className="welcome-head__title">{t(`welcome.${stepId}.title`)}</h2>
                  </Dialog.Title>
                  <p className="welcome-head__subtitle">{t(`welcome.${stepId}.subtitle`)}</p>
                </header>

                <div
                  role="region"
                  aria-label={t("welcome.stepContent")}
                  tabIndex={0}
                  className="welcome-body"
                >
                  {renderStep()}
                </div>
              </motion.div>

              {/* The step swaps in place while the focus stays on "Next": say where we are. */}
              <div role="status" className="sr-only">
                {t("welcome.stepAnnouncement", {
                  current: index + 1,
                  total,
                  title: t(`welcome.${stepId}.title`),
                })}
              </div>

              <nav className="welcome-nav">
                <div className="welcome-steps" role="group" aria-label={t("welcome.stepsLabel")}>
                  {STEP_IDS.map((id, i) => (
                    <button
                      key={id}
                      type="button"
                      aria-current={i === index ? "step" : undefined}
                      aria-label={t("welcome.stepAria", {
                        current: i + 1,
                        total,
                        title: t(`welcome.${id}.eyebrow`),
                      })}
                      onClick={() => setIndex(i)}
                      className={`welcome-steps__dot${
                        i === index
                          ? " welcome-steps__dot--active"
                          : i < index
                            ? " welcome-steps__dot--done"
                            : ""
                      }`}
                    />
                  ))}
                </div>

                <div className="welcome-nav__actions">
                  {index > 0 && (
                    <button type="button" className="wc-btn wc-btn--ghost" onClick={goBack}>
                      <ArrowLeft size={13} aria-hidden="true" />
                      {t("welcome.back")}
                    </button>
                  )}
                  <button
                    ref={primaryRef}
                    type="button"
                    className="wc-btn wc-btn--primary"
                    onClick={advance}
                  >
                    {isLast ? t("welcome.start") : t("welcome.next")}
                    {!isLast && <ArrowRight size={13} aria-hidden="true" />}
                  </button>
                </div>
              </nav>
            </section>

            {/* ── Right: the live preview ── */}
            <section
              className={[
                "welcome-stage",
                activeWritingDemo !== "normal" ? `welcome-stage--${activeWritingDemo}` : "",
                showTypewriter ? "welcome-stage--typewriter" : "",
                showCardDemo ? "welcome-stage--card" : "",
              ]
                .filter(Boolean)
                .join(" ")}
            >
              <div className="welcome-stage__chrome">
                <span className="welcome-stage__dots" aria-hidden="true">
                  <span />
                  <span />
                  <span />
                </span>
                <span className="welcome-stage__filename">
                  <FileText size={11} aria-hidden="true" />
                  {t("welcome.preview.filename")}
                </span>
              </div>

              {/* Typewriter's fixed writing line. Lives outside the scroller
                  so it holds its height while the text moves under it. */}
              {showTypewriter && (
                <motion.div
                  className="welcome-stage__guide"
                  initial={{ opacity: 0, scaleX: 0.92 }}
                  animate={{ opacity: 1, scaleX: 1 }}
                  transition={{ duration: 0.3, ease: [0.32, 0.72, 0, 1] }}
                  aria-hidden="true"
                >
                  <span>{t("welcome.modes.typewriter.line")}</span>
                </motion.div>
              )}

              <div
                className="welcome-stage__scroll"
                role="region"
                aria-label={t("welcome.previewRegion")}
                tabIndex={0}
              >
                <div
                  className={`welcome-paper${sheetFocused ? " welcome-paper--focused" : ""}`}
                  style={paperStyle}
                  onFocus={() => setSheetFocused(true)}
                  onBlur={() => setSheetFocused(false)}
                >
                  <PreviewSheet
                    key={i18n.language}
                    html={previewHtml}
                    onInput={refreshCounts}
                    attachRef={attachSheet}
                    ariaLabel={t("welcome.preview.aria")}
                  />
                  {showCardDemo && (
                    <span className="welcome-paper__cardnum" aria-hidden="true">
                      1 / 4
                    </span>
                  )}
                </div>
              </div>

              {activeWritingDemo === "distraction" && (
                <motion.p
                  className="welcome-stage__df-hint"
                  initial={{ opacity: 0, y: 6 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={{ duration: 0.3 }}
                >
                  {t("welcome.modes.distraction.hint")}
                </motion.p>
              )}

              <div className="welcome-stage__meta">
                <span>
                  <b>{counts.words}</b> {t("welcome.preview.words")}
                </span>
                <span>
                  <b>{counts.characters}</b> {t("welcome.preview.characters")}
                </span>
                <span>
                  <b>{counts.minutes}</b> {t("welcome.preview.minutes")}
                </span>
                <span className="welcome-stage__hint">
                  <PenLine size={11} aria-hidden="true" />
                  {t("welcome.preview.hint")}
                </span>
              </div>
            </section>
          </motion.div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
