//! The names that `unbuilt init` changes in the example: the product, its display name and the
//! class prefix.
//!
//! The example calls its product `almanac`, shows it as `Almanac`, and starts every class with
//! `al-`. A new product has other names, and the example's text and paths are read once, left to
//! right, and each name that stands alone is written in its new form. A name stands alone when no
//! letter, digit, `_` or `-` comes before it, and, for the two words, none comes after it. So
//! `al-button` and `.al-is-hover` are classes of the product, and `initial-scale`, `--al-x`,
//! `signal-` and `Almanacs` are not. What a replacement wrote is never read again, so a prefix that
//! holds another name is safe.
//!
//! The display name is the title of the product when it has one, and a title may hold `&`, `<`
//! or a quote. The file that it goes into says how it is written: a page as HTML text, and the
//! token source as a JSON string. A path and any other file take it as it is.

use super::prefix::Prefix;
use crate::generate::{display_name, esc, shown_name};
use crate::names::ProductName;
use crate::title::Title;
use std::borrow::Cow;

/// The product of the example, by the name of its folder.
pub const EXAMPLE_PRODUCT: &str = "almanac";
/// What the classes of the example start with.
pub const EXAMPLE_PREFIX: &str = "al-";

/// One name to find and the text to write in its place.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Rule {
    from: String,
    to: String,
    /// Whether the name must also end where a word ends. A prefix does not, because a class name
    /// follows it.
    ends_alone: bool,
    /// Whether `to` is the name that the pages show, which may hold markup or a quote, so that
    /// the kind of file it goes into says how it is written.
    shown: bool,
}

/// What a file is written in, which says how a name that holds markup or a quote goes into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Markup {
    Html,
    Json,
    /// A path, or a file that the example has no display name in.
    Plain,
}

impl Markup {
    /// The kind of the file at `path`, by its extension.
    fn of(path: &str) -> Markup {
        match path.rsplit_once('.').map(|(_, extension)| extension) {
            Some("html") => Markup::Html,
            Some("json") => Markup::Json,
            _ => Markup::Plain,
        }
    }

    fn write(self, name: &str) -> Cow<'_, str> {
        match self {
            Markup::Html => Cow::Owned(esc(name)),
            Markup::Json => Cow::Owned(string_body(name)),
            Markup::Plain => Cow::Borrowed(name),
        }
    }
}

/// `text` as it goes between the double quotes of a JSON string and of a TOML basic string, which
/// spell their escapes the same way: a quote and a backslash get a backslash, and a control
/// character is written as `\uXXXX`.
pub fn string_body(text: &str) -> String {
    let mut body = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => body.push_str("\\\""),
            '\\' => body.push_str("\\\\"),
            c if c.is_control() => body.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => body.push(c),
        }
    }
    body
}

/// The new names, as the rules that turn the example's text into the product's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renaming {
    rules: [Rule; 3],
}

impl Renaming {
    /// The names of a product that has the title `title`, or none. Where the example says
    /// `Almanac` the pages say the title, or with none the product's name with a capital.
    pub fn new(product: &ProductName, prefix: &Prefix, title: Option<&Title>) -> Renaming {
        Renaming {
            rules: [
                Rule {
                    from: EXAMPLE_PREFIX.to_owned(),
                    to: prefix.to_string(),
                    ends_alone: false,
                    shown: false,
                },
                Rule {
                    from: display_name(EXAMPLE_PRODUCT),
                    to: shown_name(product.as_str(), title),
                    ends_alone: true,
                    shown: true,
                },
                Rule {
                    from: EXAMPLE_PRODUCT.to_owned(),
                    to: product.to_string(),
                    ends_alone: true,
                    shown: false,
                },
            ],
        }
    }

    /// `text` with each name of the example that stands alone in it written as the new name, as it
    /// is, with no escape. It serves the path of a file.
    pub fn apply(&self, text: &str) -> String {
        self.write(text, Markup::Plain)
    }

    /// The text of the file at `path`, with each name of the example that stands alone in it
    /// written as the new name, as the kind of that file spells it.
    pub fn apply_to_file(&self, path: &str, text: &str) -> String {
        self.write(text, Markup::of(path))
    }

    fn write(&self, text: &str, markup: Markup) -> String {
        let mut out = String::with_capacity(text.len());
        let mut before: Option<char> = None;
        let mut rest = text;
        while let Some(next) = rest.chars().next() {
            let starts_alone = before.is_none_or(|c| !in_a_name(c));
            let found = starts_alone
                .then(|| self.rules.iter().find(|rule| rule.matches(rest)))
                .flatten();
            if let Some(rule) = found {
                out.push_str(&rule.written(markup));
                before = rule.from.chars().next_back();
                rest = &rest[rule.from.len()..];
            } else {
                out.push(next);
                before = Some(next);
                rest = &rest[next.len_utf8()..];
            }
        }
        out
    }
}

impl Rule {
    /// What this rule writes in a file of the kind `markup`.
    fn written(&self, markup: Markup) -> Cow<'_, str> {
        if self.shown {
            markup.write(&self.to)
        } else {
            Cow::Borrowed(&self.to)
        }
    }

    /// Whether `rest`, which starts at a place where a name may start, starts with this one.
    fn matches(&self, rest: &str) -> bool {
        rest.strip_prefix(self.from.as_str()).is_some_and(|after| {
            !self.ends_alone || after.chars().next().is_none_or(|c| !in_a_name(c))
        })
    }
}

/// A character that a class or a word goes on with: a letter, a digit, `_` or `-`.
fn in_a_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn renaming(product: &str, prefix: &str) -> Renaming {
        Renaming::new(
            &ProductName::parse(product).unwrap(),
            &Prefix::parse(prefix).unwrap(),
            None,
        )
    }

    fn titled(title: &str) -> Renaming {
        Renaming::new(
            &ProductName::parse("acme-web").unwrap(),
            &Prefix::parse("aw-").unwrap(),
            Some(&Title::parse(title).unwrap()),
        )
    }

    fn acme(text: &str) -> String {
        renaming("acme", "ac-").apply(text)
    }

    #[test]
    fn a_class_of_the_example_starts_with_the_new_prefix() {
        assert_eq!(
            acme(r#"<button class="al-button al-button--quiet text-label-m">"#),
            r#"<button class="ac-button ac-button--quiet text-label-m">"#
        );
        assert_eq!(
            acme(".al-app :where(a), .al-is-hover.al-is-focus { color: red }"),
            ".ac-app :where(a), .ac-is-hover.ac-is-focus { color: red }"
        );
        assert_eq!(
            acme("container: al-app / inline-size;"),
            "container: ac-app / inline-size;"
        );
        assert_eq!(acme("<code>al-is-hover</code>"), "<code>ac-is-hover</code>");
        assert_eq!(acme(r#"[class^="al-"]"#), r#"[class^="ac-"]"#);
    }

    #[test]
    fn a_prefix_at_the_start_of_the_text_or_of_a_line_is_one() {
        assert_eq!(acme("al-a"), "ac-a");
        assert_eq!(acme("x\nal-a\r\nal-b\n\tal-c"), "x\nac-a\r\nac-b\n\tac-c");
        assert_eq!(acme("al-"), "ac-");
    }

    #[test]
    fn a_name_that_only_ends_in_al_is_not_a_prefix() {
        for text in [
            "initial-scale=1",
            "horizontal-rule",
            "signal-strength",
            "total-a",
            "--al-x: 1;",
            "--al-",
            "foo-al-bar",
            "x_al-y",
            "naïval-x",
            "éal-x",
            "9al-x",
            "al_x",
            "Al-x",
            "AL-x",
            "a l-x",
        ] {
            assert_eq!(acme(text), text, "{text}");
        }
    }

    #[test]
    fn a_prefix_that_follows_a_prefix_is_part_of_its_name() {
        assert_eq!(acme("al-al-x"), "ac-al-x");
        assert_eq!(acme("al-al-al-"), "ac-al-al-");
    }

    #[test]
    fn the_display_name_and_the_name_are_written_where_they_stand_alone() {
        let renaming = renaming("acme-web2", "aw-");
        for (from, to) in [
            ("Almanac", "Acme-web2"),
            ("Almanac design", "Acme-web2 design"),
            (
                "<title>Notes | Almanac</title>",
                "<title>Notes | Acme-web2</title>",
            ),
            ("Almanac's notes.", "Acme-web2's notes."),
            ("(Almanac)", "(Acme-web2)"),
            ("almanac", "acme-web2"),
            ("almanac.tokens.json", "acme-web2.tokens.json"),
            ("almanac/screens/x.html", "acme-web2/screens/x.html"),
            ("../almanac/", "../acme-web2/"),
        ] {
            assert_eq!(renaming.apply(from), to, "{from}");
        }
    }

    #[test]
    fn a_name_that_is_part_of_a_longer_word_stays() {
        for text in [
            "Almanacs",
            "almanacs",
            "Almanac-style",
            "style-almanac",
            "xAlmanac",
            "almanac_x",
            "almanac2",
            "ALMANAC",
            "alma nac",
        ] {
            assert_eq!(acme(text), text, "{text}");
        }
    }

    #[test]
    fn the_new_names_are_not_read_again() {
        let r = renaming("al", "almanac-");
        assert_eq!(r.apply("al-x Almanac almanac"), "almanac-x Al al");
        let r = renaming("almanac", "al-");
        assert_eq!(r.apply("al-x Almanac almanac"), "al-x Almanac almanac");
    }

    #[test]
    fn the_names_of_the_example_come_back_as_they_were() {
        let text = "<a class=\"al-x\" href=\"almanac/a.html\">Almanac</a> initial-scale";
        assert_eq!(renaming("almanac", "al-").apply(text), text);
    }

    #[test]
    fn a_text_with_no_name_in_it_is_the_same_text() {
        for text in ["", "plain", "é\n\u{1f600}", "<p>al</p>", "a-l"] {
            assert_eq!(acme(text), text);
        }
    }

    #[test]
    fn a_title_is_written_where_the_example_says_almanac_and_the_name_is_still_the_folder() {
        let renaming = titled("ACME Web");
        for (from, to) in [
            ("Almanac", "ACME Web"),
            ("Almanac design", "ACME Web design"),
            (
                "<title>Notes | Almanac</title>",
                "<title>Notes | ACME Web</title>",
            ),
            ("Almanac's notes.", "ACME Web's notes."),
            (
                "almanac/almanac.tokens.json",
                "acme-web/acme-web.tokens.json",
            ),
            ("al-button", "aw-button"),
        ] {
            assert_eq!(renaming.apply(from), to, "{from}");
        }
    }

    #[test]
    fn a_title_that_holds_a_name_of_the_example_is_not_read_again() {
        let r = titled("Almanac al-x almanac");
        assert_eq!(r.apply("Almanac al-x"), "Almanac al-x almanac aw-x");
    }

    #[test]
    fn a_title_is_written_as_the_kind_of_the_file_says() {
        let r = titled("A & B <i> \"q\" \\ 'x'");
        let from = "<h1>Almanac</h1> \"Almanac\"";
        assert_eq!(
            r.apply_to_file("index.html", from),
            "<h1>A &amp; B &lt;i&gt; &quot;q&quot; \\ &#x27;x&#x27;</h1> \"A &amp; B &lt;i&gt; &quot;q&quot; \\ &#x27;x&#x27;\""
        );
        assert_eq!(
            r.apply_to_file("acme-web.tokens.json", from),
            "<h1>A & B <i> \\\"q\\\" \\\\ 'x'</h1> \"A & B <i> \\\"q\\\" \\\\ 'x'\""
        );
        assert_eq!(
            r.apply_to_file("components/button.css", from),
            "<h1>A & B <i> \"q\" \\ 'x'</h1> \"A & B <i> \"q\" \\ 'x'\""
        );
        assert_eq!(r.apply(from), r.apply_to_file("x.css", from));
    }

    #[test]
    fn a_name_that_is_not_the_display_name_is_written_as_it_is_in_every_kind_of_file() {
        let r = titled("A & B");
        for path in ["a.html", "a.json", "a.css", "a"] {
            assert_eq!(
                r.apply_to_file(path, "almanac al-x \"al-\""),
                "acme-web aw-x \"aw-\"",
                "{path}"
            );
        }
    }

    #[test]
    fn a_file_is_of_the_kind_its_extension_says() {
        for (path, markup) in [
            ("index.html", Markup::Html),
            ("boards/day.html", Markup::Html),
            ("almanac.tokens.json", Markup::Json),
            ("components/button.css", Markup::Plain),
            ("html", Markup::Plain),
            ("a.html.css", Markup::Plain),
            ("", Markup::Plain),
        ] {
            assert_eq!(Markup::of(path), markup, "{path}");
        }
    }

    #[test]
    fn the_example_says_the_display_name_only_in_pages_and_in_the_token_source() {
        let mut found = 0;
        for file in super::super::example::FILES {
            if file.text.contains(&display_name(EXAMPLE_PRODUCT)) {
                found += 1;
                assert_ne!(Markup::of(file.path), Markup::Plain, "{}", file.path);
            }
        }
        assert!(found >= 10, "{found} files say it");
    }

    #[test]
    fn a_string_body_reads_back_as_the_text_in_json_and_in_toml() {
        for text in [
            "plain",
            "a \"quote\" and a \\ backslash",
            "\\\\ \\\" \\u0041",
            "tab\there\nline\r\u{8}\u{c}\u{0}\u{1f}\u{7f}",
            "é ☕ \u{1F600} 日本語",
            "' # = [ ] { } ,",
            "",
        ] {
            let body = string_body(text);
            let json: String = serde_json::from_str(&format!("\"{body}\"")).unwrap();
            assert_eq!(json, text, "json {body}");
            let toml: toml::Table = toml::from_str(&format!("k = \"{body}\"")).unwrap();
            assert_eq!(toml["k"].as_str(), Some(text), "toml {body}");
        }
    }

    #[test]
    fn a_string_body_spells_a_quote_a_backslash_and_a_control_character() {
        assert_eq!(string_body("a\"b\\c"), "a\\\"b\\\\c");
        assert_eq!(string_body("\n\u{0}\u{7f}"), "\\u000A\\u0000\\u007F");
        assert_eq!(string_body("é ☕ ' &"), "é ☕ ' &");
    }

    #[test]
    fn the_names_of_the_example_are_what_the_example_says() {
        assert_eq!(EXAMPLE_PRODUCT, "almanac");
        assert_eq!(EXAMPLE_PREFIX, "al-");
        assert_eq!(display_name(EXAMPLE_PRODUCT), "Almanac");
    }
}
