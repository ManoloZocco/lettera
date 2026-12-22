//! The writing statistics of `writing-stats.json` (`writing-stats.ts`): one record per day, monthly totals for
//! what is older than a year.
//!
//! Numbers are `f64` as in JavaScript; a sum that would overflow stops at `f64::MAX`. Keys that are not known
//! are kept when the statistics are written again, also by [`apply_retention`] and [`merge`], where the app
//! drops them.
//!
//! What differs from the app on purpose:
//! - days are civil days: the app mixes local time and UTC, and west of Greenwich it is off by one day when the
//!   clocks change;
//! - a date that is not `YYYY-MM-DD` with a day that exists does not make anything fail: in
//!   [`longest_streak`] it is a day on its own, which neither continues nor breaks the others;
//! - a file without a required field, or with a value of the wrong type, is an error when it is read: the app
//!   reads it, and then computes with `NaN` or throws. The caller must not write over a file it could not read.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use lettera_model::js::{math_round, parse_int};

use crate::date::{days_in_month, Day};

/// What one device counted in a day, or in a month. It only ever grows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct DeviceCount {
    #[serde(serialize_with = "number")]
    pub words: f64,
    #[serde(serialize_with = "number")]
    pub seconds: f64,
    #[serde(serialize_with = "number")]
    pub pomodoros: f64,
}

/// The counts of each device, by its identifier.
pub type Devices = BTreeMap<String, DeviceCount>;

/// The format that tells devices apart.
pub const VERSION: f64 = 2.0;

/// The record of one day.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyRecord {
    /// `YYYY-MM-DD`, as written in the file.
    pub date: String,
    #[serde(serialize_with = "number")]
    pub words_written: f64,
    /// Active writing time in seconds.
    #[serde(serialize_with = "number")]
    pub active_seconds: f64,
    /// Completed Pomodoro sessions: `None` if the file does not have the key, `Some(None)` if it is `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "present", serialize_with = "maybe_number")]
    pub pomodoros_completed: Option<Option<f64>>,
    pub files_worked_on: Vec<String>,
    /// How much of the totals above each device counted. What is in the totals and not here was counted before
    /// devices were told apart.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_device: Option<Devices>,
    /// Keys that this version does not know.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The totals of one month.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthlyAggregate {
    /// `YYYY-MM`.
    pub month: String,
    #[serde(serialize_with = "number")]
    pub total_words: f64,
    #[serde(serialize_with = "number")]
    pub total_active_seconds: f64,
    /// Like [`DailyRecord::pomodoros_completed`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(deserialize_with = "present", serialize_with = "maybe_number")]
    pub total_pomodoros: Option<Option<f64>>,
    /// `NaN` (written `null`, as the app does) if the month of a merged total is not a month.
    #[serde(serialize_with = "number", deserialize_with = "number_or_nan")]
    pub average_daily_words: f64,
    #[serde(serialize_with = "number")]
    pub peak_day_words: f64,
    /// As in [`DailyRecord`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_device: Option<Devices>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The content of `writing-stats.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WritingStats {
    /// [`VERSION`], or `None` in a file written before it.
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "version_number")]
    pub version: Option<f64>,
    /// The newest first; after [`apply_retention`], the last 365 days and the rest of that month.
    pub daily: Vec<DailyRecord>,
    pub monthly: Vec<MonthlyAggregate>,
    /// The longest streak ever reached.
    #[serde(serialize_with = "number")]
    pub longest_streak: f64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn number<S: Serializer>(x: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    // Like `JSON.stringify`: an integer has no decimal point.
    if x.fract() == 0.0 && x.abs() <= 9_007_199_254_740_992.0 {
        serializer.serialize_i64(*x as i64)
    } else {
        serializer.serialize_f64(*x)
    }
}

fn maybe_number<S: Serializer>(x: &Option<Option<f64>>, serializer: S) -> Result<S::Ok, S::Error> {
    match x.flatten() {
        Some(x) => number(&x, serializer),
        None => serializer.serialize_none(),
    }
}

fn version_number<S: Serializer>(x: &Option<f64>, serializer: S) -> Result<S::Ok, S::Error> {
    maybe_number(&Some(*x), serializer)
}

fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<f64>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

fn number_or_nan<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or(f64::NAN))
}

/// `a + b` that stops at the largest number instead of becoming infinite.
fn add(a: f64, b: f64) -> f64 {
    (a + b).clamp(-f64::MAX, f64::MAX)
}

fn total(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(0.0, add)
}

/// The order of two strings in JavaScript's `<`: by UTF-16 code units. The app sorts with `localeCompare`, which
/// gives the same order for dates; it can differ only for keys that are not dates.
fn code_units(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// The record of `today`.
pub fn today_record(stats: &WritingStats, today: Day) -> Option<&DailyRecord> {
    let key = today.key();
    stats.daily.iter().find(|r| r.date == key)
}

/// The strings of both lists, each one once, in order of first appearance.
fn union(a: &[String], b: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    a.iter().chain(b).filter(|s| seen.insert(s.as_str())).cloned().collect()
}

/// Counts of a day or of a month, whatever they are kept in.
#[derive(Debug, Clone, Default)]
struct Counted {
    total: DeviceCount,
    by_device: Option<Devices>,
}

impl DailyRecord {
    fn counted(&self) -> Counted {
        let pomodoros = self.pomodoros_completed.flatten().unwrap_or(0.0);
        let total = DeviceCount { words: self.words_written, seconds: self.active_seconds, pomodoros };
        Counted { total, by_device: self.by_device.clone() }
    }

    fn set(&mut self, counted: Counted) {
        self.words_written = counted.total.words;
        self.active_seconds = counted.total.seconds;
        self.pomodoros_completed = Some(Some(counted.total.pomodoros));
        self.by_device = counted.by_device;
    }
}

impl MonthlyAggregate {
    fn counted(&self) -> Counted {
        let pomodoros = self.total_pomodoros.flatten().unwrap_or(0.0);
        let total = DeviceCount { words: self.total_words, seconds: self.total_active_seconds, pomodoros };
        Counted { total, by_device: self.by_device.clone() }
    }

    fn set(&mut self, counted: Counted) {
        self.total_words = counted.total.words;
        self.total_active_seconds = counted.total.seconds;
        self.total_pomodoros = Some(Some(counted.total.pomodoros));
        self.average_daily_words = math_round(self.total_words / length_of_month(&self.month));
        self.by_device = counted.by_device;
    }
}

impl DeviceCount {
    fn combine(self, other: Self, combine: impl Fn(f64, f64) -> f64) -> Self {
        DeviceCount {
            words: combine(self.words, other.words),
            seconds: combine(self.seconds, other.seconds),
            pomodoros: combine(self.pomodoros, other.pomodoros),
        }
    }
}

fn combine_devices(
    a: Option<&Devices>,
    b: Option<&Devices>,
    combine: impl Fn(f64, f64) -> f64 + Copy,
) -> Option<Devices> {
    if a.is_none() && b.is_none() {
        return None;
    }
    let count = |devices: Option<&Devices>, id: &String| devices.and_then(|d| d.get(id)).copied().unwrap_or_default();
    let ids = a.into_iter().chain(b).flat_map(BTreeMap::keys);
    Some(ids.map(|id| (id.clone(), count(a, id).combine(count(b, id), combine))).collect())
}

fn add_counts(a: &Counted, b: &Counted) -> Counted {
    Counted {
        total: a.total.combine(b.total, add),
        by_device: combine_devices(a.by_device.as_ref(), b.by_device.as_ref(), add),
    }
}

/// The counts of two copies of the same day, or month. The count of a device only grows, so the larger of two is
/// the later one, and the total is the sum of the devices. Merging again what was merged already changes nothing.
fn merge_counts(a: &Counted, b: &Counted) -> Counted {
    let sum = |devices: Option<&Devices>| {
        devices.into_iter().flat_map(BTreeMap::values).fold(DeviceCount::default(), |sum, d| sum.combine(*d, add))
    };
    let by_device = combine_devices(a.by_device.as_ref(), b.by_device.as_ref(), f64::max);
    // Nobody knows who counted these, so they may be the same words twice.
    let unattributed = |c: &Counted| c.total.combine(sum(c.by_device.as_ref()), |total, known| total - known);
    let unknown = unattributed(a).combine(unattributed(b), |x, y| x.max(y).max(0.0));
    Counted { total: unknown.combine(sum(by_device.as_ref()), add), by_device }
}

/// Adds words, seconds, files and Pomodoros to the record of `date`, which is created if there is none. `device`
/// is who counted: without it the counts go in the totals alone, and [`merge`] cannot tell them from those of
/// another device.
pub fn upsert_daily_record(
    stats: &WritingStats,
    date: &str,
    count: DeviceCount,
    files: &[String],
    device: Option<&str>,
) -> WritingStats {
    let mut out = stats.clone();
    let added = Counted { total: count, by_device: device.map(|id| Devices::from([(id.to_owned(), count)])) };
    if device.is_some() {
        out.version = Some(VERSION);
    }
    let Some(existing) = stats.daily.iter().find(|r| r.date == date) else {
        let mut record =
            DailyRecord { date: date.to_owned(), files_worked_on: files.to_vec(), ..DailyRecord::default() };
        record.set(added);
        out.daily.insert(0, record);
        return out;
    };
    let mut updated = existing.clone();
    let counted = add_counts(&existing.counted(), &added);
    updated.set(counted);
    updated.files_worked_on = union(&existing.files_worked_on, files);
    // Every record of that date becomes the updated first one, as in the app.
    for record in out.daily.iter_mut().filter(|r| r.date == date) {
        record.clone_from(&updated);
    }
    out
}

/// How many days in a row, up to `today`, have reached the goal. Today does not break the streak if it has not
/// reached it yet.
pub fn current_streak(daily: &[DailyRecord], daily_goal: f64, today: Day) -> usize {
    if daily_goal <= 0.0 || daily.is_empty() {
        return 0;
    }
    let mut sorted: Vec<&DailyRecord> = daily.iter().collect();
    sorted.sort_by(|a, b| code_units(&b.date, &a.date));

    let mut expected = today;
    let mut streak = 0;
    for record in sorted {
        let expected_key = expected.key();
        if record.date == expected_key {
            if record.words_written >= daily_goal {
                streak += 1;
            } else if expected != today {
                break;
            }
            expected = expected.plus(-1);
        } else if code_units(&record.date, &expected_key) == Ordering::Less {
            break;
        }
    }
    streak
}

/// The longest run of consecutive days that reached the goal.
pub fn longest_streak(daily: &[DailyRecord], daily_goal: f64) -> usize {
    if daily_goal <= 0.0 || daily.is_empty() {
        return 0;
    }
    let mut sorted: Vec<&DailyRecord> = daily.iter().collect();
    sorted.sort_by(|a, b| code_units(&a.date, &b.date));

    let (mut longest, mut current) = (0, 0_usize);
    let mut expected: Option<Day> = None;
    for record in sorted {
        let reached = record.words_written >= daily_goal;
        let Some(day) = Day::parse(&record.date) else {
            if reached {
                longest = longest.max(1);
            }
            continue;
        };
        if !reached {
            current = 0;
            expected = None;
            continue;
        }
        if expected.is_none_or(|next| next == day) {
            current += 1;
            longest = longest.max(current);
        } else {
            current = 1;
        }
        expected = Some(day.plus(1));
    }
    longest
}

/// The first seven UTF-16 code units of a date: its month.
fn month_of(date: &str) -> &str {
    let mut units = 0;
    let end = date.char_indices().find(|(_, c)| {
        units += c.len_utf16();
        units > 7
    });
    end.map_or(date, |(at, _)| &date[..at])
}

/// Moves the daily records of some months into their monthly totals.
fn aggregate_months(stats: &WritingStats, is_old: impl Fn(&str) -> bool) -> WritingStats {
    let (old, keep): (Vec<&DailyRecord>, Vec<&DailyRecord>) =
        stats.daily.iter().partition(|r| is_old(month_of(&r.date)));
    if old.is_empty() {
        return stats.clone();
    }
    let mut monthly: ByKey<MonthlyAggregate> = ByKey::new();
    for aggregate in &stats.monthly {
        monthly.set(&aggregate.month, aggregate.clone());
    }
    for record in old {
        let month = month_of(&record.date);
        let mut aggregate = monthly.get_mut(month).map_or_else(
            || MonthlyAggregate { month: month.to_owned(), ..MonthlyAggregate::default() },
            |existing| existing.clone(),
        );
        aggregate.set(add_counts(&aggregate.counted(), &record.counted()));
        aggregate.peak_day_words = aggregate.peak_day_words.max(record.words_written);
        monthly.set(month, aggregate);
    }
    let mut monthly = monthly.items;
    monthly.sort_by(|a, b| code_units(&b.month, &a.month));
    WritingStats { daily: keep.into_iter().cloned().collect(), monthly, ..stats.clone() }
}

/// Aggregates the months that ended more than 365 days before `today`. A month goes in whole: taken day by day,
/// as each one turned old, two devices would hold different parts of the same month.
pub fn apply_retention(stats: &WritingStats, today: Day) -> WritingStats {
    let cutoff = today.plus(-365).key();
    let first_kept = month_of(&cutoff);
    aggregate_months(stats, |month| code_units(month, first_kept) == Ordering::Less)
}

/// The words of each of the last `n` days, `today` last. Of two records of one day, the second counts.
pub fn last_n_days(daily: &[DailyRecord], n: usize, today: Day) -> Vec<(String, f64)> {
    let words: HashMap<&str, f64> = daily.iter().map(|r| (r.date.as_str(), r.words_written)).collect();
    (0..n)
        .rev()
        .map(|back| {
            let date = today.plus(-i64::try_from(back).unwrap_or(i64::MAX)).key();
            let written = words.get(date.as_str()).copied().unwrap_or(0.0);
            (date, written)
        })
        .collect()
}

/// All the words ever written: the daily records and the monthly totals.
pub fn all_time_words(stats: &WritingStats) -> f64 {
    add(total(stats.daily.iter().map(|r| r.words_written)), total(stats.monthly.iter().map(|m| m.total_words)))
}

/// `45s`, `12m`, `1h 5m`, `2h`.
pub fn format_duration(seconds: f64) -> String {
    fn text(x: f64) -> String {
        if x.is_nan() {
            "NaN".to_owned()
        } else if x.is_infinite() {
            format!("{}Infinity", if x < 0.0 { "-" } else { "" })
        } else {
            lettera_model::js_number(x)
        }
    }
    if seconds < 60.0 {
        return format!("{}s", text(seconds));
    }
    let minutes = (seconds / 60.0).floor();
    if minutes < 60.0 {
        return format!("{}m", text(minutes));
    }
    let hours = (minutes / 60.0).floor();
    let rest = minutes % 60.0;
    if rest > 0.0 {
        format!("{}h {}m", text(hours), text(rest))
    } else {
        format!("{}h", text(hours))
    }
}

/// The days of a `YYYY-MM` month as `new Date(year, month, 0).getDate()` gives them: a month out of range moves
/// the year, and a year from 0 to 99 is one of the 1900s.
fn length_of_month(month: &str) -> f64 {
    let mut parts = month.split('-');
    let mut year = parse_int(parts.next().unwrap_or_default());
    let index = parse_int(parts.next().unwrap_or_default()) - 1.0;
    if (0.0..=99.0).contains(&year) {
        year += 1900.0;
    }
    let year = year + (index / 12.0).floor();
    // `NaN` too: beyond these years JavaScript has no date.
    if year.is_nan() || year.abs() > 275_759.0 {
        return f64::NAN;
    }
    f64::from(days_in_month(year as i64, index.rem_euclid(12.0) as u32 + 1))
}

/// The keys of both; the value of a key that is in both does not depend on which one comes first.
fn both(a: &Map<String, Value>, b: &Map<String, Value>) -> Map<String, Value> {
    let mut out = a.clone();
    let precedes = |a: &Value, b: &Value| {
        let (a, b) = (a.to_string(), b.to_string());
        a < b
    };
    for (key, value) in b {
        if out.get(key).is_none_or(|other| precedes(other, value)) {
            out.insert(key.clone(), value.clone());
        }
    }
    out
}

/// A list in which each key appears once, in the order of first appearance, like a JavaScript `Map`.
struct ByKey<T> {
    items: Vec<T>,
    positions: HashMap<String, usize>,
}

impl<T> ByKey<T> {
    fn new() -> Self {
        ByKey { items: Vec::new(), positions: HashMap::new() }
    }

    fn get_mut(&mut self, key: &str) -> Option<&mut T> {
        self.positions.get(key).and_then(|&at| self.items.get_mut(at))
    }

    fn set(&mut self, key: &str, item: T) {
        match self.get_mut(key) {
            Some(slot) => *slot = item,
            None => {
                self.positions.insert(key.to_owned(), self.items.len());
                self.items.push(item);
            }
        }
    }
}

/// Merges the statistics of two devices.
///
/// The order does not matter, and neither does how many times it is done: every device sends its statistics on
/// when they change, so the same counts come back over and over, and adding them up would make them grow by
/// themselves.
pub fn merge(local: &WritingStats, cloud: &WritingStats) -> WritingStats {
    // A month that either side has already aggregated is compared as a month.
    let aggregated: HashSet<&str> = local.monthly.iter().chain(&cloud.monthly).map(|m| m.month.as_str()).collect();

    let mut daily: ByKey<DailyRecord> = ByKey::new();
    let mut monthly: ByKey<MonthlyAggregate> = ByKey::new();
    for side in [local, cloud].map(|side| aggregate_months(side, |month| aggregated.contains(month))) {
        for record in side.daily {
            let mut merged = daily.get_mut(&record.date).map_or_else(|| record.clone(), |r| r.clone());
            merged.set(merge_counts(&merged.counted(), &record.counted()));
            merged.files_worked_on = union(&merged.files_worked_on, &record.files_worked_on);
            merged.files_worked_on.sort_by(|a, b| code_units(a, b));
            merged.extra = both(&merged.extra, &record.extra);
            daily.set(&record.date, merged);
        }
        for aggregate in side.monthly {
            let mut merged = monthly.get_mut(&aggregate.month).map_or_else(|| aggregate.clone(), |m| m.clone());
            merged.set(merge_counts(&merged.counted(), &aggregate.counted()));
            merged.peak_day_words = merged.peak_day_words.max(aggregate.peak_day_words);
            merged.extra = both(&merged.extra, &aggregate.extra);
            monthly.set(&aggregate.month, merged);
        }
    }

    let (mut daily, mut monthly) = (daily.items, monthly.items);
    daily.sort_by(|a, b| code_units(&b.date, &a.date));
    monthly.sort_by(|a, b| code_units(&b.month, &a.month));
    WritingStats {
        version: Some(VERSION),
        daily,
        monthly,
        longest_streak: local.longest_streak.max(cloud.longest_streak),
        extra: both(&local.extra, &cloud.extra),
    }
}

/// What to keep when the statistics of another device arrive, or `None` when there is nothing to do: both already
/// hold the same, or the other device runs a version that still adds up whatever it receives. Taking its counts,
/// and so sending ours back, would set it off again.
pub fn receive(local: &WritingStats, incoming: &WritingStats, today: Day) -> Option<WritingStats> {
    if incoming.version.unwrap_or(1.0) < VERSION {
        return None;
    }
    // As text, where the average of a month that is not one is equal to itself.
    let text = |stats: &WritingStats| serde_json::to_string(stats).ok();
    let merged = apply_retention(&merge(local, incoming), today);
    let merged_text = text(&merged);
    let same = [local, incoming].iter().all(|side| text(&merge(side, side)) == merged_text);
    (!same).then_some(merged)
}
