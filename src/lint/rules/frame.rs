//! The rule `frame`: an iframe sits on a board, shows a screen page, has a title and no `srcdoc`,
//! and is pinned to a theme by its address and by `data-pin`, with a frame of the other theme at
//! the same size beside it.

use crate::generate::chrome::pin_id;
use crate::generate::tokens::Mode;
use crate::lint::folder::{Folder, Kind};
use crate::lint::page::Page;
use crate::lint::problem::{Problem, Rule};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// A page that is not a board has no frame.
pub fn off_board(folder: &Folder, path: &Path, page: &Page) -> Option<Problem> {
    let first = page
        .frames
        .first()
        .filter(|_| folder.kind(path) != Kind::Board)?;
    Some(folder.problem(
        path,
        first.line,
        Rule::Frame,
        "an iframe sits on a board, and this page is not in boards/",
    ))
}

/// The pages that a frame on some board shows.
pub fn shown(folder: &Folder) -> HashSet<&Path> {
    folder
        .pages
        .iter()
        .filter(|(path, _)| folder.kind(path) == Kind::Board)
        .flat_map(|(_, page)| &page.frames)
        .filter_map(|frame| frame.src.destination.file())
        .collect()
}

fn is_screen(folder: &Folder, path: &Path) -> bool {
    folder.page(path).is_some() && folder.kind(path) == Kind::Screen
}

/// A screen at a size: its page, its width and its height as the frame writes them.
type Size = (PathBuf, String, String);

/// The frames of a board.
pub fn on_board(folder: &Folder, path: &Path, page: &Page) -> Vec<Problem> {
    let mut found = Vec::new();
    // For each screen at each size, the themes that a frame is pinned to.
    let mut seen: BTreeMap<Size, BTreeSet<&'static str>> = BTreeMap::new();
    // The first frame of each screen at each size, whatever its pin.
    let mut first_line: HashMap<Size, usize> = HashMap::new();
    for frame in &page.frames {
        if frame.srcdoc {
            found.push(folder.problem(
                path,
                frame.line,
                Rule::Frame,
                "srcdoc holds markup of its own, and a frame shows a screen page",
            ));
        }
        if frame.title.is_empty() {
            found.push(folder.problem(
                path,
                frame.line,
                Rule::Frame,
                "an iframe has a title that says what it shows",
            ));
        }
        let Some(target) = frame.src.destination.file() else {
            continue;
        };
        if !is_screen(folder, target) {
            found.push(folder.problem(
                path,
                frame.line,
                Rule::Frame,
                format!(
                    "the frame shows {}, and a frame shows a screen page",
                    frame.src.text
                ),
            ));
            continue;
        }
        let key = (target.to_owned(), frame.width.clone(), frame.height.clone());
        first_line.entry(key.clone()).or_insert(frame.line);
        let fragment = frame
            .src
            .text
            .split_once('#')
            .map_or("", |(_, fragment)| fragment);
        let Some(mode) = Mode::ALL
            .into_iter()
            .find(|mode| mode.name() == frame.pin && pin_id(*mode) == fragment)
        else {
            found.push(folder.problem(
                path,
                frame.line,
                Rule::Frame,
                format!(
                    "a frame is pinned to a theme: data-pin is light or dark, and the address ends in #{} or #{} to match, not data-pin=\"{}\" on #{fragment}",
                    pin_id(Mode::Light),
                    pin_id(Mode::Dark),
                    frame.pin
                ),
            ));
            continue;
        };
        seen.entry(key).or_default().insert(mode.name());
    }
    for (key, pins) in &seen {
        let (target, width, height) = key;
        for missing in ["dark", "light"]
            .into_iter()
            .filter(|mode| !pins.contains(mode))
        {
            let line = first_line.get(key).copied().unwrap_or(1);
            found.push(folder.problem(
                path,
                line,
                Rule::Frame,
                format!(
                    "the frame of {} at {width} x {height} has no frame pinned to {missing} beside it",
                    target.file_name().and_then(|name| name.to_str()).unwrap_or_default()
                ),
            ));
        }
    }
    found
}
