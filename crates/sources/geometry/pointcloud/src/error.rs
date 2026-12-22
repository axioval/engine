//! Why a point cloud file cannot be read.

use thiserror::Error;

/// A file that is not read, by name of what is wrong with it.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum PointCloudFileError {
    /// Neither a LAS, LAZ nor E57 file, or one its own statements contradict.
    #[error("{0}")]
    Invalid(String),
    /// A file of a kind that is not read.
    #[error("{0}")]
    Unsupported(String),
    /// The points near the model take more memory than they may.
    #[error("{0}")]
    TooLarge(String),
}

pub(crate) fn invalid(why: impl Into<String>) -> PointCloudFileError {
    PointCloudFileError::Invalid(why.into())
}

pub(crate) fn unsupported(why: impl Into<String>) -> PointCloudFileError {
    PointCloudFileError::Unsupported(why.into())
}

impl From<std::io::Error> for PointCloudFileError {
    fn from(error: std::io::Error) -> Self {
        Self::Invalid(message!("the file cannot be read: {error}", error))
    }
}
