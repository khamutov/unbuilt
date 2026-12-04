//! The selectors that `board.js` writes as a pin's `target`: tags, `#id`, `.class`, `*`, and the
//! child combinator `>` and the descendant combinator, as in `button.al-button > svg > path`. A
//! name may hold the escapes that CSS writes, such as `.md\:flex`. Anything else, such as an
//! attribute or a pseudo-class, is a selector that this tool does not read.

use super::tree::Tree;

#[derive(Debug, PartialEq, Eq)]
pub struct Selector {
    /// From the leftmost compound to the rightmost, which names the element.
    steps: Vec<Step>,
}

#[derive(Debug, PartialEq, Eq)]
struct Step {
    /// How this compound relates to the one before it. The first has none, and it is never read.
    after: Combinator,
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Combinator {
    Child,
    Descendant,
}

impl Selector {
    /// The selector, or the reason this tool does not read it.
    pub fn parse(text: &str) -> Result<Selector, String> {
        let mut at = Cursor {
            chars: text.chars().collect(),
            place: 0,
        };
        at.skip_space();
        let mut steps = Vec::new();
        let mut after = Combinator::Descendant;
        loop {
            steps.push(at.compound(after)?);
            let spaced = at.skip_space();
            match at.peek() {
                None => return Ok(Selector { steps }),
                Some('>') => {
                    at.place += 1;
                    at.skip_space();
                    after = Combinator::Child;
                }
                Some(_) if spaced => after = Combinator::Descendant,
                Some(other) => return Err(unread(other)),
            }
        }
    }

    /// Whether the element matches, by the ids of `tree`.
    pub fn matches(&self, tree: &Tree, id: usize) -> bool {
        self.fits(tree, id, self.steps.len() - 1)
    }

    fn fits(&self, tree: &Tree, id: usize, step: usize) -> bool {
        let element = tree.element(id);
        let wanted = &self.steps[step];
        let named = wanted
            .tag
            .as_ref()
            .is_none_or(|tag| element.name.eq_ignore_ascii_case(tag))
            && wanted
                .id
                .as_ref()
                .is_none_or(|id| element.attrs.get("id") == Some(id.as_str()))
            && wanted.classes.iter().all(|class| {
                element
                    .attrs
                    .get("class")
                    .is_some_and(|have| have.split_ascii_whitespace().any(|c| c == class))
            });
        if !named {
            return false;
        }
        if step == 0 {
            return true;
        }
        match wanted.after {
            Combinator::Child => element
                .parent
                .is_some_and(|parent| self.fits(tree, parent, step - 1)),
            Combinator::Descendant => {
                std::iter::successors(element.parent, |up| tree.element(*up).parent)
                    .any(|up| self.fits(tree, up, step - 1))
            }
        }
    }
}

fn unread(found: char) -> String {
    format!(
        "`{found}` is not in what this tool reads of a selector: tags, `#id`, `.class`, `*`, `>` and spaces"
    )
}

struct Cursor {
    chars: Vec<char>,
    place: usize,
}

impl Cursor {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.place).copied()
    }

    /// Skips white space and says whether any was there.
    fn skip_space(&mut self) -> bool {
        let from = self.place;
        while self.peek().is_some_and(char::is_whitespace) {
            self.place += 1;
        }
        self.place > from
    }

    fn compound(&mut self, after: Combinator) -> Result<Step, String> {
        let mut step = Step {
            after,
            tag: None,
            id: None,
            classes: Vec::new(),
        };
        let mut any = false;
        match self.peek() {
            Some('*') => {
                self.place += 1;
                any = true;
            }
            Some(c) if is_name(c) || c == '\\' => {
                step.tag = Some(self.name()?.to_ascii_lowercase());
                any = true;
            }
            _ => {}
        }
        loop {
            match self.peek() {
                Some('#') => {
                    self.place += 1;
                    step.id = Some(self.name()?);
                }
                Some('.') => {
                    self.place += 1;
                    step.classes.push(self.name()?);
                }
                _ => break,
            }
            any = true;
        }
        if any {
            Ok(step)
        } else {
            Err(self.peek().map_or_else(
                || "a selector must name an element after its last `>`".to_owned(),
                unread,
            ))
        }
    }

    /// A name, with the escapes of CSS: a backslash and a character, or a backslash and one to six
    /// hex digits, which one white space may end.
    fn name(&mut self) -> Result<String, String> {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c == '\\' {
                self.place += 1;
                name.push(self.escaped()?);
            } else if is_name(c) {
                name.push(c);
                self.place += 1;
            } else {
                break;
            }
        }
        if name.is_empty() {
            Err(self.peek().map_or_else(
                || "a name is missing at the end of the selector".to_owned(),
                unread,
            ))
        } else {
            Ok(name)
        }
    }

    fn escaped(&mut self) -> Result<char, String> {
        let Some(first) = self.peek() else {
            return Err("the selector ends in a backslash".to_owned());
        };
        if !first.is_ascii_hexdigit() {
            self.place += 1;
            return Ok(first);
        }
        let mut code = 0u32;
        let mut digits = 0;
        while digits < 6
            && let Some(digit) = self.peek().and_then(|c| c.to_digit(16))
        {
            code = code * 16 + digit;
            digits += 1;
            self.place += 1;
        }
        if self.peek().is_some_and(char::is_whitespace) {
            self.place += 1;
        }
        Ok(char::from_u32(code)
            .filter(|c| *c != '\0')
            .unwrap_or('\u{fffd}'))
    }
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line of each element of `html` that `selector` matches, in document order.
    fn lines(html: &str, selector: &str) -> Vec<usize> {
        let tree = Tree::build(html);
        let selector = Selector::parse(selector).unwrap();
        tree.ids()
            .filter(|id| tree.element(*id).in_document && selector.matches(&tree, *id))
            .map(|id| tree.element(id).line)
            .collect()
    }

    const PAGE: &str = "<body class=\"app dark\">\n\
        <ul id=days>\n\
        <li class=\"day late\"><a class=\"act big\" href=#>Edit</a></li>\n\
        <li class=day><a class=act href=#>Write</a><span><a class=act>Hi</a></span></li>\n\
        </ul>\n\
        <button class=btn><svg><path d=a /></svg></button>\n";

    #[test]
    fn a_tag_with_classes_matches_each_element_that_has_them_in_document_order() {
        assert_eq!(lines(PAGE, "a.act"), [3, 4, 4]);
        assert_eq!(lines(PAGE, "a.act.big"), [3]);
        assert_eq!(lines(PAGE, ".act"), [3, 4, 4]);
        assert_eq!(lines(PAGE, "li.day.late"), [3]);
        assert_eq!(
            lines(PAGE, "A.act.big"),
            [3],
            "a tag is matched in any case"
        );
    }

    #[test]
    fn an_id_a_star_and_a_path_of_children_and_descendants_are_read() {
        assert_eq!(lines(PAGE, "ul#days"), [2]);
        assert_eq!(lines(PAGE, "#days > li"), [3, 4]);
        assert!(
            lines(PAGE, "#days > a").is_empty(),
            "an a is not a child of the ul"
        );
        assert_eq!(
            lines(PAGE, "#days a.act"),
            [3, 4, 4],
            "a descendant at any depth"
        );
        assert_eq!(lines(PAGE, "li > a.act"), [3, 4]);
        assert_eq!(lines(PAGE, "li   >   span > a"), [4]);
        assert_eq!(lines(PAGE, "button.btn > svg > path"), [6]);
        assert_eq!(lines(PAGE, "body > *").len(), 2);
        assert_eq!(lines(PAGE, "html > body.app.dark"), [1]);
    }

    #[test]
    fn a_name_may_hold_the_escapes_that_css_writes() {
        let html = "<body>\n<p class=\"md:flex w-1/2 2xl\">a</p>\n<p id=\"a.b\">b</p>";
        assert_eq!(lines(html, r"p.md\:flex"), [2]);
        assert_eq!(lines(html, r"p.w-1\/2"), [2]);
        assert_eq!(
            lines(html, r".\32 xl"),
            [2],
            "a hex escape, ended by a space"
        );
        assert_eq!(lines(html, r".\000032xl"), [2]);
        assert_eq!(lines(html, r"p#a\.b"), [3]);
    }

    #[test]
    fn a_selector_that_is_not_in_the_small_grammar_is_refused_with_the_reason() {
        for (text, mentions) in [
            ("a[href]", "`[`"),
            ("a:hover", "`:`"),
            ("a + b", "`+`"),
            ("a ~ b", "`~`"),
            ("a,b", "`,`"),
            ("", "after its last"),
            ("   ", "after its last"),
            ("a >", "after its last"),
            ("> a", "`>`"),
            ("a.", "end of the selector"),
            ("a#", "end of the selector"),
            ("a.\\", "backslash"),
            ("a..b", "`.`"),
        ] {
            let Err(reason) = Selector::parse(text) else {
                panic!("{text:?} was read");
            };
            assert!(reason.contains(mentions), "{text:?}: {reason}");
        }
    }

    #[test]
    fn a_selector_is_read_whatever_spaces_surround_it() {
        assert_eq!(
            Selector::parse("  a.b  ").unwrap(),
            Selector::parse("a.b").unwrap()
        );
        assert_eq!(
            Selector::parse("a>b").unwrap(),
            Selector::parse("a > b").unwrap()
        );
    }
}
