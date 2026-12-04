//! Review on a board: the element a click selects, the comments of comment mode, and a change to a
//! screen file that the board shows without a reload. One test of each, which shows what a test of
//! that part reads and does.

use crate::browser::Browser;
use crate::support::{Board, Site, eventually};
use serde_json::Value;

const MONTH: &str = "almanac/boards/month.html";
/// The Edit link of the first day of the month, in the wide frame of the first state.
const EDIT: &str = "a.al-day__action";

/// A plain click on an element of a screen selects it, and the server's `/__selection` holds what
/// the board told it: the board, the state, the screen, the frame and the element.
pub fn a_click_selects_an_element_and_the_server_holds_it(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    let link = board.in_screen(0, EDIT);
    board.click(link.center());

    let held = eventually("the server to hold the selection", || {
        let answer = board.site.get_json("/__selection");
        let selection = answer["selection"].clone();
        (!selection.is_null()).then_some(selection)
    });
    for (field, want) in [
        ("board", "month"),
        ("flow", "month-notes"),
        ("screen", "month-notes.html"),
        ("theme", "light"),
    ] {
        assert_eq!(held[field], want, "{field} of {held}");
    }
    assert_eq!(held["width"], 1280, "{held}");
    assert!(
        held["target"]
            .as_str()
            .unwrap_or_default()
            .ends_with("a.al-day__action"),
        "{held}"
    );
    assert_eq!(held["target_text"], "Edit", "{held}");
}

/// A change to a screen file draws its frames again with the new page, and the board itself does
/// not reload: what the page held before the change is still there, and the view has not moved.
pub fn an_edited_screen_redraws_its_frame_without_a_reload(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();
    board.eval::<Value>("window.beforeTheChange = true");
    let view = board.canvas();

    board.site.edit(
        "almanac/screens/month-notes.html",
        "<h1 class=\"text-title-l\">Notes</h1>",
        "<h1 class=\"text-title-l\">Notes of March</h1>",
    );
    board.wait(
        "the wide frame to show the new title",
        "[...document.querySelectorAll('.board-frame')][0].querySelector('iframe[data-pin=light]').contentDocument?.querySelector('h1')?.textContent === 'Notes of March'",
    );
    let kept: bool = board.eval("window.beforeTheChange === true");
    assert!(kept, "the board did not reload");
    let now = board.canvas();
    assert!(now.same(&view), "the view stays: {view:?} and then {now:?}");
}
