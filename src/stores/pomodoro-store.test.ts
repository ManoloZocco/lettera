import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// The system notification is the plugin's job: what Lettera owes it is the
// right title and body at the right moment.
vi.mock("@tauri-apps/plugin-notification", () => ({
  isPermissionGranted: vi.fn(async () => true),
  requestPermission: vi.fn(async () => "granted"),
  sendNotification: vi.fn(),
}));

import { sendNotification } from "@tauri-apps/plugin-notification";
import i18n from "@/i18n";
import { useAppStore } from "@/stores/app-store";
import { usePomodoroStore } from "./pomodoro-store";

const timer = () => usePomodoroStore.getState();
const minutes = (count: number) => vi.advanceTimersByTimeAsync(count * 60_000 + 250);

beforeEach(async () => {
  vi.useFakeTimers();
  vi.mocked(sendNotification).mockClear();
  await i18n.changeLanguage("it");
  const { settings } = useAppStore.getState();
  useAppStore.setState({
    settings: {
      ...settings,
      pomodoroWorkDuration: 1,
      pomodoroShortBreakDuration: 1,
      pomodoroLongBreakDuration: 2,
      pomodoroSessionsUntilLongBreak: 2,
    },
  });
});

afterEach(() => {
  timer().stop();
  vi.useRealTimers();
});

describe("Pomodoro notifications", () => {
  it("a fine sessione e a fine pausa la notifica dice cosa succede, in italiano", async () => {
    timer().start();
    for (const body of [
      "Sessione finita: pausa breve.",
      "Pausa finita: si torna a scrivere.",
      "Sessione finita: pausa lunga.",
    ]) {
      await minutes(1);
      expect(sendNotification).toHaveBeenLastCalledWith({ title: "Pomodoro", body });
    }
    expect(timer()).toMatchObject({ phase: "longBreak", timeLeftSec: 120, workSessionsInCycle: 0 });
  });
});

describe("Pomodoro timer", () => {
  it("con una durata di zero nelle impostazioni la fase dura comunque un minuto", () => {
    useAppStore.setState((state) => ({ settings: { ...state.settings, pomodoroWorkDuration: 0 } }));
    usePomodoroStore.getState().start();
    vi.advanceTimersByTime(59_000);
    expect(usePomodoroStore.getState().phase).toBe("work");
    vi.advanceTimersByTime(2_000);
    expect(usePomodoroStore.getState().phase).toBe("break");
  });

  it("does not count the time it is paused", async () => {
    timer().start();
    await vi.advanceTimersByTimeAsync(20_000);
    timer().pause();
    await minutes(5);
    expect(timer()).toMatchObject({ phase: "work", paused: true, timeLeftSec: 40 });
    timer().pause();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(timer()).toMatchObject({ phase: "work", paused: false, timeLeftSec: 30 });
  });

  it("counts a finished session in the statistics, and a break or a stopped one not", async () => {
    const counted = () => useAppStore.getState().writingStats.daily.reduce((sum, day) => sum + (day.pomodorosCompleted ?? 0), 0);
    const before = counted();
    timer().start();
    await minutes(1);
    await minutes(1);
    timer().stop();
    await minutes(5);
    expect(counted()).toBe(before + 1);
    expect(timer().phase).toBe("idle");
  });
});
