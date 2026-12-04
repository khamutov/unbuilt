//! The part of HTTP/1.1 that this server speaks, and no more. A request is a head, read with
//! limits, and an optional body that the caller reads by its `Content-Length`. An answer is one
//! of a fixed set of headers followed by its body, and the connection is closed after it. One
//! request to a connection leaves nothing for a second request to be smuggled in behind the first.

use serde::Serialize;
use std::io::{self, BufRead, Read, Write};
use std::time::Instant;

/// The request line and the headers, together.
const MAX_HEAD: usize = 16 * 1024;
const MAX_HEADERS: usize = 100;
/// A header that must not appear twice, because two values would be two ways to read it.
const ONCE: [&str; 8] = [
    "host",
    "content-length",
    "content-type",
    "origin",
    "transfer-encoding",
    "x-design-comments",
    "x-design-selection",
    "expect",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    /// The path and the query as sent. It starts with `/`.
    pub target: String,
    headers: Vec<(String, String)>,
}

impl Request {
    /// The value of a header, by name in any case. The headers in `ONCE` appear at most once.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum HeadError {
    /// The client went away, or took too long. There is nobody to answer.
    Closed,
    Bad(&'static str),
    TooLarge,
}

/// Reads the head of a request: `METHOD target HTTP/1.x`, then headers, then an empty line.
pub fn read_head(reader: &mut impl BufRead, deadline: Instant) -> Result<Request, HeadError> {
    let mut budget = MAX_HEAD;
    let request_line = read_line(reader, &mut budget, deadline)?;
    let mut parts = request_line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(HeadError::Bad(
            "the request line is not METHOD target HTTP/1.1",
        ));
    };
    if method.is_empty() || method.len() > 16 || !method.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(HeadError::Bad("the method is not one this server knows"));
    }
    if !target.starts_with('/') {
        return Err(HeadError::Bad(
            "the target must be a path that starts with /",
        ));
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(HeadError::Bad("only HTTP/1.1 and HTTP/1.0 are spoken here"));
    }
    let mut headers: Vec<(String, String)> = Vec::new();
    loop {
        let line = read_line(reader, &mut budget, deadline)?;
        if line.is_empty() {
            break;
        }
        if headers.len() >= MAX_HEADERS {
            return Err(HeadError::TooLarge);
        }
        if line.starts_with([' ', '\t']) {
            return Err(HeadError::Bad(
                "a header line may not continue the one before",
            ));
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(HeadError::Bad("a header line has no colon"));
        };
        if name.is_empty() || !name.bytes().all(is_token) {
            return Err(HeadError::Bad("a header name is not a name"));
        }
        let name = name.to_ascii_lowercase();
        if ONCE.contains(&name.as_str()) && headers.iter().any(|(key, _)| *key == name) {
            return Err(HeadError::Bad(
                "a header that must appear once appears twice",
            ));
        }
        headers.push((name, value.trim_matches([' ', '\t']).to_owned()));
    }
    Ok(Request {
        method: method.to_owned(),
        target: target.to_owned(),
        headers,
    })
}

fn is_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte)
}

/// One line without its line end, as text with no control character in it.
fn read_line(
    reader: &mut impl BufRead,
    budget: &mut usize,
    deadline: Instant,
) -> Result<String, HeadError> {
    let mut line = Vec::new();
    let read = reader
        .by_ref()
        .take(*budget as u64 + 1)
        .read_until(b'\n', &mut line)
        .map_err(|_| HeadError::Closed)?;
    if read == 0 || Instant::now() > deadline {
        return Err(HeadError::Closed);
    }
    if read > *budget {
        return Err(HeadError::TooLarge);
    }
    *budget -= read;
    if line.pop() != Some(b'\n') {
        return Err(HeadError::Closed);
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    if line.iter().any(|b| b.is_ascii_control() && *b != b'\t') {
        return Err(HeadError::Bad("the head has a control character"));
    }
    String::from_utf8(line).map_err(|_| HeadError::Bad("the head is not UTF-8"))
}

/// An answer. It has no way to hold a header other than these, so nothing can add a CORS header,
/// and every answer is written with `Cache-Control: no-store`.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub content_type: &'static str,
    pub body: Vec<u8>,
    /// The `Location` of a redirect.
    pub location: Option<String>,
    /// The `Allow` of a 405.
    pub allow: Option<&'static str>,
}

impl Response {
    pub fn bytes(status: u16, content_type: &'static str, body: Vec<u8>) -> Response {
        Response {
            status,
            content_type,
            body,
            location: None,
            allow: None,
        }
    }

    pub fn json(status: u16, value: &impl Serialize) -> Response {
        match serde_json::to_vec(value) {
            Ok(body) => Response::bytes(status, "application/json", body),
            Err(_) => Response::error(500, "the answer could not be written"),
        }
    }

    /// `{"error":"..."}`, in plain words.
    pub fn error(status: u16, message: &str) -> Response {
        let body = serde_json::json!({ "error": message });
        Response::bytes(status, "application/json", body.to_string().into_bytes())
    }

    pub fn redirect(location: String) -> Response {
        Response {
            location: Some(location),
            ..Response::error(301, "this is a folder, and its address ends in a slash")
        }
    }

    pub fn not_allowed(allow: &'static str) -> Response {
        Response {
            allow: Some(allow),
            ..Response::error(405, "this method is not allowed here")
        }
    }

    /// An answer that sends nothing and is no error.
    pub fn no_content() -> Response {
        Response::bytes(204, "", Vec::new())
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        301 => "Moved Permanently",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

/// The headers that every answer has, a stream's too.
const ALWAYS: &str =
    "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n";

/// Writes the answer, then closes the connection's meaning with `Connection: close`. A HEAD answer
/// has the headers of the body it would have had, and not the body. A 204 has no body, so it has
/// no type and no length either.
pub fn write_response(
    out: &mut impl Write,
    response: &Response,
    head_only: bool,
) -> io::Result<()> {
    let clean = |value: &str| value.replace(['\r', '\n'], "");
    let mut head = format!(
        "HTTP/1.1 {} {}\r\n",
        response.status,
        reason(response.status)
    );
    if response.status != 204 {
        head.push_str(&format!(
            "Content-Type: {}\r\nContent-Length: {}\r\n",
            response.content_type,
            response.body.len()
        ));
    }
    head.push_str(ALWAYS);
    if let Some(location) = &response.location {
        head.push_str(&format!("Location: {}\r\n", clean(location)));
    }
    if let Some(allow) = response.allow {
        head.push_str(&format!("Allow: {allow}\r\n"));
    }
    head.push_str("\r\n");
    out.write_all(head.as_bytes())?;
    if !head_only {
        out.write_all(&response.body)?;
    }
    out.flush()
}

/// Writes the head of a stream of events: no length, because the answer lasts until the
/// connection closes, which `Connection: close` has already said.
pub fn write_stream_head(out: &mut impl Write) -> io::Result<()> {
    out.write_all(
        format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n{ALWAYS}\r\n").as_bytes(),
    )?;
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;
    use std::time::Duration;

    fn head(text: &str) -> Result<Request, HeadError> {
        read_head(
            &mut Cursor::new(text.as_bytes().to_vec()),
            Instant::now() + Duration::from_secs(5),
        )
    }

    #[test]
    fn a_head_is_read_into_method_target_and_headers_by_name_in_any_case() {
        let request =
            head("GET /a/b?x=1 HTTP/1.1\r\nHost: 127.0.0.1:1\r\nX-Thing:  spaced \t\r\n\r\n")
                .unwrap();
        assert_eq!(
            (request.method.as_str(), request.target.as_str()),
            ("GET", "/a/b?x=1")
        );
        assert_eq!(request.header("HOST"), Some("127.0.0.1:1"));
        assert_eq!(request.header("x-thing"), Some("spaced"));
        assert_eq!(request.header("missing"), None);
        assert!(
            head("GET / HTTP/1.0\n\n").is_ok(),
            "a bare line feed ends a line"
        );
    }

    #[test]
    fn a_head_that_is_not_one_is_refused() {
        for bad in [
            "GET /\r\n\r\n",
            "GET / HTTP/2\r\n\r\n",
            "get / HTTP/1.1\r\n\r\n",
            "GET x HTTP/1.1\r\n\r\n",
            "GET http://example.com/ HTTP/1.1\r\n\r\n",
            "GET /  HTTP/1.1\r\n\r\n",
            "GET / HTTP/1.1\r\nNoColon\r\n\r\n",
            "GET / HTTP/1.1\r\nBad Name: x\r\n\r\n",
            "GET / HTTP/1.1\r\nA: x\r\n folded\r\n\r\n",
            "GET / HTTP/1.1\r\nA: x\0y\r\n\r\n",
            "GET /\0 HTTP/1.1\r\n\r\n",
            "GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n",
            "POST / HTTP/1.1\r\nContent-Length: 1\r\ncontent-length: 2\r\n\r\n",
            "GET / HTTP/1.1\r\nOrigin: a\r\nORIGIN: b\r\n\r\n",
        ] {
            assert!(matches!(head(bad), Err(HeadError::Bad(_))), "{bad:?}");
        }
    }

    #[test]
    fn a_head_that_stops_early_or_is_too_big_gets_no_answer_or_a_431() {
        assert_eq!(head("").unwrap_err(), HeadError::Closed);
        assert_eq!(
            head("GET / HTTP/1.1\r\nHost").unwrap_err(),
            HeadError::Closed
        );
        assert_eq!(
            head("GET / HTTP/1.1\r\nHost: x\r\n").unwrap_err(),
            HeadError::Closed
        );
        let long = format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(MAX_HEAD));
        assert_eq!(head(&long).unwrap_err(), HeadError::TooLarge);
        let many = format!(
            "GET / HTTP/1.1\r\n{}\r\n",
            "X-A: 1\r\n".repeat(MAX_HEADERS + 1)
        );
        assert_eq!(head(&many).unwrap_err(), HeadError::TooLarge);
        let slow = read_head(
            &mut Cursor::new(b"GET / HTTP/1.1\r\n\r\n".to_vec()),
            Instant::now() - Duration::from_secs(1),
        );
        assert_eq!(slow.unwrap_err(), HeadError::Closed);
    }

    #[test]
    fn an_answer_always_says_no_store_and_close_and_never_a_cors_header() {
        let mut out = Vec::new();
        let response = Response::redirect("/a/\r\nSet-Cookie: x=1".to_owned());
        write_response(&mut out, &response, false).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 301 Moved Permanently\r\n"));
        assert!(text.contains("\r\nCache-Control: no-store\r\n"));
        assert!(text.contains("\r\nConnection: close\r\n"));
        assert!(
            text.contains("\r\nLocation: /a/Set-Cookie: x=1\r\n"),
            "a line end cannot be injected: {text}"
        );
        assert!(!text.to_ascii_lowercase().contains("access-control"));
    }

    #[test]
    fn a_stream_head_has_the_headers_of_every_answer_and_no_length() {
        let mut out = Vec::new();
        write_stream_head(&mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n"));
        assert!(text.contains("\r\nCache-Control: no-store\r\n"));
        assert!(text.contains("\r\nConnection: close\r\n"));
        assert!(!text.contains("Content-Length"));
        assert!(text.ends_with("\r\n\r\n"));
    }

    #[test]
    fn a_head_answer_has_the_length_of_the_body_and_not_the_body() {
        let mut out = Vec::new();
        write_response(
            &mut out,
            &Response::bytes(200, "text/plain", b"hello".to_vec()),
            true,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("Content-Length: 5\r\n"));
        assert!(text.ends_with("\r\n\r\n"));
    }
}
