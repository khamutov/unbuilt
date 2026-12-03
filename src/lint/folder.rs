//! The design folder as the rules read it: every page and every stylesheet read once, and the few
//! facts about the disk that a rule needs, such as where an address leads. This is the one place
//! of the check that touches the disk.

use super::css::{self, Block};
use super::page::{self, Address, Destination, Locate, Named, Page};
use super::problem::{Problem, Rule};
use super::text::{has_scheme, says_generated};
use crate::generate::chrome::{BOARDS, SCREENS};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// The script of a product, which sits at the root of the product and which only a board loads.
pub const BOARD_SCRIPT: &str = "board.js";

#[derive(Debug, Clone)]
pub struct Sheet {
    pub text: String,
    pub generated: bool,
    pub blocks: Vec<Block>,
    /// Each address in a `url()`, with the line of its declaration.
    pub urls: Vec<Address>,
}

/// A page of a folder that an index lists, by the path the folder walk gave and by its real path.
#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub real: PathBuf,
}

/// A folder of a product whose pages its index lists.
#[derive(Debug, Clone)]
pub struct Listing {
    /// The id of the section of the index that lists them.
    pub section: &'static str,
    /// What one of them is called.
    pub what: &'static str,
    /// The name of the folder.
    pub folder: &'static str,
    /// The real path of the folder, which may not exist.
    pub real: PathBuf,
    /// The pages in the folder, in name order, when it is one.
    pub pages: Vec<Entry>,
}

/// A folder under the design folder that has an `index.html`.
#[derive(Debug, Clone)]
pub struct Product {
    pub dir: PathBuf,
    pub index: PathBuf,
    /// The text of its `board.js`, when it has one.
    pub board_script: Option<String>,
    pub listings: Vec<Listing>,
}

impl Product {
    /// The name of the product's folder, which is the name that the settings know it by.
    pub fn name(&self) -> String {
        self.dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// What a page is for, by where it sits: `product/screens/x.html` draws the app, and
/// `product/boards/x.html` lays screens out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Screen,
    Board,
    Other,
}

#[derive(Debug)]
pub struct Folder {
    /// The real path of the design folder.
    pub root: PathBuf,
    pub pages: BTreeMap<PathBuf, Page>,
    pub sheets: BTreeMap<PathBuf, Sheet>,
    pub products: Vec<Product>,
    /// The custom properties that some stylesheet or page declares, by name.
    pub custom_properties: HashSet<String>,
}

impl Folder {
    /// The path from the design folder.
    pub fn relative<'a>(&self, path: &'a Path) -> &'a Path {
        path.strip_prefix(&self.root).unwrap_or(path)
    }

    pub fn kind(&self, path: &Path) -> Kind {
        let parts: Vec<Component> = self.relative(path).components().collect();
        match parts.as_slice() {
            [_, Component::Normal(folder), _] if *folder == SCREENS => Kind::Screen,
            [_, Component::Normal(folder), _] if *folder == BOARDS => Kind::Board,
            _ => Kind::Other,
        }
    }

    pub fn problem(
        &self,
        path: &Path,
        line: usize,
        rule: Rule,
        message: impl Into<String>,
    ) -> Problem {
        Problem {
            file: self.relative(path).to_owned(),
            line,
            rule,
            message: message.into(),
        }
    }

    /// The page at the path, where it is a page of the folder.
    pub fn page(&self, path: &Path) -> Option<&Page> {
        self.pages.get(path)
    }
}

#[derive(Debug)]
pub enum LoadError {
    NotAFolder(PathBuf),
    Read { path: PathBuf, error: io::Error },
    NotUtf8(PathBuf),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::NotAFolder(path) => write!(f, "{} is not a folder", path.display()),
            LoadError::Read { path, error } => {
                write!(f, "could not read {} ({error})", path.display())
            }
            LoadError::NotUtf8(path) => write!(f, "{} is not UTF-8 text", path.display()),
        }
    }
}

impl std::error::Error for LoadError {}

/// Reads every page and stylesheet under the folder.
pub fn load(dir: &Path) -> Result<Folder, LoadError> {
    let root = fs::canonicalize(dir)
        .ok()
        .filter(|root| root.is_dir())
        .ok_or_else(|| LoadError::NotAFolder(dir.to_owned()))?;
    let mut files = Vec::new();
    walk(&root, &mut files).map_err(|error| LoadError::Read {
        path: root.clone(),
        error,
    })?;
    let mut pages = BTreeMap::new();
    let mut sheets = BTreeMap::new();
    for path in files {
        let extension = path.extension().and_then(|e| e.to_str());
        if extension == Some("html") {
            let text = read_text(&path)?;
            let page = page::read(
                &text,
                &Disk {
                    root: &root,
                    file: &path,
                },
            );
            pages.insert(path, page);
        } else if extension == Some("css") {
            let text = read_text(&path)?;
            let disk = Disk {
                root: &root,
                file: &path,
            };
            let blocks = css::blocks(&text);
            let urls = css::declarations_of(&blocks)
                .into_iter()
                .flat_map(|declaration| {
                    css::urls(&declaration.value)
                        .into_iter()
                        .map(|address| Address {
                            destination: disk.destination(&address),
                            text: address,
                            line: declaration.line,
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
            sheets.insert(
                path,
                Sheet {
                    generated: says_generated(&text),
                    text,
                    blocks,
                    urls,
                },
            );
        }
    }
    let mut custom_properties = HashSet::new();
    for sheet in sheets.values() {
        custom_properties.extend(
            css::declarations_of(&sheet.blocks)
                .into_iter()
                .filter(|declaration| declaration.name.starts_with("--"))
                .map(|declaration| declaration.name.clone()),
        );
    }
    for page in pages.values() {
        custom_properties.extend(
            page.declarations
                .iter()
                .filter(|declaration| declaration.name.starts_with("--"))
                .map(|declaration| declaration.name.clone()),
        );
    }
    let products = products(&root)?;
    Ok(Folder {
        root,
        pages,
        sheets,
        products,
        custom_properties,
    })
}

/// Every `.html` and `.css` file under the folder. A folder that is a symlink is not followed.
fn walk(dir: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            walk(&path, found)?;
        } else if path.extension().is_some_and(|e| e == "html" || e == "css") && path.is_file() {
            found.push(path);
        }
    }
    Ok(())
}

fn read_text(path: &Path) -> Result<String, LoadError> {
    let bytes = fs::read(path).map_err(|error| LoadError::Read {
        path: path.to_owned(),
        error,
    })?;
    let text = String::from_utf8(bytes).map_err(|_| LoadError::NotUtf8(path.to_owned()))?;
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn products(root: &Path) -> Result<Vec<Product>, LoadError> {
    let read = |error| LoadError::Read {
        path: root.to_owned(),
        error,
    };
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)
        .map_err(read)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir() && path.join("index.html").is_file())
        .collect();
    dirs.sort();
    dirs.into_iter()
        .map(|dir| {
            let script = dir.join(BOARD_SCRIPT);
            Ok(Product {
                index: dir.join("index.html"),
                board_script: script.is_file().then(|| read_text(&script)).transpose()?,
                listings: [
                    ("components", "component", "components"),
                    ("screens", "board", BOARDS),
                ]
                .map(|(section, what, folder)| listing(&dir, section, what, folder))
                .into(),
                dir,
            })
        })
        .collect()
}

fn listing(dir: &Path, section: &'static str, what: &'static str, folder: &'static str) -> Listing {
    let path = dir.join(folder);
    let mut pages: Vec<Entry> = if path.is_dir() {
        fs::read_dir(&path)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|page| {
                        page.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.ends_with(".html"))
                    })
                    .map(|page| Entry {
                        real: resolve(&page),
                        path: page,
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    pages.sort_by(|a, b| a.path.cmp(&b.path));
    Listing {
        section,
        what,
        folder,
        real: resolve(&path),
        pages,
    }
}

/// The disk's answer to where an address leads, for the file that writes it.
struct Disk<'a> {
    root: &'a Path,
    file: &'a Path,
}

impl Locate for Disk<'_> {
    fn destination(&self, address: &str) -> Destination {
        if has_scheme(address) {
            return Destination::Elsewhere;
        }
        let path = address.split('#').next().unwrap_or_default();
        let target = if path.is_empty() {
            self.file.to_owned()
        } else {
            let path = path.split('?').next().unwrap_or_default();
            resolve(&self.file.parent().unwrap_or(self.root).join(path))
        };
        if !target.starts_with(self.root) {
            Destination::Outside
        } else if target.is_file() {
            Destination::File(target)
        } else {
            Destination::Missing
        }
    }

    fn named(&self, address: &str) -> Named {
        let path = address.split('#').next().unwrap_or_default();
        let real = resolve(&self.file.parent().unwrap_or(self.root).join(path));
        Named {
            is_file: real.is_file(),
            real,
        }
    }
}

/// A part of a path, as the resolution takes it.
enum Part {
    Root,
    Parent,
    Name(OsString),
}

fn parts(path: &Path) -> Vec<Part> {
    path.components()
        .filter_map(|component| match component {
            Component::Prefix(_) | Component::RootDir => Some(Part::Root),
            Component::CurDir => None,
            Component::ParentDir => Some(Part::Parent),
            Component::Normal(name) => Some(Part::Name(name.to_owned())),
        })
        .collect()
}

/// The path with each `..` taken and each symlink followed, as far as the path exists. Parts that
/// do not exist stay as they are, and a `..` after one takes it away again. A chain of links that
/// is too long ends where it is.
pub fn resolve(path: &Path) -> PathBuf {
    let mut resolved = PathBuf::new();
    let mut pending = parts(path);
    pending.reverse();
    let mut links = 0;
    while let Some(part) = pending.pop() {
        match part {
            Part::Root => resolved = PathBuf::from("/"),
            Part::Parent => {
                resolved.pop();
            }
            Part::Name(name) => {
                let candidate = resolved.join(&name);
                match fs::read_link(&candidate) {
                    Ok(target) if links < 40 => {
                        links += 1;
                        pending.extend(parts(&target).into_iter().rev());
                    }
                    _ => resolved = candidate,
                }
            }
        }
    }
    resolved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_path_is_resolved_through_links_and_dots_and_parts_that_are_not_there() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/b/f.html"), "").unwrap();
        symlink("a/b", root.join("link")).unwrap();
        symlink(root.join("a"), root.join("absolute")).unwrap();
        symlink("loop", root.join("loop")).unwrap();
        assert_eq!(resolve(&root.join("link/f.html")), root.join("a/b/f.html"));
        assert_eq!(resolve(&root.join("link/../f.html")), root.join("a/f.html"));
        assert_eq!(
            resolve(&root.join("absolute/b/./f.html")),
            root.join("a/b/f.html")
        );
        assert_eq!(resolve(&root.join("nope/../a")), root.join("a"));
        assert_eq!(
            resolve(&root.join("nope/deeper/x")),
            root.join("nope/deeper/x")
        );
        assert_eq!(
            resolve(&root.join("a/../../x")),
            root.parent().unwrap().join("x")
        );
        assert_eq!(resolve(Path::new("/../..")), Path::new("/"));
        assert_eq!(resolve(&root.join("loop")), root.join("loop"));
    }
}
