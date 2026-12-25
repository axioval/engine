//! `CityGML` city models as evidence sources.
//!
//! [`import_city_gml_session`] reads a `CityGML` 2.0 or 3.0 document into
//! an immutable [`EvidenceSession`], its city objects named and typed as
//! `CityJSON` names them, so a building is one object whichever encoding it
//! came in. [`read_city_gml`] gives the same document as a [`CityModel`] to a
//! host that meshes it.
//!
//! The same geographic markup carries zoning plans: [`read_zoning_plan`]
//! reads the regulating areas and lines of an `XPlanGML` document as the
//! engine's context zones.
//!
//! The document is read defensively: no document type and so no entity, no
//! reference out of the document, bounds on size and depth, and a reference
//! leading back to itself refused. A malformed document is refused as a whole,
//! by name; what is not read (textures, points and lines, extensions' types)
//! is an integrity warning. What a city model means is `axioval-city`'s, which
//! every format of one shares. This crate depends on no geometry kernel and on
//! no other adapter.
#![forbid(unsafe_code)]

// `message!`, the wording of every message, in scope throughout.
#[macro_use(message)]
extern crate axioval_ir;

/// This crate's message catalogue, for a host to compile
/// ([`axioval_ir::wording::Catalogue`]).
pub const MESSAGES: axioval_ir::wording::CatalogueFiles = axioval_ir::wording::CatalogueFiles {
    owner: "axioval-citygml",
    en: include_str!("../messages/en.json"),
    de: include_str!("../messages/de.json"),
};

mod attributes;
mod geometry;
mod model;
mod objects;
mod xml;
mod zoning_plan;

use axioval_city::CityModel;
use axioval_engine::EvidenceSession;

pub use model::{CityGmlError, MAX_BYTES, is_city_gml, read_city_gml};
pub use zoning_plan::{is_zoning_plan, read_zoning_plan};

/// The system part of a `CityGML` source's identity: `citygml:<file>`.
pub const CITYGML_SOURCE: &str = "citygml";

/// Reads a `CityGML` document into an evidence session over one source named
/// `document`.
///
/// # Errors
///
/// A document [`read_city_gml`] refuses, or a blank `document`.
pub fn import_city_gml_session(
    document: impl Into<String>,
    bytes: &[u8],
) -> Result<EvidenceSession, CityGmlError> {
    let model: CityModel = read_city_gml(bytes)?;
    axioval_city::session(model, document, bytes).map_err(CityGmlError::Session)
}
