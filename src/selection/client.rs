//! One `GET` to the server of `unbuilt serve`, from a program, with `std::net` and nothing else. The
//! server answers one request to a connection and closes it, so there is no connection to keep and
//! no body that needs more than its `Content-Length`.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

const CONNECT: Duration = Duration::from_secs(2);
const READ: Duration = Duration::from_secs(5);
/// The most of an answer that is read. What the server sends is far smaller.
const MAX_ANSWER: u64 = 64 * 1024;
const MAX_LINE: u64 = 8 * 1024;

pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
}

#[derive(Debug)]
pub enum Failure {
    /// Nothing took the connection, or it took too long.
    Nobody(io::Error),
    /// Something took it and did not answer as HTTP does.
    NotHttp,
}

pub fn get(port: u16, path: &str) -> Result<Reply, Failure> {
    let mut stream =
        TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), CONNECT)
            .map_err(Failure::Nobody)?;
    for set in [
        stream.set_read_timeout(Some(READ)),
        stream.set_write_timeout(Some(READ)),
    ] {
        set.map_err(Failure::Nobody)?;
    }
    // The request goes out in one write. Written in pieces, a server that answers the first piece
    // and closes would break the rest, and that server did take the connection, so a write that
    // fails is an answer that is not HTTP and not a missing server.
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: application/json\r\n\
         Connection: close\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|_| Failure::NotHttp)?;
    let mut reader = BufReader::new(stream);
    answer(&mut reader).ok_or(Failure::NotHttp)
}

/// The status and the body of an answer, or `None` for bytes that are no answer.
fn answer(reader: &mut impl BufRead) -> Option<Reply> {
    let status = line(reader)?;
    let mut parts = status.split(' ');
    let (version, code) = (parts.next()?, parts.next()?);
    if !version.starts_with("HTTP/1.") {
        return None;
    }
    let status: u16 = code.parse().ok()?;
    let mut length = None;
    loop {
        let header = line(reader)?;
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        if name.eq_ignore_ascii_case("content-length") {
            length = Some(value.trim().parse::<u64>().ok()?);
        }
    }
    let mut body = Vec::new();
    let wanted = length.unwrap_or(MAX_ANSWER).min(MAX_ANSWER);
    reader.by_ref().take(wanted).read_to_end(&mut body).ok()?;
    if length.is_some_and(|length| length > MAX_ANSWER || body.len() as u64 != length) {
        return None;
    }
    Some(Reply { status, body })
}

/// One line without its line end, or `None` at the end of the data, at a line that is too long, or
/// at one that is not text.
fn line(reader: &mut impl BufRead) -> Option<String> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(MAX_LINE)
        .read_until(b'\n', &mut bytes)
        .ok()?;
    if bytes.pop() != Some(b'\n') {
        return None;
    }
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn read(text: &str) -> Option<Reply> {
        answer(&mut Cursor::new(text.as_bytes().to_vec()))
    }

    #[test]
    fn an_answer_is_its_status_and_as_much_body_as_its_length_says() {
        let reply =
            read("HTTP/1.1 200 OK\r\nContent-Type: x\r\ncontent-length: 5\r\n\r\nhello world")
                .unwrap();
        assert_eq!(
            (reply.status, reply.body.as_slice()),
            (200, b"hello".as_slice())
        );
        let reply = read("HTTP/1.0 404 Not Found\r\n\r\ngone").unwrap();
        assert_eq!(
            (reply.status, reply.body.as_slice()),
            (404, b"gone".as_slice())
        );
    }

    #[test]
    fn bytes_that_are_no_answer_are_none() {
        for text in [
            "",
            "SSH-2.0-OpenSSH_9.0\r\n",
            "HTTP/1.1 abc OK\r\n\r\n",
            "HTTP/2 200\r\n\r\n",
            "HTTP/1.1 200 OK\r\nno colon\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nshort",
            "HTTP/1.1 200 OK\r\nContent-Length: nine\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 99999999\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Type: x",
        ] {
            assert!(read(text).is_none(), "{text:?}");
        }
    }
}
