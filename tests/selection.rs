#![allow(clippy::unwrap_used, clippy::expect_used)]

//! What `unbuilt serve` does with the element a reviewer has selected: the endpoint that the board
//! tells and that an agent reads.

mod common;

use common::{Tree, snapshot, tree};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;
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

/// One request on a connection of its own, and the answer read until the server closes.
fn send(port: u16, method: &str, headers: &[(&str, String)], body: Option<&str>) -> Answer {
    let mut text = format!("{method} /__selection HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n");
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

fn clear(port: u16) -> Answer {
    send(port, "DELETE", &page(port), None)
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

    let cleared = clear(port);
    assert_eq!(cleared.status, 200);
    assert_eq!(cleared.selection(), Value::Null);
    assert_eq!(read(port).selection(), Value::Null);
    assert_eq!(clear(port).status, 200, "clearing nothing is no error");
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
    clear(port);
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
