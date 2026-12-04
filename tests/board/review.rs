//! A change to a screen file that the board shows without a reload.

use crate::browser::Browser;
use crate::support::{Board, Site};
use serde_json::Value;

const MONTH: &str = "almanac/boards/month.html";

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
