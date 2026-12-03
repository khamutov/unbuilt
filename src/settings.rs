//! The settings of a design folder, which `unbuilt.toml` holds at its root: the release of unbuilt
//! that draws it, what the rules cannot learn from the pages, which is how the classes of a product
//! start and which names no file may mention, and where an app keeps copies of what `generate`
//! writes.
//!
//! The file is parsed once, here, so a rule reads a `Settings` that holds no empty prefix, no
//! empty name, no product whose name is not a folder name and no title that is not one line of
//! text, and a key that this module does not read is refused and not dropped. A file that names
//! another release than the running one is refused before anything else in it is read.

use crate::generate::Emitter;
use crate::names::ProductName;
use crate::release::Release;
use crate::title::{Title, TitleError};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The settings file, at the root of the design folder.
pub const FILE: &str = "unbuilt.toml";

/// Where to get the release that a file asks for.
const REPOSITORY: &str = "https://github.com/khamutov/unbuilt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The release of unbuilt that draws the folder. When it is set, a command that reads this
    /// file runs only as that release.
    pub unbuilt: Option<Release>,
    /// Names that no page or stylesheet may mention, such as where the app lives.
    pub forbid: Vec<String>,
    /// The settings of each product, by the name of its folder.
    pub products: BTreeMap<ProductName, ProductSettings>,
}

/// The file as TOML reads it, before the names of its products are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    unbuilt: Option<Release>,
    #[serde(default)]
    forbid: Vec<String>,
    #[serde(default, rename = "product")]
    products: BTreeMap<String, RawProduct>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductSettings {
    /// What the name of every class that a stylesheet of the product defines starts with.
    pub prefix: String,
    /// The name that the pages of the product show, when it is not the folder name with a
    /// capital. With none, the pages show that.
    pub title: Option<Title>,
    /// The files that `generate` writes in addition to the product's own, by the emitter that
    /// makes each. An app keeps its copy of `tokens.css` here, for one.
    pub copies: BTreeMap<Emitter, Vec<CopyPath>>,
}

/// A product's table as TOML reads it. The title is kept as the TOML value, so that a title that
/// is not text is refused with the name of the product, as the other faults are.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProduct {
    prefix: String,
    title: Option<toml::Value>,
    #[serde(default)]
    copies: BTreeMap<Emitter, Vec<CopyPath>>,
}

impl RawProduct {
    fn settle(self, product: &ProductName) -> Result<ProductSettings, Fault> {
        let title = self
            .title
            .map(read_title)
            .transpose()
            .map_err(|fault| Fault::Title {
                product: product.to_string(),
                fault,
            })?;
        Ok(ProductSettings {
            prefix: self.prefix,
            title,
            copies: self.copies,
        })
    }
}

fn read_title(value: toml::Value) -> Result<Title, TitleFault> {
    match value {
        toml::Value::String(text) => Title::parse(&text).map_err(TitleFault::Refused),
        other => Err(TitleFault::NotText(other.type_str())),
    }
}

/// The path of a copy: not empty, and relative to the design folder.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct CopyPath(PathBuf);

impl CopyPath {
    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

impl TryFrom<String> for CopyPath {
    type Error = String;

    fn try_from(text: String) -> Result<CopyPath, String> {
        let path = PathBuf::from(&text);
        if text.is_empty() || path.is_absolute() || path.has_root() {
            return Err(format!(
                "a copy is a path from the design folder, and {text:?} is not one"
            ));
        }
        Ok(CopyPath(path))
    }
}

/// What the file says about the release and nothing else. The rest is read by `Settings`, which
/// refuses a key it does not know, and a file drawn by a later release may hold one.
#[derive(Deserialize)]
struct Pin {
    unbuilt: Option<Release>,
}

impl Settings {
    /// Reads the text of a settings file for the release `running`. A file that names another
    /// release is refused for that, whatever else it holds.
    pub fn parse_for(text: &str, running: &str) -> Result<Settings, Fault> {
        let pin: Pin = toml::from_str(text).map_err(|error| Fault::Malformed(error.to_string()))?;
        match pin.unbuilt {
            Some(wanted) if wanted.to_string() != running => Err(Fault::Release {
                wanted,
                running: running.to_owned(),
            }),
            _ => Settings::parse(text),
        }
    }

    /// Reads the text of a settings file, whatever release it names.
    pub fn parse(text: &str) -> Result<Settings, Fault> {
        let file: File =
            toml::from_str(text).map_err(|error| Fault::Malformed(error.to_string()))?;
        if file.forbid.iter().any(String::is_empty) {
            return Err(Fault::EmptyName);
        }
        let named = file
            .products
            .into_iter()
            .map(|(name, product)| match ProductName::parse(&name) {
                Ok(name) => Ok((name, product)),
                Err(_) => Err(Fault::ProductName(name)),
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        if let Some(product) = named
            .iter()
            .find_map(|(product, one)| one.prefix.is_empty().then_some(product))
        {
            return Err(Fault::EmptyPrefix(product.to_string()));
        }
        let products = named
            .into_iter()
            .map(|(name, product)| product.settle(&name).map(|settled| (name, settled)))
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        Ok(Settings {
            unbuilt: file.unbuilt,
            forbid: file.forbid,
            products,
        })
    }

    /// Whether the folders that are products are the products that the settings name.
    pub fn agree_with(&self, products: &[String]) -> Result<(), Fault> {
        if let Some(product) = products
            .iter()
            .find(|product| !self.products.contains_key(product.as_str()))
        {
            return Err(Fault::NoEntry(product.clone()));
        }
        match self
            .products
            .keys()
            .find(|key| !products.iter().any(|product| product == key.as_str()))
        {
            Some(product) => Err(Fault::NoFolder(product.to_string())),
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
    /// The file names a release, and this program is another.
    Release {
        wanted: Release,
        running: String,
    },
    /// `generate` has no product to write for.
    NoProducts,
    /// A product whose name is not a folder name that this design uses.
    ProductName(String),
    /// The product whose title is not one line of text.
    Title {
        product: String,
        fault: TitleFault,
    },
}

/// What is wrong with the value of a product's `title`.
#[derive(Debug)]
pub enum TitleFault {
    /// The value is not a string. It holds the name of its TOML type.
    NotText(&'static str),
    /// The value is a string that is no title.
    Refused(TitleError),
}

impl fmt::Display for TitleFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TitleFault::NotText(kind) => {
                write!(f, "a title is text, and this one is a TOML {kind}")
            }
            TitleFault::Refused(error) => error.fmt(f),
        }
    }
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
            Fault::Release { wanted, running } => write!(
                f,
                "{file} draws this folder with unbuilt {wanted}, and this is unbuilt {running}. \
                 Install the release the file names: cargo install --git {REPOSITORY} --tag v{wanted} --locked"
            ),
            Fault::NoProducts => write!(
                f,
                "{file} has no [product.NAME], so `unbuilt generate` has nothing to write"
            ),
            Fault::ProductName(product) => write!(
                f,
                "{file} has [product.{product}], and {product} is not a folder name that this design uses, which is lower-case letters, digits and dashes"
            ),
            Fault::Title { product, fault } => write!(
                f,
                "{file} gives the product {product} a title that cannot be used, because {fault}"
            ),
        }
    }
}

impl std::error::Error for SettingsError {}

/// Reads the settings of the design folder `dir`, for the release that is running.
pub fn read(dir: &Path) -> Result<Settings, SettingsError> {
    let text = fs::read_to_string(dir.join(FILE))
        .map_err(|error| SettingsError::of(dir, Fault::Unreadable(error)))?;
    Settings::parse_for(&text, env!("CARGO_PKG_VERSION"))
        .map_err(|fault| SettingsError::of(dir, fault))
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
    fn a_product_name_that_is_not_one_folder_name_is_refused_before_a_path_is_built_from_it() {
        for name in ["../app", "a/b", "A", "Almanac_2", "", ".", "a b"] {
            assert_eq!(
                refused(&format!("[product.\"{name}\"]\nprefix = \"x-\"\n")),
                format!(
                    "d/unbuilt.toml has [product.{name}], and {name} is not a folder name that \
                     this design uses, which is lower-case letters, digits and dashes"
                ),
                "{name:?}"
            );
        }
        assert!(Settings::parse("[product.almanac-2]\nprefix = \"al-\"\n").is_ok());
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

    fn title_of(text: &str) -> Option<String> {
        let settings = Settings::parse(text).unwrap();
        settings.products["p"]
            .title
            .as_ref()
            .map(|title| title.as_str().to_owned())
    }

    #[test]
    fn a_product_has_no_title_unless_the_file_gives_one() {
        assert_eq!(title_of(FULL), None);
        assert_eq!(
            title_of("[product.p]\nprefix = \"p-\"\ntitle = \"ACME Web\"\n"),
            Some("ACME Web".to_owned())
        );
    }

    #[test]
    fn a_title_is_read_as_text_with_its_spaces_cut_and_its_escapes_and_markup_kept() {
        for (value, title) in [
            ("\"  ACME Web \"", "ACME Web"),
            ("'ACME \"Web\" \\ 2'", "ACME \"Web\" \\ 2"),
            ("\"A \\\"B\\\" \\\\ C\"", "A \"B\" \\ C"),
            ("\"Cats & <Dogs>\"", "Cats & <Dogs>"),
            ("\"\\u00e9\"", "é"),
            ("\"\"\"\nACME Web\n\"\"\"", "ACME Web"),
        ] {
            let text = format!("[product.p]\nprefix = \"p-\"\ntitle = {value}\n");
            assert_eq!(title_of(&text), Some(title.to_owned()), "{value}");
        }
    }

    #[test]
    fn a_title_that_is_no_title_is_refused_and_the_message_names_the_product_and_the_key() {
        let long = "x".repeat(81);
        for (value, why) in [
            (
                "\"\"".to_owned(),
                "a title is the name that the pages show, and this one is empty or only spaces",
            ),
            (
                "\"   \"".to_owned(),
                "a title is the name that the pages show, and this one is empty or only spaces",
            ),
            (
                "\"A\\nB\"".to_owned(),
                "a title is one line of text, and this one has a line break or another control character",
            ),
            (
                "\"\"\"\nA\nB\"\"\"".to_owned(),
                "a title is one line of text, and this one has a line break or another control character",
            ),
            (
                "\"A\\tB\"".to_owned(),
                "a title is one line of text, and this one has a line break or another control character",
            ),
            (
                format!("\"{long}\""),
                "a title is at most 80 characters, and this one has 81",
            ),
            (
                "3".to_owned(),
                "a title is text, and this one is a TOML integer",
            ),
            (
                "1.5".to_owned(),
                "a title is text, and this one is a TOML float",
            ),
            (
                "true".to_owned(),
                "a title is text, and this one is a TOML boolean",
            ),
            (
                "[\"ACME\"]".to_owned(),
                "a title is text, and this one is a TOML array",
            ),
            (
                "{ a = 1 }".to_owned(),
                "a title is text, and this one is a TOML table",
            ),
            (
                "1979-05-27".to_owned(),
                "a title is text, and this one is a TOML datetime",
            ),
        ] {
            let text = format!("[product.p]\nprefix = \"p-\"\ntitle = {value}\n");
            assert_eq!(
                refused(&text),
                format!(
                    "d/unbuilt.toml gives the product p a title that cannot be used, because {why}"
                ),
                "{value}"
            );
        }
    }

    #[test]
    fn the_product_whose_title_is_refused_is_the_one_that_is_named() {
        let text = "[product.p]\nprefix = \"p-\"\ntitle = \"P\"\n\n\
                    [product.q]\nprefix = \"q-\"\ntitle = \"\"\n";
        assert!(refused(text).starts_with("d/unbuilt.toml gives the product q a title"));
    }

    #[test]
    fn a_key_that_is_not_read_is_still_refused_in_a_product_with_a_title() {
        let message = refused("[product.p]\nprefix = \"p-\"\ntitle = \"P\"\ntitel = \"P\"\n");
        assert!(message.contains("unknown field `titel`"), "{message}");
        assert!(
            message.contains("`title`"),
            "the fields it reads are listed: {message}"
        );
    }

    fn copies_of(text: &str) -> BTreeMap<Emitter, Vec<String>> {
        Settings::parse(text).unwrap().products["p"]
            .copies
            .iter()
            .map(|(emitter, paths)| {
                let paths = paths
                    .iter()
                    .map(|path| path.as_path().display().to_string())
                    .collect();
                (*emitter, paths)
            })
            .collect()
    }

    #[test]
    fn a_product_has_no_copies_unless_the_file_names_them() {
        assert!(copies_of(FULL).is_empty());
    }

    #[test]
    fn a_copy_is_named_by_its_emitter_and_there_may_be_several() {
        let copies = copies_of(
            "[product.p]\nprefix = \"p-\"\n[product.p.copies]\n\
             css = [\"../app/src/tokens.css\", \"mirror/tokens.css\"]\n\
             themes = [\"../app/themes.css\"]\n\
             raw-page = [\"docs/raw.html\"]\n\
             semantic-page = []\n",
        );
        assert_eq!(
            copies,
            BTreeMap::from([
                (
                    Emitter::Css,
                    vec![
                        "../app/src/tokens.css".to_owned(),
                        "mirror/tokens.css".to_owned()
                    ]
                ),
                (Emitter::Themes, vec!["../app/themes.css".to_owned()]),
                (Emitter::RawPage, vec!["docs/raw.html".to_owned()]),
                (Emitter::SemanticPage, vec![]),
            ])
        );
    }

    #[test]
    fn every_emitter_of_the_command_line_names_a_copy_the_same_way() {
        use clap::ValueEnum;
        for emitter in Emitter::value_variants() {
            let name = emitter.to_possible_value().unwrap().get_name().to_owned();
            let text =
                format!("[product.p]\nprefix = \"p-\"\n[product.p.copies]\n{name} = [\"x\"]\n");
            assert_eq!(
                copies_of(&text),
                BTreeMap::from([(*emitter, vec!["x".to_owned()])]),
                "{name}"
            );
        }
    }

    #[test]
    fn a_copy_of_an_emitter_that_does_not_exist_is_refused_and_lists_the_ones_that_do() {
        let message = refused("[product.p]\nprefix = \"p-\"\n[product.p.copies]\nsass = [\"x\"]\n");
        assert!(
            message.starts_with("d/unbuilt.toml is not valid: "),
            "{message}"
        );
        assert!(message.contains("unknown variant `sass`"), "{message}");
        assert!(message.contains("`raw-page`"), "{message}");
    }

    #[test]
    fn a_copy_that_is_not_a_list_of_paths_from_the_folder_is_refused() {
        for (value, says) in [
            ("\"x.css\"", "invalid type"),
            ("[3]", "invalid type"),
            ("[\"\"]", "is not one"),
            ("[\"/etc/tokens.css\"]", "is not one"),
        ] {
            let message = refused(&format!(
                "[product.p]\nprefix = \"p-\"\n[product.p.copies]\ncss = {value}\n"
            ));
            assert!(
                message.starts_with("d/unbuilt.toml is not valid: "),
                "{value}: {message}"
            );
            assert!(message.contains(says), "{value}: {message}");
        }
    }

    #[test]
    fn a_file_may_name_no_release_or_one() {
        assert_eq!(Settings::parse("").unwrap().unbuilt, None);
        let settings = Settings::parse("unbuilt = \"0.3.0\"\n").unwrap();
        assert_eq!(settings.unbuilt, Some("0.3.0".parse().unwrap()));
    }

    #[test]
    fn a_release_that_is_not_three_numbers_is_refused() {
        for value in [
            "\"0.3\"",
            "\"v0.3.0\"",
            "\"^0.3.0\"",
            "\"0.3.0-rc.1\"",
            "\"\"",
            "3",
            "0.3",
        ] {
            let message = refused(&format!("unbuilt = {value}\n"));
            assert!(
                message.starts_with("d/unbuilt.toml is not valid: "),
                "{value}: {message}"
            );
        }
        assert!(refused("unbuilt = \"0.3\"\n").contains("is not a release"));
    }

    fn parsed_for(text: &str, running: &str) -> Result<Settings, String> {
        Settings::parse_for(text, running)
            .map_err(|fault| SettingsError::of(Path::new("d"), fault).to_string())
    }

    #[test]
    fn a_file_that_names_the_running_release_is_read() {
        assert!(parsed_for("unbuilt = \"0.3.0\"\n", "0.3.0").is_ok());
        assert!(parsed_for(FULL, "0.3.0").is_ok());
        assert!(parsed_for("unbuilt = \"0.3.0\"\n", "0.3.0-rc.1").is_err());
    }

    #[test]
    fn a_file_that_names_another_release_is_refused_with_both_and_the_way_to_install() {
        for running in ["0.2.0", "0.3.1", "1.3.0", "0.3.0-rc.1"] {
            let message = parsed_for("unbuilt = \"0.3.0\"\n", running).unwrap_err();
            assert_eq!(
                message,
                format!(
                    "d/unbuilt.toml draws this folder with unbuilt 0.3.0, and this is unbuilt {running}. \
                     Install the release the file names: cargo install --git https://github.com/khamutov/unbuilt --tag v0.3.0 --locked"
                )
            );
        }
    }

    #[test]
    fn the_release_is_judged_before_a_key_that_a_later_release_may_have_added() {
        let text = "unbuilt = \"0.4.0\"\nbogus = 1\n[product.p]\nprefix = \"p-\"\ncolour = 2\n";
        let message = parsed_for(text, "0.3.0").unwrap_err();
        assert!(
            message.contains("draws this folder with unbuilt 0.4.0"),
            "{message}"
        );
        let message = parsed_for(text, "0.4.0").unwrap_err();
        assert!(message.contains("unknown field"), "{message}");
    }

    #[test]
    fn a_file_that_is_not_toml_is_refused_the_same_way_whatever_the_release() {
        let message = parsed_for("unbuilt = [\n", "0.3.0").unwrap_err();
        assert!(
            message.starts_with("d/unbuilt.toml is not valid: "),
            "{message}"
        );
    }

    #[test]
    fn a_folder_that_names_the_release_of_this_program_is_read_and_another_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let name =
            |release: &str| fs::write(dir.path().join(FILE), format!("unbuilt = \"{release}\"\n"));
        name(env!("CARGO_PKG_VERSION")).unwrap();
        assert!(read(dir.path()).is_ok());
        name("999.0.0").unwrap();
        let error = read(dir.path()).unwrap_err();
        assert!(
            matches!(&error.fault, Fault::Release { wanted, running } if wanted.to_string() == "999.0.0" && running == env!("CARGO_PKG_VERSION")),
            "{error}"
        );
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
