#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{OPEN, RESOLVED, Tree, snapshot, tree};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;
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
            .contains("from the top-left corner of the state's box")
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
fn serve_exits_2_for_a_folder_that_is_not_one_and_1_for_a_port_it_cannot_listen_on() {
    let tree = tree();
    let file = tree.put("almanac/a.txt", "x");
    for not_one in [dir(tree.path().join("missing")), dir(&file)] {
        let ran = design(&["serve", &not_one, "0"]);
        assert_eq!(ran.code, 2, "{not_one}: {}", ran.err);
        assert_eq!(ran.err, format!("error: {not_one} is not a folder\n"));
        assert_eq!(ran.out, "");
    }
    let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let ran = design(&["serve", &dir(tree.path()), &port]);
    assert_eq!(ran.code, 1, "{}", ran.err);
    assert!(
        ran.err.starts_with(&format!(
            "error: could not serve {} on 127.0.0.1:{port} (",
            dir(tree.path())
        )),
        "{}",
        ran.err
    );
    assert_eq!(ran.out, "");
}

/// A running `unbuilt serve`, stopped when it goes out of scope.
struct Serving {
    child: Child,
    port: u16,
}

impl Drop for Serving {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

fn serving(folder: &str, flags: &[&str]) -> Serving {
    let mut child = Command::new(env!("CARGO_BIN_EXE_unbuilt"))
        .args(["serve", folder, "0"])
        .args(flags)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line).ok();
        sender.send(line).ok();
    });
    let mut serving = Serving { child, port: 0 };
    let line = receiver
        .recv_timeout(Duration::from_secs(30))
        .unwrap_or_else(|_| panic!("serve printed no address"));
    serving.port = line
        .trim()
        .strip_prefix("http://127.0.0.1:")
        .and_then(|rest| rest.split('/').next())
        .and_then(|port| port.parse().ok())
        .unwrap_or_else(|| panic!("not an address: {line:?}"));
    serving
}

/// The whole answer to one request, head and body together.
fn ask(port: u16, method: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).unwrap();
    String::from_utf8(answer).unwrap()
}

#[test]
fn serve_updates_open_pages_unless_it_is_told_not_to_with_no_reload() {
    let tree = tree();
    let folder = dir(tree.path());

    let live = serving(&folder, &[]);
    let page = ask(live.port, "GET", "/almanac/boards/demo.html");
    assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
    assert!(page.contains("<script data-since=") && page.contains("unbuilt:change"));
    let stream = ask(live.port, "HEAD", "/__changes");
    assert!(stream.starts_with("HTTP/1.1 200 OK"), "{stream}");
    assert!(stream.contains("Content-Type: text/event-stream"));

    let plain = serving(&folder, &["--no-reload"]);
    let page = ask(plain.port, "GET", "/almanac/boards/demo.html");
    assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");
    assert!(page.ends_with(common::BOARD), "the file as it is");
    assert!(!page.contains("<script"));
    let stream = ask(plain.port, "GET", "/__changes");
    assert!(stream.starts_with("HTTP/1.1 404 Not Found"), "{stream}");

    let missing = Command::new(env!("CARGO_BIN_EXE_unbuilt"))
        .args(["serve", "--no-reload", &dir(tree.path().join("missing"))])
        .output()
        .unwrap();
    assert_eq!(
        missing.status.code(),
        Some(2),
        "the flag may come before the folder"
    );
}

fn serving_with_line(folder: &str, flags: &[&str]) -> (Serving, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_unbuilt"))
        .args(["serve", folder, "0"])
        .args(flags)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(stdout).read_line(&mut line).ok();
        sender.send(line).ok();
    });
    let mut serving = Serving { child, port: 0 };
    let line = receiver
        .recv_timeout(Duration::from_secs(30))
        .unwrap_or_else(|_| panic!("serve printed no address"));
    let trimmed = line.trim().to_owned();
    serving.port = trimmed
        .strip_prefix("http://")
        .and_then(|rest| rest.split('/').next())
        .and_then(|host_port| host_port.rsplit_once(':'))
        .and_then(|(_, port)| port.parse().ok())
        .unwrap_or_else(|| panic!("not an address: {line:?}"));
    (serving, trimmed)
}

#[test]
fn serve_bind_supports_non_loopback_and_localhost_and_rejects_invalid_addresses() {
    let tree = tree();
    let folder = dir(tree.path());

    for bad in ["not-an-ip", "127.0.0.1:8765", ""] {
        let ran = design(&["serve", &folder, "0", "--bind", bad]);
        assert_eq!(ran.code, 2, "--bind {bad:?}: {}", ran.err);
        assert!(
            ran.err.contains("not an IP address or localhost"),
            "{}",
            ran.err
        );
        assert_eq!(ran.out, "");
    }

    let (local, local_line) = serving_with_line(&folder, &["--bind", "LocalHost", "--no-reload"]);
    assert_eq!(
        local_line,
        format!("http://127.0.0.1:{}/almanac/", local.port)
    );
    drop(local);

    let (open, open_line) = serving_with_line(&folder, &["--bind", "0.0.0.0", "--no-reload"]);
    assert_eq!(open_line, format!("http://0.0.0.0:{}/almanac/", open.port));
    let lan_host = format!("192.168.1.106:{}", open.port);
    let mut stream = TcpStream::connect(("127.0.0.1", open.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "GET /almanac/index.html HTTP/1.1\r\nHost: {lan_host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut page = Vec::new();
    stream.read_to_end(&mut page).unwrap();
    let page = String::from_utf8(page).unwrap();
    assert!(page.starts_with("HTTP/1.1 200 OK"), "{page}");

    let body = r#"{"op":"add","flow":"idle","screen":null,"width":null,"theme":null,"x":5,"y":6,"text":"LAN comment"}"#;
    let mut stream = TcpStream::connect(("127.0.0.1", open.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    write!(
        stream,
        "POST /__comments/almanac/demo HTTP/1.1\r\n\
         Host: {lan_host}\r\n\
         Origin: http://{lan_host}\r\n\
         Content-Type: application/json\r\n\
         X-Design-Comments: 1\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut saved = Vec::new();
    stream.read_to_end(&mut saved).unwrap();
    let saved = String::from_utf8(saved).unwrap();
    assert!(saved.starts_with("HTTP/1.1 200 OK"), "{saved}");
    assert!(
        tree.read("almanac/comments/demo.jsonl")
            .contains("LAN comment")
    );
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
            "an unknown state",
            line(&|l| l.replace(r#""flow":"running""#, r#""flow":"gone""#)),
            "demo.jsonl:1: [comment] flow gone is not a state of this board (its states: running, idle)",
        ),
        (
            "a screen the state does not show",
            line(&|l| l.replace("demo-running.html", "demo-idle.html")),
            "demo.jsonl:1: [comment] the state running shows no frame of demo-idle.html",
        ),
        (
            "a width no frame has",
            line(&|l| l.replace(r#""width":1280"#, r#""width":640"#)),
            "demo.jsonl:1: [comment] no frame of demo-running.html in the state running is 640 wide",
        ),
        (
            "a theme no frame has",
            line(&|l| {
                l.replace(
                    r#""flow":"running","screen":"demo-running.html""#,
                    r#""flow":"idle","screen":"demo-idle.html""#,
                )
            }),
            "demo.jsonl:1: [comment] no frame of demo-idle.html at 1280 in the state idle is pinned to the dark theme",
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

fn line(id: u32, status: &str) -> String {
    let from = r#""id":1,"status":"open""#;
    OPEN.replace(from, &format!(r#""id":{id},"status":"{status}""#))
}

fn put_lines(tree: &Tree, path: &str, lines: &[&str]) {
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    tree.put(path, &text);
}

fn prune(tree: &Tree, more: &[&str]) -> Ran {
    let root = dir(tree.path());
    let mut argv = vec!["comments", "prune", root.as_str()];
    argv.extend(more);
    design(&argv)
}

/// A second product, `zeta`, with the boards `demo` and `other` of the same markup.
fn add_zeta(tree: &Tree) {
    tree.put("zeta/boards/demo.html", common::BOARD);
    tree.put("zeta/boards/other.html", common::BOARD);
}

#[test]
fn prune_removes_the_resolved_comments_and_every_open_line_stays_byte_for_byte() {
    let tree = tree();
    let (one, three) = (line(1, "open"), line(3, "open"));
    put_lines(
        &tree,
        "almanac/comments/demo.jsonl",
        &[&one, RESOLVED, &three, &line(4, "resolved")],
    );
    let ran = prune(&tree, &[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(
        ran.out,
        "Removed 2 resolved comments from almanac/demo. 2 comments stay.\n\
         Removed 2 resolved comments from 1 file. 2 comments stay.\n"
    );
    let after = tree.read("almanac/comments/demo.jsonl");
    assert_eq!(after, format!("{one}\n{three}\n{{\"deleted\":4}}\n"));
    assert!(!after.contains("Done"), "the reply goes with its comment");

    let checked = design(&["comments", "check", &dir(tree.path())]);
    assert_eq!(checked.code, 0, "{}", checked.err);
    let listed = design(&["comments", "list", &dir(tree.path()), "--all"]);
    assert!(
        listed.out.contains("2 comments on 1 board"),
        "{}",
        listed.out
    );
}

#[test]
fn prune_holds_back_the_number_of_a_resolved_comment_only_when_no_comment_is_above_it() {
    let (one, two, three) = (line(1, "open"), line(2, "open"), line(3, "open"));
    let (r2, r3) = (line(2, "resolved"), line(3, "resolved"));
    let held = |n: u32| format!("{{\"deleted\":{n}}}");
    let (held5, held7) = (held(5), held(7));
    let cases: Vec<(&str, Vec<&str>, String)> = vec![
        (
            "the largest was not resolved",
            vec![&one, &r2, &three],
            format!("{one}\n{three}\n"),
        ),
        (
            "the largest was resolved",
            vec![&one, &two, &r3],
            format!("{one}\n{two}\n{}\n", held(3)),
        ),
        (
            "the top two were resolved",
            vec![&one, &r2, &r3],
            format!("{one}\n{}\n", held(3)),
        ),
        (
            "a number was held back already, above the resolved one",
            vec![&one, &r2, &held7],
            format!("{one}\n{}\n", held(7)),
        ),
        (
            "a number was held back already, below the resolved one",
            vec![&one, &r3, &held5],
            format!("{one}\n{}\n", held(5)),
        ),
    ];
    for (what, lines, expected) in cases {
        let tree = tree();
        put_lines(&tree, "almanac/comments/demo.jsonl", &lines);
        let ran = prune(&tree, &[]);
        assert_eq!(ran.code, 0, "{what}: {}", ran.err);
        assert_eq!(tree.read("almanac/comments/demo.jsonl"), expected, "{what}");
    }
}

#[test]
fn prune_removes_a_file_of_only_resolved_comments_and_the_folder_it_leaves_empty() {
    let tree = tree();
    put_lines(&tree, "almanac/comments/demo.jsonl", &[RESOLVED]);
    std::fs::create_dir_all(tree.path().join("zeta/comments")).unwrap();
    let ran = prune(&tree, &[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(
        ran.out.lines().next().unwrap(),
        "Removed 1 resolved comment from almanac/demo. None stay, so the file is removed."
    );
    assert!(!tree.exists("almanac/comments/demo.jsonl"));
    assert!(
        !tree.exists("almanac/comments"),
        "the folder was left empty"
    );
    assert!(tree.exists("almanac/boards/demo.html"));
    assert!(
        tree.exists("zeta/comments"),
        "a folder that this run did not empty stays"
    );
}

#[test]
fn prune_keeps_a_comments_folder_that_holds_another_file() {
    let tree = tree();
    put_lines(&tree, "almanac/comments/demo.jsonl", &[RESOLVED]);
    let other = line(1, "open");
    put_lines(&tree, "almanac/comments/other.jsonl", &[&other]);
    tree.put("almanac/comments/notes.txt", "keep");
    let ran = prune(&tree, &[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(!tree.exists("almanac/comments/demo.jsonl"));
    assert_eq!(
        tree.read("almanac/comments/other.jsonl"),
        format!("{other}\n")
    );
    assert_eq!(tree.read("almanac/comments/notes.txt"), "keep");
}

#[test]
fn prune_says_one_line_for_each_changed_file_in_path_order_and_then_the_total() {
    let tree = tree();
    add_zeta(&tree);
    let open = line(1, "open");
    put_lines(&tree, "almanac/comments/other.jsonl", &[RESOLVED]);
    put_lines(&tree, "zeta/comments/demo.jsonl", &[&open, RESOLVED]);
    put_lines(&tree, "zeta/comments/other.jsonl", &[&open]);
    let dry = prune(&tree, &["--dry-run"]);
    assert_eq!(dry.code, 0, "{}", dry.err);
    assert_eq!(
        dry.out,
        "Would remove 1 resolved comment from almanac/demo. 1 comment would stay.\n\
         Would remove 1 resolved comment from almanac/other. None would stay, so the file would be removed.\n\
         Would remove 1 resolved comment from zeta/demo. 1 comment would stay.\n\
         Would remove 3 resolved comments from 3 files. 3 comments would stay. Nothing was written.\n"
    );
    let ran = prune(&tree, &[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(
        ran.out,
        "Removed 1 resolved comment from almanac/demo. 1 comment stays.\n\
         Removed 1 resolved comment from almanac/other. None stay, so the file is removed.\n\
         Removed 1 resolved comment from zeta/demo. 1 comment stays.\n\
         Removed 3 resolved comments from 3 files. 3 comments stay.\n"
    );
}

#[test]
fn prune_board_takes_the_boards_that_list_board_takes_in_every_product() {
    let tree = tree();
    add_zeta(&tree);
    put_lines(&tree, "almanac/comments/other.jsonl", &[RESOLVED]);
    put_lines(
        &tree,
        "zeta/comments/demo.jsonl",
        &[&line(1, "open"), RESOLVED],
    );
    tree.put("zeta/comments/other.jsonl", "not a comment file\n");
    let untouched = ["almanac/comments/other.jsonl", "zeta/comments/other.jsonl"]
        .map(|path| (path, tree.read(path)));

    let ran = prune(&tree, &["--board", "demo"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(
        ran.out,
        "Removed 1 resolved comment from almanac/demo. 1 comment stays.\n\
         Removed 1 resolved comment from zeta/demo. 1 comment stays.\n\
         Removed 2 resolved comments from 2 files. 2 comments stay.\n"
    );
    for (path, bytes) in untouched {
        assert_eq!(tree.read(path), bytes, "{path} is on another board");
    }
    assert!(!tree.read("zeta/comments/demo.jsonl").contains("Old note"));

    let none = prune(&tree, &["--board", "nothing-here"]);
    assert_eq!(none.code, 0, "{}", none.err);
    assert!(none.out.starts_with("Nothing to remove"), "{}", none.out);

    let before = snapshot(tree.base());
    let bad = prune(&tree, &["--board", "../x"]);
    assert_eq!(bad.code, 1);
    assert!(bad.err.starts_with("error: "), "{}", bad.err);
    assert_eq!(snapshot(tree.base()), before);
}

#[test]
fn prune_dry_run_says_what_it_would_do_and_writes_nothing() {
    let tree = tree();
    add_zeta(&tree);
    put_lines(&tree, "almanac/comments/other.jsonl", &[RESOLVED]);
    put_lines(&tree, "zeta/comments/demo.jsonl", &[RESOLVED]);
    let before = snapshot(tree.base());
    let ran = prune(&tree, &["--dry-run"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(
        ran.out
            .contains("Would remove 1 resolved comment from almanac/demo.")
    );
    assert!(ran.out.ends_with("Nothing was written.\n"), "{}", ran.out);
    assert!(!ran.out.contains("Removed"), "{}", ran.out);
    assert_eq!(snapshot(tree.base()), before, "every byte is where it was");
    assert!(tree.exists("almanac/comments/other.jsonl"));
    assert!(tree.exists("zeta/comments"));
}

#[test]
fn a_broken_file_stops_a_prune_and_a_dry_run_before_any_file_is_written() {
    let one = line(1, "open");
    let cases: Vec<(&str, &str, &str)> = vec![
        (
            "a line that is not a comment",
            "garbage\n",
            "almanac/comments/other.jsonl:1: [comment] this line is not valid JSON",
        ),
        (
            "a file of a board that is gone",
            "{\"deleted\":3}\n",
            "almanac/comments/gone.jsonl:1: [comment] there is no board almanac/boards/gone.html",
        ),
    ];
    for (what, content, expected) in cases {
        for flag in [&[][..], &["--dry-run"]] {
            let tree = tree();
            put_lines(&tree, "almanac/comments/demo.jsonl", &[&one, RESOLVED]);
            let name = if what.contains("gone") {
                "gone"
            } else {
                "other"
            };
            tree.put(&format!("almanac/comments/{name}.jsonl"), content);
            let before = snapshot(tree.base());
            let ran = prune(&tree, flag);
            assert_eq!(ran.code, 1, "{what} {flag:?}: {}", ran.out);
            assert!(ran.err.contains(expected), "{what}: {}", ran.err);
            assert!(
                ran.err.contains("1 problem(s) in the comments of"),
                "{what}"
            );
            assert!(
                ran.err.contains("nothing was removed"),
                "{what}: {}",
                ran.err
            );
            assert_eq!(ran.out, "", "{what}");
            assert_eq!(snapshot(tree.base()), before, "{what} {flag:?}");

            let checked = design(&["comments", "check", &dir(tree.path())]);
            assert!(checked.err.contains(expected), "check says it the same way");
        }
    }
}

#[test]
fn a_second_prune_changes_nothing_and_says_so() {
    let tree = tree();
    assert_eq!(prune(&tree, &[]).code, 0);
    let after_first = snapshot(tree.base());
    let again = prune(&tree, &[]);
    assert_eq!(again.code, 0, "{}", again.err);
    let said = format!(
        "Nothing to remove: no resolved comment (in {}).\n",
        dir(tree.path())
    );
    assert_eq!(again.out, said);
    assert_eq!(snapshot(tree.base()), after_first);

    let dry = prune(&tree, &["--dry-run"]);
    assert_eq!(dry.out, said, "a dry run has nothing to say either");

    let bare = common::tree();
    std::fs::remove_file(bare.path().join("almanac/comments/demo.jsonl")).unwrap();
    let ran = prune(&bare, &[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.out.starts_with("Nothing to remove"), "{}", ran.out);
}

#[test]
fn prune_exits_2_for_a_folder_that_is_not_one_and_for_a_line_it_does_not_understand() {
    let missing = design(&["comments", "prune", "/no/such/folder/for/design"]);
    assert_eq!(missing.code, 2);
    assert!(missing.err.contains("is not a folder"), "{}", missing.err);
    for argv in [
        &["comments", "prune"][..],
        &["comments", "prune", ".", "--board"],
        &["comments", "prune", ".", "--nonsense"],
    ] {
        let ran = design(argv);
        assert_eq!(ran.code, 2, "{argv:?}");
        assert!(!ran.err.is_empty());
    }
}
