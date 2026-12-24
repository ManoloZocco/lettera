//! Civil days of the proleptic Gregorian calendar, with no time of day and no time zone.

/// The range of `Date` in JavaScript, in days from 1970-01-01.
const LIMIT: i64 = 100_000_000;

/// A civil day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(i64);

impl Day {
    /// 1970-01-01.
    pub const EPOCH: Day = Day(0);

    /// The day of a year, a month (1 to 12) and a day of the month, or `None` if there is no such day.
    pub fn from_ymd(year: i64, month: u32, day: u32) -> Option<Self> {
        let exists = (-270_000..=270_000).contains(&year)
            && (1..=12).contains(&month)
            && (1..=days_in_month(year, month)).contains(&day);
        exists.then(|| Day(days_from_civil(year, i64::from(month), i64::from(day))))
    }

    /// Reads `YYYY-MM-DD`, the only form that the app writes. Anything else, a day that does not exist
    /// included (`2024-02-30`, which WebKit refuses too), is `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let shape = bytes.len() == 10
            && bytes.iter().enumerate().all(|(i, b)| if i == 4 || i == 7 { *b == b'-' } else { b.is_ascii_digit() });
        if !shape {
            return None;
        }
        Self::from_ymd(text[..4].parse().ok()?, text[5..7].parse().ok()?, text[8..].parse().ok()?)
    }

    /// The day that is `days` later (earlier if negative), within the range of JavaScript's `Date`.
    #[must_use]
    pub fn plus(self, days: i64) -> Self {
        Day(self.0.saturating_add(days).clamp(-LIMIT, LIMIT))
    }

    /// The day of the week, from 0 for Monday.
    pub fn weekday(self) -> usize {
        // 1970-01-01 was a Thursday.
        self.0.saturating_add(3).rem_euclid(7) as usize
    }

    /// The year, month and day of the month.
    pub fn ymd(self) -> (i64, u32, u32) {
        civil_from_days(self.0)
    }

    /// The key of the day in the statistics: the first ten characters of `toISOString()`, so `YYYY-MM-DD` for
    /// the years 0 to 9999.
    pub fn key(self) -> String {
        let (year, month, day) = self.ymd();
        if (0..=9999).contains(&year) {
            format!("{year:04}-{month:02}-{day:02}")
        } else {
            let sign = if year < 0 { '-' } else { '+' };
            let mut long = format!("{sign}{:06}-{month:02}-{day:02}", year.unsigned_abs());
            long.truncate(10);
            long
        }
    }
}

/// Days from 1970-01-01 to a day of the proleptic Gregorian calendar (Howard Hinnant's algorithm).
/// `month` is 1 to 12; `day` may run past the end of the month, and counts on.
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The year, month and day of the month that is `days` after 1970-01-01.
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month as u32, day)
}

/// How many days the month (1 to 12) of that year has.
pub(crate) fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}
