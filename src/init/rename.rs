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

use super::prefix::Prefix;
use crate::generate::display_name;
use crate::names::ProductName;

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
}

/// The new names, as the rules that turn the example's text into the product's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renaming {
    rules: [Rule; 3],
}

impl Renaming {
    pub fn new(product: &ProductName, prefix: &Prefix) -> Renaming {
        Renaming {
            rules: [
                Rule {
                    from: EXAMPLE_PREFIX.to_owned(),
                    to: prefix.to_string(),
                    ends_alone: false,
                },
                Rule {
                    from: display_name(EXAMPLE_PRODUCT),
                    to: display_name(product.as_str()),
                    ends_alone: true,
                },
                Rule {
                    from: EXAMPLE_PRODUCT.to_owned(),
                    to: product.to_string(),
                    ends_alone: true,
                },
            ],
        }
    }

    /// `text` with each name of the example that stands alone in it written as the new name. It
    /// serves the text of a file and the path of one alike.
    pub fn apply(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut before: Option<char> = None;
        let mut rest = text;
        while let Some(next) = rest.chars().next() {
            let starts_alone = before.is_none_or(|c| !in_a_name(c));
            let found = starts_alone
                .then(|| self.rules.iter().find(|rule| rule.matches(rest)))
                .flatten();
            if let Some(rule) = found {
                out.push_str(&rule.to);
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
    fn the_names_of_the_example_are_what_the_example_says() {
        assert_eq!(EXAMPLE_PRODUCT, "almanac");
        assert_eq!(EXAMPLE_PREFIX, "al-");
        assert_eq!(display_name(EXAMPLE_PRODUCT), "Almanac");
    }
}
