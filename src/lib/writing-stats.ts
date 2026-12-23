/**
 * Writing statistics types and helpers.
 * Data is stored as one record per day in writing-stats.json.
 */

// ── Types ─────────────────────────────────────────────────

/** What one device counted in a day, or in a month. It only ever grows. */
export interface DeviceCount {
  words: number;
  seconds: number;
  pomodoros: number;
}

export interface DailyRecord {
  /** ISO date string "YYYY-MM-DD" */
  date: string;
  /** Total words written across all sessions */
  wordsWritten: number;
  /** Total active writing time in seconds */
  activeSeconds: number;
  /** Completed Pomodoro work sessions */
  pomodorosCompleted: number;
  /** File paths worked on (set-union across sessions) */
  filesWorkedOn: string[];
  /**
   * How much of the totals above each device counted. What is in the totals
   * and not here was counted before devices were told apart.
   */
  byDevice?: Record<string, DeviceCount>;
}

export interface MonthlyAggregate {
  /** "YYYY-MM" */
  month: string;
  totalWords: number;
  totalActiveSeconds: number;
  totalPomodoros: number;
  averageDailyWords: number;
  peakDayWords: number;
  /** As in DailyRecord. */
  byDevice?: Record<string, DeviceCount>;
}

/** The format that tells devices apart. */
export const STATS_VERSION = 2;

export interface WritingStats {
  /** STATS_VERSION, or missing in a file written before it. */
  version?: number;
  /** Daily records, newest first, for the last 365 days and the rest of that month */
  daily: DailyRecord[];
  /** Monthly aggregates for the months before */
  monthly: MonthlyAggregate[];
  /** Longest streak ever achieved (survives aggregation) */
  longestStreak: number;
}

// ── Date helpers ──────────────────────────────────────────

/** The day of the user's calendar: in UTC, what is written in Italy after midnight went to the day before. */
export function todayKey(): string {
  const now = new Date();
  return shiftDay(`${now.getFullYear()}-${now.getMonth() + 1}-${now.getDate()}`, 0);
}

/** The day `n` days after a "YYYY-MM-DD" one, whatever the clock does in between. */
function shiftDay(key: string, n: number): string {
  const [year = NaN, month = NaN, day = NaN] = key.split("-").map(Number);
  const time = Date.UTC(year, month - 1, day + n);
  return Number.isNaN(time) ? "" : new Date(time).toISOString().slice(0, 10);
}

function daysAgo(n: number): string {
  return shiftDay(todayKey(), -n);
}

// ── Counts by device ──────────────────────────────────────

type Devices = Record<string, DeviceCount>;

function combineDevices(
  a: Devices | undefined,
  b: Devices | undefined,
  combine: (x: number, y: number) => number,
): Devices | undefined {
  if (!a && !b) return undefined;
  const result: Devices = {};
  // Sorted, so two devices that hold the same counts write the same text.
  for (const id of [...new Set([...Object.keys(a ?? {}), ...Object.keys(b ?? {})])].sort()) {
    const x = a?.[id];
    const y = b?.[id];
    result[id] = {
      words: combine(x?.words ?? 0, y?.words ?? 0),
      seconds: combine(x?.seconds ?? 0, y?.seconds ?? 0),
      pomodoros: combine(x?.pomodoros ?? 0, y?.pomodoros ?? 0),
    };
  }
  return result;
}

function addDevices(a: Devices | undefined, b: Devices | undefined): Devices | undefined {
  return combineDevices(a, b, (x, y) => x + y);
}

interface Counted extends DeviceCount {
  byDevice?: Devices;
}

/**
 * The counts of two copies of the same day, or month. A device's count only
 * grows, so the larger of two is the later one, and the total is the sum of the
 * devices. Merging again what was merged already changes nothing.
 */
function mergeCounts(a: Counted, b: Counted): Counted {
  const byDevice = combineDevices(a.byDevice, b.byDevice, Math.max);
  const total = (field: keyof DeviceCount) => {
    const sum = (devices: Devices | undefined) =>
      Object.values(devices ?? {}).reduce((s, d) => s + d[field], 0);
    // Nobody knows who counted these, so they may be the same words twice.
    const unattributed = Math.max(0, a[field] - sum(a.byDevice), b[field] - sum(b.byDevice));
    return unattributed + sum(byDevice);
  };
  return {
    words: total("words"),
    seconds: total("seconds"),
    pomodoros: total("pomodoros"),
    ...(byDevice ? { byDevice } : {}),
  };
}

// ── Record helpers ────────────────────────────────────────

export function getTodayRecord(stats: WritingStats): DailyRecord | undefined {
  return stats.daily.find((r) => r.date === todayKey());
}

/**
 * Add to the record of a day. `device` is who counted: without it the counts
 * go in the totals alone, and merging cannot tell them from another device's.
 */
export function upsertDailyRecord(
  stats: WritingStats,
  date: string,
  counted: DeviceCount,
  files: string[],
  device?: string,
): WritingStats {
  const existing = stats.daily.find((r) => r.date === date);
  const version = device ? { version: STATS_VERSION } : {};
  const byDevice = device
    ? { byDevice: addDevices(existing?.byDevice, { [device]: counted }) }
    : {};

  if (existing) {
    const updated: DailyRecord = {
      ...existing,
      wordsWritten: existing.wordsWritten + counted.words,
      activeSeconds: existing.activeSeconds + counted.seconds,
      pomodorosCompleted: (existing.pomodorosCompleted ?? 0) + counted.pomodoros,
      filesWorkedOn: [...new Set([...existing.filesWorkedOn, ...files])],
      ...byDevice,
    };
    return {
      ...stats,
      ...version,
      daily: stats.daily.map((r) => (r.date === date ? updated : r)),
    };
  }

  const newRecord: DailyRecord = {
    date,
    wordsWritten: counted.words,
    activeSeconds: counted.seconds,
    pomodorosCompleted: counted.pomodoros,
    filesWorkedOn: files,
    ...byDevice,
  };

  return {
    ...stats,
    ...version,
    daily: [newRecord, ...stats.daily],
  };
}

// ── Streak calculation ────────────────────────────────────

export function calculateCurrentStreak(daily: DailyRecord[], dailyGoal: number): number {
  if (dailyGoal <= 0 || daily.length === 0) return 0;

  // Sort by date descending
  const sorted = [...daily].sort((a, b) => b.date.localeCompare(a.date));
  const today = todayKey();

  let streak = 0;
  let expectedDate = today;

  for (const record of sorted) {
    if (record.date === expectedDate) {
      if (record.wordsWritten >= dailyGoal) {
        streak++;
        // Move expected date to previous day
        expectedDate = shiftDay(expectedDate, -1);
      } else {
        // Today hasn't met goal yet — still counts as "in progress"
        if (record.date === today) {
          expectedDate = shiftDay(expectedDate, -1);
          continue;
        }
        break;
      }
    } else if (record.date < expectedDate) {
      // Gap in dates — streak broken
      break;
    }
  }

  return streak;
}

export function calculateLongestStreak(daily: DailyRecord[], dailyGoal: number): number {
  if (dailyGoal <= 0 || daily.length === 0) return 0;

  const sorted = [...daily].sort((a, b) => a.date.localeCompare(b.date));
  let longest = 0;
  let current = 0;
  let expectedDate = "";

  for (const record of sorted) {
    if (record.wordsWritten < dailyGoal) {
      current = 0;
      expectedDate = "";
      continue;
    }

    if (expectedDate === "" || record.date === expectedDate) {
      current++;
      longest = Math.max(longest, current);
      expectedDate = shiftDay(record.date, 1);
    } else {
      current = 1;
      expectedDate = shiftDay(record.date, 1);
    }
  }

  return longest;
}

// ── Retention: aggregate old data ─────────────────────────

const monthOf = (date: string): string => date.slice(0, 7);

function averageOf(month: string, totalWords: number): number {
  const [year, number] = month.split("-");
  const days = new Date(parseInt(year ?? "", 10), parseInt(number ?? "", 10), 0).getDate();
  return Math.round(totalWords / days);
}

const newestFirst = (a: string, b: string): number => (a < b ? 1 : a > b ? -1 : 0);

/** Move the daily records of some months into their monthly totals. */
function aggregateMonths(stats: WritingStats, isOld: (month: string) => boolean): WritingStats {
  const old = stats.daily.filter((r) => isOld(monthOf(r.date)));
  if (old.length === 0) return stats;

  const monthly = new Map(stats.monthly.map((m) => [m.month, m]));
  for (const record of old) {
    const month = monthOf(record.date);
    const existing = monthly.get(month);
    const totalWords = (existing?.totalWords ?? 0) + record.wordsWritten;
    const byDevice = addDevices(existing?.byDevice, record.byDevice);
    monthly.set(month, {
      month,
      totalWords,
      totalActiveSeconds: (existing?.totalActiveSeconds ?? 0) + record.activeSeconds,
      totalPomodoros: (existing?.totalPomodoros ?? 0) + (record.pomodorosCompleted ?? 0),
      averageDailyWords: averageOf(month, totalWords),
      peakDayWords: Math.max(existing?.peakDayWords ?? 0, record.wordsWritten),
      ...(byDevice ? { byDevice } : {}),
    });
  }

  return {
    ...stats,
    daily: stats.daily.filter((r) => !isOld(monthOf(r.date))),
    monthly: [...monthly.values()].sort((a, b) => newestFirst(a.month, b.month)),
  };
}

/**
 * Aggregate the months that ended more than 365 days ago. A month goes in
 * whole: taken day by day, as each one turned old, two devices would hold
 * different parts of the same month.
 */
export function applyRetention(stats: WritingStats): WritingStats {
  const firstKept = monthOf(daysAgo(365));
  return aggregateMonths(stats, (month) => month < firstKept);
}

// ── Summaries for UI ──────────────────────────────────────

export function getLastNDays(daily: DailyRecord[], n: number): { date: string; words: number }[] {
  const map = new Map(daily.map((r) => [r.date, r]));
  const result: { date: string; words: number }[] = [];
  for (let i = n - 1; i >= 0; i--) {
    const date = daysAgo(i);
    result.push({ date, words: map.get(date)?.wordsWritten ?? 0 });
  }
  return result;
}

export function getAllTimeWords(stats: WritingStats): number {
  return (
    stats.daily.reduce((s, r) => s + r.wordsWritten, 0) +
    stats.monthly.reduce((s, m) => s + m.totalWords, 0)
  );
}

export function formatDuration(seconds: number): string {
  if (seconds < 60) return `${seconds}s`;
  const mins = Math.floor(seconds / 60);
  if (mins < 60) return `${mins}m`;
  const hrs = Math.floor(mins / 60);
  const remMins = mins % 60;
  return remMins > 0 ? `${hrs}h ${remMins}m` : `${hrs}h`;
}

// ── Cross-device merge ───────────────────────────────────

/**
 * Merge the statistics of two devices.
 *
 * The order does not matter, and neither does how many times it is done: every
 * device sends its statistics on when they change, so the same counts come back
 * over and over, and adding them up would make them grow by themselves.
 */
export function mergeWritingStats(local: WritingStats, cloud: WritingStats): WritingStats {
  // A month that either side has already aggregated is compared as a month.
  const aggregated = new Set([...local.monthly, ...cloud.monthly].map((m) => m.month));
  const sides = [local, cloud].map((side) => aggregateMonths(side, (m) => aggregated.has(m)));

  const daily = new Map<string, DailyRecord>();
  const monthly = new Map<string, MonthlyAggregate>();
  for (const side of sides) {
    for (const record of side.daily) {
      const existing = daily.get(record.date) ?? record;
      const counts = mergeCounts(dayCounts(existing), dayCounts(record));
      daily.set(record.date, {
        date: record.date,
        wordsWritten: counts.words,
        activeSeconds: counts.seconds,
        pomodorosCompleted: counts.pomodoros,
        filesWorkedOn: [...new Set([...existing.filesWorkedOn, ...record.filesWorkedOn])].sort(),
        ...(counts.byDevice ? { byDevice: counts.byDevice } : {}),
      });
    }
    for (const aggregate of side.monthly) {
      const existing = monthly.get(aggregate.month) ?? aggregate;
      const counts = mergeCounts(monthCounts(existing), monthCounts(aggregate));
      monthly.set(aggregate.month, {
        month: aggregate.month,
        totalWords: counts.words,
        totalActiveSeconds: counts.seconds,
        totalPomodoros: counts.pomodoros,
        averageDailyWords: averageOf(aggregate.month, counts.words),
        peakDayWords: Math.max(existing.peakDayWords, aggregate.peakDayWords),
        ...(counts.byDevice ? { byDevice: counts.byDevice } : {}),
      });
    }
  }

  return {
    version: STATS_VERSION,
    daily: [...daily.values()].sort((a, b) => newestFirst(a.date, b.date)),
    monthly: [...monthly.values()].sort((a, b) => newestFirst(a.month, b.month)),
    longestStreak: Math.max(local.longestStreak, cloud.longestStreak),
  };
}

function dayCounts(r: DailyRecord): Counted {
  return {
    words: r.wordsWritten,
    seconds: r.activeSeconds,
    pomodoros: r.pomodorosCompleted ?? 0,
    byDevice: r.byDevice,
  };
}

function monthCounts(m: MonthlyAggregate): Counted {
  return {
    words: m.totalWords,
    seconds: m.totalActiveSeconds,
    pomodoros: m.totalPomodoros ?? 0,
    byDevice: m.byDevice,
  };
}

/**
 * What to keep when the statistics of another device arrive, or null when there
 * is nothing to do: both already hold the same, or the other device runs a
 * version that still adds up whatever it receives. Taking its counts, and so
 * sending ours back, would set it off again.
 */
export function receiveWritingStats(
  local: WritingStats,
  incoming: WritingStats,
): WritingStats | null {
  if ((incoming.version ?? 1) < STATS_VERSION) return null;
  const merged = applyRetention(mergeWritingStats(local, incoming));
  const text = JSON.stringify(merged);
  // Merged with itself, a copy takes the same form as `merged`.
  const same = [local, incoming].every(
    (side) => JSON.stringify(mergeWritingStats(side, side)) === text,
  );
  return same ? null : merged;
}
