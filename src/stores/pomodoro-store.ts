import { create } from "zustand";
import { useAppStore } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";
import { getDeviceId } from "@/lib/device-id";
import { todayKey, upsertDailyRecord } from "@/lib/writing-stats";
import i18n from "@/i18n";

export type PomodoroPhase = "idle" | "work" | "break" | "longBreak";

interface PomodoroState {
  phase: PomodoroPhase;
  paused: boolean;
  timeLeftSec: number;
  workSessionsInCycle: number;
  start: () => void;
  /** Pauses, or goes on from where it was paused. */
  pause: () => void;
  stop: () => void;
}

const TICK_MS = 250;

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

function countSession() {
  const { currentFile, updateWritingStats } = useAppStore.getState();
  const files = currentFile && currentFile !== NEW_FILE ? [currentFile] : [];
  const counted = { words: 0, seconds: 0, pomodoros: 1 };
  updateWritingStats((stats) => upsertDailyRecord(stats, todayKey(), counted, files, getDeviceId()));
}

/**
 * The Pomodoro timer. In a store, and not in the status bar that shows it: that
 * one goes away with a code tab or the start screen, and the count must not.
 */
export const usePomodoroStore = create<PomodoroState>((set, get) => {
  /** When the phase ends, or how much of it is left while it is paused. */
  let targetMs = 0;
  let pausedMsLeft = 0;
  let interval: ReturnType<typeof setInterval> | undefined;

  const halt = () => {
    clearInterval(interval);
    interval = undefined;
  };
  const run = () => {
    halt();
    interval = setInterval(tick, TICK_MS);
  };
  const enter = (phase: "work" | "break" | "longBreak", workSessionsInCycle: number) => {
    const { settings } = useAppStore.getState();
    const chosen = {
      work: settings.pomodoroWorkDuration,
      break: settings.pomodoroShortBreakDuration,
      longBreak: settings.pomodoroLongBreakDuration,
    }[phase];
    // From a settings file it can be anything: with nothing to count the phases would never stop changing.
    const minutes = Math.min(Math.max(chosen, 1), 1440);
    targetMs = Date.now() + minutes * 60_000;
    set({ phase, paused: false, timeLeftSec: minutes * 60, workSessionsInCycle });
  };

  function tick() {
    const msLeft = targetMs - Date.now();
    if (msLeft > 0) {
      const timeLeftSec = Math.ceil(msLeft / 1000);
      if (timeLeftSec !== get().timeLeftSec) set({ timeLeftSec });
      return;
    }
    const { phase, workSessionsInCycle } = get();
    if (phase !== "work") {
      enter("work", workSessionsInCycle);
      void maybeNotify("Pomodoro", i18n.t("pomodoro.notify.breakDone"));
      return;
    }
    countSession();
    const done = workSessionsInCycle + 1;
    const isLongBreak = done >= useAppStore.getState().settings.pomodoroSessionsUntilLongBreak;
    enter(isLongBreak ? "longBreak" : "break", isLongBreak ? 0 : done);
    void maybeNotify("Pomodoro", i18n.t(isLongBreak ? "pomodoro.notify.workDoneLong" : "pomodoro.notify.workDone"));
  }

  return {
    phase: "idle",
    paused: false,
    timeLeftSec: 0,
    workSessionsInCycle: 0,
    start: () => {
      enter("work", 0);
      run();
    },
    pause: () => {
      const { phase, paused } = get();
      if (phase === "idle") return;
      if (paused) {
        targetMs = Date.now() + pausedMsLeft;
        run();
      } else {
        pausedMsLeft = Math.max(0, targetMs - Date.now());
        halt();
      }
      set({ paused: !paused });
    },
    stop: () => {
      halt();
      set({ phase: "idle", paused: false, timeLeftSec: 0, workSessionsInCycle: 0 });
    },
  };
});
