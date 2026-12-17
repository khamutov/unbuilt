//! What the board's tests stand on: a copy of the example design folder served by the real server,
//! boards and screens made from the example for a test, and a board open in a window of the shared
//! browser, read as a person sees it: where things are on the screen, what the toolbar says, and
//! what the address holds.

use crate::browser::{Browser, Error, Modifiers, Page, Point, Problem, Scheme};
use crate::common::copy_tree;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use unbuilt::paths::Design;
use unbuilt::server::{Running, Server};

/// How long a test waits for what it expects to see. Far more than a laptop needs, for CI.
pub const WAIT: Duration = Duration::from_secs(10);
/// A position on the screen may be off by this much. The layout's offsets are whole pixels, and a
/// transform places them at a fraction of one.
pub const PIXEL: f64 = 1.0;

fn must<T>(result: Result<T, Error>) -> T {
    result.unwrap_or_else(|e| panic!("{e}"))
}

/// A JavaScript string literal of `text`.
pub fn js(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

/// Looks at `look` until it gives a value, and fails after [`WAIT`] with `what`.
pub fn eventually<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(Instant::now() < until, "waited {WAIT:?} in vain for {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

/// The design folder before it is served, for a test to add its boards and screens to. Files are
/// written before the server starts, as the server announces a file that changes once it serves.
pub struct Files<'a> {
    root: &'a Path,
}

impl Files<'_> {
    pub fn write(&self, relative: &str, text: &str) {
        let path = self.root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.root.join(relative)).unwrap()
    }
}

/// A copy of `examples/` in a temporary folder, served by the server of `unbuilt serve` with its
/// live updates, on a port of its own.
pub struct Site {
    server: Running,
    dir: TempDir,
}

impl Site {
    pub fn example() -> Site {
        Site::with(|_| {})
    }

    /// The example with what `prepare` adds to it. The copy is generated again, so that it holds
    /// the `board.js` and `board.css` of `assets/` as this build has them, even before `unbuilt
    /// generate` has written them into `examples/`.
    pub fn with(prepare: impl FnOnce(&Files)) -> Site {
        Site::start(true, prepare)
    }

    /// A site served as `unbuilt serve --no-reload` serves it: no change is announced, and no
    /// script is added to a page.
    pub fn without_reload(prepare: impl FnOnce(&Files)) -> Site {
        Site::start(false, prepare)
    }

    fn start(reload: bool, prepare: impl FnOnce(&Files)) -> Site {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("design");
        copy_tree(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples"),
            &root,
        );
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = unbuilt::cli::run(
            ["unbuilt", "generate", root.to_str().unwrap()],
            &mut out,
            &mut err,
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
        prepare(&Files { root: &root });
        let server = Server::bind(Design::open(&root).unwrap(), 0)
            .unwrap()
            .reload(reload)
            .spawn();
        Site { server, dir }
    }

    pub fn root(&self) -> PathBuf {
        self.dir.path().join("design")
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}/{path}", self.server.port())
    }

    pub fn port(&self) -> u16 {
        self.server.port()
    }

    pub fn read(&self, relative: &str) -> Option<String> {
        fs::read_to_string(self.root().join(relative)).ok()
    }

    /// Replaces `from` with `to` in a file, as an editor saves it.
    pub fn edit(&self, relative: &str, from: &str, to: &str) {
        let path = self.root().join(relative);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{relative} holds no {from:?}");
        fs::write(&path, text.replacen(from, to, 1)).unwrap();
    }

    /// Writes a whole file, as an editor saves it.
    pub fn write(&self, relative: &str, text: &str) {
        fs::write(self.root().join(relative), text).unwrap();
    }

    /// Replaces every `from` with `to` in a file, as [`Site::edit`] does for the first.
    pub fn edit_all(&self, relative: &str, from: &str, to: &str) {
        let path = self.root().join(relative);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{relative} holds no {from:?}");
        fs::write(&path, text.replace(from, to)).unwrap();
    }

    /// Adds `text` to the end of a file, as a person who edits it in a commit does.
    pub fn append(&self, relative: &str, text: &str) {
        let path = self.root().join(relative);
        let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    /// The body of a GET to the server, as JSON.
    pub fn get_json(&self, address: &str) -> Value {
        let port = self.server.port();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        write!(
            stream,
            "GET {address} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut data = Vec::new();
        stream.read_to_end(&mut data).ok();
        let split = data.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        serde_json::from_slice(&data[split + 4..]).unwrap()
    }

    /// The element that the server holds as selected, or `null`.
    pub fn selection(&self) -> Value {
        self.get_json("/__selection")["selection"].clone()
    }

    /// A stream of the server's changes, as a page opens one, for a test to know when a change has
    /// been announced.
    pub fn changes(&self) -> Changes {
        let port = self.server.port();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(WAIT)).unwrap();
        write!(
            stream,
            "GET /__changes HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        Changes {
            stream,
            read: Vec::new(),
        }
    }

    /// The lines of the comment file of a board of the Almanac product, each as JSON, in file order.
    /// A board with no file has none.
    pub fn comments(&self, board: &str) -> Vec<Value> {
        let text = self
            .read(&format!("almanac/comments/{board}.jsonl"))
            .unwrap_or_default();
        text.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// Runs a command of `unbuilt` as a person's shell would, in this process. `DIR` in `args` is
    /// the design folder and `PORT` is this server's port.
    pub fn unbuilt(&self, args: &[&str]) -> Ran {
        let (root, port) = (self.root(), self.port().to_string());
        let mut words = vec!["unbuilt".to_owned()];
        for arg in args {
            words.push(match *arg {
                "DIR" => root.to_str().unwrap().to_owned(),
                "PORT" => port.clone(),
                other => other.to_owned(),
            });
        }
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = unbuilt::cli::run(words, &mut out, &mut err);
        Ran {
            code,
            out: String::from_utf8_lossy(&out).into_owned(),
            err: String::from_utf8_lossy(&err).into_owned(),
        }
    }
}

/// The server's stream of changes, from [`Site::changes`].
pub struct Changes {
    stream: TcpStream,
    read: Vec<u8>,
}

impl Changes {
    /// The paths of the next change that the server announces, which must come within [`WAIT`].
    pub fn paths(&mut self) -> Vec<String> {
        let until = Instant::now() + WAIT;
        loop {
            let text = String::from_utf8_lossy(&self.read).into_owned();
            if let Some(start) = text.find("data: ").map(|at| at + "data: ".len())
                && let Some(end) = text[start..].find('\n').map(|at| start + at)
            {
                let event: Value = serde_json::from_str(&text[start..end]).unwrap();
                self.read.drain(..end);
                return serde_json::from_value(event["paths"].clone()).unwrap();
            }
            assert!(
                Instant::now() < until,
                "waited {WAIT:?} in vain for the server to announce a change"
            );
            let mut chunk = [0u8; 4096];
            let n = self.stream.read(&mut chunk).unwrap();
            assert_ne!(n, 0, "the stream closed: {text:?}");
            self.read.extend_from_slice(&chunk[..n]);
        }
    }
}

/// What a command printed and how it ended.
pub struct Ran {
    pub code: u8,
    pub out: String,
    pub err: String,
}

/// A rectangle on the screen, in CSS pixels from the top left of the window.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn center(&self) -> Point {
        Point {
            x: self.x + self.width / 2.0,
            y: self.y + self.height / 2.0,
        }
    }

    /// `inner` lies inside this rectangle, give or take [`PIXEL`].
    pub fn holds(&self, inner: &Rect) -> bool {
        inner.x >= self.x - PIXEL
            && inner.y >= self.y - PIXEL
            && inner.right() <= self.right() + PIXEL
            && inner.bottom() <= self.bottom() + PIXEL
    }

    /// The two rectangles are the same, give or take [`PIXEL`] on each edge.
    pub fn same(&self, other: &Rect) -> bool {
        (self.x - other.x).abs() <= PIXEL
            && (self.y - other.y).abs() <= PIXEL
            && (self.right() - other.right()).abs() <= PIXEL
            && (self.bottom() - other.bottom()).abs() <= PIXEL
    }

    /// How much of `outer` this rectangle fills along the side where it fills the most: 1 when it
    /// touches both edges of `outer` on one side.
    pub fn fills(&self, outer: &Rect) -> f64 {
        (self.width / outer.width).max(self.height / outer.height)
    }
}

/// What reads the screen rectangle of the first element that `selector` names.
pub fn rect_of(selector: &str) -> String {
    format!(
        "(() => {{ const r = document.querySelector({}).getBoundingClientRect(); return {{ x: r.x, y: r.y, width: r.width, height: r.height }}; }})()",
        js(selector)
    )
}

/// A board open in a window of the browser. The window closes before the server stops.
pub struct Board<'b> {
    pub page: Page<'b>,
    pub site: Rc<Site>,
    /// `http://127.0.0.1:PORT/`, where the board's pages are served from.
    origin: String,
}

impl<'b> Board<'b> {
    /// Opens `path` of `site`, and waits until the board is ready, as [`Board::ready`] says.
    pub fn open(browser: &'b Browser, site: Site, path: &str) -> Board<'b> {
        let site = Rc::new(site);
        let origin = site.url("");
        Board::open_from(browser, site, origin, path)
    }

    /// Opens `path` of the design folder of `site` as `server` serves it, and waits until the board
    /// has started. A board that no `unbuilt serve` serves cannot save, so it is never ready as
    /// [`Board::ready`] says, and this waits for the toolbar only.
    pub fn open_static(
        browser: &'b Browser,
        site: Site,
        server: &StaticServer,
        path: &str,
    ) -> Board<'b> {
        let page = must(browser.page());
        let mut board = Board {
            page,
            site: Rc::new(site),
            origin: server.url(""),
        };
        let url = format!("{}{path}", board.origin);
        must(board.page.navigate(&url));
        board.wait(
            &format!("the board at {path} on a static server to start"),
            READ_ONLY,
        );
        board
    }

    /// Another window on the same site, which opens `path`.
    pub fn beside(&self, browser: &'b Browser, path: &str) -> Board<'b> {
        Board::open_from(browser, Rc::clone(&self.site), self.origin.clone(), path)
    }

    fn open_from(browser: &'b Browser, site: Rc<Site>, origin: String, path: &str) -> Board<'b> {
        let page = must(browser.page());
        let mut board = Board { page, site, origin };
        board.go(path);
        board
    }

    /// Goes to another address of the same site and waits until its board is ready.
    pub fn go(&mut self, path: &str) {
        let url = format!("{}{path}", self.origin);
        must(self.page.navigate(&url));
        let file = path.split(['#', '?']).next().unwrap_or_default();
        let here = format!("location.pathname === {}", js(&format!("/{file}")));
        self.wait(
            &format!("the board at {path} to be ready"),
            &format!("{here} && {READY}"),
        );
    }

    pub fn eval<T: DeserializeOwned>(&mut self, expression: &str) -> T {
        must(self.page.value(expression))
    }

    pub fn wait(&mut self, what: &str, condition: &str) -> Value {
        must(self.page.wait_for(what, condition, WAIT))
    }

    /// Waits until the board has drawn what it was last told to.
    pub fn drawn(&mut self) {
        must(self.page.drawn());
    }

    /// Waits until every frame in the window that the theme in force shows has loaded its screen.
    pub fn loaded(&mut self) {
        self.wait("every shown frame to load its screen", LOADED);
    }

    pub fn rect(&mut self, selector: &str) -> Rect {
        self.eval(&rect_of(selector))
    }

    /// Waits until the element that `selector` names is whole inside the free part of the board,
    /// and returns where it is.
    pub fn wait_in_view(&mut self, selector: &str) -> Rect {
        let inside = format!(
            "(() => {{ const r = {}; const f = {FREE}; return r.x >= f.x - {PIXEL} && r.y >= f.y - {PIXEL} && r.x + r.width <= f.x + f.width + {PIXEL} && r.y + r.height <= f.y + f.height + {PIXEL}; }})()",
            rect_of(selector)
        );
        self.wait(&format!("{selector} to be in the window"), &inside);
        self.rect(selector)
    }

    /// The part of the board that the list of screens and the list of comments leave free.
    pub fn free(&mut self) -> Rect {
        self.eval(FREE)
    }

    /// The whole board, as the canvas that holds every state.
    pub fn canvas(&mut self) -> Rect {
        self.rect(".board-canvas")
    }

    /// How many screen pixels a pixel of the board's layout takes: 1 at 100%.
    pub fn scale(&mut self) -> f64 {
        self.eval("(() => { const c = document.querySelector('.board-canvas'); return c.getBoundingClientRect().width / c.offsetWidth; })()")
    }

    /// The zoom that the toolbar shows, such as `100%`.
    pub fn zoom(&mut self) -> String {
        self.eval("document.querySelector('.board-toolbar__zoom').textContent")
    }

    /// The fragment of the address, such as `#month-empty`, or an empty string.
    pub fn address(&mut self) -> String {
        self.eval("location.hash")
    }

    /// The place of the board's layout that is under `at` on the screen.
    pub fn layout_at(&mut self, at: Point) -> Point {
        let canvas = self.canvas();
        let scale = self.scale();
        Point {
            x: (at.x - canvas.x) / scale,
            y: (at.y - canvas.y) / scale,
        }
    }

    /// Where the place `layout` of the board's layout is on the screen now.
    pub fn screen_at(&mut self, layout: Point) -> Point {
        let canvas = self.canvas();
        let scale = self.scale();
        Point {
            x: canvas.x + layout.x * scale,
            y: canvas.y + layout.y * scale,
        }
    }

    /// The middle of the board's box, which the keys and the buttons zoom about.
    pub fn middle(&mut self) -> Point {
        self.rect(".board").center()
    }

    pub fn press(&mut self, key: &str) {
        must(self.page.press(key, Modifiers::NONE));
    }

    pub fn press_with(&mut self, key: &str, modifiers: Modifiers) {
        must(self.page.press(key, modifiers));
    }

    pub fn click(&mut self, at: Point) {
        must(self.page.click(at));
    }

    pub fn drag(&mut self, from: Point, to: Point) {
        must(self.page.drag(from, to));
    }

    /// Moves the pointer to `at` without pressing, and waits until the board has drawn what that
    /// does.
    pub fn hover(&mut self, at: Point) {
        must(self.page.mouse_move(at, 0));
        self.drawn();
    }

    pub fn wheel(&mut self, at: Point, dx: f64, dy: f64, modifiers: Modifiers) {
        must(self.page.wheel(at, dx, dy, modifiers));
    }

    pub fn type_text(&mut self, text: &str) {
        must(self.page.type_text(text));
    }

    pub fn color_scheme(&mut self, scheme: Scheme) {
        must(self.page.color_scheme(scheme));
        must(self.page.drawn());
    }

    /// Clicks the middle of the element that `selector` names and whose text is `text`, as a person
    /// clicks what they read.
    pub fn click_text(&mut self, selector: &str, text: &str) {
        self.click_on(&format!(
            "[...document.querySelectorAll({})].find((el) => el.textContent.trim() === {})",
            js(selector),
            js(text)
        ));
    }

    /// Clicks the middle of the element that the JavaScript expression `element` finds.
    pub fn click_on(&mut self, element: &str) {
        let found: Option<Rect> = self.eval(&format!(
            "(() => {{ const el = {element}; if (!el) return null; const r = el.getBoundingClientRect(); return {{ x: r.x, y: r.y, width: r.width, height: r.height }}; }})()"
        ));
        let rect = found.unwrap_or_else(|| panic!("nothing to click: {element}"));
        self.click(rect.center());
    }

    /// The screen rectangle of the first element that `selector` names in the screen of the frame
    /// `frame` (counted from 0 in the page) that the theme in force shows.
    pub fn in_screen(&mut self, frame: usize, selector: &str) -> Rect {
        self.in_screen_nth(frame, selector, 0)
    }

    /// [`Board::in_screen`] for the `nth` element (from 0, in document order) that `selector` names.
    pub fn in_screen_nth(&mut self, frame: usize, selector: &str, nth: usize) -> Rect {
        let found: Option<Rect> = self.eval(&format!(
            "(() => {{ const f = [...document.querySelectorAll('.board-frame')][{frame}]; const i = [...f.querySelectorAll('iframe')].find((i) => i.offsetParent !== null); const el = i.contentDocument.querySelectorAll({})[{nth}]; if (!el) return null; const b = i.getBoundingClientRect(), r = el.getBoundingClientRect(), k = b.width / i.offsetWidth; return {{ x: b.x + r.x * k, y: b.y + r.y * k, width: r.width * k, height: r.height * k }}; }})()",
            js(selector)
        ));
        found.unwrap_or_else(|| panic!("frame {frame} shows no {selector} number {nth}"))
    }

    /// The box of the element `nth` that `selector` names in the screen of the frame `frame` that
    /// the theme in force shows, in the screen's own pixels: from the top left of its window, as a
    /// comment's point is.
    pub fn in_page(&mut self, frame: usize, selector: &str, nth: usize) -> Rect {
        let found: Option<Rect> = self.eval(&format!(
            "(() => {{ const f = [...document.querySelectorAll('.board-frame')][{frame}]; const i = [...f.querySelectorAll('iframe')].find((i) => i.offsetParent !== null); const el = i.contentDocument.querySelectorAll({})[{nth}]; if (!el) return null; const r = el.getBoundingClientRect(); return {{ x: r.x, y: r.y, width: r.width, height: r.height }}; }})()",
            js(selector)
        ));
        found.unwrap_or_else(|| panic!("frame {frame} shows no {selector} number {nth}"))
    }

    /// The window of the frame `frame` on the screen: the iframe that the theme in force shows.
    pub fn window_of(&mut self, frame: usize) -> Rect {
        self.eval(&format!(
            "(() => {{ const f = [...document.querySelectorAll('.board-frame')][{frame}]; const i = [...f.querySelectorAll('iframe')].find((i) => i.offsetParent !== null); const r = i.getBoundingClientRect(); return {{ x: r.x + i.clientLeft, y: r.y + i.clientTop, width: r.width, height: r.height }}; }})()"
        ))
    }

    /// A place of the board that is no part of a state, a list or the toolbar: the ground, where a
    /// click selects nothing.
    pub fn ground(&mut self) -> Point {
        let found: Option<Rect> = self.eval(
            "(() => { const b = document.querySelector('.board').getBoundingClientRect(); for (let y = b.bottom - 10; y > b.y + 60; y -= 20) for (let x = b.x + 300; x < b.right - 300; x += 20) { const el = document.elementFromPoint(x, y); if (el && el.closest('.board') && !el.closest('.board-flow, .board-panel, .board-toolbar, .board-comments, .board-composer, .board-pin, .board-restore')) return { x, y, width: 0, height: 0 }; } return null; })()",
        );
        found.expect("the board shows some ground").center()
    }

    /// The screen rectangle of the box that the element `selector` names draws on the board, or
    /// `None` when there is none or it is hidden: the outline under the pointer is `.board-target`
    /// and the one of the selected element is `.board-chosen`.
    pub fn shown(&mut self, selector: &str) -> Option<Rect> {
        self.eval(&format!(
            "(() => {{ const el = document.querySelector({}); if (!el || el.hidden) return null; const r = el.getBoundingClientRect(); return {{ x: r.x, y: r.y, width: r.width, height: r.height }}; }})()",
            js(selector)
        ))
    }

    /// Starts to note every request that the board's script makes from now on, until the page is
    /// left. A request is noted as it is made, so a test can say that none was.
    pub fn note_requests(&mut self) {
        let _: Value = self.eval(
            "(() => { window.noted = []; const real = window.fetch.bind(window); window.fetch = (input, init) => { const url = new URL(typeof input === 'string' ? input : input.url, location.href); window.noted.push({ method: init?.method ?? 'GET', path: url.pathname + url.search, body: init?.body ?? null }); return real(input, init); }; return true; })()",
        );
    }

    /// The requests noted since [`Board::note_requests`] that change something on the server.
    pub fn writes(&mut self) -> Vec<Noted> {
        let all: Vec<Noted> = self.eval("window.noted");
        all.into_iter().filter(|n| n.method != "GET").collect()
    }

    /// Every console error, exception and failed request that the page has had.
    pub fn problems(&mut self) -> Vec<Problem> {
        must(self.page.problems())
    }
}

/// One request that the board's script made.
#[derive(Debug, Clone, Deserialize)]
pub struct Noted {
    pub method: String,
    pub path: String,
    pub body: Option<String>,
}

/// The board has started on a server that cannot save: the page has loaded, the script has added
/// its toolbar, and it has asked the server and been told that comments cannot be saved, which
/// leaves the Comment button off.
const READ_ONLY: &str = "document.readyState === 'complete' && !!document.querySelector('.board[data-canvas] .board-toolbar') && document.querySelector('.board-toolbar__button[aria-pressed]')?.title.startsWith('Comments cannot')";

/// The board has started: the page has loaded, `board.js` has made the board a canvas and added its
/// toolbar, and the server has said that it saves comments, which makes the Comment button usable.
const READY: &str = "document.readyState === 'complete' && !!document.querySelector('.board[data-canvas] .board-toolbar') && document.querySelector('.board-toolbar__button[aria-pressed]')?.disabled === false";

/// Every frame of the theme in force that is in the window has loaded its screen. A frame outside
/// the window may not have started, as a frame loads when it comes near the view.
const LOADED: &str = "(() => { const b = document.querySelector('.board').getBoundingClientRect(); return [...document.querySelectorAll('.board-frame iframe')].filter((i) => { const r = i.getBoundingClientRect(); return i.offsetParent !== null && r.right > b.x && r.x < b.right && r.bottom > b.y && r.y < b.bottom; }).every((i) => { const d = i.contentDocument; return d && d.readyState === 'complete' && d.location.href !== 'about:blank'; }); })()";

/// The rectangle of the part of the board that the two lists leave free, as JavaScript.
pub const FREE: &str = "(() => { const b = document.querySelector('.board').getBoundingClientRect(); if (document.body.dataset.ui === 'hidden') return { x: b.x, y: b.y, width: b.width, height: b.height }; const open = (s) => document.querySelector(s)?.getAttribute('aria-expanded') === 'true'; const left = open('.board-panel__toggle') ? document.querySelector('.board-panel').getBoundingClientRect().right : b.x; const right = open('.board-comments__toggle') ? document.querySelector('.board-comments').getBoundingClientRect().x : b.right; return { x: left, y: b.y, width: right - left, height: b.height }; })()";

/// One frame of a fixture board: a name, the screen file it shows, and the window it stands for.
pub struct Frame<'a> {
    pub name: &'a str,
    pub screen: &'a str,
    pub width: u32,
    pub height: u32,
}

/// One state of a fixture board.
pub struct State<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub frames: Vec<Frame<'a>>,
}

/// A board with the example's header, which holds the Theme and Zoom switches and the stylesheets,
/// and the states given. The header's list of boards is left out, so a fixture board has no picker.
/// `columns` is the `data-columns` of the canvas.
pub fn board(files: &Files, title: &str, states: &[State], columns: Option<u32>) -> String {
    let month = files.read("almanac/boards/month.html");
    let head = &month[..month.find("<main class=\"board\">").unwrap()];
    let head: String = head
        .lines()
        .filter(|line| !line.starts_with("<nav class=\"board-boards"))
        .map(|line| format!("{line}\n"))
        .collect();
    let head = head.replacen("<title>Month - ", &format!("<title>{title} - "), 1);
    let columns = columns
        .map(|n| format!(" data-columns=\"{n}\""))
        .unwrap_or_default();
    let mut out = format!("{head}<main class=\"board\">\n<div class=\"board-canvas\"{columns}>\n");
    for state in states {
        out.push_str(&format!(
            "<section class=\"board-flow\" id=\"{id}\">\n<div class=\"board-flow__head\">\n<h2 class=\"ub-text-title-m\">{title}</h2>\n</div>\n<div class=\"board-flow__frames\">\n",
            id = state.id,
            title = state.title
        ));
        for frame in &state.frames {
            let Frame {
                name,
                screen,
                width,
                height,
            } = frame;
            out.push_str(&format!(
                "<figure class=\"board-frame\">\n<figcaption class=\"board-frame__caption ub-text-body-s\">\n<span><span class=\"board-frame__name ub-text-label-m\">{name}</span><span class=\"board-frame__size ub-text-mono-s\">{width} x {height}</span></span>\n</figcaption>\n<div class=\"board-frame__stage\">\n"
            ));
            for theme in ["light", "dark"] {
                out.push_str(&format!(
                    "<iframe class=\"board-frame__screen\" data-pin=\"{theme}\" src=\"../screens/{screen}#pin-{theme}\" title=\"{name}, {theme}\" width=\"{width}\" height=\"{height}\"></iframe>\n"
                ));
            }
            out.push_str("</div>\n</figure>\n");
        }
        out.push_str("</div>\n</section>\n");
    }
    out.push_str("</div>\n</main>\n<script src=\"../board.js\"></script>\n</body>\n</html>\n");
    out
}

/// A board of `count` states named `{prefix}1`, `{prefix}2` and so on, each one frame of 392 by 300
/// that shows the screen `screen`.
pub fn states_board(files: &Files, prefix: &str, count: usize, columns: Option<u32>) -> String {
    let ids: Vec<String> = (1..=count).map(|n| format!("{prefix}{n}")).collect();
    let states: Vec<State> = ids
        .iter()
        .map(|id| State {
            id,
            title: id,
            frames: vec![Frame {
                name: "Phone",
                screen: "plain.html",
                width: 392,
                height: 300,
            }],
        })
        .collect();
    board(files, prefix, &states, columns)
}

/// A screen with the example's stylesheets and body, and a block of `height` pixels with an id of
/// `block`, which a test edits to make the page taller.
pub fn screen(height: u32) -> String {
    screen_with(&format!(
        "<div id=\"block\" style=\"height: {height}px\">A block {height} pixels tall</div>"
    ))
}

/// A screen with the example's stylesheets and body around `body`.
pub fn screen_with(body: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Fixture</title>\n<link rel=\"stylesheet\" href=\"../tokens.css\">\n<link rel=\"stylesheet\" href=\"../themes.css\">\n<link rel=\"stylesheet\" href=\"../components/base.css\">\n<link rel=\"stylesheet\" href=\"screen.css\">\n</head>\n<body class=\"al-app al-screen text-body-m\">\n<span id=\"pin-light\"></span><span id=\"pin-dark\"></span>\n{body}\n</body>\n</html>\n"
    )
}

/// A server that sends the files of a folder and nothing else, as a static file server does. It
/// has no `/__comments/` and no `/__selection`, answers 405 to anything but a GET or a HEAD, and
/// notes each such request, so a test can say that the board never tried to write.
pub struct StaticServer {
    port: u16,
    stop: Arc<AtomicBool>,
    refused: Arc<Mutex<Vec<String>>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl StaticServer {
    pub fn serve(root: PathBuf) -> StaticServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let refused = Arc::new(Mutex::new(Vec::new()));
        let (flag, noted) = (Arc::clone(&stop), Arc::clone(&refused));
        let thread = thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if flag.load(Ordering::SeqCst) {
                    break;
                }
                let (root, noted) = (root.clone(), Arc::clone(&noted));
                thread::spawn(move || StaticServer::answer(stream, &root, &noted));
            }
        });
        StaticServer {
            port,
            stop,
            refused,
            thread: Some(thread),
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}/{path}", self.port)
    }

    /// Each request that was not a GET or a HEAD, as `METHOD address`.
    pub fn refused(&self) -> Vec<String> {
        self.refused.lock().unwrap().clone()
    }

    fn answer(mut stream: TcpStream, root: &Path, refused: &Mutex<Vec<String>>) {
        stream.set_read_timeout(Some(WAIT)).ok();
        let mut data = Vec::new();
        let mut chunk = [0_u8; 4096];
        let head_end = loop {
            if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => data.extend_from_slice(&chunk[..n]),
            }
        };
        let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
        let mut first = head.lines().next().unwrap_or_default().split(' ');
        let (method, target) = (
            first.next().unwrap_or_default(),
            first.next().unwrap_or("/"),
        );
        // The body is read before the answer, as a socket closed with unread input is reset.
        let length = head
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")?
                    .trim()
                    .parse::<usize>()
                    .ok()
            })
            .unwrap_or(0);
        while data.len() < head_end + length {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => data.extend_from_slice(&chunk[..n]),
            }
        }
        let path = target.split(['?', '#']).next().unwrap_or_default();
        let (status, kind, body) = if method != "GET" && method != "HEAD" {
            refused.lock().unwrap().push(format!("{method} {target}"));
            ("405 Method Not Allowed", "text/plain", Vec::new())
        } else if path == "/favicon.ico" {
            ("204 No Content", "text/plain", Vec::new())
        } else {
            let file = root.join(path.trim_start_matches('/'));
            match fs::read(&file) {
                Ok(bytes) if !path.contains("..") && file.is_file() => {
                    let kind = match file.extension().and_then(|e| e.to_str()) {
                        Some("html") => "text/html",
                        Some("css") => "text/css",
                        Some("js") => "text/javascript",
                        Some("json") => "application/json",
                        Some("jsonl") => "application/x-ndjson",
                        Some("svg") => "image/svg+xml",
                        _ => "application/octet-stream",
                    };
                    ("200 OK", kind, bytes)
                }
                _ => ("404 Not Found", "text/plain", Vec::new()),
            }
        };
        let shown = if method == "HEAD" { &[][..] } else { &body[..] };
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nAllow: GET, HEAD\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(shown);
    }
}

impl Drop for StaticServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // The accept loop is waiting for a connection, which this one wakes it with.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// One line of a comment file, with its keys in the order the file has them. `on` is the screen,
/// the width and the theme of the frame the pin is on, or `None` for a pin on the board, and
/// `element` is the selector, the text and the place of the element among the matches.
pub struct Note<'a> {
    pub id: u32,
    pub status: &'a str,
    pub flow: &'a str,
    pub on: Option<(&'a str, u32, &'a str)>,
    pub at: (i32, i32),
    pub element: Option<(&'a str, &'a str, u32, u32)>,
    pub text: &'a str,
}

impl Note<'_> {
    pub fn line(&self) -> String {
        let (screen, width, theme) = match self.on {
            Some((screen, width, theme)) => (js(screen), width.to_string(), js(theme)),
            None => ("null".to_owned(), "null".to_owned(), "null".to_owned()),
        };
        let (target, text, nth, of) = match self.element {
            Some((target, text, nth, of)) => {
                (js(target), js(text), nth.to_string(), of.to_string())
            }
            None => (js(""), js(""), "null".to_owned(), "null".to_owned()),
        };
        format!(
            "{{\"id\":{},\"status\":{},\"flow\":{},\"screen\":{screen},\"width\":{width},\"theme\":{theme},\"x\":{},\"y\":{},\"target\":{target},\"target_text\":{text},\"target_nth\":{nth},\"target_of\":{of},\"text\":{},\"at\":\"2026-12-01T10:00:00Z\",\"replies\":[]}}\n",
            self.id,
            js(self.status),
            js(self.flow),
            self.at.0,
            self.at.1,
            js(self.text),
        )
    }
}

/// The screen of the first state of [`tower`], the one whose page a test makes taller.
pub const TOWER_TOP: &str = "almanac/screens/top.html";
/// The screen of the middle state of [`tower`], the one whose page a test makes taller.
pub const TOWER_MIDDLE: &str = "almanac/screens/middle.html";

/// A board of three states one above the other, `top`, `middle` and `bottom`, each a frame of 640
/// by 300. The bottom screen holds an element, `#marker`, of 120 by 50 pixels. A test makes the
/// middle page taller, which moves the bottom state down the board.
pub fn tower(files: &Files) {
    files.write(TOWER_TOP, &screen(100));
    files.write(TOWER_MIDDLE, &screen(100));
    files.write(
        "almanac/screens/bottom.html",
        &screen_with(
            "<div id=\"marker\" style=\"margin: 40px 60px; width: 120px; height: 50px\">Marker</div>",
        ),
    );
    let states: Vec<State> = ["top", "middle", "bottom"]
        .into_iter()
        .map(|id| State {
            id,
            title: id,
            frames: vec![Frame {
                name: "Wide",
                screen: match id {
                    "top" => "top.html",
                    "middle" => "middle.html",
                    _ => "bottom.html",
                },
                width: 640,
                height: 300,
            }],
        })
        .collect();
    files.write(
        "almanac/boards/tower.html",
        &board(files, "Tower", &states, Some(1)),
    );
}
