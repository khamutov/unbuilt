#![allow(clippy::unwrap_used, clippy::expect_used)]

//! What `unbuilt serve` does with the element a reviewer has selected: the endpoint that the board
//! tells, and `unbuilt selection`, which an agent runs to read it from the server and find the
//! element in the screen's source. The command is run against a server that the test starts, on
//! the month screen of the example, which a test edits the way a design changes after a click.

mod common;

use common::{Tree, copy_tree, snapshot, tree};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::time::Duration;
use unbuilt::cli::run;
use unbuilt::paths::Design;
use unbuilt::server::{Running, Server};

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Answer {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", String::from_utf8_lossy(&self.body)))
    }

    fn error(&self) -> String {
        self.json()["error"].as_str().unwrap().to_owned()
    }

    fn selection(&self) -> Value {
        self.json()["selection"].clone()
    }
}

fn start(tree: &Tree) -> Running {
    Server::bind(Design::open(&tree.path()).unwrap(), 0)
        .unwrap()
        .reload(false)
        .spawn()
}

/// One request to the selection on a connection of its own, and the answer read until the server
/// closes.
fn send(port: u16, method: &str, headers: &[(&str, String)], body: Option<&str>) -> Answer {
    send_to(port, method, "/__selection", headers, body)
}

fn send_to(
    port: u16,
    method: &str,
    address: &str,
    headers: &[(&str, String)],
    body: Option<&str>,
) -> Answer {
    let mut text = format!("{method} {address} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
    for (name, value) in headers {
        text.push_str(&format!("{name}: {value}\r\n"));
    }
    if let Some(body) = body {
        text.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    text.push_str("\r\n");
    text.push_str(body.unwrap_or_default());
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(text.as_bytes()).unwrap();
    let mut data = Vec::new();
    stream.read_to_end(&mut data).ok();
    let split = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&data[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines.next().unwrap().split(' ').nth(1).unwrap();
    Answer {
        status: status.parse().unwrap(),
        headers: lines
            .map(|line| {
                let (name, value) = line.split_once(": ").unwrap();
                (name.to_owned(), value.to_owned())
            })
            .collect(),
        body: data[split + 4..].to_vec(),
    }
}

/// What the design's own page sends with a write.
fn page(port: u16) -> Vec<(&'static str, String)> {
    vec![
        ("Origin", format!("http://127.0.0.1:{port}")),
        ("Content-Type", "application/json".to_owned()),
        ("X-Design-Selection", "1".to_owned()),
    ]
}

fn read(port: u16) -> Answer {
    send(port, "GET", &[], None)
}

fn put(port: u16, body: &Value) -> Answer {
    send(port, "PUT", &page(port), Some(&body.to_string()))
}

/// A clear sent by the board that `link` names, as that board sends it.
fn clear(port: u16, link: &Value) -> Answer {
    clear_as(
        port,
        link["product"].as_str().unwrap(),
        link["board"].as_str().unwrap(),
    )
}

fn clear_as(port: u16, product: &str, board: &str) -> Answer {
    let address = format!("/__selection?product={product}&board={board}");
    send_to(port, "DELETE", &address, &page(port), None)
}

/// The fourth day's link of a screen, as the board sends it.
fn day_link() -> Value {
    json!({
        "product": "almanac",
        "board": "demo",
        "flow": "running",
        "screen": "demo-running.html",
        "width": 1280,
        "theme": "dark",
        "target": "a.al-day__action",
        "target_text": "Write",
        "target_nth": 4,
        "target_of": 10,
    })
}

#[test]
fn nothing_is_selected_until_the_board_says_so_and_the_answer_says_whose_server_it_is() {
    let tree = tree();
    let server = start(&tree);
    let answer = read(server.port());
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    let body = answer.json();
    assert_eq!(body["selection"], Value::Null);
    assert_eq!(body["unbuilt"], env!("CARGO_PKG_VERSION"));
    let folder = std::fs::canonicalize(tree.path()).unwrap();
    assert_eq!(body["folder"], folder.to_str().unwrap());
}

#[test]
fn a_selection_is_kept_then_replaced_by_the_next_and_then_cleared() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();

    let first = put(port, &day_link());
    assert_eq!(first.status, 200);
    assert_eq!(first.selection(), day_link(), "the answer to a write");
    assert_eq!(read(port).selection(), day_link());

    let mut phone = day_link();
    phone["screen"] = json!("demo-running.html");
    phone["width"] = json!(392);
    phone["theme"] = json!("light");
    phone["target"] = json!("main > h1");
    phone["target_text"] = json!("");
    phone["target_nth"] = Value::Null;
    phone["target_of"] = Value::Null;
    assert_eq!(put(port, &phone).status, 200);
    assert_eq!(read(port).selection(), phone, "the latest one only");

    let cleared = clear(port, &phone);
    assert_eq!(cleared.status, 200);
    assert_eq!(cleared.selection(), Value::Null);
    assert_eq!(read(port).selection(), Value::Null);
    assert_eq!(
        clear(port, &phone).status,
        200,
        "clearing nothing is no error"
    );
}

#[test]
fn a_clear_takes_away_only_the_selection_of_the_board_that_sends_it() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    put(port, &day_link());

    for (what, product, board) in [
        ("another board of the product", "almanac", "other"),
        (
            "a board of the same name in another product",
            "acme",
            "demo",
        ),
    ] {
        let answer = clear_as(port, product, board);
        assert_eq!(answer.status, 200, "{what}");
        assert_eq!(
            answer.selection(),
            day_link(),
            "{what}: the answer says what is still held"
        );
        assert_eq!(read(port).selection(), day_link(), "{what}");
    }

    let cleared = clear_as(port, "almanac", "demo");
    assert_eq!(cleared.selection(), Value::Null, "the board that made it");
    assert_eq!(read(port).selection(), Value::Null);
}

#[test]
fn a_board_that_closes_leaves_the_selection_that_another_board_made_after_its_own() {
    let tree = almanac();
    let server = start(&tree);
    let port = server.port();
    let month = fourth_link();
    let mut day = fourth_link();
    day["board"] = json!("day");

    put(port, &month);
    put(port, &day);
    assert_eq!(read(port).selection(), day, "the latest click wins");

    clear(port, &month);
    assert_eq!(
        read(port).selection(),
        day,
        "the month board closed, and the day board's selection stays"
    );
    clear(port, &day);
    assert_eq!(read(port).selection(), Value::Null);
}

#[test]
fn a_clear_that_names_no_board_is_refused_and_the_selection_held_stays() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    put(port, &day_link());
    let sentence = "a clear names the board that made the selection, \
                    as /__selection?product=<name>&board=<name>";
    for (what, address, error) in [
        ("no query", "/__selection", sentence),
        ("an empty query", "/__selection?", sentence),
        ("no board", "/__selection?product=almanac", sentence),
        ("no product", "/__selection?board=demo", sentence),
        (
            "a key that is none of them",
            "/__selection?product=almanac&board=demo&flow=running",
            sentence,
        ),
        (
            "a key twice",
            "/__selection?product=almanac&board=demo&board=demo",
            sentence,
        ),
        (
            "a key with no value sign",
            "/__selection?product=almanac&board",
            sentence,
        ),
        (
            "a product that is no name",
            "/__selection?product=..&board=demo",
            "the product is not a name that this design uses",
        ),
        (
            "a board that is no name",
            "/__selection?product=almanac&board=A%20B",
            "the board is not a name that this design uses",
        ),
    ] {
        let answer = send_to(port, "DELETE", address, &page(port), None);
        assert_eq!(answer.status, 400, "{what}");
        assert_eq!(answer.error(), error, "{what}");
        assert_eq!(read(port).selection(), day_link(), "{what}");
    }
}

#[test]
fn a_selection_is_never_written_to_the_design_folder() {
    let tree = tree();
    let before = snapshot(tree.base());
    let server = start(&tree);
    let port = server.port();
    put(port, &day_link());
    read(port);
    assert_eq!(snapshot(tree.base()), before, "after a write and a read");
    clear(port, &day_link());
    assert_eq!(snapshot(tree.base()), before, "after a clear");
}

#[test]
fn a_server_that_starts_again_holds_no_selection() {
    let tree = tree();
    let server = start(&tree);
    put(server.port(), &day_link());
    drop(server);
    let again = start(&tree);
    assert_eq!(read(again.port()).selection(), Value::Null);
}

#[test]
fn a_write_that_does_not_come_from_the_designs_own_page_changes_nothing() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    put(port, &day_link());
    let body = json!({"product": "almanac", "board": "other", "flow": "idle",
        "screen": "demo-idle.html", "width": 1280, "theme": "light", "target": "p"})
    .to_string();
    let without = |name: &str| -> Vec<(&'static str, String)> {
        page(port)
            .into_iter()
            .filter(|(key, _)| !key.eq_ignore_ascii_case(name))
            .collect()
    };
    let with = |name: &'static str, value: String| {
        let mut headers = without(name);
        headers.push((name, value));
        headers
    };
    let cases: Vec<(&str, Answer, u16, &str)> = vec![
        (
            "no Origin",
            send(port, "PUT", &without("Origin"), Some(&body)),
            403,
            "this endpoint answers only the design's own page",
        ),
        (
            "an Origin of another site",
            send(
                port,
                "PUT",
                &with("Origin", "http://example.com".to_owned()),
                Some(&body),
            ),
            403,
            "this endpoint answers only the design's own page",
        ),
        (
            "another port of this host",
            send(
                port,
                "PUT",
                &with(
                    "Origin",
                    format!("http://127.0.0.1:{}", port.wrapping_add(1)),
                ),
                Some(&body),
            ),
            403,
            "this endpoint answers only the design's own page",
        ),
        (
            "a form's content type",
            send(
                port,
                "PUT",
                &with("Content-Type", "text/plain".to_owned()),
                Some(&body),
            ),
            415,
            "the content type must be application/json",
        ),
        (
            "no X-Design-Selection",
            send(port, "PUT", &without("X-Design-Selection"), Some(&body)),
            403,
            "the header X-Design-Selection: 1 is missing",
        ),
        (
            "the header of the comments in its place",
            send(
                port,
                "PUT",
                &with("X-Design-Selection", "0".to_owned())
                    .into_iter()
                    .chain([("X-Design-Comments", "1".to_owned())])
                    .collect::<Vec<_>>(),
                Some(&body),
            ),
            403,
            "the header X-Design-Selection: 1 is missing",
        ),
        (
            "no length",
            send(
                port,
                "PUT",
                &page(port)
                    .into_iter()
                    .chain([("Transfer-Encoding", "chunked".to_owned())])
                    .collect::<Vec<_>>(),
                None,
            ),
            411,
            "send a Content-Length and not a chunked body",
        ),
        (
            "a body over the limit",
            send(
                port,
                "PUT",
                &page(port),
                Some(&format!(r#"{{"target":"{}"}}"#, "a".repeat(20_000))),
            ),
            413,
            "the body is at most 16384 bytes",
        ),
        (
            "a clear with no Origin",
            send(port, "DELETE", &without("Origin"), None),
            403,
            "this endpoint answers only the design's own page",
        ),
        (
            "a clear with no X-Design-Selection",
            send(port, "DELETE", &without("X-Design-Selection"), None),
            403,
            "the header X-Design-Selection: 1 is missing",
        ),
        (
            "a read that names another site",
            send(
                port,
                "GET",
                &[("Origin", "http://example.com".to_owned())],
                None,
            ),
            403,
            "this endpoint answers only the design's own page",
        ),
    ];
    for (what, answer, status, error) in cases {
        assert_eq!(answer.status, status, "{what}");
        assert_eq!(answer.error(), error, "{what}");
    }
    assert_eq!(read(port).selection(), day_link(), "nothing was changed");
}

#[test]
fn a_request_for_another_host_or_with_another_method_is_refused() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let rebound = {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .write_all(b"GET /__selection HTTP/1.1\r\nHost: zq-rebound.example\r\n\r\n")
            .unwrap();
        let mut data = String::new();
        stream.read_to_string(&mut data).ok();
        data
    };
    assert!(rebound.starts_with("HTTP/1.1 403 "), "{rebound}");
    assert!(!rebound.contains("almanac"), "no folder is told to it");

    for method in ["POST", "PATCH", "OPTIONS"] {
        let answer = send(port, method, &page(port), Some("{}"));
        assert_eq!(answer.status, 405, "{method}");
        assert_eq!(answer.header("allow"), Some("GET, HEAD, PUT, DELETE"));
    }
    assert_eq!(send(port, "HEAD", &[], None).status, 200);
}

#[test]
fn a_body_that_is_no_selection_is_refused_and_the_one_held_stays() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    put(port, &day_link());
    let with = |key: &str, value: Value| {
        let mut body = day_link();
        body[key] = value;
        body
    };
    let without = |key: &str| {
        let mut body = day_link();
        body.as_object_mut().unwrap().remove(key);
        body
    };
    let bad: Vec<(&str, Value, u16, &str)> = vec![
        (
            "a board that has no page",
            with("board", json!("nope")),
            404,
            "there is no such board",
        ),
        (
            "a product that has none",
            with("product", json!("other")),
            404,
            "there is no such board",
        ),
        (
            "a board named by a path",
            with("board", json!("../x")),
            400,
            "the board is not a name that this design uses",
        ),
        (
            "a screen named by a path",
            with("screen", json!("../x.html")),
            400,
            "the screen is not a name that this design uses",
        ),
        (
            "no width",
            without("width"),
            400,
            "the body does not fit a selection, which takes: product, board, flow, screen, \
             width, theme, target, target_text?, target_nth?, target_of?",
        ),
        (
            "a width of 0",
            with("width", json!(0)),
            400,
            "width must be a whole number from 1 to 100000",
        ),
        (
            "a theme that is neither",
            with("theme", json!("sepia")),
            400,
            "the body does not fit a selection, which takes: product, board, flow, screen, \
             width, theme, target, target_text?, target_nth?, target_of?",
        ),
        (
            "an empty target",
            with("target", json!("")),
            400,
            "the target must name an element, so it is not empty",
        ),
        (
            "a place with no count",
            without("target_of"),
            400,
            "target_nth and target_of must both be numbers or both be null",
        ),
        (
            "a place past the count",
            with("target_nth", json!(11)),
            400,
            "target_nth must be a whole number from 1 to target_of",
        ),
        (
            "a field of its own",
            with("by", json!("agent")),
            400,
            "the body does not fit a selection, which takes: product, board, flow, screen, \
             width, theme, target, target_text?, target_nth?, target_of?",
        ),
    ];
    for (what, body, status, error) in bad {
        let answer = put(port, &body);
        assert_eq!(
            (answer.status, answer.error()),
            (status, error.to_owned()),
            "{what}"
        );
    }
    let not_json = send(port, "PUT", &page(port), Some("zq-marker"));
    assert_eq!(not_json.status, 400);
    assert_eq!(not_json.error(), "the body must be a JSON object");
    assert_eq!(
        read(port).selection(),
        day_link(),
        "the selection held stays"
    );
}

#[test]
fn a_long_target_and_text_are_cut_to_the_limits_of_a_comment() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let mut body = day_link();
    body["target"] = json!("a ".repeat(300));
    body["target_text"] = json!("word ".repeat(100));
    assert_eq!(put(port, &body).status, 200);
    let held = read(port).selection();
    assert_eq!(held["target"].as_str().unwrap().chars().count(), 200);
    assert_eq!(held["target_text"].as_str().unwrap().chars().count(), 120);
}

// --- the command ---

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

const MONTH: &str = "almanac/screens/month-notes.html";
const LINK: &str = r#"<a class="al-day__action"#;

/// The example, copied, as the design folder of a tree.
fn almanac() -> Tree {
    let tree = Tree {
        dir: tempfile::tempdir().unwrap(),
    };
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples"),
        &tree.path(),
    );
    tree
}

fn root(tree: &Tree) -> String {
    tree.path().to_str().unwrap().to_owned()
}

/// What the board sends for the click on the fourth day's link of the month screen: the fourth of
/// the ten links that `a.al-day__action` matches.
fn fourth_link() -> Value {
    json!({
        "product": "almanac",
        "board": "month",
        "flow": "month-notes",
        "screen": "month-notes.html",
        "width": 1280,
        "theme": "dark",
        "target": "a.al-day__action",
        "target_text": "Write",
        "target_nth": 4,
        "target_of": 10,
    })
}

/// The lines (counted from 1) of the screen that hold `needle`.
fn lines_with(tree: &Tree, needle: &str) -> Vec<usize> {
    tree.read(MONTH)
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains(needle))
        .map(|(at, _)| at + 1)
        .collect()
}

/// Lines `from` to `to` of the screen, counted from 1, and what is on the first from `column`.
fn markup(tree: &Tree, from: usize, to: usize, column: usize) -> Vec<String> {
    let text = tree.read(MONTH);
    let mut lines: Vec<String> = text
        .lines()
        .take(to)
        .skip(from - 1)
        .map(str::to_owned)
        .collect();
    lines[0] = lines[0].chars().skip(column - 1).collect();
    let last = lines.len() - 1;
    let end = lines[last].find("</li>").map(|at| at + "</li>".len());
    if let Some(end) = end.filter(|_| to > from) {
        lines[last].truncate(end);
    }
    lines
}

fn selection_of(tree: &Tree) -> String {
    let server = start(tree);
    put(server.port(), &fourth_link());
    let ran = design(&["selection", &root(tree), &server.port().to_string()]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    ran.out
}

#[test]
fn the_selected_link_is_named_by_its_file_its_line_and_column_and_its_own_markup() {
    let tree = almanac();
    let links = lines_with(&tree, LINK);
    assert_eq!(links.len(), 10, "the month screen has ten of them");
    let (line, column) = (links[3], 86);
    let server = start(&tree);
    put(server.port(), &fourth_link());

    let ran = design(&["selection", &root(&tree), &server.port().to_string()]);

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.err, "");
    let root = root(&tree);
    assert_eq!(
        ran.out,
        format!(
            "almanac/month  selected element\n\
             \x20 board file:  {root}/almanac/boards/month.html\n\
             \x20 flow:        month-notes\n\
             \x20 screen file: {root}/{MONTH}\n\
             \x20 frame:       1280 px wide, dark theme\n\
             \x20 target:      a.al-day__action\n\
             \x20 target text: Write\n\
             \x20 which:       number 4 of the 10 elements that the target matches\n\
             \x20 element at:  {root}/{MONTH}:{line}:{column}\n\
             \x20 markup:\n\
             \x20   <a class=\"al-day__action text-label-m\" href=\"#\" title=\"Not drawn yet\">Write</a>\n"
        )
    );
    assert!(
        tree.read(MONTH)
            .lines()
            .nth(line - 1)
            .unwrap()
            .chars()
            .skip(column - 1)
            .collect::<String>()
            .starts_with("<a class=\"al-day__action text-label-m\" href=\"#\" title=\"Not drawn yet\">Write</a>"),
        "the line and the column are where the markup starts"
    );
}

#[test]
fn with_json_the_same_is_one_object() {
    let tree = almanac();
    let server = start(&tree);
    put(server.port(), &fourth_link());
    let ran = design(&[
        "selection",
        &root(&tree),
        &server.port().to_string(),
        "--json",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let root = root(&tree);
    let mut expected = fourth_link();
    expected["board_file"] = json!(format!("{root}/almanac/boards/month.html"));
    expected["screen_file"] = json!(format!("{root}/{MONTH}"));
    expected["source"] = json!({
        "file": MONTH,
        "line": lines_with(&tree, LINK)[3],
        "column": 86,
        "how": "at_its_place",
        "note": null,
    });
    expected["markup"] = json!({
        "text": r##"<a class="al-day__action text-label-m" href="#" title="Not drawn yet">Write</a>"##,
        "first_line": lines_with(&tree, LINK)[3],
        "last_line": lines_with(&tree, LINK)[3],
        "omitted_lines": 0,
    });
    let printed: Value = serde_json::from_str(&ran.out).unwrap();
    assert_eq!(printed, expected);
}

#[test]
fn an_element_of_many_lines_is_printed_whole_from_its_start_tag_to_its_end_tag() {
    let tree = almanac();
    let server = start(&tree);
    let mut body = fourth_link();
    body["target"] = json!("li.al-day.al-day--late");
    body["target_text"] = json!("4 Thu No note. It was due. Late Write");
    body["target_nth"] = json!(1);
    body["target_of"] = json!(2);
    put(server.port(), &body);

    let ran = design(&["selection", &root(&tree), &server.port().to_string()]);

    assert_eq!(ran.code, 0, "{}", ran.err);
    let from = lines_with(&tree, r#"<li class="al-day al-day--late">"#)[0];
    let expected = markup(&tree, from, from + 4, 1);
    assert_eq!(expected.len(), 5);
    let shown: Vec<&str> = ran
        .out
        .lines()
        .skip_while(|l| *l != "  markup:")
        .skip(1)
        .collect();
    assert_eq!(
        shown,
        expected
            .iter()
            .map(|l| format!("    {l}"))
            .collect::<Vec<_>>()
    );
    assert!(
        ran.out.contains(&format!("{MONTH}:{from}:1\n")),
        "{}",
        ran.out
    );
}

#[test]
fn a_markup_of_more_than_forty_lines_is_cut_with_a_mark_that_says_how_much() {
    let tree = almanac();
    let server = start(&tree);
    let mut body = fourth_link();
    body["target"] = json!("html > body");
    body["target_text"] = json!("");
    body["target_nth"] = json!(1);
    body["target_of"] = json!(1);
    put(server.port(), &body);

    let ran = design(&["selection", &root(&tree), &server.port().to_string()]);

    assert_eq!(ran.code, 0, "{}", ran.err);
    let first = lines_with(&tree, "<body")[0];
    let last = lines_with(&tree, "</body>")[0];
    let total = last - first + 1;
    assert!(total > 40, "the body of the month screen is {total} lines");
    let shown: Vec<&str> = ran
        .out
        .lines()
        .skip_while(|l| *l != "  markup:")
        .skip(1)
        .collect();
    assert_eq!(shown.len(), 41, "forty lines and the mark");
    assert_eq!(
        shown[40],
        format!(
            "    [cut: {} more lines down to line {last} of the file]",
            total - 40
        )
    );
    assert_eq!(
        shown[0],
        format!(
            "    {}",
            tree.read(MONTH)
                .lines()
                .nth(first - 1)
                .unwrap()
                .trim_start()
        )
    );
    let json = design(&[
        "selection",
        &root(&tree),
        &server.port().to_string(),
        "--json",
    ]);
    let printed: Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(printed["markup"]["omitted_lines"], json!(total - 40));
    assert_eq!(printed["markup"]["last_line"], json!(last));
    assert_eq!(
        printed["markup"]["text"].as_str().unwrap().lines().count(),
        40
    );
}

#[test]
fn a_page_that_has_changed_since_the_click_says_so_under_the_element() {
    let tree = almanac();
    let line = lines_with(&tree, LINK)[3];
    let first = lines_with(&tree, LINK)[0];
    let text = tree.read(MONTH);
    let mut lines: Vec<&str> = text.lines().collect();
    lines.insert(
        first - 1,
        r##"<p><a class="al-day__action text-label-m" href="#" title="Not drawn yet">Edit</a></p>"##,
    );
    tree.put(MONTH, &(lines.join("\n") + "\n"));

    let out = selection_of(&tree);

    let root = root(&tree);
    assert!(
        out.contains(&format!(
            "  element at:  {root}/{MONTH}:{}:86\n               the page has changed since the pin was dropped: the target matched 10 elements then and matches 11 now",
            line + 1
        )),
        "{out}"
    );
}

#[test]
fn an_element_that_is_gone_is_said_to_be_and_the_selection_is_still_printed() {
    let tree = almanac();
    let text = tree.read(MONTH).replace("al-day__action", "al-day__button");
    tree.put(MONTH, &text);

    let out = selection_of(&tree);

    let root = root(&tree);
    assert!(
        out.starts_with("almanac/month  selected element\n"),
        "{out}"
    );
    assert!(out.contains("  target:      a.al-day__action\n"));
    assert!(
        out.ends_with(
            "  element at:  not found: no element of the screen matches the target any more\n"
        ),
        "{out}"
    );
    assert!(!out.contains("markup:"));
    assert!(out.contains(&format!("{root}/{MONTH}")));

    let server = start(&tree);
    put(server.port(), &fourth_link());
    let json = design(&["selection", &root, &server.port().to_string(), "--json"]);
    assert_eq!(json.code, 0, "{}", json.err);
    let printed: Value = serde_json::from_str(&json.out).unwrap();
    assert_eq!(
        printed["source"],
        json!({"error": "no element of the screen matches the target any more"})
    );
    assert_eq!(printed["markup"], Value::Null);
}

#[test]
fn nothing_selected_is_one_plain_line_and_a_clear_makes_it_so_again() {
    let tree = almanac();
    let server = start(&tree);
    let port = server.port();
    let line = format!(
        "Nothing is selected on 127.0.0.1:{port}. A reviewer selects an element by clicking it on a board.\n"
    );
    let ran = design(&["selection", &root(&tree), &port.to_string()]);
    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (0, line.as_str(), "")
    );
    let json = design(&["selection", &root(&tree), &port.to_string(), "--json"]);
    assert_eq!((json.code, json.out.as_str()), (0, "null\n"));

    put(port, &fourth_link());
    assert!(
        design(&["selection", &root(&tree), &port.to_string()])
            .out
            .contains("selected element")
    );
    clear(port, &fourth_link());
    let again = design(&["selection", &root(&tree), &port.to_string()]);
    assert_eq!((again.code, again.out.as_str()), (0, line.as_str()));
}

#[test]
fn no_server_on_the_port_exits_1_and_names_the_command_that_starts_one() {
    let tree = almanac();
    let port = {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.local_addr().unwrap().port()
    };
    let ran = design(&["selection", &root(&tree), &port.to_string()]);
    assert_eq!(ran.code, 1);
    assert_eq!(ran.out, "");
    assert!(
        ran.err
            .starts_with(&format!("error: nothing answers on 127.0.0.1:{port} (")),
        "{}",
        ran.err
    );
    assert!(
        ran.err.contains(&format!("serve {} {port}`", root(&tree))),
        "{}",
        ran.err
    );
}

/// A server that is not `unbuilt serve`: it answers each connection with `reply` and closes.
fn impostor(reply: String) -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(4) {
            let Ok(mut stream) = stream else { return };
            stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
            let mut head = [0u8; 1024];
            let _ = stream.read(&mut head);
            stream.write_all(reply.as_bytes()).ok();
        }
    });
    port
}

/// A whole answer with the length of its body.
fn answered(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn a_server_that_is_not_unbuilt_serve_exits_1_and_says_so() {
    let tree = almanac();
    let folder = serde_json::to_string(&std::fs::canonicalize(tree.path()).unwrap()).unwrap();
    for (what, reply) in [
        ("a static file server", answered("404 Not Found", "gone")),
        (
            "a server of another kind",
            "SSH-2.0-OpenSSH_9.0\r\n".to_owned(),
        ),
        (
            "an answer that is no selection answer",
            answered("200 OK", r#"{"selection":null}"#),
        ),
        (
            "a server with a selection in another form",
            answered(
                "200 OK",
                &format!(r#"{{"unbuilt":"9","folder":{folder},"selection":{{"board":1}}}}"#),
            ),
        ),
    ] {
        let port = impostor(reply);
        let ran = design(&["selection", &root(&tree), &port.to_string()]);
        assert_eq!(ran.code, 1, "{what}: {}", ran.err);
        assert_eq!(ran.out, "", "{what}");
        assert!(
            ran.err.starts_with(&format!(
                "error: what answers on 127.0.0.1:{port} is not `unbuilt serve` of this release."
            )),
            "{what}: {}",
            ran.err
        );
        assert!(
            ran.err.contains(&format!("serve {} {port}`", root(&tree))),
            "{what}"
        );
    }
}

#[test]
fn a_server_of_another_folder_is_refused_and_its_selection_is_never_printed() {
    let mine = almanac();
    let theirs = almanac();
    let server = start(&theirs);
    let port = server.port();
    put(port, &fourth_link());

    let ran = design(&["selection", &root(&mine), &port.to_string()]);

    assert_eq!(ran.code, 1);
    assert_eq!(ran.out, "", "nothing of the other project is printed");
    let theirs_root = std::fs::canonicalize(theirs.path()).unwrap();
    let mine_root = std::fs::canonicalize(mine.path()).unwrap();
    assert!(
        ran.err.starts_with(&format!(
            "error: the server on 127.0.0.1:{port} serves {}, not {}, so its selection is not read.",
            theirs_root.display(),
            mine_root.display()
        )),
        "{}",
        ran.err
    );
    assert!(ran.err.contains(&format!("serve {} {port}`", root(&mine))));
    let json = design(&["selection", &root(&mine), &port.to_string(), "--json"]);
    assert_eq!((json.code, json.out.as_str()), (1, ""));
}

#[test]
fn the_same_folder_under_another_spelling_is_the_same_folder() {
    let tree = almanac();
    let server = start(&tree);
    put(server.port(), &fourth_link());
    let spelled = format!("{}/../design", root(&tree));
    let ran = design(&["selection", &spelled, &server.port().to_string()]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.out.contains("element at:"), "{}", ran.out);
}

#[test]
fn a_folder_that_is_not_one_exits_2_and_the_port_defaults_to_the_one_serve_has() {
    let tree = almanac();
    let missing = format!("{}/nope", root(&tree));
    let ran = design(&["selection", &missing, "8765"]);
    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(ran.err, format!("error: {missing} is not a folder\n"));

    for command in ["selection", "serve"] {
        let help = design(&[command, "--help"]);
        assert_eq!(help.code, 0);
        assert!(
            help.out.contains("[default: 8765]"),
            "{command}: {}",
            help.out
        );
    }
}
