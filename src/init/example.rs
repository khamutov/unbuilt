//! The hand-written files of the example product, `examples/almanac/`, as the binary embeds them.
//!
//! The example is the source of what `unbuilt init` writes. `generate` writes the rest of a
//! product (the two token sheets, the two token pages, and the three files of the tool), so those
//! are not here, and the comment files that a reviewer pins are not either. The list is a static
//! table, so a file is added to the example and to the table together. A test reads the folder
//! and fails when the two differ.

/// A file of the example, by its path under the product's folder, with the text it holds.
#[derive(Debug, Clone, Copy)]
pub struct Embedded {
    pub path: &'static str,
    pub text: &'static str,
}

/// Each path is written once, and gives both the name and the file that `include_str!` reads.
macro_rules! embed {
    ($($path:literal),+ $(,)?) => {
        &[$(Embedded {
            path: $path,
            text: include_str!(concat!("../../examples/almanac/", $path)),
        }),+]
    };
}

/// The files, in the order that `init` reports them: the token source, then the layers from the
/// components up to the boards, then the index.
pub const FILES: &[Embedded] = embed![
    "almanac.tokens.json",
    "components/base.css",
    "components/button.css",
    "components/button.html",
    "components/day-row.css",
    "components/day-row.html",
    "components/note-field.css",
    "components/note-field.html",
    "components/top-bar.css",
    "components/top-bar.html",
    "screens/screen.css",
    "screens/day-open.html",
    "screens/month-empty.html",
    "screens/month-notes.html",
    "boards/day.html",
    "boards/month.html",
    "index.html",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::{Emitter, assets::Asset};
    use clap::ValueEnum;
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    fn example() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/almanac")
    }

    /// Every file under `folder`, by its path from `root` with `/` between the folders.
    fn files_under(root: &Path, folder: &Path, found: &mut BTreeSet<String>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files_under(root, &path, found);
            } else {
                let relative = path.strip_prefix(root).unwrap();
                let parts: Vec<_> = relative
                    .components()
                    .map(|part| part.as_os_str().to_str().unwrap())
                    .collect();
                found.insert(parts.join("/"));
            }
        }
    }

    /// What `generate` writes at the root of a product, which no one writes by hand.
    fn generated() -> BTreeSet<String> {
        let sheets = Emitter::value_variants().iter().map(|e| e.file());
        let tool = Asset::ALL.iter().map(|asset| asset.file());
        sheets.chain(tool).map(str::to_owned).collect()
    }

    /// The files of the example that a person wrote: all but the generated ones and the review
    /// comments, which belong to the example's own boards.
    fn hand_written() -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        files_under(&example(), &example(), &mut found);
        let generated = generated();
        found
            .into_iter()
            .filter(|path| !generated.contains(path) && !path.starts_with("comments/"))
            .collect()
    }

    #[test]
    fn the_table_holds_every_hand_written_file_of_the_example_and_no_other() {
        let listed: BTreeSet<String> = FILES.iter().map(|file| file.path.to_owned()).collect();
        let written = hand_written();
        let missing: Vec<_> = written.difference(&listed).collect();
        let gone: Vec<_> = listed.difference(&written).collect();
        assert!(
            missing.is_empty() && gone.is_empty(),
            "examples/almanac has {missing:?} that src/init/example.rs does not list, and the \
             list names {gone:?} that the example does not have"
        );
    }

    #[test]
    fn the_table_names_each_file_once_and_holds_the_text_that_is_on_disk() {
        let listed: BTreeSet<&str> = FILES.iter().map(|file| file.path).collect();
        assert_eq!(listed.len(), FILES.len(), "a path is listed twice");
        for file in FILES {
            let on_disk = fs::read_to_string(example().join(file.path)).unwrap();
            assert_eq!(file.text, on_disk, "{}", file.path);
        }
    }

    #[test]
    fn the_generated_files_are_the_seven_that_generate_writes() {
        let names: Vec<_> = generated().into_iter().collect();
        assert_eq!(
            names,
            [
                "board.css",
                "board.js",
                "raw.html",
                "semantic.html",
                "site.css",
                "themes.css",
                "tokens.css"
            ]
        );
    }
}
