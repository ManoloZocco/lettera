import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  applyRetention,
  calculateCurrentStreak,
  calculateLongestStreak,
  getAllTimeWords,
  mergeWritingStats,
  receiveWritingStats,
  todayKey,
  upsertDailyRecord,
  type WritingStats,
} from "./writing-stats";

const empty: WritingStats = { daily: [], monthly: [], longestStreak: 0 };
const write = (stats: WritingStats, date: string, words: number, device?: string) =>
  upsertDailyRecord(stats, date, { words, seconds: words, pomodoros: 1 }, [`/${device ?? "x"}.md`], device);

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date("2026-06-15T12:00:00Z"));
});
afterEach(() => vi.useRealTimers());

describe("the day of a record", () => {
  const zone = process.env.TZ;
  afterEach(() => {
    if (zone === undefined) delete process.env.TZ;
    else process.env.TZ = zone;
  });

  it.each([
    ["Europe/Rome", "2026-06-15T22:30:00Z", "2026-06-16"],
    ["America/New_York", "2026-06-16T02:30:00Z", "2026-06-15"],
  ])("is the one of the calendar in %s", (tz, now, day) => {
    process.env.TZ = tz;
    vi.setSystemTime(new Date(now));
    expect(todayKey()).toBe(day);
  });

  it.each(["Europe/Rome", "America/New_York", "Pacific/Auckland"])("follows the one before across the clock change in %s", (tz) => {
    process.env.TZ = tz;
    vi.setSystemTime(new Date("2026-03-31T10:00:00Z"));
    const daily = Array.from({ length: 31 }, (_, i) => `2026-03-${String(i + 1).padStart(2, "0")}`).flatMap(
      (date) => write(empty, date, 500).daily,
    );
    expect(calculateLongestStreak(daily, 500)).toBe(31);
    expect(calculateCurrentStreak(daily, 500)).toBe(31);
  });
});

describe("applyRetention", () => {
  it("never loses a word, whatever day the app is opened on", () => {
    let stats = empty;
    const start = Date.UTC(2026, 0, 1, 12);
    for (let i = 0; i < 800; i++) {
      vi.setSystemTime(start + i * 86_400_000);
      stats = applyRetention(stats);
      stats = write(stats, new Date().toISOString().slice(0, 10), 1000, "a");
    }
    expect(getAllTimeWords(stats)).toBe(800_000);
    expect(stats.daily.length).toBeGreaterThanOrEqual(365);
    expect(stats.daily.length).toBeLessThanOrEqual(397);
    const march = stats.monthly.find((m) => m.month === "2026-03");
    expect(march).toMatchObject({ totalWords: 31_000, averageDailyWords: 1000 });
    expect(march?.byDevice).toEqual({ a: { words: 31_000, seconds: 31_000, pomodoros: 31 } });
  });

  it("adds late days to a month that already has its total", () => {
    const month = {
      month: "2025-01",
      totalWords: 100,
      totalActiveSeconds: 10,
      totalPomodoros: 1,
      averageDailyWords: 3,
      peakDayWords: 100,
    };
    const stats = applyRetention(write({ ...empty, monthly: [month] }, "2025-01-20", 210));
    expect(stats.daily).toEqual([]);
    expect(stats.monthly[0]).toMatchObject({
      totalWords: 310,
      averageDailyWords: 10,
      peakDayWords: 210,
    });
  });
});

describe("mergeWritingStats", () => {
  const a = write(write(empty, "2026-06-14", 300, "a"), "2026-06-15", 1000, "a");
  const b = write(empty, "2026-06-15", 500, "b");

  it("adds the words of two devices on the same day", () => {
    expect(mergeWritingStats(a, b).daily[0]).toMatchObject({
      date: "2026-06-15",
      wordsWritten: 1500,
      filesWorkedOn: ["/a.md", "/b.md"],
    });
  });

  it("gives the same result in any order and however many times", () => {
    const merged = mergeWritingStats(a, b);
    expect(JSON.stringify(mergeWritingStats(b, a))).toBe(JSON.stringify(merged));
    expect(JSON.stringify(mergeWritingStats(merged, a))).toBe(JSON.stringify(merged));
    expect(JSON.stringify(mergeWritingStats(merged, merged))).toBe(JSON.stringify(merged));
  });

  it("does not add up counts from before devices were told apart", () => {
    const old = write(empty, "2026-06-15", 700);
    const mine = write(old, "2026-06-15", 100, "a");
    const theirs = write(old, "2026-06-15", 50, "b");
    expect(mergeWritingStats(mine, theirs).daily[0]?.wordsWritten).toBe(850);
  });

  it("compares a month as a month when only one side has aggregated it", () => {
    const both = write(write(empty, "2025-02-03", 10, "a"), "2025-02-20", 5, "b");
    const merged = mergeWritingStats(applyRetention(both), both);
    expect(getAllTimeWords(merged)).toBe(15);
    expect(merged.daily).toEqual([]);
  });
});

describe("receiveWritingStats", () => {
  it("settles after one exchange instead of bouncing for ever", () => {
    const devices = {
      a: write(write(empty, "2026-06-15", 1000, "a"), "2025-03-01", 7, "a"),
      b: write(empty, "2026-06-15", 500, "b"),
    };
    // Each change is sent to the other one, as the auto-save does.
    const inbox: ["a" | "b", string][] = [["b", JSON.stringify(devices.a)]];
    let messages = 0;
    while (inbox.length > 0 && messages < 50) {
      messages++;
      const [to, text] = inbox.shift()!;
      const kept = receiveWritingStats(devices[to], JSON.parse(text) as WritingStats);
      if (!kept) continue;
      devices[to] = kept;
      inbox.push([to === "a" ? "b" : "a", JSON.stringify(kept)]);
    }
    expect(messages).toBeLessThanOrEqual(3);
    expect(getAllTimeWords(devices.a)).toBe(1507);
    expect(devices.b).toEqual(devices.a);
  });

  it("leaves out a device whose version still adds up what it receives", () => {
    const { version: _, ...old } = write(empty, "2026-06-15", 500, "b");
    expect(receiveWritingStats(write(empty, "2026-06-15", 1, "a"), old)).toBeNull();
  });
});
