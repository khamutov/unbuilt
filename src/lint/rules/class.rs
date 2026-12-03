//! The rules `class` and `prefix`: every class a page uses is defined in a stylesheet that the page
//! links or in one of its own `style` elements, and a stylesheet in a folder under a product
//! defines only classes that start with the prefix of that product, so that a plain name never
//! meets the app's own.

use crate::lint::css;
use crate::lint::folder::{Folder, Sheet};
use crate::lint::page::Page;
use crate::lint::problem::{Problem, Rule};
use crate::settings::Settings;
use std::collections::BTreeSet;
use std::path::Path;

pub fn undefined(folder: &Folder, path: &Path, page: &Page) -> Vec<Problem> {
    let mut available: BTreeSet<String> = page.style_classes.clone();
    for stylesheet in &page.stylesheets {
        if let Some(sheet) = stylesheet
            .destination
            .file()
            .and_then(|file| folder.sheets.get(file))
        {
            available.extend(css::classes_defined(&sheet.blocks));
        }
    }
    page.classes
        .iter()
        .filter(|(name, _)| !available.contains(name))
        .map(|(name, line)| {
            folder.problem(
                path,
                *line,
                Rule::Class,
                format!("the class {name} is not defined in a stylesheet this page links"),
            )
        })
        .collect()
}

/// A stylesheet that a person writes, in a folder under a product. A folder that is no product has
/// no prefix, so a stylesheet under it is held to none.
pub fn unprefixed(
    folder: &Folder,
    settings: &Settings,
    path: &Path,
    sheet: &Sheet,
) -> Vec<Problem> {
    let relative = folder.relative(path);
    if relative.components().count() <= 2 {
        return Vec::new();
    }
    let Some(prefix) = relative
        .components()
        .next()
        .and_then(|product| product.as_os_str().to_str())
        .and_then(|product| settings.products.get(product))
        .map(|product| product.prefix.as_str())
    else {
        return Vec::new();
    };
    css::class_lines(&sheet.blocks)
        .into_iter()
        .filter(|(name, _)| !name.starts_with(prefix))
        .map(|(name, line)| {
            folder.problem(
                path,
                line,
                Rule::Prefix,
                format!("the class {name} does not start with {prefix}, and a plain name meets the app's own"),
            )
        })
        .collect()
}
