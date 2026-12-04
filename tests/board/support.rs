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
use std::net::TcpStream;
use std::path::{Path, PathBuf};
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
            .spawn();
        Site { server, dir }
    }

    pub fn root(&self) -> PathBuf {
        self.dir.path().join("design")
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}/{path}", self.server.port())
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
    pub site: Site,
}

impl<'b> Board<'b> {
    /// Opens `path` of `site`, and waits until the board is ready, as [`Board::ready`] says.
    pub fn open(browser: &'b Browser, site: Site, path: &str) -> Board<'b> {
        let page = must(browser.page());
        let mut board = Board { page, site };
        board.go(path);
        board
    }

    /// Goes to another address of the same site and waits until its board is ready.
    pub fn go(&mut self, path: &str) {
        let url = self.site.url(path);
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
        let found: Option<Rect> = self.eval(&format!(
            "(() => {{ const f = [...document.querySelectorAll('.board-frame')][{frame}]; const i = [...f.querySelectorAll('iframe')].find((i) => i.offsetParent !== null); const el = i.contentDocument.querySelector({}); if (!el) return null; const b = i.getBoundingClientRect(), r = el.getBoundingClientRect(), k = b.width / i.offsetWidth; return {{ x: b.x + r.x * k, y: b.y + r.y * k, width: r.width * k, height: r.height * k }}; }})()",
            js(selector)
        ));
        found.unwrap_or_else(|| panic!("frame {frame} shows no {selector}"))
    }

    /// Every console error, exception and failed request that the page has had.
    pub fn problems(&mut self) -> Vec<Problem> {
        must(self.page.problems())
    }
}

/// The board has started: the page has loaded, `board.js` has made the board a canvas and added its
/// toolbar, and the server has said that it saves comments, which makes the Comment button usable.
const READY: &str = "document.readyState === 'complete' && !!document.querySelector('.board[data-canvas] .board-toolbar') && document.querySelector('.board-toolbar__button[aria-pressed]')?.disabled === false";

/// Every frame of the theme in force that is in the window has loaded its screen. A frame outside
/// the window may not have started, as a frame loads when it comes near the view.
const LOADED: &str = "(() => { const b = document.querySelector('.board').getBoundingClientRect(); return [...document.querySelectorAll('.board-frame iframe')].filter((i) => { const r = i.getBoundingClientRect(); return i.offsetParent !== null && r.right > b.x && r.x < b.right && r.bottom > b.y && r.y < b.bottom; }).every((i) => { const d = i.contentDocument; return d && d.readyState === 'complete' && d.location.href !== 'about:blank'; }); })()";

/// The rectangle of the part of the board that the two lists leave free, as JavaScript.
pub const FREE: &str = "(() => { const b = document.querySelector('.board').getBoundingClientRect(); const open = (s) => document.querySelector(s)?.getAttribute('aria-expanded') === 'true'; const left = open('.board-panel__toggle') ? document.querySelector('.board-panel').getBoundingClientRect().right : b.x; const right = open('.board-comments__toggle') ? document.querySelector('.board-comments').getBoundingClientRect().x : b.right; return { x: left, y: b.y, width: right - left, height: b.height }; })()";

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
