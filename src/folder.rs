//! What `unbuilt generate DIR` does with a design folder: for each product that `unbuilt.toml`
//! names, the request that the long form of the command would be given.
//!
//! The names are fixed, because the pages of the tool link them. A product `almanac` has its token
//! source at `almanac/almanac.tokens.json`, each emitter writes the file that `Emitter::file`
//! names beside it, and the product's folder is the one whose pages get the header. A copy that
//! the settings name is one more output of its emitter.

use crate::generate::{Emitter, Request};
use crate::names::ProductName;
use crate::settings::{Fault, Settings};
use clap::ValueEnum;
use std::path::{Path, PathBuf};

/// The requests of every product of the design folder `dir`, in the order of the products' names.
/// A path is `dir` joined to the name, so that a report says where a file is from where the person
/// stands, and a `dir` of `.` adds nothing to it.
pub fn requests(dir: &Path, settings: &Settings) -> Result<Vec<Request>, Fault> {
    if settings.products.is_empty() {
        return Err(Fault::NoProducts);
    }
    let base = if dir == Path::new(".") {
        PathBuf::new()
    } else {
        dir.to_path_buf()
    };
    let mut requests = Vec::new();
    for (name, product) in &settings.products {
        ProductName::parse(name).map_err(|_| Fault::ProductName(name.clone()))?;
        let folder = base.join(name);
        let source = format!("{name}.tokens.json");
        let own = Emitter::value_variants()
            .iter()
            .map(|emitter| (*emitter, folder.join(emitter.file())));
        let copies = product.copies.iter().flat_map(|(emitter, paths)| {
            paths
                .iter()
                .map(|path| (*emitter, base.join(path.as_path())))
        });
        requests.push(Request {
            source: folder.join(&source),
            named_as: Some(Path::new(name).join(&source)),
            outputs: own.chain(copies).collect(),
            chrome: vec![folder],
        });
    }
    Ok(requests)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(text: &str) -> Settings {
        Settings::parse(text).unwrap()
    }

    fn paths(request: &Request) -> Vec<(Emitter, String)> {
        request
            .outputs
            .iter()
            .map(|(emitter, path)| (*emitter, path.display().to_string()))
            .collect()
    }

    #[test]
    fn a_product_reads_its_source_and_writes_a_file_for_each_emitter_beside_it() {
        let found = requests(
            Path::new("design"),
            &settings("[product.almanac]\nprefix = \"al-\"\n"),
        )
        .unwrap();
        assert_eq!(found.len(), 1);
        let request = &found[0];
        assert_eq!(
            request.source,
            Path::new("design/almanac/almanac.tokens.json")
        );
        assert_eq!(
            request.named_as.as_deref(),
            Some(Path::new("almanac/almanac.tokens.json"))
        );
        assert_eq!(
            paths(request),
            [
                (Emitter::Css, "design/almanac/tokens.css".to_owned()),
                (Emitter::Themes, "design/almanac/themes.css".to_owned()),
                (Emitter::RawPage, "design/almanac/raw.html".to_owned()),
                (
                    Emitter::SemanticPage,
                    "design/almanac/semantic.html".to_owned()
                ),
            ]
        );
        assert_eq!(request.chrome, [PathBuf::from("design/almanac")]);
    }

    #[test]
    fn the_folder_dot_adds_nothing_to_a_path() {
        let found = requests(
            Path::new("."),
            &settings("[product.almanac]\nprefix = \"al-\"\n[product.almanac.copies]\ncss = [\"../app/tokens.css\"]\n"),
        )
        .unwrap();
        assert_eq!(found[0].source, Path::new("almanac/almanac.tokens.json"));
        assert_eq!(found[0].chrome, [PathBuf::from("almanac")]);
        assert_eq!(
            paths(&found[0])[4],
            (Emitter::Css, "../app/tokens.css".to_owned())
        );
    }

    #[test]
    fn a_copy_is_one_more_output_of_its_emitter_after_the_product_s_own() {
        let found = requests(
            Path::new("design"),
            &settings(
                "[product.almanac]\nprefix = \"al-\"\n[product.almanac.copies]\n\
                 semantic-page = [\"docs/semantic.html\"]\n\
                 css = [\"../app/a.css\", \"../app/b.css\"]\n",
            ),
        )
        .unwrap();
        assert_eq!(
            paths(&found[0])[4..],
            [
                (Emitter::Css, "design/../app/a.css".to_owned()),
                (Emitter::Css, "design/../app/b.css".to_owned()),
                (
                    Emitter::SemanticPage,
                    "design/docs/semantic.html".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn products_come_in_the_order_of_their_names() {
        let found = requests(
            Path::new("d"),
            &settings(
                "[product.zed]\nprefix = \"z-\"\n[product.almanac]\nprefix = \"a-\"\n[product.mid]\nprefix = \"m-\"\n",
            ),
        )
        .unwrap();
        let sources: Vec<_> = found
            .iter()
            .map(|r| r.source.display().to_string())
            .collect();
        assert_eq!(
            sources,
            [
                "d/almanac/almanac.tokens.json",
                "d/mid/mid.tokens.json",
                "d/zed/zed.tokens.json"
            ]
        );
    }

    #[test]
    fn a_file_that_names_no_product_has_nothing_to_write() {
        assert!(matches!(
            requests(Path::new("d"), &settings("forbid = [\"x\"]\n")),
            Err(Fault::NoProducts)
        ));
    }

    #[test]
    fn a_product_name_that_is_not_one_folder_is_refused_before_a_path_is_built_from_it() {
        for name in ["../app", "a/b", "A", "", ".", "a b"] {
            let text = format!("[product.\"{name}\"]\nprefix = \"x-\"\n");
            assert!(
                matches!(
                    requests(Path::new("d"), &settings(&text)),
                    Err(Fault::ProductName(ref found)) if found == name
                ),
                "{name:?}"
            );
        }
    }
}
