#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{OPEN, RESOLVED, snapshot, tree};
use std::path::Path;
use std::process::Command;
use unbuilt::cli::run;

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

fn dir(path: impl AsRef<Path>) -> String {
    path.as_ref().to_str().unwrap().to_owned()
}

#[test]
fn list_prints_the_open_comment_with_all_a_person_needs_to_act_on_it() {
    let tree = tree();
    let ran = design(&["comments", "list", &dir(tree.path())]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let root = &dir(tree.path());
    for wanted in [
        "1 open comment on 1 board",
        "almanac/demo  comment 1  open",
        "almanac/boards/demo.html#comment-1",
        &format!("{root}/almanac/boards/demo.html"),
        &format!("{root}/almanac/screens/demo-running.html"),
        "flow:",
        "running",
        "1280 px wide, dark theme",
        "x 120, y 340, inside the screen, in its own CSS pixels",
        "a.al-pool__link",
        "target text:",
        "Make the link bigger",
        "    and blue",
        "comments reply",
        "comments resolve",
    ] {
        assert!(
            ran.out.contains(wanted),
            "missing {wanted:?} in\n{}",
            ran.out
        );
    }
    assert!(
        !ran.out.contains("Old note"),
        "a resolved comment is not listed"
    );
}

#[test]
fn list_all_adds_the_resolved_ones_with_their_replies_and_a_board_comment_says_where_its_point_is()
{
    let tree = tree();
    let ran = design(&["comments", "list", &dir(tree.path()), "--all"]);
    assert_eq!(ran.code, 0);
    assert!(ran.out.contains("2 comments on 1 board"), "{}", ran.out);
    assert!(ran.out.contains("Old note"));
    assert!(ran.out.contains("2026-12-01T15:00:00Z agent: Done"));
    assert!(
        ran.out
            .contains("none, the pin is on the board and not on a screen")
    );
    assert!(
        ran.out
            .contains("from the top-left corner of the flow's box")
    );
}

#[test]
fn list_with_nothing_open_says_so_and_says_what_is_hidden() {
    let tree = tree();
    tree.put("almanac/comments/demo.jsonl", &format!("{RESOLVED}\n"));
    let ran = design(&["comments", "list", &dir(tree.path())]);
    assert_eq!(ran.code, 0);
    assert!(ran.out.starts_with("No open comments (in "), "{}", ran.out);
    assert!(ran.out.contains("1 resolved. Add --all to list them."));

    let empty = common::tree();
    std::fs::remove_file(empty.path().join("almanac/comments/demo.jsonl")).unwrap();
    let ran = design(&["comments", "list", &dir(empty.path())]);
    assert!(ran.out.starts_with("No open comments (in "));
    assert!(!ran.out.contains("resolved"));
}

#[test]
fn list_board_narrows_and_json_prints_the_objects_with_their_link() {
    let tree = tree();
    let narrowed = design(&["comments", "list", &dir(tree.path()), "--board", "other"]);
    assert!(narrowed.out.starts_with("No open comments"));

    let json = design(&["comments", "list", &dir(tree.path()), "--all", "--json"]);
    assert_eq!(json.code, 0, "{}", json.err);
    let parsed: serde_json::Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(parsed.as_array().unwrap().len(), 2);
    assert_eq!(parsed[0]["product"], "almanac");
    assert_eq!(parsed[0]["board"], "demo");
    assert_eq!(parsed[0]["link"], "almanac/boards/demo.html#comment-1");
    assert_eq!(parsed[0]["id"], 1);
    assert_eq!(parsed[1]["replies"][0]["by"], "agent");

    let bad = design(&["comments", "list", &dir(tree.path()), "--board", "../x"]);
    assert_eq!(bad.code, 1);
}

#[test]
fn resolving_with_a_note_changes_one_line_and_the_list_then_drops_the_comment() {
    let tree = tree();
    let before = tree.read("almanac/comments/demo.jsonl");
    let ran = design(&[
        "comments",
        "resolve",
        &dir(tree.path()),
        "almanac",
        "demo",
        "1",
        "--note",
        "  The link is 24px now  ",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.out.trim(), "Resolved comment 1 on almanac/demo.");

    let after = tree.read("almanac/comments/demo.jsonl");
    let (before, after): (Vec<&str>, Vec<&str>) =
        (before.lines().collect(), after.lines().collect());
    assert_eq!(before.len(), after.len());
    assert_ne!(before[0], after[0]);
    assert_eq!(
        before[1], after[1],
        "the other comment's line is byte for byte the same"
    );
    assert!(after[0].contains(r#""status":"resolved""#));
    assert!(after[0].contains(r#""by":"agent","text":"The link is 24px now""#));

    let listed = design(&["comments", "list", &dir(tree.path())]);
    assert!(listed.out.starts_with("No open comments"), "{}", listed.out);
}

#[test]
fn reply_reopen_and_a_second_resolve_behave() {
    let tree = tree();
    let reply = design(&[
        "comments",
        "reply",
        &dir(tree.path()),
        "almanac",
        "demo",
        "1",
        "On it",
    ]);
    assert_eq!(reply.code, 0, "{}", reply.err);
    assert_eq!(reply.out.trim(), "Replied to comment 1 on almanac/demo.");
    assert!(
        tree.read("almanac/comments/demo.jsonl")
            .contains(r#""by":"agent","text":"On it""#)
    );

    let again = design(&[
        "comments",
        "resolve",
        &dir(tree.path()),
        "almanac",
        "demo",
        "2",
    ]);
    assert_eq!(again.code, 0);
    assert!(
        again
            .out
            .starts_with("Nothing changed: comment 2 on almanac/demo is already resolved.")
    );

    let reopened = design(&[
        "comments",
        "reopen",
        &dir(tree.path()),
        "almanac",
        "demo",
        "2",
        "--note",
        "Not done",
    ]);
    assert_eq!(reopened.out.trim(), "Reopened comment 2 on almanac/demo.");
    let listed = design(&["comments", "list", &dir(tree.path())]);
    assert!(
        listed.out.contains("2 open comments on 1 board"),
        "{}",
        listed.out
    );
    assert!(listed.out.contains("agent: Not done"));
}

#[test]
fn a_refused_change_exits_1_says_why_and_changes_nothing() {
    let tree = tree();
    let before = snapshot(tree.base());
    for (args, why) in [
        (
            vec!["reply", "almanac", "demo", "9", "x"],
            "there is no comment 9",
        ),
        (
            vec!["reply", "almanac", "nope", "1", "x"],
            "there is no such board",
        ),
        (
            vec!["reply", "nope", "demo", "1", "x"],
            "there is no such board",
        ),
        (
            vec!["reply", "almanac", "../demo", "1", "x"],
            "is not a name",
        ),
        (vec!["reply", "almanac", "demo", "0", "x"], "an id must be"),
        (
            vec!["reply", "almanac", "demo", "1", "   "],
            "must not be empty",
        ),
        (
            vec!["resolve", "almanac", "demo", "1", "--note", "\u{7}"],
            "character",
        ),
    ] {
        let root = dir(tree.path());
        let mut argv = vec!["comments", args[0], root.as_str()];
        argv.extend(&args[1..]);
        let ran = design(&argv);
        assert_eq!(ran.code, 1, "{args:?}: {}", ran.err);
        assert!(ran.err.starts_with("error: "), "{}", ran.err);
        assert!(ran.err.contains(why), "{args:?}: {}", ran.err);
        assert_eq!(ran.out, "");
    }
    assert_eq!(snapshot(tree.base()), before);
}

#[test]
fn a_broken_file_is_not_changed_and_the_error_says_how_to_find_the_problems() {
    let tree = tree();
    tree.put("almanac/comments/demo.jsonl", "garbage\n");
    let ran = design(&[
        "comments",
        "reply",
        &dir(tree.path()),
        "almanac",
        "demo",
        "1",
        "x",
    ]);
    assert_eq!(ran.code, 1);
    assert!(ran.err.contains("the comment file is broken"));
    assert!(ran.err.contains("comments check"));
    assert_eq!(tree.read("almanac/comments/demo.jsonl"), "garbage\n");

    let listed = design(&["comments", "list", &dir(tree.path())]);
    assert_eq!(listed.code, 1);
    assert!(
        listed
            .err
            .contains("almanac/comments/demo.jsonl:1: this line is not valid JSON")
    );
}

#[test]
fn a_folder_that_is_not_one_and_a_command_that_is_not_understood_exit_2() {
    let missing = design(&["comments", "list", "/no/such/folder/for/design"]);
    assert_eq!(missing.code, 2);
    assert!(missing.err.contains("is not a folder"));
    for argv in [
        &["comments", "list"][..],
        &["comments", "frobnicate"],
        &["nonsense"],
        &[],
    ] {
        let ran = design(argv);
        assert_eq!(ran.code, 2, "{argv:?}");
        assert!(!ran.err.is_empty());
    }
    let help = design(&["--help"]);
    assert_eq!(help.code, 0);
    assert!(help.out.contains("comments"));
}

#[test]
fn check_passes_a_good_tree_and_counts_what_it_read() {
    let tree = tree();
    let ran = design(&["comments", "check", &dir(tree.path())]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out.starts_with("ok: 2 comments in 1 files in "),
        "{}",
        ran.out
    );
}

#[test]
fn check_fails_for_each_kind_of_broken_file_and_names_file_line_and_reason() {
    let line = |mutate: &dyn Fn(&str) -> String| format!("{}\n", mutate(OPEN));
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "a line that does not parse",
            "not json\n".into(),
            "demo.jsonl:1: [comment] this line is not valid JSON",
        ),
        (
            "a duplicate id",
            format!("{OPEN}\n{OPEN}\n"),
            "demo.jsonl:2: [comment] id 1 is already used on line 1",
        ),
        (
            "an unknown flow",
            line(&|l| l.replace(r#""flow":"running""#, r#""flow":"gone""#)),
            "demo.jsonl:1: [comment] flow gone is not a flow of this board (its flows: running, idle)",
        ),
        (
            "a screen the flow does not show",
            line(&|l| l.replace("demo-running.html", "demo-idle.html")),
            "demo.jsonl:1: [comment] the flow running shows no frame of demo-idle.html",
        ),
        (
            "a width no frame has",
            line(&|l| l.replace(r#""width":1280"#, r#""width":640"#)),
            "demo.jsonl:1: [comment] no frame of demo-running.html in the flow running is 640 wide",
        ),
        (
            "a theme no frame has",
            line(&|l| {
                l.replace(
                    r#""flow":"running","screen":"demo-running.html""#,
                    r#""flow":"idle","screen":"demo-idle.html""#,
                )
            }),
            "demo.jsonl:1: [comment] no frame of demo-idle.html at 1280 in the flow idle is pinned to the dark theme",
        ),
    ];
    for (what, content, expected) in cases {
        let tree = tree();
        tree.put("almanac/comments/demo.jsonl", &content);
        let ran = design(&["comments", "check", &dir(tree.path())]);
        assert_eq!(ran.code, 1, "{what}");
        assert!(
            ran.err.contains(&format!("almanac/comments/{expected}")) || ran.err.contains(expected),
            "{what}: expected {expected:?} in\n{}",
            ran.err
        );
        assert!(ran.err.contains("problem(s) in the comments of"), "{what}");
        assert_eq!(ran.out, "", "{what}");
    }

    let tree = tree();
    tree.put("almanac/comments/ghost.jsonl", &format!("{RESOLVED}\n"));
    let ran = design(&["comments", "check", &dir(tree.path())]);
    assert_eq!(ran.code, 1);
    assert!(ran.err.contains(
        "almanac/comments/ghost.jsonl:1: [comment] there is no board almanac/boards/ghost.html"
    ));
}

#[test]
fn the_binary_runs_the_same_commands_and_its_exit_code_is_the_code() {
    let tree = tree();
    let binary = env!("CARGO_BIN_EXE_unbuilt");
    let listed = Command::new(binary)
        .args(["comments", "list", &dir(tree.path())])
        .output()
        .unwrap();
    assert_eq!(listed.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&listed.stdout).contains("comment 1  open"));

    tree.put("almanac/comments/demo.jsonl", "oops\n");
    let checked = Command::new(binary)
        .args(["comments", "check", &dir(tree.path())])
        .output()
        .unwrap();
    assert_eq!(checked.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&checked.stderr).contains("[comment]"));

    let usage = Command::new(binary).arg("nope").output().unwrap();
    assert_eq!(usage.status.code(), Some(2));
}

#[test]
fn guide_prints_the_guide_of_the_repository_byte_for_byte_from_any_folder() {
    let guide =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/guide.md")).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let ran = Command::new(env!("CARGO_BIN_EXE_unbuilt"))
        .arg("guide")
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert_eq!(ran.status.code(), Some(0));
    assert!(
        ran.stdout == guide,
        "the printed guide differs from assets/guide.md"
    );
    assert_eq!(String::from_utf8_lossy(&ran.stderr), "");
}
