//! What `unbuilt generate DIR` does with a design folder: for each product that `unbuilt.toml`
//! names, the request that the long form of the command would be given.
//!
//! The names are fixed, because the pages of the tool link them. A product `almanac` has its token
//! source at `almanac/almanac.tokens.json`, each emitter writes the file that `Emitter::file`
//! names beside it, and the product's folder is the one whose pages get the header. A copy that
//! the settings name is one more output of its emitter. The title that the settings give the
//! product is the one the request carries, which is how the pages come to show it.

use crate::generate::{Emitter, Request};
use crate::names::ProductName;
use crate::settings::{Fault, ProductSettings, Settings};
use clap::ValueEnum;
use std::path::{Path, PathBuf};

/// Where the files of a design folder `dir` are written, as a path to join a name to: `dir`
/// itself, and nothing for `.`, so that a report says where a file is from where the person
/// stands.
pub fn base(dir: &Path) -> PathBuf {
    if dir == Path::new(".") {
        PathBuf::new()
    } else {
        dir.to_path_buf()
    }
}

/// The request of the product `name`, in the design folder whose paths start with `base`.
pub fn request(base: &Path, name: &ProductName, product: &ProductSettings) -> Request {
    let folder = base.join(name.as_str());
    let source = format!("{name}.tokens.json");
    let own = Emitter::value_variants()
        .iter()
        .map(|emitter| (*emitter, folder.join(emitter.file())));
    let copies = product.copies.iter().flat_map(|(emitter, paths)| {
        paths
            .iter()
            .map(|path| (*emitter, base.join(path.as_path())))
    });
    Request {
        source: folder.join(&source),
        named_as: Some(Path::new(name.as_str()).join(&source)),
        outputs: own.chain(copies).collect(),
        chrome: vec![folder],
        title: product.title.clone(),
    }
}

/// The requests of every product of the design folder `dir`, in the order of the products' names.
/// A path is `dir` joined to the name, so that a report says where a file is from where the person
/// stands, and a `dir` of `.` adds nothing to it.
pub fn requests(dir: &Path, settings: &Settings) -> Result<Vec<Request>, Fault> {
    if settings.products.is_empty() {
        return Err(Fault::NoProducts);
    }
    let base = base(dir);
    Ok(settings
        .products
        .iter()
        .map(|(name, product)| request(&base, name, product))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::title::Title;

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
    fn a_request_carries_the_title_of_its_product_and_none_when_the_product_has_none() {
        let found = requests(
            Path::new("d"),
            &settings(
                "[product.a]\nprefix = \"a-\"\ntitle = \"ACME Web\"\n\n[product.b]\nprefix = \"b-\"\n",
            ),
        )
        .unwrap();
        assert_eq!(found[0].title.as_ref().map(Title::as_str), Some("ACME Web"));
        assert_eq!(found[1].title, None);
    }

    #[test]
    fn a_file_that_names_no_product_has_nothing_to_write() {
        assert!(matches!(
            requests(Path::new("d"), &settings("forbid = [\"x\"]\n")),
            Err(Fault::NoProducts)
        ));
    }
}
