//! The elements of a page as a browser makes them from its markup, so that a selector can pick
//! one. It is built from the tokens of `html` and keeps what a pin's `target` needs: each
//! element's name, attributes, parent, the line and column of its start tag, where its markup is in
//! the page, and the text in it.
//!
//! A browser also makes elements that the markup does not write, and closes elements that it does
//! not close, and a count of the elements that a selector matches is only the browser's count if
//! this does the same. It does these, and no others:
//!
//! - `html` and `body` when the markup has none, and a `tbody` for a `tr` that stands in a `table`.
//! - The end tags that a start tag implies for `li`, `dt`, `dd`, `tr`, `td`, `th`, `thead`,
//!   `tbody`, `tfoot`, `option` and `p`.
//! - A void element such as `br` has no content, and an end tag of `html` or `body` ends nothing,
//!   as what follows it is still in the body.
//! - An element inside `template`, or inside `noscript`, which a browser that runs scripts reads
//!   as text, is not in the document, so no selector matches it.
//!
//! A page whose markup is broken in ways that the tokenizer of `html` stops at is read as far as
//! the tokenizer reads.

use crate::html::{Attrs, Token, tokenize};
use std::ops::Range;

pub struct Element {
    pub name: String,
    pub attrs: Attrs,
    pub line: usize,
    pub column: usize,
    pub parent: Option<usize>,
    /// Whether a selector can match it: it is not inside a `template` or a `noscript`.
    pub in_document: bool,
    /// The element as the page writes it, in bytes: from the `<` of its start tag to the end of its
    /// end tag. An element that is closed with no end tag of its own, as a `li` is by the next one,
    /// ends where the tag that closed it begins. A void element ends with its start tag.
    pub span: Range<usize>,
    /// Where the page wrote the end tag of an `html` or a `body`, which closes nothing: the element
    /// stays open to the end of the page, and its markup still ends at that tag.
    written_end: Option<usize>,
    texts: Range<usize>,
}

/// The elements in the order of their start tags, which is document order.
pub struct Tree {
    elements: Vec<Element>,
    /// The text of the page that a reader sees, in pieces, in document order.
    texts: Vec<String>,
}

impl Tree {
    pub fn build(html: &str) -> Tree {
        let mut builder = Builder {
            tree: Tree {
                elements: Vec::new(),
                texts: Vec::new(),
            },
            open: Vec::new(),
            cursor: 0..0,
            html: false,
            head: false,
            body: false,
        };
        for token in tokenize(html) {
            match token {
                Token::Start {
                    name,
                    attrs,
                    line,
                    column,
                    at,
                } => builder.start(name, attrs, line, column, at),
                Token::End { name, at, .. } => builder.end(&name, at),
                Token::Text { text, .. } => builder.text(text),
            }
        }
        builder.cursor = html.len()..html.len();
        builder.close_to(0);
        builder.tree
    }

    pub fn element(&self, id: usize) -> &Element {
        &self.elements[id]
    }

    /// The ids of the elements, in document order.
    pub fn ids(&self) -> Range<usize> {
        0..self.elements.len()
    }

    /// The text inside an element and its descendants, as the markup writes it. A script, a style
    /// and a template have none that a reader sees.
    pub fn text(&self, id: usize) -> String {
        self.texts[self.elements[id].texts.clone()].concat()
    }
}

struct Builder {
    tree: Tree,
    /// The elements that are open, the innermost last.
    open: Vec<usize>,
    /// Where the tag that is being read is in the page. An element that the tag closes, with no end
    /// tag of its own, ends where the tag begins.
    cursor: Range<usize>,
    html: bool,
    head: bool,
    body: bool,
}

const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

/// The elements that belong in a `head`, so that any other start tag before a `body` starts one.
const HEAD: [&str; 10] = [
    "base", "basefont", "bgsound", "link", "meta", "noframes", "noscript", "script", "style",
    "title",
];

/// A start tag that closes an open element that its own kind does not nest in. A rule looks from
/// the innermost open element outwards. It closes the first element whose name is in `closes`,
/// with all that is open inside it, and it gives up at the first whose name is in `stops`.
struct Implied {
    incoming: &'static [&'static str],
    closes: &'static [&'static str],
    stops: &'static [&'static str],
}

const LISTS: &[&str] = &[
    "ul", "ol", "menu", "table", "td", "th", "body", "html", "template",
];
const CELLS: &[&str] = &["tr", "table", "template"];
const SECTIONS: &[&str] = &["table", "td", "th", "button", "body", "html", "template"];

const IMPLIED: &[Implied] = &[
    Implied {
        incoming: &["li"],
        closes: &["li"],
        stops: LISTS,
    },
    Implied {
        incoming: &["dt", "dd"],
        closes: &["dt", "dd"],
        stops: &["dl", "table", "template"],
    },
    Implied {
        incoming: &["tr"],
        closes: &["tr"],
        stops: &["table", "template"],
    },
    Implied {
        incoming: &["td", "th"],
        closes: &["td", "th"],
        stops: CELLS,
    },
    Implied {
        incoming: &["thead", "tbody", "tfoot"],
        closes: &["thead", "tbody", "tfoot"],
        stops: &["table", "template"],
    },
    Implied {
        incoming: &["option"],
        closes: &["option"],
        stops: &["select", "datalist", "template"],
    },
    Implied {
        incoming: &[
            "address",
            "article",
            "aside",
            "blockquote",
            "details",
            "dialog",
            "div",
            "dl",
            "fieldset",
            "figcaption",
            "figure",
            "footer",
            "form",
            "h1",
            "h2",
            "h3",
            "h4",
            "h5",
            "h6",
            "header",
            "hgroup",
            "hr",
            "main",
            "menu",
            "nav",
            "ol",
            "p",
            "pre",
            "section",
            "table",
            "ul",
        ],
        closes: &["p"],
        stops: SECTIONS,
    },
];

impl Builder {
    fn start(&mut self, name: String, attrs: Attrs, line: usize, column: usize, at: Range<usize>) {
        self.cursor = at;
        match name.as_str() {
            "html" => {
                if !self.html {
                    self.html = true;
                    self.push(name, attrs, line, column);
                }
                return;
            }
            "head" | "body" => {
                self.imply_html(line, column);
                if self.body || (name == "head" && self.head) {
                    return;
                }
                if name == "body" {
                    self.close_head();
                    self.body = true;
                } else {
                    self.head = true;
                }
                self.push(name, attrs, line, column);
                return;
            }
            _ => {}
        }
        self.imply_html(line, column);
        if !self.body && !HEAD.contains(&name.as_str()) {
            self.close_head();
            self.body = true;
            self.push("body".to_owned(), Attrs::default(), line, column);
        }
        self.close_implied(&name);
        if name == "tr" && self.top_is("table") {
            self.push("tbody".to_owned(), Attrs::default(), line, column);
        }
        let void = VOID.contains(&name.as_str());
        let id = self.push(name, attrs, line, column);
        if void {
            self.close_to(self.open.len() - 1);
            self.tree.elements[id].span.end = self.cursor.end;
        }
    }

    fn end(&mut self, name: &str, at: Range<usize>) {
        self.cursor = at;
        let named = self
            .open
            .iter()
            .rposition(|id| self.tree.elements[*id].name == name);
        if matches!(name, "html" | "body") {
            if let Some(depth) = named {
                self.tree.elements[self.open[depth]].written_end = Some(self.cursor.end);
            }
            return;
        }
        if let Some(depth) = named {
            let id = self.open[depth];
            self.close_to(depth);
            self.tree.elements[id].span.end = self.cursor.end;
        }
    }

    fn text(&mut self, text: String) {
        let Some(&inside) = self.open.last() else {
            return;
        };
        let element = &self.tree.elements[inside];
        let unseen = matches!(
            element.name.as_str(),
            "script" | "style" | "template" | "noscript"
        );
        if element.in_document && !unseen {
            self.tree.texts.push(text);
        }
    }

    fn imply_html(&mut self, line: usize, column: usize) {
        if !self.html {
            self.html = true;
            self.push("html".to_owned(), Attrs::default(), line, column);
        }
    }

    fn close_head(&mut self) {
        if let Some(depth) = self
            .open
            .iter()
            .rposition(|id| self.tree.elements[*id].name == "head")
        {
            self.close_to(depth);
        }
    }

    fn close_implied(&mut self, incoming: &str) {
        for rule in IMPLIED
            .iter()
            .filter(|rule| rule.incoming.contains(&incoming))
        {
            for (depth, id) in self.open.iter().enumerate().rev() {
                let name = self.tree.elements[*id].name.as_str();
                if rule.closes.contains(&name) {
                    self.close_to(depth);
                    break;
                }
                if rule.stops.contains(&name) {
                    break;
                }
            }
        }
    }

    fn top_is(&self, name: &str) -> bool {
        self.open
            .last()
            .is_some_and(|id| self.tree.elements[*id].name == name)
    }

    /// Closes the open element at `depth` and every one inside it, each ending where the tag that
    /// is being read begins. An end tag then moves the end of the element it names to its own end.
    fn close_to(&mut self, depth: usize) {
        while self.open.len() > depth {
            if let Some(id) = self.open.pop() {
                let element = &mut self.tree.elements[id];
                element.texts.end = self.tree.texts.len();
                element.span.end = element.written_end.unwrap_or(self.cursor.start);
            }
        }
    }

    /// Adds an element inside the innermost open one and opens it.
    fn push(&mut self, name: String, attrs: Attrs, line: usize, column: usize) -> usize {
        let parent = self.open.last().copied();
        let in_document = parent.is_none_or(|parent| {
            let parent = &self.tree.elements[parent];
            parent.in_document && !matches!(parent.name.as_str(), "template" | "noscript")
        });
        let at = self.tree.texts.len();
        let id = self.tree.elements.len();
        self.tree.elements.push(Element {
            name,
            attrs,
            line,
            column,
            parent,
            in_document,
            span: self.cursor.clone(),
            written_end: None,
            texts: at..at,
        });
        self.open.push(id);
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of the elements in document order, each with its parent's name.
    fn shape(html: &str) -> Vec<String> {
        let tree = Tree::build(html);
        tree.ids()
            .map(|id| {
                let element = tree.element(id);
                let parent = element
                    .parent
                    .map_or("-", |p| tree.element(p).name.as_str());
                format!("{parent}>{}", element.name)
            })
            .collect()
    }

    #[test]
    fn a_page_gets_the_html_and_body_that_its_markup_leaves_out() {
        assert_eq!(shape("<p>a</p>"), ["->html", "html>body", "body>p"]);
        assert_eq!(
            shape("<!doctype html><title>t</title><p>a"),
            ["->html", "html>title", "html>body", "body>p"]
        );
        assert_eq!(
            shape("<html><head><meta><title>t</title><body><p>a</p></body></html>"),
            [
                "->html",
                "html>head",
                "head>meta",
                "head>title",
                "html>body",
                "body>p"
            ]
        );
    }

    #[test]
    fn what_follows_a_closed_body_is_still_in_it() {
        assert_eq!(
            shape("<html><body><p>a</p></body></html><script></script>"),
            ["->html", "html>body", "body>p", "body>script"]
        );
    }

    #[test]
    fn a_void_element_and_a_self_closed_one_have_no_children() {
        assert_eq!(
            shape("<body><br><img src=a><svg><path d=\"a\"/><path d=b></path></svg><i>"),
            [
                "->html",
                "html>body",
                "body>br",
                "body>img",
                "body>svg",
                "svg>path",
                "svg>path",
                "body>i"
            ]
        );
    }

    #[test]
    fn a_list_item_a_paragraph_and_a_cell_are_closed_by_what_follows_them() {
        assert_eq!(
            shape("<body><ul><li>a<li>b<ul><li>c</ul><li>d</ul><p>x<div>y</div><p>z"),
            [
                "->html",
                "html>body",
                "body>ul",
                "ul>li",
                "ul>li",
                "li>ul",
                "ul>li",
                "ul>li",
                "body>p",
                "body>div",
                "body>p"
            ]
        );
        assert_eq!(
            shape("<body><table><tr><td>a<td>b<tr><td>c</table>"),
            [
                "->html",
                "html>body",
                "body>table",
                "table>tbody",
                "tbody>tr",
                "tr>td",
                "tr>td",
                "tbody>tr",
                "tr>td"
            ]
        );
    }

    #[test]
    fn a_paragraph_in_a_button_or_cell_is_not_closed_by_a_block_outside_it() {
        assert_eq!(
            shape("<body><p><button><div></div></button></p>"),
            ["->html", "html>body", "body>p", "p>button", "button>div"]
        );
    }

    #[test]
    fn an_end_tag_closes_what_is_open_inside_its_element_and_an_unmatched_one_closes_nothing() {
        assert_eq!(
            shape("<body><div><span><b>x</div></i><p>y"),
            [
                "->html",
                "html>body",
                "body>div",
                "div>span",
                "span>b",
                "body>p"
            ]
        );
    }

    #[test]
    fn a_template_and_a_noscript_hold_no_element_of_the_document() {
        let tree =
            Tree::build("<body><template><p>a</p></template><noscript><p>b</p></noscript><p>c</p>");
        let live: Vec<&str> = tree
            .ids()
            .filter(|id| tree.element(*id).in_document)
            .map(|id| tree.element(id).name.as_str())
            .collect();
        assert_eq!(live, ["html", "body", "template", "noscript", "p"]);
    }

    #[test]
    fn the_text_of_an_element_is_what_is_inside_it_without_scripts_and_styles() {
        let tree = Tree::build(
            "<body><p id=a>One <b>two</b><script>x()</script><style>p{}</style> three</p><p>four",
        );
        let text = |at: usize| {
            let id = tree
                .ids()
                .filter(|id| tree.element(*id).name == "p")
                .nth(at)
                .unwrap();
            tree.text(id)
        };
        assert_eq!(text(0), "One two three");
        assert_eq!(text(1), "four");
    }

    #[test]
    fn a_start_tag_has_the_line_and_column_it_opens_at() {
        let tree = Tree::build("<body>\n  <p>a</p>\n<p>b</p>");
        let at: Vec<(usize, usize)> = tree
            .ids()
            .filter(|id| tree.element(*id).name == "p")
            .map(|id| (tree.element(id).line, tree.element(id).column))
            .collect();
        assert_eq!(at, [(2, 3), (3, 1)]);
    }
}
