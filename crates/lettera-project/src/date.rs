//! Civil dates and times, without a time zone: the shell knows the zone and turns them into
//! instants with a function it passes to whoever needs one.

use lettera_lang::date::{civil_from_days, days_from_civil};

/// A date and time as the clock on the wall shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: i64,
    /// From 1.
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// The fields of `new Date(year, month - 1, day, hour, minute, second)` for small fields, as read
/// from a name: what overflows counts on into the next, and years 0 to 99 mean 1900 to 1999.
pub(crate) fn overflowing(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> DateTime {
    let year = if (0..=99).contains(&year) { year + 1900 } else { year };
    let month0 = month - 1;
    let days = days_from_civil(year + month0.div_euclid(12), month0.rem_euclid(12) + 1, 1) + day - 1;
    DateTime::from_seconds(days * 86_400 + hour * 3600 + minute * 60 + second)
}

impl DateTime {
    fn from_seconds(seconds: i64) -> Self {
        let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
        let rest = seconds.rem_euclid(86_400) as u32;
        DateTime { year, month, day, hour: rest / 3600, minute: rest / 60 % 60, second: rest % 60 }
    }

    /// The civil time of an instant in UTC.
    pub fn from_utc_ms(ms: i64) -> Self {
        Self::from_seconds(ms.div_euclid(1000))
    }

    /// The instant of this civil time in UTC, in milliseconds since 1970.
    pub fn utc_ms(&self) -> i64 {
        let days = days_from_civil(self.year, i64::from(self.month), i64::from(self.day));
        let seconds = days
            .saturating_mul(86_400)
            .saturating_add(i64::from(self.hour) * 3600 + i64::from(self.minute) * 60 + i64::from(self.second));
        seconds.saturating_mul(1000)
    }
}

/// Reads ASCII digits from the start of `text`, one group per entry of `groups`: how many digits it
/// has and the byte that follows it (`None` for the last). Returns the numbers and the rest.
pub(crate) fn digit_groups<const N: usize>(text: &str, groups: [(usize, Option<u8>); N]) -> Option<([i64; N], &str)> {
    let mut rest = text;
    let mut out = [0i64; N];
    for (value, (length, separator)) in out.iter_mut().zip(groups) {
        let digits = rest.get(..length).filter(|d| d.bytes().all(|b| b.is_ascii_digit()))?;
        *value = digits.parse().ok()?;
        rest = &rest[length..];
        if let Some(separator) = separator {
            if rest.as_bytes().first() != Some(&separator) {
                return None;
            }
            rest = &rest[1..];
        }
    }
    Some((out, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_back() {
        for days in (-1_000_000..1_000_000).step_by(97) {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, i64::from(m), i64::from(d)), days);
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
    }

    #[test]
    fn overflow_counts_on_as_javascript_does() {
        let d = overflowing(2026, 2, 31, 0, 0, 0);
        assert_eq!((d.year, d.month, d.day), (2026, 3, 3));
        let d = overflowing(2026, 0, 0, 25, 99, 0);
        assert_eq!((d.year, d.month, d.day, d.hour, d.minute), (2025, 12, 1, 2, 39));
        assert_eq!(overflowing(50, 1, 1, 0, 0, 0).year, 1950);
    }
}
