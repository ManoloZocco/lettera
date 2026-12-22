//! `useSessionStats.test.ts`.

#![allow(clippy::unwrap_used)] // Tests.

use lettera_lang::date::Day;
use lettera_lang::session::{apply_flush, Session};
use lettera_lang::stats::{today_record, WritingStats};

const T0: i64 = 1_000_000;

#[test]
fn counts_continuous_typing_as_active_time() {
    // Five keystrokes a second for ten seconds: every gap is 200 ms.
    let mut session = Session::new(T0);
    let (mut words, mut now) = (0, T0);
    for _ in 1..=50 {
        now += 200;
        session.record_update(words, 1, true, now);
        words = 1;
    }
    assert_eq!(session.stats(now).active_seconds, 10);
}

#[test]
fn does_not_count_a_tab_switch_as_words_written() {
    let mut session = Session::new(T0);
    let (short, long) = (2, 10);
    session.record_update(1, short, true, T0 + 100);
    assert_eq!(session.stats(T0 + 100).words_written, 1);

    // Switching to a longer document re-emits "update" with an empty transaction.
    session.record_update(long, long, false, T0 + 200);
    // Typing in it measures the edit against its own previous state.
    session.record_update(long, 11, true, T0 + 300);
    assert_eq!(session.stats(T0 + 300).words_written, 2);

    // Back and forth again: still only what was typed.
    session.record_update(short, short, false, T0 + 400);
    session.record_update(long, long, false, T0 + 500);
    assert_eq!(session.stats(T0 + 500).words_written, 2);
}

#[test]
fn keeps_the_net_count_deleting_words_takes_them_back_off() {
    let mut session = Session::new(T0);
    session.record_update(0, 3, true, T0 + 100);
    session.record_update(3, 1, true, T0 + 200);
    assert_eq!(session.stats(T0 + 200).words_written, 1);
}

#[test]
fn counts_every_word_of_today_only_once_those_of_the_first_minute_too() {
    let today = Day::parse("2026-03-10").unwrap();
    let mut session = Session::new(T0);
    let mut stats = WritingStats::default();

    session.record_update(0, 3, true, T0 + 1_000);
    assert_eq!(session.words_today(&stats, today), 3.0);

    let flush = session.flush(T0 + 1_000).unwrap();
    stats = apply_flush(&stats, flush, today, Some("/v/a.md"), 0.0, "a");
    assert_eq!(session.unflushed_words(), 0);
    assert_eq!(session.words_today(&stats, today), 3.0);
    assert_eq!(today_record(&stats, today).unwrap().files_worked_on, ["/v/a.md"]);

    session.record_update(3, 5, true, T0 + 2_000);
    assert_eq!(session.words_today(&stats, today), 5.0);
}

/// Kept from the app: the record of the day never loses words, so deleting after a flush and writing again
/// counts them twice.
#[test]
fn words_deleted_after_a_flush_and_written_again_count_twice() {
    let today = Day::parse("2026-03-10").unwrap();
    let mut session = Session::new(T0);
    let mut stats = WritingStats::default();
    for (before, after, now) in [(0, 100, 1_000), (100, 50, 2_000), (50, 100, 3_000)] {
        session.record_update(before, after, true, T0 + now);
        if let Some(flush) = session.flush(T0 + now) {
            stats = apply_flush(&stats, flush, today, None, 0.0, "a");
        }
    }
    assert_eq!(today_record(&stats, today).unwrap().words_written, 150.0);
}
