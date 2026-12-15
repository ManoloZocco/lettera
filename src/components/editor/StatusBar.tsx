import { memo, useState, useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import type { Editor } from "@tiptap/react";
import { motion, AnimatePresence } from "@/lib/motion";
import { useAppStore } from "@/stores/app-store";
import { AmbientPanelButton } from "@/components/ambient/AmbientPanelButton";
import { useSessionStats } from "@/hooks/useSessionStats";
import { markManualLanguageOverride } from "@/lib/language-detect";
import { usePlatform } from "@/hooks/usePlatform";
import { revealLabelKey } from "@/lib/platform";
import { revealPath } from "@/lib/tauri";
import { NEW_FILE } from "@/lib/path-utils";
import {
  Target, Eye, Maximize, Pen, Check, Loader2,
  LayoutTemplate, AlignCenter, MessageSquareQuote,
  Minus, Plus, SpellCheck, FolderOpen,
} from "lucide-react";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { cn } from "@/lib/utils";
import { STATUS_ITEM, StatusDivider } from "./status-chrome";
import type { SpellcheckLanguage } from "@/stores/app-store";
import { CursorPosition, DailyGoalProgress, DocumentCounts } from "./StatusBarDocument";
import { StatusBarPomodoro } from "./StatusBarPomodoro";

interface StatusBarProps {
  editor: Editor;
  paneIndex?: 0 | 1;
}

const SPELLCHECK_OPTIONS: { value: SpellcheckLanguage; labelKey: string; fallback: string }[] = [
  { value: "disabled", labelKey: "statusBar.spellcheck.disabled", fallback: "Disabled" },
  { value: "en", labelKey: "statusBar.spellcheck.en", fallback: "English" },
  { value: "it", labelKey: "statusBar.spellcheck.it", fallback: "Italian" },
  { value: "fr", labelKey: "statusBar.spellcheck.fr", fallback: "French" },
  { value: "es", labelKey: "statusBar.spellcheck.es", fallback: "Spanish" },
  { value: "de", labelKey: "statusBar.spellcheck.de", fallback: "German" },
  { value: "pt", labelKey: "statusBar.spellcheck.pt", fallback: "Portuguese" },
];

/**
 * The status bar of a rich-text tab. It depends on the store alone and does not
 * re-render on a keystroke: only the parts that follow the document or the
 * cursor (StatusBarDocument) do, and the Pomodoro countdown and the session
 * stats tick in components of their own.
 */
export const StatusBar = memo(function StatusBar({ editor, paneIndex }: StatusBarProps) {
  const { t } = useTranslation();
  const platform = usePlatform();
  const isUnsaved = useAppStore((s) => s.isUnsaved);
  const saveState = useAppStore((s) => s.saveState);
  const currentFile = useAppStore((s) => {
    const pi = paneIndex ?? s.activePaneIndex;
    const pane = s.panes[pi];
    return pane.tabs.find((t) => t.id === pane.activeTabId)?.path ?? s.currentFile;
  });
  const setDailyWordGoal = useAppStore((s) => s.setDailyWordGoal);
  const typewriterMode = useAppStore((s) => s.typewriterMode);
  const focusMode = useAppStore((s) => s.focusMode);
  const dialogueFocus = useAppStore((s) => s.dialogueFocus);
  const distractionFree = useAppStore((s) => s.distractionFree);
  const isCardMode = useAppStore((s) => {
    const activePaneIndex = paneIndex ?? s.activePaneIndex;
    const pane = s.panes[activePaneIndex];
    return pane.tabs.find((tab) => tab.id === pane.activeTabId)?.isCardMode ?? false;
  });
  const spellcheckLanguage = useAppStore((s) => s.settings.spellcheckLanguage);
  const setSpellcheckLanguage = useAppStore((s) => s.setSpellcheckLanguage);
  const editorZoom = useAppStore((s) => s.settings.editorZoom);
  const setEditorZoom = useAppStore((s) => s.setEditorZoom);
  const resetEditorZoom = useAppStore((s) => s.resetEditorZoom);
  const [showGoalInput, setShowGoalInput] = useState(false);
  const [goalInput, setGoalInput] = useState("");

  const handleSetGoal = () => {
    const val = parseInt(goalInput, 10);
    if (val > 0) {
      setDailyWordGoal(val);
    }
    setShowGoalInput(false);
    setGoalInput("");
  };

  const handleToggleCardMode = () => useAppStore.getState().toggleCardMode(editor);

  // Current writing mode for the segmented toggle
  const writingMode = distractionFree ? "distraction" : dialogueFocus ? "dialogue" : focusMode ? "focus" : "normal";
  const setWritingMode = useAppStore((s) => s.setWritingMode);

  return (
    <motion.div
      initial={{ opacity: 0, y: 5 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ delay: 0.2, type: "spring", stiffness: 300, damping: 30 }}
      role="group"
      aria-label={t("statusBar.label")}
      className="statusbar-container flex items-center justify-between px-chrome-inset py-1.5 text-caption text-muted-foreground select-none shrink-0 overflow-x-auto"
      style={{ backgroundColor: "rgba(0, 0, 0, 0.02)" }}
    >
      <div className="flex items-center gap-3 shrink-0">
        <DocumentCounts editor={editor} />

        {/* Cursor position */}
        <StatusDivider />
        <CursorPosition paneIndex={paneIndex} />

        <SessionStats />

        {/* Ambient sounds */}
        <StatusDivider />
        <AmbientPanelButton />

        {/* Pomodoro */}
        <StatusDivider />
        <StatusBarPomodoro />

        {/* Daily word goal progress */}
        <DailyGoalProgress editor={editor} />
      </div>

      <div className="flex items-center gap-3 shrink-0">
        {/* Writing mode: single selector — the 4 modes are mutually exclusive,
            so one labelled control replaces a row of cryptic icon toggles.
            Typewriter is orthogonal and lives in the same menu as a switch. */}
        <DropdownMenu.Root>
          <DropdownMenu.Trigger asChild>
            <button
              data-onboard="writing-modes"
              className={cn(
                "flex items-center gap-1 transition-colors data-[state=open]:text-foreground",
                STATUS_ITEM,
                writingMode !== "normal" || typewriterMode
                  ? "text-primary bg-primary/5 hover:bg-primary/10"
                  : "text-muted-foreground hover:text-foreground hover:bg-foreground/5"
              )}
              title={t("status.writingMode", "Writing mode")}
            >
              {writingMode === "focus" && <Eye size={11} aria-hidden="true" />}
              {writingMode === "distraction" && <Maximize size={11} aria-hidden="true" />}
              {writingMode === "dialogue" && <MessageSquareQuote size={11} aria-hidden="true" />}
              {writingMode === "normal" && <Pen size={11} aria-hidden="true" />}
              <span className="text-caption">
                {writingMode === "focus" && t("status.mode.short.focus", "Focus")}
                {writingMode === "distraction" && t("status.mode.short.distraction", "Distraction-free")}
                {writingMode === "dialogue" && t("status.mode.short.dialogue", "Dialogue")}
                {writingMode === "normal" && t("status.mode.short.normal", "Normal")}
              </span>
              {typewriterMode && <AlignCenter size={9} aria-hidden="true" />}
            </button>
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content
              align="end"
              side="top"
              sideOffset={6}
              className="z-(--z-popover) min-w-[190px] rounded-lg border border-border bg-popover py-1 shadow-lg"
              // Once a mode is chosen the next thing is writing: the caret goes back
              // to the text. Left on the menu button, it kept the status bar shown
              // in Distraction-free.
              onCloseAutoFocus={(e) => {
                if (editor.isDestroyed) return;
                e.preventDefault();
                editor.view.focus();
              }}
            >
              <DropdownMenu.RadioGroup
                value={writingMode}
                onValueChange={(value) => setWritingMode(value as typeof writingMode)}
              >
                {(
                  [
                    { mode: "normal", icon: <Pen size={12} aria-hidden="true" />, label: t("status.normal", "Normal") },
                    { mode: "focus", icon: <Eye size={12} aria-hidden="true" />, label: t("status.focus") },
                    { mode: "dialogue", icon: <MessageSquareQuote size={12} aria-hidden="true" />, label: t("status.dialogueFocus") },
                    { mode: "distraction", icon: <Maximize size={12} aria-hidden="true" />, label: t("status.distractionFree") },
                  ] as const
                ).map((opt) => (
                  <DropdownMenu.RadioItem
                    key={opt.mode}
                    value={opt.mode}
                    className={cn(
                      "flex items-center gap-2 px-3 py-1.5 text-xs text-muted-foreground data-[highlighted]:bg-foreground/5 data-[highlighted]:text-foreground cursor-pointer outline-hidden",
                      writingMode === opt.mode && "text-foreground"
                    )}
                  >
                    <span className="w-3 shrink-0">
                      <DropdownMenu.ItemIndicator><Check size={12} aria-hidden="true" /></DropdownMenu.ItemIndicator>
                    </span>
                    {opt.icon}
                    {opt.label}
                  </DropdownMenu.RadioItem>
                ))}
              </DropdownMenu.RadioGroup>
              <DropdownMenu.Separator className="my-1 h-px bg-border" />
              <DropdownMenu.CheckboxItem
                checked={typewriterMode}
                onSelect={(e) => {
                  e.preventDefault();
                  useAppStore.getState().toggleTypewriterMode();
                }}
                className={cn(
                  "flex items-center gap-2 px-3 py-1.5 text-xs text-muted-foreground data-[highlighted]:bg-foreground/5 data-[highlighted]:text-foreground cursor-pointer outline-hidden",
                  typewriterMode && "text-foreground"
                )}
              >
                <span className="w-3 shrink-0">
                  <DropdownMenu.ItemIndicator><Check size={12} aria-hidden="true" /></DropdownMenu.ItemIndicator>
                </span>
                <AlignCenter size={12} aria-hidden="true" />
                {t("status.typewriter")}
              </DropdownMenu.CheckboxItem>
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>

        <StatusDivider />

        {/* The outer buttons' padding is pulled back like STATUS_ITEM's, so
            the − and + glyphs line up with the rest of the bar. */}
        <div className="-mx-1.5 flex items-center gap-0.5">
          <button
            onClick={() => setEditorZoom(useAppStore.getState().settings.editorZoom - 0.1)}
            className="p-1.5 rounded-sm text-muted-foreground hover:text-foreground transition-colors"
            aria-label={t("statusBar.zoomOut", "Zoom out")}
            title={t("statusBar.zoomOut", "Zoom out")}
          >
            <Minus size={12} aria-hidden="true" />
          </button>
          <button
            onClick={resetEditorZoom}
            className="px-1.5 py-1 rounded-sm text-caption tabular-nums text-muted-foreground hover:text-foreground transition-colors"
            aria-label={t("statusBar.zoomReset", "Reset zoom")}
            title={t("statusBar.zoomReset", "Reset zoom")}
          >
            {Math.round(editorZoom * 100)}%
          </button>
          <button
            onClick={() => setEditorZoom(useAppStore.getState().settings.editorZoom + 0.1)}
            className="p-1.5 rounded-sm text-muted-foreground hover:text-foreground transition-colors"
            aria-label={t("statusBar.zoomIn", "Zoom in")}
            title={t("statusBar.zoomIn", "Zoom in")}
          >
            <Plus size={12} aria-hidden="true" />
          </button>
        </div>

        <StatusDivider />

        {/* Spellcheck language picker */}
        <DropdownMenu.Root>
          <DropdownMenu.Trigger asChild>
            <button
              className={cn(
                "flex items-center gap-1 transition-colors data-[state=open]:text-foreground text-muted-foreground hover:text-foreground",
                STATUS_ITEM,
              )}
              title={t("statusBar.spellcheck", "Spellcheck")}
            >
              <SpellCheck size={12} aria-hidden="true" />
              <span className="text-caption uppercase tabular-nums">
                {spellcheckLanguage === "disabled"
                  ? t("statusBar.spellcheck.short.off", "Off")
                  : spellcheckLanguage}
              </span>
            </button>
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content
              align="end"
              side="top"
              sideOffset={6}
              className="z-(--z-popover) min-w-[140px] rounded-lg border border-border bg-popover py-1 shadow-lg"
            >
              <DropdownMenu.RadioGroup
                value={spellcheckLanguage}
                onValueChange={(value) => {
                  markManualLanguageOverride();
                  setSpellcheckLanguage(value as SpellcheckLanguage);
                }}
              >
                {SPELLCHECK_OPTIONS.map((opt) => (
                  <DropdownMenu.RadioItem
                    key={opt.value}
                    value={opt.value}
                    className={cn(
                      "flex items-center gap-2 px-3 py-1.5 text-xs text-muted-foreground data-[highlighted]:bg-foreground/5 data-[highlighted]:text-foreground cursor-pointer outline-hidden",
                      spellcheckLanguage === opt.value && "text-foreground"
                    )}
                  >
                    <span className="w-3 shrink-0">
                      <DropdownMenu.ItemIndicator><Check size={12} aria-hidden="true" /></DropdownMenu.ItemIndicator>
                    </span>
                    {t(opt.labelKey, opt.fallback)}
                  </DropdownMenu.RadioItem>
                ))}
              </DropdownMenu.RadioGroup>
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>

        {/* Card Mode toggle */}
        {!isCardMode && (
          <>
            <StatusDivider />
            <button
              onClick={handleToggleCardMode}
              className={cn("flex items-center gap-1 text-muted-foreground hover:text-foreground transition-colors", STATUS_ITEM)}
              title={t("cardMode.enter", "Card Mode")}
              data-onboard="card-mode"
            >
              <LayoutTemplate size={11} aria-hidden="true" />
              <span className="text-caption">{t("cardMode.cardMode", "Card")}</span>
            </button>
          </>
        )}

        {currentFile && currentFile !== NEW_FILE && (
          <>
            <StatusDivider />
            <button
              onClick={() => void revealPath(currentFile)}
              className={cn("text-muted-foreground hover:text-foreground transition-colors", STATUS_ITEM)}
              aria-label={t(revealLabelKey(platform))}
              title={t(revealLabelKey(platform))}
            >
              <FolderOpen size={11} aria-hidden="true" />
            </button>
          </>
        )}

        <StatusDivider />

        {/* Goal setter */}
        <AnimatePresence mode="wait">
          {showGoalInput ? (
            <motion.div
              key="goal-input"
              initial={{ opacity: 0, scale: 0.95 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.95 }}
              className="flex items-center gap-1"
            >
              <input
                type="number"
                value={goalInput}
                onChange={(e) => setGoalInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") handleSetGoal();
                  if (e.key === "Escape") {
                    setShowGoalInput(false);
                    setGoalInput("");
                  }
                }}
                placeholder={t("status.goalPlaceholder")}
                aria-label={t("status.setGoal")}
                className="w-16 h-6 px-1 text-caption rounded-sm border border-control bg-secondary text-foreground outline-hidden focus:border-primary"
                // eslint-disable-next-line jsx-a11y/no-autofocus -- the field opens on the user's own action
                autoFocus
              />
              <button
                onClick={handleSetGoal}
                className="text-caption text-primary hover:text-primary/80"
              >
                {t("common.set")}
              </button>
            </motion.div>
          ) : (
            <motion.button
              key="goal-button"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              onClick={() => setShowGoalInput(true)}
              className={cn("flex items-center gap-1 text-muted-foreground hover:text-foreground transition-colors", STATUS_ITEM)}
              title={t("status.setGoal")}
            >
              <Target size={10} aria-hidden="true" />
              <span>{t("status.goal")}</span>
            </motion.button>
          )}
        </AnimatePresence>

        {/* Save state indicator: announced as it changes */}
        {/* Always mounted, as a live region must be; while empty it gives the
            bar's gap back, so the last item still ends at --chrome-inset. */}
        <span role="status" className="flex items-center empty:-ml-3">
        <AnimatePresence mode="wait">
          {saveState === "saving" && (
            <motion.span
              key="saving"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              className="flex items-center gap-1 text-muted-foreground"
            >
              <Loader2 size={10} className="animate-spin" aria-hidden="true" />
              {t("editor.saving")}
            </motion.span>
          )}
          {saveState === "saved" && (
            <motion.span
              key="saved"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              className="flex items-center gap-1 text-success"
            >
              <Check size={10} aria-hidden="true" />
              {t("editor.saved")}
            </motion.span>
          )}
          {saveState === "idle" && isUnsaved && (
            <motion.span
              key="unsaved"
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              exit={{ opacity: 0 }}
              className="text-muted-foreground"
            >
              {t("editor.unsaved")}
            </motion.span>
          )}
        </AnimatePresence>
        </span>
      </div>
    </motion.div>
  );
});

/** Words written and active minutes in this session, refreshed every 10 seconds. */
function SessionStats() {
  const { t } = useTranslation();
  const { getStats } = useSessionStats();
  const [sessionDisplay, setSessionDisplay] = useState({ wordsWritten: 0, activeMinutes: 0 });
  const prevSessionRef = useRef(sessionDisplay);

  // Update session stats every 10 seconds, with change-detection guard
  useEffect(() => {
    const interval = setInterval(() => {
      const next = getStats();
      const prev = prevSessionRef.current;
      if (next.wordsWritten !== prev.wordsWritten || next.activeMinutes !== prev.activeMinutes) {
        prevSessionRef.current = next;
        setSessionDisplay(next);
      }
    }, 10_000);
    // eslint-disable-next-line react-hooks/set-state-in-effect -- initial sync from external session-stats source
    setSessionDisplay(getStats());
    return () => clearInterval(interval);
  }, [getStats]);

  if (sessionDisplay.wordsWritten === 0) return null;
  return (
    <>
      <StatusDivider />
      <span className="flex items-center gap-1" title={t("status.sessionWords")}>
        <Pen size={9} aria-hidden="true" />
        +{sessionDisplay.wordsWritten}
      </span>
      {sessionDisplay.activeMinutes > 0 && (
        <span>{sessionDisplay.activeMinutes}{t("status.mActive")}</span>
      )}
    </>
  );
}
