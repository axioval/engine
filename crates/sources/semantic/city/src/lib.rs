//! City models as evidence: what the adapters reading them share.
//!
//! `CityJSON` and `CityGML` state one conceptual model in two encodings. An
//! adapter reads its format into [`CityParts`]; [`CityModel::new`] checks
//! that they hang together, [`session`] binds the model into an
//! [`EvidenceSession`], and a host takes each object's surfaces from
//! [`CityModel::shape`], at the highest or a chosen level of detail and less a
//! base, each coordinate rounded once. So a building is one object with one
//! shape whichever format it came in.
//!
//! This crate reads no format, meshes nothing and knows no geometry kernel.
#![forbid(unsafe_code)]

// `message!`, the wording of every message, in scope throughout.
#[macro_use(message)]
extern crate axioval_ir;

/// This crate's message catalogue, for a host to compile
/// ([`axioval_ir::wording::Catalogue`]).
pub const MESSAGES: axioval_ir::wording::CatalogueFiles = axioval_ir::wording::CatalogueFiles {
    owner: "axioval-city",
    en: include_str!("../messages/en.json"),
    de: include_str!("../messages/de.json"),
};

mod decimal;
mod geometry;
mod kinds;
mod model;
mod services;

pub use geometry::{
    CityPiece, CityShape, Lod, LodChoice, Polygon, Stated, StatedKind, Unshaped, Vertices,
};
pub use kinds::CityRole;
pub use model::{Attribute, CityModel, CityObject, CityParts, Format, Note};
mod words;

pub use services::{ATTRIBUTES, CHILDREN, session};
pub use words::CityWords;

#[cfg(doc)]
use axioval_engine::EvidenceSession;

/// The type system a rule package names city objects' types and attributes
/// in, one for every format and version: each names the same city objects,
/// and a model answers with `CityJSON`'s names for them.
pub const CITY_TYPE_SYSTEM: &str = "https://www.cityjson.org/schemas/cityobjects";
