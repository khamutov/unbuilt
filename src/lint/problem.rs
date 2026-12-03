//! A problem the check found, and the rule that found it.

use std::fmt;
use std::path::PathBuf;

/// Declares the rules from one list, so that a rule cannot have a variant without a name or be
/// missing from `Rule::ALL`.
macro_rules! rules {
    ($($variant:ident => $name:literal,)*) => {
        /// The rules of the check, by the word that a problem names them with.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Rule {
            $($variant,)*
        }

        impl Rule {
            /// Every rule, in the order of the declaration.
            pub const ALL: &[Rule] = &[$(Rule::$variant,)*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Rule::$variant => $name,)*
                }
            }
        }
    };
}

rules! {
    Script => "script",
    External => "external",
    Link => "link",
    Outside => "outside",
    Class => "class",
    Prefix => "prefix",
    Literal => "literal",
    Token => "token",
    Index => "index",
    Screen => "screen",
    Frame => "frame",
    Board => "board",
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The path from the design folder.
    pub file: PathBuf,
    pub line: usize,
    pub rule: Rule,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: [{}] {}",
            self.file.display(),
            self.line,
            self.rule,
            self.message
        )
    }
}
