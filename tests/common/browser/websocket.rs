//! A WebSocket client, as RFC 6455 has it, with as much of the protocol as the DevTools endpoint of
//! Chrome uses: the opening handshake, text messages sent in masked frames, the three forms of a
//! payload length, a message that comes in fragments, and the ping and close control frames.
//!
//! A thread reads the connection, so that a reply to a ping or a close goes out whenever the
//! server sends one, and the owner waits for the next message with a timeout and never on a
//! socket half way through a frame.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// The string that RFC 6455 section 4.1 joins to the key to make the server's accept.
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const CONTINUATION: u8 = 0x0;
const TEXT: u8 = 0x1;
const BINARY: u8 = 0x2;
const CLOSE: u8 = 0x8;
const PING: u8 = 0x9;
const PONG: u8 = 0xA;
/// A message larger than this is refused, as no answer of the protocol comes near it.
const MAX_MESSAGE: u64 = 256 * 1024 * 1024;
/// How long a close waits for the server's own close before it cuts the connection.
const CLOSING: Duration = Duration::from_secs(2);

pub struct WebSocket {
    writer: Arc<Mutex<Writer>>,
    incoming: Receiver<io::Result<String>>,
    reader: Option<JoinHandle<()>>,
}

/// The half of the connection that sends. The reader thread sends through it too, to answer a ping
/// or a close.
struct Writer {
    stream: TcpStream,
    keys: RandomState,
    count: u64,
    /// A close frame went out, and no other frame may follow it.
    closed: bool,
}

struct Frame {
    fin: bool,
    opcode: u8,
    payload: Vec<u8>,
}

impl WebSocket {
    /// Opens `url`, a `ws://` address with a numeric host such as `ws://127.0.0.1:9222/path`.
    pub fn connect(url: &str, timeout: Duration) -> io::Result<WebSocket> {
        let rest = url
            .strip_prefix("ws://")
            .ok_or_else(|| invalid(format!("not a ws:// address: {url}")))?;
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let path = if path.is_empty() { "/" } else { path };
        let address: SocketAddr = host
            .parse()
            .map_err(|_| invalid(format!("not an address of an IP and a port: {host}")))?;
        let stream = TcpStream::connect_timeout(&address, timeout)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;

        let keys = RandomState::new();
        let mut nonce = [0u8; 16];
        nonce[..8].copy_from_slice(&random(&keys, 0).to_le_bytes());
        nonce[8..].copy_from_slice(&random(&keys, 1).to_le_bytes());
        let key = base64(&nonce);
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        (&stream).write_all(request.as_bytes())?;

        // The reader keeps whatever it buffered after the head, which may be the first frame.
        let mut reader = BufReader::new(stream.try_clone()?);
        let head = read_head(&mut reader)?;
        check_handshake(&head, &key)?;
        stream.set_read_timeout(None)?;

        let writer = Arc::new(Mutex::new(Writer {
            stream,
            keys,
            count: 2,
            closed: false,
        }));
        let (send, incoming) = mpsc::channel();
        let answer = writer.clone();
        let reader = thread::Builder::new()
            .name("websocket".into())
            .spawn(move || {
                loop {
                    match read_message(&mut reader, &answer) {
                        Ok(Some(text)) => {
                            if send.send(Ok(text)).is_err() {
                                break;
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            let _ = send.send(Err(e));
                            break;
                        }
                    }
                }
            })?;
        Ok(WebSocket {
            writer,
            incoming,
            reader: Some(reader),
        })
    }

    pub fn send(&self, text: &str) -> io::Result<()> {
        lock(&self.writer).frame(TEXT, text.as_bytes())
    }

    /// The next message, or `None` when none came within `timeout`. A connection that the server
    /// closed is an error of the kind `ConnectionAborted`.
    pub fn receive(&self, timeout: Duration) -> io::Result<Option<String>> {
        match self.incoming.recv_timeout(timeout) {
            Ok(message) => message.map(Some),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "the WebSocket connection is closed",
            )),
        }
    }
}

impl Drop for WebSocket {
    /// Sends a close and waits a moment for the server's, as the closing handshake asks, and then
    /// cuts the connection, which also ends the reader thread.
    fn drop(&mut self) {
        let sent = lock(&self.writer)
            .frame(CLOSE, &1000u16.to_be_bytes())
            .is_ok();
        if sent {
            let until = Instant::now() + CLOSING;
            loop {
                let left = until.saturating_duration_since(Instant::now());
                match self.incoming.recv_timeout(left) {
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
        }
        let _ = lock(&self.writer).stream.shutdown(Shutdown::Both);
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

impl Writer {
    /// One frame with FIN set, masked with a fresh key, as section 5.3 asks of a client.
    fn frame(&mut self, opcode: u8, payload: &[u8]) -> io::Result<()> {
        if self.closed {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "a close frame was sent, and nothing may follow it",
            ));
        }
        let mut out = Vec::with_capacity(payload.len() + 14);
        out.push(0x80 | opcode);
        let len = payload.len();
        if len < 126 {
            out.push(0x80 | len as u8);
        } else if let Ok(short) = u16::try_from(len) {
            out.push(0x80 | 126);
            out.extend_from_slice(&short.to_be_bytes());
        } else {
            out.push(0x80 | 127);
            out.extend_from_slice(&(len as u64).to_be_bytes());
        }
        // The mask keeps a proxy between the two ends from reading the frames as requests of its
        // own. Over a loopback connection to Chrome that cannot happen, so a key that a hasher
        // seeded at random gives is unpredictable enough.
        self.count += 1;
        let key = (random(&self.keys, self.count) as u32).to_be_bytes();
        out.extend_from_slice(&key);
        out.extend(payload.iter().enumerate().map(|(i, b)| b ^ key[i % 4]));
        self.stream.write_all(&out)?;
        if opcode == CLOSE {
            self.closed = true;
        }
        Ok(())
    }
}

/// One whole text message. Pings are answered and pongs dropped on the way. `None` is the end of
/// the connection: the server closed it, and the close was answered.
fn read_message(reader: &mut impl Read, writer: &Mutex<Writer>) -> io::Result<Option<String>> {
    let mut message: Option<(u8, Vec<u8>)> = None;
    loop {
        let frame = match read_frame(reader)? {
            Some(frame) => frame,
            None => return Ok(None),
        };
        match frame.opcode {
            PING | PONG | CLOSE if !frame.fin || frame.payload.len() > 125 => {
                return Err(invalid(
                    "a control frame came in fragments or longer than 125 bytes",
                ));
            }
            PING => lock(writer).frame(PONG, &frame.payload)?,
            PONG => {}
            CLOSE => {
                let mut writer = lock(writer);
                if !writer.closed {
                    // The close is answered with the status code it came with, as section 5.5.1
                    // asks.
                    let code = frame.payload.get(..2).unwrap_or_default().to_vec();
                    let _ = writer.frame(CLOSE, &code);
                }
                return Ok(None);
            }
            TEXT | BINARY if message.is_some() => {
                return Err(invalid("a new message began before the last one ended"));
            }
            TEXT | BINARY if frame.fin => return text(frame.opcode, frame.payload).map(Some),
            TEXT | BINARY => message = Some((frame.opcode, frame.payload)),
            CONTINUATION => {
                let Some((opcode, mut payload)) = message.take() else {
                    return Err(invalid("a continuation frame with no message to continue"));
                };
                payload.extend_from_slice(&frame.payload);
                if payload.len() as u64 > MAX_MESSAGE {
                    return Err(invalid("a message larger than the limit"));
                }
                if frame.fin {
                    return text(opcode, payload).map(Some);
                }
                message = Some((opcode, payload));
            }
            other => return Err(invalid(format!("a frame of the unknown opcode {other:#x}"))),
        }
    }
}

fn text(opcode: u8, payload: Vec<u8>) -> io::Result<String> {
    if opcode == BINARY {
        return Err(invalid(
            "a binary message, which the DevTools protocol never sends",
        ));
    }
    String::from_utf8(payload).map_err(|_| invalid("a text message that is not UTF-8"))
}

/// One frame as section 5.2 lays it out, or `None` when the connection ended between two frames.
fn read_frame(reader: &mut impl Read) -> io::Result<Option<Frame>> {
    let mut head = [0u8; 2];
    match reader.read_exact(&mut head) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    if head[0] & 0x70 != 0 {
        return Err(invalid(
            "a frame with a reserved bit set and no extension that defines it",
        ));
    }
    if head[1] & 0x80 != 0 {
        return Err(invalid("a masked frame from the server"));
    }
    let len = match head[1] & 0x7F {
        126 => {
            let mut b = [0u8; 2];
            reader.read_exact(&mut b)?;
            u64::from(u16::from_be_bytes(b))
        }
        127 => {
            let mut b = [0u8; 8];
            reader.read_exact(&mut b)?;
            u64::from_be_bytes(b)
        }
        short => u64::from(short),
    };
    if len > MAX_MESSAGE {
        return Err(invalid("a frame larger than the limit"));
    }
    let mut payload = vec![0u8; len as usize];
    reader.read_exact(&mut payload)?;
    Ok(Some(Frame {
        fin: head[0] & 0x80 != 0,
        opcode: head[0] & 0x0F,
        payload,
    }))
}

/// The status line and the header lines of the server's answer, up to the empty line.
fn read_head(reader: &mut impl BufRead) -> io::Result<Vec<String>> {
    let mut lines = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Err(invalid(
                "the server closed the connection during the handshake",
            ));
        }
        let line = line.trim_end_matches(['\r', '\n']).to_owned();
        if line.is_empty() {
            return Ok(lines);
        }
        if lines.len() > 100 {
            return Err(invalid(
                "an answer to the handshake with too many header lines",
            ));
        }
        lines.push(line);
    }
}

/// The checks of section 4.1 on the server's answer: status 101, an `Upgrade` of `websocket`, a
/// `Connection` with the `Upgrade` token, and the accept that proves the server read this key.
fn check_handshake(head: &[String], key: &str) -> io::Result<()> {
    let status = head.first().map(String::as_str).unwrap_or_default();
    if status.split(' ').nth(1) != Some("101") {
        return Err(invalid(format!(
            "the server refused the WebSocket: {status}"
        )));
    }
    let header = |name: &str| {
        head[1..].iter().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
        })
    };
    if !header("upgrade").is_some_and(|v| v.eq_ignore_ascii_case("websocket")) {
        return Err(invalid(
            "the answer to the handshake has no Upgrade: websocket",
        ));
    }
    let upgrades = header("connection").is_some_and(|v| {
        v.split(',')
            .any(|token| token.trim().eq_ignore_ascii_case("upgrade"))
    });
    if !upgrades {
        return Err(invalid(
            "the answer to the handshake has no Connection: Upgrade",
        ));
    }
    if header("sec-websocket-accept") != Some(accept(key).as_str()) {
        return Err(invalid(
            "the answer to the handshake has the wrong Sec-WebSocket-Accept",
        ));
    }
    Ok(())
}

/// What a server answers to `key`: the base64 of the SHA-1 of the key and the GUID.
pub fn accept(key: &str) -> String {
    base64(&sha1(format!("{key}{GUID}").as_bytes()))
}

fn random(keys: &RandomState, n: u64) -> u64 {
    let mut hasher = keys.build_hasher();
    hasher.write_u64(n);
    hasher.finish()
}

fn lock(writer: &Mutex<Writer>) -> std::sync::MutexGuard<'_, Writer> {
    writer.lock().unwrap_or_else(PoisonError::into_inner)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// Base64 with the standard alphabet and padding, RFC 4648 section 4.
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * i) & 0x3F) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// SHA-1, FIPS 180-4, which the handshake needs and nothing else here does.
fn sha1(message: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut data = message.to_vec();
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&((message.len() as u64) * 8).to_be_bytes());
    for block in data.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// The known answers that the handshake rests on: SHA-1 of "abc" (FIPS 180-4, appendix A), the
/// base64 vectors of RFC 4648 section 10, and the example accept of RFC 6455 section 1.3. A wrong
/// accept would only show as a refused connection, so it is checked here once.
pub fn handshake_cases() -> Vec<(String, String, String)> {
    let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let mut cases = vec![(
        "sha1(abc)".to_owned(),
        hex(&sha1(b"abc")),
        "a9993e364706816aba3e25717850c26c9cd0d89d".to_owned(),
    )];
    for (input, want) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ] {
        cases.push((
            format!("base64({input})"),
            base64(input.as_bytes()),
            want.to_owned(),
        ));
    }
    cases.push((
        "accept of the RFC 6455 example".to_owned(),
        accept("dGhlIHNhbXBsZSBub25jZQ=="),
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=".to_owned(),
    ));
    cases
}
