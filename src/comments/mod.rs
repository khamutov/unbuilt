//! The comments of a board. This module is the one owner of their format: what a comment is, which
//! changes can be made to a file of them, how the file reads and writes, and how a request asks
//! for a change. It touches no disk and no network.

mod file;
mod model;
mod ops;
mod request;

pub use file::{BrokenFile, LineProblem, Scan, parse, render, scan};
pub use model::{
    Author, Comment, CommentFile, CommentId, MAX_COMMENTS, MAX_MATCHES, MAX_REPLIES, MAX_TARGET,
    MAX_TARGET_TEXT, MAX_TEXT, Nth, Pin, Point, Reply, Snippet, Status, Target, TargetText, Text,
    Theme, Width,
};
pub use ops::{NewComment, Op, apply};
pub use request::{FIELDS_OF_OPS, op_from_body};
