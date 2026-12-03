//! A release of unbuilt, as `unbuilt.toml` names it: three numbers, `MAJOR.MINOR.PATCH`.
//!
//! A design folder names the release that draws it because a generated file is compared byte for
//! byte, and two releases can write different bytes from the same source. The value is parsed
//! once, here, so a settings file that holds a `Release` holds nothing else, such as a range, a
//! pre-release tag or a number that two spellings write two ways.

use serde::Deserialize;
use std::fmt;
use std::str::FromStr;

/// `MAJOR.MINOR.PATCH`, each a whole number written with digits and no leading zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Release {
    major: u64,
    minor: u64,
    patch: u64,
}

/// Text that is not a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotARelease(String);

impl fmt::Display for NotARelease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} is not a release, which is three whole numbers joined by dots, as in 0.2.0",
            self.0
        )
    }
}

impl std::error::Error for NotARelease {}

impl FromStr for Release {
    type Err = NotARelease;

    fn from_str(text: &str) -> Result<Release, NotARelease> {
        let refused = || NotARelease(text.to_owned());
        let mut parts = text.split('.');
        let (Some(major), Some(minor), Some(patch), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(refused());
        };
        let number = |part: &str| {
            let plain = !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_digit())
                && (part == "0" || !part.starts_with('0'));
            plain
                .then(|| part.parse().ok())
                .flatten()
                .ok_or_else(refused)
        };
        Ok(Release {
            major: number(major)?,
            minor: number(minor)?,
            patch: number(patch)?,
        })
    }
}

impl TryFrom<String> for Release {
    type Error = NotARelease;

    fn try_from(text: String) -> Result<Release, NotARelease> {
        text.parse()
    }
}

impl fmt::Display for Release {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_numbers_are_a_release_and_print_as_they_were_written() {
        for text in ["0.0.0", "0.2.0", "1.20.300", "10.0.7"] {
            let release: Release = text.parse().unwrap();
            assert_eq!(release.to_string(), text);
        }
        let release: Release = "1.2.3".parse().unwrap();
        assert_eq!((release.major, release.minor, release.patch), (1, 2, 3));
    }

    #[test]
    fn anything_but_three_plain_numbers_is_refused() {
        for text in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1..3",
            ".1.2",
            "1.2.",
            "v1.2.3",
            "1.2.3-rc.1",
            "1.2.3+build",
            "^1.2.3",
            ">=1.2.3",
            "1.2.x",
            "1.2.*",
            " 1.2.3",
            "1.2.3 ",
            "1. 2.3",
            "+1.2.3",
            "-1.2.3",
            "01.2.3",
            "1.02.3",
            "1.2.03",
            "00.2.3",
            "1.2.3\n",
            "１.2.3",
            "99999999999999999999.0.0",
        ] {
            assert!(text.parse::<Release>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn a_refusal_quotes_the_text_and_says_what_a_release_is() {
        let message = "1.2".parse::<Release>().unwrap_err().to_string();
        assert!(message.starts_with("\"1.2\" is not a release"), "{message}");
        assert!(message.contains("0.2.0"), "{message}");
    }
}
