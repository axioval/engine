//! An open binary interchange format for rule packages, reports, tables and
//! meshes, lossless for everything the JSON contracts carry.
//!
//! A file is a small header, a table of sections and the sections. What the
//! JSON contracts state is deterministic CBOR (`axioval-cbor`) in exactly
//! their `serde` form, so there is no second schema; the coordinates and
//! indices of meshes are little-endian arrays, aligned for direct use. The
//! format is specified in full in `docs/src/binary.md`.
//!
//! - [`Contents`] is everything a file holds: [`Contents::to_bytes`] and
//!   [`Contents::from_bytes`] are inverse to each other, and equal contents
//!   are equal bytes.
//! - [`Container`] reads single sections of a file in memory or on disk: a
//!   report's [`Summary`], or one mesh, without the rest.
//! - [`BinaryProfile`] is the export profile `axioval-binary`.
//!
//! A file is untrusted input: every offset, length, checksum and count is
//! checked before it is used, and nothing is allocated from a stated length
//! alone. What a newer writer added is either kept or refused, never
//! dropped; see [`Contents::unknown`] and [`Error::Document`].
#![forbid(unsafe_code)]

mod container;
mod contents;
mod error;
mod mesh;
mod profile;

pub use axioval_cbor as cbor;
pub use container::{
    Container, InFile, Kind, Limits, MAGIC, MAJOR, MINOR, SKIPPABLE, Section, Source,
};
pub use contents::{CheckRecord, Contents, OutcomeCounts, Summary, UnknownSection};
pub use error::Error;
pub use mesh::{Colour, Exactness, Mesh, MeshInfo};
pub use profile::{BinaryProfile, PROFILE_ID};
