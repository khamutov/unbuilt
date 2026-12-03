//! The rules `external`, `link` and `outside`: nothing is loaded from or linked to another
//! address, every `href`, `src` and `url()` leads to a file, and a `#fragment` to an id in it,
//! nothing reaches out of the design folder, and nothing names the app or `node_modules`.

use crate::lines::Lines;
use crate::lint::css;
use crate::lint::folder::{Folder, Sheet};
use crate::lint::page::{Address, Destination};
use crate::lint::problem::{Problem, Rule};
use crate::lint::text::is_word;
use crate::settings::Settings;
use std::path::Path;

/// The folder of the packages of an app, which no file may name.
const PACKAGES: &str = "node_modules";

/// What an address that `source` writes must be: a file of the folder, and when it has a
/// `#fragment` that names an id, an id of that file.
pub fn reference(folder: &Folder, source: &Path, what: &str, address: &Address) -> Option<Problem> {
    let text = &address.text;
    let problem = |rule, message| folder.problem(source, address.line, rule, message);
    match &address.destination {
        Destination::Elsewhere => Some(problem(
            Rule::External,
            format!(
                "{what} {text} is another address, and the design loads and links nothing outside its folder"
            ),
        )),
        Destination::Outside => Some(problem(
            Rule::Outside,
            format!("{what} {text} reaches outside the design folder"),
        )),
        Destination::Missing => Some(problem(Rule::Link, format!("{what} {text} is not a file"))),
        Destination::File(target) => {
            let (_, fragment) = text.split_once('#')?;
            let page = folder.page(target)?;
            (!fragment.is_empty() && !page.ids.contains(fragment)).then(|| {
                problem(
                    Rule::Link,
                    format!(
                        "{what} {text} names an id that {} does not have",
                        folder.relative(target).display()
                    ),
                )
            })
        }
    }
}

/// A file that names the app or its packages. A forbidden name is not one when a word character
/// follows it, so `../app` is named by `../app/x` and is not named by `../apple`.
pub fn decoupled(folder: &Folder, settings: &Settings, path: &Path, text: &str) -> Vec<Problem> {
    let lines = Lines::new(text);
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let matched = rest.starts_with(PACKAGES).then_some(PACKAGES).or_else(|| {
            settings.forbid.iter().map(String::as_str).find(|name| {
                rest.strip_prefix(name)
                    .is_some_and(|after| !after.chars().next().is_some_and(is_word))
            })
        });
        match matched {
            Some(name) => {
                found.push(folder.problem(
                    path,
                    lines.line(at),
                    Rule::Outside,
                    format!(
                        "'{name}' names the app or its packages, and the design stands apart from both"
                    ),
                ));
                at += name.len();
            }
            None => at += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    found
}

/// A stylesheet that loads a file: an `@import`, or an `@font-face`, which loads a font.
pub fn loads(folder: &Folder, path: &Path, sheet: &Sheet) -> Vec<Problem> {
    let mut found = Vec::new();
    for block in css::walk(&sheet.blocks) {
        if block.prelude.starts_with("@import") || block.prelude.starts_with("@font-face") {
            let at_rule = block.prelude.split_whitespace().next().unwrap_or_default();
            found.push(folder.problem(
                path,
                block.line,
                Rule::External,
                format!(
                    "{at_rule} loads a file, and the design loads no font and no sheet of its own"
                ),
            ));
        }
    }
    for line in css::imports(&sheet.text) {
        found.push(folder.problem(
            path,
            line,
            Rule::External,
            "@import loads a file, and a page links each of its stylesheets itself",
        ));
    }
    found
}

/// The `url()` of a stylesheet is an address like another.
pub fn urls(folder: &Folder, path: &Path, sheet: &Sheet) -> Vec<Problem> {
    sheet
        .urls
        .iter()
        .filter_map(|address| reference(folder, path, "url()", address))
        .collect()
}
