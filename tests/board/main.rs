#![allow(clippy::unwrap_used, clippy::expect_used)]

//! The board as a person uses it, in a real browser: `board.js` and `board.css` as `unbuilt serve`
//! sends them, in a headless Chrome that the tests share. Each test has a copy of the example
//! design folder, a server of its own and a window of its own. A test is a function in one of the
//! modules below and a line in the table of `main`.

#[path = "../common/browser/mod.rs"]
mod browser;
#[path = "../common/mod.rs"]
mod common;
mod runner;
mod support;

mod driver;
mod layout;
mod panel;
mod review;
mod view;

use runner::{Body, Case};
use std::process::ExitCode;

/// The table of tests, each named by its path, as libtest names a test.
macro_rules! cases {
    ($($kind:ident $test:path),* $(,)?) => {
        [$(Case { name: stringify!($test), body: Body::$kind($test) }),*]
    };
}

fn main() -> ExitCode {
    runner::main(&cases![
        Plain handshake_matches_the_known_answers,
        Browser driver::a_page_tells_each_of_its_problems,
        Browser view::fit_shows_the_whole_board_in_the_free_window,
        Browser view::the_zoom_keys_zoom_about_the_middle,
        Browser view::a_drag_pans_the_board,
        Browser view::the_wheel_pans,
        Browser view::ctrl_and_the_wheel_zoom_about_the_pointer,
        Browser view::an_address_with_a_state_shows_that_state,
        Browser view::the_keys_step_through_the_states,
        Browser view::two_steps_before_the_board_draws_are_two_steps,
        Browser panel::a_click_in_the_list_shows_a_state_and_a_frame,
        Browser panel::the_picker_opens_another_board_in_the_same_theme,
        Browser panel::the_theme_switch_shows_the_frames_of_its_theme,
        Browser panel::the_zoom_switch_sets_the_zoom,
        Browser layout::the_states_fill_the_grid_of_their_number,
        Browser layout::a_frame_grows_to_its_page,
        Browser layout::a_frame_that_grows_above_leaves_the_view_where_it_is,
        Browser layout::a_fitted_state_stays_whole_while_it_grows,
        Browser layout::the_ground_grid_follows_the_view_and_fades,
        Browser layout::a_board_loads_without_an_error,
        Browser review::a_click_selects_an_element_and_the_server_holds_it,
        Browser review::comment_mode_adds_a_line_to_the_comment_file,
        Browser review::an_edited_screen_redraws_its_frame_without_a_reload,
    ])
}

/// The checks that the WebSocket handshake rests on. A wrong accept would only show as a connection
/// that Chrome refuses, so the known answers are checked on their own.
fn handshake_matches_the_known_answers() {
    for (what, got, want) in browser::handshake_cases() {
        assert_eq!(got, want, "{what}");
    }
}
