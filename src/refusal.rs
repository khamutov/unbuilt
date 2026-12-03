use std::fmt;

/// Why a request or a file was turned down. The message is plain words and quotes nothing that a
/// client sent, so it is safe to send back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The input breaks a rule of the format.
    Invalid(String),
    /// The board or the comment is not there.
    NotFound(String),
}

impl Refusal {
    pub fn invalid(message: impl Into<String>) -> Self {
        Refusal::Invalid(message.into())
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Refusal::NotFound(message.into())
    }

    pub fn message(&self) -> &str {
        match self {
            Refusal::Invalid(message) | Refusal::NotFound(message) => message,
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for Refusal {}
