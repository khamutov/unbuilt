//! `unbuilt init DIR PRODUCT`: start a product in a design folder from the example.
//!
//! The binary embeds the hand-written files of `examples/almanac/` (`example`). `init` writes them
//! under `DIR/PRODUCT` with the example's names changed to the product's (`rename`), then does what
//! `unbuilt generate DIR` does for that one product, so the folder is complete. It names the
//! product in `DIR/unbuilt.toml`, which it makes when there is none and otherwise extends at its
//! end without touching a byte of it.
//!
//! A run has two parts, as `generate` has. `plan` reads the disk and decides everything, and
//! refuses with nothing written. `apply` writes. The product's folder is new, so no file is ever
//! overwritten, and the settings file is the last write, so that a run that stops earlier has not
//! changed a file that was there.

pub mod example;
pub mod prefix;
pub mod rename;

use crate::folder;
use crate::generate::{self, Outcome, Planned, Request};
use crate::names::ProductName;
use crate::settings::{self, Fault, ProductSettings, Settings, SettingsError};
use prefix::Prefix;
use rename::Renaming;
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The release that `unbuilt.toml` names when `init` makes it, and that an existing file may name.
const RELEASE: &str = env!("CARGO_PKG_VERSION");

/// What `init` will write, decided from the disk. Nothing is written yet.
#[derive(Debug)]
pub struct Plan {
    /// The hand-written files of the product, with their paths as a report shows them.
    files: Vec<Planned>,
    /// What `generate` is asked for this one product, after the files are in place.
    request: Request,
    settings: Edit,
}

/// What happens to `unbuilt.toml`.
#[derive(Debug)]
enum Edit {
    /// There is none, and this is the text of a new one.
    Create { path: PathBuf, text: String },
    /// There is one, and this is the text that follows its last byte.
    Append { path: PathBuf, text: String },
}

/// Why `init` writes nothing.
#[derive(Debug)]
pub enum Refused {
    /// The design folder is a file.
    NotAFolder(PathBuf),
    /// The product's folder, or a file or link of that name, is there already.
    Exists(PathBuf),
    /// `unbuilt.toml` cannot be read, is not valid, or names another release.
    Settings(SettingsError),
    /// `unbuilt.toml` has an entry for the product already.
    HasProduct { file: PathBuf, product: ProductName },
    /// Another product of `unbuilt.toml` has the prefix already.
    PrefixTaken {
        file: PathBuf,
        prefix: Prefix,
        by: ProductName,
    },
    /// A table at the end of `unbuilt.toml` would not be read as the product's.
    NotAppendable {
        file: PathBuf,
        product: ProductName,
        prefix: Prefix,
        why: String,
    },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::NotAFolder(dir) => write!(f, "{} is not a folder", dir.display()),
            Refused::Exists(path) => write!(
                f,
                "{} is there already, and `unbuilt init` never overwrites. Choose another product \
                 name, or move that one away",
                path.display()
            ),
            Refused::Settings(error) => error.fmt(f),
            Refused::HasProduct { file, product } => write!(
                f,
                "{} has [product.{product}] already, and `unbuilt init` never overwrites. Choose \
                 another product name",
                file.display()
            ),
            Refused::PrefixTaken { file, prefix, by } => write!(
                f,
                "{} gives the prefix {prefix} to the product {by} already, and two products \
                 with one prefix could define one class twice. Give another with --prefix",
                file.display()
            ),
            Refused::NotAppendable {
                file,
                product,
                prefix,
                why,
            } => write!(
                f,
                "`unbuilt init` cannot add [product.{product}] at the end of {}, so it leaves the \
                 file as it is ({why}). Add the table by hand: [product.{product}] with the key \
                 prefix = \"{prefix}\"",
                file.display()
            ),
        }
    }
}

impl std::error::Error for Refused {}

/// A run that stopped after it wrote some files.
#[derive(Debug)]
pub struct Interrupted {
    /// The files that were written, in the order they were, which are still there.
    pub written: Vec<PathBuf>,
    pub failure: generate::Failure,
}

/// Reads the disk and decides what `init` writes for `product` in the design folder `dir`, or why
/// it writes nothing.
pub fn plan(dir: &Path, product: &ProductName, prefix: &Prefix) -> Result<Plan, Refused> {
    if fs::metadata(dir).is_ok_and(|meta| !meta.is_dir()) {
        return Err(Refused::NotAFolder(dir.to_path_buf()));
    }
    let base = folder::base(dir);
    let product_folder = base.join(product.as_str());
    if fs::symlink_metadata(&product_folder).is_ok() {
        return Err(Refused::Exists(product_folder));
    }
    let settings = settings_edit(dir, &base, product, prefix)?;
    let renaming = Renaming::new(product, prefix);
    let files = example::FILES
        .iter()
        .map(|file| Planned {
            path: product_folder.join(renaming.apply(file.path)),
            bytes: renaming.apply(file.text).into_bytes(),
        })
        .collect();
    let request = folder::request(&base, product, &new_product(prefix));
    Ok(Plan {
        files,
        request,
        settings,
    })
}

fn new_product(prefix: &Prefix) -> ProductSettings {
    ProductSettings {
        prefix: prefix.to_string(),
        copies: BTreeMap::new(),
    }
}

/// The table that names the product in `unbuilt.toml`.
fn table(product: &ProductName, prefix: &Prefix) -> String {
    format!("[product.{product}]\nprefix = \"{prefix}\"\n")
}

/// A new `unbuilt.toml`. It names this release, so that every contributor runs the one that drew
/// the folder, and it forbids nothing yet, because the path of the app is not known here.
fn starting_file(product: &ProductName, prefix: &Prefix) -> String {
    format!(
        "unbuilt = \"{RELEASE}\"\n\
         # Text that no page or stylesheet may hold, such as the path of the app.\n\
         forbid = []\n\n{}",
        table(product, prefix)
    )
}

/// What to write after the last byte of `existing` so that `table` follows a blank line.
fn addition(existing: &str, table: &str) -> String {
    let newlines = existing.bytes().rev().take_while(|b| *b == b'\n').count();
    let gap = if existing.is_empty() {
        0
    } else {
        2usize.saturating_sub(newlines)
    };
    format!("{}{table}", "\n".repeat(gap))
}

fn settings_edit(
    dir: &Path,
    base: &Path,
    product: &ProductName,
    prefix: &Prefix,
) -> Result<Edit, Refused> {
    let path = base.join(settings::FILE);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(Edit::Create {
                path,
                text: starting_file(product, prefix),
            });
        }
        Err(error) => {
            let fault = Fault::Unreadable(error);
            return Err(Refused::Settings(SettingsError::of(dir, fault)));
        }
    };
    let file = dir.join(settings::FILE);
    let mut wanted = Settings::parse_for(&text, RELEASE)
        .map_err(|fault| Refused::Settings(SettingsError::of(dir, fault)))?;
    if wanted.products.contains_key(product.as_str()) {
        return Err(Refused::HasProduct {
            file,
            product: product.clone(),
        });
    }
    let taken = wanted
        .products
        .iter()
        .find(|(_, other)| other.prefix == prefix.as_str());
    if let Some((by, _)) = taken {
        return Err(Refused::PrefixTaken {
            file,
            prefix: prefix.clone(),
            by: by.clone(),
        });
    }
    wanted.products.insert(product.clone(), new_product(prefix));
    let added = addition(&text, &table(product, prefix));
    let why = match Settings::parse(&format!("{text}{added}")) {
        Ok(after) if after == wanted => {
            return Ok(Edit::Append { path, text: added });
        }
        Ok(_) => "the table would not read as a new product".to_owned(),
        Err(fault) => SettingsError::of(dir, fault).to_string(),
    };
    Err(Refused::NotAppendable {
        file,
        product: product.clone(),
        prefix: prefix.clone(),
        why,
    })
}

/// Writes what `plan` decided and returns the files it wrote, in order. A run that stops says
/// which files it had written.
pub fn apply(plan: &Plan) -> Result<Vec<PathBuf>, Interrupted> {
    let mut written = Vec::new();
    match write(plan, &mut written) {
        Ok(()) => Ok(written),
        Err(failure) => Err(Interrupted { written, failure }),
    }
}

fn write(plan: &Plan, written: &mut Vec<PathBuf>) -> Result<(), generate::Failure> {
    write_new(&plan.files, &mut put_new, written)?;
    let generated = generate::plan_all(std::slice::from_ref(&plan.request))?;
    let mut done = Vec::new();
    let settled = generate::settle_into(&generated, true, &mut done);
    for (path, outcome) in done {
        if outcome == Outcome::Wrote && !written.contains(&path) {
            written.push(path);
        }
    }
    settled?;
    let (path, result) = match &plan.settings {
        Edit::Create { path, text } => (path, put_new(path, text.as_bytes())),
        Edit::Append { path, text } => (path, append(path, text.as_bytes())),
    };
    result.map_err(|error| generate::Failure::Write {
        path: path.clone(),
        error,
    })?;
    written.push(path.clone());
    Ok(())
}

/// Writes each file with `put`, and keeps in `written` the ones that were. It stops at the first
/// file that `put` cannot write.
fn write_new(
    files: &[Planned],
    put: &mut dyn FnMut(&Path, &[u8]) -> io::Result<()>,
    written: &mut Vec<PathBuf>,
) -> Result<(), generate::Failure> {
    for file in files {
        put(&file.path, &file.bytes).map_err(|error| generate::Failure::Write {
            path: file.path.clone(),
            error,
        })?;
        written.push(file.path.clone());
    }
    Ok(())
}

/// Makes a file that is not there, and its folders. A file that is there stays as it is.
fn put_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder)?;
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(bytes)
}

/// Adds to the end of a file that is there.
fn append(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::OpenOptions::new()
        .append(true)
        .open(path)?
        .write_all(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::chrome;

    fn product(text: &str) -> ProductName {
        ProductName::parse(text).unwrap()
    }

    fn prefix(text: &str) -> Prefix {
        Prefix::parse(text).unwrap()
    }

    fn plan_in(dir: &Path, name: &str, pre: &str) -> Result<Plan, Refused> {
        plan(dir, &product(name), &prefix(pre))
    }

    #[test]
    fn the_product_is_planned_under_its_folder_with_its_name_in_the_path_of_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let plan = plan_in(&dir.path().join("d"), "acme", "ac-").unwrap();
        let shown: Vec<String> = plan
            .files
            .iter()
            .map(|file| {
                let relative = file.path.strip_prefix(dir.path()).unwrap();
                relative.display().to_string()
            })
            .collect();
        assert_eq!(shown.len(), example::FILES.len());
        assert_eq!(shown[0], "d/acme/acme.tokens.json");
        assert!(shown.contains(&"d/acme/components/button.css".to_owned()));
        assert!(shown.contains(&"d/acme/index.html".to_owned()));
        assert!(
            shown.iter().all(|path| !path.contains("almanac")),
            "{shown:?}"
        );
    }

    #[test]
    fn a_new_settings_file_names_this_release_forbids_nothing_and_names_the_product() {
        let text = starting_file(&product("acme"), &prefix("ac-"));
        let settings = Settings::parse_for(&text, RELEASE).unwrap();
        assert_eq!(
            settings.unbuilt.map(|r| r.to_string()).as_deref(),
            Some(RELEASE)
        );
        assert!(settings.forbid.is_empty());
        assert_eq!(settings.products.len(), 1);
        assert_eq!(settings.products["acme"], new_product(&prefix("ac-")));
        assert_eq!(
            text,
            format!(
                "unbuilt = \"{RELEASE}\"\n\
                 # Text that no page or stylesheet may hold, such as the path of the app.\n\
                 forbid = []\n\n[product.acme]\nprefix = \"ac-\"\n"
            )
        );
    }

    #[test]
    fn a_table_follows_a_blank_line_whatever_the_file_ended_with() {
        let t = "[product.a]\nprefix = \"a-\"\n";
        for (existing, added) in [
            ("", t.to_owned()),
            ("x = 1", format!("\n\n{t}")),
            ("x = 1\n", format!("\n{t}")),
            ("x = 1\n\n", t.to_owned()),
            ("x = 1\n\n\n", t.to_owned()),
            ("x = 1 # c", format!("\n\n{t}")),
        ] {
            assert_eq!(addition(existing, t), added, "{existing:?}");
        }
    }

    #[test]
    fn a_table_is_added_at_the_end_and_the_file_before_it_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let before = "# mine\nforbid = [\"../app\"]\n\n[product.p]\nprefix = \"p-\"\n";
        fs::write(dir.path().join(settings::FILE), before).unwrap();
        let plan = plan_in(dir.path(), "acme", "ac-").unwrap();
        let Edit::Append { text, .. } = &plan.settings else {
            panic!("{:?}", plan.settings);
        };
        assert_eq!(text, "\n[product.acme]\nprefix = \"ac-\"\n");
    }

    #[test]
    fn a_file_that_cannot_take_a_table_at_its_end_is_refused_with_the_table_to_write() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(settings::FILE),
            "product = { p = { prefix = \"p-\" } }\n",
        )
        .unwrap();
        let refused = plan_in(dir.path(), "acme", "ac-").unwrap_err();
        assert!(
            matches!(refused, Refused::NotAppendable { .. }),
            "{refused}"
        );
        let message = refused.to_string();
        assert!(message.starts_with("`unbuilt init` cannot add [product.acme] at the end of "));
        assert!(
            message.ends_with("[product.acme] with the key prefix = \"ac-\""),
            "{message}"
        );
    }

    #[test]
    fn the_refusals_say_what_is_wrong_and_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("acme")).unwrap();
        let message = plan_in(root, "acme", "ac-").unwrap_err().to_string();
        assert_eq!(
            message,
            format!(
                "{}/acme is there already, and `unbuilt init` never overwrites. Choose another \
                 product name, or move that one away",
                root.display()
            )
        );
        fs::write(
            root.join(settings::FILE),
            "[product.acme-old]\nprefix = \"ao-\"\n",
        )
        .unwrap();
        let message = plan_in(root, "acme-old", "ao-").unwrap_err().to_string();
        assert_eq!(
            message,
            format!(
                "{}/unbuilt.toml has [product.acme-old] already, and `unbuilt init` never \
                 overwrites. Choose another product name",
                root.display()
            )
        );
        let file = root.join("file");
        fs::write(&file, "").unwrap();
        let message = plan_in(&file, "acme", "ac-").unwrap_err().to_string();
        assert_eq!(message, format!("{} is not a folder", file.display()));
    }

    #[test]
    fn a_settings_file_that_names_another_release_is_refused_before_anything_else_in_it() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(settings::FILE),
            "unbuilt = \"0.0.1\"\nbogus = 1\n",
        )
        .unwrap();
        let message = plan_in(dir.path(), "acme", "ac-").unwrap_err().to_string();
        assert!(
            message.contains("draws this folder with unbuilt 0.0.1"),
            "{message}"
        );
        assert!(
            message.contains(&format!("and this is unbuilt {RELEASE}")),
            "{message}"
        );
    }

    #[test]
    fn a_link_where_the_product_would_go_counts_as_something_there() {
        #[cfg(unix)]
        {
            let dir = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(dir.path().join("nowhere"), dir.path().join("acme"))
                .unwrap();
            let refused = plan_in(dir.path(), "acme", "ac-").unwrap_err();
            assert!(matches!(refused, Refused::Exists(_)), "{refused}");
        }
    }

    #[test]
    fn a_file_is_written_only_where_none_is() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a/b/c.txt");
        put_new(&path, b"first").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first");
        let error = put_new(&path, b"second").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"first");
    }

    #[test]
    fn a_write_that_fails_says_which_files_were_written_before_it() {
        let files: Vec<Planned> = ["a", "b", "c", "d"]
            .iter()
            .map(|name| Planned {
                path: PathBuf::from(name),
                bytes: Vec::new(),
            })
            .collect();
        let mut seen = Vec::new();
        let mut put = |path: &Path, _: &[u8]| {
            if path == Path::new("c") {
                Err(io::Error::other("disk full"))
            } else {
                seen.push(path.to_path_buf());
                Ok(())
            }
        };
        let mut written = Vec::new();
        let failure = write_new(&files, &mut put, &mut written).unwrap_err();
        assert_eq!(written, [PathBuf::from("a"), PathBuf::from("b")]);
        assert_eq!(failure.to_string(), "could not write c (disk full)");
        assert_eq!(seen, written, "d was not tried");
    }

    #[test]
    fn the_header_of_an_embedded_page_does_not_change_what_is_written() {
        let plain = tempfile::tempdir().unwrap();
        let blank = tempfile::tempdir().unwrap();
        let mut stripped = 0;
        for (dir, strip) in [(plain.path(), false), (blank.path(), true)] {
            let mut plan = plan_in(&dir.join("d"), "acme", "ac-").unwrap();
            if strip {
                for file in &mut plan.files {
                    let text = String::from_utf8(file.bytes.clone()).unwrap();
                    let stale = format!("{}\n<p>stale</p>\n{}", chrome::BEGIN, chrome::END);
                    if let Some(without) = chrome::stamp(&text, &stale) {
                        stripped += 1;
                        file.bytes = without.into_bytes();
                    }
                }
            }
            apply(&plan).unwrap();
        }
        assert!(stripped >= 7, "{stripped} pages had a header to strip");
        assert_eq!(tree(plain.path()), tree(blank.path()));
    }

    /// Every file under `root` with its bytes.
    fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
        fn walk(root: &Path, folder: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, into);
                } else {
                    let name = path.strip_prefix(root).unwrap().display().to_string();
                    into.insert(name, fs::read(&path).unwrap());
                }
            }
        }
        let mut files = BTreeMap::new();
        walk(root, root, &mut files);
        files
    }
}
