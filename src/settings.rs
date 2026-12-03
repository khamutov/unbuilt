//! The settings of a design folder, which `unbuilt.toml` holds at its root: what the rules cannot
//! learn from the pages, which is how the classes of a product start and which names no file may
//! mention.
//!
//! The file is parsed once, here, so a rule reads a `Settings` that holds no empty prefix and no
//! empty name, and a key that this module does not read is refused and not dropped.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The settings file, at the root of the design folder.
pub const FILE: &str = "unbuilt.toml";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Names that no page or stylesheet may mention, such as where the app lives.
    #[serde(default)]
    pub forbid: Vec<String>,
    /// The settings of each product, by the name of its folder.
    #[serde(default, rename = "product")]
    pub products: BTreeMap<String, ProductSettings>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductSettings {
    /// What the name of every class that a stylesheet of the product defines starts with.
    pub prefix: String,
}

impl Settings {
    /// Reads the text of a settings file.
    pub fn parse(text: &str) -> Result<Settings, Fault> {
        let settings: Settings =
            toml::from_str(text).map_err(|error| Fault::Malformed(error.to_string()))?;
        if settings.forbid.iter().any(String::is_empty) {
            return Err(Fault::EmptyName);
        }
        if let Some(product) = settings
            .products
            .iter()
            .find_map(|(product, one)| one.prefix.is_empty().then_some(product))
        {
            return Err(Fault::EmptyPrefix(product.clone()));
        }
        Ok(settings)
    }

    /// Whether the folders that are products are the products that the settings name.
    pub fn agree_with(&self, products: &[String]) -> Result<(), Fault> {
        if let Some(product) = products
            .iter()
            .find(|product| !self.products.contains_key(*product))
        {
            return Err(Fault::NoEntry(product.clone()));
        }
        match self.products.keys().find(|key| !products.contains(key)) {
            Some(product) => Err(Fault::NoFolder(product.clone())),
            None => Ok(()),
        }
    }
}

/// What is wrong with the settings.
#[derive(Debug)]
pub enum Fault {
    Unreadable(io::Error),
    /// The file is not TOML, or holds a key that is not read, or lacks one that is required.
    Malformed(String),
    /// The product whose prefix is empty.
    EmptyPrefix(String),
    /// A forbidden name that is empty, which every file mentions.
    EmptyName,
    /// A folder that is a product and that the file has no entry for.
    NoEntry(String),
    /// An entry that no folder that is a product answers.
    NoFolder(String),
}

/// Why the settings of a folder are refused, in plain words that name the file.
#[derive(Debug)]
pub struct SettingsError {
    pub file: PathBuf,
    pub fault: Fault,
}

impl SettingsError {
    /// The settings of the design folder `dir`, which `fault` refuses.
    pub fn of(dir: &Path, fault: Fault) -> SettingsError {
        SettingsError {
            file: dir.join(FILE),
            fault,
        }
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file = self.file.display();
        match &self.fault {
            Fault::Unreadable(error) => write!(f, "could not read {file} ({error})"),
            Fault::Malformed(message) => write!(f, "{file} is not valid: {}", message.trim_end()),
            Fault::EmptyPrefix(product) => write!(
                f,
                "{file} gives the product {product} an empty prefix, and every class of a product starts with its prefix"
            ),
            Fault::EmptyName => write!(
                f,
                "{file} forbids an empty name, and every file has an empty name in it"
            ),
            Fault::NoEntry(product) => write!(
                f,
                "{file} has no [product.{product}], and {product} is a folder with an index.html, which is a product"
            ),
            Fault::NoFolder(product) => write!(
                f,
                "{file} has [product.{product}], and no folder {product} with an index.html is a product"
            ),
        }
    }
}

impl std::error::Error for SettingsError {}

/// Reads the settings of the design folder `dir`.
pub fn read(dir: &Path) -> Result<Settings, SettingsError> {
    let text = fs::read_to_string(dir.join(FILE))
        .map_err(|error| SettingsError::of(dir, Fault::Unreadable(error)))?;
    Settings::parse(&text).map_err(|fault| SettingsError::of(dir, fault))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL: &str = "forbid = [\"p/app\", \"../app\"]\n\n[product.p]\nprefix = \"p-\"\n";

    fn refused(text: &str) -> String {
        let fault = Settings::parse(text).unwrap_err();
        SettingsError::of(Path::new("d"), fault).to_string()
    }

    #[test]
    fn it_reads_the_forbidden_names_and_the_prefix_of_each_product() {
        let settings = Settings::parse(FULL).unwrap();
        assert_eq!(settings.forbid, ["p/app", "../app"]);
        assert_eq!(settings.products.len(), 1);
        assert_eq!(settings.products["p"].prefix, "p-");
    }

    #[test]
    fn a_file_may_forbid_nothing_and_name_no_product() {
        let settings = Settings::parse("").unwrap();
        assert!(settings.forbid.is_empty());
        assert!(settings.products.is_empty());
        assert!(
            Settings::parse("[product.p]\nprefix = \"p-\"\n")
                .unwrap()
                .forbid
                .is_empty()
        );
    }

    #[test]
    fn a_key_that_is_not_read_is_refused_at_every_level() {
        for text in [
            "bogus = 1\n",
            "[product.p]\nprefix = \"p-\"\nbogus = 1\n",
            "[bogus]\n",
            "[product.p]\nprefix = \"p-\"\n[product.p.bogus]\n",
        ] {
            let message = refused(text);
            assert!(
                message.starts_with("d/unbuilt.toml is not valid: "),
                "{message}"
            );
            assert!(message.contains("unknown field"), "{message}");
            assert!(message.contains("bogus"), "{message}");
        }
    }

    #[test]
    fn a_product_with_no_prefix_or_a_prefix_that_is_not_text_is_refused() {
        assert!(refused("[product.p]\n").contains("missing field `prefix`"));
        assert!(refused("[product.p]\nprefix = 3\n").contains("is not valid: "));
        assert!(refused("forbid = \"p/app\"\n").contains("is not valid: "));
    }

    #[test]
    fn text_that_is_not_toml_is_refused_with_the_line() {
        let message = refused("forbid = [\n");
        assert!(
            message.starts_with("d/unbuilt.toml is not valid: "),
            "{message}"
        );
        assert!(message.contains("line 1"), "{message}");
    }

    #[test]
    fn an_empty_prefix_is_refused_and_names_the_product() {
        assert_eq!(
            refused("[product.p]\nprefix = \"\"\n"),
            "d/unbuilt.toml gives the product p an empty prefix, and every class of a product starts with its prefix"
        );
    }

    #[test]
    fn an_empty_forbidden_name_is_refused() {
        assert_eq!(
            refused("forbid = [\"p/app\", \"\"]\n"),
            "d/unbuilt.toml forbids an empty name, and every file has an empty name in it"
        );
    }

    #[test]
    fn the_products_that_are_folders_and_the_products_that_are_named_must_be_the_same() {
        let settings = Settings::parse(FULL).unwrap();
        assert!(settings.agree_with(&["p".to_owned()]).is_ok());
        let no_entry = settings
            .agree_with(&["p".to_owned(), "q".to_owned()])
            .unwrap_err();
        assert!(matches!(&no_entry, Fault::NoEntry(product) if product == "q"));
        let no_folder = settings.agree_with(&[]).unwrap_err();
        assert!(matches!(&no_folder, Fault::NoFolder(product) if product == "p"));
    }

    #[test]
    fn a_file_that_is_not_there_is_refused_and_names_the_path() {
        let dir = tempfile::tempdir().unwrap();
        let error = read(dir.path()).unwrap_err();
        assert_eq!(error.file, dir.path().join(FILE));
        assert!(
            error
                .to_string()
                .starts_with(&format!("could not read {}", error.file.display())),
            "{error}"
        );
    }
}
