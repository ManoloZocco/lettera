import { useTranslation } from "react-i18next";
import { useEditorState, type Editor } from "@tiptap/react";
import { X } from "lucide-react";
import { motion, AnimatePresence } from "@/lib/motion";
import { useAppStore } from "@/stores/app-store";
import { useCursorStore } from "@/stores/cursor-store";
import { getWordsToday } from "@/hooks/useSessionStats";
import { countCharacters, countWords } from "@/lib/doc-stats";
import { Button } from "@/components/ui/Button";
import { cn } from "@/lib/utils";
import { STATUS_ITEM, StatusDivider } from "./status-chrome";

// The parts of the status bar that follow the document or the cursor (see
// StatusBar). Each listens to the editor through `useEditorState`, which
// re-renders only when what it selects changes. The selectors read the `editor`
// prop, not the snapshot's: after a switch of pane the snapshot keeps the
// previous editor until that editor's next transaction.

function documentCounts(editor: Editor) {
  const { doc, selection } = editor.state;
  const { from, to, empty } = selection;
  const selectedText = empty ? "" : doc.textBetween(from, to, " ");
  return {
    words: countWords(doc),
    chars: countCharacters(doc),
    empty,
    selectedWords: empty ? 0 : selectedText.trim().split(/\s+/).filter(Boolean).length,
    selectedChars: empty ? 0 : to - from,
  };
}

/** Words, characters (with the selection's own counts) and reading time. */
export function DocumentCounts({ editor }: { editor: Editor }) {
  const { t } = useTranslation();
  const { words, chars, empty, selectedWords, selectedChars } = useEditorState({
    editor,
    selector: () => documentCounts(editor),
  });
  const readingTime = Math.max(1, Math.ceil(words / 200));

  return (
    <>
      <div className="flex items-center gap-1">
        <span>{words.toLocaleString()} {t("common.words")}</span>
        {!empty && selectedWords > 0 && (
          <>
            <span aria-hidden="true" className="text-primary font-medium">({selectedWords})</span>
            <span className="sr-only">{t("statusBar.selectedWords", { count: selectedWords })}</span>
          </>
        )}
      </div>
      <div className="flex items-center gap-1">
        <span>{chars.toLocaleString()} {t("common.chars")}</span>
        {!empty && (
          <>
            <span aria-hidden="true" className="text-primary font-medium">({selectedChars})</span>
            <span className="sr-only">{t("statusBar.selectedChars", { count: selectedChars })}</span>
          </>
        )}
      </div>
      <span>{readingTime} {t("status.minRead")}</span>
    </>
  );
}

/**
 * Line and column of the cursor, which open Go to line. The editor publishes
 * them in the cursor store (TipTapEditor), so they are not computed twice.
 */
export function CursorPosition({ paneIndex }: { paneIndex?: 0 | 1 }) {
  const { t } = useTranslation();
  const pane = useAppStore((s) => paneIndex ?? s.activePaneIndex);
  const { line, col } = useCursorStore((s) => s.positions[pane]);
  return (
    <button
      onClick={() => useAppStore.getState().requestGoToLine()}
      className={cn("tabular-nums text-muted-foreground hover:text-foreground transition-colors", STATUS_ITEM)}
      title={t("statusBar.cursorPosition", "Go to line")}
    >
      {t("statusBar.ln", "Ln")} {line} · {t("statusBar.col", "Col")} {col}
    </button>
  );
}

/**
 * Progress towards the daily word goal: the words already flushed to the store
 * plus the session's unflushed ones, which grow as the user types.
 */
export function DailyGoalProgress({ editor }: { editor: Editor }) {
  const { t } = useTranslation();
  const dailyWordGoal = useAppStore((s) => s.settings.dailyWordGoal);
  const writingStats = useAppStore((s) => s.writingStats);
  const hasGoal = dailyWordGoal > 0;
  // The session's words change only when the document's word count does, so
  // that is what re-renders the bar. They are read in the render, which comes
  // after the editor's "update" that records them (useSessionStats).
  useEditorState({ editor, selector: () => (hasGoal ? countWords(editor.state.doc) : 0) });

  const wordsToday = getWordsToday(writingStats);
  const progress = hasGoal ? Math.min(1, wordsToday / dailyWordGoal) : 0;
  const progressPercent = Math.round(progress * 100);
  const goalReached = hasGoal && wordsToday >= dailyWordGoal;

  return (
    <AnimatePresence mode="wait">
      {hasGoal && (
        <motion.div
          key="goal-progress"
          initial={{ opacity: 0, width: 0 }}
          animate={{ opacity: 1, width: "auto" }}
          exit={{ opacity: 0, width: 0 }}
          className="flex items-center gap-3 overflow-hidden"
        >
          <StatusDivider />
          <div className="flex items-center gap-1.5">
            <div
              role="progressbar"
              aria-label={t("stats.goalProgress")}
              aria-valuemin={0}
              aria-valuemax={dailyWordGoal}
              aria-valuenow={Math.min(wordsToday, dailyWordGoal)}
              className="w-16 h-1.5 rounded-full bg-foreground/10 overflow-hidden"
            >
              <motion.div
                className={`h-full rounded-full ${
                  goalReached
                    ? "bg-success"
                    : "bg-primary"
                }`}
                initial={{ width: 0 }}
                animate={{ width: `${progressPercent}%` }}
                transition={{ type: "spring", stiffness: 300, damping: 30 }}
              />
            </div>
            <span className={goalReached ? "text-success" : ""}>
              {progressPercent}%
            </span>
            <span className="text-muted-foreground">
              ({wordsToday.toLocaleString()}/{dailyWordGoal.toLocaleString()})
            </span>
            <Button variant="ghost" size="icon"
              onClick={() => useAppStore.getState().setDailyWordGoal(0)}
              aria-label={t("status.clearGoal")}
              title={t("status.clearGoal")}
            >
              <X size={12} aria-hidden="true" />
            </Button>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
