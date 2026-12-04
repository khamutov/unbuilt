//! The element a reviewer has selected on a board. A click on an element of a screen selects it, the
//! board tells the server of `unbuilt serve`, the server keeps the latest selection in memory, and
//! a coding agent asks for it. This module is the one owner of what a selection is and how it is
//! read and written, and how an agent asks the server for it and finds the element in the screen's
//! source. Nothing here prints.
//!
//! A selection names an element the way a comment does: the board, the flow, the screen, the width
//! and the theme of the frame it is in, and the short selector, the text and the place among the
//! matches that find it in the screen's source. It records no point, because what it points at is
//! the element and not a spot in it.

use crate::comments::{Nth, Snippet, Target, TargetText, Theme, Width};
use crate::names::{BoardName, FlowId, ProductName, ScreenFile};
use crate::paths::Design;
use crate::refusal::Refusal;
use crate::resolve::{Pointed, Resolved, Unresolved, resolve};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use std::fmt;
use std::fs;
use std::path::PathBuf;

mod client;

/// The address that answers and takes a selection.
pub const PATH: &str = "/__selection";
/// The header that a write to [`PATH`] carries, with the value `1`. A page of the design's own
/// server sends it. A page of another site cannot without a preflight, which the server never
/// answers.
pub const PROOF: &str = "X-Design-Selection";
/// The fields a selection takes, for the answer to a body that does not fit. A field with a `?` is
/// optional.
pub const FIELDS: &str =
    "product, board, flow, screen, width, theme, target, target_text?, target_nth?, target_of?";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    pub product: ProductName,
    pub board: BoardName,
    pub flow: FlowId,
    pub screen: ScreenFile,
    pub width: Width,
    pub theme: Theme,
    /// What the element is called in a selector, which is never empty: a selection with nothing to
    /// look for is no selection.
    pub target: Target,
    pub target_text: TargetText,
    pub nth: Option<Nth>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    product: String,
    board: String,
    flow: String,
    screen: String,
    width: i64,
    theme: Theme,
    target: String,
    #[serde(default)]
    target_text: String,
    #[serde(default)]
    target_nth: Option<i64>,
    #[serde(default)]
    target_of: Option<i64>,
}

impl Selection {
    /// The selection that a body names. The body is untrusted: an error never quotes it, and a
    /// target or a text that is too long is cut, as a comment's is.
    pub fn from_json(body: &[u8]) -> Result<Selection, Refusal> {
        let Ok(value @ Value::Object(_)) = serde_json::from_slice::<Value>(body) else {
            return Err(Refusal::invalid("the body must be a JSON object"));
        };
        Selection::from_value(value)
    }

    pub fn from_value(value: Value) -> Result<Selection, Refusal> {
        let wire: Wire = serde_json::from_value(value).map_err(|_| {
            Refusal::invalid(format!(
                "the body does not fit a selection, which takes: {FIELDS}"
            ))
        })?;
        let target = Snippet::clamp(&wire.target);
        if target.as_str().is_empty() {
            return Err(Refusal::invalid(
                "the target must name an element, so it is not empty",
            ));
        }
        Ok(Selection {
            product: ProductName::parse(&wire.product)?,
            board: BoardName::parse(&wire.board)?,
            flow: FlowId::parse(&wire.flow)?,
            screen: ScreenFile::parse(&wire.screen)?,
            width: Width::new(wire.width)?,
            theme: wire.theme,
            target,
            target_text: Snippet::clamp(&wire.target_text),
            nth: Nth::from_parts(wire.target_nth, wire.target_of)?,
        })
    }
}

impl Selection {
    /// Whether the board `product` and `board` name is the one that made this selection.
    pub fn is_of(&self, product: &ProductName, board: &BoardName) -> bool {
        self.product == *product && self.board == *board
    }
}

/// The board that a clear names, from the query of the address it is sent to: `product=<name>` and
/// `board=<name>`, each once, and nothing else. The server holds one selection for every board
/// that is open, so a clear that named no board could take away what another board made.
pub fn clearer(query: &str) -> Result<(ProductName, BoardName), Refusal> {
    let refused = || {
        Refusal::invalid(format!(
            "a clear names the board that made the selection, as {PATH}?product=<name>&board=<name>"
        ))
    };
    let (mut product, mut board) = (None, None);
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').ok_or_else(refused)?;
        let slot = match key {
            "product" => &mut product,
            "board" => &mut board,
            _ => return Err(refused()),
        };
        if slot.replace(value).is_some() {
            return Err(refused());
        }
    }
    let (Some(product), Some(board)) = (product, board) else {
        return Err(refused());
    };
    Ok((ProductName::parse(product)?, BoardName::parse(board)?))
}

impl Serialize for Selection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Flat<'a> {
            product: &'a str,
            board: &'a str,
            flow: &'a str,
            screen: &'a str,
            width: u32,
            theme: Theme,
            target: &'a str,
            target_text: &'a str,
            target_nth: Option<u32>,
            target_of: Option<u32>,
        }
        Flat {
            product: self.product.as_str(),
            board: self.board.as_str(),
            flow: self.flow.as_str(),
            screen: self.screen.as_str(),
            width: self.width.get(),
            theme: self.theme,
            target: self.target.as_str(),
            target_text: self.target_text.as_str(),
            target_nth: self.nth.map(Nth::nth),
            target_of: self.nth.map(Nth::of),
        }
        .serialize(serializer)
    }
}

/// What the server answers to a read and to every write: that it is `unbuilt serve` and which
/// release, the folder it serves, and the selection it holds, or `null`.
#[derive(Serialize)]
pub struct Held<'a> {
    pub unbuilt: &'a str,
    pub folder: &'a str,
    pub selection: Option<&'a Selection>,
}

/// The selection that the server of `design` on `port` holds, and the element it names in the
/// source of its screen. `None` is a server that holds none.
///
/// The server must be the one that serves `design`: a server of another folder answers with its
/// selection too, and acting on that would be acting on another project.
pub fn ask(design: &Design, port: u16) -> Result<Option<Chosen>, AskError> {
    let reply = client::get(port, PATH).map_err(|failure| match failure {
        client::Failure::Nobody(error) => AskError::NoServer {
            port,
            reason: error.to_string(),
        },
        client::Failure::NotHttp => AskError::NotUnbuilt { port },
    })?;
    let heard = (reply.status == 200)
        .then(|| serde_json::from_slice::<Heard>(&reply.body).ok())
        .flatten()
        .ok_or(AskError::NotUnbuilt { port })?;
    let serves = fs::canonicalize(&heard.folder).unwrap_or_else(|_| heard.folder.clone());
    if serves != design.root() {
        return Err(AskError::OtherFolder {
            port,
            serves: heard.folder,
            asked: design.root().to_path_buf(),
        });
    }
    let Some(value) = heard.selection else {
        return Ok(None);
    };
    let selection = Selection::from_value(value).map_err(|_| AskError::NotUnbuilt { port })?;
    let element = resolve(
        design,
        &selection.product,
        &selection.screen,
        Pointed {
            selector: selection.target.as_str(),
            text: selection.target_text.as_str(),
            nth: selection.nth,
        },
    );
    Ok(Some(Chosen { selection, element }))
}

/// What a reviewer selected, and where it is in the source of its screen, or why it cannot be
/// found there. A selection whose element is gone is still a selection: the reviewer said which
/// one they meant, and the caller may say that the page has changed since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub selection: Selection,
    pub element: Result<Resolved, Unresolved>,
}

/// Why the server could not be asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskError {
    /// Nothing answers on the port.
    NoServer { port: u16, reason: String },
    /// Something answers that is not the server of `unbuilt serve`, or is one that does not hold a
    /// selection in the form this release reads.
    NotUnbuilt { port: u16 },
    /// The server of `unbuilt serve` on the port serves another folder than the one asked about.
    OtherFolder {
        port: u16,
        serves: PathBuf,
        asked: PathBuf,
    },
}

impl fmt::Display for AskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AskError::NoServer { port, reason } => {
                write!(f, "nothing answers on 127.0.0.1:{port} ({reason})")
            }
            AskError::NotUnbuilt { port } => write!(
                f,
                "what answers on 127.0.0.1:{port} is not `unbuilt serve` of this release"
            ),
            AskError::OtherFolder {
                port,
                serves,
                asked,
            } => write!(
                f,
                "the server on 127.0.0.1:{port} serves {}, not {}, so its selection is not read",
                serves.display(),
                asked.display()
            ),
        }
    }
}

impl std::error::Error for AskError {}

/// The answer of the server, as [`Held`] writes it.
#[derive(Deserialize)]
struct Heard {
    /// Only a server of `unbuilt serve` says which release it is, so having it is how one is known.
    #[serde(rename = "unbuilt")]
    _release: String,
    folder: PathBuf,
    selection: Option<Value>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comments::MAX_TARGET_TEXT;

    const BODY: &str = r#"{"product":"almanac","board":"month","flow":"month-notes","screen":"month-notes.html","width":1280,"theme":"dark","target":"a.al-day__action","target_text":"Edit","target_nth":4,"target_of":10}"#;

    fn parse(body: &str) -> Result<Selection, Refusal> {
        Selection::from_json(body.as_bytes())
    }

    #[test]
    fn a_selection_is_read_from_its_body_and_written_back_the_same() {
        let selection = parse(BODY).unwrap();
        assert_eq!(selection.product.as_str(), "almanac");
        assert_eq!(selection.nth, Some(Nth::new(4, 10).unwrap()));
        assert_eq!(serde_json::to_string(&selection).unwrap(), BODY);
    }

    #[test]
    fn the_text_and_the_place_may_be_left_out() {
        let body = r#"{"product":"almanac","board":"month","flow":"f","screen":"s.html","width":392,"theme":"light","target":"main"}"#;
        let selection = parse(body).unwrap();
        assert_eq!(selection.target_text.as_str(), "");
        assert_eq!(selection.nth, None);
        assert!(
            serde_json::to_string(&selection)
                .unwrap()
                .ends_with(r#""target_text":"","target_nth":null,"target_of":null}"#)
        );
    }

    #[test]
    fn a_target_and_a_text_are_made_to_fit_and_a_target_is_never_empty() {
        let long = BODY.replace("Edit", &"ab ".repeat(100));
        let selection = parse(&long).unwrap();
        assert_eq!(
            selection.target_text.as_str().chars().count(),
            MAX_TARGET_TEXT
        );
        for empty in ["", "  ", "\\n"] {
            let body = BODY.replace("a.al-day__action", empty);
            assert!(parse(&body).is_err(), "{empty:?}");
        }
    }

    #[test]
    fn a_body_that_is_not_a_selection_is_refused_without_quoting_it() {
        let drop = |key: &str| {
            let mut fields: serde_json::Map<String, Value> = serde_json::from_str(BODY).unwrap();
            fields.remove(key);
            Value::Object(fields).to_string()
        };
        for body in [
            "[]".to_owned(),
            "not json zq-marker".to_owned(),
            drop("product"),
            drop("theme"),
            drop("width"),
            drop("target"),
            BODY.replace("}", r#","by":"agent"}"#),
            BODY.replace(r#""dark""#, r#""sepia""#),
            BODY.replace("1280", "0"),
            BODY.replace("1280", r#""wide""#),
            BODY.replace("month-notes.html", "../x.html"),
            BODY.replace(r#""board":"month""#, r#""board":"Month""#),
            BODY.replace(r#""target_nth":4"#, r#""target_nth":11"#),
            BODY.replace(r#""target_nth":4,"#, ""),
        ] {
            let refused = parse(&body).unwrap_err();
            assert!(!refused.message().contains("zq-marker"), "{body}");
        }
    }
}
