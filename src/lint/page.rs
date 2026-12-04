//! What the rules need to know about a page, read once from its markup: the classes it uses, the ids
//! it holds, where each address leads, its scripts, its frames, its flows. `read` is a function of
//! the text and of the answer to one question, where an address leads, which the caller puts to
//! the disk. The rules then read the facts and touch nothing.

use super::css::{self, Declaration};
use super::text::{is_space, says_generated, trim};
use crate::html::{Token, tokenize};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where an address leads, seen from the file that writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// It starts with a scheme or with `//`, so it is another server.
    Elsewhere,
    /// It is a path that leaves the design folder.
    Outside,
    /// It is a path in the folder that is no file.
    Missing,
    /// It is a file in the folder, by its real path.
    File(PathBuf),
}

impl Destination {
    pub fn file(&self) -> Option<&Path> {
        match self {
            Destination::File(path) => Some(path),
            _ => None,
        }
    }
}

/// An address as a file writes it, with the line it is on and where it leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub text: String,
    pub line: usize,
    pub destination: Destination,
}

/// A path that an index lists, with its real path and whether it is a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub real: PathBuf,
    pub is_file: bool,
}

/// The two questions that the reader asks of the disk.
pub trait Locate {
    /// Where an address that this file writes leads.
    fn destination(&self, address: &str) -> Destination;
    /// The path that an address in a listing of this file names, from the folder of the file.
    fn named(&self, address: &str) -> Named;
}

/// An attribute or an element that holds an address, as the problem names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holder {
    Href,
    Src,
    Poster,
    Data,
}

impl Holder {
    pub fn name(self) -> &'static str {
        match self {
            Holder::Href => "href",
            Holder::Src => "src",
            Holder::Poster => "poster",
            Holder::Data => "data",
        }
    }
}

/// Code that a page holds in its markup and not in an element of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkupCode {
    /// An attribute whose name starts with `on`, and the name.
    EventAttribute(String),
    /// A value that starts with `javascript:`.
    JavascriptAddress,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    /// The `src`, when it is not empty.
    pub src: Option<Address>,
    /// The element holds code.
    pub inline: bool,
    pub line: usize,
}

/// An `a` with an `href`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub address: Address,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub src: Address,
    pub title: String,
    pub pin: String,
    pub width: String,
    pub height: String,
    pub srcdoc: bool,
    pub line: usize,
}

/// A `section.board-flow`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    pub id: Option<String>,
    /// The text of its `h2`.
    pub title: String,
    pub line: usize,
}

/// An address that an `a` has inside sections that have an id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// The ids of the sections that are open at the `a`, outermost first.
    pub sections: Arc<Vec<String>>,
    pub address: String,
    pub line: usize,
    pub named: Named,
}

#[derive(Debug, Clone, Default)]
pub struct Page {
    pub text: String,
    /// A generator wrote it.
    pub generated: bool,
    /// Each class that an element uses, with its line.
    pub classes: Vec<(String, usize)>,
    pub ids: HashSet<String>,
    /// The addresses in `href`, `src`, `poster` and `data`, other than a stylesheet's.
    pub references: Vec<(Holder, Address)>,
    pub stylesheets: Vec<Address>,
    pub markup_code: Vec<(MarkupCode, usize)>,
    pub scripts: Vec<Script>,
    pub anchors: Vec<Anchor>,
    pub frames: Vec<Frame>,
    pub flows: Vec<Flow>,
    /// The `data-columns` of each element of the class `board-canvas`, as written, with its line.
    pub columns: Vec<(String, usize)>,
    pub listed: Vec<Listed>,
    /// The declarations of its `style` attributes and then of its `style` elements.
    pub declarations: Vec<Declaration>,
    /// The classes that its `style` elements define.
    pub style_classes: BTreeSet<String>,
}

/// Reads a page. `locate` says where each address leads.
pub fn read(text: &str, locate: &dyn Locate) -> Page {
    let mut page = Page {
        text: text.to_owned(),
        generated: says_generated(text),
        ..Page::default()
    };
    let mut reading = Reading::default();
    let address = |text: &str, line: usize| Address {
        text: text.to_owned(),
        line,
        destination: locate.destination(text),
    };
    let mut style_attributes = Vec::new();
    let mut style_blocks = Vec::new();
    for token in tokenize(text) {
        match token {
            Token::Start {
                name, attrs, line, ..
            } => {
                if name == "script" {
                    let src = trim(attrs.get("src").unwrap_or_default());
                    reading.script = Some(page.scripts.len());
                    page.scripts.push(Script {
                        src: (!src.is_empty()).then(|| address(src, line)),
                        inline: false,
                        line,
                    });
                }
                for (attribute, value) in attrs.iter() {
                    if attribute.starts_with("on") {
                        page.markup_code
                            .push((MarkupCode::EventAttribute(attribute.to_owned()), line));
                    }
                    if trim(value).to_lowercase().starts_with("javascript:") {
                        page.markup_code.push((MarkupCode::JavascriptAddress, line));
                    }
                }
                let classes = attrs.get("class").unwrap_or_default();
                page.classes.extend(
                    classes
                        .split(is_space)
                        .filter(|class| !class.is_empty())
                        .map(|class| (class.to_owned(), line)),
                );
                if let Some(columns) = attrs.get("data-columns")
                    && classes.split(is_space).any(|class| class == "board-canvas")
                {
                    page.columns.push((columns.to_owned(), line));
                }
                if let Some(id) = attrs.get("id") {
                    page.ids.insert(id.to_owned());
                }
                if let Some(style) = attrs.get("style") {
                    style_attributes.extend(css::attribute_declarations(style, line));
                }
                let href = attrs.get("href");
                let is_stylesheet = name == "link"
                    && attrs.get("rel").unwrap_or_default().to_lowercase() == "stylesheet";
                match href {
                    Some(href) if is_stylesheet => page.stylesheets.push(address(href, line)),
                    Some(href) if matches!(name.as_str(), "a" | "link" | "area") => {
                        page.references.push((Holder::Href, address(href, line)));
                    }
                    _ => {}
                }
                for (holder, attribute) in [
                    (Holder::Src, "src"),
                    (Holder::Poster, "poster"),
                    (Holder::Data, "data"),
                ] {
                    if let Some(value) = attrs.get(attribute) {
                        page.references.push((holder, address(value, line)));
                    }
                }
                if name == "a"
                    && let Some(href) = href
                {
                    page.anchors.push(Anchor {
                        address: address(href, line),
                        title: trim(attrs.get("title").unwrap_or_default()).to_owned(),
                    });
                    if !href.is_empty() && !href.starts_with('#') && !reading.named.is_empty() {
                        page.listed.push(Listed {
                            sections: Arc::clone(&reading.named),
                            address: href.to_owned(),
                            line,
                            named: locate.named(href),
                        });
                    }
                }
                if name == "iframe" {
                    page.frames.push(Frame {
                        src: address(attrs.get("src").unwrap_or_default(), line),
                        title: trim(attrs.get("title").unwrap_or_default()).to_owned(),
                        pin: attrs.get("data-pin").unwrap_or_default().to_owned(),
                        width: attrs.get("width").unwrap_or_default().to_owned(),
                        height: attrs.get("height").unwrap_or_default().to_owned(),
                        srcdoc: attrs.has("srcdoc"),
                        line,
                    });
                }
                if name == "style" {
                    reading.style = Some((line, String::new()));
                }
                if name == "section" {
                    reading.open_section(attrs.get("id").filter(|id| !id.is_empty()));
                    let is_flow = attrs
                        .get("class")
                        .unwrap_or_default()
                        .split(is_space)
                        .any(|class| class == "board-flow");
                    if is_flow {
                        reading.flow = Some(page.flows.len());
                        page.flows.push(Flow {
                            id: attrs
                                .get("id")
                                .filter(|id| !id.is_empty())
                                .map(str::to_owned),
                            title: String::new(),
                            line,
                        });
                    }
                }
                if name == "h2" && reading.flow.is_some() {
                    reading.heading = true;
                }
            }
            Token::End { name, .. } => match name.as_str() {
                "script" => reading.script = None,
                "section" => {
                    reading.flow = None;
                    reading.close_section();
                }
                "h2" => reading.heading = false,
                "style" => {
                    if let Some(block) = reading.style.take() {
                        style_blocks.push(block);
                    }
                }
                _ => {}
            },
            Token::Text { text, .. } => {
                if reading.heading
                    && let Some(flow) = reading.flow
                {
                    page.flows[flow].title.push_str(trim(&text));
                }
                if let Some(script) = reading.script
                    && !trim(&text).is_empty()
                {
                    page.scripts[script].inline = true;
                }
                if let Some((_, style)) = &mut reading.style {
                    style.push_str(&text);
                }
            }
        }
    }
    page.declarations = style_attributes;
    for (line, style) in style_blocks {
        let (top, blocks) = css::parse(&css::strip_comments(&style), line);
        page.declarations.extend(top);
        page.declarations
            .extend(css::declarations_of(&blocks).into_iter().cloned());
        page.style_classes.extend(css::classes_defined(&blocks));
    }
    page
}

/// How many open sections an anchor is listed under. Sections nest a few deep, and a page that
/// opens more than this without closing them does not list its anchors under the ones after it.
const MAX_NAMED_SECTIONS: usize = 32;

/// Where the reading is: which element it is in.
#[derive(Default)]
struct Reading {
    /// The `style` element that is open, with its line and its text so far.
    style: Option<(usize, String)>,
    /// The script element that is open, by its index.
    script: Option<usize>,
    /// The flow whose section is open, by its index. Any `</section>` closes it.
    flow: Option<usize>,
    /// The reading is in an `h2` of that flow.
    heading: bool,
    /// For each open section, whether it is one of `named`.
    sections: Vec<bool>,
    /// The ids of the open sections that have one, outermost first, and at most
    /// `MAX_NAMED_SECTIONS`. It is shared with each anchor that is read while it stays as it is.
    named: Arc<Vec<String>>,
}

impl Reading {
    fn open_section(&mut self, id: Option<&str>) {
        let id = id.filter(|_| self.named.len() < MAX_NAMED_SECTIONS);
        if let Some(id) = id {
            let mut named = self.named.as_ref().clone();
            named.push(id.to_owned());
            self.named = Arc::new(named);
        }
        self.sections.push(id.is_some());
    }

    fn close_section(&mut self) {
        if self.sections.pop() == Some(true) {
            let mut named = self.named.as_ref().clone();
            named.pop();
            self.named = Arc::new(named);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Everything;

    impl Locate for Everything {
        fn destination(&self, address: &str) -> Destination {
            if super::super::text::has_scheme(address) {
                Destination::Elsewhere
            } else {
                Destination::File(PathBuf::from(address))
            }
        }

        fn named(&self, address: &str) -> Named {
            Named {
                real: PathBuf::from(address),
                is_file: true,
            }
        }
    }

    fn read(html: &str) -> Page {
        super::read(html, &Everything)
    }

    #[test]
    fn a_page_gives_its_classes_ids_and_addresses_with_their_lines() {
        let page = read(
            "<link rel=\"Stylesheet\" href=\"a.css\">\n<link rel=icon href=\"i.png\">\n<p class=\"x  y\" id=\"p\">\n\
             <a href=\"b.html#t\" title=\" T \">b</a><img src=\"c.png\" poster=\"d\" data=\"e\"><area href=\"f\"></p>",
        );
        assert_eq!(page.classes, [("x".to_owned(), 3), ("y".to_owned(), 3)]);
        assert!(page.ids.contains("p"));
        assert_eq!(page.stylesheets.len(), 1);
        assert_eq!(page.stylesheets[0].text, "a.css");
        let found: Vec<(&str, &str, usize)> = page
            .references
            .iter()
            .map(|(holder, address)| (holder.name(), address.text.as_str(), address.line))
            .collect();
        assert_eq!(
            found,
            [
                ("href", "i.png", 2),
                ("href", "b.html#t", 4),
                ("src", "c.png", 4),
                ("poster", "d", 4),
                ("data", "e", 4),
                ("href", "f", 4)
            ]
        );
        assert_eq!(page.anchors[0].title, "T");
    }

    #[test]
    fn code_in_the_markup_is_an_event_attribute_or_a_javascript_address() {
        let page = read(
            "<p onclick=\"x()\">\n<a href=\" JavaScript:go()\" title=\"a\">x</a><b data-on=\"1\" one=\"1\">",
        );
        assert_eq!(
            page.markup_code,
            [
                (MarkupCode::EventAttribute("onclick".to_owned()), 1),
                (MarkupCode::JavascriptAddress, 2),
                (MarkupCode::EventAttribute("one".to_owned()), 2),
            ]
        );
    }

    #[test]
    fn a_script_has_its_src_and_whether_it_holds_code() {
        let page = read(
            "<script src=\" ../board.js \"></script>\n<script>\n  </script>\n<script src=\"a.js\">1</script><script src=a.js />",
        );
        let found: Vec<(Option<&str>, bool, usize)> = page
            .scripts
            .iter()
            .map(|s| (s.src.as_ref().map(|a| a.text.as_str()), s.inline, s.line))
            .collect();
        assert_eq!(
            found,
            [
                (Some("../board.js"), false, 1),
                (None, false, 2),
                (Some("a.js"), true, 4),
                (Some("a.js"), false, 4)
            ]
        );
    }

    #[test]
    fn the_declarations_are_those_of_style_attributes_and_then_of_style_elements() {
        let page = read(
            "<style>\n.a { color: red }\n--k: 1;\n</style>\n<i style=\"top: 0\"></i>\n<style>.b { left: 0 }</style>",
        );
        let found: Vec<(&str, usize)> = page
            .declarations
            .iter()
            .map(|d| (d.name.as_str(), d.line))
            .collect();
        assert_eq!(found, [("top", 5), ("--k", 3), ("color", 2), ("left", 6)]);
        let classes: Vec<&str> = page.style_classes.iter().map(String::as_str).collect();
        assert_eq!(classes, ["a", "b"]);
    }

    #[test]
    fn a_flow_has_its_id_its_line_and_the_text_of_its_h2_until_a_section_ends() {
        let page = read(
            "<section class=\"board-flow\" id=\"a\"><h2>One <i>two</i></h2></section>\n\
             <section class=\"board-flow x\"><h2> </h2></section>\n\
             <section class=\"board-flow\" id=\"c\"><section><p></p></section><h2>Late</h2></section>",
        );
        let found: Vec<(Option<&str>, &str, usize)> = page
            .flows
            .iter()
            .map(|f| (f.id.as_deref(), f.title.as_str(), f.line))
            .collect();
        assert_eq!(
            found,
            [(Some("a"), "Onetwo", 1), (None, "", 2), (Some("c"), "", 3)]
        );
    }

    #[test]
    fn the_data_columns_of_a_canvas_is_read_as_written_with_its_line() {
        let page = read(
            "<div class=\"board-canvas\" data-columns=\"3\">\n<div class=\"x board-canvas\" data-columns=\" 4 \"></div>\n<div data-columns=\"5\"></div><div class=\"board-canvas\"></div>",
        );
        assert_eq!(page.columns, [("3".to_owned(), 1), (" 4 ".to_owned(), 2)]);
    }

    #[test]
    fn the_anchors_of_a_section_with_an_id_are_listed_with_the_ids_that_are_open() {
        let page = read(
            "<section id=\"outer\"><a href=\"x.html\">x</a>\n<section id=\"inner\"><a href=\"y.html\">y</a><a href=\"#z\">z</a></section></section><a href=\"w.html\">w</a>",
        );
        let found: Vec<(Vec<&str>, &str, usize)> = page
            .listed
            .iter()
            .map(|l| {
                let sections = l.sections.iter().map(String::as_str).collect();
                (sections, l.address.as_str(), l.line)
            })
            .collect();
        assert_eq!(
            found,
            [
                (vec!["outer"], "x.html", 1),
                (vec!["outer", "inner"], "y.html", 2)
            ]
        );
    }

    #[test]
    fn a_frame_has_what_the_board_rules_read() {
        let page = read(
            "<iframe src=\"../s.html#pin-dark\" title=\" T \" data-pin=\"dark\" width=\"1\" height=\"2\" srcdoc=\"x\"></iframe>",
        );
        let frame = &page.frames[0];
        assert_eq!(
            (
                frame.src.text.as_str(),
                frame.title.as_str(),
                frame.pin.as_str(),
                frame.width.as_str(),
                frame.height.as_str(),
                frame.srcdoc
            ),
            ("../s.html#pin-dark", "T", "dark", "1", "2", true)
        );
    }

    #[test]
    fn a_page_that_says_a_generator_wrote_it_is_generated() {
        assert!(read("<!-- Generated by t/g from s.json. Do not edit. -->").generated);
        assert!(!read("<p>x</p>").generated);
    }
}
