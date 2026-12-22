//! `writing-stats.ts` has no vitest of its own: the oracle (`oracle_lang`) is its check. These cases pin what
//! differs from the app and what must never go wrong.

#![allow(clippy::unwrap_used)] // Tests.

use lettera_lang::date::Day;
use lettera_lang::stats::{
    all_time_words, apply_retention, current_streak, format_duration, longest_streak, merge, receive,
    upsert_daily_record, DailyRecord, DeviceCount, WritingStats,
};

fn day(key: &str) -> Day {
    Day::parse(key).unwrap()
}

fn record(date: &str, words: f64) -> DailyRecord {
    DailyRecord { date: date.to_owned(), words_written: words, ..DailyRecord::default() }
}

fn stats(daily: Vec<DailyRecord>) -> WritingStats {
    WritingStats { daily, ..WritingStats::default() }
}

#[test]
fn days_are_civil_days_across_months_years_and_clock_changes() {
    assert_eq!(day("2024-03-01").plus(-1).key(), "2024-02-29");
    assert_eq!(day("2025-01-01").plus(-1).key(), "2024-12-31");
    assert_eq!(day("2026-03-08").plus(1).key(), "2026-03-09");
    assert_eq!(day("1970-01-01").plus(20_000).ymd(), (2024, 10, 4));
    assert_eq!(day("9999-12-31").plus(1).key(), "+010000-01");
    let mut walk = day("1899-12-31");
    for _ in 0..150_000 {
        let next = walk.plus(1);
        let (y, m, d) = next.ymd();
        assert_eq!(Day::from_ymd(y, m, d), Some(next));
        assert!(next.key() > walk.key());
        walk = next;
    }
    for wrong in ["2023-02-29", "2024-02-30", "2024-13-01", "2024-1-5", "boh", "", "2024-01-0５"] {
        assert_eq!(Day::parse(wrong), None, "{wrong}");
    }
}

#[test]
fn a_date_that_is_not_one_is_a_day_on_its_own() {
    let good = [record("2024-01-01", 10.0), record("2024-01-02", 10.0)];
    let mut daily = good.to_vec();
    daily.insert(1, record("2024-01-01x", 10.0));
    daily.push(record("boh", 0.0));
    assert_eq!(longest_streak(&daily, 5.0), 2);
    assert_eq!(longest_streak(&[record("boh", 10.0)], 5.0), 1);
    assert_eq!(longest_streak(&[record("boh", 1.0)], 5.0), 0);
    assert_eq!(current_streak(&daily, 5.0, day("2024-01-02")), 2);
}

#[test]
fn today_below_the_goal_does_not_break_the_current_streak() {
    let daily = [record("2024-01-03", 1.0), record("2024-01-02", 10.0), record("2024-01-01", 10.0)];
    assert_eq!(current_streak(&daily, 5.0, day("2024-01-03")), 2);
    assert_eq!(current_streak(&daily, 5.0, day("2024-01-05")), 0);
    assert_eq!(current_streak(&daily, 0.0, day("2024-01-03")), 0);
}

fn count(words: f64) -> DeviceCount {
    DeviceCount { words, seconds: words, pomodoros: 1.0 }
}

fn write(stats: &WritingStats, date: &str, words: f64, device: &str) -> WritingStats {
    upsert_daily_record(stats, date, count(words), &[format!("/{device}.md")], Some(device))
}

#[test]
fn retention_never_loses_a_word() {
    let mut all = WritingStats::default();
    let start = day("2026-01-01");
    for i in 0..800 {
        let today = start.plus(i);
        all = write(&apply_retention(&all, today), &today.key(), 1000.0, "a");
    }
    assert_eq!(all_time_words(&all), 800_000.0);
    assert!((365..=397).contains(&all.daily.len()));
    let march = all.monthly.iter().find(|m| m.month == "2026-03").unwrap();
    assert_eq!((march.total_words, march.average_daily_words), (31_000.0, 1000.0));
}

#[test]
fn merging_does_not_depend_on_the_order_nor_on_how_many_times() {
    let empty = WritingStats::default();
    let a = write(&write(&empty, "2025-06-14", 300.0, "a"), "2025-06-15", 1000.0, "a");
    let b = write(&empty, "2025-06-15", 500.0, "b");
    let merged = merge(&a, &b);
    assert_eq!(merged.daily[0].words_written, 1500.0);
    assert_eq!(merge(&b, &a), merged);
    assert_eq!(merge(&merged, &a), merged);
    assert_eq!(merge(&merged, &merged), merged);
}

#[test]
fn two_devices_settle_after_one_exchange() {
    let empty = WritingStats::default();
    let today = day("2025-06-15");
    let a = write(&empty, "2025-06-15", 1000.0, "a");
    let b = write(&empty, "2025-06-15", 500.0, "b");
    let b = receive(&b, &a, today).unwrap();
    let a = receive(&a, &b, today).unwrap();
    assert_eq!(receive(&b, &a, today), None);
    assert_eq!(a, b);
    assert_eq!(all_time_words(&a), 1500.0);
    // A version that still adds up what it receives.
    assert_eq!(receive(&a, &WritingStats { version: None, ..b }, today), None);
}

#[test]
fn unknown_keys_and_missing_pomodoros_survive_a_rewrite() {
    let text = concat!(
        r#"{"daily":[{"date":"2020-01-01","wordsWritten":5,"activeSeconds":2.5,"filesWorkedOn":[],"mood":"ok"},"#,
        r#"{"date":"2025-01-01","wordsWritten":1,"activeSeconds":0,"pomodorosCompleted":null,"filesWorkedOn":[]}],"#,
        r#""monthly":[],"longestStreak":3,"version":2}"#,
    );
    let read: WritingStats = serde_json::from_str(text).unwrap();
    let written: serde_json::Value = serde_json::to_value(&read).unwrap();
    assert_eq!(written["version"], 2);
    assert_eq!(written["daily"][0]["mood"], "ok");
    assert_eq!(written["daily"][0]["wordsWritten"].to_string(), "5");
    assert!(written["daily"][0].get("pomodorosCompleted").is_none());
    assert!(written["daily"][1]["pomodorosCompleted"].is_null());

    let kept = apply_retention(&read, day("2025-01-02"));
    assert_eq!(serde_json::to_value(&kept).unwrap()["version"], 2);
    assert_eq!(serde_json::to_value(merge(&read, &read)).unwrap()["daily"][1]["mood"], "ok");
}

#[test]
fn a_file_without_a_required_field_is_refused() {
    let no_files =
        r#"{"daily":[{"date":"2024-01-01","wordsWritten":1,"activeSeconds":1}],"monthly":[],"longestStreak":0}"#;
    assert!(serde_json::from_str::<WritingStats>(no_files).is_err());
    assert!(serde_json::from_str::<WritingStats>("{}").is_err());
}

#[test]
fn a_sum_stops_at_the_largest_number() {
    let huge = stats(vec![record("2024-01-01", f64::MAX), record("2024-01-02", f64::MAX)]);
    assert_eq!(all_time_words(&huge), f64::MAX);
}

#[test]
fn durations_read_like_the_app() {
    let shown = [0.0, 59.0, 60.0, 3600.0, 3900.0, 7322.0].map(format_duration);
    assert_eq!(shown, ["0s", "59s", "1m", "1h", "1h 5m", "2h 2m"]);
}
