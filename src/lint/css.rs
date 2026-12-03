//! The reading of CSS for the rules: the blocks of a stylesheet, each with its selector, its
//! declarations and its blocks inside, with the line of each. It is not a CSS parser. It knows
//! strings, parentheses, comments, `;`, `{` and `}`, which is what the rules need, and it does not
//! repair a stylesheet.
//!
//! The text works on characters, so that a slice never falls inside one.

use super::text::{is_space, is_word, trim};
use crate::lines::Lines;
use std::collections::{BTreeMap, BTreeSet};

/// One `property: value`, with the line of its first character. The property is in lower case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub name: String,
    pub value: String,
    pub line: usize,
}

/// What comes before a `{`, with the line of its first character, and what is inside the braces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub prelude: String,
    pub line: usize,
    pub declarations: Vec<Declaration>,
    pub children: Vec<Block>,
}

/// The text without its comments and with every newline kept, so that a line number stays true.
pub fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(open) = rest.find("/*") {
        let Some(close) = rest[open + 2..].find("*/") else {
            break;
        };
        out.push_str(&rest[..open]);
        let comment = &rest[open..open + 2 + close + 2];
        out.extend(comment.chars().filter(|c| *c == '\n'));
        rest = &rest[open + 2 + close + 2..];
    }
    out.push_str(rest);
    out
}

/// The blocks of a stylesheet. Its comments are skipped, and so are its declarations that are not
/// in a block.
pub fn blocks(css: &str) -> Vec<Block> {
    parse(&strip_comments(css), 1).1
}

/// The declarations of a `style` attribute, whose first character is on `line`.
pub fn attribute_declarations(style: &str, line: usize) -> Vec<Declaration> {
    parse(&format!("x{{{}}}", strip_comments(style)), line)
        .1
        .into_iter()
        .next()
        .map(|block| block.declarations)
        .unwrap_or_default()
}

/// The declarations at the top of `css`, and the blocks in it, whose first character is on `line`.
pub fn parse(css: &str, line: usize) -> (Vec<Declaration>, Vec<Block>) {
    let text: Vec<char> = css.chars().collect();
    parse_chars(&text, line, 0)
}

/// The blocks inside blocks that are read. A block deeper than this holds no declaration and no
/// block as far as the check is concerned, so that braces opened without end cannot nest the
/// reading as deep as the text is long.
const MAX_DEPTH: usize = 32;

/// Every block and every block inside one, each before the blocks inside it.
pub fn walk(blocks: &[Block]) -> Vec<&Block> {
    let mut found = Vec::new();
    for block in blocks {
        found.push(block);
        found.extend(walk(&block.children));
    }
    found
}

pub fn declarations_of(blocks: &[Block]) -> Vec<&Declaration> {
    walk(blocks)
        .into_iter()
        .flat_map(|block| &block.declarations)
        .collect()
}

/// The classes that the selectors of the blocks define. It reads the selectors of every block that
/// is not an at-rule, leaves out what is in brackets or in quotes, and takes each `.name`.
pub fn classes_defined(blocks: &[Block]) -> BTreeSet<String> {
    class_lines(blocks).into_keys().collect()
}

/// Each class that the selectors define, with the line of the first block that defines it.
pub fn class_lines(blocks: &[Block]) -> BTreeMap<String, usize> {
    let mut found = BTreeMap::new();
    for block in walk(blocks) {
        if !block.prelude.starts_with('@') {
            for name in classes_in(&block.prelude) {
                found.entry(name).or_insert(block.line);
            }
        }
    }
    found
}

/// The `@import` statements of a stylesheet, each with the line it is on.
pub fn imports(css: &str) -> Vec<usize> {
    let text = strip_comments(css);
    let lines = Lines::new(&text);
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = text[from..].find("@import") {
        let at = from + offset;
        let after = at + "@import".len();
        if text[after..].chars().next().is_some_and(is_word) {
            from = at + 1;
            continue;
        }
        let Some(end) = text[after..].find(';') else {
            break;
        };
        found.push(lines.line(at));
        from = after + end + 1;
    }
    found
}

/// The addresses in the `url()` of a value. An address is what follows the parenthesis, a quote
/// and white space, up to a quote or a closing parenthesis.
pub fn urls(value: &str) -> Vec<String> {
    let text: Vec<char> = value.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(open) = find(&text, at, "url(") {
        let mut start = open + 4;
        let spaces = text[start..].iter().take_while(|c| is_space(**c)).count();
        start += spaces;
        let quoted = start;
        if matches!(text.get(start), Some('"' | '\'')) {
            start += 1;
        }
        let length = text[start.min(text.len())..]
            .iter()
            .take_while(|c| !matches!(c, ')' | '"' | '\''))
            .count();
        if length > 0 {
            found.push(text[start..start + length].iter().collect());
            at = start + length;
        } else if spaces > 0 {
            // The white space gives its last character back, as a pattern would.
            found.push(text[quoted - 1].to_string());
            at = quoted;
        } else {
            at = open + 1;
        }
    }
    found
}

fn find(text: &[char], from: usize, needle: &str) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    (from..text.len().saturating_sub(needle.len() - 1)).find(|at| text[*at..].starts_with(&needle))
}

fn classes_in(selector: &str) -> Vec<String> {
    let text: Vec<char> = leave_out_brackets_and_quotes(selector);
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        if text[at] == '.' {
            let mut end = at + 1;
            if text.get(end) == Some(&'-') {
                end += 1;
            }
            if text
                .get(end)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == '_')
            {
                end += 1;
                while text.get(end).is_some_and(|c| is_word(*c) || *c == '-') {
                    end += 1;
                }
                found.push(text[at + 1..end].iter().collect());
                at = end;
                continue;
            }
        }
        at += 1;
    }
    found
}

fn leave_out_brackets_and_quotes(selector: &str) -> Vec<char> {
    let text: Vec<char> = selector.chars().collect();
    let last = |close: char| text.iter().rposition(|c| *c == close);
    let (last_bracket, last_double, last_single) = (last(']'), last('"'), last('\''));
    let mut kept = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let close = match text[at] {
            '[' => ']',
            '"' => '"',
            '\'' => '\'',
            _ => {
                kept.push(text[at]);
                at += 1;
                continue;
            }
        };
        let closes_later = match close {
            ']' => last_bracket,
            '"' => last_double,
            _ => last_single,
        }
        .is_some_and(|last| at < last);
        let found = closes_later
            .then(|| text[at + 1..].iter().position(|c| *c == close))
            .flatten();
        match found {
            Some(offset) => at += offset + 2,
            None => {
                kept.push(text[at]);
                at += 1;
            }
        }
    }
    kept
}

/// The part of `text` from `start` to `end`, whatever the two are.
fn slice(text: &[char], start: usize, end: usize) -> &[char] {
    let end = end.min(text.len());
    text.get(start.min(end)..end).unwrap_or_default()
}

/// The place after the string or the parentheses that start at `at`. A string ends at the quote
/// that opened it, and a backslash takes the character after it. Parentheses end where they close.
fn skip(text: &[char], at: usize) -> usize {
    if matches!(text[at], '"' | '\'') {
        let mut end = at + 1;
        while end < text.len() && text[end] != text[at] {
            end += if text[end] == '\\' { 2 } else { 1 };
        }
        return end + 1;
    }
    let (mut depth, mut end) = (0_i32, at);
    while end < text.len() {
        if matches!(text[end], '"' | '\'') {
            end = skip(text, end);
            continue;
        }
        depth += match text[end] {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        end += 1;
        if depth == 0 {
            break;
        }
    }
    end
}

fn parse_chars(text: &[char], line: usize, nesting: usize) -> (Vec<Declaration>, Vec<Block>) {
    let newlines: Vec<usize> = text
        .iter()
        .enumerate()
        .filter(|(_, c)| **c == '\n')
        .map(|(at, _)| at)
        .collect();
    let line_of = |index: usize| line + newlines.partition_point(|at| *at < index);
    let lead = |start: usize, end: usize| {
        start
            + slice(text, start, end)
                .iter()
                .take_while(|c| is_space(**c))
                .count()
    };
    let mut declarations = Vec::new();
    let mut blocks = Vec::new();
    let declaration = |start: usize, end: usize, declarations: &mut Vec<Declaration>| {
        let chunk: String = slice(text, start, end).iter().collect();
        if let Some((name, value)) = chunk.split_once(':') {
            declarations.push(Declaration {
                name: trim(name).to_lowercase(),
                value: trim(value).to_owned(),
                line: line_of(lead(start, end)),
            });
        }
    };
    let (mut chunk, mut at) = (0, 0);
    while at < text.len() {
        match text[at] {
            '"' | '\'' | '(' => at = skip(text, at),
            ';' => {
                declaration(chunk, at, &mut declarations);
                at += 1;
                chunk = at;
            }
            '{' => {
                let (mut end, mut depth) = (at + 1, 1);
                while end < text.len() && depth > 0 {
                    if matches!(text[end], '"' | '\'' | '(') {
                        end = skip(text, end);
                        continue;
                    }
                    depth += match text[end] {
                        '{' => 1,
                        '}' => -1,
                        _ => 0,
                    };
                    end += 1;
                }
                let (inner_declarations, children) = if nesting < MAX_DEPTH {
                    let inner = slice(text, at + 1, end.saturating_sub(1));
                    parse_chars(inner, line_of(at), nesting + 1)
                } else {
                    (Vec::new(), Vec::new())
                };
                blocks.push(Block {
                    prelude: trim(&slice(text, chunk, at).iter().collect::<String>()).to_owned(),
                    line: line_of(lead(chunk, at)),
                    declarations: inner_declarations,
                    children,
                });
                at = end;
                chunk = end;
            }
            _ => at += 1,
        }
    }
    declaration(chunk, text.len(), &mut declarations);
    (declarations, blocks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(blocks: &[Block]) -> Vec<(&str, usize)> {
        walk(blocks)
            .into_iter()
            .map(|b| (b.prelude.as_str(), b.line))
            .collect()
    }

    #[test]
    fn a_comment_is_blanked_and_its_newlines_stay() {
        assert_eq!(strip_comments("a/* x\ny */b/**/c"), "a\nbc");
        assert_eq!(strip_comments("a /* open"), "a /* open");
        assert_eq!(strip_comments("/*/ x */a"), "a");
    }

    #[test]
    fn blocks_have_their_prelude_their_line_and_their_declarations() {
        let blocks =
            blocks("a, b { color: red; margin:0 }\n\n@media (x) {\n  .c { top: 1px }\n}\n");
        assert_eq!(names(&blocks), [("a, b", 1), ("@media (x)", 3), (".c", 4)]);
        let first = &blocks[0].declarations;
        assert_eq!(
            (
                first[0].name.as_str(),
                first[0].value.as_str(),
                first[0].line
            ),
            ("color", "red", 1)
        );
        assert_eq!(
            (first[1].name.as_str(), first[1].value.as_str()),
            ("margin", "0")
        );
    }

    #[test]
    fn a_property_is_lower_case_and_a_declaration_is_on_the_line_of_its_first_character() {
        let blocks = blocks("a {\n  Color:\n    RED;\n\n  top: 0;\n}");
        let found: Vec<_> = blocks[0]
            .declarations
            .iter()
            .map(|d| (d.name.as_str(), d.value.as_str(), d.line))
            .collect();
        assert_eq!(found, [("color", "RED", 2), ("top", "0", 5)]);
    }

    #[test]
    fn a_semicolon_a_brace_and_a_colon_in_a_string_or_a_parenthesis_do_not_split() {
        let blocks =
            blocks("a { content: \"; } {\"; background: url(data:image/png;base64,x); b: c }");
        let found: Vec<_> = blocks[0]
            .declarations
            .iter()
            .map(|d| (d.name.as_str(), d.value.as_str()))
            .collect();
        assert_eq!(
            found,
            [
                ("content", "\"; } {\""),
                ("background", "url(data:image/png;base64,x)"),
                ("b", "c")
            ]
        );
    }

    #[test]
    fn a_style_attribute_is_the_declarations_of_one_block_on_its_line() {
        let found = attribute_declarations("color: #fff; /* x */ --a: 1px", 7);
        let found: Vec<_> = found
            .iter()
            .map(|d| (d.name.as_str(), d.value.as_str(), d.line))
            .collect();
        assert_eq!(found, [("color", "#fff", 7), ("--a", "1px", 7)]);
    }

    #[test]
    fn the_classes_are_those_of_the_selectors_and_not_those_of_a_value_a_bracket_or_a_string() {
        let blocks = blocks(
            ".a, .b > .c:not(.d) { opacity: .5 }\n@media (max-width: 1px) { .e { top: 0 } }\n\
             .f[data-a=\".no\"], .g[title='.no'] { top: 0 }\n.-h, .--i, .j.k, .l\\:m { top: 0 }\n\
             @container x (min-width: 1px) { .n:has(.o) { top: 0 } }\n.1p, a.1b { top: 0 }",
        );
        let found: Vec<String> = classes_defined(&blocks).into_iter().collect();
        assert_eq!(
            found,
            [
                "-h", "a", "b", "c", "d", "e", "f", "g", "j", "k", "l", "n", "o"
            ]
        );
    }

    #[test]
    fn an_import_statement_is_found_with_its_line_after_a_comment_too() {
        assert_eq!(
            imports("/* a\nb */\n@import \"x.css\";\n@importx y;\n@import\nurl(z);\n@import q"),
            [3, 5]
        );
    }

    #[test]
    fn the_address_of_a_url_is_what_is_inside_it_without_its_quotes() {
        assert_eq!(urls("url(a.png)"), ["a.png"]);
        assert_eq!(
            urls("url( \"a b.png\" ) url('c.png') URL(d)"),
            ["a b.png", "c.png"]
        );
        assert_eq!(urls("url(x.png ), none"), ["x.png "]);
        assert_eq!(urls("url( ) url()"), [" "]);
        assert_eq!(urls("var(--a) none"), Vec::<String>::new());
    }

    #[test]
    fn an_unclosed_block_or_string_ends_without_a_panic() {
        for css in [
            "a {",
            "a { b: \"c",
            "a { b: (",
            "{",
            "}",
            "a { b: c } }",
            "a { /* x",
            ";;;",
            "é { é: é",
        ] {
            blocks(css);
            attribute_declarations(css, 1);
        }
    }
}
