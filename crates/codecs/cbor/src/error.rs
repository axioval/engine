use std::fmt;

use thiserror::Error;

/// Why a value was not written or a document not read, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// What is wrong.
    pub problem: Problem,
    /// The offset into the document, for one that was read.
    pub offset: Option<usize>,
}

/// What is wrong with a value or a document.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum Problem {
    /// Writing a `NaN` or an infinity, or reading one.
    #[error("a number is not finite")]
    NotFinite,
    /// An integer below `i64::MIN` or above `u64::MAX`.
    #[error("an integer is out of range")]
    IntegerRange,
    /// A map key that JSON could not write as text.
    #[error("a map key is not text")]
    KeyNotText,
    /// The same key twice in one map.
    #[error("the key {0:?} is stated twice")]
    DuplicateKey(String),
    /// Map keys not in the bytewise order of their encodings.
    #[error("the key {0:?} is out of order")]
    KeyOrder(String),
    /// Arrays and maps nested deeper than the limit.
    #[error("arrays and maps are nested deeper than {0}")]
    TooDeep(usize),
    /// More items than the limit.
    #[error("the document holds more than {0} items")]
    TooManyItems(usize),
    /// The document ends inside an item, or a length runs past its end.
    #[error("the document ends early")]
    Truncated,
    /// Bytes after the document's one value.
    #[error("bytes follow the value")]
    Trailing,
    /// An integer, length or floating-point number not in its shortest form.
    #[error("a number or length is not in its shortest form")]
    NotShortest,
    /// An item this encoding does not use: a byte string, a tag, an
    /// indefinite length or an unassigned simple value.
    #[error("the initial byte 0x{0:02x} has no meaning here")]
    Unsupported(u8),
    /// Text that is not UTF-8.
    #[error("text is not UTF-8")]
    NotUtf8,
    /// The type read or written refuses the value.
    #[error("{0}")]
    Contract(String),
    /// A member or value the type read does not keep.
    #[error("{0} is not kept by the contract it is read as")]
    NotKept(String),
}

impl Error {
    pub(crate) fn at(problem: Problem, offset: usize) -> Self {
        Self {
            problem,
            offset: Some(offset),
        }
    }

    /// The error with `offset`, unless it has one.
    pub(crate) fn or_at(mut self, offset: usize) -> Self {
        self.offset.get_or_insert(offset);
        self
    }
}

impl From<Problem> for Error {
    fn from(problem: Problem) -> Self {
        Self {
            problem,
            offset: None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.problem.fmt(f)?;
        match self.offset {
            Some(offset) => write!(f, " (at byte {offset})"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for Error {}

impl serde::ser::Error for Error {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Problem::Contract(message.to_string()).into()
    }
}

impl serde::de::Error for Error {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Problem::Contract(message.to_string()).into()
    }
}
