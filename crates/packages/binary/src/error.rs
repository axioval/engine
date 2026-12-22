use thiserror::Error;

use crate::Section;

/// Why a file was not read, or contents not written.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// The file does not start with [`MAGIC`](crate::MAGIC).
    #[error("this is not an axioval binary file")]
    NotThisFormat,
    /// A major version this reader does not know.
    #[error(
        "the file is of format version {major}.{minor}; this reader knows version {}",
        crate::MAJOR
    )]
    Version {
        /// The major version stated.
        major: u16,
        /// The minor version stated.
        minor: u16,
    },
    /// The file is shorter or longer than its header states.
    #[error("the file has {actual} bytes and its header states {stated}: it is cut or added to")]
    Length {
        /// What the header states.
        stated: u64,
        /// What there is.
        actual: u64,
    },
    /// The header, the section table or the layout breaks a rule.
    #[error("the file is malformed: {0}")]
    Malformed(String),
    /// A checksum that does not match.
    #[error("{0} is damaged: its checksum does not match")]
    Checksum(String),
    /// A section a reader must know to understand the file.
    #[error(
        "the file holds a section of kind {0}, which this version does not know and must not skip"
    )]
    UnknownSection(u32),
    /// More than the reader's [`Limits`](crate::Limits) allow.
    #[error("{what} is {value}, above the limit of {limit}")]
    Limit {
        /// What is bounded.
        what: &'static str,
        /// What the file states.
        value: u64,
        /// The limit.
        limit: u64,
    },
    /// The file holds no such section.
    #[error("the file holds no {0}")]
    Missing(String),
    /// A section whose CBOR is not the encoding of its contract, or holds a
    /// member this version does not know.
    #[error("{section}: {error}")]
    Document {
        /// The section, by name.
        section: String,
        /// What is wrong, and where in the section.
        error: axioval_cbor::Error,
    },
    /// Contents that contradict each other or cannot be written.
    #[error("{0}")]
    Contents(String),
    /// The file could not be read.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl Error {
    pub(crate) fn malformed(what: impl Into<String>) -> Self {
        Self::Malformed(what.into())
    }

    pub(crate) fn document(section: Section) -> impl FnOnce(axioval_cbor::Error) -> Self {
        move |error| Self::Document {
            section: section.name(),
            error,
        }
    }

    pub(crate) fn writing(what: &str) -> impl FnOnce(axioval_cbor::Error) -> Self + '_ {
        move |error| Self::Contents(format!("{what} cannot be written: {error}"))
    }
}
