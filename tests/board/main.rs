#![allow(clippy::unwrap_used, clippy::expect_used)]

//! The board as a person uses it, in a real browser: `board.js` and `board.css` as `unbuilt serve`
//! sends them, in a headless Chrome that the tests share. Each test has a copy of the example
//! design folder, a server of its own and a window of its own. A test is a function in one of the
//! modules below and a line in the table of `main`.

#[path = "../common/browser/mod.rs"]
mod browser;
mod runner;

mod driver;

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
    ])
}

/// The checks that the WebSocket handshake rests on. A wrong accept would only show as a connection
/// that Chrome refuses, so the known answers are checked on their own.
fn handshake_matches_the_known_answers() {
    for (what, got, want) in browser::handshake_cases() {
        assert_eq!(got, want, "{what}");
    }
}
