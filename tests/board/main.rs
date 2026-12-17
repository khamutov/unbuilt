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

mod comments;
mod driver;
mod layout;
mod live;
mod panel;
mod selection;
mod ui;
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
        Browser ui::ctrl_slash_hides_and_restores_the_ui_and_the_hint_button_restores_it,
        Browser ui::toggling_the_ui_keeps_the_canvas_in_place_and_keeps_the_dark_theme,
        Browser ui::navigation_works_in_ui_less_mode_and_fits_the_whole_window,
        Browser ui::ui_less_mode_pauses_commenting_and_selection_and_restores_for_a_comment_link,
        Browser ui::ctrl_slash_is_ignored_while_typing_and_with_other_modifiers,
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
        Browser comments::the_button_and_the_key_c_enter_comment_mode_and_esc_leaves_it,
        Browser comments::the_outline_sits_on_the_element_under_the_pointer,
        Browser comments::the_outline_follows_a_zoom_and_a_pan,
        Browser comments::the_outline_hides_and_leaves_no_trace_in_the_screen,
        Browser comments::a_click_opens_the_form_and_esc_drops_the_draft,
        Browser comments::an_empty_comment_is_not_saved,
        Browser comments::a_saved_comment_names_the_element_that_was_clicked,
        Browser comments::a_comment_on_the_phone_in_the_dark_theme_says_so,
        Browser comments::a_click_outside_every_frame_comments_on_the_board,
        Browser comments::a_pin_sits_on_its_point_at_every_zoom_and_after_a_pan,
        Browser comments::a_pin_stays_on_its_element_when_a_frame_above_it_grows,
        Browser comments::an_address_with_a_comment_opens_the_board_at_that_pin,
        Browser comments::the_list_counts_open_comments_and_filters_them,
        Browser comments::a_reply_is_written_to_the_file,
        Browser comments::resolve_and_reopen_change_the_status_in_the_file,
        Browser comments::an_edit_replaces_the_text_of_the_comment,
        Browser comments::a_delete_removes_the_comment_and_keeps_its_number,
        Browser comments::a_comment_whose_frame_is_gone_is_listed_as_lost,
        Browser comments::a_pin_shows_with_its_frame_and_its_entry_switches_the_theme,
        Browser comments::a_comment_file_that_changes_on_disk_shows_on_the_open_board,
        Browser comments::a_board_on_a_static_server_cannot_save,
        Browser selection::a_click_selects_the_element_and_the_server_holds_it,
        Browser selection::unbuilt_selection_prints_the_element_that_was_clicked,
        Browser selection::a_drag_does_not_select_and_a_shake_of_two_pixels_does,
        Browser selection::a_click_on_the_toolbar_or_a_list_keeps_the_selection,
        Browser selection::esc_and_a_click_on_the_ground_clear_the_selection,
        Browser selection::esc_clears_the_selection_after_the_form_and_comment_mode,
        Browser selection::the_box_follows_the_element_through_the_view,
        Browser selection::the_box_stays_on_its_element_when_a_frame_above_grows,
        Browser selection::the_selection_moves_to_the_other_theme,
        Browser selection::an_element_that_moved_keeps_the_selection_in_its_new_place,
        Browser selection::an_element_that_is_gone_drops_the_selection,
        Browser selection::closing_a_board_clears_only_the_selection_it_made,
        Browser live::an_edited_screen_redraws_only_its_frames_and_keeps_the_view,
        Browser live::a_change_announced_before_the_board_listens_is_drawn_when_it_listens,
        Browser live::an_edit_keeps_the_draft_of_an_open_form,
        Browser live::an_edited_stylesheet_shows_without_a_reload,
        Browser live::an_edit_to_the_boards_own_page_reloads_the_page,
        Browser live::an_edit_to_board_js_reloads_the_page,
        Browser live::a_new_state_shows_after_the_reload_in_the_grid,
        Browser live::with_no_reload_nothing_follows_a_change,
    ])
}

/// The checks that the WebSocket handshake rests on. A wrong accept would only show as a connection
/// that Chrome refuses, so the known answers are checked on their own.
fn handshake_matches_the_known_answers() {
    for (what, got, want) in browser::handshake_cases() {
        assert_eq!(got, want, "{what}");
    }
}
