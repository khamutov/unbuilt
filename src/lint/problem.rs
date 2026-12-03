//! A problem the check found, and the rule that found it.

use std::fmt;
use std::path::PathBuf;

/// The rules of the check, by the word that a problem names them with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    Script,
    External,
    Link,
    Outside,
    Class,
    Prefix,
    Literal,
    Token,
    Index,
    Screen,
    Frame,
    Board,
}

impl Rule {
    pub fn name(self) -> &'static str {
        match self {
            Rule::Script => "script",
            Rule::External => "external",
            Rule::Link => "link",
            Rule::Outside => "outside",
            Rule::Class => "class",
            Rule::Prefix => "prefix",
            Rule::Literal => "literal",
            Rule::Token => "token",
            Rule::Index => "index",
            Rule::Screen => "screen",
            Rule::Frame => "frame",
            Rule::Board => "board",
        }
    }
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
