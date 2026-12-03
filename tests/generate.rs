#![allow(clippy::unwrap_used, clippy::expect_used)]

//! `unbuilt generate` as a person runs it: the whole command line, on files in a folder.

use clap::ValueEnum;
use std::fs;
use std::path::PathBuf;
use tempfile::TempDir;
use unbuilt::cli::run;
use unbuilt::generate::Emitter;

const SMALL: &str = include_str!("fixtures/small.tokens.json");

/// The small source with the two tokens that the token pages take their grounds from.
fn paged() -> String {
    SMALL
        .replacen(
            "\"text-style\": {",
            "\"border\": {\"$type\": \"color\", \"strong\": {\"$value\": \"{raw.color.paper.50}\"}},\n    \"text-style\": {",
            1,
        )
        .replacen(
            "{\"mode\": {\"dark\": \"{raw.color.slate.900}\"}}\n      }",
            "{\"mode\": {\"dark\": \"{raw.color.slate.900}\"}}\n      },\n      \"surface\": {\"$value\": \"{raw.color.paper.50}\"}",
            1,
        )
}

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

/// A repository, as far as the generator can tell: a folder with a `.git` in it, and the design
/// folder with a product `p` and its source in it.
struct Tree {
    dir: TempDir,
}

fn tree(source: &str) -> Tree {
    let tree = Tree {
        dir: tempfile::tempdir().unwrap(),
    };
    fs::create_dir(tree.dir.path().join(".git")).unwrap();
    tree.put("design/p/p.tokens.json", source);
    tree
}

impl Tree {
    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    fn arg(&self, relative: &str) -> String {
        self.path(relative).to_str().unwrap().to_owned()
    }

    fn put(&self, relative: &str, text: &str) {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative)).unwrap()
    }

    fn exists(&self, relative: &str) -> bool {
        self.path(relative).exists()
    }

    fn source(&self) -> String {
        self.arg("design/p/p.tokens.json")
    }

    /// `unbuilt generate` of the source with the outputs named as `EMITTER=relative/path`.
    fn generate(&self, writes: &[&str], extra: &[&str]) -> Ran {
        let source = self.source();
        let writes: Vec<String> = writes
            .iter()
            .flat_map(|write| {
                let (emitter, relative) = write.split_once('=').unwrap();
                [
                    "--write".to_owned(),
                    format!("{emitter}={}", self.arg(relative)),
                ]
            })
            .collect();
        let mut args = vec!["generate", source.as_str()];
        args.extend(writes.iter().map(String::as_str));
        args.extend_from_slice(extra);
        design(&args)
    }

    fn css(&self, extra: &[&str]) -> Ran {
        self.generate(&["css=out/tokens.css", "css=other.css"], extra)
    }
}

#[test]
fn it_writes_every_output_and_makes_the_folder() {
    let tree = tree(SMALL);
    let ran = tree.css(&[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(tree.read("out/tokens.css").contains("--bg-page: #f6f5f2;"));
    assert_eq!(tree.read("out/tokens.css"), tree.read("other.css"));
    assert_eq!(ran.out.matches("wrote   ").count(), 2, "{}", ran.out);
    assert!(ran.out.contains(&tree.arg("out/tokens.css")));
}

#[test]
fn a_second_run_changes_nothing_and_does_not_touch_the_file() {
    let tree = tree(SMALL);
    tree.css(&[]);
    let before = fs::metadata(tree.path("out/tokens.css"))
        .unwrap()
        .modified()
        .unwrap();
    let ran = tree.css(&[]);
    assert_eq!(ran.code, 0);
    assert_eq!(
        (
            ran.out.matches("current ").count(),
            ran.out.matches("wrote").count()
        ),
        (2, 0)
    );
    let after = fs::metadata(tree.path("out/tokens.css"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(before, after);
}

#[test]
fn check_passes_on_current_files() {
    let tree = tree(SMALL);
    tree.css(&[]);
    let ran = tree.css(&["--check"]);
    assert_eq!(ran.code, 0);
    assert_eq!(ran.out.matches("current ").count(), 2);
}

#[test]
fn check_fails_on_a_hand_edit_names_the_file_and_leaves_the_edit() {
    let tree = tree(SMALL);
    tree.css(&[]);
    tree.put(
        "other.css",
        &tree.read("other.css").replace("#f6f5f2", "#f6f5f3"),
    );
    let ran = tree.css(&["--check"]);
    assert_eq!(ran.code, 1);
    assert!(
        ran.out
            .contains(&format!("STALE    {}", tree.arg("other.css"))),
        "{}",
        ran.out
    );
    assert!(
        ran.out
            .contains(&format!("current  {}", tree.arg("out/tokens.css")))
    );
    assert!(
        tree.read("other.css").contains("#f6f5f3"),
        "--check wrote a file"
    );
    assert!(
        ran.err.contains("1 generated file(s) differ"),
        "{}",
        ran.err
    );
    assert!(
        ran.err.contains(
            "Run `unbuilt generate` with the same arguments and without --check, and commit the result."
        ),
        "{}",
        ran.err
    );
}

#[test]
fn check_fails_by_one_byte_and_a_run_without_it_puts_the_file_right() {
    let tree = tree(SMALL);
    tree.css(&[]);
    let good = tree.read("other.css");
    tree.put("other.css", &format!("{good} "));
    assert_eq!(tree.css(&["--check"]).code, 1);
    let ran = tree.css(&[]);
    assert_eq!(ran.code, 0);
    assert_eq!(ran.out.matches("wrote   ").count(), 1);
    assert_eq!(tree.read("other.css"), good);
    assert_eq!(tree.css(&["--check"]).code, 0);
}

#[test]
fn check_fails_on_a_file_that_is_missing_and_creates_none() {
    let tree = tree(SMALL);
    let ran = tree.css(&["--check"]);
    assert_eq!(ran.code, 1);
    assert_eq!(ran.out.matches("STALE").count(), 2);
    assert!(!tree.exists("out") && !tree.exists("other.css"));
}

#[test]
fn check_fails_when_the_source_changed_and_the_files_did_not() {
    let tree = tree(SMALL);
    tree.css(&[]);
    tree.put(
        "design/p/p.tokens.json",
        &SMALL.replace(
            "\"hex\": \"#f6f5f2\"",
            "\"hex\": \"#f6f5f2\", \"alpha\": 0.5",
        ),
    );
    assert_eq!(tree.css(&["--check"]).code, 1);
}

#[test]
fn a_bad_source_is_exit_2_with_the_token_named_and_writes_nothing() {
    let tree = tree(&SMALL.replace("\"{raw.color.paper.50}\"", "\"{raw.color.nope}\""));
    let ran = tree.css(&[]);
    assert_eq!(ran.code, 2);
    assert!(ran.err.contains("semantic.bg.page"), "{}", ran.err);
    assert!(ran.err.starts_with("error: "));
    assert!(!tree.exists("out") && !tree.exists("other.css"));
}

#[test]
fn a_source_that_is_not_json_is_exit_2_and_names_the_file() {
    let tree = tree("{ not json");
    let ran = tree.css(&[]);
    assert_eq!(ran.code, 2);
    assert!(ran.err.contains("p.tokens.json: not JSON"), "{}", ran.err);
}

#[test]
fn a_source_that_names_a_key_twice_is_refused_and_not_read_as_the_last() {
    let tree = tree(r#"{"raw": {}, "raw": {}, "semantic": {}}"#);
    let ran = tree.css(&[]);
    assert_eq!(ran.code, 2);
    assert!(ran.err.contains("twice"), "{}", ran.err);
}

#[test]
fn a_source_that_is_not_there_is_exit_2() {
    let tree = tree(SMALL);
    let missing = tree.arg("design/p/nope.json");
    let out = tree.arg("out.css");
    let ran = design(&["generate", &missing, "--write", &format!("css={out}")]);
    assert_eq!(ran.code, 2);
    assert!(ran.err.contains("could not read"), "{}", ran.err);
}

#[test]
fn naming_no_output_is_a_usage_error() {
    let tree = tree(SMALL);
    let ran = design(&["generate", &tree.source()]);
    assert_eq!(ran.code, 2);
    assert!(
        ran.err.contains("--write") || ran.err.contains("--chrome"),
        "{}",
        ran.err
    );
}

#[test]
fn an_output_that_names_no_emitter_is_a_usage_error_that_lists_them() {
    let tree = tree(SMALL);
    for bad in ["tokens.css", "html=x.html", "=x"] {
        let ran = design(&["generate", &tree.source(), "--write", bad]);
        assert_eq!(ran.code, 2, "{bad}");
        assert!(
            ran.err.contains("css") && ran.err.contains("raw-page"),
            "{bad}: {}",
            ran.err
        );
    }
}

#[test]
fn every_emitter_is_an_option_that_writes_a_file() {
    let tree = tree(&paged());
    for emitter in Emitter::value_variants() {
        let name = emitter.to_possible_value().unwrap().get_name().to_owned();
        let ran = tree.generate(&[&format!("{name}=emitted/{name}.out")], &[]);
        assert_eq!(ran.code, 0, "{name}: {}", ran.err);
        let text = tree.read(&format!("emitted/{name}.out"));
        assert!(text.contains("Generated by"), "{name}");
        assert!(text.len() > 100, "{name}");
    }
}

#[test]
fn a_themes_file_is_an_output_like_the_others() {
    let tree = tree(SMALL);
    assert_eq!(tree.generate(&["themes=themes.css"], &[]).code, 0);
    assert!(tree.read("themes.css").contains("[data-theme=\"dark\"]"));
    assert_eq!(tree.generate(&["themes=themes.css"], &["--check"]).code, 0);
}

#[test]
fn the_header_names_the_generator_and_the_source_from_the_root_of_the_repository() {
    let tree = tree(SMALL);
    tree.css(&[]);
    let first = tree.read("other.css").lines().next().unwrap().to_owned();
    assert_eq!(
        first,
        "/* Generated by unbuilt from design/p/p.tokens.json. Do not edit. */"
    );
}

#[test]
fn the_header_has_the_form_the_check_of_the_pages_reads_as_a_generated_file() {
    // `unbuilt check` takes a file for generated when it holds `Generated by \S+ from \S+\. Do not edit\.`.
    let tree = tree(&paged());
    tree.generate(&["css=a.css", "raw-page=a.html"], &[]);
    for file in ["a.css", "a.html"] {
        let text = tree.read(file);
        let words: Vec<&str> = text.split_whitespace().collect();
        let at = words
            .windows(3)
            .position(|w| w[..2] == ["Generated", "by"])
            .unwrap();
        assert_eq!(words[at + 3], "from", "{file}: the generator is one word");
        assert!(words[at + 4].ends_with('.'), "{file}: {}", words[at + 4]);
        assert_eq!(&words[at + 5..at + 7], ["Do", "not"], "{file}");
        assert!(words[at + 7].starts_with("edit."), "{file}");
    }
}

mod chrome {
    use super::*;

    const MARKED: &str = "<body>\n<!-- chrome:begin -->\n<!-- chrome:end -->\n</body>\n";

    /// The files of the tool's own that a run writes at the root of a folder, in the order it
    /// reports them, with the text of each in `assets/` and the first line that heads it.
    const ASSETS: [(&str, &str, &str); 3] = [
        (
            "site.css",
            "/* Generated by unbuilt from assets/site.css. Do not edit. */",
            include_str!("../assets/site.css"),
        ),
        (
            "board.css",
            "/* Generated by unbuilt from assets/board.css. Do not edit. */",
            include_str!("../assets/board.css"),
        ),
        (
            "board.js",
            "// Generated by unbuilt from assets/board.js. Do not edit.",
            include_str!("../assets/board.js"),
        ),
    ];

    fn pages(source: &str) -> Tree {
        let tree = tree(source);
        tree.put("design/p/components/a.html", MARKED);
        tree
    }

    fn stamp(tree: &Tree, extra: &[&str]) -> Ran {
        let pages = tree.arg("design/p");
        let source = tree.source();
        let mut args = vec!["generate", source.as_str(), "--chrome", pages.as_str()];
        args.extend_from_slice(extra);
        design(&args)
    }

    #[test]
    fn it_writes_the_header_into_a_page_between_its_markers() {
        let tree = pages(SMALL);
        let ran = stamp(&tree, &[]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert!(ran.out.contains(&format!(
            "wrote    {}",
            tree.arg("design/p/components/a.html")
        )));
        let text = tree.read("design/p/components/a.html");
        assert!(text.starts_with("<body>\n<!-- chrome:begin"));
        assert!(text.contains("href=\"../index.html#components\""));
        assert!(text.contains("P design"));
        assert!(text.ends_with("<!-- chrome:end -->\n</body>\n"));
    }

    #[test]
    fn a_second_run_changes_nothing() {
        let tree = pages(SMALL);
        stamp(&tree, &[]);
        let ran = stamp(&tree, &[]);
        assert_eq!((ran.code, ran.out.matches("wrote").count()), (0, 0));
    }

    #[test]
    fn it_writes_site_css_board_css_and_board_js_at_the_root_of_the_folder() {
        let tree = pages(SMALL);
        let ran = stamp(&tree, &[]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        for (file, head, text) in ASSETS {
            let path = format!("design/p/{file}");
            assert!(
                ran.out.contains(&format!("wrote    {}", tree.arg(&path))),
                "{file}: {}",
                ran.out
            );
            assert_eq!(tree.read(&path), format!("{head}\n{text}"), "{file}");
        }
    }

    #[test]
    fn a_second_run_reports_the_three_files_current_and_a_run_with_check_says_the_same() {
        let tree = pages(SMALL);
        stamp(&tree, &[]);
        for extra in [&[][..], &["--check"][..]] {
            let ran = stamp(&tree, extra);
            assert_eq!(ran.code, 0, "{}", ran.err);
            for (file, _, _) in ASSETS {
                assert!(
                    ran.out.contains(&format!(
                        "current  {}",
                        tree.arg(&format!("design/p/{file}"))
                    )),
                    "{file}: {}",
                    ran.out
                );
            }
            assert_eq!(ran.out.matches("wrote").count(), 0);
        }
    }

    #[test]
    fn check_reports_a_changed_board_js_as_stale_exits_1_and_leaves_the_edit() {
        let tree = pages(SMALL);
        stamp(&tree, &[]);
        let script = "design/p/board.js";
        let edited = tree
            .read(script)
            .replace("const MIN = 0.05;", "const MIN = 0.5;");
        assert_ne!(edited, tree.read(script), "the edit missed");
        tree.put(script, &edited);
        let ran = stamp(&tree, &["--check"]);
        assert_eq!(ran.code, 1);
        assert!(
            ran.out.contains(&format!("STALE    {}", tree.arg(script))),
            "{}",
            ran.out
        );
        for file in ["site.css", "board.css"] {
            assert!(
                ran.out.contains(&format!(
                    "current  {}",
                    tree.arg(&format!("design/p/{file}"))
                )),
                "{file}: {}",
                ran.out
            );
        }
        assert_eq!(ran.out.matches("STALE").count(), 1, "{}", ran.out);
        assert_eq!(tree.read(script), edited, "--check wrote a file");
        assert!(
            ran.err.contains("1 generated file(s) differ"),
            "{}",
            ran.err
        );
        let ran = stamp(&tree, &[]);
        assert_eq!(ran.out.matches("wrote   ").count(), 1, "{}", ran.out);
        assert_eq!(stamp(&tree, &["--check"]).code, 0);
    }

    #[test]
    fn check_fails_on_the_three_files_when_they_were_never_written_and_writes_none() {
        let tree = pages(SMALL);
        let ran = stamp(&tree, &["--check"]);
        assert_eq!(ran.code, 1);
        for (file, _, _) in ASSETS {
            assert!(
                ran.out.contains(&format!(
                    "STALE    {}",
                    tree.arg(&format!("design/p/{file}"))
                )),
                "{file}: {}",
                ran.out
            );
            assert!(!tree.exists(&format!("design/p/{file}")));
        }
    }

    #[test]
    fn a_hand_written_site_css_is_overwritten_like_any_stale_generated_file() {
        let tree = pages(SMALL);
        tree.put("design/p/site.css", ".lede { color: red; }\n");
        let ran = stamp(&tree, &[]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert!(
            ran.out
                .contains(&format!("wrote    {}", tree.arg("design/p/site.css"))),
            "{}",
            ran.out
        );
        assert!(!tree.read("design/p/site.css").contains("color: red"));
    }

    #[test]
    fn each_folder_given_gets_the_three_files_at_its_own_root() {
        let tree = pages(SMALL);
        tree.put("design/q/components/a.html", MARKED);
        let (p, q) = (tree.arg("design/p"), tree.arg("design/q"));
        let source = tree.source();
        let ran = design(&["generate", &source, "--chrome", &p, "--chrome", &q]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        for (file, head, _) in ASSETS {
            for folder in ["p", "q"] {
                let text = tree.read(&format!("design/{folder}/{file}"));
                assert!(text.starts_with(head), "{folder}/{file}");
            }
        }
    }

    #[test]
    fn check_fails_on_a_page_whose_header_was_edited_and_leaves_the_edit() {
        let tree = pages(SMALL);
        stamp(&tree, &[]);
        let page = "design/p/components/a.html";
        tree.put(page, &tree.read(page).replace("P design", "P designs"));
        let ran = stamp(&tree, &["--check"]);
        assert_eq!(ran.code, 1);
        assert!(
            ran.out.contains(&format!("STALE    {}", tree.arg(page))),
            "{}",
            ran.out
        );
        assert!(tree.read(page).contains("P designs"));
    }

    #[test]
    fn check_fails_on_a_page_that_was_never_stamped() {
        let tree = pages(SMALL);
        assert_eq!(stamp(&tree, &["--check"]).code, 1);
        assert_eq!(tree.read("design/p/components/a.html"), MARKED);
    }

    #[test]
    fn a_page_with_no_markers_is_exit_2_names_it_and_nothing_else_is_written() {
        let tree = pages(SMALL);
        tree.put("design/p/components/b.html", "<body>no header</body>");
        let pages = tree.arg("design/p");
        let source = tree.source();
        let css = tree.arg("out.css");
        let ran = design(&[
            "generate",
            &source,
            "--write",
            &format!("css={css}"),
            "--chrome",
            &pages,
        ]);
        assert_eq!(ran.code, 2);
        assert!(ran.err.contains("b.html"), "{}", ran.err);
        assert!(
            !tree.exists("out.css") && !tree.exists("design/p/site.css"),
            "a run that is refused writes no file"
        );
        assert_eq!(tree.read("design/p/components/a.html"), MARKED);
    }

    #[test]
    fn a_page_the_run_writes_itself_is_not_stamped_and_has_no_need_of_markers() {
        let tree = pages(&paged());
        tree.put("design/p/raw.html", "not a marked page");
        let pages = tree.arg("design/p");
        let source = tree.source();
        let raw = tree.arg("design/p/raw.html");
        let ran = design(&[
            "generate",
            &source,
            "--write",
            &format!("raw-page={raw}"),
            "--chrome",
            &pages,
        ]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert!(
            tree.read("design/p/raw.html")
                .starts_with("<!doctype html>")
        );
        assert_eq!(ran.out.matches(&raw).count(), 1, "{}", ran.out);
    }

    #[test]
    fn a_screen_has_no_header_so_it_is_left_alone_with_or_without_markers() {
        let tree = pages(SMALL);
        tree.put("design/p/screens/a.html", "<body>draws the app</body>");
        tree.put("design/p/screens/b.html", MARKED);
        let ran = stamp(&tree, &[]);
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert_eq!(
            tree.read("design/p/screens/a.html"),
            "<body>draws the app</body>"
        );
        assert_eq!(tree.read("design/p/screens/b.html"), MARKED);
        assert!(!ran.out.contains("screens"), "{}", ran.out);
    }

    #[test]
    fn a_board_is_stamped_with_the_zoom_switch_at_its_own_depth_and_a_deeper_page_for_its_own() {
        let tree = pages(SMALL);
        tree.put("design/p/boards/a.html", MARKED);
        tree.put("design/p/components/deep/x.html", MARKED);
        stamp(&tree, &[]);
        let board = tree.read("design/p/boards/a.html");
        assert!(board.contains("href=\"../index.html#screens\" aria-current=\"page\""));
        assert!(board.contains("id=\"zoom-50\""));
        let deep = tree.read("design/p/components/deep/x.html");
        assert!(deep.contains("href=\"../../index.html#components\" aria-current=\"page\""));
        assert!(!deep.contains("zoom"));
    }

    #[test]
    fn the_three_files_are_reported_first_and_then_the_pages_in_path_order() {
        let tree = pages(SMALL);
        tree.put("design/p/index.html", MARKED);
        tree.put("design/p/boards/z.html", MARKED);
        tree.put("design/p/components/b.html", MARKED);
        let ran = stamp(&tree, &[]);
        let reported: Vec<&str> = ran
            .out
            .lines()
            .filter_map(|line| line.rsplit_once("design/p/").map(|(_, page)| page))
            .collect();
        assert_eq!(
            reported,
            [
                "site.css",
                "board.css",
                "board.js",
                "boards/z.html",
                "components/a.html",
                "components/b.html",
                "index.html"
            ]
        );
    }

    #[test]
    fn a_page_with_windows_line_ends_is_written_with_unix_ones_and_checked_against_them() {
        let tree = pages(SMALL);
        tree.put(
            "design/p/components/a.html",
            "<body>\r\n<!-- chrome:begin -->\r\n<!-- chrome:end -->\r\n</body>\r\n",
        );
        assert_eq!(stamp(&tree, &["--check"]).code, 1);
        stamp(&tree, &[]);
        assert!(!tree.read("design/p/components/a.html").contains('\r'));
    }

    #[test]
    fn a_folder_that_is_not_there_is_refused_and_not_taken_for_an_empty_one() {
        let tree = pages(SMALL);
        let missing = tree.arg("design/nope");
        let source = tree.source();
        let ran = design(&["generate", &source, "--chrome", &missing]);
        assert_eq!(ran.code, 2);
        assert!(ran.err.contains("nope"), "{}", ran.err);
    }
}
