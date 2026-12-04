//! The check of every comment file under the design folder: each line is a comment, and each
//! comment points at something its board still has.

use crate::board::{Board, Frame};
use crate::comments::{Comment, Pin, Status, scan};
use crate::names::{BoardName, ProductName};
use crate::paths::{Design, Found, Place};
use crate::refusal::Refusal;
use crate::resolve::{Unresolved, resolve_comment};
use std::fmt;
use std::fs;
use std::io;

/// The word in brackets that names this check in a problem line, where the check of the pages
/// names a rule.
pub const TAG: &str = "comment";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The path from the design folder, such as `almanac/comments/desktop-activity.jsonl`.
    pub file: String,
    pub line: usize,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: [{TAG}] {}", self.file, self.line, self.message)
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub problems: Vec<Problem>,
    /// What a person may want to know and the check does not fail on: an open comment whose
    /// element is no longer in its screen, as pages change after a comment is made.
    pub warnings: Vec<Problem>,
    pub files: usize,
    pub comments: usize,
}

/// What one comment file holds: its comments, and its problems and warnings as (line, message).
#[derive(Default)]
struct FileReport {
    comments: usize,
    problems: Vec<(usize, String)>,
    warnings: Vec<(usize, String)>,
}

pub fn check(design: &Design) -> io::Result<Report> {
    let mut report = Report::default();
    for found in design.comment_files()? {
        report.files += 1;
        let file = format!("{}/comments/{}.jsonl", found.product, found.board);
        let checked = check_file(design, &found);
        report.comments += checked.comments;
        let at = |(line, message)| Problem {
            file: file.clone(),
            line,
            message,
        };
        report.problems.extend(checked.problems.into_iter().map(at));
        report.warnings.extend(checked.warnings.into_iter().map(at));
    }
    Ok(report)
}

/// The place of the board that a comment file belongs to, or the message for line 1 when the file
/// cannot be tied to one.
pub fn locate(design: &Design, found: &Found) -> Result<Place, String> {
    let (Ok(product), Ok(board)) = (
        ProductName::parse(&found.product),
        BoardName::parse(&found.board),
    ) else {
        return Err(
            "the product and the file name must be lower case words joined by \
                    dashes, so no board has this name"
                .to_owned(),
        );
    };
    design.place(&product, &board).map_err(|refusal| match refusal {
        Refusal::NotFound(_) => format!(
            "there is no board {product}/boards/{board}.html, so these comments point at nothing"
        ),
        refusal => refusal.to_string(),
    })
}

fn check_file(design: &Design, found: &Found) -> FileReport {
    let failed = |message: String| FileReport {
        problems: vec![(1, message)],
        ..FileReport::default()
    };
    let place = match locate(design, found) {
        Ok(place) => place,
        Err(message) => return failed(message),
    };
    let Ok(data) = fs::read(&place.file) else {
        return failed("the file cannot be read".to_owned());
    };
    let scanned = scan(&data);
    let mut problems: Vec<(usize, String)> = scanned
        .problems
        .iter()
        .map(|p| (p.line, p.message.clone()))
        .collect();
    let html = fs::read(&place.page)
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
    let board = Board::parse(&html);
    let mut warnings = Vec::new();
    for (line, comment) in &scanned.entries {
        if let Some(message) = pointing_problem(&board, comment) {
            problems.push((*line, message));
        } else if let Some(message) = element_warning(design, &place, comment) {
            warnings.push((*line, message));
        }
    }
    problems.sort();
    FileReport {
        comments: scanned.entries.len(),
        problems,
        warnings,
    }
}

/// Why an open comment on a screen no longer names an element of it, or `None` when it does, or
/// names none, or is resolved: a resolved comment was answered, and its answer may be the very
/// change that moved the element.
fn element_warning(design: &Design, place: &Place, comment: &Comment) -> Option<String> {
    if comment.status != Status::Open {
        return None;
    }
    match resolve_comment(design, &place.product, comment) {
        Err(Unresolved::OnTheBoard | Unresolved::NoTarget) | Ok(_) => None,
        Err(why) => Some(format!(
            "the element this pin was on cannot be found in its screen: {why}"
        )),
    }
}

/// Why a comment points at nothing its board has, or `None` when it does.
fn pointing_problem(board: &Board, comment: &Comment) -> Option<String> {
    let id = comment.flow.as_str();
    let Some(flow) = board.flow(id) else {
        let known: Vec<&str> = board.flows.iter().map(|f| f.id.as_str()).collect();
        return Some(format!(
            "flow {id} is not a state of this board (its states: {})",
            or_none(&known, "none")
        ));
    };
    let Pin::Screen {
        screen,
        width,
        theme,
        ..
    } = &comment.pin
    else {
        return None;
    };
    let ours: Vec<&Frame> = flow
        .frames
        .iter()
        .filter(|f| f.screen == screen.as_str())
        .collect();
    if ours.is_empty() {
        let mut shown: Vec<&str> = flow.frames.iter().map(|f| f.screen.as_str()).collect();
        shown.dedup();
        return Some(format!(
            "the state {id} shows no frame of {screen} (it shows: {})",
            or_none(&shown, "no screen")
        ));
    }
    let wide: Vec<&&Frame> = ours
        .iter()
        .filter(|f| f.width == Some(width.get()))
        .collect();
    if wide.is_empty() {
        let widths: Vec<String> = ours
            .iter()
            .filter_map(|f| f.width.map(|w| w.to_string()))
            .collect();
        let widths: Vec<&str> = widths.iter().map(String::as_str).collect();
        return Some(format!(
            "no frame of {screen} in the state {id} is {} wide (its widths: {})",
            width.get(),
            or_none(&widths, "none")
        ));
    }
    if !wide.iter().any(|f| f.theme == Some(*theme)) {
        return Some(format!(
            "no frame of {screen} at {} in the state {id} is pinned to the {theme} theme",
            width.get()
        ));
    }
    None
}

fn or_none(items: &[&str], none: &str) -> String {
    if items.is_empty() {
        none.to_owned()
    } else {
        items.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const BOARD: &str = r#"<section class="board-flow" id="running">
<iframe data-pin="light" src="../screens/run.html#pin-light" width="1280"></iframe>
<iframe data-pin="dark" src="../screens/run.html#pin-dark" width="1280"></iframe>
<iframe data-pin="dark" src="../screens/run.html#pin-dark" width="802"></iframe>
</section><section class="board-flow" id="idle"><iframe data-pin="light" src="../screens/idle.html#pin-light" width="1280"></iframe></section>"#;

    fn comment(id: u32, flow: &str, screen: &str, width: &str, theme: &str) -> String {
        format!(
            r#"{{"id":{id},"status":"open","flow":"{flow}","screen":{screen},"width":{width},"theme":{theme},"x":1,"y":2,"target":"","target_text":"","target_nth":null,"target_of":null,"text":"t","at":"2026-12-01T14:20:05Z","replies":[]}}"#
        )
    }

    fn design(files: &[(&str, &str)]) -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("p/boards")).unwrap();
        fs::write(dir.path().join("p/boards/b.html"), BOARD).unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn problems(files: &[(&str, &str)]) -> Vec<String> {
        let dir = design(files);
        check(&Design::open(dir.path()).unwrap())
            .unwrap()
            .problems
            .iter()
            .map(Problem::to_string)
            .collect()
    }

    fn file(lines: &[String]) -> String {
        lines.iter().map(|l| format!("{l}\n")).collect()
    }

    #[test]
    fn a_tree_with_no_comments_and_a_tree_of_good_ones_have_no_problems() {
        assert!(problems(&[]).is_empty());
        let good = file(&[
            comment(1, "running", r#""run.html""#, "1280", r#""light""#),
            comment(2, "running", r#""run.html""#, "802", r#""dark""#),
            comment(3, "idle", "null", "null", "null"),
        ]);
        assert!(problems(&[("p/comments/b.jsonl", &good)]).is_empty());
        let dir = design(&[("p/comments/b.jsonl", &good)]);
        let report = check(&Design::open(dir.path()).unwrap()).unwrap();
        assert_eq!((report.files, report.comments), (1, 3));
    }

    #[test]
    fn a_line_that_does_not_parse_is_a_problem_with_its_line() {
        let text = format!("{}\nnot json\n", comment(1, "idle", "null", "null", "null"));
        let found = problems(&[("p/comments/b.jsonl", &text)]);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].starts_with("p/comments/b.jsonl:2: [comment] this line is not valid JSON")
        );
    }

    #[test]
    fn a_number_used_twice_is_a_problem() {
        let line = comment(1, "idle", "null", "null", "null");
        let found = problems(&[("p/comments/b.jsonl", &file(&[line.clone(), line]))]);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].contains(":2: [comment] id 1 is already used on line 1"),
            "{found:?}"
        );
    }

    #[test]
    fn a_file_for_a_board_that_does_not_exist_is_a_problem() {
        let text = file(&[comment(1, "idle", "null", "null", "null")]);
        let found = problems(&[("p/comments/gone.jsonl", &text)]);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].contains("there is no board p/boards/gone.html"),
            "{found:?}"
        );
    }

    #[test]
    fn a_state_the_board_does_not_have_is_a_problem() {
        let text = file(&[comment(1, "nope", "null", "null", "null")]);
        let found = problems(&[("p/comments/b.jsonl", &text)]);
        assert_eq!(found.len(), 1);
        assert!(
            found[0].contains("flow nope is not a state of this board (its states: running, idle)")
        );
    }

    #[test]
    fn a_screen_width_or_theme_that_no_frame_of_the_state_has_is_a_problem() {
        let text = file(&[
            comment(1, "running", r#""idle.html""#, "1280", r#""light""#),
            comment(2, "running", r#""run.html""#, "999", r#""light""#),
            comment(3, "running", r#""run.html""#, "802", r#""light""#),
            comment(4, "idle", r#""run.html""#, "1280", r#""light""#),
        ]);
        let found = problems(&[("p/comments/b.jsonl", &text)]);
        assert_eq!(found.len(), 4, "{found:#?}");
        assert!(
            found[0].contains(":1:")
                && found[0].contains("shows no frame of idle.html (it shows: run.html")
        );
        assert!(
            found[1].contains(":2:")
                && found[1].contains("is 999 wide (its widths: 1280, 1280, 802)")
        );
        assert!(
            found[2].contains(":3:")
                && found[2].contains("at 802 in the state running is pinned to the light theme")
        );
        assert!(
            found[3].contains(":4:")
                && found[3].contains("shows no frame of run.html (it shows: idle.html)")
        );
    }

    #[test]
    fn a_file_named_outside_the_rules_is_a_problem_and_a_temporary_file_is_not_looked_at() {
        let text = file(&[comment(1, "idle", "null", "null", "null")]);
        let found = problems(&[
            ("p/comments/Bad_Name.jsonl", &text),
            ("p/comments/.b.jsonl.1-1.tmp", "garbage"),
        ]);
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("p/comments/Bad_Name.jsonl:1:"));
    }
}
