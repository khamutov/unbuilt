use crate::names::{FlowId, ScreenFile};
use crate::refusal::Refusal;
use crate::stamp::Stamp;
use serde::{Deserialize, Serialize};
use std::fmt;

pub const MAX_TEXT: usize = 4000;
pub const MAX_TARGET: usize = 200;
pub const MAX_TARGET_TEXT: usize = 120;
pub const MAX_REPLIES: usize = 200;
pub const MAX_COMMENTS: usize = 2000;
const MAX_ID: u32 = 1_000_000_000;
const MAX_POINT: i64 = 10_000_000;
const MAX_WIDTH: i64 = 100_000;
/// The most elements one selector may match in a screen for a pin to name one of them.
pub const MAX_MATCHES: u32 = 100_000;

/// The number on a pin. It is never reused in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommentId(u32);

impl CommentId {
    pub fn new(number: i64) -> Result<Self, Refusal> {
        u32::try_from(number)
            .ok()
            .filter(|n| (1..=MAX_ID).contains(n))
            .map(CommentId)
            .ok_or_else(|| {
                Refusal::invalid(format!("an id must be a whole number from 1 to {MAX_ID}"))
            })
    }

    pub fn get(self) -> u32 {
        self.0
    }

    fn next(self) -> Option<Self> {
        (self.0 < MAX_ID).then(|| CommentId(self.0 + 1))
    }
}

impl fmt::Display for CommentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Resolved,
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Status::Open => "open",
            Status::Resolved => "resolved",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
}

impl fmt::Display for Theme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Author {
    Reviewer,
    Agent,
}

impl fmt::Display for Author {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Author::Reviewer => "reviewer",
            Author::Agent => "agent",
        })
    }
}

/// What a person wrote: 1 to 4000 characters, with line breaks and tabs and no other control
/// character. It is held as given, so a caller that wants it trimmed trims before it parses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text(String);

impl Text {
    pub fn parse(text: &str) -> Result<Self, Refusal> {
        if text.trim().is_empty() {
            return Err(Refusal::invalid("the text must not be empty"));
        }
        if text.chars().count() > MAX_TEXT {
            return Err(Refusal::invalid(format!(
                "the text is at most {MAX_TEXT} characters"
            )));
        }
        if text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t')
        {
            return Err(Refusal::invalid(
                "the text has a character that a comment file does not hold",
            ));
        }
        Ok(Text(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One line of at most `MAX` characters, which may be empty. The `target` of a comment and its
/// text are this: they say what is under a pin, and nothing depends on them being whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet<const MAX: usize>(String);

pub type Target = Snippet<MAX_TARGET>;
pub type TargetText = Snippet<MAX_TARGET_TEXT>;

impl<const MAX: usize> Snippet<MAX> {
    pub fn empty() -> Self {
        Snippet(String::new())
    }

    /// For a file, which must already be in the form this type holds.
    pub fn parse(what: &str, text: &str) -> Result<Self, Refusal> {
        if text.chars().any(char::is_control) {
            return Err(Refusal::invalid(format!(
                "{what} must be one line without control characters"
            )));
        }
        if text.chars().count() > MAX {
            return Err(Refusal::invalid(format!(
                "{what} is at most {MAX} characters"
            )));
        }
        Ok(Snippet(text.to_owned()))
    }

    /// For a request: white space runs become one space, controls go, and the rest is cut to fit.
    pub fn clamp(text: &str) -> Self {
        let words: Vec<&str> = text
            .split(|c: char| c.is_whitespace() || c.is_control())
            .filter(|word| !word.is_empty())
            .collect();
        Snippet(words.join(" ").chars().take(MAX).collect())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub fn new(x: i64, y: i64) -> Result<Self, Refusal> {
        let check = |name: &str, value: i64| {
            i32::try_from(value)
                .ok()
                .filter(|v| i64::from(*v).abs() <= MAX_POINT)
                .ok_or_else(|| {
                    Refusal::invalid(format!(
                        "{name} must be a whole number from -{MAX_POINT} to {MAX_POINT}"
                    ))
                })
        };
        Ok(Point {
            x: check("x", x)?,
            y: check("y", y)?,
        })
    }
}

/// The width of a frame, in CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Width(u32);

impl Width {
    pub fn new(pixels: i64) -> Result<Self, Refusal> {
        u32::try_from(pixels)
            .ok()
            .filter(|w| (1..=MAX_WIDTH as u32).contains(w))
            .map(Width)
            .ok_or_else(|| {
                Refusal::invalid(format!(
                    "width must be a whole number from 1 to {MAX_WIDTH}"
                ))
            })
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

/// Which element of a screen the pin was on, among those that the comment's `target` selector
/// named in the screen's document when the pin was dropped: the `nth` of the `of` that matched,
/// counted from 1 in document order. The selector alone is short and often names many elements, so
/// this is what picks one. `of` is kept so that a page that has changed since can be told from one
/// that has not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nth {
    nth: u32,
    of: u32,
}

impl Nth {
    pub fn new(nth: i64, of: i64) -> Result<Self, Refusal> {
        let of = u32::try_from(of)
            .ok()
            .filter(|of| (1..=MAX_MATCHES).contains(of))
            .ok_or_else(|| {
                Refusal::invalid(format!(
                    "target_of must be a whole number from 1 to {MAX_MATCHES}"
                ))
            })?;
        let nth = u32::try_from(nth)
            .ok()
            .filter(|nth| (1..=of).contains(nth))
            .ok_or_else(|| {
                Refusal::invalid("target_nth must be a whole number from 1 to target_of")
            })?;
        Ok(Nth { nth, of })
    }

    /// The pair of flat fields that a file and a request spell: both are given, or neither.
    pub fn from_parts(nth: Option<i64>, of: Option<i64>) -> Result<Option<Self>, Refusal> {
        match (nth, of) {
            (None, None) => Ok(None),
            (Some(nth), Some(of)) => Nth::new(nth, of).map(Some),
            _ => Err(Refusal::invalid(
                "target_nth and target_of must both be numbers or both be null",
            )),
        }
    }

    pub fn nth(self) -> u32 {
        self.nth
    }

    pub fn of(self) -> u32 {
        self.of
    }
}

/// Where a comment points. A screen comment is a point inside a screen, in the screen's own CSS
/// pixels, in the frame of one width and theme, and it may say which element of the screen is
/// under the point. A board comment is a point relative to the top-left corner of the state's box,
/// in the canvas's layout pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
    Screen {
        screen: ScreenFile,
        width: Width,
        theme: Theme,
        point: Point,
        nth: Option<Nth>,
    },
    Board {
        point: Point,
    },
}

impl Pin {
    /// The pin of the flat fields that a file and a request spell: all three of `screen`, `width`
    /// and `theme` are given, or none is.
    pub fn from_parts(
        screen: Option<String>,
        width: Option<i64>,
        theme: Option<Theme>,
        x: i64,
        y: i64,
    ) -> Result<Self, Refusal> {
        let point = Point::new(x, y)?;
        match (screen, width, theme) {
            (None, None, None) => Ok(Pin::Board { point }),
            (Some(screen), Some(width), Some(theme)) => Ok(Pin::Screen {
                screen: ScreenFile::parse(&screen)?,
                width: Width::new(width)?,
                theme,
                point,
                nth: None,
            }),
            (None, _, _) => Err(Refusal::invalid(
                "width and theme must be null when screen is null",
            )),
            (Some(_), _, _) => Err(Refusal::invalid(
                "a pin on a screen needs the width and the theme of its frame",
            )),
        }
    }

    /// The pin that names an element, which only a pin on a screen can: a board's elements are not
    /// in a screen's document. A target that is empty names none, so it has no place among any.
    pub fn with_element(self, target: &Target, nth: Option<Nth>) -> Result<Self, Refusal> {
        match (self, nth) {
            (pin, None) => Ok(pin),
            (Pin::Board { .. }, Some(_)) => Err(Refusal::invalid(
                "target_nth and target_of must be null for a pin on the board",
            )),
            (Pin::Screen { .. }, Some(_)) if target.as_str().is_empty() => Err(Refusal::invalid(
                "target_nth and target_of must be null when target is empty",
            )),
            (
                Pin::Screen {
                    screen,
                    width,
                    theme,
                    point,
                    ..
                },
                nth,
            ) => Ok(Pin::Screen {
                screen,
                width,
                theme,
                point,
                nth,
            }),
        }
    }

    pub fn point(&self) -> Point {
        match self {
            Pin::Screen { point, .. } | Pin::Board { point } => *point,
        }
    }

    pub fn nth(&self) -> Option<Nth> {
        match self {
            Pin::Screen { nth, .. } => *nth,
            Pin::Board { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub at: Stamp,
    pub by: Author,
    pub text: Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub id: CommentId,
    pub status: Status,
    pub flow: FlowId,
    pub pin: Pin,
    pub target: Target,
    pub target_text: TargetText,
    pub text: Text,
    pub at: Stamp,
    pub replies: Vec<Reply>,
}

impl Comment {
    pub(super) fn push_reply(&mut self, reply: Reply) -> Result<(), Refusal> {
        if self.replies.len() >= MAX_REPLIES {
            return Err(Refusal::invalid(format!(
                "a comment has at most {MAX_REPLIES} replies"
            )));
        }
        self.replies.push(reply);
        Ok(())
    }
}

/// The comments of one board, in file order, which is the order of their ids.
///
/// `retired` is the number of a deleted comment that was above every comment left. The file keeps
/// it as a last line, `{"deleted":N}`, because the next comment must not take a number that was
/// once in use. It is `None` as soon as a comment above it exists, which holds the same fact.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommentFile {
    pub comments: Vec<Comment>,
    pub retired: Option<CommentId>,
}

impl CommentFile {
    /// One more than the largest number the file has held, or `None` when none is left.
    pub fn next_id(&self) -> Option<CommentId> {
        let top = self.comments.iter().map(|c| c.id).chain(self.retired).max();
        match top {
            None => CommentId::new(1).ok(),
            Some(top) => top.next(),
        }
    }

    pub(super) fn position(&self, id: CommentId) -> Result<usize, Refusal> {
        self.comments
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| Refusal::not_found(format!("there is no comment {id}")))
    }

    pub(super) fn comment_mut(&mut self, id: CommentId) -> Result<&mut Comment, Refusal> {
        let at = self.position(id)?;
        Ok(&mut self.comments[at])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_one_to_four_thousand_characters_and_holds_no_control_but_breaks() {
        assert!(Text::parse("fix the margin").is_ok());
        assert!(Text::parse("two\nlines\tand a tab").is_ok());
        assert!(Text::parse(&"é".repeat(MAX_TEXT)).is_ok());
        for bad in ["", "  \n ", "a\0b", "a\rb", "a\u{7f}b", "a\u{1b}[0m"] {
            assert!(Text::parse(bad).is_err(), "{bad:?}");
        }
        assert!(Text::parse(&"é".repeat(MAX_TEXT + 1)).is_err());
    }

    #[test]
    fn a_snippet_in_a_file_is_one_line_within_its_limit() {
        assert!(Target::parse("target", "a.al-pool__link").is_ok());
        assert!(Target::parse("target", "").is_ok());
        assert!(Target::parse("target", "a\nb").is_err());
        assert!(TargetText::parse("target_text", &"x".repeat(MAX_TARGET_TEXT)).is_ok());
        assert!(TargetText::parse("target_text", &"x".repeat(MAX_TARGET_TEXT + 1)).is_err());
    }

    #[test]
    fn a_snippet_in_a_request_is_made_to_fit_and_not_refused() {
        let clamped = TargetText::clamp("  Open\n   the\trun\u{0} log  ");
        assert_eq!(clamped.as_str(), "Open the run log");
        let long = TargetText::clamp(&"ab ".repeat(100));
        assert_eq!(long.as_str().chars().count(), MAX_TARGET_TEXT);
    }

    #[test]
    fn a_pin_has_all_of_screen_width_and_theme_or_none() {
        let on_screen = |s: Option<&str>, w, t| Pin::from_parts(s.map(str::to_owned), w, t, 10, 20);
        assert!(matches!(
            on_screen(Some("a.html"), Some(1280), Some(Theme::Dark)),
            Ok(Pin::Screen { .. })
        ));
        assert!(matches!(on_screen(None, None, None), Ok(Pin::Board { .. })));
        assert!(on_screen(Some("a.html"), None, Some(Theme::Dark)).is_err());
        assert!(on_screen(Some("a.html"), Some(1280), None).is_err());
        assert!(on_screen(None, Some(1280), None).is_err());
        assert!(on_screen(None, None, Some(Theme::Light)).is_err());
        assert!(on_screen(Some("../a.html"), Some(1280), Some(Theme::Dark)).is_err());
        assert!(on_screen(Some("a.html"), Some(0), Some(Theme::Dark)).is_err());
    }

    #[test]
    fn a_point_is_a_whole_number_within_ten_million_pixels() {
        assert!(Point::new(-10_000_000, 10_000_000).is_ok());
        assert!(Point::new(10_000_001, 0).is_err());
        assert!(Point::new(0, -10_000_001).is_err());
        assert!(Point::new(i64::MAX, 0).is_err());
    }

    #[test]
    fn an_id_is_one_to_a_billion() {
        assert!(CommentId::new(1).is_ok());
        assert!(CommentId::new(0).is_err());
        assert!(CommentId::new(-1).is_err());
        assert!(CommentId::new(1_000_000_000).is_ok());
        assert!(CommentId::new(1_000_000_001).is_err());
        assert!(CommentId::new(1_000_000_000).unwrap().next().is_none());
    }
}
