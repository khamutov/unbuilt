//! Review comments on a board, as a reviewer uses them: comment mode and the outline of the element
//! under the pointer, the form that a click opens, the line it adds to the comment file and the
//! element that line names, the pins, the list of comments and what each action in it writes, and
//! a comment file that changes under an open board.

use crate::browser::{Browser, Modifiers, Point};
use crate::support::{
    Board, Note, PIXEL, Rect, Site, StaticServer, TOWER_MIDDLE, eventually, tower,
};
use serde_json::{Value, json};

const MONTH: &str = "almanac/boards/month.html";
const FILE: &str = "almanac/comments/month.jsonl";
/// The Edit and Write links of the month screen, ten in all.
const ACTION: &str = "a.al-day__action";
const OUTLINE: &str = ".board-target";
const COMPOSER: &str = ".board-composer";
/// The field of the form that adds a comment.
const FIELD: &str = ".board-composer textarea";
/// The screen of the first state of the month board, and the frame of it that the tests use.
const NOTES: &str = "month-notes.html";

/// Whether comment mode is on, as the button and the board both say, which must agree.
fn commenting(board: &mut Board) -> bool {
    let pressed: bool = board.eval(
        "document.querySelector('.board-toolbar__button[aria-pressed]').getAttribute('aria-pressed') === 'true'",
    );
    let marked: bool = board.eval("document.querySelector('.board').dataset.mode === 'comment'");
    assert_eq!(pressed, marked, "the Comment button and the board agree");
    pressed
}

fn composer_open(board: &mut Board) -> bool {
    board.eval(&format!("!!document.querySelector({COMPOSER:?})"))
}

/// Clicks `at` in comment mode, and waits until the form that opens has the focus.
fn open_composer(board: &mut Board, at: Point) {
    board.click(at);
    board.wait(
        "the form of a new comment to take the focus",
        &format!("document.activeElement?.matches({FIELD:?})"),
    );
}

fn save(board: &mut Board, text: &str) {
    board.type_text(text);
    board.press_with("Enter", Modifiers::command());
}

/// The comment file once it holds `count` lines.
fn lines(board: &Board, count: usize) -> Vec<Value> {
    eventually(&format!("the comment file to hold {count} lines"), || {
        let lines = board.site.comments("month");
        (lines.len() == count).then_some(lines)
    })
}

/// The line (from 1) and the column (from 1) where the `nth` match of `needle` starts in `text`.
fn start_of(text: &str, needle: &str, nth: usize) -> (usize, usize) {
    let at = text.match_indices(needle).nth(nth).unwrap().0;
    let line = text[..at].matches('\n').count() + 1;
    let column = at - text[..at].rfind('\n').map_or(0, |n| n + 1) + 1;
    (line, column)
}

/// The box of the outline under the pointer, which must be there.
fn outline(board: &mut Board) -> Rect {
    board
        .shown(OUTLINE)
        .unwrap_or_else(|| panic!("no outline is drawn"))
}

/// How far a click may land from where it was aimed, in the screen's own pixels: a click is a whole
/// number of screen pixels, and a pixel of the board is more of them than that when it is zoomed out.
fn near(board: &mut Board, a: f64, b: f64) -> bool {
    (a - b).abs() <= PIXEL / board.scale() + PIXEL
}

/// The Comment button and the key `C` turn comment mode on, and they and Esc turn it off. Outside
/// it, a click on a screen opens no form and adds no comment.
pub fn the_button_and_the_key_c_enter_comment_mode_and_esc_leaves_it(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.note_requests();
    assert!(
        !commenting(&mut board),
        "the board opens outside comment mode"
    );

    board.click_text(".board-toolbar__button", "Comment");
    assert!(commenting(&mut board), "the button turns it on");
    board.click_text(".board-toolbar__button", "Comment");
    assert!(!commenting(&mut board), "the button turns it off");

    board.press("c");
    assert!(commenting(&mut board), "the key c turns it on");
    board.press("Escape");
    assert!(!commenting(&mut board), "Esc turns it off");
    board.press("C");
    assert!(commenting(&mut board), "the key C turns it on");
    board.press("c");
    assert!(!commenting(&mut board), "the key c turns it off");

    let link = board.in_screen_nth(0, ACTION, 3);
    board.click(link.center());
    assert!(
        !composer_open(&mut board),
        "outside comment mode a click opens no form"
    );
    let comments: Vec<_> = board
        .writes()
        .into_iter()
        .filter(|sent| sent.path.starts_with("/__comments/"))
        .collect();
    assert!(comments.is_empty(), "no comment was sent: {comments:?}");
    assert!(
        board.site.read(FILE).is_none(),
        "no comment file was written"
    );
}

/// In comment mode the board draws a box on the element under the pointer, and it is that
/// element's own box, whichever frame, element and theme the pointer is over.
pub fn the_outline_sits_on_the_element_under_the_pointer(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    let link = board.in_screen_nth(0, ACTION, 3);
    board.hover(link.center());
    assert!(
        board.shown(OUTLINE).is_none(),
        "outside comment mode the pointer outlines nothing"
    );
    board.press("c");

    let light = vec![(0, ACTION, 3), (0, "h1", 0), (1, ACTION, 6), (1, "h1", 0)];
    for (theme, cases) in [("Light", light), ("Dark", vec![(1, ACTION, 6)])] {
        board.click_text(".site-switch__option", theme);
        board.loaded();
        for (frame, selector, nth) in cases {
            let element = board.in_screen_nth(frame, selector, nth);
            board.hover(element.center());
            let boxed = board.shown(OUTLINE).unwrap_or_else(|| {
                panic!(
                    "{theme}: no outline over {selector} number {nth} of frame {frame}, {element:?}"
                )
            });
            assert!(
                boxed.same(&element),
                "{theme}: the outline {boxed:?} is the box of {selector} number {nth} of frame {frame}, {element:?}"
            );
        }
    }
}

/// The outline stays on the element while the board zooms and pans under the pointer.
pub fn the_outline_follows_a_zoom_and_a_pan(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    let link = board.in_screen_nth(0, ACTION, 3);
    let at = link.center();
    board.hover(at);
    board.press("c");
    assert!(
        outline(&mut board).same(&link),
        "the outline starts on the link"
    );

    for _ in 0..2 {
        board.wheel(at, 0.0, -100.0, Modifiers::CTRL);
    }
    let zoomed = board.in_screen_nth(0, ACTION, 3);
    assert!(
        zoomed.width > link.width * 1.4,
        "the link is larger: {link:?} then {zoomed:?}"
    );
    let boxed = outline(&mut board);
    assert!(
        boxed.same(&zoomed),
        "after a zoom {boxed:?} is on the link {zoomed:?}"
    );

    board.wheel(at, 6.0, 3.0, Modifiers::NONE);
    let panned = board.in_screen_nth(0, ACTION, 3);
    assert!(
        (zoomed.x - panned.x - 6.0).abs() <= PIXEL,
        "the board moved: {zoomed:?} then {panned:?}"
    );
    let boxed = outline(&mut board);
    assert!(
        boxed.same(&panned),
        "after a pan {boxed:?} is on the link {panned:?}"
    );
}

/// The outline goes when the pointer leaves the screens, for the toolbar, the ground or the rest of
/// the page, and when Esc leaves comment mode. It adds nothing to the screen's document, then or
/// after.
pub fn the_outline_hides_and_leaves_no_trace_in_the_screen(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    let documents = "[...document.querySelectorAll('.board-frame')].slice(0, 2).map((f) => [...f.querySelectorAll('iframe')].find((i) => i.offsetParent !== null).contentDocument.documentElement.outerHTML).join('<!-- next -->')";
    let before: String = board.eval(documents);
    let link = board.in_screen_nth(0, ACTION, 3);
    board.hover(link.center());
    board.press("c");
    outline(&mut board);
    let during: String = board.eval(documents);
    assert_eq!(
        during, before,
        "the outline is no part of the screen's page"
    );

    let bar = board.rect(".board-toolbar").center();
    let ground = board.ground();
    let header = Point { x: 700.0, y: 10.0 };
    for (what, away) in [
        ("the toolbar", bar),
        ("the ground", ground),
        ("the page's header", header),
    ] {
        board.hover(link.center());
        outline(&mut board);
        board.hover(away);
        assert!(board.shown(OUTLINE).is_none(), "the outline goes at {what}");
    }

    board.hover(link.center());
    outline(&mut board);
    board.press("Escape");
    assert!(!commenting(&mut board));
    assert!(
        board.shown(OUTLINE).is_none(),
        "Esc leaves comment mode and the outline with it, though the pointer has not moved"
    );
    let after: String = board.eval(documents);
    assert_eq!(after, before, "nothing of it is left in the screen's page");
}

/// A click on an element opens a form there, with the element named and a dashed pin on the place.
/// Esc drops the draft and leaves nothing in the file, and a second Esc leaves comment mode.
pub fn a_click_opens_the_form_and_esc_drops_the_draft(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.note_requests();
    board.press("c");
    let link = board.in_screen_nth(0, ACTION, 3);
    open_composer(&mut board, link.center());

    let words: String = board.eval("document.querySelector('.board-composer__where').textContent");
    assert_eq!(words, "month-notes.html, 1280 pixels, light");
    let target: String =
        board.eval("document.querySelector('.board-composer__target').textContent");
    assert_eq!(target, "a.al-day__action \"Write\"");
    let pin: Rect = board.rect(".board-pin--draft");
    assert!(
        (pin.x - link.center().x).abs() <= PIXEL && (pin.bottom() - link.center().y).abs() <= PIXEL,
        "the draft pin's tip is at the click: {pin:?}, {link:?}"
    );

    board.type_text("A draft that is dropped");
    board.press("Escape");
    assert!(!composer_open(&mut board), "Esc drops the form");
    let pins: usize = board.eval("document.querySelectorAll('.board-pin').length");
    assert_eq!(pins, 0, "and its draft pin");
    assert!(
        commenting(&mut board),
        "the first Esc leaves comment mode on"
    );
    board.press("Escape");
    assert!(!commenting(&mut board), "the second Esc leaves it");

    let comments: Vec<_> = board
        .writes()
        .into_iter()
        .filter(|sent| sent.path.starts_with("/__comments/"))
        .collect();
    assert!(comments.is_empty(), "nothing was sent: {comments:?}");
    assert!(
        board.site.read(FILE).is_none(),
        "the draft was never written"
    );
}

/// A comment with no text is not saved: the form says so, stays open, and nothing is sent, also for
/// a text of white space.
pub fn an_empty_comment_is_not_saved(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.note_requests();
    board.press("c");
    let link = board.in_screen_nth(0, ACTION, 3);
    open_composer(&mut board, link.center());

    for typed in ["", "   "] {
        board.type_text(typed);
        board.press_with("Enter", Modifiers::command());
        let said: String =
            board.eval("(() => { const e = document.querySelector('.board-form__error'); return e.hidden ? '' : e.textContent; })()");
        assert_eq!(said, "Write something first.", "after {typed:?}");
        assert!(composer_open(&mut board), "the form stays open");
    }
    let sent: Vec<_> = board.writes();
    assert!(sent.is_empty(), "nothing was sent: {sent:?}");
    assert!(board.site.read(FILE).is_none());
}

/// A saved comment is one line of the file, with the state, the screen, the width and the theme of
/// the frame, the point in the screen's own pixels, and the element that was clicked named so that
/// it can be found: the fourth of the ten links. `unbuilt comments list` then points at the line of
/// that link in the screen's markup.
pub fn a_saved_comment_names_the_element_that_was_clicked(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.press("c");
    let fourth = board.in_screen_nth(0, ACTION, 3);
    open_composer(&mut board, fourth.center());
    save(&mut board, "Make this Write link bigger");

    let saved = lines(&board, 1);
    let comment = &saved[0];
    for (key, want) in [
        ("id", json!(1)),
        ("status", json!("open")),
        ("flow", json!("month-notes")),
        ("screen", json!(NOTES)),
        ("width", json!(1280)),
        ("theme", json!("light")),
        ("target", json!(ACTION)),
        ("target_text", json!("Write")),
        ("target_nth", json!(4)),
        ("target_of", json!(10)),
        ("text", json!("Make this Write link bigger")),
        ("replies", json!([])),
    ] {
        assert_eq!(comment[key], want, "{key} of {comment}");
    }
    let own = board.in_page(0, ACTION, 3);
    let (x, y) = (
        comment["x"].as_f64().unwrap(),
        comment["y"].as_f64().unwrap(),
    );
    let (on_x, on_y) = (
        near(&mut board, x, own.center().x),
        near(&mut board, y, own.center().y),
    );
    assert!(
        on_x && on_y,
        "the point {x}, {y} is where the link is in its screen, {own:?}"
    );

    let ran = board.site.unbuilt(&["comments", "list", "DIR"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let source = board.site.read("almanac/screens/month-notes.html").unwrap();
    let (line, column) = start_of(&source, "<a class=\"al-day__action", 3);
    let root = board.site.root();
    let want = format!(
        "  element at:  {}/almanac/screens/month-notes.html:{line}:{column}",
        root.display()
    );
    assert!(
        ran.out.lines().any(|row| row == want),
        "the listing names the fourth link, {want:?}:\n{}",
        ran.out
    );
    assert!(
        ran.out.contains("almanac/month  comment 1  open"),
        "{}",
        ran.out
    );
}

/// A comment on the phone frame in the dark theme is saved with that frame's width and theme, and
/// the element, the seventh of ten, whichever zoom the board has.
pub fn a_comment_on_the_phone_in_the_dark_theme_says_so(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.click_text(".site-switch__option", "Dark");
    board.press("0");
    board.loaded();
    board.press("c");
    let link = board.in_screen_nth(1, ACTION, 6);
    let free = board.free();
    assert!(
        free.holds(&link),
        "the link is in the window at 100%: {link:?} in {free:?}"
    );
    open_composer(&mut board, link.center());
    save(&mut board, "Dark phone");

    let saved = lines(&board, 1);
    let comment = &saved[0];
    for (key, want) in [
        ("flow", json!("month-notes")),
        ("screen", json!(NOTES)),
        ("width", json!(392)),
        ("theme", json!("dark")),
        ("target", json!(ACTION)),
        ("target_nth", json!(7)),
        ("target_of", json!(10)),
    ] {
        assert_eq!(comment[key], want, "{key} of {comment}");
    }
    let own = board.in_page(1, ACTION, 6);
    let (x, y) = (
        comment["x"].as_f64().unwrap(),
        comment["y"].as_f64().unwrap(),
    );
    let (on_x, on_y) = (
        near(&mut board, x, own.center().x),
        near(&mut board, y, own.center().y),
    );
    assert!(
        on_x && on_y,
        "the point {x}, {y} is where the link is in its screen, {own:?}"
    );
}

/// A click on a state's own text, outside its frames, is a comment on the board: no screen, width or
/// theme, and a point from the corner of the state in the layout's pixels. A click outside every
/// state opens no form.
pub fn a_click_outside_every_frame_comments_on_the_board(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.press("c");

    let ground = board.ground();
    board.click(ground);
    assert!(
        !composer_open(&mut board),
        "the ground is no state, and takes no comment"
    );

    let title = board.rect("#month-notes h2").center();
    open_composer(&mut board, title);
    let words: String = board.eval("document.querySelector('.board-composer__where').textContent");
    assert_eq!(words, "On the board");
    save(&mut board, "Say more about the notes");

    let saved = lines(&board, 1);
    let comment = &saved[0];
    for (key, want) in [
        ("flow", json!("month-notes")),
        ("screen", Value::Null),
        ("width", Value::Null),
        ("theme", Value::Null),
        ("target", json!("h2#month-notes-title")),
        ("target_text", json!("A month with notes")),
        ("target_nth", Value::Null),
        ("target_of", Value::Null),
    ] {
        assert_eq!(comment[key], want, "{key} of {comment}");
    }
    let section: Rect = board.rect("#month-notes");
    let scale = board.scale();
    let want = Point {
        x: (title.x - section.x) / scale,
        y: (title.y - section.y) / scale,
    };
    let (x, y) = (
        comment["x"].as_f64().unwrap(),
        comment["y"].as_f64().unwrap(),
    );
    let (on_x, on_y) = (near(&mut board, x, want.x), near(&mut board, y, want.y));
    assert!(
        on_x && on_y,
        "the point {x}, {y} is measured from the corner of the state, {want:?}"
    );
}

/// The month board with one open comment, number 1, on the wide frame in the light theme.
fn one_comment() -> Site {
    Site::with(|files| {
        files.write(
            FILE,
            &Note {
                id: 1,
                status: "open",
                flow: "month-notes",
                on: Some((NOTES, 1280, "light")),
                at: (200, 120),
                element: Some((ACTION, "Edit", 1, 10)),
                text: "Make the link bigger",
            }
            .line(),
        );
    })
}

/// The tip of the pin that has `class`, which is its bottom left corner.
fn tip(board: &mut Board, pin: &str) -> Point {
    let rect = board.rect(pin);
    Point {
        x: rect.x,
        y: rect.bottom(),
    }
}

/// Where the point `at` of the screen in the frame `frame` is on the screen.
fn on_screen(board: &mut Board, frame: usize, at: (f64, f64)) -> Point {
    let window = board.window_of(frame);
    let scale = board.scale();
    Point {
        x: window.x + at.0 * scale,
        y: window.y + at.1 * scale,
    }
}

/// A pin is drawn at its point and keeps its size at every zoom, also after the board is panned.
pub fn a_pin_sits_on_its_point_at_every_zoom_and_after_a_pan(browser: &Browser) {
    let mut board = Board::open(browser, one_comment(), MONTH);
    board.loaded();
    board.drawn();
    const PIN: &str = ".board-pin--open";
    let mut size = None;
    let mut look = |board: &mut Board, when: &str| {
        let pin = board.rect(PIN);
        let want = on_screen(board, 0, (200.0, 120.0));
        let at = tip(board, PIN);
        assert!(
            (at.x - want.x).abs() <= PIXEL && (at.y - want.y).abs() <= PIXEL,
            "{when}: the pin's tip is at {at:?}, the point is at {want:?}"
        );
        let own = (pin.width, pin.height);
        assert_eq!(
            *size.get_or_insert(own),
            own,
            "{when}: the pin keeps its size"
        );
    };
    look(&mut board, "at the start");
    for key in ["0", "+", "-", "-", "-", "-", "1"] {
        board.press(key);
        let zoom = board.zoom();
        look(&mut board, &format!("at {zoom} after {key}"));
    }
    let at = board.rect(".board-frame__stage").center();
    board.wheel(at, 0.0, -100.0, Modifiers::CTRL);
    look(&mut board, "after a zoom about the pointer");
    board.drag(
        at,
        Point {
            x: at.x + 130.0,
            y: at.y + 70.0,
        },
    );
    look(&mut board, "after a drag");
    board.wheel(at, 60.0, 90.0, Modifiers::NONE);
    look(&mut board, "after a wheel");
}

/// A pin is on its element when a frame above it grows and moves the layout under the view.
pub fn a_pin_stays_on_its_element_when_a_frame_above_it_grows(browser: &Browser) {
    let site = Site::with(|files| {
        tower(files);
        files.write(
            "almanac/comments/tower.jsonl",
            &Note {
                id: 1,
                status: "open",
                flow: "bottom",
                on: Some(("bottom.html", 640, "light")),
                at: (100, 70),
                element: Some(("#marker", "Marker", 1, 1)),
                text: "On the marker",
            }
            .line(),
        );
    });
    let mut board = Board::open(browser, site, "almanac/boards/tower.html");
    board.click_text(".board-panel__flow", "bottom");
    board.wait_in_view("#bottom");
    board.loaded();
    const PIN: &str = ".board-pin--open";
    let marker = |board: &mut Board| board.in_screen(2, "#marker");
    let on_it = |board: &mut Board, when: &str| {
        let (at, marker) = (tip(board, PIN), marker(board));
        assert!(
            at.x >= marker.x - PIXEL
                && at.x <= marker.right() + PIXEL
                && at.y >= marker.y - PIXEL
                && at.y <= marker.bottom() + PIXEL,
            "{when}: the pin's tip {at:?} is on the marker {marker:?}"
        );
    };
    on_it(&mut board, "at the start");

    board.click_text(".board-panel__flow", "top");
    board.wait_in_view("#top");
    let before = marker(&mut board);
    on_it(&mut board, "with the view on the top state");

    board
        .site
        .edit(TOWER_MIDDLE, "height: 100px", "height: 900px");
    let grown = "document.querySelector('#middle iframe[data-pin=light]').offsetHeight";
    board.wait(
        "the middle frame to grow to its new page",
        &format!("{grown} >= 900"),
    );
    board.drawn();
    let after = marker(&mut board);
    assert!(
        after.y >= before.y + 500.0,
        "the bottom state moved down the board: {before:?} then {after:?}"
    );
    on_it(&mut board, "after the frame above grew");

    // The first growth was a page drawn again, which ends in a tick of its own. A frame whose size
    // changes with no load and no input has nothing but its own size to say so.
    board.eval::<Value>(
        "document.querySelector('#middle iframe[data-pin=light]').style.height = '1500px'",
    );
    board.drawn();
    let later = marker(&mut board);
    assert!(
        later.y >= after.y + 500.0,
        "the bottom state moved down again: {after:?} then {later:?}"
    );
    on_it(&mut board, "after a script made the frame above taller");
}

/// An address that ends in `#comment-2` opens the board at that comment: its pin is marked and in
/// the window, its entry is open in the list, and the address stays.
pub fn an_address_with_a_comment_opens_the_board_at_that_pin(browser: &Browser) {
    let site = Site::with(|files| {
        let notes: String = [
            ("month-notes", NOTES, "First", (100, 100)),
            (
                "month-empty",
                "month-empty.html",
                "Second, on the other state",
                (300, 200),
            ),
            ("month-notes", NOTES, "Third", (500, 300)),
        ]
        .iter()
        .zip(1..)
        .map(|((flow, screen, text, at), id)| {
            Note {
                id,
                status: "open",
                flow,
                on: Some((screen, 1280, "light")),
                at: *at,
                element: None,
                text,
            }
            .line()
        })
        .collect();
        files.write(FILE, &notes);
    });
    let mut board = Board::open(browser, site, &format!("{MONTH}#comment-2"));

    let pin = board.wait_in_view(".board-pin[data-selected=true]");
    let selected: Vec<String> = board.eval(
        "[...document.querySelectorAll('.board-pin[data-selected=true]')].map((p) => p.textContent)",
    );
    assert_eq!(
        selected,
        ["2"],
        "the pin of comment 2 is marked, at {pin:?}"
    );
    let open: Vec<String> = board.eval(
        "[...document.querySelectorAll('.board-comment[aria-current=true] .board-comment__num')].map((e) => e.textContent)",
    );
    assert_eq!(open, ["2"], "its entry is open");
    let listed: String = board
        .eval("document.querySelector('.board-comments__toggle').getAttribute('aria-expanded')");
    assert_eq!(listed, "true", "the list of comments is open");
    assert_eq!(board.address(), "#comment-2");
    let at = tip(&mut board, ".board-pin[data-selected=true]");
    let want = on_screen(&mut board, 2, (300.0, 200.0));
    assert!(
        (at.x - want.x).abs() <= PIXEL && (at.y - want.y).abs() <= PIXEL,
        "the pin is on its point of the second state: {at:?}, {want:?}"
    );
}

/// The field of the form that the open entry of the list of comments holds.
const ENTRY_FIELD: &str = ".board-comment .board-form__text";

/// The numbers of the entries that the list shows, in order.
fn listed(board: &mut Board) -> Vec<String> {
    board.eval(
        "[...document.querySelectorAll('.board-comments__list .board-comment__num')].map((e) => e.textContent)",
    )
}

/// The number that the head of the list gives for the open comments.
fn open_count(board: &mut Board) -> String {
    board.eval("document.querySelector('.board-comments__count').textContent")
}

/// Clicks the head of the entry of comment `id`, which opens it.
fn open_entry(board: &mut Board, id: u32) {
    board.click_on(&format!(
        "[...document.querySelectorAll('.board-comment')].find((e) => e.querySelector('.board-comment__num').textContent === '{id}')?.querySelector('.board-comment__head')"
    ));
}

/// Clicks an action of the open entry, and waits until the form it opens has the focus.
fn act(board: &mut Board, action: &str) {
    board.click_text(".board-comment__action", action);
    board.wait(
        &format!("the field of {action} to take the focus"),
        &format!("document.activeElement?.matches({ENTRY_FIELD:?})"),
    );
}

/// The first comment of the file once `ready` holds for it.
fn first_where(board: &Board, what: &str, ready: impl Fn(&Value) -> bool) -> Value {
    eventually(what, || {
        board
            .site
            .comments("month")
            .into_iter()
            .next()
            .filter(|comment| ready(comment))
    })
}

/// Three comments: 1 and 2 are open, 1 on a frame and 2 on the board, and 3 is resolved.
fn three_comments() -> Site {
    Site::with(|files| {
        let note = |id, status, on, at, text| Note {
            id,
            status,
            flow: "month-notes",
            on,
            at,
            element: None,
            text,
        };
        let notes = [
            note(
                1,
                "open",
                Some((NOTES, 1280, "light")),
                (200, 120),
                "On the frame",
            ),
            note(2, "open", None, (40, 30), "On the board"),
            note(
                3,
                "resolved",
                Some((NOTES, 392, "dark")),
                (50, 60),
                "Answered",
            ),
        ];
        files.write(FILE, &notes.iter().map(Note::line).collect::<String>());
    })
}

/// The head of the list counts the open comments, and the filters show the open ones, the resolved
/// ones or all, each entry saying where its comment is.
pub fn the_list_counts_open_comments_and_filters_them(browser: &Browser) {
    let mut board = Board::open(browser, three_comments(), MONTH);
    assert_eq!(open_count(&mut board), "2");
    let label: String =
        board.eval("document.querySelector('.board-comments__toggle').getAttribute('aria-label')");
    assert_eq!(label, "Comments, 2 open");
    assert_eq!(listed(&mut board), ["1", "2"], "the list starts at Open");

    board.click_text(".board-comments__filter", "Resolved");
    assert_eq!(listed(&mut board), ["3"]);
    let meta: Vec<String> = board
        .eval("[...document.querySelectorAll('.board-comment__meta')].map((e) => e.textContent)");
    assert_eq!(meta, ["month-notes.html, 392, dark, resolved"]);

    board.click_text(".board-comments__filter", "All");
    assert_eq!(listed(&mut board), ["1", "2", "3"]);
    let meta: Vec<String> = board
        .eval("[...document.querySelectorAll('.board-comment__meta')].map((e) => e.textContent)");
    assert_eq!(
        meta,
        [
            "month-notes.html, 1280, light",
            "On the board at 40, 30",
            "month-notes.html, 392, dark, resolved"
        ]
    );
    let pressed: Vec<String> = board.eval(
        "[...document.querySelectorAll('.board-comments__filter[aria-pressed=true]')].map((e) => e.textContent)",
    );
    assert_eq!(pressed, ["All"]);
    board.click_text(".board-comments__filter", "Open");
    assert_eq!(listed(&mut board), ["1", "2"]);
}

/// A reply is added to the comment in the file, by the reviewer, and shows under the comment.
pub fn a_reply_is_written_to_the_file(browser: &Browser) {
    let mut board = Board::open(browser, one_comment(), MONTH);
    open_entry(&mut board, 1);
    act(&mut board, "Reply");
    save(&mut board, "I will look at it");

    let comment = first_where(&board, "the file to hold the reply", |c| {
        c["replies"].as_array().is_some_and(|r| !r.is_empty())
    });
    let reply = &comment["replies"][0];
    assert_eq!(reply["by"], "reviewer", "{comment}");
    assert_eq!(reply["text"], "I will look at it", "{comment}");
    assert!(
        reply["at"].as_str().is_some_and(|at| at.ends_with('Z')),
        "{comment}"
    );
    assert_eq!(comment["status"], "open", "a reply does not resolve");
    board.wait(
        "the reply to show under the comment, and the form to close",
        "[...document.querySelectorAll('.board-reply__text')].some((e) => e.textContent === 'I will look at it') && !document.querySelector('.board-comment .board-form')",
    );
}

/// Resolve and Reopen change the status in the file, with the note as a reply when one is written,
/// and the count, the pin and the entry follow.
pub fn resolve_and_reopen_change_the_status_in_the_file(browser: &Browser) {
    let mut board = Board::open(browser, one_comment(), MONTH);
    open_entry(&mut board, 1);
    act(&mut board, "Resolve");
    save(&mut board, "Done in the next commit");

    let comment = first_where(&board, "the file to hold the comment as resolved", |c| {
        c["status"] == "resolved"
    });
    assert_eq!(
        comment["replies"][0]["text"], "Done in the next commit",
        "{comment}"
    );
    assert_eq!(comment["replies"][0]["by"], "reviewer", "{comment}");
    board.wait(
        "the count to drop and the pin to turn resolved",
        "document.querySelector('.board-comments__count').textContent === '0' && !!document.querySelector('.board-pin--resolved') && !document.querySelector('.board-pin--open')",
    );

    act(&mut board, "Reopen");
    board.press_with("Enter", Modifiers::command());
    let comment = first_where(&board, "the file to hold the comment as open", |c| {
        c["status"] == "open"
    });
    assert_eq!(
        comment["replies"].as_array().map(Vec::len),
        Some(1),
        "a reopen with no note adds no reply: {comment}"
    );
    board.wait(
        "the count to rise and the pin to turn open",
        "document.querySelector('.board-comments__count').textContent === '1' && !!document.querySelector('.board-pin--open') && !document.querySelector('.board-pin--resolved')",
    );
}

/// Edit starts from the text of the comment, and what is saved replaces it in the file.
pub fn an_edit_replaces_the_text_of_the_comment(browser: &Browser) {
    let mut board = Board::open(browser, one_comment(), MONTH);
    open_entry(&mut board, 1);
    act(&mut board, "Edit");
    let held: String = board.eval("document.activeElement.value");
    assert_eq!(
        held, "Make the link bigger",
        "the form holds the comment's text"
    );
    save(&mut board, " and blue");

    let comment = first_where(&board, "the file to hold the new text", |c| {
        c["text"] == "Make the link bigger and blue"
    });
    assert_eq!(comment["status"], "open", "{comment}");
    assert_eq!(
        comment["replies"],
        json!([]),
        "an edit is no reply: {comment}"
    );
    board.wait(
        "the entry to show the new text",
        "[...document.querySelectorAll('.board-comment__text')].some((e) => e.textContent === 'Make the link bigger and blue')",
    );
}

/// Delete asks first, and Keep it changes nothing. A delete removes the comment, and the file keeps
/// the number of the one that had the highest, so that it is not used again. When the file's last
/// comment is deleted the file goes.
pub fn a_delete_removes_the_comment_and_keeps_its_number(browser: &Browser) {
    let site = Site::with(|files| {
        let note = |id, text| Note {
            id,
            status: "open",
            flow: "month-notes",
            on: Some((NOTES, 1280, "light")),
            at: (100, 100),
            element: None,
            text,
        };
        let notes = [note(1, "The first"), note(2, "The second")];
        files.write(FILE, &notes.iter().map(Note::line).collect::<String>());
    });
    let mut board = Board::open(browser, site, MONTH);

    open_entry(&mut board, 2);
    board.click_text(".board-comment__action", "Delete");
    let asked: String = board.eval("document.querySelector('.board-form__confirm p').textContent");
    assert_eq!(asked, "Delete comment 2? It cannot be undone.");
    board.click_text(".board-form__cancel", "Keep it");
    assert_eq!(
        board.site.comments("month").len(),
        2,
        "Keep it deletes nothing"
    );
    assert_eq!(listed(&mut board), ["1", "2"]);

    board.click_text(".board-comment__action", "Delete");
    board.click_text(".board-form__confirm .board-form__save", "Delete");
    let file = eventually("the file to lose comment 2", || {
        let lines = board.site.comments("month");
        (lines.len() == 2 && lines[1]["id"].is_null()).then_some(lines)
    });
    assert_eq!(file[0]["id"], 1);
    assert_eq!(
        file[1],
        json!({ "deleted": 2 }),
        "the file keeps the number"
    );
    board.wait(
        "the list to lose its second entry",
        "document.querySelectorAll('.board-comment').length === 1",
    );

    open_entry(&mut board, 1);
    board.click_text(".board-comment__action", "Delete");
    board.click_text(".board-form__confirm .board-form__save", "Delete");
    eventually("the comment file to go with its last comment", || {
        board.site.read(FILE).is_none().then_some(())
    });
    board.wait(
        "the list to say there is none",
        "document.querySelector('.board-comments__empty').textContent === 'No comments yet.'",
    );
}

/// A comment whose state, or whose frame, is no longer on the board has no pin, and its entry says
/// that it lost its place and why.
pub fn a_comment_whose_frame_is_gone_is_listed_as_lost(browser: &Browser) {
    let site = Site::with(|files| {
        let notes = [
            Note {
                id: 1,
                status: "open",
                flow: "gone-state",
                on: Some((NOTES, 1280, "light")),
                at: (10, 10),
                element: None,
                text: "On a state that was removed",
            },
            Note {
                id: 2,
                status: "open",
                flow: "month-notes",
                on: Some((NOTES, 999, "light")),
                at: (10, 10),
                element: None,
                text: "On a window that was resized",
            },
            Note {
                id: 3,
                status: "open",
                flow: "month-notes",
                on: Some((NOTES, 1280, "light")),
                at: (10, 10),
                element: None,
                text: "Still on its frame",
            },
        ];
        files.write(FILE, &notes.iter().map(Note::line).collect::<String>());
    });
    let mut board = Board::open(browser, site, MONTH);
    let pins: Vec<String> =
        board.eval("[...document.querySelectorAll('.board-pin')].map((p) => p.textContent)");
    assert_eq!(
        pins,
        ["3"],
        "only the comment that is still on its frame has a pin"
    );
    assert_eq!(open_count(&mut board), "3", "a lost comment is still open");
    let meta: Vec<String> = board
        .eval("[...document.querySelectorAll('.board-comment__meta')].map((e) => e.textContent)");
    assert_eq!(
        meta,
        [
            "Lost its place",
            "Lost its place",
            "month-notes.html, 1280, light"
        ]
    );

    open_entry(&mut board, 1);
    let why: String = board.eval("document.querySelector('.board-comment__lost').textContent");
    assert_eq!(why, "The state gone-state is not on this board any more.");
    open_entry(&mut board, 2);
    let why: String = board.eval("document.querySelector('.board-comment__lost').textContent");
    assert_eq!(
        why,
        "month-notes.html at 999 pixels in the light theme is not in the state A month with notes any more."
    );
}

/// A pin shows with its frame, so the Theme switch hides the pins of the other theme, and the entry
/// of such a comment stays in the list. A click on that entry switches to its theme and shows the
/// pin.
pub fn a_pin_shows_with_its_frame_and_its_entry_switches_the_theme(browser: &Browser) {
    let site = Site::with(|files| {
        let note = |id, theme, text| Note {
            id,
            status: "open",
            flow: "month-notes",
            on: Some((NOTES, 1280, theme)),
            at: (200, 120),
            element: None,
            text,
        };
        let notes = [
            note(1, "light", "In the light"),
            note(2, "dark", "In the dark"),
        ];
        files.write(FILE, &notes.iter().map(Note::line).collect::<String>());
    });
    let mut board = Board::open(browser, site, MONTH);
    board.drawn();
    let shown = "[...document.querySelectorAll('.board-pin')].filter((p) => p.getBoundingClientRect().width > 0).map((p) => p.textContent)";
    let checked = "[...document.querySelectorAll('input[name=theme]')].filter((r) => r.checked).map((r) => r.id)";
    assert_eq!(
        board.eval::<Vec<String>>(shown),
        ["1"],
        "the light theme shows the light pin"
    );
    assert_eq!(listed(&mut board), ["1", "2"], "the list holds both");

    open_entry(&mut board, 2);
    board.wait(
        "the dark theme to show",
        "document.getElementById('theme-dark').checked",
    );
    assert_eq!(board.eval::<Vec<String>>(checked), ["theme-dark"]);
    assert_eq!(
        board.eval::<Vec<String>>(shown),
        ["2"],
        "the dark theme shows the dark pin"
    );
    let on_it = tip(&mut board, ".board-pin[data-selected=true]");
    let want = on_screen(&mut board, 0, (200.0, 120.0));
    assert!(
        (on_it.x - want.x).abs() <= PIXEL && (on_it.y - want.y).abs() <= PIXEL,
        "the dark pin is on its point: {on_it:?}, {want:?}"
    );
    assert_eq!(board.address(), "#comment-2");

    open_entry(&mut board, 1);
    board.wait(
        "the light theme to show",
        "document.getElementById('theme-light').checked",
    );
    assert_eq!(board.eval::<Vec<String>>(shown), ["1"]);
}

/// A comment file that changes on disk, as `unbuilt comments` or a commit changes it, shows on the
/// open board with no reload: a reply, a resolved comment and a new comment.
pub fn a_comment_file_that_changes_on_disk_shows_on_the_open_board(browser: &Browser) {
    let mut board = Board::open(browser, one_comment(), MONTH);
    board.loaded();
    board.eval::<Value>("window.beforeTheChange = true");
    open_entry(&mut board, 1);
    let view = board.canvas();

    let ran = board.site.unbuilt(&[
        "comments",
        "reply",
        "DIR",
        "almanac",
        "month",
        "1",
        "I made it bigger",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    board.wait(
        "the agent's reply to show",
        "[...document.querySelectorAll('.board-reply[data-by=agent] .board-reply__text')].some((e) => e.textContent === 'I made it bigger')",
    );

    let ran = board.site.unbuilt(&[
        "comments", "resolve", "DIR", "almanac", "month", "1", "--note", "Done",
    ]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    board.wait(
        "the comment to turn resolved",
        "document.querySelector('.board-comments__count').textContent === '0' && !!document.querySelector('.board-pin--resolved')",
    );
    board.site.append(
        FILE,
        &Note {
            id: 2,
            status: "open",
            flow: "month-notes",
            on: None,
            at: (30, 30),
            element: None,
            text: "A second comment from the commit",
        }
        .line(),
    );
    board.wait(
        "the second comment to show",
        "document.querySelector('.board-comments__count').textContent === '1' && document.querySelectorAll('.board-pin').length === 2",
    );
    let kept: bool = board.eval("window.beforeTheChange === true");
    assert!(kept, "the board did not reload");
    let now = board.canvas();
    assert!(now.same(&view), "the view stays: {view:?} and then {now:?}");
}

/// A board that no `unbuilt serve` serves cannot save. The Comment button is off and says why, the
/// list says that the comments are read-only and gives each entry only Copy link, the pins still
/// show, and neither a key nor a click tries to write.
pub fn a_board_on_a_static_server_cannot_save(browser: &Browser) {
    let site = one_comment();
    let server = StaticServer::serve(site.root());
    let mut board = Board::open_static(browser, site, &server, MONTH);
    board.loaded();
    board.note_requests();

    let (off, title, label): (bool, String, String) = board.eval(
        "(() => { const b = document.querySelector('.board-toolbar__button[aria-pressed]'); return [b.disabled, b.title, b.getAttribute('aria-label')]; })()",
    );
    assert!(off, "the Comment button is off");
    assert_eq!(title, "Comments cannot be added on this server");
    assert_eq!(label, title);
    let note: String = board.eval("document.querySelector('.board-comments__note').textContent");
    assert_eq!(
        note,
        "These comments are read-only here. Run `unbuilt serve` on this folder to add or change them."
    );
    assert_eq!(listed(&mut board), ["1"], "the entry shows");
    assert!(board.shown(".board-pin").is_some(), "the pin shows");
    open_entry(&mut board, 1);
    let actions: Vec<String> = board
        .eval("[...document.querySelectorAll('.board-comment__action')].map((b) => b.textContent)");
    assert_eq!(actions, ["Copy link"]);

    board.press("c");
    assert!(
        !commenting(&mut board),
        "the key does not turn comment mode on"
    );
    board.click_text(".board-toolbar__button", "Comment");
    assert!(!commenting(&mut board), "nor does the button");
    let link = board.in_screen_nth(0, ACTION, 3);
    board.click(link.center());
    assert!(!composer_open(&mut board), "a click opens no form");
    assert!(
        board.shown(".board-chosen").is_none(),
        "and selects nothing"
    );
    assert!(
        board.writes().is_empty(),
        "the board sent nothing: {:?}",
        board.writes()
    );
    assert_eq!(
        server.refused(),
        Vec::<String>::new(),
        "the server was asked for nothing"
    );
}
