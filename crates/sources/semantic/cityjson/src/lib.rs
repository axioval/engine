//! `CityJSON` city models as evidence sources.
//!
//! [`import_city_json_session`] reads a `CityJSON` 1.1 or 2.0 file into an
//! immutable [`EvidenceSession`]: every city object (a building, a part, a
//! parcel, a road) under its own id, its type as its kind, its `attributes`
//! as properties, and its parents and children as relationships.
//! [`read_city_json`] gives the same file as a [`CityModel`] to a host that
//! meshes it.
//!
//! What a city model means is `axioval-city`'s, which every format of one
//! shares; this crate reads the format. It depends on no geometry kernel and
//! on no other adapter. What it does not read (textures, points and lines,
//! extensions' types) is reported as an integrity warning, never dropped in
//! silence, and a malformed file is refused as a whole.
#![forbid(unsafe_code)]

// `message!`, the wording of every message, in scope throughout.
#[macro_use(message)]
extern crate axioval_ir;

/// This crate's message catalogue, for a host to compile
/// ([`axioval_ir::wording::Catalogue`]).
pub const MESSAGES: axioval_ir::wording::CatalogueFiles = axioval_ir::wording::CatalogueFiles {
    owner: "axioval-cityjson",
    en: include_str!("../messages/en.json"),
    de: include_str!("../messages/de.json"),
};

mod json;
mod model;

use axioval_city::CityModel;
use axioval_engine::EvidenceSession;

pub use model::{CityJsonError, MAX_BYTES, is_city_json, read_city_json};

/// The system part of a `CityJSON` source's identity: `cityjson:<file>`.
pub const CITYJSON_SOURCE: &str = "cityjson";

/// Reads a `CityJSON` file into an evidence session over one source named
/// `document`.
///
/// # Errors
///
/// A file [`read_city_json`] refuses, or a blank `document`.
pub fn import_city_json_session(
    document: impl Into<String>,
    bytes: &[u8],
) -> Result<EvidenceSession, CityJsonError> {
    let model: CityModel = read_city_json(bytes)?;
    axioval_city::session(model, document, bytes).map_err(CityJsonError::Session)
}
