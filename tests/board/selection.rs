//! The element a click selects: the box and the label on the element, what the server holds and
//! what `unbuilt selection` makes of it, what clears it, and what keeps it on its element while the
//! board moves, a theme is switched, a screen changes and other boards are open.

use crate::browser::{Browser, Modifiers, Point};
use crate::support::{Board, PIXEL, Rect, Site, TOWER_MIDDLE, eventually, tower};
use serde_json::{Value, json};
use std::rc::Rc;
use std::time::{Duration, Instant};

const MONTH: &str = "almanac/boards/month.html";
const SCREEN: &str = "almanac/screens/month-notes.html";
/// The Edit and Write links of the month screen, ten in all.
const ACTION: &str = "a.al-day__action";
const CHOSEN: &str = ".board-chosen";
const COMPOSER: &str = ".board-composer";

/// What the server holds when the fourth of the ten links of the wide frame in the light theme is
/// selected.
fn fourth_link() -> Value {
    json!({
        "product": "almanac", "board": "month", "flow": "month-notes", "screen": "month-notes.html",
        "width": 1280, "theme": "light", "target": ACTION, "target_text": "Write",
        "target_nth": 4, "target_of": 10,
    })
}

/// The selection once the server holds one.
fn held(site: &Site) -> Value {
    eventually("the server to hold a selection", || {
        let selection = site.selection();
        (!selection.is_null()).then_some(selection)
    })
}

/// Waits until the server holds none.
fn cleared(site: &Site) {
    eventually("the server to hold no selection", || {
        site.selection().is_null().then_some(())
    });
}

/// The box of the selected element on the board, which must be there.
fn chosen(board: &mut Board) -> Rect {
    board
        .shown(CHOSEN)
        .unwrap_or_else(|| panic!("no element is outlined as selected"))
}

/// Clicks the `nth` link of the wide frame, from 0, and waits until the server holds the selection.
fn select_link(board: &mut Board, nth: usize) -> Rect {
    let link = board.in_screen_nth(0, ACTION, nth);
    board.click(link.center());
    held(&board.site);
    link
}

/// A click on an element of a screen selects it, with no mode to enter: a box and a label with its
/// selector are drawn on the element, and the server holds the board, the state, the frame and the
/// element, as one that is the fourth of ten. A second click on the same element is told again.
pub fn a_click_selects_the_element_and_the_server_holds_it(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.note_requests();
    assert!(
        board.shown(CHOSEN).is_none(),
        "nothing is selected at the start"
    );
    let link = board.in_screen_nth(0, ACTION, 3);
    board.click(link.center());

    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&link),
        "the box {boxed:?} is the link's box {link:?}"
    );
    let label: String = board.eval("document.querySelector('.board-chosen__label').textContent");
    assert_eq!(label, ACTION);
    let above = board.rect(".board-chosen__label");
    assert!(
        above.bottom() <= boxed.y + PIXEL,
        "the label {above:?} is above the box {boxed:?}"
    );
    assert_eq!(held(&board.site), fourth_link());

    board.click(link.center());
    let sent = board.writes();
    let kinds: Vec<&str> = sent.iter().map(|w| w.method.as_str()).collect();
    assert_eq!(
        kinds,
        ["PUT", "PUT"],
        "a click on the selected element is told again"
    );
    for put in &sent {
        let body: Value = serde_json::from_str(put.body.as_deref().unwrap_or_default()).unwrap();
        assert_eq!(body, fourth_link(), "what the board told the server");
    }
}

/// `unbuilt selection` prints the file, the line and the markup of the element that was clicked.
pub fn unbuilt_selection_prints_the_element_that_was_clicked(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    select_link(&mut board, 3);

    let ran = board.site.unbuilt(&["selection", "DIR", "PORT"]);
    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    let source = board.site.read("almanac/screens/month-notes.html").unwrap();
    let at = source
        .match_indices("<a class=\"al-day__action")
        .nth(3)
        .unwrap()
        .0;
    let line = source[..at].matches('\n').count() + 1;
    let column = at - source[..at].rfind('\n').unwrap();
    let root = board.site.root();
    let root = root.display();
    assert_eq!(
        ran.out,
        format!(
            "almanac/month  selected element\n\
             \x20 board file:  {root}/almanac/boards/month.html\n\
             \x20 flow:        month-notes\n\
             \x20 screen file: {root}/{SCREEN}\n\
             \x20 frame:       1280 px wide, light theme\n\
             \x20 target:      a.al-day__action\n\
             \x20 target text: Write\n\
             \x20 which:       number 4 of the 10 elements that the target matches\n\
             \x20 element at:  {root}/{SCREEN}:{line}:{column}\n\
             \x20 markup:\n\
             \x20   <a class=\"al-day__action text-label-m\" href=\"#\" title=\"Not drawn yet\">Write</a>\n"
        )
    );
}

/// A press that moves the pointer 60 pixels is a drag, which pans the board and selects nothing. A
/// press that moves it 2 pixels is a click.
pub fn a_drag_does_not_select_and_a_shake_of_two_pixels_does(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.note_requests();
    let before = board.canvas();
    let link = board.in_screen_nth(0, ACTION, 3);
    let from = link.center();
    board.drag(
        from,
        Point {
            x: from.x + 60.0,
            y: from.y + 25.0,
        },
    );
    let after = board.canvas();
    assert!(
        (after.x - before.x - 60.0).abs() <= PIXEL,
        "the drag panned the board: {before:?} then {after:?}"
    );
    assert!(board.shown(CHOSEN).is_none(), "a drag selects nothing");
    assert!(
        board.writes().is_empty(),
        "and tells the server nothing: {:?}",
        board.writes()
    );

    let link = board.in_screen_nth(0, ACTION, 3);
    let from = link.center();
    board.drag(
        from,
        Point {
            x: from.x + 2.0,
            y: from.y + 1.0,
        },
    );
    let moved = board.canvas();
    assert!(moved.same(&after), "a shake of 2 pixels pans nothing");
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&link),
        "the link is selected: {boxed:?}, {link:?}"
    );
    assert_eq!(held(&board.site)["target_nth"], 4);
}

/// A click on the toolbar, on the list of screens or on the list of comments keeps the selection,
/// on the board and on the server.
pub fn a_click_on_the_toolbar_or_a_list_keeps_the_selection(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.note_requests();
    select_link(&mut board, 3);

    board.click_text(".board-toolbar__button", "+");
    board.click_text(".board-panel__flow", "A new month, no notes yet");
    board.click_on("[...document.querySelectorAll('.board-panel__frame')].find((row) => row.textContent.startsWith('Phone'))");
    board.click_on("document.querySelector('.board-comments__toggle')");
    board.click_on("document.querySelector('.board-comments__toggle')");
    board.press("0");
    chosen(&mut board);
    let sent: Vec<String> = board.writes().into_iter().map(|w| w.method).collect();
    assert_eq!(
        sent,
        ["PUT"],
        "no click of these told the server of a change"
    );
    assert_eq!(held(&board.site), fourth_link());
}

/// Esc clears the selection, and so does a click on the ground and one on the text of a state. Each
/// clears it on the server too.
pub fn esc_and_a_click_on_the_ground_clear_the_selection(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();

    select_link(&mut board, 3);
    board.press("Escape");
    assert!(board.shown(CHOSEN).is_none(), "Esc clears the box");
    cleared(&board.site);

    select_link(&mut board, 3);
    let ground = board.ground();
    board.click(ground);
    assert!(
        board.shown(CHOSEN).is_none(),
        "a click on the ground clears the box"
    );
    cleared(&board.site);

    select_link(&mut board, 3);
    let title = board.rect("#month-notes h2").center();
    board.click(title);
    assert!(
        board.shown(CHOSEN).is_none(),
        "a click on the text of a state clears the box"
    );
    cleared(&board.site);
}

/// Esc undoes one thing at a time: it drops an open form first, then leaves comment mode, and only
/// then clears the selection. A click in comment mode adds a comment and leaves the selection as it
/// was.
pub fn esc_clears_the_selection_after_the_form_and_comment_mode(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    let first = select_link(&mut board, 3);
    board.press("c");
    let other = board.in_screen_nth(0, ACTION, 6);
    board.click(other.center());
    let form =
        |board: &mut Board| board.eval::<bool>(&format!("!!document.querySelector({COMPOSER:?})"));
    assert!(form(&mut board), "a click in comment mode opens a form");
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&first),
        "and leaves the selection on the first link"
    );
    assert_eq!(held(&board.site), fourth_link());

    board.press("Escape");
    assert!(!form(&mut board), "the first Esc drops the form");
    chosen(&mut board);
    board.press("Escape");
    let on: bool = board.eval("document.querySelector('.board').dataset.mode === 'comment'");
    assert!(!on, "the second Esc leaves comment mode");
    chosen(&mut board);
    board.press("Escape");
    assert!(
        board.shown(CHOSEN).is_none(),
        "the third Esc clears the selection"
    );
    cleared(&board.site);
}

/// The box stays on the element through a zoom, a pan by the wheel and by a drag, and the zoom keys.
pub fn the_box_follows_the_element_through_the_view(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    let link = select_link(&mut board, 3);
    let at = link.center();

    for _ in 0..2 {
        board.wheel(at, 0.0, -100.0, Modifiers::CTRL);
    }
    let zoomed = board.in_screen_nth(0, ACTION, 3);
    assert!(
        zoomed.width > link.width * 1.4,
        "the link is larger: {link:?} then {zoomed:?}"
    );
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&zoomed),
        "after a zoom {boxed:?} is on {zoomed:?}"
    );

    board.wheel(at, 90.0, 40.0, Modifiers::NONE);
    let panned = board.in_screen_nth(0, ACTION, 3);
    assert!(
        (zoomed.x - panned.x - 90.0).abs() <= PIXEL,
        "the wheel moved the board"
    );
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&panned),
        "after a wheel {boxed:?} is on {panned:?}"
    );

    let from = panned.center();
    board.drag(
        from,
        Point {
            x: from.x - 70.0,
            y: from.y - 20.0,
        },
    );
    let dragged = board.in_screen_nth(0, ACTION, 3);
    assert!(
        (panned.x - dragged.x - 70.0).abs() <= PIXEL,
        "the drag moved the board"
    );
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&dragged),
        "after a drag {boxed:?} is on {dragged:?}"
    );

    board.press("-");
    let smaller = board.in_screen_nth(0, ACTION, 3);
    assert!(smaller.width < dragged.width, "the key zoomed out");
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&smaller),
        "after a key {boxed:?} is on {smaller:?}"
    );
}

/// When a frame above the selected element grows, the layout under the view moves, and the box
/// goes with the element.
pub fn the_box_stays_on_its_element_when_a_frame_above_grows(browser: &Browser) {
    let mut board = Board::open(browser, Site::with(tower), "almanac/boards/tower.html");
    board.click_text(".board-panel__flow", "bottom");
    board.wait_in_view("#bottom");
    board.loaded();
    let marker = board.in_screen(2, "#marker");
    board.click(marker.center());
    held(&board.site);
    assert!(
        chosen(&mut board).same(&marker),
        "the box starts on the marker"
    );

    board.click_text(".board-panel__flow", "top");
    board.wait_in_view("#top");
    let before = board.in_screen(2, "#marker");
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&before),
        "the view moved: {boxed:?} is on {before:?}"
    );

    board
        .site
        .edit(TOWER_MIDDLE, "height: 100px", "height: 900px");
    let grown = "document.querySelector('#middle iframe[data-pin=light]').offsetHeight";
    board.wait(
        "the middle frame to grow to its new page",
        &format!("{grown} >= 900"),
    );
    board.drawn();
    let after = board.in_screen(2, "#marker");
    assert!(
        after.y >= before.y + 500.0,
        "the marker moved down: {before:?} then {after:?}"
    );
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&after),
        "the box went with it: {boxed:?} is on {after:?}"
    );

    // The first growth was a page drawn again, which ends in a tick of its own. A frame whose size
    // changes with no load and no input has nothing but its own size to say so.
    board.eval::<Value>(
        "document.querySelector('#middle iframe[data-pin=light]').style.height = '1500px'",
    );
    board.drawn();
    let later = board.in_screen(2, "#marker");
    assert!(
        later.y >= after.y + 500.0,
        "the marker moved down again: {after:?} then {later:?}"
    );
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&later),
        "the box went with it again: {boxed:?} is on {later:?}"
    );
}

/// The Theme switch moves the selection to the same element in the other theme's frame, and the
/// server is told the theme.
pub fn the_selection_moves_to_the_other_theme(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    select_link(&mut board, 3);

    for (switch, theme) in [("Dark", "dark"), ("Light", "light")] {
        board.click_text(".site-switch__option", switch);
        board.wait(
            &format!("the box to stand on the element of the {theme} frame"),
            &format!(
                "(() => {{ const box = document.querySelector('.board-chosen'); const f = document.querySelector('.board-frame'); const i = f.querySelector('iframe[data-pin={theme}]'); return !box.hidden && i.offsetParent !== null && i.contentDocument?.readyState === 'complete'; }})()"
            ),
        );
        let selection = eventually(&format!("the server to hold the {theme} theme"), || {
            let selection = board.site.selection();
            (selection["theme"] == theme).then_some(selection)
        });
        assert_eq!(selection["target_nth"], 4, "{selection}");
        assert_eq!(selection["target_text"], "Write", "{selection}");
        let link = board.in_screen_nth(0, ACTION, 3);
        let boxed = chosen(&mut board);
        assert!(
            boxed.same(&link),
            "{theme}: the box {boxed:?} is on the link {link:?}"
        );
    }
}

/// A change to the screen that puts one more match before the element keeps it selected, in its new
/// place among the matches, on the board and on the server.
pub fn an_element_that_moved_keeps_the_selection_in_its_new_place(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    select_link(&mut board, 3);
    board.site.edit(
        "almanac/screens/month-notes.html",
        "<a class=\"al-day__action text-label-m\" href=\"day-open.html\">Edit</a>",
        "<a class=\"al-day__action text-label-m\" href=\"#\">New</a><a class=\"al-day__action text-label-m\" href=\"day-open.html\">Edit</a>",
    );

    let now = eventually("the server to hold the element at its new place", || {
        let selection = board.site.selection();
        (selection["target_nth"] == 5).then_some(selection)
    });
    assert_eq!(now["target_of"], 11, "{now}");
    assert_eq!(now["target_text"], "Write", "{now}");
    board.drawn();
    let link = board.in_screen_nth(0, ACTION, 4);
    let boxed = chosen(&mut board);
    assert!(
        boxed.same(&link),
        "the box {boxed:?} is on the fifth link {link:?}"
    );
}

/// A change that takes the element out of the screen ends the selection, on the board and on the
/// server.
pub fn an_element_that_is_gone_drops_the_selection(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    select_link(&mut board, 3);
    board.site.edit_all(
        "almanac/screens/month-notes.html",
        "al-day__action",
        "al-day__act",
    );

    cleared(&board.site);
    board.wait(
        "the box to go",
        "document.querySelector('.board-chosen').hidden",
    );
}

/// Two boards open in two windows share one selection on the server. A window that closes clears
/// it when that window made it, and leaves what the other window selected.
pub fn closing_a_board_clears_only_the_selection_it_made(browser: &Browser) {
    let mut first = Board::open(browser, Site::example(), MONTH);
    let mut second = first.beside(browser, "almanac/boards/day.html");
    second.loaded();
    first.loaded();
    select_link(&mut first, 3);
    let began = Instant::now();
    drop(first);
    cleared(&second.site);
    let took = began.elapsed();

    let mut month = second.beside(browser, MONTH);
    month.loaded();
    select_link(&mut month, 3);
    let back = second.in_screen(0, "a.al-back");
    second.click(back.center());
    let theirs = eventually("the server to hold the second board's selection", || {
        let selection = second.site.selection();
        (selection["board"] == "day").then_some(selection)
    });
    drop(month);
    let until = Instant::now() + (took * 3).max(Duration::from_millis(300));
    while Instant::now() < until {
        assert_eq!(
            second.site.selection(),
            theirs,
            "the board that closed took away the selection of the one that is open"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        second.shown(CHOSEN).is_some(),
        "the open board still shows its own selection"
    );

    let site = Rc::clone(&second.site);
    drop(second);
    cleared(&site);
}
