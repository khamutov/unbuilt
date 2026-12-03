//! The boards of a product as the header of a board lists them: what each is called and in what
//! order they come.
//!
//! These are pure functions of text. `mod.rs` reads the files and calls them, once for each folder
//! that `--chrome` names, and `chrome` draws the result.

use super::chrome::BOARDS;
use crate::html::{Token, tokenize};
use std::path::Path;

/// A board, as a link in the header of another board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardLink {
    /// The file name in `boards/`. A board links its neighbors by it, with no folder.
    pub file: String,
    pub title: String,
}

/// What a board is called: the text of its first `h1`, with its entities read and its white space
/// collapsed. A board with no `h1`, or an empty one, is called its file name without `.html`.
pub fn title(page: &str, file: &str) -> String {
    h1_text(page)
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| {
            Path::new(file).file_stem().map_or_else(
                || file.to_owned(),
                |stem| stem.to_string_lossy().into_owned(),
            )
        })
}

fn h1_text(page: &str) -> Option<String> {
    let mut inside = false;
    let mut text = String::new();
    for token in tokenize(page) {
        match token {
            Token::Start { name, .. } if name == "h1" && !inside => inside = true,
            Token::End { name, .. } if name == "h1" && inside => break,
            Token::Text { text: more, .. } if inside => text.push_str(&more),
            _ => {}
        }
    }
    inside.then(|| text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The boards in the order a header lists them: the order in which the index first links to each,
/// which is the author's order, then every board the index does not link to, by file name. With
/// no index, all of them by file name.
pub fn order(mut boards: Vec<BoardLink>, index: Option<&str>) -> Vec<BoardLink> {
    let linked = index.map(linked_boards).unwrap_or_default();
    boards.sort_by(|a, b| a.file.cmp(&b.file));
    // The sort keeps equal keys in the order they have, so the boards the index lacks stay by name.
    boards.sort_by_key(|board| {
        linked
            .iter()
            .position(|file| *file == board.file)
            .unwrap_or(usize::MAX)
    });
    boards
}

/// The files in `boards/` that the page links to, each once, in the order of the first link. The
/// address may carry a fragment, a query and `./` steps.
fn linked_boards(index: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for token in tokenize(index) {
        let Token::Start { name, attrs, .. } = token else {
            continue;
        };
        let Some(href) = attrs.get("href").filter(|_| name == "a") else {
            continue;
        };
        let path = href.split(['#', '?']).next().unwrap_or_default();
        let steps: Vec<&str> = path.split('/').filter(|step| *step != ".").collect();
        if let [folder, file] = steps.as_slice()
            && *folder == BOARDS
            && !file.is_empty()
            && !found.iter().any(|seen| seen == file)
        {
            found.push((*file).to_owned());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(file: &str) -> BoardLink {
        BoardLink {
            file: file.to_owned(),
            title: file.to_owned(),
        }
    }

    fn files(boards: &[BoardLink]) -> Vec<&str> {
        boards.iter().map(|board| board.file.as_str()).collect()
    }

    fn ordered(found: &[&str], index: Option<&str>) -> Vec<String> {
        let boards = found.iter().map(|file| link(file)).collect();
        order(boards, index)
            .into_iter()
            .map(|board| board.file)
            .collect()
    }

    #[test]
    fn a_board_is_called_what_its_first_h1_says() {
        let page = "<main><h1 class=\"x\">Month</h1><h1>Second</h1></main>";
        assert_eq!(title(page, "month.html"), "Month");
    }

    #[test]
    fn the_title_has_its_entities_read_and_its_white_space_collapsed() {
        let page = "<h1>\n  Day &amp; night\n  <em>of</em>\t&lt;March&gt;&nbsp;&#49;\n</h1>";
        assert_eq!(title(page, "day.html"), "Day & night of <March> 1");
    }

    #[test]
    fn markup_inside_the_h1_runs_the_words_together_as_the_text_does() {
        assert_eq!(title("<h1>Mon<b>th</b></h1>", "x.html"), "Month");
    }

    #[test]
    fn a_board_with_no_h1_is_called_its_file_name_without_the_extension() {
        let page = "<main><h2>Not a title</h2><p>h1</p><!-- <h1>In a comment</h1> --></main>";
        assert_eq!(title(page, "month-view.html"), "month-view");
        assert_eq!(title("", "a.b.html"), "a.b");
    }

    #[test]
    fn an_empty_h1_is_no_title_and_the_later_one_is_not_taken_in_its_place() {
        assert_eq!(title("<h1> </h1><h1>Later</h1>", "month.html"), "month");
    }

    #[test]
    fn an_h1_in_a_script_is_not_a_heading() {
        let page = "<script>document.write('<h1>Script</h1>')</script><h1>Real</h1>";
        assert_eq!(title(page, "x.html"), "Real");
    }

    #[test]
    fn an_h1_that_is_never_closed_gives_the_text_it_has() {
        assert_eq!(title("<h1>Open  ended", "x.html"), "Open ended");
    }

    #[test]
    fn the_boards_come_in_the_order_the_index_links_them() {
        let index = "<a href=\"boards/week.html\">Week</a> <a href=\"boards/day.html\">Day</a>";
        assert_eq!(
            ordered(&["day.html", "month.html", "week.html"], Some(index)),
            ["week.html", "day.html", "month.html"]
        );
    }

    #[test]
    fn the_first_link_to_a_board_places_it_and_a_second_link_does_not_move_it() {
        let index = "<a href=\"boards/b.html\">b</a><a href=\"boards/a.html\">a</a>\
                     <a href=\"boards/b.html#row\">b again</a>";
        assert_eq!(
            ordered(&["a.html", "b.html"], Some(index)),
            ["b.html", "a.html"]
        );
    }

    #[test]
    fn a_board_the_index_does_not_link_follows_the_linked_ones_by_file_name() {
        let index = "<a href=\"boards/zeta.html\">z</a>";
        assert_eq!(
            ordered(&["mid.html", "zeta.html", "alpha.html"], Some(index)),
            ["zeta.html", "alpha.html", "mid.html"]
        );
    }

    #[test]
    fn with_no_index_the_boards_are_by_file_name() {
        assert_eq!(
            ordered(&["b.html", "c.html", "a.html"], None),
            ["a.html", "b.html", "c.html"]
        );
    }

    #[test]
    fn an_index_link_that_names_no_board_places_nothing() {
        let index = "<a href=\"components/b.html\">c</a><a href=\"boards/sub/b.html\">s</a>\
                     <a href=\"https://example.com/boards/b.html\">e</a>\
                     <a href=\"../boards/b.html\">up</a><a href=\"boards/\">folder</a>\
                     <a name=\"boards/b.html\">no href</a><link href=\"boards/b.html\">";
        assert_eq!(
            ordered(&["a.html", "b.html"], Some(index)),
            ["a.html", "b.html"]
        );
    }

    #[test]
    fn an_index_link_may_carry_dot_steps_a_query_and_a_fragment() {
        let index = "<a href=\"./boards/b.html?x=1#row\">b</a><a href=\"boards/./a.html\">a</a>";
        assert_eq!(
            ordered(&["a.html", "c.html", "b.html"], Some(index)),
            ["b.html", "a.html", "c.html"]
        );
    }

    #[test]
    fn ordering_keeps_each_board_once_with_its_title() {
        let boards = vec![
            BoardLink {
                file: "b.html".to_owned(),
                title: "Bee".to_owned(),
            },
            BoardLink {
                file: "a.html".to_owned(),
                title: "Ay".to_owned(),
            },
        ];
        let done = order(boards, None);
        assert_eq!(files(&done), ["a.html", "b.html"]);
        assert_eq!(done[0].title, "Ay");
        assert_eq!(done[1].title, "Bee");
    }
}
