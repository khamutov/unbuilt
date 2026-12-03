#![allow(clippy::unwrap_used, clippy::expect_used)]

//! `unbuilt generate DIR`, the form that reads `unbuilt.toml` and writes everything for every
//! product it names, and the release that `unbuilt.toml` may require of the commands that read it.

mod common;

use common::snapshot;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use unbuilt::cli::run;

const ALMANAC: &str = include_str!("../examples/almanac/almanac.tokens.json");
const MARKED: &str = "<body>\n<!-- chrome:begin -->\n<!-- chrome:end -->\n</body>\n";
const TWO: &str = "[product.p]\nprefix = \"p-\"\n\n[product.q]\nprefix = \"q-\"\n";
const INSTALL: &str =
    "cargo install --git https://github.com/khamutov/unbuilt --tag v999.0.0 --locked";

struct Ran {
    code: u8,
    out: String,
    err: String,
}

fn design(args: &[&str]) -> Ran {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let argv = std::iter::once("unbuilt").chain(args.iter().copied());
    let code = run(argv, &mut out, &mut err);
    Ran {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A repository, as far as the generator can tell: a folder with a `.git` in it. Its `design/`
/// holds `unbuilt.toml` with `config` in it and the products `p` and `q`, each with the token
/// source of the example and two pages that are ready for a header.
struct Repository {
    dir: TempDir,
}

impl Repository {
    fn new(config: &str) -> Repository {
        let repository = Repository {
            dir: tempfile::tempdir().unwrap(),
        };
        fs::create_dir(repository.dir.path().join(".git")).unwrap();
        repository.put("design/unbuilt.toml", config);
        for product in ["p", "q"] {
            repository.put(&format!("design/{product}/{product}.tokens.json"), ALMANAC);
            repository.put(&format!("design/{product}/index.html"), MARKED);
            repository.put(&format!("design/{product}/components/a.html"), MARKED);
        }
        repository
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.root().join(relative)
    }

    fn put(&self, relative: &str, text: &str) {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative)).unwrap()
    }

    fn design(&self) -> PathBuf {
        self.path("design")
    }

    /// `unbuilt generate design`, with `extra` after it.
    fn generate(&self, extra: &[&str]) -> Ran {
        let design_dir = self.design();
        let mut args = vec!["generate", text(&design_dir)];
        args.extend_from_slice(extra);
        design(&args)
    }

    /// The long form for one product, as a project spelled it before the folder form: its source,
    /// the four files beside it, and the folder of the product for the pages.
    fn long_form(&self, product: &str) -> Ran {
        let folder = self.design().join(product);
        let file = |name: &str| text(&folder.join(name)).to_owned();
        design(&[
            "generate",
            &file(&format!("{product}.tokens.json")),
            "--write",
            &format!("css={}", file("tokens.css")),
            "--write",
            &format!("themes={}", file("themes.css")),
            "--write",
            &format!("raw-page={}", file("raw.html")),
            "--write",
            &format!("semantic-page={}", file("semantic.html")),
            "--chrome",
            text(&folder),
        ])
    }
}

/// The lines of a run's report that start with `word`, as the paths they name.
fn reported(out: &str, word: &str) -> Vec<String> {
    out.lines()
        .filter_map(|line| line.strip_prefix(word))
        .map(|rest| rest.trim_start().to_owned())
        .collect()
}

#[test]
fn the_folder_form_writes_what_the_long_form_writes_for_each_product_byte_for_byte() {
    let folder = Repository::new(TWO);
    let long = Repository::new(TWO);
    let ran = folder.generate(&[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    for product in ["p", "q"] {
        let ran = long.long_form(product);
        assert_eq!(ran.code, 0, "{product}: {}", ran.err);
    }
    let written = snapshot(&folder.design());
    assert_eq!(written, snapshot(&long.design()));
    for product in ["p", "q"] {
        for file in [
            "tokens.css",
            "themes.css",
            "raw.html",
            "semantic.html",
            "site.css",
            "board.css",
            "board.js",
        ] {
            assert!(
                written.contains_key(&format!("{product}/{file}")),
                "{product}/{file} is not written"
            );
        }
    }
    let header = folder.read("design/p/index.html");
    assert!(header.contains("P design"), "{header}");
    assert!(
        folder
            .read("design/q/components/a.html")
            .contains("Q design")
    );
    assert!(
        folder
            .read("design/p/tokens.css")
            .starts_with("/* Generated by unbuilt from design/p/p.tokens.json. Do not edit. */"),
    );
}

#[test]
fn a_run_reports_every_file_of_a_product_before_the_next_product() {
    let repository = Repository::new(TWO);
    let ran = repository.generate(&[]);
    let wrote = reported(&ran.out, "wrote");
    let last_p = wrote.iter().rposition(|path| path.contains("design/p/"));
    let first_q = wrote.iter().position(|path| path.contains("design/q/"));
    assert!(last_p.unwrap() < first_q.unwrap(), "{}", ran.out);
    assert_eq!(wrote.len(), 2 * (4 + 3 + 2), "{}", ran.out);
    assert!(
        wrote[0].ends_with("design/p/tokens.css"),
        "the first file is the CSS of the first product: {}",
        ran.out
    );
}

#[test]
fn a_second_run_changes_nothing_and_check_passes() {
    let repository = Repository::new(TWO);
    repository.generate(&[]);
    let written = snapshot(repository.root());
    let ran = repository.generate(&[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(reported(&ran.out, "wrote").is_empty(), "{}", ran.out);
    let ran = repository.generate(&["--check"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(reported(&ran.out, "current").len(), 18, "{}", ran.out);
    assert_eq!(snapshot(repository.root()), written);
}

#[test]
fn check_on_a_folder_that_was_never_generated_says_stale_and_writes_nothing() {
    let repository = Repository::new(TWO);
    let before = snapshot(repository.root());
    let ran = repository.generate(&["--check"]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    assert!(reported(&ran.out, "current").is_empty(), "{}", ran.out);
    let stale = reported(&ran.out, "STALE");
    assert!(
        stale
            .iter()
            .any(|path| path.ends_with("design/q/semantic.html")),
        "{}",
        ran.out
    );
    assert_eq!(snapshot(repository.root()), before);
}

#[test]
fn check_names_the_one_file_that_was_edited_and_leaves_the_edit() {
    let repository = Repository::new(TWO);
    repository.generate(&[]);
    let edited = repository
        .read("design/q/tokens.css")
        .replace("--bg-page: #f6f4ee;", "--bg-page: #000000;");
    repository.put("design/q/tokens.css", &edited);
    let before = snapshot(repository.root());
    let ran = repository.generate(&["--check"]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    let stale = reported(&ran.out, "STALE");
    assert_eq!(stale.len(), 1, "{}", ran.out);
    assert!(stale[0].ends_with("design/q/tokens.css"), "{}", ran.out);
    assert_eq!(snapshot(repository.root()), before);
    assert!(
        ran.err.contains("1 generated file(s) differ"),
        "{}",
        ran.err
    );
    assert!(
        ran.err.contains(&format!(
            "Run `unbuilt generate {}` without --check, and commit the result.",
            text(&repository.design())
        )),
        "{}",
        ran.err
    );
    assert_eq!(repository.generate(&[]).code, 0);
    assert_eq!(repository.generate(&["--check"]).code, 0);
}

mod copies {
    use super::*;

    const WITH_COPIES: &str = "[product.p]\nprefix = \"p-\"\n\n[product.p.copies]\n\
        css = [\"../app/src/tokens.css\"]\n\
        themes = [\"../app/src/themes.css\", \"mirror/themes.css\"]\n";

    fn repository() -> Repository {
        Repository::new(WITH_COPIES)
    }

    #[test]
    fn a_copy_outside_the_folder_is_written_with_the_bytes_of_its_emitter() {
        let repository = repository();
        assert!(!repository.path("app").exists());
        let ran = repository.generate(&[]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert_eq!(
            repository.read("app/src/tokens.css"),
            repository.read("design/p/tokens.css")
        );
        assert_eq!(
            repository.read("app/src/themes.css"),
            repository.read("design/p/themes.css")
        );
        assert_eq!(
            repository.read("design/mirror/themes.css"),
            repository.read("design/p/themes.css")
        );
        let wrote = reported(&ran.out, "wrote");
        assert!(
            wrote
                .iter()
                .any(|path| path.ends_with("app/src/tokens.css")),
            "{}",
            ran.out
        );
    }

    #[test]
    fn check_finds_a_copy_that_was_edited_or_is_gone_and_writes_nothing() {
        let repository = repository();
        repository.generate(&[]);
        assert_eq!(repository.generate(&["--check"]).code, 0);

        repository.put("app/src/tokens.css", "/* edited */\n");
        let before = snapshot(repository.root());
        let ran = repository.generate(&["--check"]);
        assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
        let stale = reported(&ran.out, "STALE");
        assert_eq!(stale.len(), 1, "{}", ran.out);
        assert!(stale[0].ends_with("app/src/tokens.css"), "{}", ran.out);
        assert_eq!(snapshot(repository.root()), before);

        assert_eq!(repository.generate(&[]).code, 0);
        assert_eq!(
            repository.read("app/src/tokens.css"),
            repository.read("design/p/tokens.css")
        );

        fs::remove_file(repository.path("design/mirror/themes.css")).unwrap();
        let ran = repository.generate(&["--check"]);
        assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
        let stale = reported(&ran.out, "STALE");
        assert_eq!(stale.len(), 1, "{}", ran.out);
        assert!(stale[0].ends_with("mirror/themes.css"), "{}", ran.out);
        assert!(!repository.path("design/mirror/themes.css").exists());
    }

    #[test]
    fn a_copy_of_an_emitter_that_does_not_exist_is_exit_2_and_writes_nothing() {
        let repository = Repository::new(
            "[product.p]\nprefix = \"p-\"\n[product.p.copies]\nsass = [\"../app/x.scss\"]\n",
        );
        let before = snapshot(repository.root());
        let ran = repository.generate(&[]);
        assert_eq!(ran.code, 2, "{}", ran.out);
        assert!(ran.err.contains("unknown variant `sass`"), "{}", ran.err);
        assert_eq!(snapshot(repository.root()), before);
    }

    #[test]
    fn a_copy_that_is_not_a_path_from_the_folder_is_exit_2_and_writes_nothing() {
        let repository = Repository::new(
            "[product.p]\nprefix = \"p-\"\n[product.p.copies]\ncss = [\"/tmp/tokens.css\"]\n",
        );
        let before = snapshot(repository.root());
        let ran = repository.generate(&[]);
        assert_eq!(ran.code, 2, "{}", ran.out);
        assert!(ran.err.contains("is not one"), "{}", ran.err);
        assert_eq!(snapshot(repository.root()), before);
    }

    #[test]
    fn two_products_that_copy_to_one_file_are_refused_and_nothing_is_written() {
        let repository = Repository::new(
            "[product.p]\nprefix = \"p-\"\n[product.p.copies]\ncss = [\"../app/tokens.css\"]\n\n\
             [product.q]\nprefix = \"q-\"\n[product.q.copies]\ncss = [\"../app/tokens.css\"]\n",
        );
        let before = snapshot(repository.root());
        let ran = repository.generate(&[]);
        assert_eq!(ran.code, 2, "{}", ran.out);
        assert!(
            ran.err.contains("app/tokens.css") && ran.err.contains("could never be current"),
            "{}",
            ran.err
        );
        assert_eq!(snapshot(repository.root()), before);
    }

    #[test]
    fn one_product_that_copies_one_emitter_to_a_file_twice_is_not_a_clash() {
        let repository = Repository::new(
            "[product.p]\nprefix = \"p-\"\n[product.p.copies]\ncss = [\"../app/t.css\", \"../app/t.css\"]\n",
        );
        assert_eq!(repository.generate(&[]).code, 0);
    }
}

#[test]
fn a_product_with_no_token_source_is_exit_2_names_the_file_and_writes_nothing() {
    let repository = Repository::new(TWO);
    fs::remove_file(repository.path("design/q/q.tokens.json")).unwrap();
    let before = snapshot(repository.root());
    for extra in [&[][..], &["--check"][..]] {
        let ran = repository.generate(extra);
        assert_eq!(ran.code, 2, "{}", ran.out);
        assert!(
            ran.err.contains(&format!(
                "could not read {}",
                repository.path("design/q/q.tokens.json").display()
            )),
            "{}",
            ran.err
        );
        assert_eq!(ran.out, "");
        assert_eq!(
            snapshot(repository.root()),
            before,
            "the first product was written"
        );
    }
}

#[test]
fn a_product_whose_source_is_refused_stops_the_run_and_nothing_of_any_product_is_written() {
    let repository = Repository::new(TWO);
    repository.put(
        "design/q/q.tokens.json",
        &ALMANAC.replace("\"{raw.color.paper.100}\"", "\"{raw.color.nope}\""),
    );
    let before = snapshot(repository.root());
    let ran = repository.generate(&[]);
    assert_eq!(ran.code, 2, "{}", ran.out);
    assert!(ran.err.contains("semantic.bg.page"), "{}", ran.err);
    assert_eq!(snapshot(repository.root()), before);
}

#[test]
fn a_page_with_no_chrome_markers_stops_the_run_and_nothing_is_written() {
    let repository = Repository::new(TWO);
    repository.put("design/q/components/a.html", "<body></body>\n");
    let before = snapshot(repository.root());
    let ran = repository.generate(&[]);
    assert_eq!(ran.code, 2, "{}", ran.out);
    assert!(
        ran.err.contains("design/q/components/a.html"),
        "{}",
        ran.err
    );
    assert_eq!(snapshot(repository.root()), before);
}

#[test]
fn a_folder_with_no_unbuilt_toml_is_exit_2_and_names_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let ran = design(&["generate", text(dir.path())]);
    assert_eq!(ran.code, 2, "{}", ran.out);
    assert!(
        ran.err.contains(&format!(
            "could not read {}",
            dir.path().join("unbuilt.toml").display()
        )),
        "{}",
        ran.err
    );
    assert_eq!(snapshot(dir.path()).len(), 0);
}

#[test]
fn a_file_that_names_no_product_is_exit_2() {
    let repository = Repository::new("forbid = [\"../app\"]\n");
    let ran = repository.generate(&[]);
    assert_eq!(ran.code, 2, "{}", ran.out);
    assert!(ran.err.contains("has no [product.NAME]"), "{}", ran.err);
}

#[test]
fn a_product_name_that_is_not_one_folder_is_exit_2_and_no_path_is_built_from_it() {
    let repository = Repository::new("[product.\"../p\"]\nprefix = \"p-\"\n");
    let before = snapshot(repository.root());
    let ran = repository.generate(&[]);
    assert_eq!(ran.code, 2, "{}", ran.out);
    assert!(ran.err.contains("[product.../p]"), "{}", ran.err);
    assert_eq!(snapshot(repository.root()), before);
}

#[test]
fn a_folder_with_write_or_chrome_is_a_usage_error_that_says_which_form_takes_which() {
    let repository = Repository::new(TWO);
    let before = snapshot(repository.root());
    let design_dir = repository.design();
    let folder = text(&design_dir);
    let css = repository.path("x.css");
    let write = format!("css={}", text(&css));
    for extra in [
        vec!["--write", write.as_str()],
        vec!["--chrome", folder],
        vec!["--write", write.as_str(), "--chrome", folder, "--check"],
    ] {
        let mut args = vec!["generate", folder];
        args.extend(&extra);
        let ran = design(&args);
        assert_eq!(ran.code, 2, "{extra:?}: {}", ran.out);
        assert!(
            ran.err.contains(
                "takes no --write and no --chrome, because unbuilt.toml names what it writes"
            ),
            "{extra:?}: {}",
            ran.err
        );
        assert!(
            ran.err.contains("go with a token source"),
            "{extra:?}: {}",
            ran.err
        );
        assert_eq!(snapshot(repository.root()), before);
    }
}

#[test]
fn something_that_is_not_a_folder_and_has_no_write_or_chrome_is_a_usage_error() {
    let repository = Repository::new(TWO);
    let before = snapshot(repository.root());
    for target in ["design/p/p.tokens.json", "design/nope"] {
        let path = repository.path(target);
        let ran = design(&["generate", text(&path)]);
        assert_eq!(ran.code, 2, "{target}: {}", ran.out);
        assert!(ran.err.contains("is not a folder"), "{target}: {}", ran.err);
        assert!(
            ran.err.contains("--write EMITTER=PATH or --chrome DIR"),
            "{}",
            ran.err
        );
        assert!(
            ran.err.contains("the folder that holds unbuilt.toml"),
            "{}",
            ran.err
        );
    }
    assert_eq!(snapshot(repository.root()), before);
}

#[test]
fn a_source_that_is_given_with_write_is_still_the_long_form() {
    let repository = Repository::new(TWO);
    let source = repository.path("design/p/p.tokens.json");
    let css = repository.path("elsewhere/tokens.css");
    let ran = design(&[
        "generate",
        text(&source),
        "--write",
        &format!("css={}", text(&css)),
    ]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(css.is_file());
    assert!(!repository.path("design/p/tokens.css").exists());
}

#[test]
fn without_a_repository_a_generated_file_names_its_source_from_the_design_folder() {
    let repository = Repository::new(TWO);
    fs::remove_dir(repository.path(".git")).unwrap();
    if repository
        .root()
        .ancestors()
        .any(|dir| dir.join(".git").exists())
    {
        eprintln!("skipped: the temporary folder is inside a repository");
        return;
    }
    let ran = repository.generate(&[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    for product in ["p", "q"] {
        let first = repository.read(&format!("design/{product}/tokens.css"));
        assert_eq!(
            first.lines().next().unwrap(),
            format!(
                "/* Generated by unbuilt from {product}/{product}.tokens.json. Do not edit. */"
            )
        );
    }
    let dotted = format!("{}/../design", text(&repository.design()));
    assert_eq!(design(&["generate", &dotted, "--check"]).code, 0);
}

mod release {
    use super::*;

    fn pinned(release: &str) -> Repository {
        Repository::new(&format!("unbuilt = \"{release}\"\n\n{TWO}"))
    }

    fn assert_refused_for_the_release(
        ran: &Ran,
        repository: &Repository,
        before: &BTreeMap<String, Vec<u8>>,
    ) {
        assert_eq!(ran.code, 2, "{}", ran.out);
        assert_eq!(ran.out, "");
        let file = repository.design().join("unbuilt.toml");
        assert!(
            ran.err.starts_with(&format!(
                "error: {} draws this folder with unbuilt 999.0.0, and this is unbuilt {}. ",
                file.display(),
                env!("CARGO_PKG_VERSION")
            )),
            "{}",
            ran.err
        );
        assert!(ran.err.contains(INSTALL), "{}", ran.err);
        assert_eq!(&snapshot(repository.root()), before, "a file changed");
    }

    #[test]
    fn a_folder_that_names_another_release_is_refused_by_generate_and_writes_nothing() {
        let repository = pinned("999.0.0");
        let before = snapshot(repository.root());
        for extra in [&[][..], &["--check"][..]] {
            assert_refused_for_the_release(&repository.generate(extra), &repository, &before);
        }
    }

    #[test]
    fn a_folder_that_names_another_release_is_refused_by_check() {
        let repository = pinned("999.0.0");
        let before = snapshot(repository.root());
        let ran = design(&["check", text(&repository.design())]);
        assert_refused_for_the_release(&ran, &repository, &before);
    }

    #[test]
    fn a_folder_that_names_the_release_of_this_program_is_generated_and_checked() {
        let repository = pinned(env!("CARGO_PKG_VERSION"));
        let ran = repository.generate(&[]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert_eq!(repository.generate(&["--check"]).code, 0);

        let empty = tempfile::tempdir().unwrap();
        let file = empty.path().join("unbuilt.toml");
        fs::write(
            &file,
            format!("unbuilt = \"{}\"\n", env!("CARGO_PKG_VERSION")),
        )
        .unwrap();
        let ran = design(&["check", text(empty.path())]);
        assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
        fs::write(&file, "unbuilt = \"999.0.0\"\n").unwrap();
        assert_eq!(design(&["check", text(empty.path())]).code, 2);
    }

    #[test]
    fn a_release_that_is_not_three_numbers_is_a_malformed_file_for_both_commands() {
        for release in ["999.0", "v999.0.0", "^999.0.0", "999.0.0-rc.1", ""] {
            let repository = pinned(release);
            let before = snapshot(repository.root());
            for args in [
                vec!["generate", text(&repository.design())],
                vec!["check", text(&repository.design())],
            ] {
                let ran = design(&args);
                assert_eq!(ran.code, 2, "{release:?}: {}", ran.out);
                assert!(
                    ran.err.contains("unbuilt.toml is not valid: ")
                        && ran.err.contains("is not a release"),
                    "{release:?}: {}",
                    ran.err
                );
                assert!(!ran.err.contains("draws this folder"), "{}", ran.err);
            }
            assert_eq!(snapshot(repository.root()), before);
        }
    }

    #[test]
    fn the_release_is_judged_before_a_key_of_a_later_release_that_this_one_does_not_read() {
        let repository = Repository::new(&format!("unbuilt = \"999.0.0\"\nlater = true\n\n{TWO}"));
        for args in [
            vec!["generate", text(&repository.design())],
            vec!["check", text(&repository.design())],
        ] {
            let ran = design(&args);
            assert_eq!(ran.code, 2, "{}", ran.out);
            assert!(
                ran.err.contains("draws this folder with unbuilt 999.0.0"),
                "{}",
                ran.err
            );
            assert!(!ran.err.contains("unknown field"), "{}", ran.err);
        }
    }

    #[test]
    fn a_folder_that_names_no_release_is_read_by_any_release() {
        let repository = Repository::new(TWO);
        assert_eq!(repository.generate(&[]).code, 0);
    }
}
