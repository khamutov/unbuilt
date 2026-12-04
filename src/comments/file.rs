//! The file of a board's comments: one JSON object on each line, its keys in a fixed order, so
//! that a diff in git shows one changed line for a changed comment.
//!
//! The keys are `id status flow screen width theme x y target target_text target_nth target_of
//! text at replies`. A
//! reply is `at by text`. A last line `{"deleted":N}` may follow the comments. Reading a file this
//! module wrote and writing it back gives the same bytes.

use super::model::{
    Author, Comment, CommentFile, CommentId, MAX_COMMENTS, Nth, Pin, Reply, Status, Target,
    TargetText, Text, Theme,
};
use crate::names::FlowId;
use crate::refusal::Refusal;
use crate::stamp::Stamp;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::HashMap;
use std::fmt;

/// A comment as one line spells it. The order of the fields is the order of the keys on the line.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommentWire {
    id: i64,
    status: Status,
    flow: String,
    #[serde(deserialize_with = "present")]
    screen: Option<String>,
    #[serde(deserialize_with = "present")]
    width: Option<i64>,
    #[serde(deserialize_with = "present")]
    theme: Option<Theme>,
    x: i64,
    y: i64,
    target: String,
    target_text: String,
    #[serde(deserialize_with = "present")]
    target_nth: Option<i64>,
    #[serde(deserialize_with = "present")]
    target_of: Option<i64>,
    text: String,
    at: String,
    replies: Vec<ReplyWire>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplyWire {
    at: String,
    by: Author,
    text: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RetiredWire {
    deleted: i64,
}

/// A key that may hold `null` but must be there: serde would read a missing `Option` as `None`.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer)
}

impl From<&Comment> for CommentWire {
    fn from(comment: &Comment) -> Self {
        let (screen, width, theme) = match &comment.pin {
            Pin::Screen {
                screen,
                width,
                theme,
                ..
            } => (
                Some(screen.as_str().to_owned()),
                Some(i64::from(width.get())),
                Some(*theme),
            ),
            Pin::Board { .. } => (None, None, None),
        };
        let point = comment.pin.point();
        let nth = comment.pin.nth();
        CommentWire {
            id: i64::from(comment.id.get()),
            status: comment.status,
            flow: comment.flow.as_str().to_owned(),
            screen,
            width,
            theme,
            x: i64::from(point.x),
            y: i64::from(point.y),
            target: comment.target.as_str().to_owned(),
            target_text: comment.target_text.as_str().to_owned(),
            target_nth: nth.map(|n| i64::from(n.nth())),
            target_of: nth.map(|n| i64::from(n.of())),
            text: comment.text.as_str().to_owned(),
            at: comment.at.to_string(),
            replies: comment
                .replies
                .iter()
                .map(|reply| ReplyWire {
                    at: reply.at.to_string(),
                    by: reply.by,
                    text: reply.text.as_str().to_owned(),
                })
                .collect(),
        }
    }
}

impl TryFrom<CommentWire> for Comment {
    type Error = Refusal;

    fn try_from(wire: CommentWire) -> Result<Self, Refusal> {
        let replies = wire
            .replies
            .into_iter()
            .map(|reply| {
                Ok(Reply {
                    at: Stamp::parse(&reply.at)?,
                    by: reply.by,
                    text: Text::parse(&reply.text)?,
                })
            })
            .collect::<Result<Vec<_>, Refusal>>()?;
        if replies.len() > super::model::MAX_REPLIES {
            return Err(Refusal::invalid(format!(
                "a comment has at most {} replies",
                super::model::MAX_REPLIES
            )));
        }
        let target = Target::parse("target", &wire.target)?;
        let nth = Nth::from_parts(wire.target_nth, wire.target_of)?;
        Ok(Comment {
            id: CommentId::new(wire.id)?,
            status: wire.status,
            flow: FlowId::parse(&wire.flow)?,
            pin: Pin::from_parts(wire.screen, wire.width, wire.theme, wire.x, wire.y)?
                .with_element(&target, nth)?,
            target,
            target_text: TargetText::parse("target_text", &wire.target_text)?,
            text: Text::parse(&wire.text)?,
            at: Stamp::parse(&wire.at)?,
            replies,
        })
    }
}

/// A comment is one JSON object, in the key order of the file, wherever it is written.
impl Serialize for Comment {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        CommentWire::from(self).serialize(serializer)
    }
}

/// A line of a file that is not a comment, with its number from 1.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineProblem {
    pub line: usize,
    pub message: String,
}

/// Every line of a file read, and every problem found, so that a check can list them all.
#[derive(Debug)]
pub struct Scan {
    /// Each comment with the number of its line.
    pub entries: Vec<(usize, Comment)>,
    pub retired: Option<CommentId>,
    pub problems: Vec<LineProblem>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct BrokenFile(pub Vec<LineProblem>);

impl fmt::Display for BrokenFile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lines: Vec<String> = self
            .0
            .iter()
            .map(|p| format!("line {}: {}", p.line, p.message))
            .collect();
        f.write_str(&lines.join("; "))
    }
}

impl std::error::Error for BrokenFile {}

enum Line {
    Comment(Comment),
    Retired(CommentId),
}

fn read_line(raw: &[u8]) -> Result<Line, String> {
    let text = std::str::from_utf8(raw).map_err(|_| "this line is not UTF-8".to_owned())?;
    match serde_json::from_str::<CommentWire>(text) {
        Ok(wire) => Comment::try_from(wire)
            .map(Line::Comment)
            .map_err(|refusal| refusal.to_string()),
        Err(error) => match serde_json::from_str::<RetiredWire>(text) {
            Ok(retired) => CommentId::new(retired.deleted)
                .map(Line::Retired)
                .map_err(|refusal| refusal.to_string()),
            Err(_) => Err(describe(&error)),
        },
    }
}

fn describe(error: &serde_json::Error) -> String {
    let text = error.to_string();
    let reason = text
        .rsplit_once(" at line ")
        .map_or(text.as_str(), |(head, _)| head);
    if error.is_data() {
        format!("this line is not a comment ({reason})")
    } else {
        format!("this line is not valid JSON ({reason})")
    }
}

/// Reads every line and never skips one: a line that is not a comment is a problem with its
/// number.
pub fn scan(data: &[u8]) -> Scan {
    let mut lines: Vec<&[u8]> = data.split(|b| *b == b'\n').collect();
    if lines.last().is_some_and(|last| last.is_empty()) {
        lines.pop();
    }
    let mut entries: Vec<(usize, Comment)> = Vec::new();
    let mut problems = Vec::new();
    let mut first_line: HashMap<CommentId, usize> = HashMap::new();
    let mut retired: Option<(usize, CommentId)> = None;
    let mut problem = |line: usize, message: String| problems.push(LineProblem { line, message });

    for (at, raw) in lines.iter().enumerate() {
        let line = at + 1;
        match read_line(raw) {
            Err(message) => problem(line, message),
            Ok(Line::Retired(id)) => match retired {
                Some((earlier, _)) => problem(
                    line,
                    format!("the deleted number is already on line {earlier}"),
                ),
                None => retired = Some((line, id)),
            },
            Ok(Line::Comment(comment)) => {
                if let Some(earlier) = first_line.get(&comment.id) {
                    problem(
                        line,
                        format!("id {} is already used on line {earlier}", comment.id),
                    );
                } else {
                    first_line.insert(comment.id, line);
                    entries.push((line, comment));
                }
            }
        }
    }
    if let Some((line, _)) = entries.get(MAX_COMMENTS) {
        problem(*line, format!("a file has at most {MAX_COMMENTS} comments"));
    }
    if let Some((line, id)) = retired {
        if line != lines.len() {
            problem(line, "the deleted number must be the last line".to_owned());
        }
        if entries.iter().any(|(_, c)| c.id >= id) {
            problem(
                line,
                "the deleted number must be above every comment's number, or it holds back nothing"
                    .to_owned(),
            );
        }
    }
    problems.sort();
    Scan {
        entries,
        retired: retired.map(|(_, id)| id),
        problems,
    }
}

pub fn parse(data: &[u8]) -> Result<CommentFile, BrokenFile> {
    let found = scan(data);
    if !found.problems.is_empty() {
        return Err(BrokenFile(found.problems));
    }
    Ok(CommentFile {
        comments: found.entries.into_iter().map(|(_, c)| c).collect(),
        retired: found.retired,
    })
}

/// The file as it is written: a line for each comment, then the deleted number if one is kept,
/// and a newline after every line. A file with no comment renders as nothing at all, and the
/// store removes it.
pub fn render(file: &CommentFile) -> Result<String, serde_json::Error> {
    let mut out = String::new();
    for comment in &file.comments {
        out.push_str(&serde_json::to_string(comment)?);
        out.push('\n');
    }
    if let (Some(retired), false) = (file.retired, file.comments.is_empty()) {
        out.push_str(&format!("{{\"deleted\":{retired}}}\n"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comments::Point;
    use crate::comments::ops::{NewComment, Op, apply};

    const LINE_1: &str = concat!(
        r#"{"id":1,"status":"open","flow":"running","screen":"desktop-activity-running.html","#,
        r#""width":1280,"theme":"dark","x":120,"y":340,"target":"a.al-pool__link","#,
        r#""target_text":"Open","target_nth":2,"target_of":5,"text":"Make the link bigger","#,
        r#""at":"2026-12-01T14:20:05Z","replies":[]}"#
    );
    const LINE_2: &str = concat!(
        r#"{"id":3,"status":"resolved","flow":"full","screen":null,"width":null,"theme":null,"#,
        r#""x":-4,"y":9,"target":"","target_text":"","target_nth":null,"target_of":null,"#,
        r#""text":"Two\nlines, \"quoted\", é","#,
        r#""at":"2026-12-01T14:21:00Z","replies":[{"at":"2026-12-01T15:00:00Z","by":"agent","text":"Done"}]}"#
    );

    fn sample() -> String {
        format!("{LINE_1}\n{LINE_2}\n{{\"deleted\":5}}\n")
    }

    #[test]
    fn a_file_reads_and_writes_back_to_the_same_bytes() {
        let data = sample();
        let file = parse(data.as_bytes()).unwrap();
        assert_eq!(file.comments.len(), 2);
        assert_eq!(file.retired, Some(CommentId::new(5).unwrap()));
        assert_eq!(render(&file).unwrap(), data);
    }

    #[test]
    fn a_comment_reads_into_the_shape_of_its_pin() {
        let file = parse(sample().as_bytes()).unwrap();
        assert!(
            matches!(&file.comments[0].pin, Pin::Screen { theme: Theme::Dark, point, .. } if *point == Point { x: 120, y: 340 })
        );
        assert_eq!(file.comments[0].pin.nth(), Some(Nth::new(2, 5).unwrap()));
        assert_eq!(file.comments[1].pin.nth(), None);
        assert!(matches!(&file.comments[1].pin, Pin::Board { point } if point.x == -4));
        assert_eq!(file.comments[1].text.as_str(), "Two\nlines, \"quoted\", é");
    }

    #[test]
    fn the_keys_come_in_the_fixed_order_after_every_operation() {
        let at = Stamp::parse("2026-12-01T14:20:05Z").unwrap();
        let file = apply(
            CommentFile::default(),
            Op::Add(NewComment {
                flow: FlowId::parse("f").unwrap(),
                pin: Pin::from_parts(None, None, None, 1, 2).unwrap(),
                target: Target::empty(),
                target_text: TargetText::empty(),
                text: Text::parse("t").unwrap(),
            }),
            at,
        )
        .unwrap();
        assert_eq!(
            render(&file).unwrap(),
            concat!(
                r#"{"id":1,"status":"open","flow":"f","screen":null,"width":null,"theme":null,"#,
                r#""x":1,"y":2,"target":"","target_text":"","target_nth":null,"target_of":null,"#,
                r#""text":"t","#,
                r#""at":"2026-12-01T14:20:05Z","replies":[]}"#,
                "\n"
            )
        );
    }

    #[test]
    fn every_bad_line_is_reported_with_its_number_and_none_is_skipped() {
        let broken = [
            LINE_1,
            "not json",
            "",
            &LINE_1.replace(r#""id":1"#, r#""id":1,"extra":1"#),
            &LINE_1.replace(r#""status":"open","#, ""),
            &LINE_1.replace(r#""id":1,"#, r#""id":1,"id":2,"#),
            &LINE_2.replace(r#""screen":null,"#, ""),
            &LINE_1.replace(r#""id":1"#, r#""id":1.5"#),
            &LINE_1.replace("open", "closed"),
            &LINE_1.replace("2026-12-01T14:20:05Z", "yesterday"),
            &LINE_1.replace(
                r#""replies":[]"#,
                r#""replies":[{"at":"2026-12-01T14:20:05Z","by":"me","text":"x"}]"#,
            ),
            &LINE_1.replace("running", "../x"),
            &LINE_1.replace(r#""theme":"dark""#, r#""theme":null"#),
            "[1]",
        ]
        .join("\n");
        let found = scan(broken.as_bytes());
        let lines: Vec<usize> = found.problems.iter().map(|p| p.line).collect();
        assert_eq!(lines, (2..=14).collect::<Vec<_>>(), "{:#?}", found.problems);
        assert_eq!(found.entries.len(), 1);
        assert!(parse(broken.as_bytes()).is_err());
    }

    #[test]
    fn the_place_of_the_target_is_two_numbers_in_range_on_a_screen_and_with_a_target() {
        let key = |from: &str, to: &str| LINE_1.replace(from, to);
        let nth = r#""target_nth":2,"target_of":5"#;
        for (line, reason) in [
            (
                key(nth, r#""target_nth":null,"target_of":5"#),
                "both be numbers or both be null",
            ),
            (
                key(nth, r#""target_nth":2,"target_of":null"#),
                "both be numbers or both be null",
            ),
            (
                key(nth, r#""target_nth":6,"target_of":5"#),
                "target_nth must be a whole number from 1 to target_of",
            ),
            (
                key(nth, r#""target_nth":0,"target_of":5"#),
                "target_nth must be a whole number from 1 to target_of",
            ),
            (
                key(nth, r#""target_nth":1,"target_of":0"#),
                "target_of must be a whole number from 1 to 100000",
            ),
            (
                key(nth, r#""target_nth":1,"target_of":100001"#),
                "target_of must be a whole number from 1 to 100000",
            ),
            (
                key(nth, r#""target_nth":1.5,"target_of":5"#),
                "this line is not a comment",
            ),
            (
                key(r#""target":"a.al-pool__link""#, r#""target":"""#),
                "must be null when target is empty",
            ),
            (
                LINE_2.replace(r#""target_nth":null,"target_of":null"#, nth),
                "must be null for a pin on the board",
            ),
            (key(&format!("{nth},"), ""), "this line is not a comment"),
        ] {
            let found = scan(line.as_bytes());
            assert_eq!(found.problems.len(), 1, "{reason}: {line}");
            assert!(
                found.problems[0].message.contains(reason),
                "{reason}: {:?}",
                found.problems
            );
        }
    }

    #[test]
    fn a_line_that_is_not_utf_8_is_a_problem_and_not_a_panic() {
        let mut data = LINE_1.as_bytes().to_vec();
        data.extend_from_slice(b"\n\xff\xfe\n");
        let found = scan(&data);
        assert_eq!(found.problems.len(), 1);
        assert_eq!(found.problems[0].line, 2);
    }

    #[test]
    fn a_number_used_twice_is_a_problem_on_the_second_line() {
        let data = format!("{LINE_1}\n{LINE_1}\n");
        let found = scan(data.as_bytes());
        assert_eq!(found.problems.len(), 1);
        assert_eq!(found.problems[0].line, 2);
        assert!(found.problems[0].message.contains("line 1"));
    }

    #[test]
    fn the_deleted_number_is_one_last_line_above_every_comment() {
        let not_last = format!("{{\"deleted\":5}}\n{LINE_1}\n");
        assert_eq!(scan(not_last.as_bytes()).problems.len(), 1);
        let twice = format!("{LINE_1}\n{{\"deleted\":5}}\n{{\"deleted\":6}}\n");
        assert!(!scan(twice.as_bytes()).problems.is_empty());
        let below = format!("{LINE_1}\n{{\"deleted\":1}}\n");
        assert_eq!(scan(below.as_bytes()).problems.len(), 1);
        let zero = format!("{LINE_1}\n{{\"deleted\":0}}\n");
        assert!(!scan(zero.as_bytes()).problems.is_empty());
        let fine = format!("{LINE_1}\n{{\"deleted\":2}}\n");
        assert!(scan(fine.as_bytes()).problems.is_empty());
    }

    #[test]
    fn nothing_is_a_file_with_no_comments() {
        assert_eq!(parse(b"").unwrap(), CommentFile::default());
        assert_eq!(render(&CommentFile::default()).unwrap(), "");
    }

    #[test]
    fn a_file_without_a_final_newline_reads_and_is_written_with_one() {
        let file = parse(LINE_1.as_bytes()).unwrap();
        assert_eq!(render(&file).unwrap(), format!("{LINE_1}\n"));
    }

    #[test]
    fn two_thousand_and_one_comments_are_a_problem() {
        let mut data = String::new();
        for n in 1..=2001 {
            data.push_str(&LINE_1.replace(r#""id":1"#, &format!(r#""id":{n}"#)));
            data.push('\n');
        }
        let found = scan(data.as_bytes());
        assert_eq!(found.problems.len(), 1);
        assert_eq!(found.problems[0].line, 2001);
    }

    #[test]
    fn a_comment_serializes_as_one_json_object_for_the_endpoint() {
        let file = parse(sample().as_bytes()).unwrap();
        let value = serde_json::to_value(&file.comments).unwrap();
        assert_eq!(value[0]["id"], 1);
        assert_eq!(value[1]["screen"], serde_json::Value::Null);
        assert_eq!(value[1]["replies"][0]["by"], "agent");
    }
}
