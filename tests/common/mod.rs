#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub const BOARD: &str = r#"<!doctype html><html><body>
<section class="board-flow" id="running"><h2>Running</h2>
<iframe data-pin="light" src="../screens/demo-running.html#pin-light" width="1280" height="800"></iframe>
<iframe data-pin="dark" src="../screens/demo-running.html#pin-dark" width="1280" height="800"></iframe>
</section>
<section class="board-flow" id="idle"><h2>Idle</h2>
<iframe data-pin="light" src="../screens/demo-idle.html#pin-light" width="1280" height="800"></iframe>
</section></body></html>"#;

pub const OPEN: &str = concat!(
    r#"{"id":1,"status":"open","flow":"running","screen":"demo-running.html","width":1280,"#,
    r#""theme":"dark","x":120,"y":340,"target":"a.al-pool__link","target_text":"Open","#,
    r#""text":"Make the link bigger\nand blue","at":"2026-12-01T14:20:05Z","replies":[]}"#
);

pub const RESOLVED: &str = concat!(
    r#"{"id":2,"status":"resolved","flow":"idle","screen":null,"width":null,"theme":null,"#,
    r#""x":-4,"y":9,"target":"","target_text":"","text":"Old note","at":"2026-12-01T14:21:00Z","#,
    r#""replies":[{"at":"2026-12-01T15:00:00Z","by":"agent","text":"Done"}]}"#
);

/// The `unbuilt.toml` of a design folder with the one product `product`.
pub fn settings(product: &str) -> String {
    format!("forbid = [\"almanac/app\", \"../app\"]\n\n[product.{product}]\nprefix = \"al-\"\n")
}

/// A temporary folder that holds the design folder as `design/`, and room beside it for what a
/// request must never reach.
pub struct Tree {
    pub dir: TempDir,
}

impl Tree {
    /// The folder with everything in it, which holds the design folder.
    pub fn base(&self) -> &Path {
        self.dir.path()
    }

    /// The design folder.
    pub fn path(&self) -> PathBuf {
        self.dir.path().join("design")
    }

    pub fn put(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    pub fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path().join(relative)).unwrap()
    }

    pub fn exists(&self, relative: &str) -> bool {
        self.path().join(relative).exists()
    }
}

/// A design folder with two boards and one comment file with an open and a resolved comment.
pub fn tree() -> Tree {
    let tree = Tree {
        dir: tempfile::tempdir().unwrap(),
    };
    tree.put("unbuilt.toml", &settings("almanac"));
    tree.put("almanac/boards/demo.html", BOARD);
    tree.put("almanac/boards/other.html", BOARD);
    tree.put("almanac/screens/demo-running.html", "<p>screen</p>");
    tree.put("almanac/index.html", "<p>index</p>");
    tree.put(
        "almanac/comments/demo.jsonl",
        &format!("{OPEN}\n{RESOLVED}\n"),
    );
    tree
}

/// Every file under `root` with its bytes, so that a test can say that nothing changed.
pub fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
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
