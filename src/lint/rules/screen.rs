//! The rule `screen`: a page in `screens/` draws the app. It has no header, links only the sheets
//! of the app's look, holds the two ids that pin its theme, and links to another screen or, as
//! `href="#"`, says why it leads nowhere in a title.

use crate::generate::chrome::{SCREENS, pin_id};
use crate::generate::tokens::Mode;
use crate::lint::folder::Folder;
use crate::lint::page::Page;
use crate::lint::problem::{Problem, Rule};
use std::path::{Component, Path};

/// The sheets at the root of a product that a screen may link.
const SHEETS_OF_THE_APP: [&str; 2] = ["tokens.css", "themes.css"];

pub fn screen(folder: &Folder, path: &Path, page: &Page) -> Vec<Problem> {
    let mut found = Vec::new();
    if page.text.contains("chrome:begin") {
        found.push(folder.problem(
            path,
            1,
            Rule::Screen,
            "a screen has no header, so it holds no chrome markers",
        ));
    }
    let product = path.parent().and_then(Path::parent).unwrap_or(path);
    for sheet in &page.stylesheets {
        let Some(file) = sheet.destination.file() else {
            continue;
        };
        if !looks_like_the_app(file, product) {
            found.push(folder.problem(
                path,
                sheet.line,
                Rule::Screen,
                format!(
                    "the stylesheet {} is not the app's look, and a screen links only {}, the components and its own sheets",
                    sheet.text,
                    SHEETS_OF_THE_APP.join(", ")
                ),
            ));
        }
    }
    for mode in Mode::ALL {
        if !page.ids.contains(pin_id(mode)) {
            found.push(folder.problem(
                path,
                1,
                Rule::Screen,
                format!(
                    "a screen holds an element with the id {}, so that an address can pin its theme to {}",
                    pin_id(mode),
                    mode.name()
                ),
            ));
        }
    }
    for anchor in &page.anchors {
        if anchor.address.text == "#" {
            if anchor.title.is_empty() {
                found.push(folder.problem(
                    path,
                    anchor.address.line,
                    Rule::Screen,
                    "href=\"#\" goes nowhere, and its title says why, as in title=\"Not drawn yet\"",
                ));
            }
            continue;
        }
        if let Some(target) = anchor.address.destination.file()
            && !folder
                .page(target)
                .is_some_and(|_| folder.kind(target) == crate::lint::folder::Kind::Screen)
        {
            found.push(folder.problem(
                path,
                anchor.address.line,
                Rule::Screen,
                format!(
                    "the link {} leaves the screens, and a screen links to another screen or says in a title why it goes nowhere",
                    anchor.address.text
                ),
            ));
        }
    }
    found
}

/// A sheet of the app's look: `tokens.css` or `themes.css` at the root of the product, or a sheet
/// in its `components/` or `screens/` folder.
fn looks_like_the_app(sheet: &Path, product: &Path) -> bool {
    let Ok(inside) = sheet.strip_prefix(product) else {
        return false;
    };
    let parts: Vec<Component> = inside.components().collect();
    match parts.as_slice() {
        [Component::Normal(name)] => SHEETS_OF_THE_APP.iter().any(|sheet| *name == *sheet),
        [Component::Normal(folder), Component::Normal(_)] => {
            *folder == "components" || *folder == SCREENS
        }
        _ => false,
    }
}
