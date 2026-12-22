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
//!
//! Defects of the app kept as they are: [`apply_retention`] adds to a month only the records that leave the
//! daily list the first time, and loses those that leave it later; [`merge`] adds up, so merging a file with a
//! copy of itself doubles the counts.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use lettera_model::js::{math_round, parse_int};

use crate::date::{days_in_month, Day};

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
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The content of `writing-stats.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WritingStats {
    /// The newest first, at most one year after [`apply_retention`].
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

/// Adds words, seconds, files and Pomodoros to the record of `date`, which is created if there is none.
pub fn upsert_daily_record(
    stats: &WritingStats,
    date: &str,
    words: f64,
    seconds: f64,
    files: &[String],
    pomodoros: f64,
) -> WritingStats {
    let mut out = stats.clone();
    let Some(existing) = stats.daily.iter().find(|r| r.date == date) else {
        let record = DailyRecord {
            date: date.to_owned(),
            words_written: words,
            active_seconds: seconds,
            pomodoros_completed: Some(Some(pomodoros)),
            files_worked_on: files.to_vec(),
            extra: Map::new(),
        };
        out.daily.insert(0, record);
        return out;
    };
    let mut updated = existing.clone();
    updated.words_written = add(existing.words_written, words);
    updated.active_seconds = add(existing.active_seconds, seconds);
    updated.pomodoros_completed = Some(Some(add(existing.pomodoros_completed.flatten().unwrap_or(0.0), pomodoros)));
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

/// Moves the records older than 365 days before `today` into the monthly totals.
///
/// A month that already has a total is not added to, and its old records are dropped all the same: this is what
/// the app does.
pub fn apply_retention(stats: &WritingStats, today: Day) -> WritingStats {
    let cutoff = today.plus(-365).key();
    let (keep, old): (Vec<&DailyRecord>, Vec<&DailyRecord>) =
        stats.daily.iter().partition(|r| code_units(&r.date, &cutoff) != Ordering::Less);
    if old.is_empty() {
        return stats.clone();
    }

    let mut months: Vec<(&str, Vec<&DailyRecord>)> = Vec::new();
    let mut positions: HashMap<&str, usize> = HashMap::new();
    for record in old {
        let month = month_of(&record.date);
        let at = *positions.entry(month).or_insert_with(|| {
            months.push((month, Vec::new()));
            months.len() - 1
        });
        months[at].1.push(record);
    }

    let mut monthly = stats.monthly.clone();
    let known: HashSet<&str> = stats.monthly.iter().map(|a| a.month.as_str()).collect();
    for (month, records) in months {
        if known.contains(month) {
            continue;
        }
        let words = total(records.iter().map(|r| r.words_written));
        monthly.push(MonthlyAggregate {
            month: month.to_owned(),
            total_words: words,
            total_active_seconds: total(records.iter().map(|r| r.active_seconds)),
            total_pomodoros: Some(Some(total(records.iter().map(|r| r.pomodoros_completed.flatten().unwrap_or(0.0))))),
            average_daily_words: math_round(words / records.len() as f64),
            peak_day_words: records.iter().map(|r| r.words_written).fold(f64::NEG_INFINITY, f64::max),
            extra: Map::new(),
        });
    }
    monthly.sort_by(|a, b| code_units(&b.month, &a.month));

    WritingStats {
        daily: keep.into_iter().cloned().collect(),
        monthly,
        longest_streak: stats.longest_streak,
        extra: stats.extra.clone(),
    }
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
    let mut year = parse_int(parts.next().unwrap_or("1970"));
    let index = parse_int(parts.next().unwrap_or("1")) - 1.0;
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

/// The keys of `first`, and those of `second` that `first` does not have.
fn both(first: &Map<String, Value>, second: &Map<String, Value>) -> Map<String, Value> {
    let mut out = first.clone();
    for (key, value) in second {
        out.entry(key.clone()).or_insert_with(|| value.clone());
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

/// Merges the statistics of two devices: the counts of the same day or month are added, the files united, the
/// peak and the longest streak are the larger ones.
pub fn merge(local: &WritingStats, cloud: &WritingStats) -> WritingStats {
    let mut daily: ByKey<DailyRecord> = ByKey::new();
    for record in &local.daily {
        daily.set(&record.date, record.clone());
    }
    for record in &cloud.daily {
        if let Some(existing) = daily.get_mut(&record.date) {
            existing.words_written = add(existing.words_written, record.words_written);
            existing.active_seconds = add(existing.active_seconds, record.active_seconds);
            existing.pomodoros_completed = Some(Some(add(
                existing.pomodoros_completed.flatten().unwrap_or(0.0),
                record.pomodoros_completed.flatten().unwrap_or(0.0),
            )));
            existing.files_worked_on = union(&existing.files_worked_on, &record.files_worked_on);
            existing.extra = both(&existing.extra, &record.extra);
        } else {
            let mut new = record.clone();
            new.pomodoros_completed = Some(Some(record.pomodoros_completed.flatten().unwrap_or(0.0)));
            daily.set(&record.date, new);
        }
    }

    let with_pomodoros = |aggregate: &MonthlyAggregate| {
        let mut new = aggregate.clone();
        new.total_pomodoros = Some(Some(aggregate.total_pomodoros.flatten().unwrap_or(0.0)));
        new
    };
    let mut monthly: ByKey<MonthlyAggregate> = ByKey::new();
    for aggregate in &local.monthly {
        monthly.set(&aggregate.month, with_pomodoros(aggregate));
    }
    for aggregate in &cloud.monthly {
        if let Some(existing) = monthly.get_mut(&aggregate.month) {
            existing.total_words = add(existing.total_words, aggregate.total_words);
            existing.total_active_seconds = add(existing.total_active_seconds, aggregate.total_active_seconds);
            existing.total_pomodoros = Some(Some(add(
                existing.total_pomodoros.flatten().unwrap_or(0.0),
                aggregate.total_pomodoros.flatten().unwrap_or(0.0),
            )));
            existing.peak_day_words = existing.peak_day_words.max(aggregate.peak_day_words);
            existing.average_daily_words = math_round(existing.total_words / length_of_month(&aggregate.month));
            existing.extra = both(&existing.extra, &aggregate.extra);
        } else {
            monthly.set(&aggregate.month, with_pomodoros(aggregate));
        }
    }

    let (mut daily, mut monthly) = (daily.items, monthly.items);
    daily.sort_by(|a, b| code_units(&b.date, &a.date));
    monthly.sort_by(|a, b| code_units(&b.month, &a.month));
    WritingStats {
        daily,
        monthly,
        longest_streak: local.longest_streak.max(cloud.longest_streak),
        extra: both(&local.extra, &cloud.extra),
    }
}
