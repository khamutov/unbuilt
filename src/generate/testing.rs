//! A small valid source for the tests to break one rule at a time, as text: the order of its
//! tokens is the order a test sees, and a test changes it by replacing a line.

use super::json::Node;
use super::source::{self, TokenError};
use super::tokens::Tokens;
use super::{Build, Provenance};

pub const SMALL: &str = include_str!("../../tests/fixtures/small.tokens.json");

/// `text` with the one place that holds `from` changed to `to`. It fails when `from` is not there
/// once, so an edit that missed does not pass for a test of a rule.
pub fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(
        text.matches(from).count(),
        1,
        "{from:?} is not in the text once"
    );
    text.replacen(from, to, 1)
}

/// The small source with the two tokens that the token pages take their grounds from.
pub fn paged() -> String {
    let surface = edit(
        SMALL,
        "{\"mode\": {\"dark\": \"{raw.color.slate.900}\"}}\n      }",
        "{\"mode\": {\"dark\": \"{raw.color.slate.900}\"}}\n      },\n      \"surface\": {\"$value\": \"{raw.color.paper.50}\"}",
    );
    edit(
        &surface,
        "\"text-style\": {",
        "\"border\": {\"$type\": \"color\", \"strong\": {\"$value\": \"{raw.color.paper.50}\"}},\n    \"text-style\": {",
    )
}

pub fn tokens(text: &str) -> Tokens {
    match try_tokens(text) {
        Ok(tokens) => tokens,
        Err(error) => panic!("the source was refused: {error}"),
    }
}

pub fn try_tokens(text: &str) -> Result<Tokens, TokenError> {
    let doc = Node::parse(text).unwrap();
    source::parse(&doc)
}

/// The message that refuses the source, which must be refused.
pub fn refusal(text: &str) -> String {
    match try_tokens(text) {
        Ok(_) => panic!("the source was not refused"),
        Err(error) => error.to_string(),
    }
}

pub fn build(text: &str) -> Build {
    Build {
        tokens: tokens(text),
        provenance: Provenance {
            generator: "the generator",
            source: "the source".to_owned(),
        },
        product: "Small".to_owned(),
    }
}
