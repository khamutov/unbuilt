//! Where a board's files are. A path is built from names that were checked, under a root that was
//! resolved once, and a symlink on the way to a board or to its comments is refused.

use crate::names::{BoardName, ProductName, ScreenFile};
use crate::refusal::Refusal;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The design folder, resolved to the real path it has.
#[derive(Debug, Clone)]
pub struct Design {
    root: PathBuf,
}

/// The two files of a board: its page, which must exist, and its comments, which may not.
#[derive(Debug, Clone)]
pub struct Place {
    pub product: ProductName,
    pub board: BoardName,
    pub page: PathBuf,
    pub file: PathBuf,
}

/// A `.jsonl` file in a `comments` folder, by the names its path holds. They are not checked: a
/// check wants to see a file whose name is wrong too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub product: String,
    pub board: String,
}

impl Design {
    pub fn open(dir: &Path) -> io::Result<Design> {
        let root = fs::canonicalize(dir)?;
        if !root.is_dir() {
            return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a folder"));
        }
        Ok(Design { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `<root>/<product>/boards/<board>.html` and `<root>/<product>/comments/<board>.jsonl`.
    pub fn place(&self, product: &ProductName, board: &BoardName) -> Result<Place, Refusal> {
        let folder = self.root.join(product.as_str());
        let page = folder.join("boards").join(format!("{board}.html"));
        let comments = folder.join("comments");
        let file = comments.join(format!("{board}.jsonl"));
        if !page.is_file() {
            return Err(Refusal::not_found("there is no such board"));
        }
        let lead_out = |path: &Path| path.symlink_metadata().is_ok() && !is_real(path);
        if !is_real(&page) || lead_out(&comments) || lead_out(&file) {
            return Err(Refusal::invalid(
                "a symlink on the way to the board or its comments leads somewhere else, and this \
                 design follows none",
            ));
        }
        if file.symlink_metadata().is_ok_and(|meta| !meta.is_file()) {
            return Err(Refusal::invalid("the comment file is not a file"));
        }
        Ok(Place {
            product: product.clone(),
            board: board.clone(),
            page,
            file,
        })
    }

    /// `<root>/<product>/screens/<screen>`, which must be a file that no symlink leads to.
    pub fn screen(&self, product: &ProductName, screen: &ScreenFile) -> Result<PathBuf, Refusal> {
        let path = self
            .root
            .join(product.as_str())
            .join("screens")
            .join(screen.as_str());
        if !path.is_file() {
            return Err(Refusal::not_found("there is no such screen"));
        }
        if !is_real(&path) {
            return Err(Refusal::invalid(
                "a symlink on the way to the screen leads somewhere else, and this design \
                 follows none",
            ));
        }
        Ok(path)
    }

    /// Every `<product>/comments/<board>.jsonl`, in name order. A folder or a file that is a
    /// symlink, or whose name starts with a dot, is not one.
    pub fn comment_files(&self) -> io::Result<Vec<Found>> {
        let mut found = Vec::new();
        for product in sorted_entries(&self.root)? {
            let Some(product_name) = visible(&product) else {
                continue;
            };
            let comments = product.path().join("comments");
            if !product.file_type()?.is_dir() || !comments.is_dir() {
                continue;
            }
            for file in sorted_entries(&comments)? {
                let name = file.file_name().to_string_lossy().into_owned();
                if let Some(stem) = name.strip_suffix(".jsonl").filter(|s| !s.starts_with('.'))
                    && file.file_type()?.is_file()
                {
                    found.push(Found {
                        product: product_name.clone(),
                        board: stem.to_owned(),
                    });
                }
            }
        }
        Ok(found)
    }
}

fn sorted_entries(folder: &Path) -> io::Result<Vec<fs::DirEntry>> {
    let mut entries = fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    Ok(entries)
}

fn visible(entry: &fs::DirEntry) -> Option<String> {
    let name = entry.file_name().to_string_lossy().into_owned();
    (!name.starts_with('.')).then_some(name)
}

/// The path is its own real path: no part of it, under a root that is already real, is a symlink.
fn is_real(path: &Path) -> bool {
    fs::canonicalize(path).is_ok_and(|real| real == path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn tree() -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        let boards = dir.path().join("almanac/boards");
        fs::create_dir_all(&boards).unwrap();
        fs::write(boards.join("one.html"), "<html></html>").unwrap();
        dir
    }

    fn names(product: &str, board: &str) -> (ProductName, BoardName) {
        (
            ProductName::parse(product).unwrap(),
            BoardName::parse(board).unwrap(),
        )
    }

    #[test]
    fn a_place_is_built_inside_the_product_from_checked_names() {
        let dir = tree();
        let design = Design::open(dir.path()).unwrap();
        let (product, board) = names("almanac", "one");
        let place = design.place(&product, &board).unwrap();
        assert_eq!(place.page, design.root().join("almanac/boards/one.html"));
        assert_eq!(place.file, design.root().join("almanac/comments/one.jsonl"));
    }

    #[test]
    fn a_board_that_is_not_there_is_not_found() {
        let dir = tree();
        let design = Design::open(dir.path()).unwrap();
        for (product, board) in [("almanac", "two"), ("other", "one")] {
            let (product, board) = names(product, board);
            assert!(matches!(
                design.place(&product, &board),
                Err(Refusal::NotFound(_))
            ));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_that_leads_out_is_refused_whether_it_is_the_page_the_folder_or_the_file() {
        use std::os::unix::fs::symlink;
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("one.html"), "x").unwrap();
        fs::write(outside.path().join("one.jsonl"), "").unwrap();
        let (product, board) = names("almanac", "one");

        let dir = tree();
        let comments = dir.path().join("almanac/comments");
        symlink(outside.path(), &comments).unwrap();
        let design = Design::open(dir.path()).unwrap();
        assert!(matches!(
            design.place(&product, &board),
            Err(Refusal::Invalid(_))
        ));

        let dir = tree();
        fs::create_dir(dir.path().join("almanac/comments")).unwrap();
        symlink(
            outside.path().join("one.jsonl"),
            dir.path().join("almanac/comments/one.jsonl"),
        )
        .unwrap();
        let design = Design::open(dir.path()).unwrap();
        assert!(matches!(
            design.place(&product, &board),
            Err(Refusal::Invalid(_))
        ));

        let dir = tree();
        let page = dir.path().join("almanac/boards/one.html");
        fs::remove_file(&page).unwrap();
        symlink(outside.path().join("one.html"), &page).unwrap();
        let design = Design::open(dir.path()).unwrap();
        assert!(matches!(
            design.place(&product, &board),
            Err(Refusal::Invalid(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_that_stays_inside_is_refused_too() {
        use std::os::unix::fs::symlink;
        let dir = tree();
        fs::create_dir(dir.path().join("almanac/real")).unwrap();
        symlink("real", dir.path().join("almanac/comments")).unwrap();
        let design = Design::open(dir.path()).unwrap();
        let (product, board) = names("almanac", "one");
        assert!(matches!(
            design.place(&product, &board),
            Err(Refusal::Invalid(_))
        ));
    }

    #[test]
    fn the_comment_files_are_every_jsonl_in_a_comments_folder_in_name_order() {
        let dir = tree();
        for (folder, file) in [
            ("almanac/comments", "b.jsonl"),
            ("almanac/comments", "a.jsonl"),
            ("almanac/comments", "a.txt"),
            ("almanac/comments", ".a.jsonl.1-2.tmp"),
            ("almanac/comments", ".hidden.jsonl"),
            ("zeta/comments", "z.jsonl"),
            (".git/comments", "g.jsonl"),
            ("almanac/boards", "x.jsonl"),
        ] {
            fs::create_dir_all(dir.path().join(folder)).unwrap();
            fs::write(dir.path().join(folder).join(file), "").unwrap();
        }
        let design = Design::open(dir.path()).unwrap();
        let found: Vec<String> = design
            .comment_files()
            .unwrap()
            .into_iter()
            .map(|f| format!("{}/{}", f.product, f.board))
            .collect();
        assert_eq!(found, ["almanac/a", "almanac/b", "zeta/z"]);
    }
}
