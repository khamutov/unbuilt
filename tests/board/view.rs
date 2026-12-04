//! The view: what Fit, the zoom keys, a drag, the wheel, an address and the keys that step through
//! the states do to what a person sees.

use crate::browser::{Browser, Modifiers, Point};
use crate::support::{Board, PIXEL, Site, js, states_board};
use serde_json::Value;

const MONTH: &str = "almanac/boards/month.html";

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= PIXEL && (a.y - b.y).abs() <= PIXEL
}

/// Fit, the key `1` or the button, shows the whole board inside the part of the window that the
/// list of screens leaves free, centered and as large as it fits.
pub fn fit_shows_the_whole_board_in_the_free_window(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.press("+");
    board.press("+");
    let free = board.free();
    assert!(
        !free.holds(&board.canvas()),
        "zoomed in, the board is larger than the window"
    );

    board.press("1");
    let fitted = board.canvas();
    assert!(free.holds(&fitted), "the key 1 fits {fitted:?} in {free:?}");
    assert!(
        close(fitted.center(), free.center()),
        "the fitted board {fitted:?} is centered in {free:?}"
    );
    assert!(fitted.fills(&free) > 0.85, "{fitted:?} fills {free:?}");

    board.press("+");
    board.press("+");
    board.click_text(".board-toolbar__button", "Fit");
    let again = board.canvas();
    assert!(
        again.same(&fitted),
        "Fit shows {again:?} as 1 showed {fitted:?}"
    );
}

/// `0` is 100%, where a frame of a 1280 pixel window is 1280 pixels on the screen, and `+`, `=` and
/// `-` zoom by 1.25. Each keeps the place of the board under the middle of the window where it is.
pub fn the_zoom_keys_zoom_about_the_middle(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.press("1");
    let middle = board.middle();
    let under = board.layout_at(middle);

    for (key, zoom, scale) in [
        ("0", "100%", 1.0),
        ("+", "125%", 1.25),
        ("-", "100%", 1.0),
        ("=", "125%", 1.25),
    ] {
        board.press(key);
        assert_eq!(board.zoom(), zoom, "after {key}");
        let now = board.scale();
        assert!((now - scale).abs() < 1e-6, "after {key} the scale is {now}");
        let now = board.screen_at(under);
        assert!(
            close(now, middle),
            "after {key} the place that was under the middle at {middle:?} is at {now:?}"
        );
    }
    board.press("0");
    let wide = board.rect(".board-frame__screen[width='1280']:not([data-pin='dark'])");
    assert!(
        (wide.width - 1280.0).abs() <= PIXEL,
        "at 100% a 1280 pixel window is {} pixels wide",
        wide.width
    );
}

/// A drag with the main button pans the board by the distance the pointer moved, also when it
/// starts on a frame. A press that moves less than 4 pixels is a click and pans nothing.
pub fn a_drag_pans_the_board(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.press("0");
    let start = board.rect(".board-frame__stage").center();
    let before = board.canvas();

    board.drag(
        start,
        Point {
            x: start.x + 3.0,
            y: start.y,
        },
    );
    let still = board.canvas();
    assert!(
        still.same(&before),
        "a 3 pixel press moved {before:?} to {still:?}"
    );

    board.drag(
        start,
        Point {
            x: start.x + 150.0,
            y: start.y + 90.0,
        },
    );
    let after = board.canvas();
    assert!(
        (after.x - before.x - 150.0).abs() <= PIXEL && (after.y - before.y - 90.0).abs() <= PIXEL,
        "a drag of 150, 90 moved the board from {before:?} to {after:?}"
    );
    assert!(
        (after.width - before.width).abs() <= PIXEL,
        "a drag does not zoom"
    );
}

/// The wheel pans by its turn, down and right as a scroll does, and Shift turns a wheel that only
/// turns up and down into a pan sideways.
pub fn the_wheel_pans(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.press("0");
    let at = board.middle();
    let before = board.canvas();

    board.wheel(at, 40.0, 120.0, Modifiers::NONE);
    let after = board.canvas();
    assert!(
        (after.x - before.x + 40.0).abs() <= PIXEL && (after.y - before.y + 120.0).abs() <= PIXEL,
        "a wheel of 40, 120 moved the board from {before:?} to {after:?}"
    );

    board.wheel(at, 0.0, 100.0, Modifiers::SHIFT);
    let sideways = board.canvas();
    assert!(
        (sideways.x - after.x + 100.0).abs() <= PIXEL && (sideways.y - after.y).abs() <= PIXEL,
        "Shift and a wheel of 100 down moved the board from {after:?} to {sideways:?}"
    );
    assert_eq!(board.zoom(), "100%", "the wheel alone does not zoom");
}

/// Ctrl with the wheel zooms, and the place of the board under the pointer stays under it.
pub fn ctrl_and_the_wheel_zoom_about_the_pointer(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.press("0");
    let stage = board.rect(".board-frame__stage");
    let at = Point {
        x: stage.x + stage.width * 0.3,
        y: stage.y + 200.0,
    };
    let under = board.layout_at(at);

    board.wheel(at, 0.0, -100.0, Modifiers::CTRL);
    let scale = board.scale();
    assert!(scale > 1.1, "Ctrl and the wheel zoomed in to {scale}");
    let now = board.screen_at(under);
    assert!(
        close(now, at),
        "the place under the pointer at {at:?} moved to {now:?}"
    );
}

/// An address that ends in a state's id opens the board fitted to that state, and a new fragment
/// while the board is open flies to its state.
pub fn an_address_with_a_state_shows_that_state(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), &format!("{MONTH}#month-empty"));
    let free = board.free();
    let state = board.rect("#month-empty");
    assert!(
        free.holds(&state),
        "#month-empty opens with {state:?} in {free:?}"
    );
    assert!(
        state.fills(&free) > 0.85 || board.zoom() == "100%",
        "{state:?} is fitted to {free:?}"
    );

    let notes = board.rect("#month-notes");
    assert!(
        !free.holds(&notes),
        "#month-notes is not whole in the window yet"
    );
    board.eval::<String>("location.hash = '#month-notes'");
    board.wait_in_view("#month-notes");
}

/// `[` and `]` and the left and right arrows step through the states in reading order and stop at
/// the ends. The up and down arrows go to the state in the same column of the line above or below,
/// or to the nearest one when that line is shorter, and do nothing beyond the first line or the
/// last. Each state that a key goes to is fitted in the window and named in the address.
pub fn the_keys_step_through_the_states(browser: &Browser) {
    let site = Site::with(|files| {
        files.write("almanac/screens/plain.html", &crate::support::screen(200));
        files.write(
            "almanac/boards/nine.html",
            &states_board(files, "s", 9, None),
        );
        files.write(
            "almanac/boards/tower.html",
            &states_board(files, "t", 3, Some(1)),
        );
    });
    // Nine states are five columns: s1 to s5, and s6 to s9 under them.
    let mut board = Board::open(browser, site, "almanac/boards/nine.html#s2");
    for (key, to) in [
        ("ArrowDown", "s7"),
        ("ArrowDown", "s7"),
        ("ArrowRight", "s8"),
        ("]", "s9"),
        ("]", "s9"),
        ("ArrowUp", "s4"),
        ("ArrowLeft", "s3"),
        ("[", "s2"),
        ("[", "s1"),
        ("[", "s1"),
        ("ArrowUp", "s1"),
        ("]", "s2"),
        ("]", "s3"),
        ("]", "s4"),
        ("]", "s5"),
        ("ArrowDown", "s9"),
    ] {
        board.press(key);
        assert_eq!(board.address(), format!("#{to}"), "{key} goes to {to}");
        let free = board.free();
        let state = board.rect(&format!("#{to}"));
        assert!(free.holds(&state), "after {key}, {to} is in the window");
    }

    board.go("almanac/boards/tower.html#t1");
    for (key, to) in [
        ("ArrowDown", "t2"),
        ("ArrowDown", "t3"),
        ("ArrowDown", "t3"),
        ("ArrowUp", "t2"),
    ] {
        board.press(key);
        assert_eq!(
            board.address(),
            format!("#{to}"),
            "in a tower {key} goes to {to}"
        );
    }
}

/// Each press of a key that steps is a step, also when two come before the board draws again, as
/// they do when a frame is slow. The tests' browser asks for reduced motion, where a step is a jump
/// and not a fly.
pub fn two_steps_before_the_board_draws_are_two_steps(browser: &Browser) {
    let site = Site::with(|files| {
        files.write("almanac/screens/plain.html", &crate::support::screen(200));
        files.write(
            "almanac/boards/tower.html",
            &states_board(files, "t", 3, Some(1)),
        );
    });
    let mut board = Board::open(browser, site, "almanac/boards/tower.html#t1");
    for (key, to) in [("]", "t3"), ("ArrowUp", "t1")] {
        // Two key events in one script, so that no frame is drawn between them.
        board.eval::<Value>(&format!(
            "for (let i = 0; i < 2; i++) dispatchEvent(new KeyboardEvent('keydown', {{ key: {}, bubbles: true }}))",
            js(key)
        ));
        board.drawn();
        assert_eq!(
            board.address(),
            format!("#{to}"),
            "two presses of {key} go to {to}"
        );
    }
}
