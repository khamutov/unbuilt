//! The server of `unbuilt serve`: the design folder as static files, one endpoint that writes the
//! comments of a board, one that keeps the element a reviewer has selected, and, unless it is told
//! not to, a stream that announces a change to the folder and a script in each HTML page that
//! listens to it.
//!
//! By default it listens on 127.0.0.1. A web page on any site can send a request to a loopback
//! address, so when bound to loopback every request has to prove it comes from the design's own
//! page: its `Host` names this server, and a write also carries an `Origin` that is this server, a
//! JSON content type when it has a body, and a header that no other site can send without a
//! preflight, which this server never answers. When bound to a non-loopback address, `Host` and
//! `Origin` checks are relaxed while content-type, custom header, and body checks remain enforced.

use crate::comments::{
    Comment, MAX_COMMENTS, MAX_MATCHES, MAX_REPLIES, MAX_TARGET, MAX_TARGET_TEXT, MAX_TEXT,
};
use crate::comments::{FIELDS_OF_OPS, op_from_body};
use crate::files;
use crate::http::{HeadError, Request, Response, read_head, write_response};
use crate::live::{self, Hub, STREAM_PATH, Subscription};
use crate::names::{BoardName, ProductName};
use crate::paths::Design;
use crate::refusal::Refusal;
use crate::selection::{self, Held, Selection};
use crate::stamp::Stamp;
use crate::store::{self, StoreError};
use crate::watch::Watcher;
use serde::Serialize;
use std::io::{self, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// The most a write may send, by its `Content-Length`.
pub const MAX_BODY: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 64;
const READ_TIMEOUT: Duration = Duration::from_secs(10);
const HEAD_DEADLINE: Duration = Duration::from_secs(15);
/// What is read and thrown away after an answer, so that a client which sent more than was read
/// still gets its answer and not a reset.
const DRAIN: u64 = 64 * 1024;
/// The icon that a browser asks for by itself when a page links none. A folder without one gets
/// 204 for it and not 404, so that no page of the design logs an error for a file it never named.
const FAVICON: &str = "/favicon.ico";

enum Access {
    Loopback { ip: IpAddr, port: u16 },
    Any,
}

impl Access {
    fn from_addr(addr: SocketAddr) -> Access {
        if addr.ip().is_loopback() {
            Access::Loopback {
                ip: addr.ip(),
                port: addr.port(),
            }
        } else {
            Access::Any
        }
    }

    fn check_host(&self, request: &Request) -> Result<(), Response> {
        match *self {
            Access::Any => Ok(()),
            Access::Loopback { ip, port } => {
                let allowed = request.header("host").is_some_and(|host| {
                    let host = host.to_ascii_lowercase();
                    host == host_port(ip, port) || host == format!("localhost:{port}")
                });
                if allowed {
                    Ok(())
                } else {
                    Err(Response::error(
                        403,
                        &format!("this server answers only to {ip} and localhost, on its own port"),
                    ))
                }
            }
        }
    }

    fn check_origin(&self, request: &Request, required: bool) -> Result<(), Response> {
        let allowed = match *self {
            Access::Any => true,
            Access::Loopback { ip, port } => match request.header("origin") {
                None => !required,
                Some(origin) => {
                    let origin = origin.to_ascii_lowercase();
                    origin == format!("http://{}", host_port(ip, port))
                        || origin == format!("http://localhost:{port}")
                }
            },
        };
        if allowed {
            Ok(())
        } else {
            Err(Response::error(
                403,
                "this endpoint answers only the design's own page",
            ))
        }
    }
}

fn host_port(ip: IpAddr, port: u16) -> String {
    match ip {
        IpAddr::V4(v4) => format!("{v4}:{port}"),
        IpAddr::V6(v6) => format!("[{v6}]:{port}"),
    }
}

fn wake_addr(addr: SocketAddr) -> SocketAddr {
    let ip = match addr.ip() {
        IpAddr::V4(v4) if v4.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(v6) if v6.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, addr.port())
}

struct State {
    design: Design,
    access: Access,
    /// Who listens for changes. A server with none has no stream and adds no script to a page.
    live: Option<Arc<Hub>>,
    /// The element the reviewer has selected, the latest only. It lives in this process: a
    /// restart of the server, and a server of another folder, start with none.
    selected: Mutex<Option<Selection>>,
}

impl State {
    fn selected(&self) -> MutexGuard<'_, Option<Selection>> {
        self.selected.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Server {
    listener: TcpListener,
    design: Design,
    addr: SocketAddr,
    reload: bool,
}

impl Server {
    /// Binds 127.0.0.1 at `port`, or at a free one for 0. The server shows a change to the folder
    /// in the pages that are open, until [`Server::reload`] turns that off.
    pub fn bind(design: Design, port: u16) -> io::Result<Server> {
        Server::bind_addr(design, IpAddr::V4(Ipv4Addr::LOCALHOST), port)
    }

    /// Binds `ip` at `port`, or at a free one for 0. The server shows a change to the folder in
    /// the pages that are open, until [`Server::reload`] turns that off.
    pub fn bind_addr(design: Design, ip: IpAddr, port: u16) -> io::Result<Server> {
        let listener = TcpListener::bind((ip, port))?;
        let addr = listener.local_addr()?;
        Ok(Server {
            listener,
            design,
            addr,
            reload: true,
        })
    }

    /// Whether to watch the folder, stream its changes and add the page script. With `false` the
    /// server sends each file as it is, and the stream's address is no file.
    pub fn reload(mut self, on: bool) -> Server {
        self.reload = on;
        self
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// The state that connections share, and the watcher that feeds the stream when there is one.
    fn start(&self) -> (Arc<State>, Option<Watcher>) {
        let live = self.reload.then(Hub::new);
        let watcher = live
            .clone()
            .map(|hub| Watcher::start(self.design.root(), move |paths| hub.publish(paths)));
        let state = Arc::new(State {
            design: self.design.clone(),
            access: Access::from_addr(self.addr),
            live,
            selected: Mutex::new(None),
        });
        (state, watcher)
    }

    /// The address to open: the first product folder that has an `index.html`.
    pub fn address(&self) -> String {
        let product = std::fs::read_dir(self.design.root())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.path().join("index.html").is_file())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| !name.starts_with('.'))
            .min();
        let host = host_port(self.addr.ip(), self.addr.port());
        match product {
            Some(product) => format!("http://{host}/{product}/"),
            None => format!("http://{host}/"),
        }
    }

    /// Serves until the process ends.
    pub fn serve(self) {
        let (state, _watcher) = self.start();
        accept_loop(&self.listener, &state, &AtomicBool::new(false));
    }

    /// Serves in a thread, until the returned handle is dropped.
    pub fn spawn(self) -> Running {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let wake = wake_addr(self.addr);
        let (state, watcher) = self.start();
        let live = state.live.clone();
        let thread = thread::spawn(move || accept_loop(&self.listener, &state, &flag));
        Running {
            wake,
            stop,
            thread: Some(thread),
            live,
            watcher,
        }
    }
}

pub struct Running {
    wake: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    live: Option<Arc<Hub>>,
    watcher: Option<Watcher>,
}

impl Running {
    pub fn port(&self) -> u16 {
        self.wake.port()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // A connection wakes the accept loop, which then sees the flag.
        TcpStream::connect(self.wake).ok();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
        // The streams end at once, and the watcher's thread is stopped and joined.
        if let Some(hub) = self.live.take() {
            hub.close();
        }
        self.watcher.take();
    }
}

fn accept_loop(listener: &TcpListener, state: &Arc<State>, stop: &AtomicBool) {
    let open = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(stream) = stream else {
            thread::sleep(Duration::from_millis(10));
            continue;
        };
        if open.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            open.fetch_sub(1, Ordering::SeqCst);
            continue;
        }
        let (state, open) = (state.clone(), open.clone());
        thread::spawn(move || {
            handle_connection(stream, &state);
            open.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// Reads one request, answers it, and closes. The body of a write is read only after every check
/// that does not need it has passed.
fn handle_connection(mut stream: TcpStream, state: &State) {
    stream.set_read_timeout(Some(READ_TIMEOUT)).ok();
    stream.set_write_timeout(Some(READ_TIMEOUT)).ok();
    let Ok(read_half) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(read_half);
    let (response, head_only) = match read_head(&mut reader, Instant::now() + HEAD_DEADLINE) {
        Err(HeadError::Closed) => return,
        Err(HeadError::Bad(why)) => (Response::error(400, why), false),
        Err(HeadError::TooLarge) => (Response::error(431, "the request head is too large"), false),
        Ok(request) => {
            let mut body = |length: usize, interim: bool| -> io::Result<Vec<u8>> {
                if interim {
                    stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
                }
                let mut bytes = Vec::with_capacity(length);
                reader
                    .by_ref()
                    .take(length as u64)
                    .read_to_end(&mut bytes)?;
                Ok(bytes)
            };
            match route(state, &request, &mut body) {
                Answer::Reply(response) => (response, request.method == "HEAD"),
                Answer::Stream(subscription) => {
                    live::stream(&mut stream, &subscription, live::HEARTBEAT);
                    stream.shutdown(Shutdown::Both).ok();
                    return;
                }
            }
        }
    };
    write_response(&mut stream, &response, head_only).ok();
    stream.shutdown(Shutdown::Write).ok();
    reader
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(1)))
        .ok();
    io::copy(&mut reader.by_ref().take(DRAIN), &mut io::sink()).ok();
}

/// Reads exactly this many bytes of the body. The flag asks for `100 Continue` first.
type ReadBody<'a> = dyn FnMut(usize, bool) -> io::Result<Vec<u8>> + 'a;

/// What a request is answered with: one reply and the end of the connection, or a stream that
/// holds the connection open.
enum Answer {
    Reply(Response),
    Stream(Subscription),
}

fn route(state: &State, request: &Request, body: &mut ReadBody) -> Answer {
    if let Err(refused) = state.access.check_host(request) {
        return Answer::Reply(refused);
    }
    let path = request.target.split('?').next().unwrap_or_default();
    if path == selection::PATH {
        return Answer::Reply(selected(state, request, body));
    }
    if let Some(rest) = path.strip_prefix("/__comments/") {
        return Answer::Reply(comments(state, request, rest, body));
    }
    if let Some(hub) = &state.live
        && path == STREAM_PATH
    {
        return changes(state, hub, request);
    }
    Answer::Reply(match request.method.as_str() {
        "GET" | "HEAD" => {
            // Read before the file, so that a change announced while the file is read is one the
            // page is told of again, and never one it misses.
            let since = state.live.as_ref().map(|hub| hub.last());
            let found = match files::respond(state.design.root(), path) {
                missing if missing.status == 404 && path == FAVICON => Response::no_content(),
                found => found,
            };
            match since {
                Some(since) => live::with_script(found, &since),
                None => found,
            }
        }
        _ => Response::not_allowed("GET, HEAD"),
    })
}

/// `GET /__changes`: the stream, when there is a place for it. A HEAD asks what the stream is and
/// gets the type and no events. A page of another site can ask for a stream and cannot read it,
/// but it would hold a place until its browser gave up, so a request that names another origin is
/// refused. A page of this server sends its own origin or none.
///
/// The last announcement the page knows of is the id of the last event of its stream, which a
/// browser sends as `Last-Event-ID` when it asks again, or else `since` in the address, which the
/// page's script puts there from the page.
fn changes(state: &State, hub: &Arc<Hub>, request: &Request) -> Answer {
    if let Err(refused) = state.access.check_origin(request, false) {
        return Answer::Reply(refused);
    }
    let since = request.header("last-event-id").or_else(|| {
        let (_, query) = request.target.split_once('?')?;
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix("since="))
    });
    Answer::Reply(match request.method.as_str() {
        "GET" => match hub.subscribe(since) {
            Some(subscription) => return Answer::Stream(subscription),
            None => Response::error(
                503,
                "this server has as many pages listening for changes as it allows",
            ),
        },
        "HEAD" => Response::bytes(200, "text/event-stream", Vec::new()),
        _ => Response::not_allowed("GET, HEAD"),
    })
}

fn comments(state: &State, request: &Request, rest: &str, body: &mut ReadBody) -> Response {
    if rest.is_empty() {
        return match request.method.as_str() {
            "GET" | "HEAD" => capability(),
            _ => Response::not_allowed("GET, HEAD"),
        };
    }
    if request.method != "POST" {
        return Response::not_allowed("POST");
    }
    write(state, request, rest, body)
}

/// What a client may learn without writing: that this server can save, and its limits.
fn capability() -> Response {
    let ops: Vec<&str> = FIELDS_OF_OPS.iter().map(|(name, _)| *name).collect();
    Response::json(
        200,
        &serde_json::json!({
            "save": true,
            "ops": ops,
            "limits": {
                "body_bytes": MAX_BODY,
                "text": MAX_TEXT,
                "target": MAX_TARGET,
                "target_text": MAX_TARGET_TEXT,
                "matches": MAX_MATCHES,
                "replies": MAX_REPLIES,
                "comments": MAX_COMMENTS,
            },
        }),
    )
}

#[derive(Serialize)]
struct Saved<'a> {
    comments: &'a [Comment],
}

/// What a write has to show before anything is read or changed, from the cheapest check to the
/// dearest. `proof` is the header that only the design's own page sends. A write with a body is
/// JSON and says its length, which is the answer, and one with no body has the length 0.
fn guard(state: &State, request: &Request, proof: &str, has_body: bool) -> Result<usize, Response> {
    state.access.check_origin(request, true)?;
    if has_body {
        let json = request.header("content-type").is_some_and(|value| {
            let kind = value.split(';').next().unwrap_or_default().trim();
            kind.eq_ignore_ascii_case("application/json")
        });
        if !json {
            return Err(Response::error(
                415,
                "the content type must be application/json",
            ));
        }
    }
    if request.header(proof) != Some("1") {
        return Err(Response::error(
            403,
            &format!("the header {proof}: 1 is missing"),
        ));
    }
    if !has_body {
        return Ok(0);
    }
    if request.header("transfer-encoding").is_some() {
        return Err(Response::error(
            411,
            "send a Content-Length and not a chunked body",
        ));
    }
    let Some(length) = request.header("content-length") else {
        return Err(Response::error(411, "a Content-Length is required"));
    };
    if length.is_empty() || !length.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Response::error(400, "the Content-Length is not a number"));
    }
    match length.parse::<usize>() {
        Ok(length) if length <= MAX_BODY => Ok(length),
        _ => Err(Response::error(
            413,
            &format!("the body is at most {MAX_BODY} bytes"),
        )),
    }
}

/// The body of a write, `length` bytes of it, once the checks that do not need it have passed.
fn read_body(request: &Request, length: usize, body: &mut ReadBody) -> Result<Vec<u8>, Response> {
    let interim = request
        .header("expect")
        .is_some_and(|v| v.eq_ignore_ascii_case("100-continue"));
    let Ok(bytes) = body(length, interim) else {
        return Err(Response::error(400, "the body could not be read"));
    };
    if bytes.len() != length {
        return Err(Response::error(
            400,
            "the body is shorter than its Content-Length",
        ));
    }
    Ok(bytes)
}

/// `POST /__comments/<product>/<board>`. The checks run from the cheapest, which needs nothing of
/// the body, to the dearest, and nothing is read or written until all of them have passed.
fn write(state: &State, request: &Request, rest: &str, body: &mut ReadBody) -> Response {
    let length = match guard(state, request, "X-Design-Comments", true) {
        Ok(length) => length,
        Err(refused) => return refused,
    };
    let place = rest
        .split_once('/')
        .ok_or_else(|| Refusal::not_found("there is no such board"))
        .and_then(|(product, board)| {
            state
                .design
                .place(&ProductName::parse(product)?, &BoardName::parse(board)?)
        });
    let Ok(place) = place else {
        return Response::error(404, "there is no such board");
    };
    let bytes = match read_body(request, length, body) {
        Ok(bytes) => bytes,
        Err(refused) => return refused,
    };
    let op = match op_from_body(&bytes) {
        Ok(op) => op,
        Err(refusal) => return Response::error(400, refusal.message()),
    };
    match store::update(&place, op, Stamp::now()) {
        Ok(changed) => Response::json(
            200,
            &Saved {
                comments: &changed.after.comments,
            },
        ),
        Err(StoreError::Refused(Refusal::NotFound(message))) => Response::error(404, &message),
        Err(StoreError::Refused(Refusal::Invalid(message))) => Response::error(400, &message),
        Err(StoreError::Broken(_)) => Response::error(
            409,
            "the comment file on disk is broken, so nothing was changed; \
             `unbuilt comments check` lists the problems",
        ),
        Err(StoreError::Io(_)) => {
            Response::error(500, "the comment file could not be read or written")
        }
    }
}

/// `/__selection`: what the reviewer has selected, which the board tells and an agent asks for.
/// `GET` reads it, `PUT` replaces it, and `DELETE` clears it, which is no error when nothing was
/// selected. A clear names a board, and takes away only the selection that board made. Every answer says which release this is and which folder it serves, so that an
/// agent can tell this server from another that answers on the port, and a server of the folder
/// of another project from its own.
fn selected(state: &State, request: &Request, body: &mut ReadBody) -> Response {
    match request.method.as_str() {
        "GET" | "HEAD" => {
            if let Err(refused) = state.access.check_origin(request, false) {
                return refused;
            }
        }
        "PUT" => {
            let length = match guard(state, request, selection::PROOF, true) {
                Ok(length) => length,
                Err(refused) => return refused,
            };
            let bytes = match read_body(request, length, body) {
                Ok(bytes) => bytes,
                Err(refused) => return refused,
            };
            let chosen = match Selection::from_json(&bytes) {
                Ok(chosen) => chosen,
                Err(refusal) => return Response::error(400, refusal.message()),
            };
            if state.design.place(&chosen.product, &chosen.board).is_err() {
                return Response::error(404, "there is no such board");
            }
            *state.selected() = Some(chosen);
        }
        "DELETE" => {
            if let Err(refused) = guard(state, request, selection::PROOF, false) {
                return refused;
            }
            let query = request
                .target
                .split_once('?')
                .map_or("", |(_, query)| query);
            let (product, board) = match selection::clearer(query) {
                Ok(named) => named,
                Err(refusal) => return Response::error(400, refusal.message()),
            };
            let mut held = state.selected();
            if held.as_ref().is_some_and(|s| s.is_of(&product, &board)) {
                *held = None;
            }
        }
        _ => return Response::not_allowed("GET, HEAD, PUT, DELETE"),
    }
    let held = state.selected();
    Response::json(
        200,
        &Held {
            unbuilt: env!("CARGO_PKG_VERSION"),
            folder: &state.design.root().to_string_lossy(),
            selection: held.as_ref(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::{Access, host_port, wake_addr};
    use crate::http::{Request, read_head};
    use std::io::Cursor;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
    use std::time::{Duration, Instant};

    fn req(headers: &[(&str, &str)]) -> Request {
        let mut raw = String::from("GET / HTTP/1.1\r\n");
        for (name, value) in headers {
            raw.push_str(&format!("{name}: {value}\r\n"));
        }
        raw.push_str("\r\n");
        match read_head(
            &mut Cursor::new(raw.into_bytes()),
            Instant::now() + Duration::from_secs(5),
        ) {
            Ok(request) => request,
            Err(_) => panic!("valid HTTP request head"),
        }
    }

    #[test]
    fn access_loopback_brackets_ipv6_and_matches_localhost() {
        let access = Access::from_addr(SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 8765));
        assert!(access.check_host(&req(&[("host", "[::1]:8765")])).is_ok());
        assert!(
            access
                .check_host(&req(&[("host", "LocalHost:8765")]))
                .is_ok()
        );
        assert!(access.check_host(&req(&[("host", "::1:8765")])).is_err());
        assert!(
            access
                .check_host(&req(&[("host", "127.0.0.1:8765")]))
                .is_err()
        );

        assert!(
            access
                .check_origin(&req(&[("origin", "http://[::1]:8765")]), true)
                .is_ok()
        );
        assert!(
            access
                .check_origin(&req(&[("origin", "http://LOCALHOST:8765")]), true)
                .is_ok()
        );
        assert!(access.check_origin(&req(&[]), true).is_err());
        assert!(access.check_origin(&req(&[]), false).is_ok());
        assert!(
            access
                .check_origin(&req(&[("origin", "http://192.168.1.106:8765")]), false)
                .is_err()
        );
    }

    #[test]
    fn access_any_allows_non_loopback_and_host_port_formats_both_families() {
        let v4_any = Access::from_addr(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 8765));
        let v6_any = Access::from_addr(SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), 8765));
        let lan = Access::from_addr(SocketAddr::new(
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 106)),
            8765,
        ));
        for access in [v4_any, v6_any, lan] {
            assert!(
                access
                    .check_host(&req(&[("host", "192.168.1.106:8765")]))
                    .is_ok()
            );
            assert!(access.check_host(&req(&[])).is_ok());
            assert!(
                access
                    .check_origin(&req(&[("origin", "http://other.example")]), true)
                    .is_ok()
            );
            assert!(access.check_origin(&req(&[]), true).is_ok());
        }
        assert_eq!(
            host_port(IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)), 8765),
            "0.0.0.0:8765"
        );
        assert_eq!(
            host_port(IpAddr::V6(Ipv6Addr::LOCALHOST), 8765),
            "[::1]:8765"
        );
        assert_eq!(
            wake_addr(SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 9000)),
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 9000)
        );
        assert_eq!(
            wake_addr(SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), 9000)),
            SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 9000)
        );
        assert_eq!(
            wake_addr(SocketAddr::new(
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 106)),
                9000
            )),
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 106)), 9000)
        );
    }
}
