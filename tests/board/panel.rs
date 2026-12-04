//! The list of screens at the left, the picker of boards at its top, and the Theme and Zoom
//! switches of the header.

use crate::browser::{Browser, Scheme};
use crate::support::{Board, PIXEL, Site, js};

const MONTH: &str = "almanac/boards/month.html";

/// The themes of the frames that show, one list for each frame, as `[["light"], ["light"]]`.
const SHOWN_THEMES: &str = "[...document.querySelectorAll('.board-frame')].map((f) => [...f.querySelectorAll('iframe')].filter((i) => i.getBoundingClientRect().width > 0).map((i) => i.dataset.pin))";

fn every_frame_shows(board: &mut Board, theme: &str) -> bool {
    let shown: Vec<Vec<String>> = board.eval(SHOWN_THEMES);
    !shown.is_empty() && shown.iter().all(|frame| frame == &[theme.to_owned()])
}

/// A click on a state in the list brings the whole state into the window and names it in the
/// address. A click on a frame under it brings that frame into the window, fitted to it.
pub fn a_click_in_the_list_shows_a_state_and_a_frame(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    let free = board.free();
    assert!(
        !free.holds(&board.rect("#month-empty")),
        "the second state is not whole in the window when the board opens"
    );

    board.click_text(".board-panel__flow", "A new month, no notes yet");
    let state = board.wait_in_view("#month-empty");
    assert_eq!(board.address(), "#month-empty");
    assert!(
        state.fills(&free) > 0.85 || board.zoom() == "100%",
        "{state:?} is fitted to {free:?}"
    );

    let phone = "#month-empty .board-frame:nth-of-type(2)";
    let before = board.rect(phone);
    board.click_on(&format!(
        "[...[...document.querySelectorAll('.board-panel__frames')].find((list) => list.previousElementSibling.textContent === {}).querySelectorAll('.board-panel__frame')].find((row) => row.textContent.startsWith('Phone'))",
        js("A new month, no notes yet")
    ));
    let frame = board.wait_in_view(phone);
    assert!(
        frame.height > before.height + PIXEL,
        "the phone frame is shown larger than in the state: {before:?} to {frame:?}"
    );
    assert!(
        frame.fills(&free) > 0.85 || board.zoom() == "100%",
        "{frame:?} is fitted to {free:?}"
    );
}

/// The picker at the top of the list names this board and lists every board, this one marked. A
/// choice opens that board, in the theme that was picked here.
pub fn the_picker_opens_another_board_in_the_same_theme(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    let named: String = board.eval("document.querySelector('.board-panel__picker').textContent");
    assert!(
        named.contains("Month"),
        "the picker names this board: {named:?}"
    );

    board.click_text(".site-switch__option", "Dark");
    board.click_text(".board-panel__name", "Month");
    let listed: Vec<(String, bool)> = board.eval(
        "[...document.querySelectorAll('.board-panel__menu a')].filter((a) => a.getBoundingClientRect().height > 0).map((a) => [a.textContent, a.getAttribute('aria-current') === 'page'])",
    );
    assert_eq!(
        listed,
        [("Month".to_owned(), true), ("Day".to_owned(), false)],
        "the open picker lists the boards"
    );

    board.click_text(".board-panel__menu a", "Day");
    board.wait(
        "the Day board to open",
        "location.pathname.endsWith('/day.html') && document.readyState === 'complete' && !!document.querySelector('.board[data-canvas]')",
    );
    let dark: bool = board.eval("document.getElementById('theme-dark').checked");
    assert!(dark, "the Day board opens in the dark theme");
    assert_eq!(board.address(), "", "the theme leaves the address");
    assert!(
        every_frame_shows(&mut board, "dark"),
        "the Day board shows its dark frames"
    );
    let named: String = board.eval("document.querySelector('.board-panel__picker').textContent");
    assert!(
        named.contains("Day"),
        "the picker names the Day board: {named:?}"
    );
}

/// With System, the frames follow the system's scheme. Light and Dark show the frames of that theme
/// whatever the system asks for.
pub fn the_theme_switch_shows_the_frames_of_its_theme(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    assert!(
        every_frame_shows(&mut board, "light"),
        "System in a light system"
    );
    board.color_scheme(Scheme::Dark);
    assert!(
        every_frame_shows(&mut board, "dark"),
        "System in a dark system"
    );
    board.click_text(".site-switch__option", "Light");
    assert!(
        every_frame_shows(&mut board, "light"),
        "Light in a dark system"
    );
    board.click_text(".site-switch__option", "Dark");
    board.color_scheme(Scheme::Light);
    assert!(
        every_frame_shows(&mut board, "dark"),
        "Dark in a light system"
    );
}

/// The Zoom switch sets the zoom of the board, and the option whose number is the zoom is checked,
/// and neither at any other zoom.
pub fn the_zoom_switch_sets_the_zoom(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    let wide = ".board-frame__screen[width='1280'][data-pin='light']";
    let checked = "[...document.querySelectorAll('input[name=zoom]')].filter((r) => r.checked).map((r) => r.id)";

    board.click_text(".site-switch__option", "100%");
    assert_eq!(board.zoom(), "100%");
    let width = board.rect(wide).width;
    assert!(
        (width - 1280.0).abs() <= PIXEL,
        "at 100% the 1280 window is {width} wide"
    );

    board.click_text(".site-switch__option", "50%");
    assert_eq!(board.zoom(), "50%");
    let width = board.rect(wide).width;
    assert!(
        (width - 640.0).abs() <= PIXEL,
        "at 50% the 1280 window is {width} wide"
    );
    assert_eq!(board.eval::<Vec<String>>(checked), ["zoom-50"]);

    board.press("+");
    assert_eq!(board.zoom(), "63%");
    assert!(
        board.eval::<Vec<String>>(checked).is_empty(),
        "no option is checked at 63%"
    );
    board.press("0");
    assert_eq!(board.eval::<Vec<String>>(checked), ["zoom-100"]);
}
