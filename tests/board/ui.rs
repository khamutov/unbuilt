use crate::browser::{Browser, Modifiers, Point, Problem};
use crate::support::{Board, Note, PIXEL, Rect, Site, eventually};
use serde_json::Value;

const MONTH: &str = "almanac/boards/month.html";
const COMMENTS_FILE: &str = "almanac/comments/month.jsonl";
const ACTION: &str = "a.al-day__action";
const CHOSEN: &str = ".board-chosen";
const RESTORE: &str = ".board-restore";
const SHOWN_THEMES: &str = "[...document.querySelectorAll('.board-frame')].map((f) => [...f.querySelectorAll('iframe')].filter((i) => i.getBoundingClientRect().width > 0).map((i) => i.dataset.pin))";

fn close(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= PIXEL && (a.y - b.y).abs() <= PIXEL
}

fn site_with_comment() -> Site {
    Site::with(|files| {
        let note = Note {
            id: 1,
            status: "open",
            flow: "month-notes",
            on: Some(("month-notes.html", 1280, "light")),
            at: (200, 120),
            element: Some((ACTION, "Write", 4, 10)),
            text: "Tighten the spacing here.",
        };
        files.write(COMMENTS_FILE, &note.line());
    })
}

fn ui_hidden(board: &mut Board) -> bool {
    board.eval("document.body.dataset.ui === 'hidden'")
}

fn rendered(board: &mut Board, selector: &str) -> bool {
    board.eval(&format!(
        "(() => {{ const el = document.querySelector({selector:?}); if (!el) return false; const r = el.getBoundingClientRect(); return getComputedStyle(el).display !== 'none' && r.width > 0 && r.height > 0; }})()"
    ))
}

fn every_frame_shows(board: &mut Board, theme: &str) -> bool {
    let shown: Vec<Vec<String>> = board.eval(SHOWN_THEMES);
    !shown.is_empty() && shown.iter().all(|frame| frame == &[theme.to_owned()])
}

fn blur_composer_textarea(board: &mut Board) {
    board.click_on("document.querySelector('.board-composer__where')");
}

fn assert_no_problems(board: &mut Board) {
    let problems: Vec<Problem> = board
        .problems()
        .into_iter()
        .filter(|problem| {
            !matches!(
                problem,
                Problem::Status { url, status: 404 } if url.ends_with("/comments/month.jsonl")
            )
        })
        .collect();
    assert!(
        problems.is_empty(),
        "unexpected page problems: {problems:#?}"
    );
}

fn assert_restore_hint(board: &mut Board, shortcut: &str) {
    let text: String = board.eval("document.querySelector('.board-restore').textContent");
    assert_eq!(text, format!("{shortcut} to show UI"));
    let title: String = board.eval("document.querySelector('.board-restore').title");
    assert_eq!(title, format!("Show the UI ({shortcut})"));
    let aria: String =
        board.eval("document.querySelector('.board-restore').getAttribute('aria-label')");
    assert_eq!(aria, format!("Show the UI ({shortcut})"));
}

pub fn backslash_hides_and_restores_the_ui_and_the_hint_button_restores_it(browser: &Browser) {
    let mut board = Board::open(browser, site_with_comment(), MONTH);
    board.wait(
        "the comment pin and open comments panel to show",
        "document.querySelector('.board-comments')?.dataset.open === 'true' && !!document.querySelector('.board-pin')",
    );
    for chrome in [
        ".site-header",
        ".board-panel",
        ".board-toolbar",
        ".board-comments",
        ".board-pins",
        ".board-pin",
    ] {
        assert!(rendered(&mut board, chrome), "{chrome} starts visible");
    }
    assert!(!rendered(&mut board, RESTORE), "restore hint starts hidden");

    board.click_text(".board-panel__name", "Month");
    assert!(
        board.eval::<bool>("!document.querySelector('.board-panel__menu').hidden"),
        "the board picker opens"
    );

    board.press_with("\\", Modifiers::CTRL);
    assert!(ui_hidden(&mut board), "Ctrl+\\ enters UI-less mode");
    for chrome in [
        ".site-header",
        ".board-panel",
        ".board-toolbar",
        ".board-comments",
        ".board-pins",
        ".board-pin",
    ] {
        assert!(
            !rendered(&mut board, chrome),
            "{chrome} is hidden in UI-less mode"
        );
    }
    assert!(rendered(&mut board, RESTORE), "restore hint is visible");
    assert_restore_hint(&mut board, "Ctrl+\\");
    let board_rect = board.rect(".board");
    let hint_rect = board.rect(RESTORE);
    assert!(
        (board_rect.right() - hint_rect.right() - 16.0).abs() <= PIXEL
            && (board_rect.bottom() - hint_rect.bottom() - 16.0).abs() <= PIXEL,
        "restore hint sits 16px from bottom-right of board: {hint_rect:?} in {board_rect:?}"
    );

    board.press_with("\\", Modifiers::CTRL);
    assert!(!ui_hidden(&mut board), "Ctrl+\\ again restores the UI");
    assert!(
        board.eval::<bool>("document.body.dataset.ui === undefined"),
        "dataset.ui is removed on restore"
    );
    assert!(
        !rendered(&mut board, RESTORE),
        "restore hint hides on restore"
    );
    for chrome in [
        ".site-header",
        ".board-panel",
        ".board-toolbar",
        ".board-comments",
        ".board-pins",
        ".board-pin",
    ] {
        assert!(rendered(&mut board, chrome), "{chrome} returns on restore");
    }
    assert_eq!(
        board.eval::<String>("document.querySelector('.board-panel').dataset.open"),
        "true",
        "left panel keeps its open state"
    );
    assert_eq!(
        board.eval::<String>("document.querySelector('.board-comments').dataset.open"),
        "true",
        "comments panel keeps its open state"
    );
    assert!(
        board.eval::<bool>("document.querySelector('.board-panel__menu').hidden"),
        "board picker stays closed after restore"
    );

    board.press_with("\\", Modifiers::META);
    assert!(ui_hidden(&mut board), "Cmd+\\ enters UI-less mode");
    assert_restore_hint(&mut board, "Cmd+\\");
    board.press_with("\\", Modifiers::META);
    assert!(!ui_hidden(&mut board), "Cmd+\\ again restores the UI");

    board.press_with("\\", Modifiers::META);
    assert!(ui_hidden(&mut board));
    board.press_with("\\", Modifiers::CTRL);
    assert!(
        !ui_hidden(&mut board),
        "Ctrl+\\ restores UI hidden with Cmd+\\"
    );

    board.click_on("document.querySelector('.board-panel__toggle')");
    assert_eq!(
        board.eval::<String>("document.querySelector('.board-panel').dataset.open"),
        "false"
    );
    board.press_with("\\", Modifiers::META);
    assert!(ui_hidden(&mut board));
    assert_restore_hint(&mut board, "Cmd+\\");
    board.click_on("document.querySelector('.board-restore')");
    assert!(
        !ui_hidden(&mut board),
        "clicking the restore hint restores the UI"
    );
    assert!(!rendered(&mut board, RESTORE));
    assert_eq!(
        board.eval::<String>("document.querySelector('.board-panel').dataset.open"),
        "false",
        "closed left panel stays closed after restore"
    );
    assert_eq!(
        board.eval::<String>("document.querySelector('.board-comments').dataset.open"),
        "true",
        "open comments panel stays open after restore"
    );
    assert_no_problems(&mut board);
}

pub fn toggling_the_ui_keeps_the_canvas_in_place_and_keeps_the_dark_theme(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.click_text(".site-switch__option", "Dark");
    board.loaded();
    assert!(
        every_frame_shows(&mut board, "dark"),
        "Dark theme is active"
    );

    board.press("0");
    let header = board.rect(".site-header");
    assert!(header.height > 20.0, "header has height: {header:?}");
    let before = board.canvas();

    board.press_with("\\", Modifiers::CTRL);
    assert!(ui_hidden(&mut board));
    let hidden = board.canvas();
    assert!(
        hidden.same(&before),
        "hiding the UI does not jump the canvas: before {before:?}, hidden {hidden:?}"
    );
    let full = board.rect(".board");
    assert!(
        full.y.abs() <= PIXEL && (full.height - 900.0).abs() <= PIXEL,
        "board fills the viewport vertically when header hides: {full:?}"
    );
    assert!(
        every_frame_shows(&mut board, "dark"),
        "Dark frames remain active while header is hidden"
    );
    let scheme: String = board.eval("getComputedStyle(document.documentElement).colorScheme");
    assert_eq!(scheme, "dark", "color-scheme stays dark in UI-less mode");

    board.press_with("\\", Modifiers::CTRL);
    assert!(!ui_hidden(&mut board));
    let restored = board.canvas();
    assert!(
        restored.same(&before),
        "restoring the UI does not jump the canvas: before {before:?}, restored {restored:?}"
    );
    assert!(
        every_frame_shows(&mut board, "dark"),
        "Dark frames remain active after restore"
    );
    assert_no_problems(&mut board);
}

pub fn navigation_works_in_ui_less_mode_and_fits_the_whole_window(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.press_with("\\", Modifiers::META);
    assert!(ui_hidden(&mut board));

    let free = board.free();
    assert!(
        free.x.abs() <= PIXEL
            && free.y.abs() <= PIXEL
            && (free.width - 1440.0).abs() <= PIXEL
            && (free.height - 900.0).abs() <= PIXEL,
        "free() spans the whole viewport in UI-less mode: {free:?}"
    );

    board.press("1");
    let fitted = board.canvas();
    assert!(free.holds(&fitted), "1 fits {fitted:?} in {free:?}");
    assert!(
        close(fitted.center(), free.center()),
        "fitted board {fitted:?} is centered in full viewport {free:?}"
    );
    assert!(fitted.fills(&free) > 0.85, "{fitted:?} fills {free:?}");

    let middle = board.middle();
    let under = board.layout_at(middle);
    for (key, scale) in [("0", 1.0), ("+", 1.25), ("-", 1.0)] {
        board.press(key);
        let now = board.scale();
        assert!((now - scale).abs() < 1e-6, "after {key} scale is {now}");
        let moved = board.screen_at(under);
        assert!(
            close(moved, middle),
            "after {key} middle stayed at {middle:?}, got {moved:?}"
        );
    }

    let before_drag = board.canvas();
    board.drag(
        middle,
        Point {
            x: middle.x + 120.0,
            y: middle.y + 80.0,
        },
    );
    let after_drag = board.canvas();
    assert!(
        (after_drag.x - before_drag.x - 120.0).abs() <= PIXEL
            && (after_drag.y - before_drag.y - 80.0).abs() <= PIXEL,
        "drag pans in UI-less mode: {before_drag:?} -> {after_drag:?}"
    );

    board.wheel(middle, 40.0, 100.0, Modifiers::NONE);
    let after_wheel = board.canvas();
    assert!(
        (after_wheel.x - after_drag.x + 40.0).abs() <= PIXEL
            && (after_wheel.y - after_drag.y + 100.0).abs() <= PIXEL,
        "wheel pans in UI-less mode: {after_drag:?} -> {after_wheel:?}"
    );

    board.press("]");
    assert_eq!(board.address(), "#month-empty", "] steps to next state");
    let empty = board.rect("#month-empty");
    assert!(
        free.holds(&empty),
        "stepped state {empty:?} fits in {free:?}"
    );
    assert!(
        close(empty.center(), free.center()),
        "stepped state {empty:?} is centered in full viewport {free:?}"
    );

    board.press("[");
    assert_eq!(
        board.address(),
        "#month-notes",
        "[ steps back to prior state"
    );
    let notes = board.rect("#month-notes");
    assert!(
        free.holds(&notes),
        "stepped state {notes:?} fits in {free:?}"
    );
    assert_no_problems(&mut board);
}

pub fn ui_less_mode_pauses_commenting_and_selection_and_restores_for_a_comment_link(
    browser: &Browser,
) {
    let mut board = Board::open(browser, site_with_comment(), MONTH);
    board.loaded();
    board.wait(
        "comment 1 pin to render",
        "!!document.querySelector('.board-pin')",
    );

    let link = board.in_screen_nth(0, ACTION, 3);
    board.click(link.center());
    let initial_selection = eventually("the server to hold the selection", || {
        let sel = board.site.selection();
        (!sel.is_null()).then_some(sel)
    });
    assert!(
        board.shown(CHOSEN).is_some_and(|r| r.same(&link)),
        "selection box sits on the 4th link"
    );

    board.press("c");
    assert_eq!(
        board.eval::<String>("document.querySelector('.board').dataset.mode"),
        "comment"
    );
    let another = board.in_screen_nth(0, ACTION, 1);
    board.click(another.center());
    board.wait(
        "composer to open",
        "!!document.querySelector('.board-composer')",
    );
    blur_composer_textarea(&mut board);

    board.note_requests();
    board.press_with("\\", Modifiers::CTRL);
    assert!(ui_hidden(&mut board), "Ctrl+\\ hides UI");
    assert_eq!(
        board.eval::<String>("document.querySelector('.board').dataset.mode"),
        "",
        "entering UI-less mode exits comment mode"
    );
    assert!(
        !board.eval::<bool>("!!document.querySelector('.board-composer')"),
        "entering UI-less mode drops an open composer"
    );

    board.press("c");
    board.press("C");
    assert_eq!(
        board.eval::<String>("document.querySelector('.board').dataset.mode"),
        "",
        "C does not enter comment mode while UI is hidden"
    );
    board.press("Escape");
    assert_eq!(
        board.site.selection(),
        initial_selection,
        "Escape does not clear selection while UI is hidden"
    );
    let first = board.in_screen_nth(0, ACTION, 0);
    board.click(first.center());
    let ground = board.ground();
    board.click(ground);
    assert_eq!(
        board.site.selection(),
        initial_selection,
        "clicking a screen or ground does not alter selection while UI is hidden"
    );
    assert!(
        board.writes().is_empty(),
        "no selection or comment writes while UI is hidden: {:?}",
        board.writes()
    );

    let middle = board.middle();
    board.wheel(middle, 60.0, 40.0, Modifiers::NONE);
    board.press_with("\\", Modifiers::CTRL);
    assert!(!ui_hidden(&mut board), "UI restores");

    let link_after = board.in_screen_nth(0, ACTION, 3);
    let chosen_after: Rect = board
        .shown(CHOSEN)
        .expect("prior selection box returns on restore");
    assert!(
        chosen_after.same(&link_after),
        "restored selection box {chosen_after:?} matches link {link_after:?}"
    );
    let win = board.window_of(0);
    let scale = board.scale();
    let pin = board.rect(".board-pin");
    let expected_tip = Point {
        x: win.x + 200.0 * scale,
        y: win.y + 120.0 * scale,
    };
    assert!(
        close(
            Point {
                x: pin.x,
                y: pin.bottom()
            },
            expected_tip
        ),
        "restored pin tip ({}, {}) sits at {expected_tip:?}",
        pin.x,
        pin.bottom()
    );

    board.press_with("\\", Modifiers::META);
    assert!(ui_hidden(&mut board));
    board.eval::<Value>("location.hash = '#comment-1'");
    board.wait(
        "navigating to #comment-1 to restore UI and select comment 1",
        "document.body.dataset.ui !== 'hidden' && document.querySelector('.board-comment[aria-current=\"true\"] .board-comment__num')?.textContent === '1'",
    );
    assert!(!rendered(&mut board, RESTORE));
    assert!(rendered(&mut board, ".board-comments"));
    assert_no_problems(&mut board);
}

pub fn backslash_is_ignored_while_typing_and_with_other_modifiers(browser: &Browser) {
    let mut board = Board::open(browser, Site::example(), MONTH);
    board.loaded();

    board.press("c");
    let link = board.in_screen_nth(0, ACTION, 0);
    board.click(link.center());
    board.wait(
        "composer textarea to take focus",
        "document.activeElement?.matches('.board-composer textarea')",
    );
    board.type_text("keep typing");
    for (mods, label) in [(Modifiers::CTRL, "Ctrl+\\"), (Modifiers::META, "Cmd+\\")] {
        board.press_with("\\", mods);
        assert!(
            !ui_hidden(&mut board),
            "{label} is ignored while typing in a comment textarea"
        );
        assert!(
            board.eval::<bool>("!!document.querySelector('.board-composer')"),
            "composer remains open after {label}"
        );
        assert!(
            board.eval::<bool>("document.activeElement?.matches('.board-composer textarea')"),
            "focus remains in textarea after {label}"
        );
    }

    board.press("Escape");
    board.press("Escape");

    for (key, mods, label) in [
        ("/", Modifiers::CTRL, "Ctrl+/"),
        ("/", Modifiers::META, "Meta+/"),
        ("|", Modifiers::CTRL | Modifiers::SHIFT, "Ctrl+Shift+\\"),
        ("|", Modifiers::META | Modifiers::SHIFT, "Meta+Shift+\\"),
        ("\\", Modifiers::ALT, "Alt+\\"),
        ("\\", Modifiers::CTRL | Modifiers::ALT, "Ctrl+Alt+\\"),
        ("\\", Modifiers::CTRL | Modifiers::META, "Ctrl+Meta+\\"),
    ] {
        board.press_with(key, mods);
        assert!(
            !ui_hidden(&mut board),
            "{label} does not toggle UI-less mode"
        );
    }

    board.eval::<Value>("document.querySelector('.board-toolbar__button').focus()");
    assert!(board.eval::<bool>("document.activeElement?.matches('.board-toolbar__button')"));
    board.press_with("\\", Modifiers::CTRL);
    assert!(
        ui_hidden(&mut board),
        "Ctrl+\\ works when a toolbar button has focus"
    );
    assert!(
        !board.eval::<bool>("!!document.activeElement?.closest('.site-header, .board-toolbar')"),
        "hidden focused control is blurred"
    );

    board.press_with("\\", Modifiers::CTRL);
    assert!(!ui_hidden(&mut board));
    board.eval::<Value>("document.getElementById('theme-dark').focus()");
    board.press_with("\\", Modifiers::META);
    assert!(
        ui_hidden(&mut board),
        "Cmd+\\ works when a header radio has focus"
    );
    assert!(
        !board.eval::<bool>("!!document.activeElement?.closest('.site-header')"),
        "hidden header radio is blurred"
    );
    assert_no_problems(&mut board);
}
