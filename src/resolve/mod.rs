//! The element of a screen that a pin points at, found in the screen's source. A pin records a
//! short selector, the element's text, and the place of the element among those that the selector
//! matched, and this turns them into the line and column of the element's start tag.
//!
//! It reads the screen's file as it is on disk, so it finds the element of the markup that is
//! written, and not one that a script of the page makes. The result is typed, so that the
//! commands that print it and the callers that act on it share one answer. Nothing here prints.

mod selector;
mod tree;

use crate::comments::{Comment, Nth, Pin};
use crate::lines;
use crate::names::{ProductName, ScreenFile};
use crate::paths::Design;
use crate::refusal::Refusal;
use selector::Selector;
use std::fmt;
use std::fs;
use tree::Tree;

/// What a pin recorded about the element under it. The strings are the comment's `target` and
/// `target_text`, and `nth` is its `target_nth` and `target_of`.
#[derive(Debug, Clone, Copy)]
pub struct Pointed<'a> {
    pub selector: &'a str,
    pub text: &'a str,
    pub nth: Option<Nth>,
}

/// The element in the source of its screen: where its start tag is, and the markup it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// The screen's file from the design folder, such as `almanac/screens/month-notes.html`, with
    /// `/` between the names.
    pub file: String,
    /// Counted from 1, where the `<` is.
    pub line: usize,
    /// Counted from 1 in characters.
    pub column: usize,
    pub how: How,
    /// The element as the file writes it, from its start tag to its end tag, with the file's own
    /// line breaks and indentation. An element with no end tag of its own, such as a `li` that the
    /// next `li` closes, ends where that next tag begins, without the white space before it.
    pub markup: String,
}

/// The first lines of an element's markup, for a reader that has room for only so many.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excerpt<'a> {
    pub text: &'a str,
    /// How many lines of the markup come after `text`.
    pub omitted: usize,
}

impl Resolved {
    /// The line of the file that the element's last character is on.
    pub fn end_line(&self) -> usize {
        self.line + self.markup.matches('\n').count()
    }

    /// The first `max` lines of the markup, and how many lines are left out.
    pub fn excerpt(&self, max: usize) -> Excerpt<'_> {
        let cut = self
            .markup
            .match_indices('\n')
            .nth(max.saturating_sub(1))
            .map(|(at, _)| at);
        match cut {
            Some(at) => Excerpt {
                text: &self.markup[..at],
                omitted: self.markup[at + 1..].matches('\n').count() + 1,
            },
            None => Excerpt {
                text: &self.markup,
                omitted: 0,
            },
        }
    }
}

/// How sure the answer is. Only `AtItsPlace` is a claim that the page is as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// The element at the recorded place has the recorded text, and the selector matches as many
    /// elements as it did.
    AtItsPlace,
    /// The selector matches another number of elements than it did, so the page has changed since
    /// the pin was dropped, and this is the element with the recorded text that is nearest to the
    /// recorded place. It may be a neighbour of the one the pin was on.
    Shifted { was: u32, now: u32 },
    /// The recorded place does not fit, and this is the only one of the `among` elements that the
    /// selector matches that has the recorded text.
    ByText { among: usize },
    /// The element at the recorded place has other text now, and no single other element has the
    /// recorded text, but the selector matches as many elements as it did, so this is probably the
    /// same element, reworded.
    Reworded,
}

/// Why no element is named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unresolved {
    /// The pin is on the board outside any frame, and a board's elements are not a screen's.
    OnTheBoard,
    /// The pin records no selector, only a point.
    NoTarget,
    /// The screen's file is not there.
    ScreenGone { file: String },
    /// The screen's file cannot be read, or leads out of the folder.
    ScreenUnreadable { file: String, reason: String },
    /// The recorded selector is outside what this tool reads.
    SelectorNotRead { reason: String },
    /// The screen has no element that the selector matches.
    NoMatch,
    /// The selector matches `matches` elements, and none can be told as the one the pin was on.
    Lost { matches: usize },
}

impl fmt::Display for How {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            How::AtItsPlace => {
                f.write_str("the element at the recorded place, with the recorded text")
            }
            How::Shifted { was, now } => write!(
                f,
                "the page has changed since the pin was dropped: the target matched {was} elements \
                 then and matches {now} now, and this is the element with the recorded text that is \
                 nearest to the recorded place, so it may be a neighbour of the one the pin was on"
            ),
            How::ByText { among } => write!(
                f,
                "found by its text: the recorded place does not fit, and this is the only one of \
                 the {among} elements that the target matches with the recorded text"
            ),
            How::Reworded => f.write_str(
                "the element at the recorded place does not have the recorded text any more, so it \
                 was probably reworded: the target matches as many elements as before",
            ),
        }
    }
}

impl fmt::Display for Unresolved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unresolved::OnTheBoard => f.write_str("the pin is on the board and not on a screen"),
            Unresolved::NoTarget => f.write_str("the pin records no element, only a point"),
            Unresolved::ScreenGone { file } => write!(f, "{file} is not there any more"),
            Unresolved::ScreenUnreadable { file, reason } => {
                write!(f, "{file} cannot be read ({reason})")
            }
            Unresolved::SelectorNotRead { reason } => {
                write!(f, "the target is not one this tool reads: {reason}")
            }
            Unresolved::NoMatch => {
                f.write_str("no element of the screen matches the target any more")
            }
            Unresolved::Lost { matches } => write!(
                f,
                "the target matches {matches} element{} now, and none of them can be told as the one \
                 the pin was on",
                if *matches == 1 { "" } else { "s" }
            ),
        }
    }
}

/// The element that a pin on a screen of `product` points at.
pub fn resolve(
    design: &Design,
    product: &ProductName,
    screen: &ScreenFile,
    pointed: Pointed<'_>,
) -> Result<Resolved, Unresolved> {
    if pointed.selector.is_empty() {
        return Err(Unresolved::NoTarget);
    }
    let file = format!("{product}/screens/{screen}");
    let path = design
        .screen(product, screen)
        .map_err(|refusal| match refusal {
            Refusal::NotFound(_) => Unresolved::ScreenGone { file: file.clone() },
            other => Unresolved::ScreenUnreadable {
                file: file.clone(),
                reason: other.to_string(),
            },
        })?;
    let html = fs::read(&path).map_err(|error| Unresolved::ScreenUnreadable {
        file: file.clone(),
        reason: error.to_string(),
    })?;
    find(&String::from_utf8_lossy(&html), file, pointed)
}

/// The element that a comment points at: the comment's pin, selector, text and place, and the
/// product of its board.
pub fn resolve_comment(
    design: &Design,
    product: &ProductName,
    comment: &Comment,
) -> Result<Resolved, Unresolved> {
    let Pin::Screen { screen, nth, .. } = &comment.pin else {
        return Err(Unresolved::OnTheBoard);
    };
    resolve(
        design,
        product,
        screen,
        Pointed {
            selector: comment.target.as_str(),
            text: comment.target_text.as_str(),
            nth: *nth,
        },
    )
}

/// The same in a page that is already read. `file` is what the answer calls the page.
///
/// The recorded place is trusted while the selector matches as many elements as it did, and the
/// text is what confirms it. When the count has changed, an element was added or removed, and
/// every element after it moved by up to that many places, so the answer is the nearest element
/// with the recorded text, if one is nearer than the rest and within that many places.
fn find(html: &str, file: String, pointed: Pointed<'_>) -> Result<Resolved, Unresolved> {
    let selector = Selector::parse(pointed.selector)
        .map_err(|reason| Unresolved::SelectorNotRead { reason })?;
    let tree = Tree::build(html);
    let matched: Vec<usize> = tree
        .ids()
        .filter(|id| tree.element(*id).in_document && selector.matches(&tree, *id))
        .collect();
    let count = matched.len();
    if count == 0 {
        return Err(Unresolved::NoMatch);
    }
    let said = squash(pointed.text);
    // Places in `matched`, counted from 0, of the elements whose text is the recorded text.
    let reading: Vec<usize> = (0..count)
        .filter(|place| tree.text(matched[*place]).starts_with(&said))
        .collect();
    let at = |place: usize, how: How| {
        let element = tree.element(matched[place]);
        Ok(Resolved {
            file,
            line: element.line,
            column: lines::column(html, element.span.start),
            how,
            markup: html
                .get(element.span.clone())
                .unwrap_or_default()
                .trim_end()
                .to_owned(),
        })
    };
    let Some(nth) = pointed.nth else {
        return match (reading.as_slice(), count) {
            ([only], 1) => at(*only, How::AtItsPlace),
            ([only], _) => at(*only, How::ByText { among: count }),
            ([], 1) => at(0, How::Reworded),
            _ => Err(Unresolved::Lost { matches: count }),
        };
    };
    let want = usize::try_from(nth.nth()).map_or(usize::MAX, |nth| nth - 1);
    let was = usize::try_from(nth.of()).unwrap_or(usize::MAX);
    if count == was && reading.contains(&want) {
        return at(want, How::AtItsPlace);
    }
    if count == was && reading.len() != 1 {
        return at(want, How::Reworded);
    }
    if let [only] = reading.as_slice() {
        return at(*only, How::ByText { among: count });
    }
    let gap = count.abs_diff(was);
    let near = |place: &usize| place.abs_diff(want);
    let nearest = reading
        .iter()
        .min_by_key(|place| near(place))
        .filter(|place| near(place) <= gap)
        .filter(|place| {
            reading
                .iter()
                .filter(|other| near(other) == near(place))
                .count()
                == 1
        });
    match nearest {
        Some(place) => at(
            *place,
            How::Shifted {
                was: nth.of(),
                now: u32::try_from(count).unwrap_or(u32::MAX),
            },
        ),
        None => Err(Unresolved::Lost { matches: count }),
    }
}

/// Text as a person reads it, for comparing the text a pin recorded with the text in the markup.
/// What the browser showed is not the markup's text letter for letter: it lays white space out,
/// may change the case, and writes the characters of a reference that this tool leaves as it is
/// written, such as `&copy;`. So only the letters and digits are kept, in lower case, and a
/// reference is dropped.
fn squash(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let reference = (c == '&').then(|| reference_length(rest)).flatten();
        rest = &rest[reference.unwrap_or(c.len_utf8())..];
        if reference.is_none() {
            kept.extend(c.to_lowercase().filter(|l| l.is_alphanumeric()));
        }
    }
    kept
}

/// The length of the `&name;` or `&#123;` that starts `text`, or `None`. A name is at most 31
/// characters, so the `;` is looked for only that far, and a text of many `&` is read once.
fn reference_length(text: &str) -> Option<usize> {
    let end = text.bytes().take(33).position(|byte| byte == b';')?;
    let name = &text[1..end];
    let named = (1..=31).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#');
    named.then_some(end + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: [&str; 10] = [
        "Edit", "Edit", "Edit", "Write", "Edit", "Edit", "Edit", "Write", "Edit", "Write",
    ];

    /// A page with one list item for each text, each on a line of its own from line 3, holding a
    /// link with the class `act`.
    fn page(rows: &[&str]) -> String {
        let items: Vec<String> = rows
            .iter()
            .map(|text| format!("<li><a class=\"act\" href=\"#\">{text}</a>"))
            .collect();
        format!("<body>\n<ul>\n{}\n</ul>", items.join("\n"))
    }

    fn find_in(html: &str, text: &str, place: Option<(i64, i64)>) -> Result<Resolved, Unresolved> {
        find(
            html,
            "p/screens/s.html".to_owned(),
            Pointed {
                selector: "a.act",
                text,
                nth: place.map(|(nth, of)| Nth::new(nth, of).unwrap()),
            },
        )
    }

    fn line_of(found: Result<Resolved, Unresolved>) -> (usize, How) {
        let found = found.unwrap();
        (found.line, found.how)
    }

    #[test]
    fn the_recorded_place_among_many_matches_picks_the_one_element_and_its_start_tag() {
        let html = page(&ROWS);
        let found = find_in(&html, "Write", Some((4, 10))).unwrap();
        assert_eq!(
            found,
            Resolved {
                file: "p/screens/s.html".to_owned(),
                line: 6,
                column: 5,
                how: How::AtItsPlace,
                markup: r##"<a class="act" href="#">Write</a>"##.to_owned(),
            }
        );
        for (nth, text) in [(1, "Edit"), (8, "Write"), (10, "Write")] {
            let found = find_in(&html, text, Some((nth, 10))).unwrap();
            assert_eq!(found.line, 2 + usize::try_from(nth).unwrap());
        }
    }

    #[test]
    fn the_column_counts_the_characters_before_the_start_tag_on_its_line() {
        let found = find_in("<body>\n<p>é <a class=act>Edit</a>", "Edit", Some((1, 1))).unwrap();
        assert_eq!((found.line, found.column), (2, 6));
    }

    #[test]
    fn a_row_added_above_moves_the_element_and_the_answer_says_the_page_changed() {
        let mut rows = ROWS.to_vec();
        rows.insert(0, "Edit");
        let (line, how) = line_of(find_in(&page(&rows), "Write", Some((4, 10))));
        assert_eq!(line, 7, "the Write link that was fourth is fifth now");
        assert_eq!(how, How::Shifted { was: 10, now: 11 });
    }

    #[test]
    fn a_row_added_below_leaves_the_element_where_it_was_and_still_says_the_page_changed() {
        let mut rows = ROWS.to_vec();
        rows.push("Edit");
        let (line, how) = line_of(find_in(&page(&rows), "Write", Some((4, 10))));
        assert_eq!(line, 6);
        assert_eq!(how, How::Shifted { was: 10, now: 11 });
    }

    #[test]
    fn a_row_taken_out_above_moves_the_element_the_other_way() {
        let rows = &ROWS[1..];
        let (line, how) = line_of(find_in(&page(rows), "Write", Some((4, 10))));
        assert_eq!(line, 5, "the Write link that was fourth is third now");
        assert_eq!(how, How::Shifted { was: 10, now: 9 });
    }

    #[test]
    fn the_element_taken_out_is_not_guessed_when_others_have_its_text() {
        let mut rows = ROWS.to_vec();
        rows.remove(3);
        assert_eq!(
            find_in(&page(&rows), "Write", Some((4, 10))),
            Err(Unresolved::Lost { matches: 9 })
        );
    }

    #[test]
    fn a_gone_element_with_a_text_that_one_other_has_is_found_by_its_text() {
        let now = ["Edit", "Edit", "Edit", "Write", "Edit"];
        let (line, how) = line_of(find_in(&page(&now), "Write", Some((3, 4))));
        assert_eq!(line, 6);
        assert_eq!(how, How::ByText { among: 5 });
        let (line, how) = line_of(find_in(&page(&["Open", "Write"]), "Write", Some((4, 9))));
        assert_eq!((line, how), (4, How::ByText { among: 2 }));
    }

    #[test]
    fn a_reworded_element_at_its_place_is_named_and_said_to_be_reworded() {
        let mut rows = ROWS.to_vec();
        rows[3] = "Add a note";
        let (line, how) = line_of(find_in(&page(&rows), "Write", Some((4, 10))));
        assert_eq!((line, how), (6, How::Reworded));
    }

    #[test]
    fn nothing_that_matches_is_said_plainly() {
        let html = "<body><p>a</p>";
        assert_eq!(find_in(html, "x", Some((1, 3))), Err(Unresolved::NoMatch));
        assert_eq!(find_in(html, "x", None), Err(Unresolved::NoMatch));
    }

    #[test]
    fn a_selector_this_tool_does_not_read_is_said_with_why() {
        let found = find(
            "<body>",
            "f".to_owned(),
            Pointed {
                selector: "a:hover",
                text: "",
                nth: None,
            },
        );
        let Err(Unresolved::SelectorNotRead { reason }) = found else {
            panic!("{found:?}");
        };
        assert!(reason.contains("`:`"), "{reason}");
    }

    #[test]
    fn a_pin_with_no_recorded_place_is_named_only_when_one_element_fits() {
        let html = page(&["Edit", "Write", "Edit"]);
        assert_eq!(
            line_of(find_in(&html, "Write", None)),
            (4, How::ByText { among: 3 })
        );
        assert_eq!(
            find_in(&html, "Edit", None),
            Err(Unresolved::Lost { matches: 3 })
        );
        assert_eq!(
            line_of(find_in(&page(&["Write"]), "Write", None)),
            (3, How::AtItsPlace)
        );
        assert_eq!(
            line_of(find_in(&page(&["Open"]), "Write", None)),
            (3, How::Reworded)
        );
    }

    #[test]
    fn the_text_is_compared_as_a_reader_sees_it() {
        let html = "<body>\n<p class=t>  Save\n   <b>all</b>&copy; now </p>\n<p class=t>Other</p>";
        let found = |text: &str| {
            find(
                html,
                "f".to_owned(),
                Pointed {
                    selector: "p.t",
                    text,
                    nth: Some(Nth::new(1, 2).unwrap()),
                },
            )
            .map(|found| found.how)
        };
        assert_eq!(
            found("Save all © now"),
            Ok(How::AtItsPlace),
            "white space, and a reference"
        );
        assert_eq!(
            found("SAVE ALL"),
            Ok(How::AtItsPlace),
            "case, and a text cut short"
        );
        assert_eq!(
            found(""),
            Ok(How::AtItsPlace),
            "an element with no text names none"
        );
        assert_eq!(found("Other"), Ok(How::ByText { among: 2 }));
    }

    #[test]
    fn an_element_in_a_template_is_not_one_that_a_selector_names() {
        let html = "<body>\n<template><a class=act>Edit</a></template>\n<a class=act>Edit</a>";
        let found = find_in(html, "Edit", Some((1, 1))).unwrap();
        assert_eq!((found.line, found.how), (3, How::AtItsPlace));
    }

    #[test]
    fn an_element_is_given_as_the_markup_from_its_start_tag_to_its_end_tag() {
        let html = "<body>\n<div class=\"card\">\n  <a class=act>Edit</a>\n  <p>one\n  two</p>\n</div>\n<br>";
        let found = find(
            html,
            "p/screens/s.html".to_owned(),
            Pointed {
                selector: "div.card",
                text: "",
                nth: None,
            },
        )
        .unwrap();
        assert_eq!(
            found.markup,
            "<div class=\"card\">\n  <a class=act>Edit</a>\n  <p>one\n  two</p>\n</div>"
        );
        assert_eq!((found.line, found.end_line()), (2, 6));
    }

    #[test]
    fn an_element_that_the_next_one_closes_ends_before_the_white_space_that_comes_first() {
        let html = "<body>\n<ul>\n  <li class=row>one <b>a</b>\n  <li class=row>two\n</ul>";
        let first = find(
            html,
            "f".to_owned(),
            Pointed {
                selector: "li.row",
                text: "one",
                nth: Some(Nth::new(1, 2).unwrap()),
            },
        )
        .unwrap();
        assert_eq!(first.markup, "<li class=row>one <b>a</b>");
        let last = find(
            html,
            "f".to_owned(),
            Pointed {
                selector: "li.row",
                text: "two",
                nth: Some(Nth::new(2, 2).unwrap()),
            },
        )
        .unwrap();
        assert_eq!(
            last.markup, "<li class=row>two",
            "ended by the end of its list"
        );
    }

    #[test]
    fn a_void_element_and_one_that_closes_itself_are_their_one_tag() {
        let html = "<body>\n<img class=pic src=a.png>\n<span class=\"dot\"/>after";
        for (selector, markup) in [
            ("img.pic", "<img class=pic src=a.png>"),
            ("span.dot", "<span class=\"dot\"/>"),
        ] {
            let found = find(
                html,
                "f".to_owned(),
                Pointed {
                    selector,
                    text: "",
                    nth: None,
                },
            )
            .unwrap();
            assert_eq!(found.markup, markup);
        }
    }

    #[test]
    fn a_body_and_an_html_end_at_their_end_tags_though_those_close_nothing() {
        let html = "<html>\n<body>\n<p>a</p>\n</body>\n</html>\n";
        for (selector, markup) in [
            ("body", "<body>\n<p>a</p>\n</body>"),
            ("html", html.trim_end()),
        ] {
            let found = find(
                html,
                "f".to_owned(),
                Pointed {
                    selector,
                    text: "",
                    nth: None,
                },
            )
            .unwrap();
            assert_eq!(found.markup, markup, "{selector}");
        }
    }

    #[test]
    fn an_excerpt_keeps_the_first_lines_and_counts_those_left_out() {
        let at = |markup: &str| Resolved {
            file: "f".to_owned(),
            line: 1,
            column: 1,
            how: How::AtItsPlace,
            markup: markup.to_owned(),
        };
        let long = at("a\nb\nc\nd\ne");
        assert_eq!(
            long.excerpt(2),
            Excerpt {
                text: "a\nb",
                omitted: 3
            }
        );
        assert_eq!(
            long.excerpt(4),
            Excerpt {
                text: "a\nb\nc\nd",
                omitted: 1
            }
        );
        assert_eq!(
            long.excerpt(5),
            Excerpt {
                text: "a\nb\nc\nd\ne",
                omitted: 0
            }
        );
        assert_eq!(
            long.excerpt(40),
            Excerpt {
                text: "a\nb\nc\nd\ne",
                omitted: 0
            }
        );
        assert_eq!(
            at("one").excerpt(1),
            Excerpt {
                text: "one",
                omitted: 0
            }
        );
        assert_eq!(long.end_line(), 5);
    }
}
