//! The check of the pages and stylesheets of the design folder. `check` reads every page and
//! stylesheet under a folder once (`folder`, which is the only part that touches the disk), into
//! facts (`page`, `css`), and runs the rules (`rules`), each a function from those facts and the
//! settings of the folder (`crate::settings`) to problems.

pub mod css;
pub mod folder;
pub mod page;
pub mod problem;
pub mod rules;
pub mod text;

use crate::settings::{Settings, SettingsError};
use folder::LoadError;
use problem::Problem;
use std::fmt;
use std::path::Path;

/// What a check found in a folder.
#[derive(Debug)]
pub struct Report {
    pub problems: Vec<Problem>,
    pub pages: usize,
    pub sheets: usize,
}

/// Why a check did not run: the folder cannot be read, or its settings do not fit its products.
#[derive(Debug)]
pub enum CheckError {
    Load(LoadError),
    Settings(SettingsError),
}

impl From<LoadError> for CheckError {
    fn from(error: LoadError) -> CheckError {
        CheckError::Load(error)
    }
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::Load(error) => error.fmt(f),
            CheckError::Settings(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CheckError {}

pub fn check(dir: &Path, settings: &Settings) -> Result<Report, CheckError> {
    let folder = folder::load(dir)?;
    let products: Vec<String> = folder
        .products
        .iter()
        .map(|product| product.name())
        .collect();
    settings
        .agree_with(&products)
        .map_err(|fault| CheckError::Settings(SettingsError::of(dir, fault)))?;
    Ok(Report {
        problems: rules::run(&folder, settings),
        pages: folder.pages.len(),
        sheets: folder.sheets.len(),
    })
}
