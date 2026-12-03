#![allow(clippy::unwrap_used, clippy::expect_used)]

//! The example in `examples/`, which is the tool's living fixture: a design folder that the check
//! passes and whose generated files are current.

mod common;

use common::{Listed, board_list};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use unbuilt::cli::run;
use unbuilt::settings::Settings;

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

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The example inside a repository of its own, as far as the generator can tell: a folder with a
/// `.git` in it. A generated file names its source by the path from the nearest `.git`, and the
/// files of the example say `examples/almanac/almanac.tokens.json`.
struct Repository {
    dir: TempDir,
}

impl Repository {
    fn new() -> Repository {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        copy(&examples(), &dir.path().join("examples"));
        Repository { dir }
    }

    fn folder(&self) -> PathBuf {
        self.dir.path().join("examples")
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.folder().join(relative)
    }

    /// `unbuilt generate DIR --check` on the example, which writes nothing.
    fn generate_check(&self) -> Ran {
        design(&["generate", text(&self.folder()), "--check"])
    }
}

#[test]
fn the_generated_files_of_the_example_are_current() {
    let ran = Repository::new().generate_check();
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert!(!ran.out.contains("STALE"), "{}", ran.out);
}

#[test]
fn a_hand_edit_of_a_generated_file_or_of_a_header_of_the_example_is_stale() {
    let repository = Repository::new();
    for (file, from, to) in [
        (
            "almanac/tokens.css",
            "--bg-page: #f6f4ee;",
            "--bg-page: #000000;",
        ),
        (
            "almanac/components/button.html",
            "<header class=\"site-header\">",
            "<header>",
        ),
        (
            "almanac/boards/day.html",
            "<a href=\"month.html\">Month</a>",
            "<a href=\"month.html\">Months</a>",
        ),
    ] {
        let path = repository.path(file);
        let current = fs::read_to_string(&path).unwrap();
        let edited = current.replacen(from, to, 1);
        assert_ne!(edited, current, "{file} has nothing to edit");
        fs::write(&path, edited).unwrap();
        let ran = repository.generate_check();
        assert_eq!(ran.code, 1, "{file}: {}{}", ran.out, ran.err);
        assert!(
            ran.out
                .lines()
                .any(|line| line.starts_with("STALE") && line.ends_with(file)),
            "{file} is not reported in\n{}",
            ran.out
        );
        fs::write(&path, current).unwrap();
    }
    assert_eq!(repository.generate_check().code, 0);
}

#[test]
fn the_example_names_the_release_that_this_crate_is() {
    let file = examples().join("unbuilt.toml");
    let settings = Settings::parse(&fs::read_to_string(&file).unwrap()).unwrap();
    let running = env!("CARGO_PKG_VERSION");
    assert_eq!(
        settings
            .unbuilt
            .map(|release| release.to_string())
            .as_deref(),
        Some(running),
        "the crate is {running}, and a command refuses a folder that names another release. Change \
         the `unbuilt` key of {} to \"{running}\".",
        file.display()
    );
}

#[test]
fn the_check_passes_on_the_example() {
    let ran = design(&["check", text(&examples())]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert!(ran.out.starts_with("ok:"), "{}", ran.out);
}

#[test]
fn the_comments_of_the_example_check_out() {
    let ran = design(&["comments", "check", text(&examples())]);
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
}

fn listed(href: &str, title: &str, current: bool) -> Listed {
    Listed {
        href: href.to_owned(),
        title: title.to_owned(),
        current,
    }
}

#[test]
fn each_board_of_the_example_links_the_other_and_marks_itself() {
    for (file, current) in [("month.html", "Month"), ("day.html", "Day")] {
        let page = fs::read_to_string(examples().join("almanac/boards").join(file)).unwrap();
        let links = board_list(&page);
        assert_eq!(
            links,
            Some(vec![
                listed("month.html", "Month", current == "Month"),
                listed("day.html", "Day", current == "Day"),
            ]),
            "{file}"
        );
    }
}

#[test]
fn the_check_still_finds_a_board_that_the_index_does_not_list() {
    let repository = Repository::new();
    let index = repository.path("almanac/index.html");
    let before = fs::read_to_string(&index).unwrap();
    let kept: Vec<&str> = before
        .lines()
        .filter(|line| !line.contains("boards/day.html"))
        .collect();
    assert_eq!(
        kept.len() + 1,
        before.lines().count(),
        "the line was not there once"
    );
    fs::write(&index, kept.join("\n") + "\n").unwrap();
    let ran = design(&["check", text(&repository.path("."))]);
    assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
    assert!(
        ran.err.lines().any(|line| line.contains("boards/day.html")
            && line.contains("not listed in the Screens section of the index")),
        "{}",
        ran.err
    );
}
