//! The class prefix of a product, as `unbuilt init` takes it from the command line: what every class
//! of the product starts with, such as `ac-`.
//!
//! A prefix keeps a product's classes apart from the app's own and from the tool's. The settings
//! file takes any text that is not empty, so this is the stricter reading that `init` holds a new
//! prefix to. It is made once, here, and refuses what would break a page or meet a class that the
//! tool owns.

use crate::generate::assets::Asset;
use crate::lint::css;
use crate::names::ProductName;
use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

/// Words of lower-case letters and digits that each end with a dash, the first starting with a
/// letter, as in `ac-` and `ac-web2-`. No class of the tool starts with it, and it is not inside a
/// family of class names that the tool owns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefix(String);

/// Families of class names that the tool owns, as `docs/design-folder.md` lists them. A class in
/// one is the tool's whatever follows, so a product's prefix may not begin with one. The first
/// four are the stylesheets of the tool, and `text-` is written into `tokens.css` for each text
/// style of the token source, which is why no stylesheet shows it.
const FAMILIES: [&str; 5] = ["board-", "site-", "spec-", "text-", "ub-text-"];

/// Who owns the names that a refused prefix would meet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    /// A class that the stylesheets of the tool define starts with the prefix.
    Class(String),
    /// The prefix is inside a family of class names that the tool owns.
    Family(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrefixError {
    /// The text is not words of lower-case letters and digits that each end with a dash.
    Shape,
    /// The tool's classes start like this.
    Taken { prefix: String, owner: Owner },
    /// The name of the product has no letter to make a prefix from.
    NoLetter(ProductName),
}

impl fmt::Display for PrefixError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PrefixError::Shape => write!(
                f,
                "a class prefix is words of lower-case letters and digits that each end with a \
                 dash, and it starts with a letter, as in ac- and ac-web2-"
            ),
            PrefixError::Taken {
                prefix,
                owner: Owner::Class(class),
            } => write!(
                f,
                "the prefix {prefix} is no prefix for a product, because the classes of the tool \
                 start with it, such as {class}"
            ),
            PrefixError::Taken {
                prefix,
                owner: Owner::Family(family),
            } => write!(
                f,
                "the prefix {prefix} is no prefix for a product, because it is inside {family}, \
                 which is a family of class names that the tool owns"
            ),
            PrefixError::NoLetter(product) => write!(
                f,
                "the name {product} has no letter to start a class prefix from"
            ),
        }
    }
}

impl std::error::Error for PrefixError {}

impl Prefix {
    pub fn parse(text: &str) -> Result<Prefix, PrefixError> {
        if !has_shape(text) {
            return Err(PrefixError::Shape);
        }
        match owner_of(text) {
            Some(owner) => Err(PrefixError::Taken {
                prefix: text.to_owned(),
                owner,
            }),
            None => Ok(Prefix(text.to_owned())),
        }
    }

    /// What a product gets when no prefix is given: its first two letters and a dash, or its one
    /// letter and a dash. A digit or a dash in the name is no letter, so `9acme` gets `ac-`.
    pub fn default_for(product: &ProductName) -> Result<Prefix, PrefixError> {
        let letters: String = product
            .as_str()
            .chars()
            .filter(char::is_ascii_lowercase)
            .take(2)
            .collect();
        if letters.is_empty() {
            return Err(PrefixError::NoLetter(product.clone()));
        }
        Prefix::parse(&format!("{letters}-"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Prefix {
    type Err = PrefixError;

    fn from_str(text: &str) -> Result<Prefix, PrefixError> {
        Prefix::parse(text)
    }
}

impl fmt::Display for Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// `[a-z][a-z0-9]*(-[a-z0-9]+)*-`. Such a prefix needs no escape in a selector, a class that
/// starts with it is a name the check reads, and a dash never doubles, so `ac--x` is not made.
fn has_shape(text: &str) -> bool {
    let Some(words) = text.strip_suffix('-') else {
        return false;
    };
    words.starts_with(|c: char| c.is_ascii_lowercase())
        && words.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// The classes that the stylesheets of the tool define. The pages of the tool use no other class
/// than these, the `text-` classes of a token source, and the product's own.
fn tool_classes() -> BTreeSet<String> {
    [Asset::SiteCss, Asset::BoardCss]
        .into_iter()
        .flat_map(|asset| css::classes_defined(&css::blocks(asset.embedded())))
        .collect()
}

fn owner_of(prefix: &str) -> Option<Owner> {
    let class = tool_classes()
        .into_iter()
        .find(|class| class.starts_with(prefix));
    if let Some(class) = class {
        return Some(Owner::Class(class));
    }
    FAMILIES
        .iter()
        .find(|family| prefix.starts_with(**family))
        .map(|family| Owner::Family(family))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(text: &str) -> ProductName {
        ProductName::parse(text).unwrap()
    }

    #[test]
    fn a_prefix_is_words_that_each_end_with_a_dash_and_the_first_starts_with_a_letter() {
        for good in ["ac-", "a-", "ac-web-", "ac-web2-", "a1-", "x9-y-z-", "ac2-"] {
            assert_eq!(Prefix::parse(good).unwrap().as_str(), good, "{good}");
        }
        for bad in [
            "", "-", "--", "ac", "ac_", "ac--", "ac--x-", "-ac-", "AC-", "Ac-", "aC-", "ac-W-",
            "2c-", "9-", "ac-web", "ac web-", "ac.-", "ac-\n", " ac-", "ac- ", "é-", "ac_x-",
            "ac-.-", "ac/-", "ac:-",
        ] {
            assert_eq!(Prefix::parse(bad), Err(PrefixError::Shape), "{bad:?}");
        }
    }

    #[test]
    fn every_class_of_the_tool_is_one_that_no_prefix_may_start() {
        let classes = tool_classes();
        assert!(classes.contains("site-header"), "{classes:?}");
        assert!(classes.contains("board-pin--draft"), "{classes:?}");
        let mut tried = 0;
        for class in &classes {
            for (at, _) in class.match_indices('-') {
                let prefix = &class[..=at];
                if !has_shape(prefix) {
                    continue;
                }
                tried += 1;
                assert!(
                    matches!(Prefix::parse(prefix), Err(PrefixError::Taken { .. })),
                    "{prefix} starts {class} and is not refused"
                );
            }
        }
        assert!(tried > 40, "{tried}");
    }

    #[test]
    fn a_prefix_inside_a_family_of_the_tool_is_refused_whatever_follows_it() {
        for prefix in [
            "board-",
            "board-x-",
            "site-",
            "spec-",
            "spec-y-",
            "text-",
            "text-title-",
            "ub-",
            "ub-text-",
            "ub-text-x-",
        ] {
            assert!(
                matches!(Prefix::parse(prefix), Err(PrefixError::Taken { .. })),
                "{prefix}"
            );
        }
        assert_eq!(
            Prefix::parse("text-x-").unwrap_err().to_string(),
            "the prefix text-x- is no prefix for a product, because it is inside text-, which is \
             a family of class names that the tool owns"
        );
        assert_eq!(
            Prefix::parse("ub-").unwrap_err().to_string(),
            "the prefix ub- is no prefix for a product, because the classes of the tool start \
             with it, such as ub-text-body-m"
        );
    }

    #[test]
    fn a_prefix_that_only_looks_like_the_tools_is_kept() {
        for prefix in [
            "bo-", "sit-", "si-", "spe-", "te-", "t-", "u-", "boards-", "sites-",
        ] {
            assert!(Prefix::parse(prefix).is_ok(), "{prefix}");
        }
    }

    #[test]
    fn a_product_gets_its_first_two_letters_and_a_dash() {
        for (product, prefix) in [
            ("acme", "ac-"),
            ("acme-web2", "ac-"),
            ("a-b", "ab-"),
            ("a1b", "ab-"),
            ("9acme", "ac-"),
            ("1-2-xy", "xy-"),
        ] {
            let made = Prefix::default_for(&name(product)).unwrap();
            assert_eq!(made.as_str(), prefix, "{product}");
        }
    }

    #[test]
    fn a_product_with_one_letter_gets_that_letter_and_a_dash() {
        for (product, prefix) in [("b", "b-"), ("b2", "b-"), ("7b-", "b-"), ("0-b9", "b-")] {
            let made = Prefix::default_for(&name(product)).unwrap();
            assert_eq!(made.as_str(), prefix, "{product}");
        }
    }

    #[test]
    fn a_product_with_no_letter_has_no_default() {
        for product in ["42", "0", "1-2"] {
            assert_eq!(
                Prefix::default_for(&name(product)),
                Err(PrefixError::NoLetter(name(product))),
                "{product}"
            );
        }
        assert_eq!(
            Prefix::default_for(&name("42")).unwrap_err().to_string(),
            "the name 42 has no letter to start a class prefix from"
        );
    }

    #[test]
    fn a_default_that_the_tool_owns_is_refused_with_the_prefix_it_would_have_been() {
        for product in ["ub-acme", "ub", "u-b"] {
            assert!(
                matches!(
                    Prefix::default_for(&name(product)),
                    Err(PrefixError::Taken { prefix, .. }) if prefix == "ub-"
                ),
                "{product}"
            );
        }
        assert_eq!(Prefix::default_for(&name("board")).unwrap().as_str(), "bo-");
    }

    #[test]
    fn the_command_line_reads_a_prefix_with_from_str() {
        assert_eq!("ac-".parse::<Prefix>().unwrap().as_str(), "ac-");
        assert_eq!("ac-".parse::<Prefix>().unwrap().to_string(), "ac-");
        assert!("Ac-".parse::<Prefix>().is_err());
    }

    #[test]
    fn every_family_of_the_tool_has_classes_in_a_stylesheet_or_is_the_text_styles() {
        let classes = tool_classes();
        for family in FAMILIES {
            let used = classes.iter().any(|class| class.starts_with(family));
            assert!(used || family == "text-", "no class starts with {family}");
        }
        assert!(
            classes.iter().all(|class| !class.starts_with("text-")),
            "text- is the token source's, so a stylesheet of the tool defines none"
        );
    }
}
