use super::model::{
    Author, Comment, CommentFile, CommentId, MAX_COMMENTS, Pin, Reply, Status, Target, TargetText,
    Text,
};
use crate::names::FlowId;
use crate::refusal::Refusal;
use crate::stamp::Stamp;

/// What a reviewer wrote when they dropped a pin. The server gives it a number, a status and a
/// time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewComment {
    pub flow: FlowId,
    pub pin: Pin,
    pub target: Target,
    pub target_text: TargetText,
    pub text: Text,
}

/// A change to the comments of one board. Whoever speaks in a reply is part of the operation, and
/// the endpoint of the server builds only operations that the reviewer speaks in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Add(NewComment),
    Edit {
        id: CommentId,
        text: Text,
    },
    Reply {
        id: CommentId,
        by: Author,
        text: Text,
    },
    /// Resolve or reopen. A note becomes a reply only when the status changes.
    SetStatus {
        id: CommentId,
        to: Status,
        by: Author,
        note: Option<Text>,
    },
    Delete {
        id: CommentId,
    },
    /// Delete every resolved comment, as if each had been deleted in turn.
    Prune,
}

/// The file after an operation, or the reason it cannot be made. A file is changed only by this
/// function, so `Ok` is always a file that the format accepts.
pub fn apply(mut file: CommentFile, op: Op, at: Stamp) -> Result<CommentFile, Refusal> {
    match op {
        Op::Add(new) => {
            if file.comments.len() >= MAX_COMMENTS {
                return Err(Refusal::invalid(format!(
                    "a board has at most {MAX_COMMENTS} comments"
                )));
            }
            let id = file
                .next_id()
                .ok_or_else(|| Refusal::invalid("no comment number is left on this board"))?;
            file.comments.push(Comment {
                id,
                status: Status::Open,
                flow: new.flow,
                pin: new.pin,
                target: new.target,
                target_text: new.target_text,
                text: new.text,
                at,
                replies: Vec::new(),
            });
            file.retired = None;
        }
        Op::Edit { id, text } => file.comment_mut(id)?.text = text,
        Op::Reply { id, by, text } => file.comment_mut(id)?.push_reply(Reply { at, by, text })?,
        Op::SetStatus { id, to, by, note } => {
            let comment = file.comment_mut(id)?;
            if comment.status != to {
                comment.status = to;
                if let Some(text) = note {
                    comment.push_reply(Reply { at, by, text })?;
                }
            }
        }
        Op::Delete { id } => remove(&mut file, id)?,
        Op::Prune => {
            let resolved: Vec<CommentId> = file
                .comments
                .iter()
                .filter(|c| c.status == Status::Resolved)
                .map(|c| c.id)
                .collect();
            for id in resolved {
                remove(&mut file, id)?;
            }
        }
    }
    Ok(file)
}

/// Removes a comment with its replies. The file keeps the number back when the comment was above
/// every comment left.
fn remove(file: &mut CommentFile, id: CommentId) -> Result<(), Refusal> {
    let position = file.position(id)?;
    file.comments.remove(position);
    let gone = file.retired.map_or(id, |retired| retired.max(id));
    let top = file.comments.iter().map(|c| c.id).max();
    file.retired = top.filter(|top| gone > *top).map(|_| gone);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comments::model::{Theme, Width};

    fn stamp(text: &str) -> Stamp {
        Stamp::parse(text).unwrap()
    }

    fn new(text: &str) -> Op {
        Op::Add(NewComment {
            flow: FlowId::parse("running").unwrap(),
            pin: Pin::from_parts(Some("a.html".into()), Some(1280), Some(Theme::Dark), 10, 20)
                .unwrap(),
            target: Target::empty(),
            target_text: TargetText::empty(),
            text: Text::parse(text).unwrap(),
        })
    }

    fn id(n: i64) -> CommentId {
        CommentId::new(n).unwrap()
    }

    fn with_comments(count: i64) -> CommentFile {
        let mut file = CommentFile::default();
        for n in 1..=count {
            file = apply(file, new(&format!("c{n}")), stamp("2026-12-01T10:00:00Z")).unwrap();
        }
        file
    }

    fn ids(file: &CommentFile) -> Vec<u32> {
        file.comments.iter().map(|c| c.id.get()).collect()
    }

    #[test]
    fn an_added_comment_is_open_and_stamped_by_the_clock_it_was_given() {
        let at = stamp("2026-12-01T14:20:05Z");
        let file = apply(CommentFile::default(), new("fix"), at).unwrap();
        let comment = &file.comments[0];
        assert_eq!(comment.id, id(1));
        assert_eq!(comment.status, Status::Open);
        assert_eq!(comment.at, at);
        assert!(comment.replies.is_empty());
        assert!(
            matches!(&comment.pin, Pin::Screen { width, .. } if *width == Width::new(1280).unwrap())
        );
    }

    #[test]
    fn a_number_is_one_more_than_the_largest_the_file_has_held() {
        let at = stamp("2026-12-01T10:00:00Z");
        let file = with_comments(3);
        assert_eq!(ids(&file), [1, 2, 3]);

        let file = apply(file, Op::Delete { id: id(3) }, at).unwrap();
        assert_eq!(ids(&file), [1, 2]);
        assert_eq!(file.retired, Some(id(3)));
        let file = apply(file, new("again"), at).unwrap();
        assert_eq!(ids(&file), [1, 2, 4], "3 stays unused");
        assert_eq!(file.retired, None, "the new number holds the same fact");

        let file = apply(file, Op::Delete { id: id(1) }, at).unwrap();
        assert_eq!(
            file.retired, None,
            "a comment above 1 holds its number back already"
        );
        let file = apply(file, new("next"), at).unwrap();
        assert_eq!(ids(&file), [2, 4, 5]);
    }

    #[test]
    fn deleting_the_top_two_comments_in_turn_keeps_the_larger_number_back() {
        let at = stamp("2026-12-01T10:00:00Z");
        let file = with_comments(3);
        let file = apply(file, Op::Delete { id: id(3) }, at).unwrap();
        let file = apply(file, Op::Delete { id: id(2) }, at).unwrap();
        assert_eq!(file.retired, Some(id(3)));
        assert_eq!(file.next_id(), Some(id(4)));
    }

    fn resolved(file: CommentFile, numbers: &[i64]) -> CommentFile {
        numbers.iter().fold(file, |file, n| {
            let op = Op::SetStatus {
                id: id(*n),
                to: Status::Resolved,
                by: Author::Agent,
                note: Some(Text::parse("done").unwrap()),
            };
            apply(file, op, stamp("2026-12-01T11:00:00Z")).unwrap()
        })
    }

    #[test]
    fn a_prune_is_a_delete_of_every_resolved_comment_in_any_order() {
        let at = stamp("2026-12-01T12:00:00Z");
        for mask in 0..(1 << 5) {
            let numbers: Vec<i64> = (1..=5).filter(|n| mask & (1 << (n - 1)) != 0).collect();
            let file = resolved(with_comments(5), &numbers);
            let delete_each = |order: Vec<i64>| {
                order.into_iter().fold(file.clone(), |file, n| {
                    apply(file, Op::Delete { id: id(n) }, at).unwrap()
                })
            };
            let pruned = apply(file.clone(), Op::Prune, at).unwrap();
            assert_eq!(
                pruned,
                delete_each(numbers.clone()),
                "resolved {numbers:?}, deleted from the lowest number"
            );
            assert_eq!(
                pruned,
                delete_each(numbers.iter().rev().copied().collect()),
                "resolved {numbers:?}, deleted from the highest number"
            );
            let kept: Vec<u32> = (1..=5)
                .filter(|n| !numbers.contains(&i64::from(*n)))
                .collect();
            assert_eq!(ids(&pruned), kept, "resolved {numbers:?}");
        }
    }

    #[test]
    fn a_prune_keeps_the_open_comments_whole_and_takes_the_replies_of_a_resolved_one() {
        let at = stamp("2026-12-01T12:00:00Z");
        let file = resolved(with_comments(3), &[2]);
        assert_eq!(file.comments[1].replies.len(), 1);
        let open = [file.comments[0].clone(), file.comments[2].clone()];
        let pruned = apply(file, Op::Prune, at).unwrap();
        assert_eq!(pruned.comments, open);
        assert_eq!(pruned.retired, None, "3 is still there to hold 3 back");
    }

    #[test]
    fn a_prune_keeps_the_number_of_the_top_resolved_comment_back() {
        let at = stamp("2026-12-01T12:00:00Z");
        let pruned = apply(resolved(with_comments(3), &[3]), Op::Prune, at).unwrap();
        assert_eq!(ids(&pruned), [1, 2]);
        assert_eq!(pruned.retired, Some(id(3)));
        assert_eq!(pruned.next_id(), Some(id(4)));

        let held = apply(pruned, Op::Delete { id: id(1) }, at).unwrap();
        assert_eq!(held.retired, Some(id(3)));
        let again = apply(resolved(held, &[2]), Op::Prune, at).unwrap();
        assert!(again.comments.is_empty());
        assert_eq!(again.retired, None, "no comment is left to hold a number");
    }

    #[test]
    fn a_prune_of_nothing_resolved_changes_nothing() {
        let at = stamp("2026-12-01T12:00:00Z");
        let held = apply(with_comments(3), Op::Delete { id: id(3) }, at).unwrap();
        assert_eq!(held.retired, Some(id(3)));
        assert_eq!(apply(held.clone(), Op::Prune, at).unwrap(), held);
        let empty = CommentFile::default();
        assert_eq!(apply(empty.clone(), Op::Prune, at).unwrap(), empty);
    }

    #[test]
    fn a_reply_is_added_at_the_end_and_names_who_spoke() {
        let file = with_comments(2);
        let at = stamp("2026-12-01T15:00:00Z");
        let file = apply(
            file,
            Op::Reply {
                id: id(2),
                by: Author::Agent,
                text: Text::parse("done").unwrap(),
            },
            at,
        )
        .unwrap();
        assert!(file.comments[0].replies.is_empty());
        let reply = &file.comments[1].replies[0];
        assert_eq!(
            (reply.at, reply.by, reply.text.as_str()),
            (at, Author::Agent, "done")
        );
    }

    #[test]
    fn resolving_sets_the_status_and_adds_the_note_once() {
        let at = stamp("2026-12-01T15:00:00Z");
        let resolve = || Op::SetStatus {
            id: id(1),
            to: Status::Resolved,
            by: Author::Agent,
            note: Some(Text::parse("margin is 8px now").unwrap()),
        };
        let once = apply(with_comments(1), resolve(), at).unwrap();
        assert_eq!(once.comments[0].status, Status::Resolved);
        assert_eq!(once.comments[0].replies.len(), 1);

        let twice = apply(once.clone(), resolve(), at).unwrap();
        assert_eq!(twice, once, "resolving a resolved comment changes nothing");

        let reopened = apply(
            once,
            Op::SetStatus {
                id: id(1),
                to: Status::Open,
                by: Author::Reviewer,
                note: None,
            },
            at,
        )
        .unwrap();
        assert_eq!(reopened.comments[0].status, Status::Open);
        assert_eq!(reopened.comments[0].replies.len(), 1, "no note, no reply");
    }

    #[test]
    fn an_edit_changes_the_text_and_keeps_the_time_and_the_replies() {
        let file = with_comments(1);
        let before = file.comments[0].clone();
        let edited = apply(
            file,
            Op::Edit {
                id: id(1),
                text: Text::parse("better words").unwrap(),
            },
            stamp("2027-01-01T00:00:00Z"),
        )
        .unwrap();
        assert_eq!(edited.comments[0].text.as_str(), "better words");
        assert_eq!(edited.comments[0].at, before.at);
    }

    #[test]
    fn a_comment_that_is_not_there_is_not_found_and_the_file_is_untouched() {
        let file = with_comments(1);
        let at = stamp("2026-12-01T10:00:00Z");
        for op in [
            Op::Edit {
                id: id(9),
                text: Text::parse("x").unwrap(),
            },
            Op::Reply {
                id: id(9),
                by: Author::Agent,
                text: Text::parse("x").unwrap(),
            },
            Op::SetStatus {
                id: id(9),
                to: Status::Resolved,
                by: Author::Agent,
                note: None,
            },
            Op::Delete { id: id(9) },
        ] {
            assert!(matches!(
                apply(file.clone(), op, at),
                Err(Refusal::NotFound(_))
            ));
        }
    }

    #[test]
    fn a_board_holds_at_most_two_thousand_comments_and_a_comment_two_hundred_replies() {
        let at = stamp("2026-12-01T10:00:00Z");
        let full = with_comments(MAX_COMMENTS as i64);
        assert!(matches!(
            apply(full, new("one more"), at),
            Err(Refusal::Invalid(_))
        ));

        let mut file = with_comments(1);
        for n in 0..200 {
            file = apply(
                file,
                Op::Reply {
                    id: id(1),
                    by: Author::Agent,
                    text: Text::parse(&format!("r{n}")).unwrap(),
                },
                at,
            )
            .unwrap();
        }
        let refused = apply(
            file,
            Op::Reply {
                id: id(1),
                by: Author::Agent,
                text: Text::parse("too many").unwrap(),
            },
            at,
        );
        assert!(matches!(refused, Err(Refusal::Invalid(_))));
    }
}
