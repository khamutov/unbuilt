//! The rules `literal` and `token`, for a file that a person writes: no color and no font of its
//! own, because they are tokens, and every `var(--name)` names a custom property that some file
//! declares.

use crate::lint::css::Declaration;
use crate::lint::folder::Folder;
use crate::lint::problem::{Problem, Rule};
use crate::lint::text::{is_space, is_word, trim, word_runs};
use std::path::Path;

pub fn declarations<'a>(
    folder: &Folder,
    path: &Path,
    declarations: impl IntoIterator<Item = &'a Declaration>,
) -> Vec<Problem> {
    let mut found = Vec::new();
    for Declaration { name, value, line } in declarations {
        let bare = without_var_heads(value);
        if has_color_syntax(&bare) || has_color_name(value) {
            found.push(folder.problem(
                path,
                *line,
                Rule::Literal,
                format!("{name}: {value} is a color of its own, and every color is a token"),
            ));
        }
        let rest = trim(&without(value, false, &["var("])).to_lowercase();
        if is_font_property(name) && !rest.is_empty() && !KEYWORDS.contains(&rest.as_str()) {
            found.push(folder.problem(
                path,
                *line,
                Rule::Literal,
                format!("{name}: {value} is a font of its own, and every font is a token or a text style class"),
            ));
        }
        for used in var_names(value) {
            if !folder.custom_properties.contains(&used) {
                found.push(folder.problem(
                    path,
                    *line,
                    Rule::Token,
                    format!("var({used}) names a custom property that no file defines"),
                ));
            }
        }
    }
    found
}

const KEYWORDS: [&str; 5] = ["inherit", "initial", "unset", "revert", "revert-layer"];

/// `font`, the properties that set a face, a size, a weight, a style or a stretch, those that
/// start with `font-variant`, and `line-height`.
fn is_font_property(name: &str) -> bool {
    matches!(
        name,
        "font"
            | "font-family"
            | "font-size"
            | "font-weight"
            | "font-style"
            | "font-stretch"
            | "line-height"
    ) || name
        .strip_prefix("font-variant")
        .is_some_and(|rest| rest.chars().all(|c| is_word(c) || c == '-'))
}

/// Each `var(` that is followed by a custom property name, as `var(--name`, with where it starts
/// and ends in the value, and the name.
fn var_heads(value: &str) -> Vec<(usize, usize, String)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(offset) = value[from..].find("var(") {
        let start = from + offset;
        let after = value[start + 4..].trim_start_matches(is_space);
        let name_at = value.len() - after.len();
        let length: usize = after
            .strip_prefix("--")
            .map(|name| {
                name.chars()
                    .take_while(|c| is_word(*c) || *c == '-')
                    .map(char::len_utf8)
                    .sum()
            })
            .unwrap_or(0);
        if length == 0 {
            from = start + 4;
            continue;
        }
        let end = name_at + 2 + length;
        found.push((start, end, value[name_at..end].to_owned()));
        from = end;
    }
    found
}

fn var_names(value: &str) -> Vec<String> {
    var_heads(value)
        .into_iter()
        .map(|(_, _, name)| name)
        .collect()
}

/// The value without each `var(--name`, so that what is left of a call is read as it stands.
fn without_var_heads(value: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (start, end, _) in var_heads(value) {
        out.push_str(&value[at..start]);
        at = end;
    }
    out.push_str(&value[at..]);
    out
}

/// The text without each string, when `strings` is set, and without each call that starts with one
/// of `calls`, up to its first `)`. A quote or a call that is never closed stays.
fn without(text: &str, strings: bool, calls: &[&str]) -> String {
    let mut out = String::new();
    let mut at = 0;
    let last_close = text.rfind(')');
    while at < text.len() {
        let rest = &text[at..];
        let first = rest.chars().next().unwrap_or_default();
        let length = if strings && matches!(first, '"' | '\'') {
            rest[1..].find(first).map(|close| close + 2)
        } else if last_close.is_some_and(|last| at < last)
            && calls.iter().any(|call| rest.starts_with(call))
        {
            rest.find(')').map(|close| close + 1)
        } else {
            None
        };
        match length {
            Some(length) => at += length,
            None => {
                out.push(first);
                at += first.len_utf8();
            }
        }
    }
    out
}

/// A color written in a function, as `rgb(`, `hsl(`, `oklch(` or `color(`, or as `#` and three to
/// eight hexadecimal digits that are the whole of a word.
fn has_color_syntax(text: &str) -> bool {
    const FUNCTIONS: [&str; 10] = [
        "rgb", "rgba", "hsl", "hsla", "hwb", "oklch", "oklab", "lab", "lch", "color",
    ];
    let hex = text.match_indices('#').any(|(at, _)| {
        let word: String = text[at + 1..].chars().take_while(|c| is_word(*c)).collect();
        (3..=8).contains(&word.chars().count()) && word.chars().all(|c| c.is_ascii_hexdigit())
    });
    hex || word_runs(text).into_iter().any(|(at, word)| {
        FUNCTIONS.contains(&word.to_lowercase().as_str())
            && text[at + word.len()..].starts_with('(')
    })
}

/// Whether a color keyword stands as a word of the value. A string, a `var()` and a `url()` are
/// not read, and a word is the whole of what is between separators that are not letters, so
/// `blue-ish` and `ease-in` are not `blue` and `ease`.
fn has_color_name(value: &str) -> bool {
    without(value, true, &["var(", "url("])
        .split(|c: char| !(is_word(c) || c == '-'))
        .filter(|word| !word.is_empty() && word.chars().all(|c| c.is_ascii_alphabetic()))
        .any(|word| NAMED.binary_search(&word.to_lowercase().as_str()).is_ok())
}

/// The CSS color keywords, but not `transparent` and `currentcolor`, which name no color of their
/// own. In order, so that a search can bisect.
const NAMED: [&str; 148] = [
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkviolet",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];
