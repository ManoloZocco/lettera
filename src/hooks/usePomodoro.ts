import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useAppStore } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";
import { getDeviceId } from "@/lib/device-id";
import { todayKey, upsertDailyRecord } from "@/lib/writing-stats";
import i18n from "@/i18n";

export type PomodoroPhase = "idle" | "work" | "break" | "longBreak";

function formatClampMsToSec(msLeft: number): number {
  return Math.max(0, Math.ceil(msLeft / 1000));
}

async function maybeNotify(title: string, body: string) {
  try {
    const { isPermissionGranted, requestPermission, sendNotification } = await import("@tauri-apps/plugin-notification");
    let permissionGranted = await isPermissionGranted();
    if (!permissionGranted) {
      const permission = await requestPermission();
      permissionGranted = permission === "granted";
    }
    if (permissionGranted) {
      sendNotification({ title, body });
    }
  } catch (err) {
    console.error("Failed to send notification:", err);
  }
}

export function usePomodoro() {
  const updateWritingStats = useAppStore((s) => s.updateWritingStats);
  const currentFile = useAppStore((s) => s.currentFile);
  const settings = useAppStore((s) => s.settings);

  const [phase, setPhase] = useState<PomodoroPhase>("idle");
  const [paused, setPaused] = useState(false);
  const [timeLeftSec, setTimeLeftSec] = useState(0);
  const [workSessionsInCycle, setWorkSessionsInCycle] = useState(0);

  const phaseRef = useRef<PomodoroPhase>(phase);
  const pausedRef = useRef(paused);
  const workSessionsInCycleRef = useRef(workSessionsInCycle);
  // When paused: stores remaining ms at the moment of pause
  const pausedMsLeftRef = useRef<number | null>(null);
  const targetTimeMsRef = useRef<number | null>(null);

  useEffect(() => { phaseRef.current = phase; }, [phase]);
  useEffect(() => { pausedRef.current = paused; }, [paused]);
  useEffect(() => { workSessionsInCycleRef.current = workSessionsInCycle; }, [workSessionsInCycle]);

  const isRunning = phase !== "idle" && !paused;

  const durationsSec = useMemo(
    () => ({
      work: settings.pomodoroWorkDuration * 60,
      break: settings.pomodoroShortBreakDuration * 60,
      longBreak: settings.pomodoroLongBreakDuration * 60,
    }),
    [settings.pomodoroWorkDuration, settings.pomodoroShortBreakDuration, settings.pomodoroLongBreakDuration],
  );

  const stop = useCallback(() => {
    setPhase("idle");
    setPaused(false);
    setTimeLeftSec(0);
    setWorkSessionsInCycle(0);
    targetTimeMsRef.current = null;
    pausedMsLeftRef.current = null;
  }, []);

  const start = useCallback(() => {
    const dur = durationsSec.work;
    setPhase("work");
    setPaused(false);
    setTimeLeftSec(dur);
    setWorkSessionsInCycle(0);
    targetTimeMsRef.current = Date.now() + dur * 1000;
    pausedMsLeftRef.current = null;
  }, [durationsSec.work]);

  const pause = useCallback(() => {
    if (phaseRef.current === "idle") return;
    if (pausedRef.current) {
      // Resume: recalculate target from remaining ms
      const msLeft = pausedMsLeftRef.current ?? 0;
      targetTimeMsRef.current = Date.now() + msLeft;
      pausedMsLeftRef.current = null;
      setPaused(false);
    } else {
      // Pause: store remaining ms
      const target = targetTimeMsRef.current;
      pausedMsLeftRef.current = target ? Math.max(0, target - Date.now()) : 0;
      targetTimeMsRef.current = null;
      setPaused(true);
    }
  }, []);

  const toggle = useCallback(() => {
    if (phaseRef.current === "idle") start();
    else stop();
  }, [start, stop]);

  useEffect(() => {
    if (phase === "idle" || paused) return;

    const interval = window.setInterval(() => {
      const target = targetTimeMsRef.current;
      if (!target) return;

      const msLeft = target - Date.now();
      const nextSec = formatClampMsToSec(msLeft);
      setTimeLeftSec(nextSec);

      if (msLeft > 0) return;

      const completedPhase = phaseRef.current;
      targetTimeMsRef.current = null;

      if (completedPhase === "work") {
        const files = currentFile && currentFile !== NEW_FILE ? [currentFile] : [];
        const date = todayKey();
        const counted = { words: 0, seconds: 0, pomodoros: 1 };
        updateWritingStats((stats) => upsertDailyRecord(stats, date, counted, files, getDeviceId()));

        const nextCount = workSessionsInCycleRef.current + 1;
        const isLongBreak = nextCount >= settings.pomodoroSessionsUntilLongBreak;
        setWorkSessionsInCycle(isLongBreak ? 0 : nextCount);
        setPhase(isLongBreak ? "longBreak" : "break");
        const nextDur = isLongBreak ? durationsSec.longBreak : durationsSec.break;
        setTimeLeftSec(nextDur);
        targetTimeMsRef.current = Date.now() + nextDur * 1000;
        void maybeNotify(
          "Pomodoro",
          i18n.t(isLongBreak ? "pomodoro.notify.workDoneLong" : "pomodoro.notify.workDone"),
        );
        return;
      }

      if (completedPhase === "break" || completedPhase === "longBreak") {
        setPhase("work");
        const nextDur = durationsSec.work;
        setTimeLeftSec(nextDur);
        targetTimeMsRef.current = Date.now() + nextDur * 1000;
        void maybeNotify("Pomodoro", i18n.t("pomodoro.notify.breakDone"));
        return;
      }
    }, 250);

    return () => window.clearInterval(interval);
  }, [phase, paused, currentFile, durationsSec, updateWritingStats, settings.pomodoroSessionsUntilLongBreak]);

  return {
    phase,
    paused,
    timeLeftSec,
    isRunning,
    start,
    pause,
    stop,
    toggle,
    workSessionsInCycle,
  };
}
