//! The live part of `unbuilt serve`: a page that is open shows a change to the folder. The watcher
//! in `watch.rs` finds the changed paths, and the [`Hub`] here hands each announcement to the
//! streams that are open. A stream is one connection that answers `GET /__changes` with
//! Server-Sent Events and stays open until the page goes away or the server stops. The page script
//! in `assets/reload.js` is added to every HTML page as it is sent, by [`with_script`], and the
//! file on disk never holds it.

use crate::http::Response;
use std::io::{self, Write};
use std::net::TcpStream;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The address of the stream of changes. It is outside every product's folder, as the comment
/// endpoint is.
pub const STREAM_PATH: &str = "/__changes";
/// The most streams open at once. A browser holds one stream for all its pages of this server,
/// as `reload.js` explains, so this is a count of browsers and tools. Streams are connections, so
/// they count in the server's limit on connections too, and this leaves most of that limit to the
/// requests for files.
pub const MAX_STREAMS: usize = 16;
/// How often a stream looks up from waiting for an announcement to ask whether its client is still
/// there. It is the time a closed page keeps its place among the streams.
const TICK: Duration = Duration::from_millis(200);
/// How long a stream may be silent before it sends a comment line, which a client ignores and a
/// network that has lost the client does not carry.
pub const HEARTBEAT: Duration = Duration::from_secs(15);
/// What a client waits before it asks again after the server closed a stream, in milliseconds.
const RETRY: u32 = 1000;
/// The script that goes into every HTML page.
const SCRIPT: &str = include_str!("../assets/reload.js");

/// Who is listening. A stream asks for a [`Subscription`], and the watcher publishes to all of them.
pub struct Hub {
    inner: Mutex<Inner>,
}

struct Inner {
    open: bool,
    next: u64,
    streams: Vec<(u64, Sender<Arc<str>>)>,
}

impl Hub {
    pub fn new() -> Arc<Hub> {
        Arc::new(Hub {
            inner: Mutex::new(Inner {
                open: true,
                next: 0,
                streams: Vec::new(),
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A place among the streams, or none when `MAX_STREAMS` are open or the hub is closed.
    pub fn subscribe(self: &Arc<Hub>) -> Option<Subscription> {
        let mut inner = self.lock();
        if !inner.open || inner.streams.len() >= MAX_STREAMS {
            return None;
        }
        let id = inner.next;
        inner.next += 1;
        let (sender, events) = mpsc::channel();
        inner.streams.push((id, sender));
        Some(Subscription {
            id,
            hub: self.clone(),
            events,
        })
    }

    /// Tells every stream that these paths changed. The paths are from the design folder, with `/`
    /// between the names.
    pub fn publish(&self, paths: &[String]) {
        let data = serde_json::json!({ "paths": paths });
        let frame: Arc<str> = format!("data: {data}\n\n").into();
        for (_, sender) in &self.lock().streams {
            sender.send(frame.clone()).ok();
        }
    }

    /// Ends every stream, and refuses new ones. A stream that is waiting finds out at once.
    pub fn close(&self) {
        let mut inner = self.lock();
        inner.open = false;
        inner.streams.clear();
    }

    /// How many streams are open.
    pub fn streams(&self) -> usize {
        self.lock().streams.len()
    }
}

/// One stream's place. Dropping it frees the place.
pub struct Subscription {
    id: u64,
    hub: Arc<Hub>,
    events: Receiver<Arc<str>>,
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.hub.lock().streams.retain(|(id, _)| *id != self.id);
    }
}

/// Writes the head of a stream and then each announcement as it comes, until the client goes away,
/// a write fails, or the hub closes. A client that has closed its end is found within `TICK`, so a
/// page that reloads at every change does not fill the streams with the ones it left behind.
pub fn stream(out: &mut TcpStream, subscription: &Subscription, beat: Duration) {
    run(out, subscription, beat).ok();
}

fn run(out: &mut TcpStream, subscription: &Subscription, beat: Duration) -> io::Result<()> {
    crate::http::write_stream_head(out)?;
    out.write_all(format!("retry: {RETRY}\n\n: connected\n\n").as_bytes())?;
    let mut sent = Instant::now();
    loop {
        match subscription.events.recv_timeout(TICK) {
            Ok(frame) => {
                out.write_all(frame.as_bytes())?;
                sent = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) => {
                if client_has_gone(out) {
                    return Ok(());
                }
                if sent.elapsed() >= beat {
                    out.write_all(b": keep-alive\n\n")?;
                    sent = Instant::now();
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

/// Whether the client closed its end, or sent anything after its request, which a client of a
/// stream never does.
fn client_has_gone(stream: &TcpStream) -> bool {
    if stream
        .set_read_timeout(Some(Duration::from_millis(1)))
        .is_err()
    {
        return true;
    }
    match stream.peek(&mut [0u8; 1]) {
        Ok(_) => true,
        Err(error) => !matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
        ),
    }
}

/// The answer with the page script in it when it is an HTML page that was found, and the answer as
/// it is otherwise.
pub fn with_script(response: Response) -> Response {
    if response.status == 200 && response.content_type.starts_with("text/html") {
        Response {
            body: inject(&response.body),
            ..response
        }
    } else {
        response
    }
}

/// The page with the script before its last `</body`, which is where a page that has one ends its
/// content, and at the end of a page that has none, where a browser takes it into the body too.
/// Either way the script comes after all the markup, so it can read the page it is in, and a page
/// is changed by one element and nothing else. The match ignores case and looks at bytes, so a page
/// in any text encoding that keeps ASCII is handled.
pub fn inject(page: &[u8]) -> Vec<u8> {
    const END: &[u8] = b"</body";
    let at = page
        .windows(END.len())
        .rposition(|window| window.eq_ignore_ascii_case(END))
        .unwrap_or(page.len());
    let mut out = Vec::with_capacity(page.len() + SCRIPT.len() + 24);
    out.extend_from_slice(&page[..at]);
    out.extend_from_slice(b"<script>");
    out.extend_from_slice(SCRIPT.as_bytes());
    out.extend_from_slice(b"</script>\n");
    out.extend_from_slice(&page[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn the_script_is_one_element_that_the_page_cannot_end_early() {
        assert!(!SCRIPT.to_ascii_lowercase().contains("</script"));
        assert!(!SCRIPT.contains("<!--"));
        assert!(SCRIPT.contains("unbuilt:change"));
        assert!(SCRIPT.contains(STREAM_PATH));
    }

    fn text(bytes: &[u8]) -> String {
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[test]
    fn the_script_goes_before_the_end_of_the_body() {
        let page = "<html><body><p>hi</p></body></html>";
        let out = text(&inject(page.as_bytes()));
        let at = out.find("<script>").unwrap();
        assert_eq!(&out[..at], "<html><body><p>hi</p>");
        assert!(out.ends_with("</script>\n</body></html>"));
        assert_eq!(out.matches("<script>").count(), 1);
    }

    #[test]
    fn the_last_end_of_body_is_the_one_and_case_does_not_matter() {
        let page = "<p>a </body> b</p></BODY>\n</html>";
        let out = text(&inject(page.as_bytes()));
        let at = out.find("<script>").unwrap();
        assert_eq!(&out[..at], "<p>a </body> b</p>");
        assert!(out.ends_with("</script>\n</BODY>\n</html>"));
    }

    #[test]
    fn a_page_without_a_body_end_gets_the_script_at_its_end() {
        for page in ["<p>fragment</p>", "", "<html><body><p>open", "</bod"] {
            let out = text(&inject(page.as_bytes()));
            assert!(out.starts_with(page), "{page:?}");
            assert!(out.ends_with("</script>\n"), "{page:?}");
            assert_eq!(out.len(), page.len() + SCRIPT.len() + 8 + 10, "{page:?}");
        }
    }

    #[test]
    fn bytes_that_are_not_text_pass_through_untouched() {
        let mut page = b"<body>\xff\xfe\x00</body>".to_vec();
        page.extend_from_slice(b"\xc3\x28");
        let out = inject(&page);
        assert!(out.starts_with(b"<body>\xff\xfe\x00<script>"));
        assert!(out.ends_with(b"</script>\n</body>\xc3\x28"));
    }

    fn response(status: u16, kind: &'static str, body: &str) -> Response {
        Response::bytes(status, kind, body.as_bytes().to_vec())
    }

    #[test]
    fn only_an_html_page_that_was_found_gets_the_script() {
        let html = with_script(response(200, "text/html; charset=utf-8", "<body></body>"));
        assert_ne!(html.body, b"<body></body>");
        assert_eq!(html.status, 200);
        assert_eq!(html.content_type, "text/html; charset=utf-8");
        for untouched in [
            response(200, "text/css; charset=utf-8", "</body>"),
            response(200, "text/javascript; charset=utf-8", "</body>"),
            response(200, "application/json", "</body>"),
            response(200, "image/svg+xml", "</body>"),
            response(404, "application/json", "</body>"),
            response(301, "text/html; charset=utf-8", "</body>"),
            Response::no_content(),
        ] {
            let before = untouched.body.clone();
            assert_eq!(with_script(untouched).body, before);
        }
    }

    #[test]
    fn a_stream_is_refused_past_the_limit_and_a_closed_one_frees_its_place() {
        let hub = Hub::new();
        let mut held: Vec<Subscription> =
            (0..MAX_STREAMS).map(|_| hub.subscribe().unwrap()).collect();
        assert_eq!(hub.streams(), MAX_STREAMS);
        assert!(hub.subscribe().is_none());
        drop(held.pop());
        assert_eq!(hub.streams(), MAX_STREAMS - 1);
        assert!(hub.subscribe().is_some(), "the place that was freed");
    }

    #[test]
    fn what_is_published_reaches_every_stream_as_one_json_event() {
        let hub = Hub::new();
        let (a, b) = (hub.subscribe().unwrap(), hub.subscribe().unwrap());
        hub.publish(&["p/a b.css".to_owned(), "p/\"q\"\n.html".to_owned()]);
        for sub in [&a, &b] {
            let frame = sub.events.recv_timeout(Duration::from_secs(1)).unwrap();
            assert!(frame.starts_with("data: {\"paths\":[") && frame.ends_with("]}\n\n"));
            assert_eq!(
                frame.matches('\n').count(),
                2,
                "one line of data: {frame:?}"
            );
            let json: serde_json::Value =
                serde_json::from_str(frame.trim_end().strip_prefix("data: ").unwrap()).unwrap();
            assert_eq!(json["paths"][1], "p/\"q\"\n.html");
        }
    }

    #[test]
    fn a_closed_hub_ends_the_streams_and_takes_no_more() {
        let hub = Hub::new();
        let sub = hub.subscribe().unwrap();
        hub.close();
        assert!(matches!(
            sub.events.recv_timeout(Duration::from_secs(1)),
            Err(RecvTimeoutError::Disconnected)
        ));
        assert!(hub.subscribe().is_none());
        assert_eq!(hub.streams(), 0);
        drop(sub);
        hub.publish(&["a".to_owned()]);
    }

    fn pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server, _) = listener.accept().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        (server, client)
    }

    fn read_until(client: &mut TcpStream, wanted: &str) -> String {
        let mut got = Vec::new();
        let mut chunk = [0u8; 512];
        while !String::from_utf8_lossy(&got).contains(wanted) {
            let n = client.read(&mut chunk).unwrap();
            assert_ne!(n, 0, "closed before {wanted:?}: {:?}", text(&got));
            got.extend_from_slice(&chunk[..n]);
        }
        text(&got)
    }

    #[test]
    fn a_quiet_stream_sends_a_comment_line_and_a_change_follows_it() {
        let hub = Hub::new();
        let sub = hub.subscribe().unwrap();
        let (mut server, mut client) = pair();
        let thread = thread::spawn(move || stream(&mut server, &sub, Duration::from_millis(100)));
        let head = read_until(&mut client, ": keep-alive\n\n");
        assert!(head.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(head.contains("\r\nContent-Type: text/event-stream\r\n"));
        assert!(!head.contains("Content-Length"));
        assert!(head.contains("retry: 1000\n\n"));
        hub.publish(&["a.css".to_owned()]);
        read_until(&mut client, "data: {\"paths\":[\"a.css\"]}\n\n");
        hub.close();
        thread.join().unwrap();
    }

    #[test]
    fn a_stream_whose_client_has_gone_ends_and_frees_its_place() {
        let hub = Hub::new();
        let sub = hub.subscribe().unwrap();
        let (mut server, mut client) = pair();
        let thread = thread::spawn(move || stream(&mut server, &sub, HEARTBEAT));
        read_until(&mut client, ": connected\n\n");
        assert_eq!(hub.streams(), 1);
        drop(client);
        let deadline = Instant::now() + Duration::from_secs(5);
        while hub.streams() > 0 {
            assert!(Instant::now() < deadline, "the place was not freed");
            thread::sleep(Duration::from_millis(20));
        }
        thread.join().unwrap();
    }
}
