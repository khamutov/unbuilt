//! What a comment needs to know about a board page: its flows, and the frames in each. It reads
//! the markup of a board, which is a `section.board-flow` with an `id` that holds `iframe`s, each
//! with a `src`, a `width` and a `data-pin`. It reads nothing else, and it does not repair a page.

use crate::comments::Theme;
use crate::html::{Attrs, Token, tokenize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The file name of the screen page that the frame shows.
    pub screen: String,
    pub width: Option<u32>,
    pub theme: Option<Theme>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    pub id: String,
    pub frames: Vec<Frame>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Board {
    pub flows: Vec<Flow>,
}

impl Board {
    pub fn parse(html: &str) -> Board {
        let mut flows: Vec<Flow> = Vec::new();
        // For each open section, the index of its flow, or `None` when it is not one.
        let mut open: Vec<Option<usize>> = Vec::new();
        for token in tokenize(html) {
            match token {
                Token::Start { name, attrs, .. } if name == "section" => {
                    let is_flow = attrs
                        .get("class")
                        .is_some_and(|c| c.split_whitespace().any(|c| c == "board-flow"));
                    match attrs.get("id").filter(|id| is_flow && !id.is_empty()) {
                        Some(id) => {
                            flows.push(Flow {
                                id: id.to_owned(),
                                frames: Vec::new(),
                            });
                            open.push(Some(flows.len() - 1));
                        }
                        None => open.push(None),
                    }
                }
                Token::End { name, .. } if name == "section" => {
                    open.pop();
                }
                Token::Start { name, attrs, .. } if name == "iframe" => {
                    let current = open.iter().rev().find_map(|flow| *flow);
                    if let Some(flow) = current.and_then(|at| flows.get_mut(at)) {
                        flow.frames.push(frame(&attrs));
                    }
                }
                _ => {}
            }
        }
        Board { flows }
    }

    pub fn flow(&self, id: &str) -> Option<&Flow> {
        self.flows.iter().find(|flow| flow.id == id)
    }
}

fn frame(attrs: &Attrs) -> Frame {
    let src = attrs.get("src").unwrap_or_default();
    let path = src.split(['#', '?']).next().unwrap_or_default();
    Frame {
        screen: path.rsplit('/').next().unwrap_or_default().to_owned(),
        width: attrs.get("width").and_then(|w| w.trim().parse().ok()),
        theme: match attrs.get("data-pin") {
            Some("light") => Some(Theme::Light),
            Some("dark") => Some(Theme::Dark),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r##"<!doctype html>
<html><head><title>Board <b>x</b></title><script>if (a < b) { "<section id='trap'>" }</script></head>
<body><!-- <section class="board-flow" id="commented"> -->
<section class="board-flow" id="idle" aria-labelledby="idle-title">
<h2 id="idle-title">State 1</h2>
<iframe class="board-frame__screen" data-pin="light" src="../screens/one.html#pin-light" width="1280" height="800"></iframe>
<iframe class=board-frame__screen data-pin=dark src='../screens/one.html#pin-dark' width=1280></iframe>
</section>
<section class="board-flow" id="wide"><div><section class="inner"><p>x</p></section>
<IFRAME SRC="../screens/two.html?x=1#pin-dark" DATA-PIN="dark" WIDTH="802"></IFRAME></div></section>
<section class="board-flow"><iframe src="../screens/orphan.html" width="1"></iframe></section>
<section class="other" id="elsewhere"><iframe src="../screens/loose.html" width="1"></iframe></section>
<iframe src="../screens/outside.html" width="1"></iframe>
</body></html>"##;

    #[test]
    fn it_finds_the_flows_by_id_and_the_frames_inside_each() {
        let board = Board::parse(PAGE);
        let ids: Vec<&str> = board.flows.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, ["idle", "wide"]);
        assert_eq!(
            board.flow("idle").unwrap().frames,
            [
                Frame {
                    screen: "one.html".into(),
                    width: Some(1280),
                    theme: Some(Theme::Light)
                },
                Frame {
                    screen: "one.html".into(),
                    width: Some(1280),
                    theme: Some(Theme::Dark)
                },
            ]
        );
    }

    #[test]
    fn a_section_inside_a_flow_does_not_end_it_and_tags_read_in_any_case() {
        let board = Board::parse(PAGE);
        assert_eq!(
            board.flow("wide").unwrap().frames,
            [Frame {
                screen: "two.html".into(),
                width: Some(802),
                theme: Some(Theme::Dark)
            }]
        );
    }

    #[test]
    fn markup_in_comments_scripts_and_titles_is_not_read() {
        let board = Board::parse(PAGE);
        assert!(board.flow("trap").is_none());
        assert!(board.flow("commented").is_none());
    }

    #[test]
    fn a_frame_without_a_pin_or_a_width_has_none() {
        let board = Board::parse(
            r#"<section class="board-flow" id="f"><iframe src="x.html"></iframe></section>"#,
        );
        assert_eq!(
            board.flow("f").unwrap().frames,
            [Frame {
                screen: "x.html".into(),
                width: None,
                theme: None
            }]
        );
    }

    #[test]
    fn broken_markup_ends_without_a_panic() {
        for page in [
            "<",
            "<section",
            "<section class=",
            "<section class=\"board-flow",
            "<a b='",
            "</",
            "<!--",
            "<script>",
            "<iframe",
            "<<<<>>>>",
            "<section id=>",
            "= = =",
            "<a =>",
        ] {
            Board::parse(page);
        }
    }
}
