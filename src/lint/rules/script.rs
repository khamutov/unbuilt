//! The rule `script`: the design has one script, `board.js`. A board loads it once, with a `src`
//! and nothing else in the element, and no other page loads any. No page has code in an event
//! attribute or in a `javascript:` address. `board.js` reaches only the server that serves it, by
//! the four addresses it names in `ADDRESS`, and keeps no store.

use crate::lines::Lines;
use crate::lint::folder::{BOARD_SCRIPT, Folder, Kind, Product};
use crate::lint::page::{MarkupCode, Page};
use crate::lint::problem::{Problem, Rule};
use crate::lint::text::{is_word, word_runs};
use std::path::Path;

/// Code in an event attribute or in a `javascript:` address.
pub fn in_markup(folder: &Folder, path: &Path, page: &Page) -> Vec<Problem> {
    page.markup_code
        .iter()
        .map(|(code, line)| {
            let what = match code {
                MarkupCode::EventAttribute(name) => format!("the {name} attribute"),
                MarkupCode::JavascriptAddress => "a javascript: address".to_owned(),
            };
            folder.problem(
                path,
                *line,
                Rule::Script,
                format!(
                    "{what} runs code from the page's markup, and the design's only script is {BOARD_SCRIPT}, loaded from a board"
                ),
            )
        })
        .collect()
}

/// The script elements of a page.
pub fn elements(folder: &Folder, path: &Path, page: &Page) -> Vec<Problem> {
    let board = folder.kind(path) == Kind::Board;
    let product_script = path
        .parent()
        .and_then(Path::parent)
        .map(|product| product.join(BOARD_SCRIPT));
    let mut found = Vec::new();
    for (number, script) in page.scripts.iter().enumerate() {
        let why = match script.src.as_ref().filter(|_| !script.inline) {
            None => format!(
                "an inline script holds code in the page, and the only script is {BOARD_SCRIPT}, which a board loads with a src and nothing in the element"
            ),
            Some(_) if !board => format!(
                "a page that is not a board loads no script, and only a board loads {BOARD_SCRIPT}"
            ),
            Some(src) if src.destination.file() != product_script.as_deref() => format!(
                "the script {} is not {BOARD_SCRIPT} at the product's root, which is the only script",
                src.text
            ),
            Some(_) if number > 0 => {
                format!("a second script: a board loads {BOARD_SCRIPT} once and no other file")
            }
            Some(_) => continue,
        };
        found.push(folder.problem(path, script.line, Rule::Script, why));
    }
    found
}

/// `board.js` is held to its own server: no other network call, no loader and no store.
pub fn board_js(folder: &Folder, product: &Product) -> Vec<Problem> {
    let Some(text) = &product.board_script else {
        return Vec::new();
    };
    let path = product.dir.join(BOARD_SCRIPT);
    let lines = Lines::new(text);
    let mut found = Vec::new();
    let mut add = |offset: usize, message: String| {
        found.push(folder.problem(&path, lines.line(offset), Rule::Script, message));
    };
    let runs = word_runs(text);
    for (at, word) in &runs {
        if NOT_IN_THE_SCRIPT.contains(word) {
            add(
                *at,
                format!(
                    "{word} is a network call, a store or a loader, and {BOARD_SCRIPT} has none"
                ),
            );
        }
    }
    for (at, word) in &runs {
        if *word == "fetch" && !names_an_address(&text[at + word.len()..]) {
            add(
                *at,
                format!(
                    "{word} takes no named address: {BOARD_SCRIPT} asks its own server by ADDRESS.probe, ADDRESS.read, ADDRESS.write and ADDRESS.selection, and no other"
                ),
            );
        }
    }
    for (at, matched) in other_servers(text) {
        add(
            at,
            format!(
                "a string that begins {matched} is an address of another server, and {BOARD_SCRIPT} reaches only the one that serves it"
            ),
        );
    }
    found
}

const NOT_IN_THE_SCRIPT: [&str; 10] = [
    "XMLHttpRequest",
    "WebSocket",
    "sendBeacon",
    "localStorage",
    "sessionStorage",
    "indexedDB",
    "cookie",
    "import",
    "eval",
    "Function",
];

/// Whether the text that follows a `fetch` starts the call with one of the four named addresses.
fn names_an_address(after: &str) -> bool {
    let Some(rest) = after.strip_prefix("(ADDRESS.") else {
        return false;
    };
    ["probe", "read", "write", "selection"].iter().any(|name| {
        rest.strip_prefix(name)
            .is_some_and(|tail| !tail.chars().next().is_some_and(is_word))
    })
}

/// The strings that start with a scheme or with two slashes: a quote, then `//`, or a scheme and
/// `//`, or one of the schemes that name a loader or a store and a `:`. Each is the offset of its
/// quote and the text as written, quote included.
fn other_servers(text: &str) -> Vec<(usize, String)> {
    const SCHEMES: [&str; 9] = [
        "https",
        "http",
        "wss",
        "ws",
        "ftp",
        "file",
        "data",
        "blob",
        "javascript",
    ];
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let quote = text[at..].chars().next().unwrap_or_default();
        let width = quote.len_utf8();
        if !matches!(quote, '"' | '\'' | '`') {
            at += width;
            continue;
        }
        let rest = &text[at + width..];
        let length = if rest.starts_with("//") {
            Some(2)
        } else {
            let name = scheme_length(rest);
            let after_name = &rest[name..];
            if name > 0 && after_name.starts_with("://") {
                Some(name + 3)
            } else {
                SCHEMES
                    .iter()
                    .find(|scheme| {
                        rest.get(..scheme.len())
                            .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
                            && rest[scheme.len()..].starts_with(':')
                    })
                    .map(|scheme| scheme.len() + 1)
            }
        };
        match length {
            Some(length) => {
                found.push((at, text[at..at + width + length].to_owned()));
                at += width + length;
            }
            None => at += width,
        }
    }
    found
}

/// The length of the scheme that starts the text, up to its colon, or 0 when none does.
fn scheme_length(text: &str) -> usize {
    let mut chars = text.char_indices();
    if !chars.next().is_some_and(|(_, c)| c.is_ascii_alphabetic()) {
        return 0;
    }
    for (at, c) in chars {
        if c == ':' {
            return at;
        }
        if !(c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')) {
            return 0;
        }
    }
    0
}
