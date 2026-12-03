//! The rule `index`: every component and every board that the index of a product lists has a page,
//! and every component page and every board is listed.

use crate::lint::folder::{Folder, Product};
use crate::lint::problem::{Problem, Rule};
use std::collections::HashSet;
use std::path::Path;

pub fn listings(folder: &Folder, product: &Product) -> Vec<Problem> {
    let Some(index) = folder.page(&product.index) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for listing in &product.listings {
        let listed: Vec<_> = index
            .listed
            .iter()
            .filter(|listed| listed.sections.iter().any(|id| id == listing.section))
            .collect();
        let named: HashSet<&Path> = listed.iter().map(|l| l.named.real.as_path()).collect();
        for entry in &listed {
            if entry.named.real.parent() != Some(listing.real.as_path()) || !entry.named.is_file {
                found.push(folder.problem(
                    &product.index,
                    entry.line,
                    Rule::Index,
                    format!(
                        "the index lists {}, and that is not a page in {}/",
                        entry.address, listing.folder
                    ),
                ));
            }
        }
        for page in &listing.pages {
            if !named.contains(page.real.as_path()) {
                found.push(folder.problem(
                    &page.path,
                    1,
                    Rule::Index,
                    format!(
                        "this {} page is not listed in the {} section of the index",
                        listing.what,
                        capitalized(listing.section)
                    ),
                ));
            }
        }
    }
    found
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}
