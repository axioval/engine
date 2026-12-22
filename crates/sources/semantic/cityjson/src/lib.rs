//! `CityJSON` city models as evidence sources.
//!
//! [`import_city_json_session`] reads a `CityJSON` 1.1 or 2.0 file into an
//! immutable [`EvidenceSession`]: every city object (a building, a part, a
//! parcel, a road) under its own id, its type as its kind, its `attributes`
//! as properties, and its parents and children as relationships.
//! [`read_city_json`] gives the same file to a host that meshes it:
//! [`CityJson::shape`] states an object's surfaces as polygons at the
//! highest or a chosen level of detail, with the vertex transform applied
//! exactly.
//!
//! The adapter depends on no geometry kernel and on no other adapter. What
//! it does not read (textures, points and lines, extensions' types) is
//! reported as an integrity warning, never dropped in silence, and a
//! malformed file is refused as a whole.
#![forbid(unsafe_code)]

mod decimal;
mod geometry;
mod json;
mod kinds;
mod model;
mod services;

use std::fmt::Write as _;
use std::sync::Arc;

use axioval_engine::{
    CoordinateSystemServiceHandle, EvidenceSession, PropertyResolutionServiceHandle,
    RelationshipSelectionServiceHandle, ResourceServiceHandle, SourceIntegrityServiceHandle,
    SourceMetadata, SourceSnapshot, TypeHierarchyServiceHandle,
};
use axioval_ir::contract::SourceField;
use axioval_ir::{Object, ObjectId, Project, SourceId};
use sha2::{Digest, Sha256};

pub use geometry::{CityPiece, CityShape, Lod, LodChoice, Polygon, Unshaped};
pub use kinds::CityRole;
pub use model::{CityJson, CityJsonError, MAX_BYTES, is_city_json, read_city_json};
pub use services::{
    APPEARANCE_NOT_READ, ATTRIBUTES, CHILDREN, EXTENSION_TYPE, ONE_SIDED_RELATION, POINTS_NOT_READ,
};

/// The type system a rule package names city objects' types and attributes
/// in. One for the versions read: 1.1 and 2.0 name the same city objects,
/// 2.0 adding `GenericCityObject`.
pub const CITYJSON_TYPE_SYSTEM: &str = "https://www.cityjson.org/schemas/cityobjects";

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
    let source = SourceId::new(CITYJSON_SOURCE, document.into())
        .map_err(|error| CityJsonError::Identity(error.to_string()))?;
    let model = read_city_json(bytes)?;
    let mut fingerprint = String::from("sha256:");
    for byte in Sha256::digest(bytes) {
        let _ = write!(fingerprint, "{byte:02x}");
    }
    let session = |error: &dyn std::fmt::Display| CityJsonError::Session(error.to_string());
    let objects = model
        .objects()
        .map(|(id, kind)| Ok(Object::new(ObjectId::new(source.clone(), id)?, kind)))
        .collect::<Result<Vec<_>, axioval_ir::IrError>>()
        .map_err(|error| session(&error))?;
    let project = Project::new(objects).map_err(|error| session(&error))?;
    let schema = format!("CityJSON {}", model.version());
    let snapshot = SourceSnapshot::try_new(source.clone(), fingerprint.clone(), fingerprint)
        .and_then(|snapshot| snapshot.with_schema(schema))
        .and_then(|snapshot| snapshot.with_type_system(CITYJSON_TYPE_SYSTEM))
        .map_err(|error| session(&error))?;
    let city = Arc::new(services::City {
        model: Arc::new(model),
        snapshots: Arc::from([snapshot.clone()]),
    });
    EvidenceSession::try_new(project, [snapshot])
        .map_err(|error| session(&error))?
        .with_service(PropertyResolutionServiceHandle::new(city.clone()))
        .and_then(|s| s.with_service(RelationshipSelectionServiceHandle::new(city.clone())))
        .and_then(|s| s.with_service(TypeHierarchyServiceHandle::new(city.clone())))
        .and_then(|s| s.with_service(CoordinateSystemServiceHandle::new(city.clone())))
        .and_then(|s| s.with_service(ResourceServiceHandle::new(city.clone())))
        .and_then(|s| s.with_service(SourceIntegrityServiceHandle::new(city)))
        .and_then(|s| {
            // The file names no application, so that field is read and empty.
            s.with_source_metadata(
                &source,
                SourceMetadata::new().with(SourceField::Application, Vec::<String>::new()),
            )
        })
        .map_err(|error| session(&error))
}
