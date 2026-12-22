//! `writing-stats.ts` has no vitest of its own: the oracle (`oracle_lang`) is its check. These cases pin what
//! differs from the app and the defects kept from it.

#![allow(clippy::unwrap_used)] // Tests.

use lettera_lang::date::Day;
use lettera_lang::stats::{
    all_time_words, apply_retention, current_streak, format_duration, longest_streak, merge, DailyRecord,
    WritingStats,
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

/// Kept from the app: once a month has its total, the records that leave the daily list later are lost.
#[test]
fn retention_loses_the_later_days_of_a_month_already_totalled() {
    let first = apply_retention(&stats(vec![record("2024-01-02", 20.0), record("2024-01-01", 10.0)]), day("2025-01-01"));
    assert_eq!((first.daily.len(), first.monthly[0].total_words), (1, 10.0));
    assert_eq!(all_time_words(&first), 30.0);
    let second = apply_retention(&first, day("2025-01-02"));
    assert_eq!(all_time_words(&second), 10.0);
}

/// Kept from the app: merging a file with a copy of itself doubles it.
#[test]
fn merging_a_copy_doubles_the_counts() {
    let one = stats(vec![record("2024-01-01", 10.0)]);
    assert_eq!(all_time_words(&merge(&one, &one)), 20.0);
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
    let huge = stats(vec![record("2024-01-01", f64::MAX)]);
    assert_eq!(all_time_words(&merge(&huge, &huge)), f64::MAX);
}

#[test]
fn durations_read_like_the_app() {
    let shown = [0.0, 59.0, 60.0, 3600.0, 3900.0, 7322.0].map(format_duration);
    assert_eq!(shown, ["0s", "59s", "1m", "1h", "1h 5m", "2h 2m"]);
}
