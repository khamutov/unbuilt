//! The rule `board`: every screen page is shown by a frame on some board, and a board holds what
//! `board.js` reads: one canvas, and states that each have an id, which an address names, and a
//! heading, which the list of screens shows. A canvas may set how many columns its states stand in
//! with `data-columns`.

use crate::lint::folder::{Folder, Kind, Product};
use crate::lint::page::Page;
use crate::lint::problem::{Problem, Rule};
use std::collections::HashSet;
use std::path::Path;

/// The most columns that `board.css` has a rule for, so the most that `data-columns` may ask for.
const MOST_COLUMNS: u8 = 64;

/// The canvas and the states of a board.
pub fn board(folder: &Folder, path: &Path, page: &Page) -> Vec<Problem> {
    let mut found = Vec::new();
    for needed in ["board", "board-canvas"] {
        if !page.classes.iter().any(|(name, _)| name == needed) {
            found.push(folder.problem(
                path,
                1,
                Rule::Board,
                format!(
                    "a board has an element of the class {needed}, which board.js moves and scales, and this one has none"
                ),
            ));
        }
    }
    for (value, line) in &page.columns {
        // `board.css` matches the attribute as written, so the value must be exactly the number
        let wanted = value
            .parse::<u8>()
            .is_ok_and(|n| (1..=MOST_COLUMNS).contains(&n) && n.to_string() == *value);
        if !wanted {
            found.push(folder.problem(
                path,
                *line,
                Rule::Board,
                format!(
                    "data-columns is the number of columns of the canvas, a whole number from 1 to {MOST_COLUMNS} such as \"3\", and \"{value}\" is not one"
                ),
            ));
        }
    }
    if page.flows.is_empty() {
        found.push(folder.problem(
            path,
            1,
            Rule::Board,
            "a board has a state, a section of the class board-flow with an id and an h2, and the list of screens is built from them",
        ));
    }
    let mut ids = HashSet::new();
    for flow in &page.flows {
        match &flow.id {
            None => found.push(folder.problem(
                path,
                flow.line,
                Rule::Board,
                "a state has an id, so that an address like the board's page and #id opens the board on it",
            )),
            Some(id) if !ids.insert(id) => found.push(folder.problem(
                path,
                flow.line,
                Rule::Board,
                format!("the id {id} names two states, and an address can name one"),
            )),
            Some(_) => {}
        }
        if flow.title.is_empty() {
            found.push(folder.problem(
                path,
                flow.line,
                Rule::Board,
                "a state has an h2 with a title, which the list of screens shows",
            ));
        }
    }
    found
}

/// The screens of a product that no frame on a board shows.
pub fn unshown(folder: &Folder, product: &Product, shown: &HashSet<&Path>) -> Vec<Problem> {
    folder
        .pages
        .keys()
        .filter(|path| folder.kind(path) == Kind::Screen)
        .filter(|path| path.parent().and_then(Path::parent) == Some(product.dir.as_path()))
        .filter(|path| !shown.contains(path.as_path()))
        .map(|path| {
            folder.problem(
                path,
                1,
                Rule::Board,
                "this screen is shown by no frame on a board",
            )
        })
        .collect()
}
