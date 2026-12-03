//! The names that a comment file and a path are built from. Each is checked once, where it is
//! made, so a path is never built from a string that was not.

use crate::refusal::Refusal;
use std::borrow::Borrow;
use std::fmt;

macro_rules! checked_name {
    ($(#[$meta:meta])* $name:ident, $what:literal, $check:path) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(String);

        impl $name {
            pub fn parse(text: &str) -> Result<Self, Refusal> {
                if $check(text) {
                    Ok(Self(text.to_owned()))
                } else {
                    Err(Refusal::invalid(concat!(
                        $what,
                        " is not a name that this design uses"
                    )))
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        /// A map keyed by the name is looked up by its text, which compares and hashes the same.
        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }
    };
}

checked_name!(
    /// A folder of the design that holds boards, such as `almanac`.
    ProductName,
    "the product",
    slug
);
checked_name!(
    /// The file stem of a board page, such as `desktop-activity`.
    BoardName,
    "the board",
    slug
);
checked_name!(
    /// The id of a `section.board-flow` of a board.
    FlowId,
    "the flow",
    flow_id
);
checked_name!(
    /// The file name of a screen page, such as `desktop-activity-running.html`.
    ScreenFile,
    "the screen",
    screen_file
);

const MAX_SLUG: usize = 64;
const MAX_FLOW_ID: usize = 100;

/// `[a-z0-9][a-z0-9-]*`, at most 64 long.
fn slug(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_SLUG
        && text
            .bytes()
            .enumerate()
            .all(|(at, b)| b.is_ascii_lowercase() || b.is_ascii_digit() || (at > 0 && b == b'-'))
}

/// `[A-Za-z0-9][A-Za-z0-9_.:-]*`, at most 100 long.
fn flow_id(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_FLOW_ID
        && text.bytes().enumerate().all(|(at, b)| {
            b.is_ascii_alphanumeric() || (at > 0 && matches!(b, b'_' | b'.' | b':' | b'-'))
        })
}

fn screen_file(text: &str) -> bool {
    text.strip_suffix(".html").is_some_and(slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_lower_case_words_joined_by_dashes() {
        for good in ["a", "0", "desktop-activity", "a-b-9"] {
            assert!(BoardName::parse(good).is_ok(), "{good}");
        }
        for bad in [
            "", "-a", "A", "a_b", "a.b", "a/b", "..", ".", "a b", "a\n", "é", "a%2fb", "a\\b",
        ] {
            assert!(BoardName::parse(bad).is_err(), "{bad:?}");
        }
        assert!(BoardName::parse(&"a".repeat(64)).is_ok());
        assert!(ProductName::parse(&"a".repeat(65)).is_err());
    }

    #[test]
    fn a_flow_id_may_hold_what_an_html_id_in_a_board_does() {
        assert!(FlowId::parse("State.1:run_a-b").is_ok());
        assert!(FlowId::parse("1").is_ok());
        for bad in ["", "-a", "a b", "a/b", "a\"b", "a#b"] {
            assert!(FlowId::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_screen_is_a_file_name_of_a_page_and_not_a_path() {
        assert!(ScreenFile::parse("desktop-activity-running.html").is_ok());
        for bad in [
            "x",
            ".html",
            "x.css",
            "x.HTML",
            "../x.html",
            "a/x.html",
            "x.html/",
            "x.html#pin-dark",
        ] {
            assert!(ScreenFile::parse(bad).is_err(), "{bad:?}");
        }
    }
}
