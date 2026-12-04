//! What a POST to the write endpoint asks for, turned into an operation. The body is untrusted: it
//! is read into one of these shapes and then checked, and the reviewer is always the one who
//! speaks, because the body has no way to say otherwise.

use super::model::{Author, CommentId, Nth, Pin, Snippet, Status, Text, Theme};
use super::ops::{NewComment, Op};
use crate::names::FlowId;
use crate::refusal::Refusal;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// The fields each operation takes, for the answer to a body that does not fit. A field with a
/// `?` is optional.
pub const FIELDS_OF_OPS: [(&str, &str); 6] = [
    (
        "add",
        "flow, screen, width, theme, x, y, text, target?, target_text?, target_nth?, target_of?",
    ),
    ("edit", "id, text"),
    ("reply", "id, text"),
    ("resolve", "id, text?"),
    ("reopen", "id, text?"),
    ("delete", "id"),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddBody {
    flow: String,
    #[serde(deserialize_with = "present")]
    screen: Option<String>,
    #[serde(deserialize_with = "present")]
    width: Option<i64>,
    #[serde(deserialize_with = "present")]
    theme: Option<Theme>,
    x: i64,
    y: i64,
    text: String,
    #[serde(default)]
    target: String,
    #[serde(default)]
    target_text: String,
    #[serde(default)]
    target_nth: Option<i64>,
    #[serde(default)]
    target_of: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TextBody {
    id: i64,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteBody {
    id: i64,
    #[serde(default)]
    text: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdBody {
    id: i64,
}

fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

/// The operation that a request body asks for.
///
/// Errors never quote the body: a body that does not fit says which operation it was for and what
/// that operation takes, and a value that is out of range says the range.
pub fn op_from_body(body: &[u8]) -> Result<Op, Refusal> {
    let Ok(Value::Object(mut fields)) = serde_json::from_slice::<Value>(body) else {
        return Err(Refusal::invalid("the body must be a JSON object"));
    };
    let name = match fields.remove("op") {
        Some(Value::String(name)) => name,
        _ => String::new(),
    };
    let Some((name, takes)) = FIELDS_OF_OPS.iter().find(|(known, _)| *known == name) else {
        let known: Vec<&str> = FIELDS_OF_OPS.iter().map(|(name, _)| *name).collect();
        return Err(Refusal::invalid(format!(
            "op must be one of: {}",
            known.join(", ")
        )));
    };
    let misfit = || {
        Refusal::invalid(format!(
            "the body does not fit the {name} operation, which takes: op, {takes}"
        ))
    };
    let fields = Value::Object(fields);
    match *name {
        "add" => {
            let body: AddBody = serde_json::from_value(fields).map_err(|_| misfit())?;
            let target = Snippet::clamp(&body.target);
            let nth = Nth::from_parts(body.target_nth, body.target_of)?;
            Ok(Op::Add(NewComment {
                flow: FlowId::parse(&body.flow)?,
                pin: Pin::from_parts(body.screen, body.width, body.theme, body.x, body.y)?
                    .with_element(&target, nth)?,
                target,
                target_text: Snippet::clamp(&body.target_text),
                text: Text::parse(body.text.trim())?,
            }))
        }
        "edit" => {
            let body: TextBody = serde_json::from_value(fields).map_err(|_| misfit())?;
            Ok(Op::Edit {
                id: CommentId::new(body.id)?,
                text: Text::parse(body.text.trim())?,
            })
        }
        "reply" => {
            let body: TextBody = serde_json::from_value(fields).map_err(|_| misfit())?;
            Ok(Op::Reply {
                id: CommentId::new(body.id)?,
                by: Author::Reviewer,
                text: Text::parse(body.text.trim())?,
            })
        }
        "resolve" | "reopen" => {
            let body: NoteBody = serde_json::from_value(fields).map_err(|_| misfit())?;
            let note = match body.text.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(text) => Some(Text::parse(text)?),
            };
            Ok(Op::SetStatus {
                id: CommentId::new(body.id)?,
                to: if *name == "resolve" {
                    Status::Resolved
                } else {
                    Status::Open
                },
                by: Author::Reviewer,
                note,
            })
        }
        _ => {
            let body: IdBody = serde_json::from_value(fields).map_err(|_| misfit())?;
            Ok(Op::Delete {
                id: CommentId::new(body.id)?,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comments::model::MAX_TEXT;

    fn op(body: &str) -> Result<Op, Refusal> {
        op_from_body(body.as_bytes())
    }

    const ADD: &str = r#"{"op":"add","flow":"running","screen":"a.html","width":1280,"theme":"dark","x":1,"y":2,"text":"  fix it  "}"#;

    #[test]
    fn an_add_takes_the_pin_and_the_text_trimmed() {
        let Ok(Op::Add(new)) = op(ADD) else {
            panic!("not an add");
        };
        assert_eq!(new.text.as_str(), "fix it");
        assert!(matches!(new.pin, Pin::Screen { .. }));
        assert_eq!(new.target.as_str(), "");
    }

    #[test]
    fn a_board_comment_has_null_for_screen_width_and_theme() {
        let body = r#"{"op":"add","flow":"f","screen":null,"width":null,"theme":null,"x":1,"y":2,"text":"t","target":"main","target_text":"a\nb"}"#;
        let Ok(Op::Add(new)) = op(body) else {
            panic!("not an add");
        };
        assert!(matches!(new.pin, Pin::Board { .. }));
        assert_eq!(new.target.as_str(), "main");
        assert_eq!(new.target_text.as_str(), "a b", "a snippet is made to fit");
    }

    #[test]
    fn an_add_on_a_screen_may_say_which_of_the_elements_that_the_target_names_it_was_on() {
        let body = ADD.replace(
            r#""text":"#,
            r#""target":"a.al-day__action","target_nth":4,"target_of":12,"text":"#,
        );
        let Ok(Op::Add(new)) = op(&body) else {
            panic!("not an add");
        };
        assert_eq!(new.pin.nth(), Some(Nth::new(4, 12).unwrap()));
        let Ok(Op::Add(without)) = op(ADD) else {
            panic!("not an add");
        };
        assert_eq!(without.pin.nth(), None, "the two keys are optional");
    }

    #[test]
    fn a_place_among_the_targets_is_refused_unless_it_is_whole_in_range_and_names_a_target() {
        let on_screen = |extra: &str| ADD.replace(r#""text":"#, &format!("{extra}\"text\":"));
        let target = r#""target":"a","#;
        let board = r#"{"op":"add","flow":"f","screen":null,"width":null,"theme":null,"x":1,"y":2,"text":"t","target":"main","target_nth":1,"target_of":1}"#;
        for (body, reason) in [
            (on_screen(&format!(r#"{target}"target_nth":1,"#)), "both"),
            (on_screen(&format!(r#"{target}"target_of":1,"#)), "both"),
            (
                on_screen(&format!(r#"{target}"target_nth":3,"target_of":2,"#)),
                "from 1 to target_of",
            ),
            (
                on_screen(&format!(r#"{target}"target_nth":1,"target_of":100001,"#)),
                "from 1 to 100000",
            ),
            (on_screen(r#""target_nth":1,"target_of":1,"#), "empty"),
            (
                on_screen(r#""target":" \n ","target_nth":1,"target_of":1,"#),
                "empty",
            ),
            (board.to_owned(), "on the board"),
        ] {
            let Err(Refusal::Invalid(message)) = op(&body) else {
                panic!("not refused: {body}");
            };
            assert!(message.contains(reason), "{reason}: {message}");
        }
    }

    #[test]
    fn the_reviewer_speaks_in_every_operation_that_has_a_voice() {
        assert!(matches!(
            op(r#"{"op":"reply","id":2,"text":"hm"}"#),
            Ok(Op::Reply {
                by: Author::Reviewer,
                ..
            })
        ));
        assert!(matches!(
            op(r#"{"op":"resolve","id":2,"text":"ok"}"#),
            Ok(Op::SetStatus {
                to: Status::Resolved,
                by: Author::Reviewer,
                note: Some(_),
                ..
            })
        ));
        assert!(matches!(
            op(r#"{"op":"reopen","id":2}"#),
            Ok(Op::SetStatus {
                to: Status::Open,
                by: Author::Reviewer,
                note: None,
                ..
            })
        ));
        assert!(matches!(
            op(r#"{"op":"resolve","id":2,"text":"   "}"#),
            Ok(Op::SetStatus { note: None, .. })
        ));
        assert!(matches!(
            op(r#"{"op":"delete","id":2}"#),
            Ok(Op::Delete { .. })
        ));
        assert!(matches!(
            op(r#"{"op":"edit","id":2,"text":"x"}"#),
            Ok(Op::Edit { .. })
        ));
    }

    #[test]
    fn the_client_cannot_set_who_spoke_or_when() {
        for body in [
            r#"{"op":"reply","id":2,"text":"hm","by":"agent"}"#,
            r#"{"op":"reply","id":2,"text":"hm","at":"2020-01-01T00:00:00Z"}"#,
            r#"{"op":"resolve","id":2,"by":"agent"}"#,
            &ADD.replace(
                r#""op":"add","#,
                r#""op":"add","id":9,"status":"resolved","at":"2020-01-01T00:00:00Z","#,
            ),
            &ADD.replace(r#""op":"add","#, r#""op":"add","replies":[],"#),
        ] {
            assert!(matches!(op(body), Err(Refusal::Invalid(_))), "{body}");
        }
    }

    #[test]
    fn a_body_that_does_not_fit_is_refused_without_quoting_it() {
        let marker = "zq-private-marker-9";
        for body in [
            format!(
                r#"{{"op":"add","flow":"f","screen":null,"width":null,"theme":null,"x":"{marker}","y":2,"text":"t"}}"#
            ),
            format!(r#"{{"op":"edit","id":1,"text":"t","{marker}":1}}"#),
            format!(r#"{{"op":"{marker}","id":1}}"#),
            format!(r#"["{marker}"]"#),
            format!(r#"{{"op":"delete","id":"{marker}"}}"#),
            marker.to_string(),
            format!(
                r#"{{"op":"add","flow":"{marker}!","screen":null,"width":null,"theme":null,"x":1,"y":2,"text":"t"}}"#
            ),
        ] {
            let refusal = op(&body).unwrap_err();
            assert!(!refusal.message().contains(marker), "{}", refusal.message());
        }
    }

    #[test]
    fn a_missing_key_is_refused_even_when_null_would_do() {
        let no_screen =
            r#"{"op":"add","flow":"f","width":null,"theme":null,"x":1,"y":2,"text":"t"}"#;
        assert!(op(no_screen).is_err());
        assert!(op(r#"{"op":"edit","id":1}"#).is_err());
        assert!(op(r#"{"id":1}"#).is_err());
        assert!(op(r#"{"op":"nope"}"#).is_err());
    }

    #[test]
    fn numbers_must_be_whole_and_in_range_and_text_within_its_limit() {
        for body in [
            r#"{"op":"edit","id":0,"text":"t"}"#,
            r#"{"op":"edit","id":1.5,"text":"t"}"#,
            r#"{"op":"edit","id":1,"text":"   "}"#,
            r#"{"op":"delete","id":-3}"#,
            &ADD.replace(r#""x":1"#, r#""x":99999999999"#),
            &ADD.replace(r#""width":1280"#, r#""width":0"#),
            &ADD.replace(r#""theme":"dark""#, r#""theme":"blue""#),
            &ADD.replace(r#""theme":"dark""#, r#""theme":null"#),
            &ADD.replace("fix it", &"x".repeat(MAX_TEXT + 1)),
        ] {
            assert!(op(body).is_err(), "{body}");
        }
        assert!(op(&ADD.replace("fix it", &"x".repeat(MAX_TEXT))).is_ok());
    }
}
