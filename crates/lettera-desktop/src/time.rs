//! The clock of this computer, for the crates that have none.

use jiff::tz::{AmbiguousOffset, TimeZone};
use jiff::{Timestamp, Zoned, civil};
use lettera_lang::date::Day;
use lettera_project::date::DateTime;

/// A moment in local time.
pub fn local(at: &Zoned) -> DateTime {
    DateTime {
        year: at.year().into(),
        month: at.month().unsigned_abs().into(),
        day: at.day().unsigned_abs().into(),
        hour: at.hour().unsigned_abs().into(),
        minute: at.minute().unsigned_abs().into(),
        second: at.second().unsigned_abs().into(),
    }
}

/// The milliseconds of a local time, or `None` for one that the clock skips.
pub fn epoch(at: &DateTime) -> Option<i64> {
    let small = |n: u32| i8::try_from(n).ok();
    let year = i16::try_from(at.year).ok()?;
    let at = civil::DateTime::new(
        year, small(at.month)?, small(at.day)?, small(at.hour)?, small(at.minute)?, small(at.second)?, 0,
    );
    let at = TimeZone::system().to_ambiguous_zoned(at.ok()?);
    if matches!(at.offset(), AmbiguousOffset::Gap { .. }) {
        return None;
    }
    Some(at.compatible().ok()?.timestamp().as_millisecond())
}

/// The day of the calendar of the user.
pub fn today() -> Day {
    let now = local(&Zoned::now());
    Day::from_ymd(now.year, now.month, now.day).unwrap_or(Day::EPOCH)
}

/// The day of a moment, in seconds from 1970.
pub fn day_of(seconds: i64) -> Option<Day> {
    let at = local(&Timestamp::from_second(seconds).ok()?.to_zoned(TimeZone::system()));
    Day::from_ymd(at.year, at.month, at.day)
}

pub fn now_ms() -> i64 {
    Timestamp::now().as_millisecond()
}
