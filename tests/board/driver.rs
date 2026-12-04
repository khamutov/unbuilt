//! The driver itself. A board loads without an error only if the driver hears every error a page
//! has, so a driver that missed a kind of them would let a broken board pass.

use crate::browser::{Browser, Problem};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

/// A page with one problem of each kind: an error in the console, an exception, a file that is not
/// there, and a file on a port where nothing listens. `CLOSED` is that port.
const PAGE: &str = r#"<!doctype html><link rel="icon" href="data:,"><title>Problems</title>
<img src="/missing.png"><img src="http://127.0.0.1:CLOSED/gone.png">
<script>
  console.error("a console error", 7);
  setTimeout(() => { throw new Error("an exception"); });
</script>"#;

/// Serves the page at `/` and 404 for any other path, on a port of its own, for as long as the
/// test binary runs.
fn serve(page: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            // The whole request is read before the answer, as a socket closed with unread input
            // is reset, and the browser would see the reset instead of the answer.
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let first = lines.next().unwrap_or_default();
            lines.take_while(|line| !line.is_empty()).for_each(drop);
            let (status, body) = if first.starts_with("GET / ") {
                ("200 OK", page.as_str())
            } else {
                ("404 Not Found", "")
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    address
}

/// The problems of a page are its errors in the console, its exceptions, its answers of 400 or
/// more and its requests that fail, each once and with its address, and nothing else.
pub fn a_page_tells_each_of_its_problems(browser: &Browser) {
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let address = serve(PAGE.replace("CLOSED", &closed.to_string()));
    let mut page = browser.page().unwrap();
    page.navigate(&format!("http://{address}/")).unwrap();

    let until = Instant::now() + Duration::from_secs(10);
    let mut problems = page.problems().unwrap();
    while problems.len() < 4 && Instant::now() < until {
        thread::sleep(Duration::from_millis(20));
        problems = page.problems().unwrap();
    }
    page.drawn().unwrap();
    let problems = page.problems().unwrap();

    assert_eq!(problems.len(), 4, "{problems:#?}");
    let has = |want: &dyn Fn(&Problem) -> bool| problems.iter().any(want);
    assert!(
        has(&|p| matches!(p, Problem::Console(text) if text == "a console error 7")),
        "the console error: {problems:#?}"
    );
    assert!(
        has(&|p| matches!(p, Problem::Exception(text) if text.contains("an exception"))),
        "the exception: {problems:#?}"
    );
    assert!(
        has(
            &|p| matches!(p, Problem::Status { url, status: 404 } if url == &format!("http://{address}/missing.png"))
        ),
        "the missing file: {problems:#?}"
    );
    assert!(
        has(
            &|p| matches!(p, Problem::Failed { url, error } if url == &format!("http://127.0.0.1:{closed}/gone.png") && !error.is_empty())
        ),
        "the request to a closed port: {problems:#?}"
    );
}
