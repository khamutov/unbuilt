//! A moment in UTC, written `2026-12-01T14:20:05Z`. It is held as seconds since 1970, so the date
//! it names always exists, and it is read and written in one form only.

use crate::refusal::Refusal;
use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 86_400;
/// 9999-12-31T23:59:59Z
const LAST: u64 = 253_402_300_799;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stamp(u64);

impl Stamp {
    pub fn now() -> Stamp {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|since| since.as_secs())
            .unwrap_or_default();
        Stamp(secs.min(LAST))
    }

    pub fn from_unix(secs: u64) -> Option<Stamp> {
        (secs <= LAST).then_some(Stamp(secs))
    }

    pub fn unix(self) -> u64 {
        self.0
    }

    pub fn parse(text: &str) -> Result<Stamp, Refusal> {
        let wrong = || Refusal::invalid("a time must be UTC, as in 2026-12-01T14:20:05Z");
        let b = text.as_bytes();
        let shape = b"dddd-dd-ddTdd:dd:ddZ";
        if b.len() != shape.len()
            || !b.iter().zip(shape).all(|(&got, &want)| match want {
                b'd' => got.is_ascii_digit(),
                _ => got == want,
            })
        {
            return Err(wrong());
        }
        let number = |from: usize, to: usize| -> i64 {
            b[from..to]
                .iter()
                .fold(0, |acc, digit| acc * 10 + i64::from(digit - b'0'))
        };
        let (year, month, day) = (number(0, 4), number(5, 7), number(8, 10));
        let (hour, minute, second) = (number(11, 13), number(14, 16), number(17, 19));
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return Err(wrong());
        }
        if hour > 23 || minute > 59 || second > 59 {
            return Err(wrong());
        }
        let days = days_from_civil(year, month, day);
        if civil_from_days(days) != (year, month, day) {
            return Err(wrong());
        }
        let secs = days * DAY as i64 + hour * 3600 + minute * 60 + second;
        u64::try_from(secs)
            .ok()
            .and_then(Stamp::from_unix)
            .ok_or_else(wrong)
    }
}

impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = civil_from_days((self.0 / DAY) as i64);
        let rest = self.0 % DAY;
        let (hour, minute, second) = (rest / 3600, rest % 3600 / 60, rest % 60);
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"
        )
    }
}

/// Days since 1970-01-01 of a date in the proleptic Gregorian calendar (Howard Hinnant's
/// `days_from_civil`).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The inverse of `days_from_civil`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_moments_print_as_the_calendar_says() {
        for (secs, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_000_000_000, "2001-09-09T01:46:40Z"),
            (1_700_000_000, "2023-11-14T22:13:20Z"),
            (4_102_444_800, "2100-01-01T00:00:00Z"),
            (LAST, "9999-12-31T23:59:59Z"),
        ] {
            let stamp = Stamp::from_unix(secs).unwrap();
            assert_eq!(stamp.to_string(), text);
            assert_eq!(Stamp::parse(text).unwrap(), stamp);
        }
    }

    #[test]
    fn every_day_for_two_centuries_survives_a_print_and_a_read() {
        let mut secs = 0;
        while secs < 5_000_000_000 {
            let stamp = Stamp::from_unix(secs).unwrap();
            assert_eq!(Stamp::parse(&stamp.to_string()).unwrap(), stamp);
            secs += DAY + 3_661;
        }
    }

    #[test]
    fn a_time_that_is_not_in_the_one_form_or_not_on_the_calendar_is_refused() {
        for bad in [
            "",
            "2026-12-01T14:20:05",
            "2026-12-01 14:20:05Z",
            "2026-12-01T14:20:05+00:00",
            "2026-12-01T14:20:05.000Z",
            "2026-13-01T14:20:05Z",
            "2026-00-01T14:20:05Z",
            "2026-12-00T14:20:05Z",
            "2026-02-29T14:20:05Z",
            "2026-04-31T14:20:05Z",
            "2026-12-01T24:00:00Z",
            "2026-12-01T14:60:00Z",
            "2026-12-01T14:20:60Z",
            "1969-12-31T23:59:59Z",
            "２０２６-12-01T14:20:05Z",
        ] {
            assert!(Stamp::parse(bad).is_err(), "{bad:?}");
        }
        assert!(Stamp::parse("2028-02-29T00:00:00Z").is_ok());
    }

    #[test]
    fn now_is_a_moment_after_this_code_was_written() {
        assert!(Stamp::now() > Stamp::parse("2026-12-01T00:00:00Z").unwrap());
    }
}
