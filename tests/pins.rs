#![allow(clippy::unwrap_used, clippy::expect_used)]

//! What `unbuilt comments list` and `check` say about the element a pin points at, on the month
//! and day screens of the example, which a test edits the way a design changes after a comment.

mod common;

use common::{Tree, copy_tree};
use std::path::Path;
use unbuilt::cli::run;

struct Ran {
    code: u8,
    out: String,
    err: String,
}

fn design(args: &[&str]) -> Ran {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let argv = std::iter::once("unbuilt").chain(args.iter().copied());
    let code = run(argv, &mut out, &mut err);
    Ran {
        code,
        out: String::from_utf8(out).unwrap(),
        err: String::from_utf8(err).unwrap(),
    }
}

const MONTH: &str = "almanac/screens/month-notes.html";

/// The example, copied, as the design folder of a tree.
fn almanac() -> Tree {
    let tree = Tree {
        dir: tempfile::tempdir().unwrap(),
    };
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples"),
        &tree.path(),
    );
    tree
}

fn root(tree: &Tree) -> String {
    tree.path().to_str().unwrap().to_owned()
}

/// One comment line of the month board, on the month screen, in the wide dark frame.
fn pin(id: u32, target: &str, text: &str, place: Option<(u32, u32)>) -> String {
    let (nth, of) = place.map_or(("null".to_owned(), "null".to_owned()), |(nth, of)| {
        (nth.to_string(), of.to_string())
    });
    format!(
        r#"{{"id":{id},"status":"open","flow":"month-notes","screen":"month-notes.html","width":1280,"theme":"dark","x":120,"y":340,"target":"{target}","target_text":"{text}","target_nth":{nth},"target_of":{of},"text":"Change this","at":"2026-12-03T18:04:45Z","replies":[]}}"#
    )
}

fn comment_file(tree: &Tree, lines: &[String]) {
    tree.put("almanac/comments/month.jsonl", &(lines.join("\n") + "\n"));
}

fn listed(tree: &Tree) -> String {
    let ran = design(&["comments", "list", &root(tree)]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    ran.out
}

/// The lines of one comment's block that start with `element at:`, with the note under it.
fn element_rows(listing: &str, id: u32) -> Vec<String> {
    let head = format!("almanac/month  comment {id}  ");
    let block: Vec<&str> = listing
        .lines()
        .skip_while(|line| !line.starts_with(&head))
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .collect();
    let start = block
        .iter()
        .position(|line| line.starts_with("  element at:"));
    let Some(start) = start else {
        return Vec::new();
    };
    block[start..]
        .iter()
        .enumerate()
        .take_while(|(at, line)| *at == 0 || line.starts_with("               "))
        .map(|(_, line)| (*line).to_owned())
        .collect()
}

/// The lines (counted from 1) of the screen that hold `needle`.
fn lines_with(tree: &Tree, file: &str, needle: &str) -> Vec<usize> {
    tree.read(file)
        .lines()
        .enumerate()
        .filter(|(_, line)| line.contains(needle))
        .map(|(at, _)| at + 1)
        .collect()
}

/// The column of the last `needle` on a line of the screen, counted from 1.
fn column_in(tree: &Tree, file: &str, line: usize, needle: &str) -> usize {
    tree.read(file)
        .lines()
        .nth(line - 1)
        .unwrap()
        .rfind(needle)
        .unwrap()
        + 1
}

fn at(tree: &Tree, file: &str, line: usize, column: usize) -> String {
    format!("  element at:  {}/{file}:{line}:{column}", root(tree))
}

const LINK: &str = r#"<a class="al-day__action"#;

#[test]
fn a_link_that_a_short_selector_shares_with_nine_others_is_named_by_its_line_and_column() {
    let tree = almanac();
    comment_file(
        &tree,
        &[
            pin(1, "a.al-day__action", "Write", Some((4, 10))),
            pin(2, "a.al-day__action", "Edit", Some((2, 10))),
        ],
    );
    let links = lines_with(&tree, MONTH, LINK);
    assert_eq!(
        links.len(),
        10,
        "the example's month screen has ten of them"
    );
    let listing = listed(&tree);

    let fourth = links[3];
    assert_eq!(
        element_rows(&listing, 1),
        [at(
            &tree,
            MONTH,
            fourth,
            column_in(&tree, MONTH, fourth, LINK)
        )],
        "{listing}"
    );
    assert!(
        tree.read(MONTH)
            .lines()
            .nth(fourth - 1)
            .unwrap()
            .contains(">Write</a>"),
        "the fourth day's link is the Write link"
    );
    let second = links[1];
    assert_eq!(
        element_rows(&listing, 2),
        [at(
            &tree,
            MONTH,
            second,
            column_in(&tree, MONTH, second, LINK)
        )]
    );
    assert_ne!(fourth, second);
}

#[test]
fn an_element_with_an_id_and_an_element_named_by_a_path_are_named() {
    let tree = almanac();
    let day = "almanac/screens/day-open.html";
    let on_day = pin(1, "textarea#note", "", Some((1, 1))).replace("month-notes", "day-open");
    tree.put("almanac/comments/day.jsonl", &(on_day + "\n"));
    comment_file(
        &tree,
        &[pin(1, "button.al-button > svg > path", "", Some((2, 2)))],
    );
    let by_id = design(&["comments", "list", &root(&tree), "--board", "day"]).out;
    let note = lines_with(&tree, day, "<textarea")[0];
    assert!(
        by_id.contains(&at(&tree, day, note, 1)),
        "{by_id}\nwanted line {note}"
    );

    let by_path = listed(&tree);
    let next = lines_with(&tree, MONTH, r#"aria-label="Next month""#)[0];
    let column = column_in(&tree, MONTH, next, "<path");
    assert_eq!(
        element_rows(&by_path, 1),
        [at(&tree, MONTH, next, column)],
        "the second path of a button, and not the first, which is the Previous month button's"
    );
}

#[test]
fn a_row_added_above_the_element_is_followed_and_the_listing_says_the_page_changed() {
    let tree = almanac();
    comment_file(&tree, &[pin(1, "a.al-day__action", "Write", Some((4, 10)))]);
    let before = lines_with(&tree, MONTH, LINK)[3];
    let page = tree.read(MONTH);
    let first = page.find("<li class=\"al-day\">").unwrap();
    let row = "<li class=\"al-day\">\n<p class=\"al-day__note\">New</p>\n<div class=\"al-day__side\"><a class=\"al-day__action\" href=\"#\">Edit</a></div>\n</li>\n";
    tree.put(MONTH, &format!("{}{row}{}", &page[..first], &page[first..]));
    let after = lines_with(&tree, MONTH, LINK)[4];
    assert_eq!(after, before + 4, "four lines were added above it");

    let rows = element_rows(&listed(&tree), 1);
    assert_eq!(
        rows[0],
        at(&tree, MONTH, after, column_in(&tree, MONTH, after, LINK))
    );
    assert!(
        tree.read(MONTH)
            .lines()
            .nth(after - 1)
            .unwrap()
            .contains(">Write</a>")
    );
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows[1].contains("the target matched 10 elements then and matches 11 now"),
        "{rows:?}"
    );
}

#[test]
fn an_element_taken_out_is_not_guessed_when_others_look_like_it_and_is_found_by_its_text_when_none_does()
 {
    let tree = almanac();
    comment_file(
        &tree,
        &[
            pin(1, "a.al-day__action", "Write", Some((4, 10))),
            pin(2, "span.al-day__flag", "Late", Some((2, 3))),
        ],
    );
    let page = tree.read(MONTH);
    let rows: Vec<&str> = page.split_inclusive("</li>\n").collect();
    let (before, from) = (
        rows.len() - 1,
        rows.iter().position(|r| r.contains("2027-03-04")),
    );
    assert!(before > 4);
    let without_fourth = rows
        .iter()
        .enumerate()
        .filter(|(at, _)| Some(*at) != from)
        .map(|(_, row)| *row)
        .collect::<String>();
    tree.put(MONTH, &without_fourth);

    let listing = listed(&tree);
    let first = element_rows(&listing, 1);
    assert_eq!(
        first,
        [
            "  element at:  not found: the target matches 9 elements now, and none of them can be told as the one the pin was on"
        ],
        "two other Write links remain, so none is chosen"
    );
    let flags = lines_with(&tree, MONTH, r#"<span class="al-day__flag"#);
    assert_eq!(
        flags.len(),
        2,
        "the flags were Late, Late and Today, and the first row went"
    );
    let second = element_rows(&listing, 2);
    assert_eq!(
        second[0],
        at(
            &tree,
            MONTH,
            flags[0],
            column_in(&tree, MONTH, flags[0], "<span class=\"al-day__flag")
        ),
        "the pin was on the second Late flag, which is the one left that says Late"
    );
    assert!(second[1].contains("found by its text"), "{second:?}");
    assert_eq!(
        listing.matches("comment 1  open").count(),
        1,
        "both comments are still listed"
    );
}

#[test]
fn a_reworded_element_is_named_and_said_to_be_reworded() {
    let tree = almanac();
    comment_file(&tree, &[pin(1, "a.al-day__action", "Write", Some((4, 10)))]);
    let page = tree.read(MONTH);
    let fourth = lines_with(&tree, MONTH, LINK)[3];
    let line = page
        .lines()
        .nth(fourth - 1)
        .unwrap()
        .replace(">Write</a>", ">Add a note</a>");
    let reworded: Vec<String> = page
        .lines()
        .enumerate()
        .map(|(at, l)| {
            if at + 1 == fourth {
                line.clone()
            } else {
                l.to_owned()
            }
        })
        .collect();
    tree.put(MONTH, &(reworded.join("\n") + "\n"));

    let rows = element_rows(&listed(&tree), 1);
    assert_eq!(
        rows[0],
        at(&tree, MONTH, fourth, column_in(&tree, MONTH, fourth, LINK))
    );
    assert!(rows[1].contains("was probably reworded"), "{rows:?}");
}

#[test]
fn a_screen_that_is_gone_a_pin_with_no_element_and_a_pin_on_the_board_are_said_plainly() {
    let tree = almanac();
    comment_file(
        &tree,
        &[
            pin(1, "a.al-day__action", "Write", Some((4, 10))),
            pin(2, "", "", None),
            r#"{"id":3,"status":"open","flow":"month-notes","screen":null,"width":null,"theme":null,"x":4,"y":9,"target":"h2","target_text":"A month","target_nth":null,"target_of":null,"text":"Move it","at":"2026-12-03T18:04:45Z","replies":[]}"#.to_owned(),
        ],
    );
    std::fs::remove_file(tree.path().join(MONTH)).unwrap();
    let listing = listed(&tree);
    assert_eq!(
        element_rows(&listing, 1),
        ["  element at:  not found: almanac/screens/month-notes.html is not there any more"]
    );
    assert_eq!(
        element_rows(&listing, 2),
        ["  element at:  not found: the pin records no element, only a point"]
    );
    assert!(
        element_rows(&listing, 3).is_empty(),
        "a pin on the board has no screen to look in"
    );
}

#[test]
fn json_names_the_source_of_each_comment() {
    let tree = almanac();
    comment_file(
        &tree,
        &[
            pin(1, "a.al-day__action", "Write", Some((4, 10))),
            pin(2, "a.nope", "x", Some((1, 2))),
        ],
    );
    let ran = design(&["comments", "list", &root(&tree), "--json"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let list: serde_json::Value = serde_json::from_str(&ran.out).unwrap();
    let fourth = lines_with(&tree, MONTH, LINK)[3];
    assert_eq!(
        list[0]["source"],
        serde_json::json!({
            "file": MONTH,
            "line": fourth,
            "column": column_in(&tree, MONTH, fourth, LINK),
            "how": "at_its_place",
            "note": null
        })
    );
    assert_eq!(list[0]["target_nth"], 4);
    assert_eq!(
        list[1]["source"],
        serde_json::json!({"error": "no element of the screen matches the target any more"})
    );
}

#[test]
fn check_warns_about_an_open_comment_whose_element_is_gone_and_still_passes() {
    let tree = almanac();
    let gone = pin(2, "a.nope", "x", Some((1, 2)));
    let resolved = pin(3, "a.nope", "x", Some((1, 2))).replace("\"open\"", "\"resolved\"");
    comment_file(
        &tree,
        &[
            pin(1, "a.al-day__action", "Write", Some((4, 10))),
            gone,
            resolved,
        ],
    );
    let ran = design(&["comments", "check", &root(&tree)]);
    assert_eq!(
        ran.code, 0,
        "a page changes after a comment is made: {}",
        ran.err
    );
    assert!(
        ran.out.starts_with("ok: 3 comments in 1 files in ")
            && ran.out.trim_end().ends_with(", 1 warning"),
        "{}",
        ran.out
    );
    assert_eq!(
        ran.err,
        "almanac/comments/month.jsonl:2: [comment] warning: the element this pin was on cannot be found in its screen: no element of the screen matches the target any more\n",
        "one warning, for the open comment, and none for the resolved one"
    );
}

#[test]
fn check_does_not_warn_about_an_element_that_moved_or_a_pin_with_no_element() {
    let tree = almanac();
    comment_file(
        &tree,
        &[
            pin(1, "a.al-day__action", "Write", Some((5, 10))),
            pin(2, "", "", None),
        ],
    );
    let ran = design(&["comments", "check", &root(&tree)]);
    assert_eq!(ran.code, 0);
    assert!(ran.err.is_empty(), "{}", ran.err);
    assert!(
        ran.out.trim_end().ends_with(root(&tree).as_str()),
        "{}",
        ran.out
    );
}
