import { useState, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useEditorState } from "@tiptap/react";
import { countWords } from "@/lib/doc-stats";
import { motion, useReducedMotion } from "@/lib/motion";
import { useAppStore } from "@/stores/app-store";
import { useEditorDocVersion } from "@/hooks/useEditorDocVersion";
import { getWordsToday } from "@/hooks/useSessionStats";
import {
  getLastNDays,
  getAllTimeWords,
  getTodayRecord,
  calculateCurrentStreak,
  formatDuration,
} from "@/lib/writing-stats";
import { analyzeWordFrequency, extractPlainText } from "@/lib/word-frequency";
import { getFileName } from "@/lib/path-utils";
import { Flame, Calendar, TrendingUp, BarChart3 } from "lucide-react";

type ViewMode = "daily" | "weekly" | "monthly" | "frequency";

const VIEW_TABS: { key: ViewMode; labelKey: string }[] = [
  { key: "daily", labelKey: "stats.today" },
  { key: "weekly", labelKey: "stats.week" },
  { key: "monthly", labelKey: "stats.month" },
  { key: "frequency", labelKey: "stats.frequency" },
];

/** Map a word count to a color intensity level (0-4) for the contribution grid */
function intensityLevel(words: number, maxWords: number): number {
  if (words === 0 || maxWords === 0) return 0;
  const ratio = words / maxWords;
  if (ratio < 0.25) return 1;
  if (ratio < 0.5) return 2;
  if (ratio < 0.75) return 3;
  return 4;
}

const INTENSITY_CLASSES = [
  "bg-foreground/5",
  "bg-primary/20",
  "bg-primary/40",
  "bg-primary/60",
  "bg-primary/80",
];

/** Chart data as a table that only assistive technology sees. */
function ChartTable({
  caption,
  dayHeader,
  wordsHeader,
  rows,
}: {
  caption: string;
  dayHeader: string;
  wordsHeader: string;
  rows: { label: string; words: string }[];
}) {
  return (
    <table className="sr-only">
      <caption>{caption}</caption>
      <thead>
        <tr>
          <th scope="col">{dayHeader}</th>
          <th scope="col">{wordsHeader}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map((row) => (
          <tr key={row.label}>
            <th scope="row">{row.label}</th>
            <td>{row.words}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export function StatsPanel() {
  const { t } = useTranslation();
  const reduceMotion = useReducedMotion();
  const spring = reduceMotion ? { duration: 0 } : { type: "spring" as const, stiffness: 300, damping: 30 };
  const writingStats = useAppStore((s) => s.writingStats);
  const dailyWordGoal = useAppStore((s) => s.settings.dailyWordGoal);
  const [viewMode, setViewMode] = useState<ViewMode>("daily");

  const todayRecord = getTodayRecord(writingStats);
  const currentStreak = useMemo(
    () => calculateCurrentStreak(writingStats.daily, dailyWordGoal),
    [writingStats.daily, dailyWordGoal],
  );

  const last7Days = useMemo(
    () => (viewMode === "weekly" ? getLastNDays(writingStats.daily, 7) : []),
    [writingStats.daily, viewMode],
  );
  const last30Days = useMemo(
    () => (viewMode === "monthly" ? getLastNDays(writingStats.daily, 30) : []),
    [writingStats.daily, viewMode],
  );

  const weeklyTotal = useMemo(() => last7Days.reduce((sum, d) => sum + d.words, 0), [last7Days]);
  const monthlyTotal = useMemo(() => last30Days.reduce((sum, d) => sum + d.words, 0), [last30Days]);
  const maxDayWords7 = useMemo(() => Math.max(...last7Days.map((d) => d.words), 1), [last7Days]);
  const maxDayWords30 = useMemo(() => Math.max(...last30Days.map((d) => d.words), 1), [last30Days]);
  const allTimeWords = useMemo(() => getAllTimeWords(writingStats), [writingStats]);

  // Word frequency analysis. The editor instance is reused across tab
  // switches (and stays alive for the whole session while typing), so its
  // identity never changes: recompute when its document changes instead,
  // and only while the frequency view is the one showing.
  const editor = useAppStore((s) => s.editor);
  const language = useAppStore((s) => s.settings.language);
  const docVersion = useEditorDocVersion(editor, viewMode === "frequency");
  // Today's words count the session's too, which reach the store once a
  // minute: the status bar adds them the same way. The panel re-renders when
  // the document's word count changes, and only while its day view shows.
  const sidebarOpen = useAppStore((s) => s.sidebarOpen);
  useEditorState({
    editor,
    selector: ({ editor: e }) => (e && sidebarOpen && viewMode === "daily" ? countWords(e.state.doc) : 0),
  });
  const wordsToday = getWordsToday(writingStats);

  const wordFrequency = useMemo(() => {
    if (viewMode !== "frequency" || !editor) return null;
    const text = extractPlainText(editor);
    return analyzeWordFrequency(text, language);
    // `docVersion` is part of the identity even though it's unused inside the callback
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [viewMode, editor, language, docVersion]);

  return (
    <div className="flex flex-col h-full">
      {/* View mode tabs */}
      <div
        role="tablist"
        aria-label={t("stats.viewsLabel")}
        onKeyDown={(e) => {
          if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
          const tabs = Array.from(e.currentTarget.querySelectorAll<HTMLElement>('[role="tab"]'));
          const index = tabs.indexOf(document.activeElement as HTMLElement);
          if (index === -1) return;
          e.preventDefault();
          const next =
            e.key === "Home"
              ? 0
              : e.key === "End"
                ? tabs.length - 1
                : (index + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length;
          tabs[next]?.focus();
        }}
        className="flex items-center gap-0.5 px-3 py-2"
        style={{ borderBottom: "1px solid var(--border)" }}
      >
        {VIEW_TABS.map(({ key, labelKey }) => (
          <button
            key={key}
            role="tab"
            aria-selected={viewMode === key}
            tabIndex={viewMode === key ? 0 : -1}
            onClick={() => setViewMode(key)}
            className={`px-2 py-1 rounded-md text-caption transition-colors ${
              viewMode === key
                ? "bg-foreground/5 text-foreground font-medium"
                : "text-muted-foreground hover:text-foreground"
            }`}
          >
            {t(labelKey)}
          </button>
        ))}
      </div>

      <div role="tabpanel" aria-label={t(VIEW_TABS.find((v) => v.key === viewMode)!.labelKey)} className="flex-1 overflow-y-auto px-3 py-3 space-y-4">
        {/* ── Daily View ─────────────────────────── */}
        {viewMode === "daily" && (
          <>
            {/* Words today */}
            <div className="space-y-1.5">
              <div className="flex items-center justify-between">
                <span className="text-caption uppercase tracking-wider text-muted-foreground">
                  {t("stats.wordsToday")}
                </span>
                <span className="text-sm font-medium text-foreground tabular-nums">
                  {wordsToday.toLocaleString(language)}
                </span>
              </div>

              {dailyWordGoal > 0 && (
                <div className="space-y-1">
                  <div
                    role="progressbar"
                    aria-label={t("stats.goalProgress")}
                    aria-valuemin={0}
                    aria-valuemax={dailyWordGoal}
                    aria-valuenow={Math.min(wordsToday, dailyWordGoal)}
                    className="w-full h-1.5 rounded-full bg-foreground/10 overflow-hidden"
                  >
                    <motion.div
                      className="h-full rounded-full bg-primary"
                      initial={{ width: 0 }}
                      animate={{
                        width: `${Math.min(100, Math.round((wordsToday / dailyWordGoal) * 100))}%`,
                      }}
                      transition={spring}
                    />
                  </div>
                  <div className="flex justify-between text-caption text-muted-foreground">
                    <span>0</span>
                    <span>
                      {wordsToday >= dailyWordGoal && (
                        <span className="text-foreground">{t("stats.goalReached")} </span>
                      )}
                      {t("stats.goalLabel", { count: dailyWordGoal.toLocaleString(language) })}
                    </span>
                  </div>
                </div>
              )}
            </div>

            {/* Active time */}
            <div className="flex items-center justify-between">
              <span className="text-caption uppercase tracking-wider text-muted-foreground">
                {t("stats.activeTime")}
              </span>
              <span className="text-xs text-muted-foreground">
                {formatDuration(todayRecord?.activeSeconds ?? 0)}
              </span>
            </div>

            {/* Files worked on */}
            {todayRecord && todayRecord.filesWorkedOn.length > 0 && (
              <div className="space-y-1">
                <span className="text-caption uppercase tracking-wider text-muted-foreground">
                  {t("stats.files")}
                </span>
                <div className="space-y-0.5">
                  {todayRecord.filesWorkedOn.map((f) => (
                    <div
                      key={f}
                      className="text-caption text-muted-foreground truncate"
                      title={f}
                    >
                      {getFileName(f)}
                    </div>
                  ))}
                </div>
              </div>
            )}
          </>
        )}

        {/* ── Weekly View ────────────────────────── */}
        {viewMode === "weekly" && (
          <>
            <div className="flex items-center justify-between">
              <span className="text-caption uppercase tracking-wider text-muted-foreground">
                {t("stats.thisWeek")}
              </span>
              <span className="text-sm font-medium text-foreground tabular-nums">
                {weeklyTotal.toLocaleString(language)} {t("common.words")}
              </span>
            </div>

            {/* Bar chart */}
            <div aria-hidden="true" className="flex items-end gap-1 h-20">
              {last7Days.map(({ date, words }) => {
                const height = maxDayWords7 > 0 ? (words / maxDayWords7) * 100 : 0;
                const dayLabel = new Date(date + "T12:00:00").toLocaleDateString(language, {
                  weekday: "short",
                });
                return (
                  <div
                    key={date}
                    className="flex-1 flex flex-col items-center gap-0.5"
                    title={t("stats.wordsOnDay", { day: dayLabel, count: words.toLocaleString(language) })}
                  >
                    <span className="text-caption text-muted-foreground tabular-nums">
                      {words > 0 ? words.toLocaleString(language) : ""}
                    </span>
                    <div className="w-full flex items-end" style={{ height: "60px" }}>
                      <motion.div
                        className="w-full rounded-t bg-primary/60"
                        initial={{ height: 0 }}
                        animate={{ height: `${Math.max(height > 0 ? 4 : 0, height)}%` }}
                        transition={{ ...spring, delay: reduceMotion ? 0 : 0.05 }}
                      />
                    </div>
                    <span className="text-caption text-muted-foreground">
                      {dayLabel.slice(0, 2)}
                    </span>
                  </div>
                );
              })}
            </div>
            {/* The same numbers as a table, for whoever cannot see the bars. */}
            <ChartTable
              caption={t("stats.thisWeek")}
              dayHeader={t("stats.colDay")}
              wordsHeader={t("common.words")}
              rows={last7Days.map(({ date, words }) => ({
                label: new Date(date + "T12:00:00").toLocaleDateString(language, { weekday: "long", day: "numeric", month: "short" }),
                words: words.toLocaleString(language),
              }))}
            />
          </>
        )}

        {/* ── Monthly View ───────────────────────── */}
        {viewMode === "monthly" && (
          <>
            <div className="flex items-center justify-between">
              <span className="text-caption uppercase tracking-wider text-muted-foreground">
                {t("stats.last30Days")}
              </span>
              <span className="text-sm font-medium text-foreground tabular-nums">
                {monthlyTotal.toLocaleString(language)} {t("common.words")}
              </span>
            </div>

            {/* Contribution grid: 5 rows × 6 cols */}
            <div aria-hidden="true" className="grid grid-cols-6 gap-1">
              {last30Days.map(({ date, words }) => {
                const level = intensityLevel(words, maxDayWords30);
                const dayLabel = new Date(date + "T12:00:00").toLocaleDateString(language, {
                  month: "short",
                  day: "numeric",
                });
                return (
                  <div
                    key={date}
                    className={`aspect-square rounded-sm ${INTENSITY_CLASSES[level]} cursor-default`}
                    title={t("stats.wordsOnDay", { day: dayLabel, count: words.toLocaleString(language) })}
                  />
                );
              })}
            </div>

            <ChartTable
              caption={t("stats.last30Days")}
              dayHeader={t("stats.colDay")}
              wordsHeader={t("common.words")}
              rows={last30Days.map(({ date, words }) => ({
                label: new Date(date + "T12:00:00").toLocaleDateString(language, { weekday: "short", day: "numeric", month: "short" }),
                words: words.toLocaleString(language),
              }))}
            />

            {/* Legend */}
            <div aria-hidden="true" className="flex items-center gap-1 justify-end">
              <span className="text-caption text-muted-foreground">{t("stats.less")}</span>
              {INTENSITY_CLASSES.map((cls, i) => (
                <div
                  key={i}
                  className={`w-2.5 h-2.5 rounded-sm ${cls}`}
                />
              ))}
              <span className="text-caption text-muted-foreground">{t("stats.more")}</span>
            </div>
          </>
        )}

        {/* ── Frequency View ───────────────────────── */}
        {viewMode === "frequency" && wordFrequency && (
          <>
            {/* Summary stats */}
            <div className="grid grid-cols-3 gap-2">
              <div className="flex flex-col items-center p-2 rounded-lg bg-foreground/5">
                <span className="text-sm font-medium text-foreground tabular-nums">
                  {wordFrequency.totalWords.toLocaleString(language)}
                </span>
                <span className="text-caption text-muted-foreground">{t("stats.freqTotal")}</span>
              </div>
              <div className="flex flex-col items-center p-2 rounded-lg bg-foreground/5">
                <span className="text-sm font-medium text-foreground tabular-nums">
                  {wordFrequency.uniqueWords.toLocaleString(language)}
                </span>
                <span className="text-caption text-muted-foreground">{t("stats.freqUnique")}</span>
              </div>
              <div className="flex flex-col items-center p-2 rounded-lg bg-foreground/5">
                <span className="text-sm font-medium text-foreground tabular-nums">
                  {wordFrequency.totalAnalyzed.toLocaleString(language)}
                </span>
                <span className="text-caption text-muted-foreground">{t("stats.freqAnalyzed")}</span>
              </div>
            </div>

            {/* Top words list */}
            <div className="space-y-0.5">
              <div className="flex items-center gap-1.5 mb-2">
                <BarChart3 size={12} className="text-primary" aria-hidden="true" />
                <span className="text-caption uppercase tracking-wider text-muted-foreground">
                  {t("stats.freqTopWords")}
                </span>
              </div>
              {wordFrequency.entries.slice(0, 50).map((entry, i) => {
                const maxCount = wordFrequency.entries[0]?.count ?? 1;
                const barWidth = (entry.count / maxCount) * 100;
                return (
                  <div
                    key={entry.word}
                    className="flex items-center gap-2 py-0.5 group"
                  >
                    <span className="text-caption text-muted-foreground w-4 text-right tabular-nums">
                      {i + 1}
                    </span>
                    <span className="text-caption text-foreground font-medium w-24 truncate" title={entry.word}>
                      {entry.word}
                    </span>
                    <div className="flex-1 h-3 rounded-sm bg-foreground/5 overflow-hidden">
                      <motion.div
                        className="h-full rounded-sm bg-primary/40"
                        initial={{ width: 0 }}
                        animate={{ width: `${barWidth}%` }}
                        transition={{ ...spring, delay: reduceMotion ? 0 : i * 0.01 }}
                      />
                    </div>
                    <span className="text-caption text-muted-foreground tabular-nums w-8 text-right">
                      {entry.count}
                    </span>
                    <span className="text-caption text-muted-foreground tabular-nums w-10 text-right">
                      {entry.percent.toLocaleString(language, { minimumFractionDigits: 1, maximumFractionDigits: 1 })}%
                    </span>
                  </div>
                );
              })}
              {wordFrequency.entries.length === 0 && (
                <div className="text-center text-caption text-muted-foreground py-4">
                  {t("stats.freqEmpty")}
                </div>
              )}
            </div>
          </>
        )}

        {/* ── Streaks (always visible) ───────────── */}
        {dailyWordGoal > 0 && (
          <div className="pt-3 space-y-2" style={{ borderTop: "1px solid var(--border)" }}>
            <div className="flex items-center gap-1.5">
              <Flame size={12} className="text-warning" aria-hidden="true" />
              <span className="text-caption uppercase tracking-wider text-muted-foreground">
                {t("stats.streaks")}
              </span>
            </div>
            <div className="grid grid-cols-2 gap-2">
              <div className="flex flex-col items-center p-2 rounded-lg bg-foreground/5">
                <span className="text-lg font-medium text-foreground tabular-nums">
                  {currentStreak}
                </span>
                <span className="text-caption text-muted-foreground">{t("stats.current")}</span>
              </div>
              <div className="flex flex-col items-center p-2 rounded-lg bg-foreground/5">
                <span className="text-lg font-medium text-foreground tabular-nums">
                  {writingStats.longestStreak}
                </span>
                <span className="text-caption text-muted-foreground">{t("stats.longest")}</span>
              </div>
            </div>
          </div>
        )}

        {/* ── Quick stats summary ────────────────── */}
        <div className="pt-3 space-y-1.5" style={{ borderTop: "1px solid var(--border)" }}>
          <div className="flex items-center justify-between">
            <span className="text-caption text-muted-foreground flex items-center gap-1">
              <Calendar size={10} aria-hidden="true" />
              {t("stats.daysTracked")}
            </span>
            <span className="text-caption text-muted-foreground tabular-nums">
              {writingStats.daily.length}
            </span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-caption text-muted-foreground flex items-center gap-1">
              <TrendingUp size={10} aria-hidden="true" />
              {t("stats.allTimeWords")}
            </span>
            <span className="text-caption text-muted-foreground tabular-nums">
              {allTimeWords.toLocaleString(language)}
            </span>
          </div>
        </div>
      </div>
    </div>
  );
}
