//! The layout of a board: the grid of its states, frames that grow to their pages, a view that
//! stays put while they do, the grid lines of the ground, and a board that loads without an error.

use crate::browser::{Browser, Problem};
use crate::support::{Board, Frame, PIXEL, Site, State, board, screen, screen_with, states_board};

/// The states of a board by line, top to bottom, and in each line their ids from left to right.
const LINES: &str = "(() => { const lines = []; for (const s of document.querySelectorAll('.board-flow')) { const r = s.getBoundingClientRect(); const line = lines.find((l) => Math.abs(l.top - r.y) < 1); if (line) line.states.push([r.x, s.id]); else lines.push({ top: r.y, states: [[r.x, s.id]] }); } return lines.sort((a, b) => a.top - b.top).map((l) => l.states.sort((a, b) => a[0] - b[0]).map((s) => s[1])); })()";

/// The states fill a grid in the order of the page, left to right and then the next line, with as
/// many columns as the documented rule gives for their number, or as `data-columns` says.
pub fn the_states_fill_the_grid_of_their_number(browser: &Browser) {
    let cases: [(&str, usize, Option<u32>, &[usize]); 7] = [
        ("one", 1, None, &[1]),
        ("two", 2, None, &[2]),
        ("five", 5, None, &[4, 1]),
        ("nine", 9, None, &[5, 4]),
        ("thirteen", 13, None, &[6, 6, 1]),
        ("three-columns", 5, Some(3), &[3, 2]),
        ("tower", 5, Some(1), &[1, 1, 1, 1, 1]),
    ];
    let site = Site::with(|files| {
        files.write("almanac/screens/plain.html", &screen(200));
        for (name, count, columns, _) in &cases {
            files.write(
                &format!("almanac/boards/{name}.html"),
                &states_board(files, "s", *count, *columns),
            );
        }
    });
    let mut page = Board::open(browser, site, "almanac/boards/one.html");
    for (name, count, _, lines) in cases {
        page.go(&format!("almanac/boards/{name}.html"));
        let found: Vec<Vec<String>> = page.eval(LINES);
        let sizes: Vec<usize> = found.iter().map(Vec::len).collect();
        assert_eq!(sizes, lines, "the lines of {name}: {found:?}");
        let order: Vec<String> = found.into_iter().flatten().collect();
        let page_order: Vec<String> = (1..=count).map(|n| format!("s{n}")).collect();
        assert_eq!(order, page_order, "{name} reads in the order of the page");
    }
}

fn frames_site() -> Site {
    Site::with(|files| {
        files.write("almanac/screens/tall.html", &screen(1600));
        files.write(
            "almanac/screens/window.html",
            &screen_with(
                "<style>body { height: 100vh; margin: 0; display: flex; flex-direction: column; } .scroller { flex: 1; overflow: auto; }</style>\n<div class=\"scroller\"><div style=\"height: 3000px\">A list taller than the window, which scrolls in its box</div></div>",
            ),
        );
        let states = [
            State {
                id: "tall",
                title: "A page taller than its window",
                frames: vec![Frame {
                    name: "Wide",
                    screen: "tall.html",
                    width: 1280,
                    height: 800,
                }],
            },
            State {
                id: "window",
                title: "A page that fills its window",
                frames: vec![Frame {
                    name: "Wide",
                    screen: "window.html",
                    width: 1280,
                    height: 800,
                }],
            },
        ];
        files.write(
            "almanac/boards/frames.html",
            &board(files, "Frames", &states, None),
        );
    })
}

/// What each shown frame measures, and what its page and its caption and its row in the list say:
/// `[height of the frame, height of the page, width and height that the page scrolls, caption,
/// row]`.
const MEASURE: &str = "[...document.querySelectorAll('.board-frame')].map((f) => { const i = [...f.querySelectorAll('iframe')].find((i) => i.offsetParent !== null); const d = i.contentDocument.scrollingElement; return { frame: i.offsetHeight, page: d.scrollHeight, scrolls: [d.scrollWidth - d.clientWidth, d.scrollHeight - d.clientHeight], caption: f.querySelector('.board-frame__size').textContent }; })";

#[derive(serde::Deserialize, Debug)]
struct Measured {
    frame: f64,
    page: f64,
    scrolls: [f64; 2],
    caption: String,
}

/// A frame whose page is taller than the window it stands for grows to the page, so that no shown
/// frame scrolls, and its caption and its row in the list say the size it has. A page that fills
/// its window with `100vh` keeps the height that was written. Both hold in either theme.
pub fn a_frame_grows_to_its_page(browser: &Browser) {
    let mut board = Board::open(browser, frames_site(), "almanac/boards/frames.html");
    for theme in ["Light", "Dark"] {
        board.click_text(".site-switch__option", theme);
        board.loaded();
        let [tall, window]: [Measured; 2] = board.eval(MEASURE);
        assert!(
            tall.page >= 1600.0 && (tall.frame - tall.page).abs() <= PIXEL,
            "{theme}: the tall frame is as tall as its page: {tall:?}"
        );
        assert_eq!(tall.caption, format!("1280 x {}", tall.frame), "{theme}");
        assert_eq!(
            window.frame, 800.0,
            "{theme}: a 100vh page keeps its window: {window:?}"
        );
        assert_eq!(window.caption, "1280 x 800", "{theme}");
        for measured in [&tall, &window] {
            assert_eq!(
                measured.scrolls,
                [0.0, 0.0],
                "{theme}: no frame scrolls: {measured:?}"
            );
        }
        let rows: Vec<String> = board.eval(
            "[...document.querySelectorAll('.board-panel__frame .board-panel__size')].map((s) => s.textContent)",
        );
        assert_eq!(
            rows,
            [tall.caption.clone(), window.caption.clone()],
            "{theme}: the list says what the captions say"
        );
    }
}

/// Eight states of one frame each, in two lines of four, each showing a page of its own, `g1.html`
/// to `g8.html`, that a test makes taller.
fn growing_site() -> Site {
    Site::with(|files| {
        let names: Vec<String> = (1..=8).map(|n| format!("g{n}")).collect();
        let screens: Vec<String> = names.iter().map(|n| format!("{n}.html")).collect();
        for screen_name in &screens {
            files.write(&format!("almanac/screens/{screen_name}"), &screen(100));
        }
        let states: Vec<State> = names
            .iter()
            .zip(&screens)
            .map(|(id, screen_name)| State {
                id,
                title: id,
                frames: vec![Frame {
                    name: "Small",
                    screen: screen_name,
                    width: 640,
                    height: 400,
                }],
            })
            .collect();
        files.write(
            "almanac/boards/grow.html",
            &board(files, "Grow", &states, None),
        );
    })
}

/// When a frame in a line above grows, everything below it moves down the board, and the view moves
/// with it, so the state under the middle of the window stays where it was on the screen.
pub fn a_frame_that_grows_above_leaves_the_view_where_it_is(browser: &Browser) {
    let mut board = Board::open(browser, growing_site(), "almanac/boards/grow.html#g6");
    board.loaded();
    board.press("0");
    let watched = "#g6 .board-frame__stage";
    let before = board.rect(watched);
    let top: f64 = board.eval("document.querySelector('#g6').offsetTop");
    let grown = "document.querySelector('#g2 iframe[data-pin=light]').offsetHeight";
    assert_eq!(board.eval::<f64>(grown), 400.0, "g2 starts at its window");

    board
        .site
        .edit("almanac/screens/g2.html", "height: 100px", "height: 900px");
    board.wait(
        "the frame of g2 to grow to its new page",
        &format!("{grown} >= 900"),
    );
    board.drawn();
    let moved: f64 = board.eval("document.querySelector('#g6').offsetTop");
    assert!(
        moved >= top + 500.0,
        "g6 moved down the board, from {top} to {moved}"
    );
    let after = board.rect(watched);
    assert!(
        after.same(&before),
        "g6 stays on the screen: {before:?} and then {after:?}"
    );
}

/// A view that was fitted to a state, by its address, stays fitted to it while its frame grows, so
/// the whole state stays in the window.
pub fn a_fitted_state_stays_whole_while_it_grows(browser: &Browser) {
    let mut board = Board::open(browser, growing_site(), "almanac/boards/grow.html#g6");
    board.loaded();
    board.wait_in_view("#g6");
    let grown = "document.querySelector('#g6 iframe[data-pin=light]').offsetHeight";
    assert_eq!(board.eval::<f64>(grown), 400.0, "g6 starts at its window");

    board
        .site
        .edit("almanac/screens/g6.html", "height: 100px", "height: 1400px");
    board.wait(
        "the frame of g6 to grow to its new page",
        &format!("{grown} >= 1400"),
    );
    let free = board.free();
    let state = board.wait_in_view("#g6");
    assert!(
        state.fills(&free) > 0.85,
        "{state:?} is fitted to {free:?} again"
    );
}

/// The grid lines of the ground: a cell is 24 pixels of the layout at every zoom, its lines start
/// at the corner of the surface wherever it is panned, and the lines fade from full strength at a
/// cell of 16 screen pixels to none at 8.
pub fn the_ground_grid_follows_the_view_and_fades(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), "almanac/boards/month.html");
    board.press("0");
    let full = ground(&mut board);
    assert_eq!(full.scale, 1.0);
    assert!(full.alpha > 0.0, "the lines show at 100%: {full:?}");

    let at = board.rect(".board-frame__stage").center();
    board.drag(
        at,
        crate::browser::Point {
            x: at.x + 37.0,
            y: at.y + 21.0,
        },
    );
    for zoom_out in 0..6 {
        let now = ground(&mut board);
        let canvas = board.canvas();
        let origin = board.rect(".board");
        let cell = 24.0 * now.scale;
        assert!(
            (now.size - cell).abs() < 0.01,
            "the cell is 24 times the zoom: {now:?}"
        );
        assert!(
            (now.x - (canvas.x - origin.x)).abs() <= PIXEL
                && (now.y - (canvas.y - origin.y)).abs() <= PIXEL,
            "the lines start at the corner of the surface {canvas:?}: {now:?}"
        );
        let gain = ((cell - 8.0) / 8.0).clamp(0.0, 1.0);
        assert!(
            (now.alpha - full.alpha * gain).abs() < 0.01,
            "after {zoom_out} presses of -, the lines are at {gain} of their strength: {now:?}"
        );
        board.press("-");
    }
    let faded = ground(&mut board);
    assert!(
        faded.scale < 1.0 / 3.0 && faded.alpha == 0.0,
        "below a third the lines are gone: {faded:?}"
    );
}

/// The ground of the board as the browser computes it: the zoom that the script wrote, the size of
/// a cell, where the lines start, and the opacity of their color.
#[derive(serde::Deserialize, Debug)]
struct Ground {
    scale: f64,
    size: f64,
    x: f64,
    y: f64,
    alpha: f64,
}

fn ground(board: &mut Board) -> Ground {
    board.eval(
        "(() => { const s = getComputedStyle(document.querySelector('.board')); const color = /(rgba?|color)\\(([^)]*)\\)/.exec(s.backgroundImage)[2]; const slash = color.split('/'); const parts = color.split(/[ ,]+/).filter(Boolean); const alpha = slash.length > 1 ? Number(slash[1]) : parts.length === 4 ? Number(parts[3]) : 1; const [size] = s.backgroundSize.split(' ').map(parseFloat); const [x, y] = s.backgroundPosition.split(' ').map(parseFloat); return { scale: Number(s.getPropertyValue('--board-scale')), size, x, y, alpha }; })()",
    )
}

/// A board loads its page, its stylesheets, its script and the screens of both themes with no
/// error in the console and no request that fails. The comment file of a board that has no comments
/// yet is the one answer of 404, and that is no error.
pub fn a_board_loads_without_an_error(browser: &Browser) {
    fn load_every_frame(board: &mut Board) {
        board.press("1");
        for theme in ["Light", "Dark"] {
            board.click_text(".site-switch__option", theme);
            board.loaded();
        }
        let blank: usize = board.eval(
            "[...document.querySelectorAll('.board-frame iframe')].filter((i) => i.contentDocument?.location.href === 'about:blank').length",
        );
        assert_eq!(blank, 0, "every frame has loaded");
    }
    let mut board = Board::open(browser, Site::example(), "almanac/boards/month.html");
    load_every_frame(&mut board);
    board.go("almanac/boards/day.html");
    load_every_frame(&mut board);
    let (missing, problems): (Vec<Problem>, Vec<Problem>) =
        board.problems().into_iter().partition(|problem| {
            matches!(problem, Problem::Status { url, status: 404 } if url.ends_with("/comments/month.jsonl") || url.ends_with("/comments/day.jsonl"))
        });
    assert!(problems.is_empty(), "problems: {problems:#?}");
    assert_eq!(
        missing.len(),
        2,
        "each board asked for its comment file and got 404: {missing:#?}"
    );
}
