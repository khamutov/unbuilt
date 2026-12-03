//! The rules of the check, each a function from the facts of the folder to problems. The driver
//! calls them in the order that the check has always reported them: each page with every rule that
//! reads a page, then each stylesheet, then each product.

mod board;
mod class;
mod frame;
mod index;
mod literal;
mod reference;
mod screen;
mod script;

use super::folder::{Folder, Kind, Sheet};
use super::page::Page;
use super::problem::Problem;
use crate::settings::Settings;
use std::path::Path;

pub fn run(folder: &Folder, settings: &Settings) -> Vec<Problem> {
    let shown = frame::shown(folder);
    let mut problems = Vec::new();
    for (path, page) in &folder.pages {
        problems.extend(page_problems(folder, settings, path, page));
    }
    for (path, sheet) in &folder.sheets {
        problems.extend(sheet_problems(folder, settings, path, sheet));
    }
    for product in &folder.products {
        problems.extend(index::listings(folder, product));
        problems.extend(board::unshown(folder, product, &shown));
        problems.extend(script::board_js(folder, product));
    }
    problems
}

fn page_problems(folder: &Folder, settings: &Settings, path: &Path, page: &Page) -> Vec<Problem> {
    let mut problems = script::in_markup(folder, path, page);
    problems.extend(script::elements(folder, path, page));
    problems.extend(reference::decoupled(folder, settings, path, &page.text));
    for (holder, address) in &page.references {
        problems.extend(reference::reference(folder, path, holder.name(), address));
    }
    for address in &page.stylesheets {
        problems.extend(reference::reference(
            folder,
            path,
            "the stylesheet",
            address,
        ));
    }
    problems.extend(class::undefined(folder, path, page));
    if !page.generated {
        problems.extend(literal::declarations(folder, path, &page.declarations));
    }
    let kind = folder.kind(path);
    if kind == Kind::Screen {
        problems.extend(screen::screen(folder, path, page));
    }
    problems.extend(frame::off_board(folder, path, page));
    if kind == Kind::Board {
        problems.extend(board::board(folder, path, page));
        problems.extend(frame::on_board(folder, path, page));
    }
    problems
}

fn sheet_problems(
    folder: &Folder,
    settings: &Settings,
    path: &Path,
    sheet: &Sheet,
) -> Vec<Problem> {
    let mut problems = reference::decoupled(folder, settings, path, &sheet.text);
    problems.extend(reference::loads(folder, path, sheet));
    problems.extend(reference::urls(folder, path, sheet));
    if !sheet.generated {
        problems.extend(class::unprefixed(folder, settings, path, sheet));
        problems.extend(literal::declarations(
            folder,
            path,
            crate::lint::css::declarations_of(&sheet.blocks),
        ));
    }
    problems
}
