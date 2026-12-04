//! The reader of the markup of a page, for the pages of the design folder: static specimens that
//! a person writes, with comments, `<style>` and `<script>` text, inline SVG, `<iframe>`s and
//! attributes with and without quotes.
//!
//! It is a tokenizer and not a parser. It gives the start tags with their attributes, the end
//! tags and the text, each with the line it starts on and a tag with its place in the text, and
//! builds no tree. Where a page is broken
//! it stops reading: a start tag with no `>`, an end tag with no `>` and a comment with no end end
//! the reading, and what follows is not read.
//!
//! - A start tag ends at the first `>` outside a quoted value. A name ends at a space, a `/` or a
//!   `>`. A duplicate attribute takes the last value. A tag that ends in `/>` is a start tag and
//!   an end tag.
//! - The content of `script`, `style`, `iframe`, `xmp`, `noembed` and `noframes` is text up to the
//!   end tag of that name, and is not read for entities. The content of `textarea` and `title` is
//!   text up to its end tag too, and is read for entities.
//! - A `plaintext` element is text to the end of the page.
//! - Text at the end of the page that ends in a `&` with no space or `;` after it is not read.
//! - Comments, declarations and processing instructions are skipped.
//! - Entities in attribute values and in text are read for the references that a specimen page
//!   uses: the numeric ones, and `amp`, `lt`, `gt`, `quot`, `apos`, `nbsp`, `colon`, `Tab` and
//!   `NewLine`. Any other named reference stays as it is written.

/// A start tag, an end tag or a run of text.
use crate::lines::Lines;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Start {
        /// Lower case.
        name: String,
        attrs: Attrs,
        /// The line, counted from 1, where the tag opens.
        line: usize,
        /// The column of its `<` in that line, counted from 1 in characters.
        column: usize,
        /// Where the tag is in the text, in bytes: from its `<` to the place after its `>`.
        at: Range<usize>,
    },
    End {
        name: String,
        line: usize,
        /// The same for an end tag. A start tag that ends in `/>` makes an end tag that is no
        /// text, at the place after the `>`.
        at: Range<usize>,
    },
    Text {
        text: String,
        line: usize,
    },
}

/// The attributes of a tag in the order they first appear. A name written twice keeps its first
/// place and its last value, and a name with no value has an empty one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Attrs {
    list: Vec<(String, String)>,
    /// Where each name is in the list, so that a tag with many attributes is read in one pass.
    place: HashMap<String, usize>,
}

impl Attrs {
    fn set(&mut self, name: String, value: String) {
        match self.place.get(&name).and_then(|at| self.list.get_mut(*at)) {
            Some(slot) => slot.1 = value,
            None => {
                self.place.insert(name.clone(), self.list.len());
                self.list.push((name, value));
            }
        }
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        let at = self.place.get(name)?;
        self.list.get(*at).map(|(_, value)| value.as_str())
    }

    pub fn has(&self, name: &str) -> bool {
        self.place.contains_key(name)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.list
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }
}

/// The tokens of a page, in order.
pub fn tokenize(html: &str) -> Vec<Token> {
    let mut reader = Reader {
        text: html,
        bytes: html.as_bytes(),
        lines: Lines::new(html),
        tokens: Vec::new(),
        raw: None,
    };
    reader.run();
    reader.tokens
}

/// An element whose content is text up to its end tag.
struct Raw {
    name: String,
    /// Whether the text has its entities read.
    entities: bool,
}

struct Reader<'a> {
    text: &'a str,
    bytes: &'a [u8],
    lines: Lines,
    tokens: Vec<Token>,
    raw: Option<Raw>,
}

/// What a start or an end tag was read as.
struct Tag {
    name: String,
    attrs: Attrs,
    /// The place after the `>`.
    end: usize,
    /// Whether a `/` stands right before the `>`, after the name or an attribute.
    self_closing: bool,
}

const RAW_TEXT: [&str; 6] = ["script", "style", "xmp", "iframe", "noembed", "noframes"];
const ESCAPABLE_RAW_TEXT: [&str; 2] = ["textarea", "title"];

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0c)
}

impl Reader<'_> {
    fn line_of(&self, at: usize) -> usize {
        self.lines.line(at)
    }

    fn run(&mut self) {
        let end = self.bytes.len();
        let mut at = 0;
        while at < end {
            let next = match &self.raw {
                None => match self.text[at..].find('<') {
                    Some(offset) => at + offset,
                    None if self.ends_in_reference(at) => return,
                    None => end,
                },
                Some(raw) => match self.closing_tag(at, &raw.name) {
                    Some(found) => found,
                    None => return,
                },
            };
            if at < next {
                self.text_between(at, next);
            }
            at = next;
            if at == end {
                return;
            }
            match self.markup(at) {
                Some(after) => at = after,
                None => return,
            }
        }
    }

    /// Whether the text that ends the page, with no tag after it, ends in what could be a
    /// reference cut short: a `&` in its last 34 characters with no space or `;` after it. The
    /// reading of such text waits for more, and a page has no more, so it is not read.
    fn ends_in_reference(&self, from: usize) -> bool {
        let window = self
            .text
            .char_indices()
            .rev()
            .nth(33)
            .map_or(0, |(at, _)| at)
            .max(from);
        let Some(offset) = self.text[window..].rfind('&') else {
            return false;
        };
        !self.text[window + offset..].contains([' ', '\t', '\n', '\r', '\x0c', ';'])
    }

    fn text_between(&mut self, from: usize, to: usize) {
        let text = &self.text[from..to];
        let text = match &self.raw {
            Some(raw) if !raw.entities => text.to_owned(),
            _ => unescape(text, false),
        };
        let line = self.line_of(from);
        self.tokens.push(Token::Text { text, line });
    }

    /// The place of the `</name` that ends a raw text, which a space, a `/` or a `>` follows.
    fn closing_tag(&self, from: usize, name: &str) -> Option<usize> {
        let mut at = from;
        while let Some(offset) = self.text[at..].find("</") {
            let start = at + offset;
            let after = start + 2 + name.len();
            let named = self
                .bytes
                .get(start + 2..after)
                .is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes()));
            let closed = self
                .bytes
                .get(after)
                .is_some_and(|byte| is_space(*byte) || matches!(byte, b'/' | b'>'));
            if named && closed {
                return Some(start);
            }
            at = start + 2;
        }
        None
    }

    /// Reads what starts with the `<` at `at` and returns the place after it, or `None` where the
    /// reading stops.
    fn markup(&mut self, at: usize) -> Option<usize> {
        let rest = &self.text[at..];
        if self.bytes.get(at + 1).is_some_and(u8::is_ascii_alphabetic) {
            self.start_tag(at)
        } else if rest.starts_with("</") {
            self.end_tag(at)
        } else if rest.starts_with("<!--") {
            self.comment(at)
        } else if rest.starts_with("<?") {
            self.after(at + 2, ">")
        } else if rest.starts_with("<!") {
            self.declaration(at)
        } else if at + 1 < self.bytes.len() {
            let line = self.line_of(at);
            self.tokens.push(Token::Text {
                text: "<".to_owned(),
                line,
            });
            Some(at + 1)
        } else {
            None
        }
    }

    /// The place after the first `end` that is at or after `from`.
    fn after(&self, from: usize, end: &str) -> Option<usize> {
        self.text
            .get(from..)?
            .find(end)
            .map(|offset| from + offset + end.len())
    }

    fn start_tag(&mut self, at: usize) -> Option<usize> {
        let tag = self.tag(at + 1)?;
        let line = self.line_of(at);
        let column = self.lines.column(self.text, at);
        let raw = RAW_TEXT
            .contains(&tag.name.as_str())
            .then_some(false)
            .or_else(|| {
                ESCAPABLE_RAW_TEXT
                    .contains(&tag.name.as_str())
                    .then_some(true)
            });
        let name = tag.name.clone();
        self.tokens.push(Token::Start {
            name: tag.name,
            attrs: tag.attrs,
            line,
            column,
            at: at..tag.end,
        });
        if tag.self_closing {
            self.tokens.push(Token::End {
                name,
                line,
                at: tag.end..tag.end,
            });
        } else if name == "plaintext" {
            if let Some(rest) = self.text.get(tag.end..).filter(|rest| !rest.is_empty()) {
                let line = self.line_of(tag.end);
                self.tokens.push(Token::Text {
                    text: rest.to_owned(),
                    line,
                });
            }
            return None;
        } else if let Some(entities) = raw {
            self.raw = Some(Raw { name, entities });
        }
        Some(tag.end)
    }

    fn end_tag(&mut self, at: usize) -> Option<usize> {
        let after = self.after(at + 2, ">")?;
        if !self.bytes.get(at + 2).is_some_and(u8::is_ascii_alphabetic) {
            return Some(after);
        }
        let tag = self.tag(at + 2)?;
        let line = self.line_of(at);
        self.tokens.push(Token::End {
            name: tag.name,
            line,
            at: at..tag.end,
        });
        self.raw = None;
        Some(tag.end)
    }

    /// A comment is closed by `-->` or `--!>`, but an empty one by the first `>` or `->`.
    fn comment(&self, at: usize) -> Option<usize> {
        let start = at + 4;
        let rest = &self.bytes[start..];
        if rest.starts_with(b">") {
            return Some(start + 1);
        }
        if rest.starts_with(b"->") {
            return Some(start + 2);
        }
        let mut from = start;
        while let Some(offset) = self.text.get(from..)?.find("--") {
            let dashes = from + offset;
            match &self.bytes[dashes + 2..] {
                [b'>', ..] => return Some(dashes + 3),
                [b'!', b'>', ..] => return Some(dashes + 4),
                _ => from = dashes + 1,
            }
        }
        None
    }

    fn declaration(&self, at: usize) -> Option<usize> {
        let rest = &self.text[at..];
        if rest.starts_with("<![CDATA[") {
            self.after(at + 9, "]]>")
        } else {
            self.after(at + 2, ">")
        }
    }

    /// The tag whose name starts at `at`: the name, then attributes, then the `>`. It is `None` when
    /// there is no `>` where the attributes end.
    fn tag(&self, at: usize) -> Option<Tag> {
        let bytes = self.bytes;
        let mut place = at + 1;
        while bytes
            .get(place)
            .is_some_and(|byte| !(is_space(*byte) || matches!(byte, b'/' | b'>')))
        {
            place += 1;
        }
        let name = self.text[at..place].to_ascii_lowercase();
        let mut attrs = Attrs::default();
        let mut trail = place;
        place = self.skip_separators(place);
        while place < bytes.len() && self.starts_attribute(place) {
            let name_at = place;
            place += 1;
            while bytes
                .get(place)
                .is_some_and(|byte| !(is_space(*byte) || matches!(byte, b'/' | b'=' | b'>')))
            {
                place += 1;
            }
            let attr = self.text[name_at..place].to_ascii_lowercase();
            let mut value_at = self.skip_spaces(place);
            let mut value = String::new();
            if bytes.get(value_at) == Some(&b'=') {
                value_at = self.skip_spaces(value_at + 1);
                if let Some((text, after)) = self.value(value_at) {
                    value = unescape(text, true);
                    place = after;
                }
            }
            attrs.set(attr, value);
            trail = place;
            place = self.skip_separators(place);
        }
        if bytes.get(place) != Some(&b'>') {
            return None;
        }
        Some(Tag {
            name,
            attrs,
            end: place + 1,
            self_closing: place > trail && bytes[place - 1] == b'/',
        })
    }

    /// An attribute starts at a character that is not a separator, and follows a quote, a space
    /// or a `/`.
    fn starts_attribute(&self, at: usize) -> bool {
        let byte = self.bytes[at];
        let before = self.bytes[at - 1];
        !(is_space(byte) || matches!(byte, b'/' | b'>'))
            && (is_space(before) || matches!(before, b'/' | b'\'' | b'"'))
    }

    /// The value that starts at `at`, without its quotes, and the place after it. A quoted value
    /// whose quote never closes is no value.
    fn value(&self, at: usize) -> Option<(&str, usize)> {
        match self.bytes.get(at) {
            Some(&quote @ (b'\'' | b'"')) => {
                let close = self.bytes[at + 1..]
                    .iter()
                    .position(|byte| *byte == quote)?;
                Some((&self.text[at + 1..at + 1 + close], at + 2 + close))
            }
            _ => {
                let mut end = at;
                while self
                    .bytes
                    .get(end)
                    .is_some_and(|byte| !(is_space(*byte) || *byte == b'>'))
                {
                    end += 1;
                }
                Some((&self.text[at..end], end))
            }
        }
    }

    fn skip_spaces(&self, mut at: usize) -> usize {
        while self.bytes.get(at).is_some_and(|byte| is_space(*byte)) {
            at += 1;
        }
        at
    }

    fn skip_separators(&self, mut at: usize) -> usize {
        while self
            .bytes
            .get(at)
            .is_some_and(|byte| is_space(*byte) || *byte == b'/')
        {
            at += 1;
        }
        at
    }
}

/// The references: `&name;`, `&name`, `&#number;` and `&#xhex;`, read for the ones this module
/// knows. In an attribute value a named reference followed by `=` is kept as written, because it
/// is the start of a query string and not a character.
pub fn unescape(text: &str, attribute: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        match reference(rest, attribute) {
            Some((replacement, length)) => {
                out.push_str(&replacement);
                rest = &rest[length..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// What the reference that starts `text` stands for and how long it is, or `None` when the `&`
/// starts no reference that is read.
fn reference(text: &str, attribute: bool) -> Option<(String, usize)> {
    let body = &text[1..];
    let (replacement, mut length) = if let Some(number) = body.strip_prefix('#') {
        let (digits, radix, prefix) = match number.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16, 2),
            None => (number, 10, 1),
        };
        let used = digits.chars().take_while(|c| c.is_digit(radix)).count();
        if used == 0 {
            return None;
        }
        let code = u32::from_str_radix(&digits[..used], radix).unwrap_or(u32::MAX);
        let character = char::from_u32(code)
            .filter(|c| *c != '\0')
            .unwrap_or('\u{fffd}');
        (character.to_string(), 1 + prefix + used)
    } else {
        let name_length = body
            .bytes()
            .take_while(|byte| byte.is_ascii_alphanumeric())
            .count();
        if name_length == 0 || !body.as_bytes()[0].is_ascii_alphabetic() {
            return None;
        }
        let name = &body[..name_length];
        let terminator = body.as_bytes().get(name_length).copied();
        if attribute && terminator == Some(b'=') {
            return None;
        }
        let (character, has_legacy_form) = NAMED
            .iter()
            .find(|(known, _, _)| *known == name)
            .map(|(_, character, legacy)| (*character, *legacy))?;
        if terminator != Some(b';') && !has_legacy_form {
            return None;
        }
        (character.to_string(), 1 + name_length)
    };
    if text.as_bytes().get(length) == Some(&b';') {
        length += 1;
    }
    Some((replacement, length))
}

/// The named references, each with whether it is also read without its `;`.
const NAMED: [(&str, char, bool); 13] = [
    ("amp", '&', true),
    ("AMP", '&', true),
    ("lt", '<', true),
    ("LT", '<', true),
    ("gt", '>', true),
    ("GT", '>', true),
    ("quot", '"', true),
    ("QUOT", '"', true),
    ("nbsp", '\u{a0}', true),
    ("apos", '\'', false),
    ("colon", ':', false),
    ("Tab", '\t', false),
    ("NewLine", '\n', false),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn starts(html: &str) -> Vec<(String, usize)> {
        tokenize(html)
            .into_iter()
            .filter_map(|token| match token {
                Token::Start { name, line, .. } => Some((name, line)),
                _ => None,
            })
            .collect()
    }

    fn only_start(html: &str) -> Attrs {
        match tokenize(html).into_iter().next() {
            Some(Token::Start { attrs, .. }) => attrs,
            other => panic!("not a start tag: {other:?}"),
        }
    }

    fn texts(html: &str) -> Vec<String> {
        tokenize(html)
            .into_iter()
            .filter_map(|token| match token {
                Token::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_tag_has_the_line_where_it_opens_and_a_name_in_lower_case() {
        let found = starts("<HTML>\n<body\n  class=a>\n\n<P>x</P></body>");
        assert_eq!(
            found,
            [("html".into(), 1), ("body".into(), 2), ("p".into(), 5)]
        );
    }

    #[test]
    fn a_start_tag_has_the_column_of_its_angle_bracket_in_characters() {
        let columns: Vec<usize> = tokenize("<ul>\n  <li>é<b>x</b>\n<li>")
            .into_iter()
            .filter_map(|token| match token {
                Token::Start { column, .. } => Some(column),
                _ => None,
            })
            .collect();
        assert_eq!(columns, [1, 3, 8, 1]);
    }

    #[test]
    fn attributes_are_read_with_double_quotes_single_quotes_none_and_no_value() {
        let attrs = only_start("<a href=\"a b\" title='c \"d\"' data-x=e/f hidden DATA-Y = g>");
        assert_eq!(attrs.get("href"), Some("a b"));
        assert_eq!(attrs.get("title"), Some("c \"d\""));
        assert_eq!(attrs.get("data-x"), Some("e/f"));
        assert_eq!(attrs.get("hidden"), Some(""));
        assert_eq!(attrs.get("data-y"), Some("g"));
        assert_eq!(attrs.get("nope"), None);
    }

    #[test]
    fn a_quoted_value_may_hold_a_greater_than_sign_and_a_line_break() {
        let attrs = only_start("<a title=\"a > b\nc\" href=x>");
        assert_eq!(attrs.get("title"), Some("a > b\nc"));
        assert_eq!(attrs.get("href"), Some("x"));
    }

    #[test]
    fn a_name_written_twice_keeps_its_first_place_and_its_last_value() {
        let attrs = only_start("<a b=1 c=2 b=3>");
        assert_eq!(attrs.iter().collect::<Vec<_>>(), [("b", "3"), ("c", "2")]);
    }

    #[test]
    fn a_value_is_read_for_entities_and_a_query_string_is_not_one() {
        let attrs = only_start(
            "<a href=\"x?a=1&amp;b=2&copy=3&#106;&#x6A;\" title=\"&lt;&quot;&nbsp;&amp\">",
        );
        assert_eq!(attrs.get("href"), Some("x?a=1&b=2&copy=3jj"));
        assert_eq!(attrs.get("title"), Some("<\"\u{a0}&"));
        let hidden = only_start("<a href=\"java&#115;cript&colon;x\" b=\"&amp=1\">");
        assert_eq!(hidden.get("href"), Some("javascript:x"));
        assert_eq!(hidden.get("b"), Some("&amp=1"));
    }

    #[test]
    fn a_tab_a_carriage_return_and_a_form_feed_separate_as_a_space_does() {
        let attrs = only_start("<a\tb=1\rc=2\x0cd=3\n>");
        assert_eq!(
            attrs.iter().collect::<Vec<_>>(),
            [("b", "1"), ("c", "2"), ("d", "3")]
        );
        assert_eq!(
            starts("<a\tb>\r<c\x0cd>"),
            [("a".into(), 1), ("c".into(), 1)]
        );
    }

    #[test]
    fn an_attribute_may_follow_a_closing_quote_with_no_space() {
        let attrs = only_start("<a b='1'c=\"2\"d=3>");
        assert_eq!(
            attrs.iter().collect::<Vec<_>>(),
            [("b", "1"), ("c", "2"), ("d", "3")]
        );
    }

    #[test]
    fn an_end_tag_has_the_line_where_it_opens() {
        let ends: Vec<(String, usize)> = tokenize("<a>\n</a\n>\n<br/></b>")
            .into_iter()
            .filter_map(|token| match token {
                Token::End { name, line, .. } => Some((name, line)),
                _ => None,
            })
            .collect();
        assert_eq!(
            ends,
            [
                ("a".to_owned(), 2),
                ("br".to_owned(), 4),
                ("b".to_owned(), 4)
            ]
        );
    }

    #[test]
    fn the_named_references_are_read_as_each_allows_and_the_numeric_ones_as_a_character() {
        let attrs = only_start(
            r#"<a a="&gt;&apos;&NewLine;&Tab;&lt;&quot;&amp;&nbsp;" b="&apos &colon &gt" c="&#0;&#x41;&#65;&#xD800;&#x110000;&#99999999999;" d="&AMP;&LT;&GT;&QUOT;">"#,
        );
        assert_eq!(attrs.get("a"), Some(">'\n\t<\"&\u{a0}"));
        assert_eq!(attrs.get("b"), Some("&apos &colon >"));
        assert_eq!(attrs.get("c"), Some("\u{fffd}AA\u{fffd}\u{fffd}\u{fffd}"));
        assert_eq!(attrs.get("d"), Some("&<>\""));
    }

    #[test]
    fn the_content_of_noembed_noframes_and_xmp_is_text() {
        for element in ["noembed", "noframes", "xmp"] {
            let html = format!("<{element}><a href=x></{element}><b>");
            assert_eq!(
                starts(&html),
                [(element.to_owned(), 1), ("b".to_owned(), 1)]
            );
        }
    }

    #[test]
    fn a_cdata_section_ends_at_its_own_end_and_not_at_the_first_greater_than_sign() {
        assert_eq!(starts("<![CDATA[ a > <b> ]]><c>"), [("c".into(), 1)]);
    }

    #[test]
    fn an_end_tag_and_a_self_closing_tag_are_both_read() {
        let tokens = tokenize("<br/><img src=a /><b></b ><i x=\"y\"/>");
        let shape: Vec<String> = tokens
            .iter()
            .map(|token| match token {
                Token::Start { name, .. } => format!("<{name}"),
                Token::End { name, .. } => format!("/{name}"),
                Token::Text { text, .. } => text.clone(),
            })
            .collect();
        assert_eq!(
            shape,
            ["<br", "/br", "<img", "/img", "<b", "/b", "<i", "/i"]
        );
    }

    #[test]
    fn a_slash_in_a_bare_value_is_part_of_it() {
        let tokens = tokenize("<a href=x/>");
        assert!(
            matches!(&tokens[..], [Token::Start { attrs, .. }] if attrs.get("href") == Some("x/"))
        );
    }

    #[test]
    fn the_content_of_a_script_and_a_style_is_text_and_not_markup() {
        let html = "<script>if (a < b) { \"<p class='x'>\" }\n</script><style>a > b { x: \"</p>\" }</style><i>";
        let tokens = tokenize(html);
        assert_eq!(
            starts(html),
            [("script".into(), 1), ("style".into(), 2), ("i".into(), 2)]
        );
        assert!(tokens.contains(&Token::Text {
            text: "if (a < b) { \"<p class='x'>\" }\n".into(),
            line: 1
        }));
        assert!(tokens.contains(&Token::Text {
            text: "a > b { x: \"</p>\" }".into(),
            line: 2
        }));
    }

    #[test]
    fn a_script_ends_at_its_own_end_tag_in_any_case_and_not_at_a_longer_name() {
        let html = "<SCRIPT>a</scripty>b</SCRIPT >c<i>";
        assert_eq!(texts(html), ["a</scripty>b", "c"]);
    }

    #[test]
    fn the_content_of_an_iframe_a_title_and_a_textarea_is_text() {
        let html =
            "<iframe src=a><p>x</iframe><title>a <b> &amp; c</title><textarea><i></textarea><u>";
        assert_eq!(
            starts(html),
            [
                ("iframe".into(), 1),
                ("title".into(), 1),
                ("textarea".into(), 1),
                ("u".into(), 1)
            ]
        );
        assert_eq!(texts(html), ["<p>x", "a <b> & c", "<i>"]);
    }

    #[test]
    fn a_raw_text_is_not_read_for_entities_and_other_text_is() {
        assert_eq!(
            texts("<style>a:before { content: \"&amp;\" }</style><p>&amp;&#38;&unknown;</p>"),
            ["a:before { content: \"&amp;\" }", "&&&unknown;"]
        );
    }

    #[test]
    fn comments_declarations_and_instructions_hold_no_tags() {
        let html = "<!doctype html><?php <b> ?><!-- <a> --><!--> <b><!---> <c><!-- x --!> <d><![CDATA[ <e> ]]><!x <f> ><g>";
        assert_eq!(
            starts(html),
            [
                ("b".into(), 1),
                ("c".into(), 1),
                ("d".into(), 1),
                ("g".into(), 1)
            ]
        );
    }

    #[test]
    fn a_plaintext_element_is_text_to_the_end_of_the_page() {
        let html = "<a><plaintext>x <b>\ny</plaintext><c>";
        assert_eq!(starts(html), [("a".into(), 1), ("plaintext".into(), 1)]);
        assert_eq!(texts(html), ["x <b>\ny</plaintext><c>"]);
    }

    #[test]
    fn text_that_ends_the_page_in_a_cut_reference_is_not_read() {
        assert_eq!(texts("<p>a &amp; b"), ["a & b"]);
        assert!(texts("<p>a &amp").is_empty());
        assert!(texts("<p>a &b c&d").is_empty());
        assert_eq!(texts("<p>x &y z;"), ["x &y z;"]);
        assert_eq!(texts("<p>x &y;"), ["x &y;"]);
        let far = format!("<p>a &bcd{}", "x".repeat(40));
        assert_eq!(texts(&far), [far.trim_start_matches("<p>")]);
        assert!(texts(&format!("<p>a &bcd{}", "x".repeat(20))).is_empty());
    }

    #[test]
    fn a_less_than_sign_that_starts_no_tag_is_text() {
        assert_eq!(texts("a < b <3 <"), ["a ", "<", " b ", "<", "3 "]);
        assert_eq!(texts("a </> b"), ["a ", " b"]);
    }

    #[test]
    fn a_broken_end_of_the_page_ends_the_reading_where_it_breaks() {
        assert_eq!(starts("<a><b href=\"x>\n<c>"), [("a".into(), 1)]);
        assert_eq!(starts("<a><b\n"), [("a".into(), 1)]);
        assert_eq!(starts("<a><!-- <b>"), [("a".into(), 1)]);
        assert_eq!(starts("<a></b <c"), [("a".into(), 1)]);
        assert_eq!(
            starts("<a><script>x</script"),
            [("a".into(), 1), ("script".into(), 1)]
        );
        assert_eq!(
            starts("<a><script>x <b>"),
            [("a".into(), 1), ("script".into(), 1)]
        );
    }

    #[test]
    fn lines_are_counted_through_text_comments_and_raw_text() {
        let html = "<a>\n<!--\n\n-->\n<script>\n\n</script>\n<b\n>";
        assert_eq!(
            starts(html),
            [("a".into(), 1), ("script".into(), 5), ("b".into(), 8)]
        );
    }

    #[test]
    fn markup_that_is_cut_anywhere_ends_without_a_panic() {
        let page =
            "<!doctype html><a href=\"x\" b='y' c=d e><!-- c --><style>p{}</style>é<b/></a>&#x41;";
        for end in 0..=page.len() {
            if page.is_char_boundary(end) {
                tokenize(&page[..end]);
            }
        }
        for broken in [
            "<",
            "</",
            "<!",
            "<!-",
            "<![CDATA[",
            "<a =>",
            "= = =",
            "<a b='",
            "<<<<>>>>",
        ] {
            tokenize(broken);
        }
    }
}
