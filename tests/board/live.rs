//! What a board does when a file of the design folder changes under it, with `unbuilt serve` and
//! with `--no-reload`.

use crate::browser::{Browser, Modifiers};
use crate::support::{Board, Site, WAIT, eventually, js, screen, states_board};
use serde_json::Value;
use std::thread;
use std::time::{Duration, Instant};

const MONTH: &str = "almanac/boards/month.html";
const NOTES: &str = "almanac/screens/month-notes.html";
const OLD_TITLE: &str = "<h1 class=\"text-title-l\">Notes</h1>";
const NEW_TITLE: &str = "<h1 class=\"text-title-l\">Notes of March</h1>";

/// Holds when each of the two frames of `file` that the theme in force shows has a page whose `h1`
/// says `title`.
fn showing(file: &str, title: &str) -> String {
    format!(
        "(() => {{ const t = [...document.querySelectorAll('.board-frame iframe')].filter((i) => i.offsetParent !== null && i.getAttribute('src').includes({})).map((i) => i.contentDocument?.querySelector('h1')?.textContent); return t.length === 2 && t.every((h) => h === {}); }})()",
        js(file),
        js(title)
    )
}

/// Marks the page of each iframe that has one, and tells which iframes, by their place in the page.
const MARK: &str = "[...document.querySelectorAll('.board-frame iframe')].flatMap((i, at) => { if (i.contentWindow.location.href === 'about:blank') return []; i.contentWindow.drawnBefore = true; return [at]; })";

/// Each iframe by its place in the page, with its address and whether its page is one that was
/// marked.
const PAGES: &str = "[...document.querySelectorAll('.board-frame iframe')].map((i, at) => [at, i.getAttribute('src'), i.contentWindow.drawnBefore === true])";

/// A change to a screen draws the frames that show it again, in both themes, and no other frame,
/// and the board keeps its pan, its zoom and its theme.
pub fn an_edited_screen_redraws_only_its_frames_and_keeps_the_view(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.click_text(".site-switch__option", "Dark");
    board.press("-");
    board.loaded();
    let middle = board.middle();
    board.wheel(middle, 30.0, 20.0, Modifiers::NONE);
    board.eval::<Value>("window.beforeTheChange = true");
    let marked: Vec<usize> = board.eval(MARK);
    let (view, zoom) = (board.canvas(), board.zoom());

    board.site.edit(NOTES, OLD_TITLE, NEW_TITLE);
    board.wait(
        "both frames of the screen to show the new title",
        &showing("month-notes.html", "Notes of March"),
    );

    let pages: Vec<(usize, String, bool)> = board.eval(PAGES);
    let others = pages
        .iter()
        .filter(|(at, src, _)| src.contains("month-empty") && marked.contains(at))
        .count();
    assert!(others > 0, "the other screen had a page: {pages:?}");
    for (at, src, kept) in &pages {
        if src.contains("month-notes") {
            assert!(!kept, "frame {at} was drawn again ({src})");
        } else {
            assert_eq!(
                *kept,
                marked.contains(at),
                "frame {at} was left alone ({src})"
            );
        }
    }
    let kept: bool = board.eval("window.beforeTheChange === true");
    assert!(kept, "the board did not reload");
    let (now, now_zoom) = (board.canvas(), board.zoom());
    assert!(
        now.same(&view) && now_zoom == zoom,
        "pan and zoom stay: {view:?} at {zoom}, then {now:?} at {now_zoom}"
    );
    let dark: bool = board.eval("document.getElementById('theme-dark').checked");
    assert!(dark, "the theme stays");
    let pinned: bool = board.eval(
        "[...document.querySelectorAll('.board-frame iframe')].every((i) => i.getAttribute('src').endsWith('#pin-' + i.dataset.pin))",
    );
    assert!(pinned, "each frame keeps its theme pin");

    board.click_text(".site-switch__option", "Light");
    board.wait(
        "the light frames to show the new title too",
        &showing("month-notes.html", "Notes of March"),
    );
}

/// A change that the server announces before the board listens, as one made while the board and its
/// frames load, is drawn as soon as the board listens, and the board does not reload. Another
/// window of the site holds the lock that the board waits for before it opens its stream, so the
/// change comes first, as it does when the lock or the connection is slow.
pub fn a_change_announced_before_the_board_listens_is_drawn_when_it_listens(browser: &Browser) {
    let site = Site::example();
    let mut holder = browser.page().unwrap();
    let file = site.url("almanac/tokens.css");
    holder.navigate(&file).unwrap();
    let opened = format!(
        "location.href === {} && document.readyState === 'complete'",
        js(&file)
    );
    holder
        .wait_for("a file with no script to open", &opened, WAIT)
        .unwrap();
    holder
        .eval("navigator.locks.request('unbuilt:stream', () => new Promise(() => {})) && true")
        .unwrap();
    holder
        .wait_for(
            "the window to hold the lock of the stream",
            &lock("held"),
            WAIT,
        )
        .unwrap();

    let mut board = Board::open(browser, site, MONTH);
    board.loaded();
    board.wait("the board to wait for the lock", &lock("pending"));
    board.eval::<Value>("window.beforeTheChange = true");
    let mut changes = board.site.changes();
    board.site.edit(NOTES, OLD_TITLE, NEW_TITLE);
    assert_eq!(changes.paths(), [NOTES], "the change was announced");

    drop(holder);
    board.wait(
        "both frames of the screen to show the new title",
        &showing("month-notes.html", "Notes of March"),
    );
    let kept: bool = board.eval("window.beforeTheChange === true");
    assert!(kept, "the board did not reload");
}

/// Holds when a window of the site has the lock of the stream in `state`, `held` or `pending`.
fn lock(state: &str) -> String {
    format!(
        "navigator.locks.query().then((q) => q.{state}.some((l) => l.name === 'unbuilt:stream'))"
    )
}

/// A form that is open keeps its text and its place while the screen under it is drawn again, and
/// saves what was typed before and after.
pub fn an_edit_keeps_the_draft_of_an_open_form(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.press("c");
    let link = board.in_screen_nth(0, "a.al-day__action", 3);
    board.click(link.center());
    board.type_text("Half a thought");

    board.site.edit(NOTES, OLD_TITLE, NEW_TITLE);
    board.wait(
        "both frames of the screen to show the new title",
        &showing("month-notes.html", "Notes of March"),
    );
    let (value, focused): (String, bool) = board.eval(
        "[document.querySelector('.board-composer textarea')?.value ?? '(the form is gone)', document.activeElement?.matches('.board-composer textarea') === true]",
    );
    assert_eq!(value, "Half a thought", "the draft is kept");
    assert!(focused, "and the form still has the focus");

    board.type_text(" and the rest");
    board.press_with("Enter", Modifiers::command());
    let saved = eventually("the comment to be saved", || {
        board.site.comments("month").into_iter().next()
    });
    assert_eq!(saved["text"], "Half a thought and the rest", "{saved}");
}

/// A change to a stylesheet that a screen links shows in the frames, and a change to the board's own
/// stylesheet shows on the board, and the board does not reload for either.
pub fn an_edited_stylesheet_shows_without_a_reload(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.eval::<Value>("window.beforeTheChange = true");

    board.site.append(
        "almanac/screens/screen.css",
        "\nh1 { color: rgb(1, 2, 3) !important; }\n",
    );
    board.wait(
        "the frames to show the new color",
        "(() => { const f = [...document.querySelectorAll('.board-frame iframe')].filter((i) => i.offsetParent !== null && i.getAttribute('src').includes('month-notes.html')); return f.length === 2 && f.every((i) => { const h = i.contentDocument?.querySelector('h1'); return !!h && getComputedStyle(h).color === 'rgb(1, 2, 3)'; }); })()",
    );

    board.site.append(
        "almanac/board.css",
        "\n.board-toolbar { outline: 5px solid rgb(4, 5, 6); }\n",
    );
    board.wait(
        "the board to show its new stylesheet",
        "getComputedStyle(document.querySelector('.board-toolbar')).outlineColor === 'rgb(4, 5, 6)'",
    );
    let kept: bool = board.eval("window.beforeTheChange === true");
    assert!(kept, "the board did not reload");
}

/// A change to the board's own page reloads it, and it starts again from its address, at the top,
/// with the pan and the zoom lost.
pub fn an_edit_to_the_boards_own_page_reloads_the_page(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    let start = board.zoom();
    board.press("+");
    board.press("+");
    assert_ne!(board.zoom(), start);
    board.eval::<Value>("window.beforeTheChange = true");

    board.site.edit(
        MONTH,
        "<h1 class=\"ub-text-title-l\">Month</h1>",
        "<h1 class=\"ub-text-title-l\">Month of March</h1>",
    );
    board.wait(
        "the page to load again with its new title",
        "document.readyState === 'complete' && document.querySelector('.board-intro h1')?.textContent === 'Month of March' && window.beforeTheChange === undefined && !!document.querySelector('.board-toolbar__zoom')",
    );
    assert_eq!(board.zoom(), start, "the zoom is lost");
}

/// A change to `board.js` reloads the page, which then runs the new script.
pub fn an_edit_to_board_js_reloads_the_page(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.eval::<Value>("window.beforeTheChange = true");

    board.site.edit(
        "almanac/board.js",
        "\"use strict\";",
        "\"use strict\"; window.newScript = true;",
    );
    board.wait(
        "the page to load again with the new script",
        "window.newScript === true && window.beforeTheChange === undefined && !!document.querySelector('.board-toolbar')",
    );
}

/// A state added to the board's page shows after the reload, in the grid, and in the list of screens.
pub fn a_new_state_shows_after_the_reload_in_the_grid(browser: &Browser) {
    let mut three = String::new();
    let site = Site::with(|files| {
        files.write("almanac/screens/plain.html", &screen(200));
        files.write(
            "almanac/boards/grid.html",
            &states_board(files, "s", 2, None),
        );
        three = states_board(files, "s", 3, None);
    });
    let mut board = Board::open(browser, site, "almanac/boards/grid.html");
    let ids = "[...document.querySelectorAll('.board-flow')].map((s) => s.id)";
    assert_eq!(board.eval::<Vec<String>>(ids), ["s1", "s2"]);

    board.site.write("almanac/boards/grid.html", &three);
    board.wait(
        "the page to load again with three states",
        "document.querySelectorAll('.board-flow').length === 3 && !!document.querySelector('.board-toolbar__zoom')",
    );
    assert_eq!(board.eval::<Vec<String>>(ids), ["s1", "s2", "s3"]);
    let listed: Vec<String> = board
        .eval("[...document.querySelectorAll('.board-panel__flow')].map((b) => b.textContent)");
    assert_eq!(
        listed,
        ["s1", "s2", "s3"],
        "the list of screens has the new state"
    );
    let tops: Vec<f64> = board.eval(
        "[...document.querySelectorAll('.board-flow')].map((s) => s.getBoundingClientRect().y)",
    );
    assert!(
        tops.windows(2).all(|pair| (pair[0] - pair[1]).abs() <= 1.0),
        "three states fill one line of the grid: {tops:?}"
    );
}

/// With `--no-reload`, the server adds nothing to a page and announces nothing, and a board does not
/// follow a change: the change is on disk and in the file the server sends, and shows when the page
/// is loaded again.
pub fn with_no_reload_nothing_follows_a_change(browser: &Browser) {
    let mut board = Board::open(browser, Site::without_reload(|_| {}), MONTH);
    board.loaded();
    board.eval::<Value>("window.beforeTheChange = true");

    let announced: u16 = board.eval("fetch('/__changes').then((r) => r.status)");
    assert_eq!(announced, 404, "the server has no stream of changes");
    let script: bool =
        board.eval("[...document.scripts].some((s) => s.textContent.includes('unbuilt:change'))");
    assert!(!script, "the server added no script to the page");

    board.site.edit(NOTES, OLD_TITLE, NEW_TITLE);
    let sent: bool = board.eval(
        "fetch('../screens/month-notes.html', { cache: 'reload' }).then((r) => r.text()).then((t) => t.includes('Notes of March'))",
    );
    assert!(sent, "the server sends the file as it is now");
    let until = Instant::now() + Duration::from_millis(1500);
    while Instant::now() < until {
        let changed: bool = board.eval(
            "[...document.querySelectorAll('.board-frame iframe')].some((i) => i.contentDocument?.querySelector('h1')?.textContent === 'Notes of March')",
        );
        assert!(!changed, "a frame followed the change");
        let kept: bool = board.eval("window.beforeTheChange === true");
        assert!(kept, "the board reloaded");
        thread::sleep(Duration::from_millis(100));
    }

    board.eval::<Value>("location.reload()");
    board.wait(
        "the page that is loaded by hand to show the change",
        &showing("month-notes.html", "Notes of March"),
    );
}
