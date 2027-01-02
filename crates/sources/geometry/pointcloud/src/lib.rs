//! Point clouds as evidence for Axioval: LAS, LAZ and E57 files streamed
//! into an index of the points near the bodies of a model, and bodies
//! measured against it.
//!
//! A cloud is never a source of objects. A host opens each file
//! ([`PointCloudFile`]), says where it stands and how accurate it is, and
//! streams its points into a [`ScanIndexBuilder`], which keeps those near
//! the surfaces it was given and counts them against a memory limit. The
//! [`ScanIndex`] it finishes is the engine's
//! [`PointCloudService`](axioval_engine::PointCloudService).
//!
//! What a point proves, and what the absence of points does not, is set out
//! at the engine's service and in the two measurements (`side.rs`,
//! `distance.rs`).

// `message!`, the wording of every message, in scope throughout.
#[macro_use(message)]
extern crate axioval_ir;

/// This crate's message catalogue, for a host to compile
/// ([`axioval_ir::wording::Catalogue`]).
pub const MESSAGES: axioval_ir::wording::CatalogueFiles = axioval_ir::wording::CatalogueFiles {
    owner: "axioval-pointcloud",
    en: include_str!("../messages/en.json"),
    de: include_str!("../messages/de.json"),
};

mod cover;
mod crs;
mod distance;
mod e57;
mod error;
mod file;
mod index;
mod las;
mod shape;
mod side;
mod solid;
mod triangle;

pub use error::PointCloudFileError;
pub use file::{PointCloudBytes, PointCloudFile, PointCloudFormat, PointTally};
pub use index::{Cloud, ScanIndex, ScanIndexBuilder};
