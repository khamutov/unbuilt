//! The title of a product: the name that the header of its pages and its two token pages show.
//!
//! A product that has no title is shown by its folder name with a capital, so `acme-web` is
//! `Acme-web`. A title is for the name that this cannot make, such as `ACME Web`. `unbuilt.toml` and
//! the command line hold it as text, and it is read once, here, so that what the pages and the
//! settings file are written from is one line of at most 80 characters with no control character
//! in it. Markup is not refused: a title such as `Cats & Dogs` is a name, and each place that
//! writes it escapes it for that place.

use std::fmt;
use std::str::FromStr;

/// The most characters that a title holds. The header shows it on one line, in a bar.
pub const MAX_CHARS: usize = 80;

/// The name of a product as its pages say it: not empty, one line, trimmed, and at most
/// `MAX_CHARS` characters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title(String);

/// Why a text is no title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TitleError {
    /// Nothing is left of the text once its spaces at both ends are cut.
    Empty,
    /// The text holds a line break or another control character, such as a tab.
    NotOneLine,
    /// The text is longer than `MAX_CHARS`.
    TooLong { chars: usize },
}

impl fmt::Display for TitleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TitleError::Empty => write!(
                f,
                "a title is the name that the pages show, and this one is empty or only spaces"
            ),
            TitleError::NotOneLine => write!(
                f,
                "a title is one line of text, and this one has a line break or another control character"
            ),
            TitleError::TooLong { chars } => write!(
                f,
                "a title is at most {MAX_CHARS} characters, and this one has {chars}"
            ),
        }
    }
}

impl std::error::Error for TitleError {}

impl Title {
    /// The title that `text` holds once its spaces at both ends are cut.
    pub fn parse(text: &str) -> Result<Title, TitleError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(TitleError::Empty);
        }
        if text.chars().any(breaks_the_line) {
            return Err(TitleError::NotOneLine);
        }
        let chars = text.chars().count();
        if chars > MAX_CHARS {
            return Err(TitleError::TooLong { chars });
        }
        Ok(Title(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A control character, or one of the two separators that Unicode makes line breaks of.
fn breaks_the_line(c: char) -> bool {
    c.is_control() || c == '\u{2028}' || c == '\u{2029}'
}

impl FromStr for Title {
    type Err = TitleError;

    fn from_str(text: &str) -> Result<Title, TitleError> {
        Title::parse(text)
    }
}

impl fmt::Display for Title {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(text: &str) -> String {
        Title::parse(text).unwrap().as_str().to_owned()
    }

    #[test]
    fn a_title_is_one_line_of_text_whatever_the_text_says() {
        for text in [
            "ACME Web",
            "Acme",
            "a",
            "Cats & Dogs <3",
            "say \"hi\" \\ bye",
            "it's",
            "Café ☕ 日本語",
            "A-1 (beta)",
        ] {
            assert_eq!(title(text), text);
        }
    }

    #[test]
    fn the_spaces_at_both_ends_are_cut_and_the_spaces_inside_stay() {
        assert_eq!(title("  ACME Web \t"), "ACME Web");
        assert_eq!(title("\nACME  Web\n"), "ACME  Web");
        assert_eq!(title("\u{a0}ACME\u{3000}"), "ACME");
    }

    #[test]
    fn nothing_but_spaces_is_empty() {
        for text in ["", " ", "   ", "\n\t ", "\u{3000}\u{a0}", "\r\n"] {
            assert_eq!(Title::parse(text), Err(TitleError::Empty), "{text:?}");
        }
    }

    #[test]
    fn a_line_break_or_a_control_character_inside_is_not_one_line() {
        for text in [
            "A\nB",
            "A\r\nB",
            "A\rB",
            "A\tB",
            "A\u{0}B",
            "A\u{1b}[0mB",
            "A\u{7f}B",
            "A\u{85}B",
            "A\u{2028}B",
            "A\u{2029}B",
        ] {
            assert_eq!(Title::parse(text), Err(TitleError::NotOneLine), "{text:?}");
        }
    }

    #[test]
    fn a_title_is_counted_in_characters_after_the_spaces_at_its_ends_are_cut() {
        let longest = "é".repeat(MAX_CHARS);
        assert!(longest.len() > MAX_CHARS);
        assert_eq!(title(&longest), longest);
        assert_eq!(title(&format!("  {longest}  ")), longest);
        let one_more = "é".repeat(MAX_CHARS + 1);
        assert_eq!(
            Title::parse(&one_more),
            Err(TitleError::TooLong {
                chars: MAX_CHARS + 1
            })
        );
        assert_eq!(
            Title::parse(&"x".repeat(500)),
            Err(TitleError::TooLong { chars: 500 })
        );
    }

    #[test]
    fn each_refusal_says_the_rule_and_what_is_wrong_with_the_text() {
        let message = |text: &str| Title::parse(text).unwrap_err().to_string();
        assert_eq!(
            message(" "),
            "a title is the name that the pages show, and this one is empty or only spaces"
        );
        assert_eq!(
            message("a\nb"),
            "a title is one line of text, and this one has a line break or another control character"
        );
        assert_eq!(
            message(&"x".repeat(81)),
            "a title is at most 80 characters, and this one has 81"
        );
    }

    #[test]
    fn a_title_is_read_from_the_command_line_as_parse_reads_it() {
        assert_eq!(" X ".parse::<Title>().unwrap().to_string(), "X");
        assert!("".parse::<Title>().is_err());
    }
}
