import { useEffect, useRef } from "react";
import type { Node as ProseMirrorNode } from "@tiptap/pm/model";
import type { Transaction } from "@tiptap/pm/state";
import { useAppStore } from "@/stores/app-store";
import { upsertDailyRecord, todayKey, calculateLongestStreak, getTodayRecord, type WritingStats } from "@/lib/writing-stats";
import { NEW_FILE } from "@/lib/path-utils";
import { getDeviceId } from "@/lib/device-id";
import { countWords } from "@/lib/doc-stats";

interface SessionStats {
  wordsWritten: number;
  sessionStartTime: number;
  lastActivityTime: number;
}

const IDLE_THRESHOLD = 30_000; // 30 seconds without typing = idle
const FLUSH_INTERVAL = 60_000; // flush to store every 60 seconds

let sessionStats: SessionStats = {
  wordsWritten: 0,
  sessionStartTime: Date.now(),
  lastActivityTime: Date.now(),
};

/**
 * Net words added this session, summed edit by edit. Measuring each edit
 * against its own "before" document, instead of the whole document against a
 * word count taken at session start, keeps tab switches out of the total: the
 * editor instance is shared by every tab, so a start-of-session baseline would
 * count opening a longer document as words written.
 */
let sessionNetWords = 0;

/**
 * Accumulated active time from completed activity windows, in milliseconds.
 * Kept unrounded: keystrokes usually land well under a second apart, and
 * rounding each gap to whole seconds turned continuous typing into zero.
 */
let accumulatedActiveMs = 0;

/**
 * What the store already holds of this session, so each flush adds only the
 * difference. Starting from zero, not from a baseline taken at the first
 * flush: the session total is counted edit by edit from its start, and that
 * baseline dropped the words of the first minute from the day's record.
 */
let lastFlushedWords = 0;
let lastFlushedSeconds = 0;

/** Compute total active seconds: accumulated + current window if not idle */
function getTotalActiveSeconds(now = Date.now()): number {
  let totalMs = accumulatedActiveMs;
  const sinceLastActivity = now - sessionStats.lastActivityTime;
  if (sinceLastActivity < IDLE_THRESHOLD) {
    totalMs += sinceLastActivity;
  }
  return Math.round(totalMs / 1000);
}

export function resetSession(now = Date.now()) {
  sessionStats = {
    wordsWritten: 0,
    sessionStartTime: now,
    lastActivityTime: now,
  };
  sessionNetWords = 0;
  accumulatedActiveMs = 0;
  lastFlushedWords = 0;
  lastFlushedSeconds = 0;
}

/**
 * Account for one editor "update". `before` is the document the edit started
 * from, `after` the editor's document once it (and any appended transactions)
 * applied. Tab switches re-emit "update" with an empty transaction (see
 * notifyEditorContentSwapped), which is neither writing nor activity.
 */
export function recordEditorUpdate(
  before: ProseMirrorNode,
  after: ProseMirrorNode,
  docChanged: boolean,
  now = Date.now(),
) {
  if (!docChanged) return;

  sessionNetWords += countWords(after) - countWords(before);
  sessionStats.wordsWritten = Math.max(0, sessionNetWords);

  // Accumulate active time from last activity window
  const elapsed = now - sessionStats.lastActivityTime;
  if (elapsed < IDLE_THRESHOLD) {
    accumulatedActiveMs += elapsed;
  }

  sessionStats.lastActivityTime = now;
}

export function getSessionStats(now = Date.now()) {
  const totalActive = getTotalActiveSeconds(now);
  const minutes = Math.floor(totalActive / 60);
  const wordsPerMinute = minutes > 0
    ? Math.round(sessionStats.wordsWritten / minutes)
    : 0;

  return {
    wordsWritten: sessionStats.wordsWritten,
    activeMinutes: minutes,
    activeSeconds: totalActive,
    wordsPerMinute,
  };
}

/**
 * Session words the store does not hold yet. The day's record already
 * contains every flushed word of the session: adding the whole session total
 * to it counted those words twice.
 */
export function getUnflushedSessionWords(): number {
  return Math.max(0, sessionStats.wordsWritten - lastFlushedWords);
}

/** Today's words: those the store holds plus the session's still unflushed. */
export function getWordsToday(stats: WritingStats): number {
  return (getTodayRecord(stats)?.wordsWritten ?? 0) + getUnflushedSessionWords();
}

export function flushToStore() {
  const currentWords = sessionStats.wordsWritten;
  const totalActive = getTotalActiveSeconds();
  const wordsDelta = currentWords - lastFlushedWords;
  const secondsDelta = totalActive - lastFlushedSeconds;

  // Nothing new to flush
  if (wordsDelta <= 0 && secondsDelta <= 0) return;

  const state = useAppStore.getState();
  const currentFile = state.currentFile;
  const dailyGoal = state.settings.dailyWordGoal;
  const files = currentFile && currentFile !== NEW_FILE ? [currentFile] : [];
  const date = todayKey();

  state.updateWritingStats((stats) => {
    const updated = upsertDailyRecord(
      stats,
      date,
      { words: Math.max(0, wordsDelta), seconds: Math.max(0, secondsDelta), pomodoros: 0 },
      files,
      getDeviceId(),
    );

    // Update longest streak if daily goal is set
    if (dailyGoal > 0) {
      const longest = calculateLongestStreak(updated.daily, dailyGoal);
      if (longest > updated.longestStreak) {
        return { ...updated, longestStreak: longest };
      }
    }

    return updated;
  });

  lastFlushedWords = currentWords;
  lastFlushedSeconds = totalActive;
}

export function useSessionStats() {
  const editor = useAppStore((s) => s.editor);
  const initializedRef = useRef(false);

  // Initialize session on first editor mount
  useEffect(() => {
    if (!editor || initializedRef.current) return;
    initializedRef.current = true;
    resetSession();
  }, [editor]);

  // Track word count changes and active time
  useEffect(() => {
    if (!editor) return;

    const handleUpdate = ({ transaction }: { transaction: Transaction }) => {
      recordEditorUpdate(transaction.before, editor.state.doc, transaction.docChanged);
    };

    editor.on("update", handleUpdate);
    return () => { editor.off("update", handleUpdate); };
  }, [editor]);

  // Periodic flush to store (every 60s)
  useEffect(() => {
    const interval = setInterval(flushToStore, FLUSH_INTERVAL);
    return () => clearInterval(interval);
  }, []);

  // Flush on window blur / visibility change
  useEffect(() => {
    const handleVisibilityChange = () => {
      if (document.hidden) flushToStore();
    };
    const handleBlur = () => flushToStore();

    window.addEventListener("blur", handleBlur);
    document.addEventListener("visibilitychange", handleVisibilityChange);
    return () => {
      window.removeEventListener("blur", handleBlur);
      document.removeEventListener("visibilitychange", handleVisibilityChange);
    };
  }, []);

  return { getStats: getSessionStats };
}
