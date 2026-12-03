//! The header every page of a product has: its title, the navigation and the switch of the theme.
//!
//! A page that a person writes (the index, a component specimen, a board) has the header between
//! two marker comments, and the generator writes the header between them, so one change here
//! reaches every page and `--check` finds a page that fell behind. A page that the generator
//! writes has the same header from `render`. A screen has no header: it draws the app, so a page
//! under `screens/` has no markers and the generator leaves it alone.
//!
//! A board's header also lists the boards of the product as plain links, so a person can go from
//! one board to another with no script and from a file. `board.js` moves that list into the panel
//! of the board.

use super::board_links::BoardLink;
use super::tokens::Mode;
use super::{Build, esc};
use std::fmt;

/// The comment that opens the header. What follows `chrome:begin` up to the end of the comment is
/// the generator's to rewrite.
pub const BEGIN: &str =
    "<!-- chrome:begin (written by unbuilt generate, so edit nothing between the markers) -->";
pub const END: &str = "<!-- chrome:end -->";
const BEGIN_START: &str = "<!-- chrome:begin";

/// A page in this folder is a screen: it draws the app and has no header.
pub const SCREENS: &str = "screens";
/// A page in this folder gets the zoom switch.
pub const BOARDS: &str = "boards";

/// The options of the theme switch. `themes.css` reads their ids, so both files take them from
/// here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    System,
    Light,
    Dark,
}

impl Choice {
    pub const ALL: [Choice; 3] = [Choice::System, Choice::Light, Choice::Dark];

    /// The id of the option's radio button.
    pub fn id(self) -> &'static str {
        match self {
            Choice::System => "theme-system",
            Choice::Light => "theme-light",
            Choice::Dark => "theme-dark",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Choice::System => "System",
            Choice::Light => "Light",
            Choice::Dark => "Dark",
        }
    }
}

impl From<Mode> for Choice {
    fn from(mode: Mode) -> Choice {
        match mode {
            Mode::Light => Choice::Light,
            Mode::Dark => Choice::Dark,
        }
    }
}

/// The id that a screen holds so that an address can pin its theme: `screen.html#pin-dark` reads
/// as the dark theme in `themes.css`, whatever the viewer's system is. The header has no part in
/// it, because a screen has no header.
pub fn pin_id(mode: Mode) -> &'static str {
    match mode {
        Mode::Light => "pin-light",
        Mode::Dark => "pin-dark",
    }
}

/// The zoom switch of a board. A board's own sheet reads the ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    Half,
    Full,
}

impl Zoom {
    const ALL: [Zoom; 2] = [Zoom::Half, Zoom::Full];
    const CHECKED: Zoom = Zoom::Half;

    fn id(self) -> &'static str {
        match self {
            Zoom::Half => "zoom-50",
            Zoom::Full => "zoom-100",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Zoom::Half => "50%",
            Zoom::Full => "100%",
        }
    }
}

/// The place of a page under the product's folder, as a path with `/` between its folders:
/// `index.html`, `components/field.html`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagePath(Vec<String>);

impl PagePath {
    pub fn parse(text: &str) -> Option<PagePath> {
        let parts: Vec<String> = text.split('/').map(str::to_owned).collect();
        let sound = parts
            .iter()
            .all(|part| !part.is_empty() && part != "." && part != "..");
        sound.then_some(PagePath(parts))
    }

    /// A page that sits at the root of the product's folder.
    pub fn root(file: &str) -> PagePath {
        PagePath(vec![file.to_owned()])
    }

    /// The number of folders above the page.
    fn depth(&self) -> usize {
        self.0.len() - 1
    }

    fn folder(&self) -> Option<&str> {
        (self.0.len() > 1).then(|| self.0[0].as_str())
    }

    pub fn is_screen(&self) -> bool {
        self.folder() == Some(SCREENS)
    }

    /// The file name of a board, which is a page directly in `boards/`. The links to the other
    /// boards are the names of their files, so a page deeper down has no such name.
    pub fn board_file(&self) -> Option<&str> {
        match self.0.as_slice() {
            [folder, file] if folder == BOARDS => Some(file),
            _ => None,
        }
    }
}

impl fmt::Display for PagePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join("/"))
    }
}

/// Which pages a navigation entry is shown as current on.
enum Owns {
    /// The page of that path.
    Page(&'static str),
    /// Every page under that folder.
    Folder(&'static str),
}

impl Owns {
    fn holds(&self, page: &PagePath) -> bool {
        match self {
            Owns::Page(path) => page.to_string() == *path,
            Owns::Folder(folder) => page.folder() == Some(*folder),
        }
    }
}

const NAV: [(&str, &str, Owns); 4] = [
    ("Raw tokens", "raw.html", Owns::Page("raw.html")),
    (
        "Semantic tokens",
        "semantic.html",
        Owns::Page("semantic.html"),
    ),
    (
        "Components",
        "index.html#components",
        Owns::Folder("components"),
    ),
    ("Screens", "index.html#screens", Owns::Folder(BOARDS)),
];

/// A group of radio buttons that CSS reads, so a page needs no script to switch.
fn switch(
    name_id: &str,
    name: &str,
    group: &str,
    options: &[(&str, &str)],
    checked: &str,
) -> String {
    let options: String = options
        .iter()
        .map(|(id, label)| {
            let mark = if *id == checked { " checked" } else { "" };
            format!(
                "<input class=\"site-switch__input\" type=\"radio\" name=\"{group}\" id=\"{id}\"{mark}>\
                 <label class=\"site-switch__option\" for=\"{id}\">{label}</label>"
            )
        })
        .collect();
    format!(
        "<div class=\"site-switch ub-text-label-s\" role=\"radiogroup\" aria-labelledby=\"{name_id}\">\
         <span class=\"site-switch__name\" id=\"{name_id}\">{name}</span>\
         <span class=\"site-switch__options\">{options}</span></div>"
    )
}

/// The links to the boards of the product, which the header of a board has under its bar. The
/// board that the page is carries `aria-current`. A product with one board has no list: there is
/// nowhere to go.
fn board_list(page: &PagePath, boards: &[BoardLink]) -> String {
    let Some(this) = page.board_file().filter(|_| boards.len() > 1) else {
        return String::new();
    };
    let links: String = boards
        .iter()
        .map(|board| {
            let current = if board.file == this {
                " aria-current=\"page\""
            } else {
                ""
            };
            format!(
                "<a href=\"{}\"{current}>{}</a>",
                esc(&board.file),
                esc(&board.title)
            )
        })
        .collect();
    format!("<nav class=\"board-boards ub-text-label-m\" aria-label=\"Boards\">{links}</nav>\n")
}

/// The marked header for `page`. `boards` is every board of the product in the order to list
/// them, which only the header of a board uses.
pub fn render(build: &Build, page: &PagePath, boards: &[BoardLink]) -> String {
    let up = "../".repeat(page.depth());
    let links: String = NAV
        .iter()
        .map(|(label, target, owns)| {
            let current = if owns.holds(page) {
                " aria-current=\"page\""
            } else {
                ""
            };
            format!("<a href=\"{up}{target}\"{current}>{}</a>", esc(label))
        })
        .collect();
    let theme_options = Choice::ALL.map(|choice| (choice.id(), choice.label()));
    let mut switches = vec![switch(
        "theme-name",
        "Theme",
        "theme",
        &theme_options,
        Choice::System.id(),
    )];
    if page.folder() == Some(BOARDS) {
        let zoom_options = Zoom::ALL.map(|zoom| (zoom.id(), zoom.label()));
        switches.insert(
            0,
            switch(
                "zoom-name",
                "Zoom",
                "zoom",
                &zoom_options,
                Zoom::CHECKED.id(),
            ),
        );
    }
    let switches: String = switches.iter().map(|one| format!("{one}\n")).collect();
    let boards = board_list(page, boards);
    format!(
        "{BEGIN}\n\
         <header class=\"site-header\">\n\
         <a class=\"site-title ub-text-title-s\" href=\"{up}index.html\">{} design</a>\n\
         <nav class=\"ub-text-label-m\">{links}</nav>\n\
         {switches}</header>\n\
         {boards}{END}",
        esc(&build.product)
    )
}

/// `text` with the header between its markers replaced, or none when it has no markers or more
/// than one pair.
pub fn stamp(text: &str, chrome: &str) -> Option<String> {
    match marked(text).as_slice() {
        [(start, end)] => Some(format!("{}{chrome}{}", &text[..*start], &text[*end..])),
        _ => None,
    }
}

/// Every header in the text as a byte range, from `<!-- chrome:begin` to `<!-- chrome:end -->`.
/// The opening comment may carry words after `chrome:begin` and holds no `>`.
fn marked(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find(BEGIN_START) {
        let start = from + at;
        let end = opening_end(text, start + BEGIN_START.len())
            .and_then(|open| text[open..].find(END).map(|close| open + close + END.len()));
        match end {
            Some(end) => {
                found.push((start, end));
                from = end;
            }
            None => from = start + 1,
        }
    }
    found
}

/// Where the opening comment ends, given where `<!-- chrome:begin` does: after the first `>`,
/// which must close the comment with `-->`. A word may not run on from `begin`.
fn opening_end(text: &str, after: usize) -> Option<usize> {
    let rest = &text[after..];
    if rest
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
    {
        return None;
    }
    let close = rest.find('>')?;
    rest[..close].ends_with("--").then_some(after + close + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generate::testing::{SMALL, build};

    fn header(page: &str) -> String {
        header_with(page, &[])
    }

    fn header_with(page: &str, boards: &[BoardLink]) -> String {
        render(&build(SMALL), &PagePath::parse(page).unwrap(), boards)
    }

    fn board(file: &str, title: &str) -> BoardLink {
        BoardLink {
            file: file.to_owned(),
            title: title.to_owned(),
        }
    }

    fn month_and_day() -> Vec<BoardLink> {
        vec![board("month.html", "Month"), board("day.html", "Day")]
    }

    /// The links of the list of boards in a header, each as its address, its text and whether it
    /// is marked as the page that holds it, or none when the header has no such list.
    fn listed(text: &str) -> Option<Vec<(String, String, bool)>> {
        use crate::html::{Token, tokenize};
        let mut inside = false;
        let mut seen = false;
        let mut links: Vec<(String, String, bool)> = Vec::new();
        let mut reading = false;
        for token in tokenize(text) {
            match token {
                Token::Start { name, attrs, .. } if name == "nav" => {
                    let boards = attrs
                        .get("class")
                        .is_some_and(|c| c.split_whitespace().any(|c| c == "board-boards"));
                    inside = boards;
                    seen |= boards;
                }
                Token::End { name, .. } if name == "nav" => inside = false,
                Token::Start { name, attrs, .. } if name == "a" && inside => {
                    reading = true;
                    links.push((
                        attrs.get("href").unwrap_or_default().to_owned(),
                        String::new(),
                        attrs.get("aria-current") == Some("page"),
                    ));
                }
                Token::End { name, .. } if name == "a" => reading = false,
                Token::Text { text, .. } if reading => {
                    if let Some(last) = links.last_mut() {
                        last.1.push_str(&text);
                    }
                }
                _ => {}
            }
        }
        seen.then_some(links)
    }

    #[test]
    fn it_is_a_header_between_two_markers_that_names_the_product() {
        let text = header("index.html");
        assert!(text.starts_with("<!-- chrome:begin"));
        assert!(text.ends_with("<!-- chrome:end -->"));
        assert!(text.contains(
            "<a class=\"site-title ub-text-title-s\" href=\"index.html\">Small design</a>"
        ));
    }

    #[test]
    fn the_header_takes_its_type_from_the_tool_and_none_from_the_product() {
        let text = header("boards/home.html");
        let classes: Vec<&str> = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .filter(|word| word.contains("text-"))
            .collect();
        assert_eq!(
            classes,
            [
                "ub-text-title-s",
                "ub-text-label-m",
                "ub-text-label-s",
                "ub-text-label-s"
            ]
        );
    }

    #[test]
    fn a_product_name_with_markup_is_escaped() {
        let mut built = build(SMALL);
        built.product = "A <b>&".to_owned();
        let text = render(&built, &PagePath::root("index.html"), &[]);
        assert!(text.contains(">A &lt;b&gt;&amp; design</a>"));
    }

    #[test]
    fn a_board_with_other_boards_in_its_product_lists_them_as_links_in_the_given_order() {
        let text = header_with("boards/day.html", &month_and_day());
        let links = listed(&text).unwrap();
        let addresses: Vec<(&str, &str)> = links
            .iter()
            .map(|(href, title, _)| (href.as_str(), title.as_str()))
            .collect();
        assert_eq!(addresses, [("month.html", "Month"), ("day.html", "Day")]);
        let header_end = text.find("</header>").unwrap();
        let list = text.find("board-boards").unwrap();
        assert!(header_end < list && list < text.find(END).unwrap());
    }

    #[test]
    fn the_list_marks_the_board_that_holds_it_and_no_other() {
        for (page, current) in [("boards/month.html", "Month"), ("boards/day.html", "Day")] {
            let links = listed(&header_with(page, &month_and_day())).unwrap();
            let marked: Vec<&str> = links
                .iter()
                .filter(|(_, _, current)| *current)
                .map(|(_, title, _)| title.as_str())
                .collect();
            assert_eq!(marked, [current], "{page}");
        }
    }

    #[test]
    fn a_product_with_one_board_or_none_has_no_list() {
        assert_eq!(
            listed(&header_with(
                "boards/month.html",
                &[board("month.html", "Month")]
            )),
            None
        );
        assert_eq!(listed(&header_with("boards/month.html", &[])), None);
        let one = header_with("boards/month.html", &[board("month.html", "Month")]);
        assert_eq!(one, header("boards/month.html"));
    }

    #[test]
    fn only_a_page_directly_in_boards_has_the_list() {
        for page in [
            "index.html",
            "raw.html",
            "components/field.html",
            "boards/deeper/x.html",
            "other/boards/x.html",
        ] {
            assert_eq!(listed(&header_with(page, &month_and_day())), None, "{page}");
        }
    }

    #[test]
    fn a_title_and_a_file_name_with_markup_are_escaped_and_read_back_as_they_were() {
        let boards = [board("a&b.html", "Q & <A> \"B\""), board("c.html", "C")];
        let text = header_with("boards/c.html", &boards);
        let links = listed(&text).unwrap();
        assert_eq!(links[0].0, "a&b.html");
        assert_eq!(links[0].1, "Q & <A> \"B\"");
        assert!(!text.contains("<A>"));
        assert!(text.contains(">Q &amp; &lt;A&gt; &quot;B&quot;</a>"));
    }

    #[test]
    fn the_list_is_a_labelled_navigation_that_takes_its_type_from_the_tool() {
        let text = header_with("boards/month.html", &month_and_day());
        assert!(text.contains(
            "<nav class=\"board-boards ub-text-label-m\" aria-label=\"Boards\"><a href="
        ));
    }

    #[test]
    fn a_header_with_the_list_is_stamped_once_and_stays_as_it_is() {
        let header = header_with("boards/month.html", &month_and_day());
        let text = page_with(&header);
        let once = stamp(&text, &header).unwrap();
        assert_eq!(once, text);
        let fewer = header_with("boards/month.html", &[]);
        assert_eq!(stamp(&once, &fewer).unwrap(), page_with(&fewer));
    }

    #[test]
    fn the_links_of_a_page_in_a_folder_go_up_to_the_product() {
        let text = header("components/field.html");
        for target in [
            "../index.html",
            "../raw.html",
            "../semantic.html",
            "../index.html#components",
            "../index.html#screens",
        ] {
            assert!(text.contains(&format!("href=\"{target}\"")), "{target}");
        }
        assert!(!text.contains("href=\"raw.html\""));
        assert!(header("components/deeper/x.html").contains("href=\"../../raw.html\""));
    }

    #[test]
    fn a_page_marks_the_item_it_is_and_the_item_whose_folder_it_is_in() {
        let raw = header("raw.html");
        assert!(raw.contains("<a href=\"raw.html\" aria-current=\"page\">Raw tokens</a>"));
        assert_eq!(raw.matches("aria-current").count(), 1);
        assert!(
            header("components/field.html").contains(
                "<a href=\"../index.html#components\" aria-current=\"page\">Components</a>"
            )
        );
        assert!(header("boards/home.html").contains("aria-current=\"page\">Screens</a>"));
        assert!(!header("index.html").contains("aria-current"));
        assert!(!header("componentsx/a.html").contains("aria-current"));
    }

    #[test]
    fn the_theme_switch_has_a_radio_for_the_system_and_each_theme_and_checks_the_system() {
        let text = header("index.html");
        for choice in Choice::ALL {
            assert!(text.contains(&format!("id=\"{}\"", choice.id())));
            assert!(text.contains(&format!("for=\"{}\"", choice.id())));
        }
        assert_eq!(text.matches(" checked>").count(), 1);
        assert!(text.contains("id=\"theme-system\" checked>"));
    }

    #[test]
    fn a_board_has_a_zoom_switch_before_the_theme_switch_and_no_other_page_has_one() {
        let board = header("boards/home.html");
        for zoom in Zoom::ALL {
            assert!(board.contains(&format!("id=\"{}\"", zoom.id())));
            assert!(board.contains(&format!("for=\"{}\"", zoom.id())));
        }
        assert_eq!(board.matches(" checked>").count(), 2);
        assert!(board.contains(&format!("id=\"{}\" checked>", Zoom::CHECKED.id())));
        assert!(board.find("Zoom") < board.find("Theme"));
        for page in [
            "index.html",
            "raw.html",
            "components/field.html",
            "screens/x.html",
        ] {
            assert!(!header(page).contains("zoom"), "{page}");
        }
    }

    #[test]
    fn every_switch_is_a_labelled_group_of_radios_that_share_a_name() {
        let text = header("boards/home.html");
        assert_eq!(text.matches("role=\"radiogroup\"").count(), 2);
        for name in ["zoom", "theme"] {
            assert!(text.contains(&format!("aria-labelledby=\"{name}-name\"")));
            assert!(text.contains(&format!("id=\"{name}-name\"")));
            assert!(text.matches(&format!("name=\"{name}\" id=\"")).count() > 1);
        }
    }

    #[test]
    fn a_page_path_is_a_file_under_the_product_folder() {
        assert!(PagePath::parse("index.html").is_some());
        assert!(PagePath::parse("components/a/b.html").is_some());
        for bad in ["", "/a.html", "a//b.html", "../a.html", "a/./b.html", "a/"] {
            assert!(PagePath::parse(bad).is_none(), "{bad:?}");
        }
        assert!(PagePath::parse("screens/x.html").unwrap().is_screen());
        assert!(!PagePath::parse("screens").unwrap().is_screen());
        assert!(
            !PagePath::parse("boards/screens/x.html")
                .unwrap()
                .is_screen()
        );
    }

    const PAGE: &str = "<body>\n{}\n<main>x</main></body>";

    fn page_with(header: &str) -> String {
        PAGE.replace("{}", header)
    }

    #[test]
    fn it_replaces_what_is_between_the_markers_and_nothing_else() {
        let old = page_with("<!-- chrome:begin -->\nold\n<!-- chrome:end -->");
        let new = stamp(&old, "<!-- chrome:begin new -->\nnew\n<!-- chrome:end -->").unwrap();
        assert_eq!(
            new,
            page_with("<!-- chrome:begin new -->\nnew\n<!-- chrome:end -->")
        );
    }

    #[test]
    fn stamping_twice_changes_nothing_the_second_time() {
        let header = header("index.html");
        let text = page_with(&header);
        let once = stamp(&text, &header).unwrap();
        assert_eq!(once, text);
        assert_eq!(stamp(&once, &header).unwrap(), once);
    }

    #[test]
    fn a_page_with_no_markers_or_with_two_pairs_is_not_stamped() {
        assert_eq!(stamp("<body>x</body>", "c"), None);
        let pair = "<!-- chrome:begin -->a<!-- chrome:end -->";
        assert_eq!(stamp(&format!("{pair}{pair}"), "c"), None);
        assert_eq!(stamp("<!-- chrome:begin -->a", "c"), None);
        assert_eq!(stamp("a<!-- chrome:end -->", "c"), None);
    }

    #[test]
    fn text_that_looks_like_a_replacement_group_is_kept_as_it_is() {
        let out = stamp(
            "<!-- chrome:begin -->a<!-- chrome:end -->",
            r"<!-- chrome:begin -->\1 \g<0> $1 ${x}<!-- chrome:end -->",
        )
        .unwrap();
        assert!(out.contains(r"\1 \g<0> $1 ${x}"));
    }

    #[test]
    fn the_opening_comment_may_carry_words_but_a_word_may_not_run_on_from_begin() {
        let end = "<!-- chrome:end -->";
        for good in [
            "<!-- chrome:begin-->",
            "<!-- chrome:begin -->",
            "<!-- chrome:begin (written by the generator) -->",
            "<!-- chrome:begin\nspans lines\n-->",
        ] {
            assert!(stamp(&format!("{good}x{end}"), "c").is_some(), "{good:?}");
        }
        for bad in [
            "<!-- chrome:beginning -->",
            "<!-- chrome:begin_ -->",
            "<!-- chrome:begin > not the end of the comment -->",
            "<!-- chrome:begin >",
            "<!-- chrome:begin -",
        ] {
            assert!(stamp(&format!("{bad}x{end}"), "c").is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_begin_with_no_end_after_it_is_skipped_for_the_next_one() {
        let text = "<!-- chrome:end --><!-- chrome:begin -->a<!-- chrome:end -->";
        assert_eq!(stamp(text, "H").unwrap(), "<!-- chrome:end -->H");
    }

    #[test]
    fn text_with_non_ascii_letters_around_the_markers_is_kept() {
        let text = "é日本<!-- chrome:begin -->\n<!-- chrome:end -->語\u{1F600}";
        assert_eq!(stamp(text, "H").unwrap(), "é日本H語\u{1F600}");
    }
}
