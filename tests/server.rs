#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{OPEN, RESOLVED, Tree, snapshot, tree};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, TcpStream};
use std::time::{Duration, Instant};
use unbuilt::live::MAX_STREAMS;
use unbuilt::paths::Design;
use unbuilt::server::{Running, Server};
use unbuilt::stamp::Stamp;

const MARKER: &str = "zq-secret-marker-41";

#[derive(Debug)]
struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", self.text()))
    }

    fn comments(&self) -> Vec<Value> {
        self.json()["comments"].as_array().unwrap().clone()
    }
}

/// Reads until the server closes. Every answer is held to the rules that hold for all of them.
fn read_reply(stream: &mut TcpStream) -> Reply {
    let mut data = Vec::new();
    let mut chunk = [0u8; 4096];
    while let Ok(n) = stream.read(&mut chunk) {
        if n == 0 {
            break;
        }
        data.extend_from_slice(&chunk[..n]);
    }
    let split = data
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no answer: {:?}", String::from_utf8_lossy(&data)));
    let head = String::from_utf8_lossy(&data[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers: Vec<(String, String)> = lines
        .map(|l| {
            let (k, v) = l.split_once(": ").unwrap();
            (k.to_owned(), v.to_owned())
        })
        .collect();
    let reply = Reply {
        status,
        headers,
        body: data[split + 4..].to_vec(),
    };
    assert_eq!(reply.header("cache-control"), Some("no-store"), "{head}");
    assert_eq!(reply.header("connection"), Some("close"), "{head}");
    assert!(
        !reply
            .headers
            .iter()
            .any(|(k, _)| k.to_ascii_lowercase().starts_with("access-control-")),
        "a CORS header was sent: {head}"
    );
    reply
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

struct Call {
    port: u16,
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    /// Whether to add the Content-Length of the body when no header gives one.
    measure: bool,
}

fn call(port: u16, method: &str, path: &str) -> Call {
    Call {
        port,
        method: method.to_owned(),
        path: path.to_owned(),
        headers: vec![("Host".into(), format!("127.0.0.1:{port}"))],
        body: None,
        measure: true,
    }
}

/// A write that is allowed, for a test to spoil one part of.
fn post(port: u16, path: &str, body: &Value) -> Call {
    call(port, "POST", path)
        .header("Origin", &format!("http://127.0.0.1:{port}"))
        .header("Content-Type", "application/json")
        .header("X-Design-Comments", "1")
        .body(body.to_string().as_bytes())
}

impl Call {
    fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    fn without(mut self, name: &str) -> Self {
        self.headers.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
        self.measure &= !name.eq_ignore_ascii_case("content-length");
        self
    }

    fn with(self, name: &str, value: &str) -> Self {
        self.without(name).header(name, value)
    }

    fn body(mut self, bytes: &[u8]) -> Self {
        self.body = Some(bytes.to_vec());
        self
    }

    fn bytes(&self) -> Vec<u8> {
        let mut text = format!("{} {} HTTP/1.1\r\n", self.method, self.path);
        for (k, v) in &self.headers {
            text.push_str(&format!("{k}: {v}\r\n"));
        }
        let has_length = self
            .headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("content-length"));
        if let (Some(body), false, true) = (&self.body, has_length, self.measure) {
            text.push_str(&format!("Content-Length: {}\r\n", body.len()));
        }
        text.push_str("\r\n");
        let mut bytes = text.into_bytes();
        bytes.extend_from_slice(self.body.as_deref().unwrap_or_default());
        bytes
    }

    fn send(self) -> Reply {
        let mut stream = connect(self.port);
        stream.write_all(&self.bytes()).unwrap();
        read_reply(&mut stream)
    }
}

/// A server that sends each file as it is, which is what most of these tests are about.
fn start(tree: &Tree) -> Running {
    Server::bind(Design::open(&tree.path()).unwrap(), 0)
        .unwrap()
        .reload(false)
        .spawn()
}

/// A server that streams the changes of the folder and adds its script to HTML pages.
fn start_live(tree: &Tree) -> Running {
    Server::bind(Design::open(&tree.path()).unwrap(), 0)
        .unwrap()
        .spawn()
}

fn get(port: u16, path: &str) -> Reply {
    call(port, "GET", path).send()
}

// --- static files ---

#[test]
fn it_listens_on_127_0_0_1_and_nowhere_else() {
    let tree = tree();
    let server = Server::bind(Design::open(&tree.path()).unwrap(), 0).unwrap();
    let address = server.local_addr().unwrap();
    assert_eq!(address.ip().to_string(), "127.0.0.1");
    assert_ne!(address.port(), 0);
    assert_eq!(
        server.address(),
        format!("http://127.0.0.1:{}/almanac/", address.port())
    );
}

#[test]
fn a_file_is_served_with_its_type_its_bytes_and_an_order_to_keep_no_copy() {
    let tree = tree();
    for (name, content) in [
        ("almanac/a.css", "a { margin: 0 }"),
        ("almanac/a.js", "let x = 1;"),
        ("almanac/a.json", "{}"),
        ("almanac/a.svg", "<svg/>"),
        ("almanac/a.png", "png"),
        ("almanac/a.woff2", "font"),
        ("almanac/a b.html", "<p>spaced</p>"),
    ] {
        tree.put(name, content);
    }
    let server = start(&tree);
    let port = server.port();
    for (path, wanted, content) in [
        (
            "/almanac/boards/demo.html",
            "text/html; charset=utf-8",
            common::BOARD,
        ),
        (
            "/almanac/a.css",
            "text/css; charset=utf-8",
            "a { margin: 0 }",
        ),
        (
            "/almanac/a.js",
            "text/javascript; charset=utf-8",
            "let x = 1;",
        ),
        ("/almanac/a.json", "application/json", "{}"),
        (
            "/almanac/comments/demo.jsonl",
            "application/x-ndjson",
            &format!("{OPEN}\n{RESOLVED}\n"),
        ),
        ("/almanac/a.svg", "image/svg+xml", "<svg/>"),
        ("/almanac/a.png", "image/png", "png"),
        ("/almanac/a.woff2", "font/woff2", "font"),
        (
            "/almanac/a%20b.html",
            "text/html; charset=utf-8",
            "<p>spaced</p>",
        ),
    ] {
        let reply = get(port, path);
        assert_eq!(reply.status, 200, "{path}");
        assert_eq!(reply.header("content-type"), Some(wanted), "{path}");
        assert_eq!(reply.text(), content, "{path}");
        assert_eq!(reply.header("x-content-type-options"), Some("nosniff"));
    }
}

#[test]
fn a_folder_gives_its_index_and_a_folder_without_a_slash_is_sent_to_the_one_with_it() {
    let tree = tree();
    tree.put("almanac/empty/readme.txt", "x");
    let server = start(&tree);
    let port = server.port();
    let index = get(port, "/almanac/");
    assert_eq!((index.status, index.text().as_str()), (200, "<p>index</p>"));
    let moved = get(port, "/almanac");
    assert_eq!(moved.status, 301);
    assert_eq!(moved.header("location"), Some("/almanac/"));
    assert_eq!(get(port, "/almanac/empty/").status, 404);
    assert_eq!(get(port, "/").status, 404);
    assert_eq!(get(port, "/almanac/nothing.html").status, 404);
}

#[test]
fn a_head_request_has_the_headers_and_no_body() {
    let tree = tree();
    let server = start(&tree);
    let reply = call(server.port(), "HEAD", "/almanac/index.html").send();
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("content-length"), Some("12"));
    assert!(reply.body.is_empty());
}

#[test]
fn the_icon_that_a_browser_asks_for_by_itself_is_no_content_and_nothing_else_changes() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    for reply in [
        get(port, "/favicon.ico"),
        get(port, "/favicon.ico?v=2"),
        call(port, "HEAD", "/favicon.ico").send(),
    ] {
        assert_eq!(reply.status, 204);
        assert!(reply.body.is_empty());
        assert_eq!(reply.header("content-length"), None);
        assert_eq!(reply.header("content-type"), None);
    }
    for path in [
        "/almanac/favicon.ico",
        "/favicon.png",
        "/favicon.ico/",
        "/%66avicon.ico",
    ] {
        assert_eq!(get(port, path).status, 404, "{path}");
    }
    let foreign = call(port, "GET", "/favicon.ico")
        .with("Host", &format!("{MARKER}.example:{port}"))
        .send();
    assert_eq!(foreign.status, 403);
    assert_eq!(call(port, "POST", "/favicon.ico").send().status, 405);

    tree.put("favicon.ico", "icon");
    let own = get(port, "/favicon.ico");
    assert_eq!(
        (own.status, own.header("content-type"), own.text().as_str()),
        (200, Some("image/x-icon"), "icon")
    );
}

#[test]
fn no_path_reaches_a_file_outside_the_folder_or_a_dot_file() {
    let tree = tree();
    std::fs::write(tree.base().join("secret.txt"), MARKER).unwrap();
    tree.put(".hidden", MARKER);
    tree.put("almanac/.hidden", MARKER);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(tree.base(), tree.path().join("link-out")).unwrap();
        std::os::unix::fs::symlink(
            tree.base().join("secret.txt"),
            tree.path().join("almanac/secret-link.txt"),
        )
        .unwrap();
    }
    let server = start(&tree);
    let port = server.port();
    for path in [
        "/../secret.txt",
        "/almanac/../../secret.txt",
        "/%2e%2e/secret.txt",
        "/%2E%2E/secret.txt",
        "/almanac/%2e%2e/%2e%2e/secret.txt",
        "/almanac/..%2f..%2fsecret.txt",
        "/%2e%2e%2fsecret.txt",
        "/..%5csecret.txt",
        "/almanac/boards/..%2f..%2f..%2fsecret.txt",
        "//secret.txt",
        "/almanac//index.html",
        "/./almanac/index.html",
        "/almanac/./index.html",
        "/.hidden",
        "/almanac/.hidden",
        "/link-out/secret.txt",
        "/almanac/secret-link.txt",
        "/almanac/%00",
        "/%",
    ] {
        let reply = get(port, path);
        assert!(!reply.text().contains(MARKER), "{path} gave up the secret");
        assert!(
            matches!(reply.status, 400 | 404),
            "{path} gave {}",
            reply.status
        );
    }
    let absolute = call(
        port,
        "GET",
        &format!("http://127.0.0.1:{port}/almanac/index.html"),
    )
    .send();
    assert_eq!(absolute.status, 400);
}

#[test]
fn a_request_with_another_host_is_refused_for_files_and_for_the_endpoint() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let body = json!({"op": "delete", "id": 1});
    for host in [
        format!("{MARKER}.example"),
        format!("{MARKER}.example:{port}"),
        "127.0.0.1".to_owned(),
        "localhost".to_owned(),
        format!("127.0.0.1:{}", port.wrapping_add(1)),
        format!("localhost:{}", port.wrapping_add(1)),
        format!("127.0.0.1.{MARKER}:{port}"),
        format!("0.0.0.0:{port}"),
        String::new(),
    ] {
        let before = snapshot(tree.base());
        for reply in [
            call(port, "GET", "/almanac/index.html")
                .with("Host", &host)
                .send(),
            call(port, "GET", "/__comments/").with("Host", &host).send(),
            post(port, "/__comments/almanac/demo", &body)
                .with("Host", &host)
                .send(),
        ] {
            assert_eq!(reply.status, 403, "Host {host:?}");
            assert!(!reply.text().contains(MARKER));
        }
        assert_eq!(snapshot(tree.base()), before);
    }
    let none = call(port, "GET", "/almanac/index.html")
        .without("Host")
        .send();
    assert_eq!(none.status, 403);
    for host in [
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("LocalHost:{port}"),
    ] {
        let reply = call(port, "GET", "/almanac/index.html")
            .with("Host", &host)
            .send();
        assert_eq!(reply.status, 200, "Host {host}");
    }
}

// --- the write endpoint ---

fn add_body() -> Value {
    json!({
        "op": "add", "flow": "idle", "screen": null, "width": null, "theme": null,
        "x": 5, "y": 6, "text": "Move this left", "target": "main", "target_text": "Idle"
    })
}

#[test]
fn an_add_on_a_screen_saves_which_of_the_matching_elements_the_pin_was_on() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let body = json!({
        "op": "add", "flow": "running", "screen": "demo-running.html", "width": 1280, "theme": "dark",
        "x": 5, "y": 6, "text": "Bigger", "target": "a.al-day__action", "target_text": "Write",
        "target_nth": 4, "target_of": 12
    });
    let added = post(port, "/__comments/almanac/demo", &body).send();
    assert_eq!(added.status, 200, "{}", added.text());
    let new = added.comments().pop().unwrap();
    assert_eq!(
        (new["target_nth"].as_u64(), new["target_of"].as_u64()),
        (Some(4), Some(12))
    );
    let saved = tree.read("almanac/comments/demo.jsonl");
    assert!(
        saved.lines().nth(2).unwrap().contains(
            r#""target":"a.al-day__action","target_text":"Write","target_nth":4,"target_of":12,"text":"Bigger""#
        ),
        "{saved}"
    );

    let on_board = post(port, "/__comments/almanac/demo", &add_body()).send();
    let last = on_board.comments().pop().unwrap();
    assert_eq!(
        (&last["target_nth"], &last["target_of"]),
        (&Value::Null, &Value::Null)
    );
}

#[test]
fn a_page_can_tell_this_server_from_a_plain_static_one() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let reply = get(port, "/__comments/");
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("content-type"), Some("application/json"));
    let info = reply.json();
    assert_eq!(info["save"], true);
    assert_eq!(
        info["ops"],
        json!(["add", "edit", "reply", "resolve", "reopen", "delete"])
    );
    assert_eq!(info["limits"]["text"], 4000);
    assert_eq!(info["limits"]["body_bytes"], 16384);
    assert_eq!(info["limits"]["matches"], 100_000);
}

#[test]
fn every_operation_works_through_the_endpoint_and_the_file_follows() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let path = "/__comments/almanac/demo";
    let file = "almanac/comments/demo.jsonl";
    let original = tree.read(file);

    let added = post(port, path, &add_body()).send();
    assert_eq!(added.status, 200, "{}", added.text());
    assert_eq!(added.header("content-type"), Some("application/json"));
    let comments = added.comments();
    assert_eq!(comments.len(), 3);
    let new = comments.last().unwrap();
    assert_eq!(
        (new["id"].as_u64(), new["status"].as_str()),
        (Some(3), Some("open"))
    );
    assert_eq!(new["text"], "Move this left");
    assert_eq!(new["target_text"], "Idle");
    let at = Stamp::parse(new["at"].as_str().unwrap()).unwrap();
    assert!(
        Stamp::now().unix().abs_diff(at.unix()) < 10,
        "the server's clock stamps it"
    );
    assert!(
        tree.read(file).starts_with(&original),
        "the old lines are untouched"
    );
    assert_eq!(tree.read(file).lines().count(), 3);

    let edited = post(
        port,
        path,
        &json!({"op": "edit", "id": 3, "text": "Move this right"}),
    )
    .send();
    assert_eq!(edited.comments()[2]["text"], "Move this right");

    let replied = post(
        port,
        path,
        &json!({"op": "reply", "id": 1, "text": "Which link?"}),
    )
    .send();
    let reply = &replied.comments()[0]["replies"][0];
    assert_eq!(
        (reply["by"].as_str(), reply["text"].as_str()),
        (Some("reviewer"), Some("Which link?"))
    );
    assert!(Stamp::parse(reply["at"].as_str().unwrap()).is_ok());

    let resolved = post(
        port,
        path,
        &json!({"op": "resolve", "id": 1, "text": "Fine now"}),
    )
    .send();
    assert_eq!(resolved.comments()[0]["status"], "resolved");
    assert_eq!(resolved.comments()[0]["replies"][1]["text"], "Fine now");
    let reopened = post(port, path, &json!({"op": "reopen", "id": 1})).send();
    assert_eq!(reopened.comments()[0]["status"], "open");

    let deleted = post(port, path, &json!({"op": "delete", "id": 3})).send();
    assert_eq!(deleted.comments().len(), 2);
    assert!(tree.read(file).ends_with("{\"deleted\":3}\n"));
    let again = post(port, path, &add_body()).send();
    assert_eq!(again.comments().last().unwrap()["id"], 4, "3 stays unused");

    for id in [1, 2, 4] {
        let last = post(port, path, &json!({"op": "delete", "id": id})).send();
        assert_eq!(last.status, 200);
    }
    assert!(!tree.exists(file), "a file with nothing left is removed");
    assert!(tree.exists("almanac/boards/demo.html"));
    let empty = post(port, path, &json!({"op": "reopen", "id": 1})).send();
    assert_eq!(empty.status, 404);
    assert_eq!(post(port, path, &add_body()).send().comments()[0]["id"], 1);
}

#[test]
fn only_the_comment_file_of_the_board_is_written() {
    let tree = tree();
    std::fs::write(tree.base().join("outside.txt"), "x").unwrap();
    let before = snapshot(tree.base());
    let server = start(&tree);
    let port = server.port();
    let reply = post(port, "/__comments/almanac/other", &add_body()).send();
    assert_eq!(reply.status, 200);
    let after = snapshot(tree.base());
    let changed: Vec<&String> = after
        .keys()
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    assert_eq!(changed, ["design/almanac/comments/other.jsonl"]);
    assert_eq!(before.keys().count() + 1, after.keys().count());
}

/// A request that must be refused, with the status it must get, and the proof that it changed
/// nothing and quoted nothing back.
struct Refused<'a> {
    tree: &'a Tree,
    before: std::collections::BTreeMap<String, Vec<u8>>,
}

impl<'a> Refused<'a> {
    fn new(tree: &'a Tree) -> Self {
        Refused {
            tree,
            before: snapshot(tree.base()),
        }
    }

    fn check(&self, what: &str, reply: Reply, statuses: &[u16]) {
        assert!(
            statuses.contains(&reply.status),
            "{what}: got {} {}",
            reply.status,
            reply.text()
        );
        let text = reply.text();
        assert!(
            !text.contains(MARKER),
            "{what}: the answer quotes the request: {text}"
        );
        if reply.status != 301 {
            let body = reply.json();
            assert_eq!(body.as_object().unwrap().len(), 1, "{what}: {text}");
            assert!(
                body["error"].as_str().is_some_and(|e| !e.is_empty()),
                "{what}: {text}"
            );
        }
        assert_eq!(
            snapshot(self.tree.base()),
            self.before,
            "{what}: something was written"
        );
    }
}

const PATH: &str = "/__comments/almanac/demo";

#[test]
fn a_write_from_another_origin_or_with_none_is_refused() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let refused = Refused::new(&tree);
    let body = add_body();
    for origin in [
        format!("http://{MARKER}.example"),
        "null".to_owned(),
        format!("http://127.0.0.1:{}", port.wrapping_add(1)),
        format!("https://127.0.0.1:{port}"),
        format!("http://127.0.0.1:{port}.{MARKER}.example"),
        format!("http://127.0.0.1.{MARKER}:{port}"),
        "http://127.0.0.1".to_owned(),
        format!("http://0.0.0.0:{port}"),
        String::new(),
    ] {
        refused.check(
            &format!("Origin {origin:?}"),
            post(port, PATH, &body).with("Origin", &origin).send(),
            &[403],
        );
    }
    refused.check(
        "no Origin",
        post(port, PATH, &body).without("Origin").send(),
        &[403],
    );
    let own = post(port, PATH, &body)
        .with("Origin", &format!("http://localhost:{port}"))
        .send();
    assert_eq!(own.status, 200, "{}", own.text());
}

#[test]
fn a_write_needs_the_json_type_and_the_custom_header_and_a_preflight_is_refused() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let refused = Refused::new(&tree);
    let body = add_body();
    for kind in [
        "text/plain",
        "application/x-www-form-urlencoded",
        "multipart/form-data; boundary=x",
        "application/json-patch+json",
        "application/jsonx",
        MARKER,
    ] {
        refused.check(
            &format!("type {kind}"),
            post(port, PATH, &body).with("Content-Type", kind).send(),
            &[415],
        );
    }
    refused.check(
        "no type",
        post(port, PATH, &body).without("Content-Type").send(),
        &[415],
    );
    for value in ["0", "true", "", MARKER] {
        refused.check(
            &format!("X-Design-Comments {value:?}"),
            post(port, PATH, &body)
                .with("X-Design-Comments", value)
                .send(),
            &[403],
        );
    }
    refused.check(
        "no custom header",
        post(port, PATH, &body).without("X-Design-Comments").send(),
        &[403],
    );

    let preflight = call(port, "OPTIONS", PATH)
        .header("Origin", &format!("http://{MARKER}.example"))
        .header("Access-Control-Request-Method", "POST")
        .header(
            "Access-Control-Request-Headers",
            "content-type,x-design-comments",
        )
        .send();
    refused.check("preflight", preflight, &[405]);
    let allowed = post(port, PATH, &body)
        .with("Content-Type", "Application/JSON; charset=utf-8")
        .send();
    assert_eq!(allowed.status, 200);
}

#[test]
fn a_body_is_read_by_its_content_length_and_a_large_one_is_refused_unread() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let refused = Refused::new(&tree);
    let body = add_body();
    refused.check(
        "no length",
        post(port, PATH, &body).without("Content-Length").send(),
        &[411],
    );

    let chunked = call(port, "POST", PATH)
        .header("Origin", &format!("http://127.0.0.1:{port}"))
        .header("Content-Type", "application/json")
        .header("X-Design-Comments", "1")
        .header("Transfer-Encoding", "chunked");
    let mut raw = chunked.bytes();
    raw.extend_from_slice(
        format!("{:x}\r\n{}\r\n0\r\n\r\n", body.to_string().len(), body).as_bytes(),
    );
    let mut stream = connect(port);
    stream.write_all(&raw).unwrap();
    refused.check("chunked", read_reply(&mut stream), &[411]);

    for length in ["abc", "-1", "1e3", "+5", "", "12 34"] {
        let reply = post(port, PATH, &body)
            .header("Content-Length", length)
            .send();
        refused.check(&format!("length {length:?}"), reply, &[400]);
    }

    let started = Instant::now();
    for length in ["16385", "1000000", "99999999999999999999999999"] {
        let reply = post(port, PATH, &body)
            .with("Content-Length", length)
            .body(b"")
            .send();
        refused.check(&format!("declared {length}"), reply, &[413, 400]);
    }
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "a large body is refused without waiting for it"
    );

    let big = vec![b' '; 16385];
    refused.check(
        "a 16385 byte body",
        post(port, PATH, &body).body(&big).send(),
        &[413],
    );

    let mut exact = br#"{"op":"delete","id":1}"#.to_vec();
    exact.resize(16384, b' ');
    let reply = post(port, PATH, &body).body(&exact).send();
    assert_eq!(
        reply.status,
        200,
        "16384 bytes is within the limit: {}",
        reply.text()
    );

    let refused = Refused::new(&tree);
    let mut stream = connect(port);
    let short = post(port, PATH, &body)
        .with("Content-Length", "400")
        .body(b"{\"op\"");
    stream.write_all(&short.bytes()).unwrap();
    stream.shutdown(Shutdown::Write).unwrap();
    refused.check("a short body", read_reply(&mut stream), &[400]);
}

#[test]
fn a_path_that_is_not_a_board_is_not_found_and_nothing_is_written() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let refused = Refused::new(&tree);
    let body = add_body();
    for path in [
        "/__comments/../almanac/demo",
        "/__comments/almanac/..",
        "/__comments/almanac/%2e%2e",
        "/__comments/%2e%2e/demo",
        "/__comments/almanac%2fx/demo",
        "/__comments/almanac/demo%2fx",
        "/__comments/almanac/demo/extra",
        "/__comments/almanac/demo/",
        "/__comments/almanac/",
        "/__comments/almanac",
        "/__comments/almanac/nope",
        "/__comments/nope/demo",
        "/__comments/Almanac/demo",
        "/__comments/almanac/Demo",
        "/__comments//demo",
        "/__comments/almanac/demo.html",
        "/__comments/almanac/demo.jsonl",
        "/__comments/almanac/..%2fcomments%2fdemo",
        &format!("/__comments/almanac/{MARKER}"),
    ] {
        refused.check(path, post(port, path, &body).send(), &[400, 404]);
    }
}

#[test]
fn every_other_method_on_the_endpoint_and_a_post_anywhere_else_is_405() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let refused = Refused::new(&tree);
    let own_origin = format!("http://127.0.0.1:{port}");
    for method in [
        "GET", "HEAD", "PUT", "DELETE", "PATCH", "OPTIONS", "TRACE", "CONNECT", "PROPFIND",
    ] {
        let reply = call(port, method, PATH)
            .header("Origin", &own_origin)
            .send();
        if method == "HEAD" {
            assert_eq!(reply.status, 405);
        } else {
            refused.check(method, reply, &[405]);
        }
    }
    for path in [
        "/almanac/index.html",
        "/",
        "/__comments",
        "/almanac/comments/demo.jsonl",
        "/nothing",
    ] {
        let reply = post(port, path, &add_body()).send();
        refused.check(&format!("POST {path}"), reply, &[405]);
    }
    for method in ["PUT", "DELETE", "OPTIONS"] {
        refused.check(
            method,
            call(port, method, "/almanac/index.html").send(),
            &[405],
        );
    }
    refused.check(
        "POST on the capability",
        post(port, "/__comments/", &add_body()).send(),
        &[405],
    );
}

#[test]
fn the_client_cannot_say_who_wrote_or_when_and_an_unknown_field_is_refused() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let refused = Refused::new(&tree);
    let with = |extra: &str, value: Value, mut base: Value| {
        base[extra] = value;
        base
    };
    for (what, body) in [
        (
            "by on a reply",
            with(
                "by",
                json!("agent"),
                json!({"op": "reply", "id": 1, "text": "x"}),
            ),
        ),
        (
            "by on a resolve",
            with("by", json!("agent"), json!({"op": "resolve", "id": 1})),
        ),
        (
            "at on a reply",
            with(
                "at",
                json!("2020-01-01T00:00:00Z"),
                json!({"op": "reply", "id": 1, "text": "x"}),
            ),
        ),
        (
            "at on an add",
            with("at", json!("2020-01-01T00:00:00Z"), add_body()),
        ),
        ("id on an add", with("id", json!(99), add_body())),
        (
            "status on an add",
            with("status", json!("resolved"), add_body()),
        ),
        ("replies on an add", with("replies", json!([]), add_body())),
        ("a field of its own", with(MARKER, json!(1), add_body())),
        (
            "a field of its own on a delete",
            with(MARKER, json!(1), json!({"op": "delete", "id": 1})),
        ),
    ] {
        refused.check(
            what,
            post(port, PATH, &body)
                .body(body.to_string().as_bytes())
                .send(),
            &[400],
        );
    }
}

#[test]
fn a_body_that_is_not_a_good_operation_is_a_400_in_plain_words() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let refused = Refused::new(&tree);
    let long = "x".repeat(4001);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("not JSON", MARKER.as_bytes().to_vec()),
        ("an array", format!("[\"{MARKER}\"]").into_bytes()),
        ("empty", Vec::new()),
        ("no op", br#"{"id":1}"#.to_vec()),
        ("an unknown op", format!(r#"{{"op":"{MARKER}","id":1}}"#).into_bytes()),
        ("a text too long", json!({"op": "reply", "id": 1, "text": long}).to_string().into_bytes()),
        ("an empty text", br#"{"op":"reply","id":1,"text":"   "}"#.to_vec()),
        ("a comment that is not there", br#"{"op":"reply","id":77,"text":"x"}"#.to_vec()),
        ("an id that is a string", format!(r#"{{"op":"delete","id":"{MARKER}"}}"#).into_bytes()),
        ("a pin with a screen and no width", json!({"op":"add","flow":"idle","screen":"a.html","width":null,"theme":null,"x":1,"y":2,"text":"t"}).to_string().into_bytes()),
        ("a flow with a bad name", json!({"op":"add","flow":format!("{MARKER}!"),"screen":null,"width":null,"theme":null,"x":1,"y":2,"text":"t"}).to_string().into_bytes()),
        ("a place among the targets with no total", json!({"op":"add","flow":"running","screen":"demo-running.html","width":1280,"theme":"dark","x":1,"y":2,"text":"t","target":"a","target_nth":1}).to_string().into_bytes()),
        ("a place past the total", json!({"op":"add","flow":"running","screen":"demo-running.html","width":1280,"theme":"dark","x":1,"y":2,"text":"t","target":"a","target_nth":3,"target_of":2}).to_string().into_bytes()),
        ("a place on the board", json!({"op":"add","flow":"idle","screen":null,"width":null,"theme":null,"x":1,"y":2,"text":"t","target":"main","target_nth":1,"target_of":1}).to_string().into_bytes()),
    ];
    for (what, body) in cases {
        let reply = post(port, PATH, &Value::Null)
            .body(&body)
            .with("Content-Length", &body.len().to_string())
            .send();
        let wanted: &[u16] = if what == "a comment that is not there" {
            &[404]
        } else {
            &[400]
        };
        refused.check(what, reply, wanted);
    }
}

#[test]
fn a_file_that_is_broken_on_disk_is_not_changed_and_answers_409() {
    let tree = tree();
    tree.put("almanac/comments/demo.jsonl", "not json\n");
    let server = start(&tree);
    let refused = Refused::new(&tree);
    let reply = post(server.port(), PATH, &add_body()).send();
    refused.check("a broken file", reply, &[409]);
}

#[test]
fn writes_at_the_same_time_lose_none() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let threads: Vec<_> = (0..16)
        .map(|n| {
            std::thread::spawn(move || {
                let mut body = add_body();
                body["text"] = json!(format!("comment {n}"));
                post(port, PATH, &body).send().status
            })
        })
        .collect();
    for thread in threads {
        assert_eq!(thread.join().unwrap(), 200);
    }
    let file = tree.read("almanac/comments/demo.jsonl");
    let mut ids: Vec<u64> = file
        .lines()
        .map(|l| {
            serde_json::from_str::<Value>(l).unwrap()["id"]
                .as_u64()
                .unwrap()
        })
        .collect();
    ids.sort_unstable();
    assert_eq!(ids, (1..=18).collect::<Vec<_>>());
}

#[test]
fn one_request_is_read_from_a_connection_and_what_follows_it_is_never_run() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let before = snapshot(tree.base());
    let smuggled = post(port, PATH, &add_body()).bytes();

    let mut first = call(port, "GET", "/almanac/index.html").bytes();
    first.extend_from_slice(&smuggled);
    let mut stream = connect(port);
    stream.write_all(&first).unwrap();
    let reply = read_reply(&mut stream);
    assert_eq!(reply.status, 200);
    assert_eq!(
        reply.text(),
        "<p>index</p>",
        "one answer, and it is the first request's"
    );

    let mut body = vec![b' '; 20_000];
    body.extend_from_slice(&smuggled);
    let big = call(port, "POST", PATH)
        .header("Origin", "http://evil.example")
        .header("Content-Type", "application/json")
        .header("X-Design-Comments", "1")
        .body(&body);
    let mut stream = connect(port);
    stream.write_all(&big.bytes()).unwrap();
    let reply = read_reply(&mut stream);
    assert_eq!(reply.status, 403);
    assert_eq!(
        snapshot(tree.base()),
        before,
        "a request inside another request's body ran"
    );
}

#[test]
fn a_client_that_asks_for_100_continue_gets_it_before_it_sends_a_large_body() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let mut body = add_body();
    body["text"] = json!("long ".repeat(400));
    let request = post(port, PATH, &body).header("Expect", "100-continue");
    let bytes = request.bytes();
    let split = bytes.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let mut stream = connect(port);
    stream.write_all(&bytes[..split]).unwrap();
    let mut interim = [0u8; 25];
    stream.read_exact(&mut interim).unwrap();
    assert_eq!(&interim, b"HTTP/1.1 100 Continue\r\n\r\n");
    stream.write_all(&bytes[split..]).unwrap();
    assert_eq!(read_reply(&mut stream).status, 200);
}

#[test]
fn a_client_that_sends_nothing_does_not_stop_the_next_one_being_served() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let _idle = connect(port);
    let mut half = connect(port);
    half.write_all(b"GET /almanac/index.html HTTP/1.1\r\nHost: ")
        .unwrap();
    assert_eq!(get(port, "/almanac/index.html").status, 200);
}

#[test]
fn a_malformed_request_gets_a_400_or_no_answer_and_the_server_goes_on() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    for raw in [
        &b"GARBAGE\r\n\r\n"[..],
        b"GET / HTTP/9.9\r\n\r\n",
        b"GET /\x00 HTTP/1.1\r\n\r\n",
        b"\xff\xfe\xfd\r\n\r\n",
        b"GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n",
    ] {
        let mut stream = connect(port);
        stream.write_all(raw).unwrap();
        let reply = read_reply(&mut stream);
        assert_eq!(reply.status, 400, "{raw:?}");
    }
    let huge = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(20_000));
    let mut stream = connect(port);
    stream.write_all(huge.as_bytes()).unwrap();
    assert_eq!(read_reply(&mut stream).status, 431);
    assert_eq!(get(port, "/almanac/index.html").status, 200);
}

// --- live updates ---

/// Longer than any wait needs, so that a loaded machine is slow and not wrong. A test that waits
/// for this long has failed.
const LONG: Duration = Duration::from_secs(10);

/// An open stream whose head has been read and checked.
struct Events {
    stream: TcpStream,
    /// Bytes after the head that no whole event has used yet.
    pending: Vec<u8>,
}

enum Next {
    /// An event, by its id and its JSON.
    Event(String, Value),
    Closed,
    Quiet,
}

fn open_events(port: u16) -> Events {
    try_events(call(port, "GET", "/__changes")).unwrap()
}

/// The stream, or the whole refusal when the server did not open one.
fn try_events(request: Call) -> Result<Events, Reply> {
    let mut stream = connect(request.port);
    stream.write_all(&request.bytes()).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(50)))
        .unwrap();
    let deadline = Instant::now() + LONG;
    let mut data = Vec::new();
    let split = loop {
        if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        assert!(Instant::now() < deadline, "no head: {data:?}");
        let mut chunk = [0u8; 1024];
        match stream.read(&mut chunk) {
            Ok(0) => panic!(
                "closed before the head: {:?}",
                String::from_utf8_lossy(&data)
            ),
            Ok(n) => data.extend_from_slice(&chunk[..n]),
            Err(_) => {}
        }
    };
    let head = String::from_utf8_lossy(&data[..split]).into_owned();
    if !head.starts_with("HTTP/1.1 200 OK\r\n") {
        stream.set_read_timeout(Some(LONG)).unwrap();
        let mut again = data.clone();
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).ok();
        again.extend_from_slice(&rest);
        return Err(parse_reply(&again));
    }
    let lower = format!("{head}\r\n").to_ascii_lowercase();
    assert!(
        lower.contains("\r\ncontent-type: text/event-stream\r\n"),
        "{head}"
    );
    assert!(lower.contains("\r\ncache-control: no-store\r\n"), "{head}");
    assert!(lower.contains("\r\nconnection: close\r\n"), "{head}");
    assert!(!lower.contains("content-length"), "{head}");
    assert!(!lower.contains("access-control-"), "{head}");
    Ok(Events {
        stream,
        pending: data[split + 4..].to_vec(),
    })
}

fn parse_reply(data: &[u8]) -> Reply {
    let split = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&data[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    Reply {
        status,
        headers: lines
            .map(|l| {
                let (k, v) = l.split_once(": ").unwrap();
                (k.to_owned(), v.to_owned())
            })
            .collect(),
        body: data[split + 4..].to_vec(),
    }
}

impl Events {
    /// The next event that holds paths, within `within`. Comment lines and the `retry` line are
    /// not events.
    fn next(&mut self, within: Duration) -> Next {
        let deadline = Instant::now() + within;
        loop {
            while let Some(at) = self.pending.windows(2).position(|w| w == b"\n\n") {
                let frame: Vec<u8> = self.pending.drain(..at + 2).collect();
                let text = String::from_utf8(frame).unwrap();
                let data: Vec<&str> = text
                    .lines()
                    .filter_map(|l| l.strip_prefix("data: "))
                    .collect();
                if data.is_empty() {
                    continue;
                }
                assert_eq!(data.len(), 1, "one line of data: {text:?}");
                let json: Value = serde_json::from_str(data[0]).unwrap();
                let id = text
                    .lines()
                    .find_map(|l| l.strip_prefix("id: "))
                    .unwrap_or_else(|| panic!("no id in {text:?}"));
                return Next::Event(id.to_owned(), json);
            }
            if Instant::now() >= deadline {
                return Next::Quiet;
            }
            let mut chunk = [0u8; 4096];
            match self.stream.read(&mut chunk) {
                Ok(0) => return Next::Closed,
                Ok(n) => self.pending.extend_from_slice(&chunk[..n]),
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        || error.kind() == std::io::ErrorKind::TimedOut => {}
                Err(_) => return Next::Closed,
            }
        }
    }

    /// The id and the JSON of the next event, which must come within `LONG`.
    fn event(&mut self) -> (String, Value) {
        match self.next(LONG) {
            Next::Event(id, json) => (id, json),
            Next::Closed => panic!("the stream closed, and no event came"),
            Next::Quiet => panic!("no event came within {LONG:?}"),
        }
    }

    /// The paths of the next event, which must come within `LONG` and name every path that
    /// changed.
    fn paths(&mut self) -> Vec<String> {
        let (_, json) = self.event();
        assert_eq!(json.get("stale"), None, "{json}");
        serde_json::from_value(json["paths"].clone()).unwrap()
    }

    fn no_event_within(&mut self, within: Duration) {
        match self.next(within) {
            Next::Quiet => {}
            Next::Event(_, json) => panic!("an event came that should not have: {json}"),
            Next::Closed => panic!("the stream closed"),
        }
    }

    /// Whether the server closes the stream within `within`.
    fn closes_within(&mut self, within: Duration) -> bool {
        matches!(self.next(within), Next::Closed)
    }
}

#[test]
fn a_stream_names_the_path_of_a_file_that_is_added_changed_renamed_in_or_deleted() {
    let tree = tree();
    let server = start_live(&tree);
    let mut events = open_events(server.port());

    tree.put("almanac/screens/new.html", "<p>new</p>");
    assert_eq!(events.paths(), ["almanac/screens/new.html"], "added");

    tree.put("almanac/screens/new.html", "<p>new and longer</p>");
    assert_eq!(events.paths(), ["almanac/screens/new.html"], "changed");

    tree.put("almanac/screens/new.html", "<p>new and Longer</p>");
    assert_eq!(
        events.paths(),
        ["almanac/screens/new.html"],
        "rewritten with the same length"
    );

    let staged = tree.base().join("staged.html");
    std::fs::write(&staged, "<p>staged</p>").unwrap();
    std::fs::rename(&staged, tree.path().join("almanac/screens/renamed.html")).unwrap();
    assert_eq!(
        events.paths(),
        ["almanac/screens/renamed.html"],
        "renamed in"
    );

    std::fs::write(&staged, "<p>replaces the index</p>").unwrap();
    std::fs::rename(&staged, tree.path().join("almanac/index.html")).unwrap();
    assert_eq!(
        events.paths(),
        ["almanac/index.html"],
        "renamed over a file"
    );

    std::fs::remove_file(tree.path().join("almanac/screens/new.html")).unwrap();
    assert_eq!(events.paths(), ["almanac/screens/new.html"], "deleted");
    events.no_event_within(Duration::from_millis(400));
}

#[test]
fn writes_in_a_burst_arrive_as_one_event_that_names_them_all() {
    let tree = tree();
    let server = start_live(&tree);
    let mut events = open_events(server.port());
    let names: Vec<String> = (0..6).map(|n| format!("almanac/burst-{n}.css")).collect();
    // The writes last longer than one poll, so a server that announced at the first walk to see a
    // change would split them.
    for name in &names {
        tree.put(name, "a { margin: 0 }");
        std::thread::sleep(Duration::from_millis(40));
    }
    assert_eq!(events.paths(), names);
    events.no_event_within(Duration::from_millis(500));
}

#[test]
fn a_file_or_folder_whose_name_starts_with_a_dot_makes_no_event() {
    let tree = tree();
    let server = start_live(&tree);
    let mut events = open_events(server.port());
    tree.put(".hidden.css", "x");
    tree.put("almanac/.cache/x.css", "x");
    tree.put("almanac/screens/.swap.html.tmp", "x");
    tree.put("almanac/visible.css", "x");
    assert_eq!(
        events.paths(),
        ["almanac/visible.css"],
        "the dot files are not named, in this event or one before it"
    );
}

#[test]
fn a_comment_saved_through_the_endpoint_is_a_change_of_its_file_and_of_no_temporary_one() {
    let tree = tree();
    let server = start_live(&tree);
    let mut events = open_events(server.port());
    let reply = post(
        server.port(),
        "/__comments/almanac/demo",
        &json!({"op": "resolve", "id": 1}),
    )
    .send();
    assert_eq!(reply.status, 200);
    assert_eq!(events.paths(), ["almanac/comments/demo.jsonl"]);
}

#[test]
fn the_stream_has_the_refusals_of_every_other_address() {
    let tree = tree();
    let server = start_live(&tree);
    let port = server.port();
    for host in [
        format!("{MARKER}.example"),
        format!("{MARKER}.example:{port}"),
        "127.0.0.1".to_owned(),
        format!("127.0.0.1:{}", port.wrapping_add(1)),
        format!("0.0.0.0:{port}"),
        String::new(),
    ] {
        let refused = try_events(call(port, "GET", "/__changes").with("Host", &host))
            .err()
            .unwrap_or_else(|| panic!("a stream opened for Host {host:?}"));
        assert_eq!(refused.status, 403, "Host {host:?}");
        assert!(!refused.text().contains(MARKER));
    }
    let none = try_events(call(port, "GET", "/__changes").without("Host"))
        .err()
        .unwrap();
    assert_eq!(none.status, 403);
    for origin in [
        "http://evil.example",
        "null",
        "http://127.0.0.1",
        &format!("http://127.0.0.1:{}", port.wrapping_add(1)),
    ] {
        let refused = try_events(call(port, "GET", "/__changes").header("Origin", origin))
            .err()
            .unwrap_or_else(|| panic!("a stream opened for Origin {origin:?}"));
        assert_eq!(refused.status, 403, "Origin {origin}");
        assert_eq!(
            refused.json()["error"],
            "this endpoint answers only the design's own page"
        );
    }
    for origin in [
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
    ] {
        let own = call(port, "GET", "/__changes").header("Origin", &origin);
        assert!(try_events(own).is_ok(), "the page's own Origin {origin}");
    }
    for method in ["POST", "PUT", "DELETE", "OPTIONS", "PATCH"] {
        let reply = call(port, method, "/__changes").send();
        assert_eq!(reply.status, 405, "{method}");
        assert_eq!(reply.header("allow"), Some("GET, HEAD"), "{method}");
    }
    let head = call(port, "HEAD", "/__changes").send();
    assert_eq!(head.status, 200);
    assert_eq!(head.header("content-type"), Some("text/event-stream"));
    assert!(head.body.is_empty());
    for path in ["/__changes/", "/__changes/x", "/__changes.js", "/__change"] {
        assert_eq!(get(port, path).status, 404, "{path}");
    }
    for host in [format!("localhost:{port}"), format!("LocalHost:{port}")] {
        assert!(try_events(call(port, "GET", "/__changes?x=1").with("Host", &host)).is_ok());
    }
}

#[test]
fn a_client_past_the_limit_is_told_503_and_files_are_still_served_and_a_closed_stream_frees_a_place()
 {
    let tree = tree();
    let server = start_live(&tree);
    let port = server.port();
    let mut held: Vec<Events> = (0..MAX_STREAMS).map(|_| open_events(port)).collect();

    let refused = try_events(call(port, "GET", "/__changes")).err().unwrap();
    assert_eq!(refused.status, 503);
    assert_eq!(refused.header("content-type"), Some("application/json"));
    assert!(
        refused.json()["error"]
            .as_str()
            .unwrap()
            .contains("listening")
    );

    for _ in 0..20 {
        assert_eq!(get(port, "/almanac/index.html").status, 200);
    }
    tree.put("almanac/late.css", "x");
    for events in &mut held {
        assert_eq!(
            events.paths(),
            ["almanac/late.css"],
            "every stream hears it"
        );
    }

    drop(held.pop());
    let deadline = Instant::now() + LONG;
    loop {
        match try_events(call(port, "GET", "/__changes")) {
            Ok(_) => break,
            Err(refused) => {
                assert_eq!(refused.status, 503);
                assert!(
                    Instant::now() < deadline,
                    "the place of the stream that was closed is never free"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

#[test]
fn a_server_with_open_streams_stops_at_once_and_ends_them() {
    let tree = tree();
    let server = start_live(&tree);
    let mut streams: Vec<Events> = (0..3).map(|_| open_events(server.port())).collect();
    let started = Instant::now();
    drop(server);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "stopping took {:?}",
        started.elapsed()
    );
    for events in &mut streams {
        assert!(events.closes_within(LONG), "a stream stayed open");
    }
}

#[test]
fn a_page_that_reloads_does_not_leave_streams_behind() {
    let tree = tree();
    let server = start_live(&tree);
    let port = server.port();
    for _ in 0..(MAX_STREAMS * 3) {
        let deadline = Instant::now() + LONG;
        loop {
            match try_events(call(port, "GET", "/__changes")) {
                Ok(events) => break drop(events),
                Err(_) => {
                    assert!(Instant::now() < deadline, "streams stay behind");
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }
}

/// The id of the last change before the page was sent, which its script names.
fn since_of(page: &Reply) -> String {
    let text = page.text();
    let at = text.find(SCRIPT_OPEN).unwrap() + SCRIPT_OPEN.len() + 1;
    let end = at + text[at..].find('"').unwrap();
    text[at..end].to_owned()
}

fn events_since(port: u16, since: &str) -> Events {
    try_events(call(port, "GET", &format!("/__changes?since={since}"))).unwrap()
}

/// A page starts to listen a while after it was sent. A change announced in between is told to its
/// stream first, as one event that names every path that changed after the page was sent, with the
/// id of the last change. The browser names the last event it had when it asks again, and that is
/// what counts then.
#[test]
fn a_stream_that_starts_after_a_change_hears_of_it_first() {
    let tree = tree();
    let server = start_live(&tree);
    let port = server.port();
    let mut early = open_events(port);
    let page = since_of(&get(port, "/almanac/boards/demo.html"));
    events_since(port, &page).no_event_within(Duration::from_millis(300));

    tree.put("almanac/screens/new.html", "<p>new</p>");
    let (first, _) = early.event();
    tree.put("almanac/a.css", "a { margin: 0 }");
    let (last, _) = early.event();
    assert_ne!(first, last);
    assert_eq!(since_of(&get(port, "/almanac/index.html")), last);

    let mut late = events_since(port, &page);
    assert_eq!(
        late.event(),
        (
            last.clone(),
            json!({ "paths": ["almanac/a.css", "almanac/screens/new.html"] })
        ),
        "one event with both paths, in path order"
    );
    late.no_event_within(Duration::from_millis(300));
    events_since(port, &last).no_event_within(Duration::from_millis(300));

    let mut again = try_events(
        call(port, "GET", &format!("/__changes?since={page}")).header("Last-Event-ID", &first),
    )
    .unwrap();
    assert_eq!(
        again.event(),
        (last, json!({ "paths": ["almanac/a.css"] })),
        "the last event the browser had counts, and not the address"
    );
}

/// A stream that names a change the server cannot place, as one of the server before a restart, is
/// told that what it missed is not known, so that its page reloads.
#[test]
fn a_stream_that_names_a_change_of_another_server_is_told_it_is_stale() {
    let tree = tree();
    let server = start_live(&tree);
    let other = start_live(&tree);
    let port = server.port();
    let before = since_of(&get(other.port(), "/almanac/index.html"));
    let mut events = events_since(port, &before);
    assert_eq!(
        events.event(),
        (
            since_of(&get(port, "/almanac/index.html")),
            json!({ "paths": [], "stale": true })
        )
    );
    tree.put("almanac/a.css", "a { margin: 0 }");
    assert_eq!(events.paths(), ["almanac/a.css"], "and then it hears on");
}

/// How the script that a live server adds to a page begins.
const SCRIPT_OPEN: &str = "<script data-since=";

#[test]
fn a_live_server_adds_its_script_to_html_and_to_nothing_else() {
    let tree = tree();
    tree.put("almanac/a.css", "a { content: '</body>' }");
    tree.put("almanac/a.js", "let end = '</body>';");
    tree.put("almanac/a.json", "{\"x\": \"</body>\"}");
    tree.put("almanac/a.svg", "<svg>\n</body></svg>");
    tree.put("almanac/shell.htm", "<p>htm</p>");
    let live = start_live(&tree);
    let plain = start(&tree);

    for path in [
        "/almanac/boards/demo.html",
        "/almanac/index.html",
        "/almanac/shell.htm",
    ] {
        let (before, after) = (get(plain.port(), path), get(live.port(), path));
        assert_eq!(before.status, 200);
        assert_eq!(after.status, 200);
        assert_eq!(
            after.header("content-type"),
            before.header("content-type"),
            "{path}"
        );
        let (page, injected) = (before.text(), after.text());
        assert_eq!(injected.matches(SCRIPT_OPEN).count(), 1, "{path}");
        assert!(!page.contains(SCRIPT_OPEN), "{path}");
        assert_eq!(
            after.header("content-length"),
            Some(after.body.len().to_string().as_str()),
            "the length counts the script: {path}"
        );
        let head = call(live.port(), "HEAD", path).send();
        assert_eq!(
            head.header("content-length"),
            after.header("content-length")
        );
        assert!(head.body.is_empty());
        let at = injected.find(SCRIPT_OPEN).unwrap();
        let end = injected.find("</script>\n").unwrap() + "</script>\n".len();
        assert_eq!(
            format!("{}{}", &injected[..at], &injected[end..]),
            page,
            "the page is the file with the script put in: {path}"
        );
        assert!(injected[at..end].contains("unbuilt:change"));
    }
    let board = get(live.port(), "/almanac/boards/demo.html").text();
    assert!(
        board.find(SCRIPT_OPEN).unwrap() < board.rfind("</body>").unwrap(),
        "before the end of the body"
    );
    let index = get(live.port(), "/almanac/index.html").text();
    assert!(
        index.starts_with(&format!("<p>index</p>{SCRIPT_OPEN}")),
        "a page with no body ends with it"
    );

    for path in [
        "/almanac/a.css",
        "/almanac/a.js",
        "/almanac/a.json",
        "/almanac/a.svg",
        "/almanac/comments/demo.jsonl",
        "/almanac/nothing.html",
        "/almanac",
        "/favicon.ico",
    ] {
        let (before, after) = (get(plain.port(), path), get(live.port(), path));
        assert_eq!(after.status, before.status, "{path}");
        assert_eq!(after.body, before.body, "{path}");
        assert_eq!(after.headers, before.headers, "{path}");
    }
}

#[test]
fn with_reload_off_there_is_no_stream_and_no_script() {
    let tree = tree();
    let server = start(&tree);
    let port = server.port();
    let refused = get(port, "/__changes");
    assert_eq!(refused.status, 404);
    assert_eq!(refused.json()["error"], "there is no such file");
    for path in ["/almanac/index.html", "/almanac/boards/demo.html"] {
        assert!(!get(port, path).text().contains(SCRIPT_OPEN), "{path}");
    }
    assert_eq!(get(port, "/almanac/index.html").text(), "<p>index</p>");
    assert_eq!(get(port, "/almanac/boards/demo.html").text(), common::BOARD);
}

#[test]
fn a_server_bound_to_0_0_0_0_accepts_any_host_and_origin_while_keeping_write_guards() {
    let tree = tree();
    let server = Server::bind_addr(
        Design::open(&tree.path()).unwrap(),
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        0,
    )
    .unwrap();
    let local = server.local_addr().unwrap();
    assert_eq!(local.ip(), IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    assert_ne!(local.port(), 0);
    assert_eq!(
        server.address(),
        format!("http://0.0.0.0:{}/almanac/", local.port())
    );

    let running = server.spawn();
    let port = running.port();
    let lan_host = format!("192.168.1.106:{port}");
    let lan_origin = format!("http://192.168.1.106:{port}");

    let page = call(port, "GET", "/almanac/index.html")
        .with("Host", &lan_host)
        .send();
    assert_eq!(page.status, 200);
    assert!(page.text().contains("<p>index</p>"));
    let caps = call(port, "GET", "/__comments/")
        .with("Host", &lan_host)
        .send();
    assert_eq!(caps.status, 200);
    assert_eq!(caps.json()["save"], true);

    let with_origin = post(port, PATH, &add_body())
        .with("Host", &lan_host)
        .with("Origin", &lan_origin)
        .send();
    assert_eq!(with_origin.status, 200, "{}", with_origin.text());
    assert_eq!(with_origin.comments().len(), 3);

    let without_origin = post(port, PATH, &add_body())
        .with("Host", &lan_host)
        .without("Origin")
        .send();
    assert_eq!(without_origin.status, 200, "{}", without_origin.text());
    assert_eq!(without_origin.comments().len(), 4);

    let bad_type = post(port, PATH, &add_body())
        .with("Host", &lan_host)
        .with("Origin", &lan_origin)
        .with("Content-Type", "text/plain")
        .send();
    assert_eq!(bad_type.status, 415);
    let no_proof = post(port, PATH, &add_body())
        .with("Host", &lan_host)
        .with("Origin", &lan_origin)
        .without("X-Design-Comments")
        .send();
    assert_eq!(no_proof.status, 403);

    let selection = json!({
        "product": "almanac",
        "board": "demo",
        "flow": "running",
        "screen": "demo-running.html",
        "width": 1280,
        "theme": "dark",
        "target": "a.al-pool__link",
        "target_text": "Edit",
        "target_nth": 1,
        "target_of": 2
    });
    let put_sel = call(port, "PUT", "/__selection")
        .with("Host", &lan_host)
        .with("Origin", &lan_origin)
        .header("Content-Type", "application/json")
        .header("X-Design-Selection", "1")
        .body(selection.to_string().as_bytes())
        .send();
    assert_eq!(put_sel.status, 200, "{}", put_sel.text());
    assert_eq!(put_sel.json()["selection"]["target"], "a.al-pool__link");

    let get_sel = call(port, "GET", "/__selection")
        .with("Host", &lan_host)
        .header("Origin", "http://other.lan:8080")
        .send();
    assert_eq!(get_sel.status, 200, "{}", get_sel.text());
    assert_eq!(get_sel.json()["selection"]["target"], "a.al-pool__link");

    let del_sel = call(port, "DELETE", "/__selection?product=almanac&board=demo")
        .with("Host", &lan_host)
        .header("X-Design-Selection", "1")
        .send();
    assert_eq!(del_sel.status, 200, "{}", del_sel.text());
    assert!(del_sel.json()["selection"].is_null());

    let sel_no_proof = call(port, "PUT", "/__selection")
        .with("Host", &lan_host)
        .header("Content-Type", "application/json")
        .body(selection.to_string().as_bytes())
        .send();
    assert_eq!(sel_no_proof.status, 403);
    let sel_bad_type = call(port, "PUT", "/__selection")
        .with("Host", &lan_host)
        .header("Content-Type", "text/plain")
        .header("X-Design-Selection", "1")
        .body(selection.to_string().as_bytes())
        .send();
    assert_eq!(sel_bad_type.status, 415);

    let mut stream_with_origin = try_events(
        call(port, "GET", "/__changes")
            .with("Host", &lan_host)
            .header("Origin", &lan_origin),
    )
    .expect("stream should open for non-loopback server with arbitrary Origin");
    let mut stream_without_origin =
        try_events(call(port, "GET", "/__changes").with("Host", &lan_host))
            .expect("stream should open for non-loopback server without Origin");

    let started = Instant::now();
    drop(running);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "stopping took {:?}",
        started.elapsed()
    );
    assert!(stream_with_origin.closes_within(LONG));
    assert!(stream_without_origin.closes_within(LONG));
}

#[test]
fn default_loopback_bind_remains_strict_for_lan_host_and_origin() {
    let tree = tree();
    let server = start_live(&tree);
    let port = server.port();
    let lan_host = format!("192.168.1.106:{port}");
    let lan_origin = format!("http://192.168.1.106:{port}");

    assert_eq!(
        call(port, "GET", "/almanac/index.html")
            .with("Host", &lan_host)
            .send()
            .status,
        403
    );
    assert_eq!(
        post(port, PATH, &add_body())
            .with("Origin", &lan_origin)
            .send()
            .status,
        403
    );
    assert_eq!(
        post(port, PATH, &add_body())
            .without("Origin")
            .send()
            .status,
        403
    );
    assert_eq!(
        try_events(
            call(port, "GET", "/__changes")
                .with("Host", &lan_host)
                .header("Origin", &lan_origin),
        )
        .err()
        .unwrap()
        .status,
        403
    );
}
