//! The words and the active time of the current session (`useSessionStats.ts`, without the store and the
//! events). Instants are milliseconds, from the caller's clock.

use lettera_model::js::math_round;

use crate::date::Day;
use crate::stats::{longest_streak, today_record, upsert_daily_record, DeviceCount, WritingStats};

/// Without an edit for this long, the writer is idle.
const IDLE_MS: i64 = 30_000;

/// What the status bar and the statistics panel show of the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionStats {
    pub words_written: i64,
    pub active_minutes: i64,
    pub active_seconds: i64,
    pub words_per_minute: i64,
}

/// What a flush adds to the record of the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flush {
    pub words: i64,
    pub seconds: i64,
}

/// The state of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    last_activity: i64,
    /// Words added minus words removed, summed edit by edit.
    net_words: i64,
    /// Active time of the closed windows, not rounded: keystrokes are less than a second apart.
    active_ms: i64,
    flushed_words: i64,
    flushed_seconds: i64,
}

impl Session {
    /// A session that starts at `now`.
    pub fn new(now: i64) -> Self {
        Session {
            last_activity: now,
            net_words: 0,
            active_ms: 0,
            flushed_words: 0,
            flushed_seconds: 0,
        }
    }

    /// Accounts for one edit, given the words of the document before and after it. An event that did not change
    /// the document (a change of tab) is neither writing nor activity.
    pub fn record_update(&mut self, words_before: usize, words_after: usize, doc_changed: bool, now: i64) {
        if !doc_changed {
            return;
        }
        self.record_words(words_before, words_after);
        self.record_activity(now);
    }

    /// The words of [`Session::record_update`] alone, for who counts them after the edits.
    pub fn record_words(&mut self, before: usize, after: usize) {
        let signed = |n: usize| i64::try_from(n).unwrap_or(i64::MAX);
        self.net_words = self.net_words.saturating_add(signed(after).saturating_sub(signed(before)));
    }

    /// The time of [`Session::record_update`] alone.
    pub fn record_activity(&mut self, now: i64) {
        let elapsed = now.saturating_sub(self.last_activity);
        if elapsed < IDLE_MS {
            self.active_ms = self.active_ms.saturating_add(elapsed);
        }
        self.last_activity = now;
    }

    fn words_written(&self) -> i64 {
        self.net_words.max(0)
    }

    fn active_seconds(&self, now: i64) -> i64 {
        let mut ms = self.active_ms;
        let since = now.saturating_sub(self.last_activity);
        if since < IDLE_MS {
            ms = ms.saturating_add(since);
        }
        math_round(ms as f64 / 1000.0) as i64
    }

    /// The figures of the session at `now`.
    pub fn stats(&self, now: i64) -> SessionStats {
        let seconds = self.active_seconds(now);
        let minutes = seconds.div_euclid(60);
        let per_minute =
            if minutes > 0 { math_round(self.words_written() as f64 / minutes as f64) as i64 } else { 0 };
        SessionStats {
            words_written: self.words_written(),
            active_minutes: minutes,
            active_seconds: seconds,
            words_per_minute: per_minute,
        }
    }

    /// Words of the session that the statistics do not hold yet.
    pub fn unflushed_words(&self) -> i64 {
        self.words_written().saturating_sub(self.flushed_words).max(0)
    }

    /// The words of today: those of the record plus those not flushed.
    pub fn words_today(&self, stats: &WritingStats, today: Day) -> f64 {
        today_record(stats, today).map_or(0.0, |r| r.words_written) + self.unflushed_words() as f64
    }

    /// What has to be added to the record of the day, and marks it as added. `None` if there is nothing new.
    ///
    /// As in the app, words deleted after a flush are not taken off the record, and writing them again adds them
    /// again.
    pub fn flush(&mut self, now: i64) -> Option<Flush> {
        let seconds = self.active_seconds(now);
        let words_delta = self.words_written().saturating_sub(self.flushed_words);
        let seconds_delta = seconds.saturating_sub(self.flushed_seconds);
        if words_delta <= 0 && seconds_delta <= 0 {
            return None;
        }
        self.flushed_words = self.words_written();
        self.flushed_seconds = seconds;
        Some(Flush { words: words_delta.max(0), seconds: seconds_delta.max(0) })
    }
}

/// The statistics with a flush added to the record of `today`, for the file being written (none for a new,
/// unsaved one), and with the longest streak raised if there is a goal. `device` identifies this installation.
pub fn apply_flush(
    stats: &WritingStats,
    flush: Flush,
    today: Day,
    file: Option<&str>,
    daily_goal: f64,
    device: &str,
) -> WritingStats {
    let files: Vec<String> = file.into_iter().map(str::to_owned).collect();
    let count = DeviceCount { words: flush.words as f64, seconds: flush.seconds as f64, pomodoros: 0.0 };
    let mut updated = upsert_daily_record(stats, &today.key(), count, &files, Some(device));
    if daily_goal > 0.0 {
        let longest = longest_streak(&updated.daily, daily_goal) as f64;
        if longest > updated.longest_streak {
            updated.longest_streak = longest;
        }
    }
    updated
}
