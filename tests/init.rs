#![allow(clippy::unwrap_used, clippy::expect_used)]

//! `unbuilt init DIR PRODUCT`, which starts a product in a design folder from the example: what it
//! writes, what it renames, what it adds to `unbuilt.toml`, and every case where it writes nothing.

mod common;

use common::snapshot;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use unbuilt::cli::run;

const RELEASE: &str = env!("CARGO_PKG_VERSION");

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

/// What `unbuilt init DIR PRODUCT [--prefix PREFIX]` printed, with the folder `dir` named by
/// its path.
fn init(dir: &Path, product: &str, prefix: Option<&str>) -> Ran {
    let mut args = vec!["init", text(dir), product];
    if let Some(prefix) = prefix {
        args.extend(["--prefix", prefix]);
    }
    design(&args)
}

fn assert_started(ran: &Ran) {
    assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
    assert_eq!(ran.err, "");
}

/// Every file under `root` with its bytes, or none when `root` is not there.
fn state(root: &Path) -> Option<BTreeMap<String, Vec<u8>>> {
    root.exists().then(|| snapshot(root))
}

/// The text of every file under `root`, by its path from `root`.
fn texts(root: &Path) -> BTreeMap<String, String> {
    snapshot(root)
        .into_iter()
        .map(|(name, bytes)| (name, String::from_utf8(bytes).unwrap()))
        .collect()
}

/// The places in `haystack` where `needle` begins a name: nothing that a class or a word goes on
/// with, which is a letter, a digit, `_` or `-`, comes before it.
fn standing_alone(haystack: &str, needle: &str) -> Vec<usize> {
    haystack
        .match_indices(needle)
        .map(|(at, _)| at)
        .filter(|at| {
            haystack[..*at]
                .chars()
                .next_back()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == '-'))
        })
        .collect()
}

fn assert_current_and_clean(dir: &Path) {
    let generate = design(&["generate", text(dir), "--check"]);
    assert_eq!(generate.code, 0, "{}{}", generate.out, generate.err);
    assert!(!generate.out.contains("STALE"), "{}", generate.out);
    let check = design(&["check", text(dir)]);
    assert_eq!(check.code, 0, "{}{}", check.out, check.err);
    assert!(check.out.starts_with("ok:"), "{}", check.out);
}

#[test]
fn a_product_starts_in_an_empty_folder_and_generate_and_check_accept_it() {
    for (product, prefix, wanted) in [
        ("acme", None, "ac-"),
        ("acme-web2", Some("aw2-"), "aw2-"),
        ("b", None, "b-"),
        ("9acme", None, "ac-"),
        ("acme-web2", Some("web2-ac-"), "web2-ac-"),
    ] {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        let ran = init(&dir, product, prefix);
        assert_started(&ran);
        assert_current_and_clean(&dir);
        let toml = fs::read_to_string(dir.join("unbuilt.toml")).unwrap();
        assert!(
            toml.contains(&format!("[product.{product}]\nprefix = \"{wanted}\"\n")),
            "{product}: {toml}"
        );
        assert!(
            dir.join(product)
                .join(format!("{product}.tokens.json"))
                .is_file()
        );
        let button = fs::read_to_string(dir.join(product).join("components/button.css")).unwrap();
        assert!(
            button.contains(&format!(".{wanted}button")),
            "{product}: {button}"
        );
    }
}

#[test]
fn the_new_folder_has_no_trace_of_the_example_but_its_pages() {
    for (product, prefix) in [("acme", "ac-"), ("acme-web2", "aw2-")] {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        assert_started(&init(&dir, product, Some(prefix)));
        let shown = {
            let mut chars = product.chars();
            let first = chars.next().unwrap().to_uppercase().collect::<String>();
            format!("{first}{}", chars.as_str())
        };
        for (name, body) in texts(&dir) {
            assert!(
                !body.to_lowercase().contains("almanac"),
                "{product}: {name}"
            );
            assert!(
                standing_alone(&body, "al-").is_empty(),
                "{product}: {name} starts a name with al-"
            );
            assert!(!name.contains("almanac"), "{name}");
        }
        let index = &texts(&dir)[&format!("{product}/index.html")];
        assert!(
            index.contains(&format!("<title>{shown} design</title>")),
            "{index}"
        );
        assert!(index.contains(&format!(
            "<h1 class=\"ub-text-title-l\">{shown} design</h1>"
        )));
        assert!(index.contains(&format!(">{shown} design</a>")), "{index}");
        let source = &texts(&dir)[&format!("{product}/{product}.tokens.json")];
        assert!(
            source.contains(&format!("The design tokens of {shown},")),
            "{source}"
        );
        let screen = &texts(&dir)[&format!("{product}/screens/month-notes.html")];
        assert!(screen.contains(&format!("| {shown}</title>")), "{screen}");
        assert!(screen.contains(&format!("class=\"{prefix}app {prefix}screen text-body-m\"")));
    }
}

#[test]
fn a_look_alike_of_the_prefix_in_the_example_stays_as_it_was() {
    let tree = tempfile::tempdir().unwrap();
    let dir = tree.path().join("design");
    assert_started(&init(&dir, "acme", Some("zz-")));
    let files = texts(&dir);
    assert!(files["acme/index.html"].contains("width=device-width, initial-scale=1"));
    assert!(files["acme/components/button.html"].contains("<code>zz-is-hover</code>"));
}

/// The example's own files carry the path of their source from the root of this repository, and a
/// folder in a temporary place carries it from its own root. That one label is the only
/// difference between a product that `init` makes under the example's names and the example.
const EXAMPLE_LABEL: &str = "examples/almanac/almanac.tokens.json";
const FRESH_LABEL: &str = "almanac/almanac.tokens.json";

#[test]
fn the_example_comes_back_byte_for_byte_when_it_is_named_as_it_was() {
    let tree = tempfile::tempdir().unwrap();
    let dir = tree.path().join("design");
    assert_started(&init(&dir, "almanac", Some("al-")));
    let made = texts(&dir.join("almanac"));
    let example = texts(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/almanac"));
    let example: BTreeMap<String, String> = example
        .into_iter()
        .map(|(name, body)| (name, body.replace(EXAMPLE_LABEL, FRESH_LABEL)))
        .collect();
    assert_eq!(
        made.keys().collect::<Vec<_>>(),
        example.keys().collect::<Vec<_>>(),
        "the files differ"
    );
    for (name, body) in &example {
        assert_eq!(&made[name], body, "{name}");
    }
}

#[test]
fn it_prints_a_line_for_each_file_it_wrote_and_then_the_next_two_commands() {
    let tree = tempfile::tempdir().unwrap();
    let dir = tree.path().join("my design");
    let ran = init(&dir, "acme", None);
    assert_started(&ran);
    let lines: Vec<&str> = ran.out.lines().collect();
    let (closing, wrote) = lines.split_last().unwrap();
    let printed: Vec<PathBuf> = wrote
        .iter()
        .map(|line| {
            PathBuf::from(
                line.strip_prefix("wrote    ")
                    .unwrap_or_else(|| panic!("{line}")),
            )
        })
        .collect();
    let on_disk: BTreeSet<PathBuf> = snapshot(&dir).keys().map(|name| dir.join(name)).collect();
    assert_eq!(printed.iter().cloned().collect::<BTreeSet<_>>(), on_disk);
    assert_eq!(printed.len(), on_disk.len(), "a file is listed twice");
    assert_eq!(printed.last().unwrap(), &dir.join("unbuilt.toml"));
    assert!(
        closing.starts_with("Started the product acme."),
        "{closing}"
    );
    assert!(closing.contains("example's calendar screens"), "{closing}");
    assert!(
        closing.contains(&format!("`unbuilt serve '{}'`", dir.display())),
        "{closing}"
    );
    assert!(closing.contains("`unbuilt guide`"), "{closing}");
}

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_unbuilt"))
}

#[test]
fn the_files_are_the_same_whatever_the_working_directory_and_dot_is_the_folder() {
    let tree = tempfile::tempdir().unwrap();
    let (from_far, from_inside, from_beside) = (
        tree.path().join("far/design"),
        tree.path().join("inside/design"),
        tree.path().join("beside/design"),
    );
    let elsewhere = tree.path().join("elsewhere");
    for folder in [&elsewhere, &from_inside, &tree.path().join("beside/other")] {
        fs::create_dir_all(folder).unwrap();
    }
    let far = binary()
        .args(["init", text(&from_far), "acme"])
        .current_dir(&elsewhere)
        .output()
        .unwrap();
    assert!(
        far.status.success(),
        "{}",
        String::from_utf8_lossy(&far.stderr)
    );
    let inside = binary()
        .args(["init", ".", "acme"])
        .current_dir(&from_inside)
        .output()
        .unwrap();
    assert!(
        inside.status.success(),
        "{}",
        String::from_utf8_lossy(&inside.stderr)
    );
    let beside = binary()
        .args(["init", "../design", "acme"])
        .current_dir(tree.path().join("beside/other"))
        .output()
        .unwrap();
    assert!(
        beside.status.success(),
        "{}",
        String::from_utf8_lossy(&beside.stderr)
    );
    let made = snapshot(&from_far);
    assert_eq!(snapshot(&from_inside), made);
    assert_eq!(snapshot(&from_beside), made);
    let said = String::from_utf8(inside.stdout).unwrap();
    assert!(
        said.starts_with("wrote    acme/acme.tokens.json\n"),
        "{said}"
    );
    assert!(said.contains("wrote    unbuilt.toml\n"), "{said}");
    assert!(said.contains("`unbuilt serve .`"), "{said}");
    let checked = binary()
        .args(["generate", ".", "--check"])
        .current_dir(&from_inside)
        .output()
        .unwrap();
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stdout)
    );
    let checked = binary()
        .args(["check", "."])
        .current_dir(&from_inside)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&checked.stdout).starts_with("ok:"));
}

#[test]
fn a_second_product_joins_a_folder_that_has_one_and_leaves_the_first_alone() {
    for tail in ["", "\n", "\n\n"] {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        assert_started(&init(&dir, "acme", None));
        let file = dir.join("unbuilt.toml");
        let body = fs::read_to_string(&file).unwrap();
        fs::write(&file, format!("{}{tail}", body.trim_end_matches('\n'))).unwrap();
        let before_file = fs::read(&file).unwrap();
        let first = state(&dir.join("acme")).unwrap();
        let ran = init(&dir, "acme-web2", Some("aw2-"));
        assert_started(&ran);
        let after_file = fs::read(&file).unwrap();
        assert!(after_file.starts_with(&before_file), "{tail:?}");
        assert!(ran.out.contains(&format!("wrote    {}\n", file.display())));
        let text = String::from_utf8(after_file).unwrap();
        assert!(
            text.ends_with("\n\n[product.acme-web2]\nprefix = \"aw2-\"\n"),
            "{text}"
        );
        assert_eq!(state(&dir.join("acme")).unwrap(), first);
        assert_current_and_clean(&dir);
        assert!(dir.join("acme-web2/acme-web2.tokens.json").is_file());
    }
}

#[test]
fn a_second_product_keeps_the_forbid_list_and_the_comments_of_the_file() {
    let tree = tempfile::tempdir().unwrap();
    let dir = tree.path().join("design");
    fs::create_dir_all(&dir).unwrap();
    let before = format!(
        "unbuilt = \"{RELEASE}\"\n# where the app lives\nforbid = [\"../app\", \"web/app\"]\n\n\
         [product.acme-old]   # trailing\nprefix = \"ao-\"\n"
    );
    fs::write(dir.join("unbuilt.toml"), &before).unwrap();
    assert_started(&init(&dir, "acme", None));
    let after = fs::read_to_string(dir.join("unbuilt.toml")).unwrap();
    assert_eq!(
        after,
        format!("{before}\n[product.acme]\nprefix = \"ac-\"\n")
    );
    let settings = unbuilt::settings::Settings::parse_for(&after, RELEASE).unwrap();
    assert_eq!(settings.forbid, ["../app", "web/app"]);
    assert_eq!(settings.products.len(), 2);
}

/// A design folder that a refusal is tried on, and what it held.
struct Case {
    tree: tempfile::TempDir,
}

impl Case {
    fn new() -> Case {
        Case {
            tree: tempfile::tempdir().unwrap(),
        }
    }

    fn dir(&self) -> PathBuf {
        self.tree.path().join("design")
    }

    fn put(&self, relative: &str, body: &str) {
        let path = self.dir().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }

    /// Runs `unbuilt init` with `args` after the folder, and says nothing was written.
    fn refused(&self, args: &[&str], says: &str) {
        let before = state(self.tree.path());
        let dir = self.dir();
        let mut argv = vec!["init", text(&dir)];
        argv.extend_from_slice(args);
        let ran = design(&argv);
        assert_eq!(ran.code, 2, "{args:?}: {}{}", ran.out, ran.err);
        assert_eq!(ran.out, "", "{args:?}");
        assert!(
            ran.err.contains(says),
            "{args:?}: wanted {says:?} in\n{}",
            ran.err
        );
        assert_eq!(state(self.tree.path()), before, "{args:?} wrote something");
    }
}

#[test]
fn a_product_folder_that_is_there_is_never_overwritten() {
    let case = Case::new();
    case.put("acme/index.html", "mine");
    case.refused(
        &["acme"],
        "acme is there already, and `unbuilt init` never overwrites",
    );
    let empty = Case::new();
    fs::create_dir_all(empty.dir().join("acme")).unwrap();
    empty.refused(&["acme"], "never overwrites");
    let file = Case::new();
    file.put("acme", "a file where the folder goes");
    file.refused(&["acme"], "never overwrites");
}

#[test]
fn a_product_that_the_settings_file_names_already_is_refused() {
    let case = Case::new();
    case.put("unbuilt.toml", "[product.acme]\nprefix = \"ac-\"\n");
    case.refused(
        &["acme"],
        "has [product.acme] already, and `unbuilt init` never overwrites",
    );
    let quoted = Case::new();
    quoted.put("unbuilt.toml", "[product.\"acme\"]\nprefix = \"ac-\"\n");
    quoted.refused(&["acme", "--prefix", "am-"], "has [product.acme] already");
}

#[test]
fn a_prefix_that_another_product_of_the_file_has_is_refused() {
    let case = Case::new();
    case.put("unbuilt.toml", "[product.acme]\nprefix = \"ac-\"\n");
    case.refused(
        &["acme-web"],
        "gives the prefix ac- to the product acme already",
    );
    case.refused(
        &["acme-web", "--prefix", "ac-"],
        "Give another with --prefix",
    );
}

#[test]
fn a_name_that_is_no_product_name_is_refused_and_nothing_is_made() {
    let long = "a".repeat(65);
    let says =
        "a product name is lower-case letters, digits and dashes, starts with a letter or a digit";
    for name in [
        "Acme",
        "ac_me",
        "ac/me",
        "../acme",
        "ac me",
        "",
        "acme.web",
        long.as_str(),
    ] {
        Case::new().refused(&[name], says);
    }
    Case::new().refused(&["--", "-acme"], says);
}

#[test]
fn a_prefix_that_breaks_a_rule_or_meets_the_tools_classes_is_refused_and_nothing_is_made() {
    for (prefix, says) in [
        (
            "AC-",
            "a class prefix is words of lower-case letters and digits",
        ),
        ("ac", "a class prefix is words"),
        ("ac_", "a class prefix is words"),
        ("ac--", "a class prefix is words"),
        ("2c-", "a class prefix is words"),
        ("", "a class prefix is words"),
        (
            "ub-",
            "the classes of the tool start with it, such as ub-text-body-m",
        ),
        (
            "site-",
            "the classes of the tool start with it, such as site-header",
        ),
        (
            "spec-",
            "the classes of the tool start with it, such as spec-caption",
        ),
        (
            "board-",
            "the classes of the tool start with it, such as board-boards",
        ),
        (
            "board-x-",
            "inside board-, which is a family of class names that the tool owns",
        ),
        (
            "text-",
            "inside text-, which is a family of class names that the tool owns",
        ),
        ("text-title-", "inside text-"),
        (
            "ub-text-",
            "the classes of the tool start with it, such as ub-text-body-m",
        ),
        (
            "layer-",
            "the classes of the tool start with it, such as layer-wide",
        ),
    ] {
        let case = Case::new();
        case.refused(&["acme", "--prefix", prefix], says);
    }
}

#[test]
fn a_name_with_no_usable_default_prefix_is_refused_and_asks_for_one() {
    for (name, says) in [
        ("ub-acme", "the prefix ub- is no prefix for a product"),
        (
            "42",
            "the name 42 has no letter to start a class prefix from",
        ),
    ] {
        let case = Case::new();
        case.refused(&[name], says);
        case.refused(&[name], "Give one with --prefix, such as --prefix ac-");
    }
    let case = Case::new();
    assert_started(&init(&case.dir(), "ub-acme", Some("ua-")));
    assert_current_and_clean(&case.dir());
}

#[test]
fn a_settings_file_that_cannot_be_used_stops_init_before_it_writes() {
    let other = Case::new();
    other.put(
        "unbuilt.toml",
        "unbuilt = \"0.0.1\"\n[product.acme-old]\nprefix = \"ao-\"\n",
    );
    other.put("acme-old/index.html", "x");
    other.refused(&["acme"], "draws this folder with unbuilt 0.0.1");
    other.refused(&["acme"], &format!("this is unbuilt {RELEASE}"));
    for (body, says) in [
        ("bogus = 1\n", "unbuilt.toml is not valid: "),
        ("forbid = [\n", "unbuilt.toml is not valid: "),
        ("[product.acme-old]\nprefix = \"\"\n", "an empty prefix"),
        ("unbuilt = \"0.3\"\n", "is not a release"),
        (
            "[product.acme-old]\nprefix = \"ao-\"\ntitle = \"\"\n",
            "gives the product acme-old a title that cannot be used",
        ),
    ] {
        let case = Case::new();
        case.put("unbuilt.toml", body);
        case.refused(&["acme"], says);
    }
    let inline = Case::new();
    inline.put(
        "unbuilt.toml",
        "product = { acme-old = { prefix = \"ao-\" } }\n",
    );
    inline.refused(&["acme"], "cannot add [product.acme] at the end of");
    inline.refused(
        &["acme"],
        "Add the table by hand: [product.acme] with the key prefix = \"ac-\"",
    );
    inline.refused(
        &["acme", "--title", "ACME \"X\""],
        "Add the table by hand: [product.acme] with the keys prefix = \"ac-\" and title = \"ACME \\\"X\\\"\"",
    );
}

#[test]
fn a_design_folder_that_is_a_file_or_an_unreadable_path_is_refused() {
    let case = Case::new();
    fs::write(case.dir(), "not a folder").unwrap();
    case.refused(&["acme"], "is not a folder");
    let below = Case::new();
    fs::write(below.dir(), "not a folder").unwrap();
    let inside = below.dir().join("deeper");
    let before = state(below.tree.path());
    let ran = init(&inside, "acme", None);
    assert_eq!(ran.code, 2, "{}{}", ran.out, ran.err);
    assert_eq!(ran.out, "");
    assert_eq!(state(below.tree.path()), before);
}

#[test]
fn a_refusal_exits_2_with_the_error_first_and_says_nothing_was_written() {
    let case = Case::new();
    case.put("acme/index.html", "mine");
    let dir = case.dir();
    let ran = design(&["init", text(&dir), "acme"]);
    let lines: Vec<&str> = ran.err.lines().collect();
    assert!(lines[0].starts_with("error: "), "{lines:?}");
    assert_eq!(lines.last(), Some(&"Nothing was written."));
}

#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_written_stops_the_run_and_says_no_file_was_written() {
    use std::os::unix::fs::PermissionsExt;
    let case = Case::new();
    let dir = case.dir();
    fs::create_dir_all(&dir).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    let permissions_hold = fs::write(dir.join("probe"), "").is_err();
    let ran = init(&dir, "acme", None);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    if !permissions_hold {
        return;
    }
    assert_eq!(ran.code, 2, "{}{}", ran.out, ran.err);
    assert_eq!(ran.out, "");
    assert!(
        ran.err.starts_with("error: could not write "),
        "{}",
        ran.err
    );
    assert!(ran.err.ends_with("No file was written.\n"), "{}", ran.err);
    assert_eq!(snapshot(&dir), BTreeMap::new());
}

#[test]
fn a_started_product_can_be_started_again_under_another_name_and_the_pages_do_not_link_across() {
    let tree = tempfile::tempdir().unwrap();
    let dir = tree.path().join("design");
    assert_started(&init(&dir, "acme", None));
    assert_started(&init(&dir, "acme-web2", Some("aw2-")));
    for (product, other) in [("acme", "acme-web2"), ("acme-web2", "acme")] {
        for (name, body) in texts(&dir.join(product)) {
            assert!(!body.contains(&format!("{other}/")), "{product}/{name}");
        }
    }
    assert_current_and_clean(&dir);
}

mod title {
    use super::*;

    /// A title that holds a quote, a backslash, an ampersand, a tag and an apostrophe, which a
    /// TOML string, a JSON string and a page each spell their own way.
    const AWKWARD: &str = "Cats & \"Dogs\" \\ <1> O'Neil";
    const AWKWARD_IN_TOML: &str = "title = \"Cats & \\\"Dogs\\\" \\\\ <1> O'Neil\"\n";
    const AWKWARD_IN_A_PAGE: &str = "Cats &amp; &quot;Dogs&quot; \\ &lt;1&gt; O&#x27;Neil";
    const AWKWARD_IN_JSON: &str = "Cats & \\\"Dogs\\\" \\\\ <1> O'Neil";
    const NEW_FILE: &str =
        "# Text that no page or stylesheet may hold, such as the path of the app.\nforbid = []\n\n";

    /// `unbuilt init DIR PRODUCT --prefix PREFIX --title TITLE`.
    fn init_titled(dir: &Path, product: &str, prefix: &str, title: &str) -> Ran {
        design(&[
            "init",
            text(dir),
            product,
            "--prefix",
            prefix,
            "--title",
            title,
        ])
    }

    fn stale(ran: &Ran) -> Vec<String> {
        ran.out
            .lines()
            .filter_map(|line| line.strip_prefix("STALE"))
            .map(|rest| rest.trim().to_owned())
            .collect()
    }

    #[test]
    fn a_title_is_a_key_of_the_new_table_and_the_folder_that_results_is_current_and_clean() {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        let ran = init_titled(&dir, "acme-web", "aw-", "ACME Web");
        assert_started(&ran);
        assert_eq!(
            fs::read_to_string(dir.join("unbuilt.toml")).unwrap(),
            format!(
                "unbuilt = \"{RELEASE}\"\n{NEW_FILE}[product.acme-web]\nprefix = \"aw-\"\ntitle = \"ACME Web\"\n"
            )
        );
        assert_current_and_clean(&dir);
        let settings = unbuilt::settings::read(&dir).unwrap();
        let read = settings.products["acme-web"].title.as_ref();
        assert_eq!(read.map(|title| title.as_str()), Some("ACME Web"));
    }

    #[test]
    fn the_pages_say_the_title_where_the_example_says_almanac_and_nowhere_say_the_derived_name() {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        assert_started(&init_titled(&dir, "acme-web", "aw-", "ACME Web"));
        let files = texts(&dir);
        for (name, body) in &files {
            assert!(!body.contains("Acme-web"), "{name}");
            assert!(!body.to_lowercase().contains("almanac"), "{name}");
        }
        let header =
            "<a class=\"site-title ub-text-title-s\" href=\"index.html\">ACME Web design</a>";
        for page in ["index.html", "raw.html", "semantic.html"] {
            assert!(
                files[&format!("acme-web/{page}")].contains(header),
                "{page}"
            );
        }
        assert!(files["acme-web/index.html"].contains("<title>ACME Web design</title>"));
        assert!(
            files["acme-web/index.html"]
                .contains("<h1 class=\"ub-text-title-l\">ACME Web design</h1>")
        );
        assert!(files["acme-web/raw.html"].contains("<title>Raw tokens - ACME Web design</title>"));
        assert!(files["acme-web/boards/day.html"].contains("ACME Web design</a>"));
        assert!(
            files["acme-web/screens/day-open.html"]
                .contains("<title>Monday, 1 March | ACME Web</title>")
        );
        assert!(files["acme-web/components/top-bar.html"].contains("</svg>ACME Web</a>"));
    }

    #[test]
    fn a_titled_product_is_the_untitled_one_with_the_name_written_as_each_kind_of_file_spells_it() {
        let plain = tempfile::tempdir().unwrap();
        let named = tempfile::tempdir().unwrap();
        assert_started(&init(&plain.path().join("d"), "acme-web", Some("aw-")));
        assert_started(&init_titled(
            &named.path().join("d"),
            "acme-web",
            "aw-",
            AWKWARD,
        ));
        let (before, after) = (
            texts(&plain.path().join("d")),
            texts(&named.path().join("d")),
        );
        assert_eq!(
            before.keys().collect::<Vec<_>>(),
            after.keys().collect::<Vec<_>>()
        );
        let mut changed = 0;
        for (name, old) in &before {
            let expected = if name == "unbuilt.toml" {
                format!("{old}{AWKWARD_IN_TOML}")
            } else if name.ends_with(".html") {
                old.replace("Acme-web", AWKWARD_IN_A_PAGE)
            } else if name.ends_with(".json") {
                old.replace("Acme-web", AWKWARD_IN_JSON)
            } else {
                old.clone()
            };
            assert_eq!(after[name], expected, "{name}");
            changed += usize::from(after[name] != *old);
        }
        assert_eq!(
            changed, 14,
            "twelve pages, the token source and unbuilt.toml"
        );
        assert_current_and_clean(&named.path().join("d"));
    }

    #[test]
    fn a_title_with_a_quote_or_a_backslash_is_a_valid_token_source_and_a_valid_settings_file() {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        assert_started(&init_titled(&dir, "acme-web", "aw-", AWKWARD));
        let source = fs::read_to_string(dir.join("acme-web/acme-web.tokens.json")).unwrap();
        let source: serde_json::Value = serde_json::from_str(&source).unwrap();
        let described = source["$description"].as_str().unwrap();
        assert!(
            described.starts_with(&format!("The design tokens of {AWKWARD}, the example")),
            "{described}"
        );
        let settings = unbuilt::settings::read(&dir).unwrap();
        let read = settings.products["acme-web"].title.as_ref();
        assert_eq!(read.map(|title| title.as_str()), Some(AWKWARD));
    }

    #[test]
    fn the_spaces_at_the_ends_of_a_title_are_not_written() {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        assert_started(&init_titled(&dir, "acme-web", "aw-", "  ACME Web  "));
        let toml = fs::read_to_string(dir.join("unbuilt.toml")).unwrap();
        assert!(toml.ends_with("title = \"ACME Web\"\n"), "{toml}");
        assert!(
            texts(&dir)["acme-web/index.html"]
                .contains("<h1 class=\"ub-text-title-l\">ACME Web design</h1>")
        );
    }

    #[test]
    fn a_second_product_with_a_title_joins_a_folder_that_has_one_and_keeps_its_bytes() {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        assert_started(&init(&dir, "acme", None));
        let file = dir.join("unbuilt.toml");
        let before = fs::read_to_string(&file).unwrap();
        let first = state(&dir.join("acme")).unwrap();
        assert_started(&init_titled(&dir, "acme-web", "aw-", AWKWARD));
        let after = fs::read_to_string(&file).unwrap();
        assert_eq!(
            after,
            format!("{before}\n[product.acme-web]\nprefix = \"aw-\"\n{AWKWARD_IN_TOML}")
        );
        assert_eq!(state(&dir.join("acme")).unwrap(), first);
        assert_current_and_clean(&dir);
        let settings = unbuilt::settings::read(&dir).unwrap();
        assert_eq!(settings.products["acme"].title, None);
        assert!(settings.products["acme-web"].title.is_some());
    }

    #[test]
    fn without_a_title_init_writes_no_title_key_and_the_names_the_folder_gives() {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        assert_started(&init(&dir, "acme-web", Some("aw-")));
        assert_eq!(
            fs::read_to_string(dir.join("unbuilt.toml")).unwrap(),
            format!("unbuilt = \"{RELEASE}\"\n{NEW_FILE}[product.acme-web]\nprefix = \"aw-\"\n")
        );
        let header =
            "<a class=\"site-title ub-text-title-s\" href=\"index.html\">Acme-web design</a>";
        assert!(texts(&dir)["acme-web/index.html"].contains(header));
        assert!(
            unbuilt::settings::read(&dir).unwrap().products["acme-web"]
                .title
                .is_none()
        );
    }

    #[test]
    fn a_title_that_is_no_title_is_a_usage_error_and_writes_nothing() {
        let long = "x".repeat(81);
        let cases = [
            (
                "",
                "a title is the name that the pages show, and this one is empty or only spaces",
            ),
            (
                "   ",
                "a title is the name that the pages show, and this one is empty or only spaces",
            ),
            (
                "A\nB",
                "a title is one line of text, and this one has a line break or another control character",
            ),
            (
                "A\tB",
                "a title is one line of text, and this one has a line break or another control character",
            ),
            (
                long.as_str(),
                "a title is at most 80 characters, and this one has 81",
            ),
        ];
        for (value, says) in cases {
            for existing in [false, true] {
                let case = Case::new();
                if existing {
                    case.put(
                        "unbuilt.toml",
                        &format!("unbuilt = \"{RELEASE}\"\n\n[product.p]\nprefix = \"p-\"\n"),
                    );
                }
                case.refused(&["acme", "--title", value], says);
                case.refused(
                    &["acme", "--prefix", "ac-", "--title", value],
                    "--title <TEXT>",
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_title_that_is_not_text_is_a_usage_error_and_writes_nothing() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        let args: Vec<OsString> = vec![
            "unbuilt".into(),
            "init".into(),
            dir.clone().into_os_string(),
            "acme".into(),
            "--title".into(),
            OsString::from_vec(vec![b'A', 0xff]),
        ];
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(args, &mut out, &mut err), 2);
        assert!(out.is_empty());
        let err = String::from_utf8(err).unwrap();
        assert!(err.starts_with("error: invalid UTF-8"), "{err}");
        assert!(!dir.exists());
    }

    #[test]
    fn a_title_added_later_changes_the_headers_and_the_token_pages_and_no_page_a_person_wrote() {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        assert_started(&init(&dir, "acme-web", Some("aw-")));
        let file = dir.join("unbuilt.toml");
        let toml = fs::read_to_string(&file).unwrap();
        fs::write(
            &file,
            toml.replace(
                "prefix = \"aw-\"\n",
                "prefix = \"aw-\"\ntitle = \"ACME Web\"\n",
            ),
        )
        .unwrap();
        let before = texts(&dir);
        let ran = design(&["generate", text(&dir), "--check"]);
        assert_eq!(ran.code, 1, "{}{}", ran.out, ran.err);
        let mut expected: Vec<String> = before
            .keys()
            .filter(|name| name.ends_with(".html") && !name.contains("/screens/"))
            .map(|name| dir.join(name).display().to_string())
            .collect();
        expected.sort();
        let mut found = stale(&ran);
        found.sort();
        assert_eq!(found, expected);
        assert_eq!(design(&["check", text(&dir)]).code, 0);

        let ran = design(&["generate", text(&dir)]);
        assert_eq!(ran.code, 0, "{}{}", ran.out, ran.err);
        let after = texts(&dir);
        let changed: Vec<String> = after
            .iter()
            .filter(|(name, body)| before[*name] != **body)
            .map(|(name, _)| dir.join(name).display().to_string())
            .collect();
        assert_eq!(changed, expected);
        let index = &after["acme-web/index.html"];
        assert!(
            index.contains("href=\"index.html\">ACME Web design</a>"),
            "{index}"
        );
        assert!(index.contains("<title>Acme-web design</title>"), "{index}");
        assert!(
            index.contains("<h1 class=\"ub-text-title-l\">Acme-web design</h1>"),
            "{index}"
        );
        assert_current_and_clean(&dir);
    }

    #[test]
    fn the_check_does_not_compare_the_title_or_the_h1_of_a_page_with_the_name_of_the_product() {
        let tree = tempfile::tempdir().unwrap();
        let dir = tree.path().join("design");
        assert_started(&init_titled(&dir, "acme-web", "aw-", "ACME Web"));
        let path = dir.join("acme-web/index.html");
        let index = fs::read_to_string(&path).unwrap();
        let other = index
            .replace(
                "<title>ACME Web design</title>",
                "<title>Something else</title>",
            )
            .replace(
                "<h1 class=\"ub-text-title-l\">ACME Web design</h1>",
                "<h1 class=\"ub-text-title-l\">Another name</h1>",
            );
        assert_ne!(other, index);
        fs::write(&path, other).unwrap();
        assert_current_and_clean(&dir);
    }
}
