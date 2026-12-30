//! The one IFC release a session reads, fixed from the file header.
//!
//! Every schema question in this crate (entity ancestry, relationship end
//! slots, attribute optionality, which relationship types exist) is answered
//! from the table of the release the file declares. IFC2X3 and IFC4 differ in
//! exactly these facts: `IfcRelSpaceBoundary.RelatedBuildingElement` is
//! optional in IFC2X3 and required in IFC4, `IfcZone` is an `IfcGroup` in
//! IFC2X3 and an `IfcSystem` in IFC4. Reading one release with the other's
//! table gives confident wrong answers, so the release is chosen once, here,
//! and passed to every service rather than looked up per call.

use ifc_schema::{Schema, SchemaVersion, ifc2x3, ifc4, ifc4x3};

/// Type system of the IFC2x3 TC1 release, as declared by `openbim.ifc`.
///
/// buildingSMART publishes no bSDD dictionary for IFC2x3, so `openbim.ifc`
/// identifies the release by its normative documentation root. Package
/// concepts must name IFC2x3 entities under exactly this identifier to bind to
/// IFC2X3 files; an IFC4 name does not bind to IFC2X3 data.
pub const IFC2X3_TYPE_SYSTEM: &str =
    "https://standards.buildingsmart.org/IFC/RELEASE/IFC2x3/TC1/HTML/";

/// Type system of the IFC4 ADD2 TC1 release, as declared by `openbim.ifc`.
///
/// Package concepts bind to data from this adapter only through an external
/// name in exactly this type system. It is the release's semantic identifier,
/// not a transport or documentation URL, and it differs per IFC release.
pub const IFC4_TYPE_SYSTEM: &str = "https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4";

/// Type system of the IFC4X3 ADD2 release: its bSDD dictionary identifier.
///
/// IFC4X3 renames and adds entities (`IfcBuiltElement`, `IfcFacility`), so
/// package concepts name its entities under this identifier of their own; an
/// IFC4 name does not bind to IFC4X3 data.
pub const IFC4X3_TYPE_SYSTEM: &str =
    "https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4.3";

/// The release a session is bound to.
///
/// Only releases the exact property resolver also reads are constructible:
/// a session whose properties would all be refused is not a useful session.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Release {
    /// Normative entity and type table of the release.
    pub(crate) schema: &'static Schema,
    /// Header token recorded on the snapshot and used in messages.
    pub(crate) label: &'static str,
    /// Semantic type-system identity declared on the snapshot.
    pub(crate) type_system: &'static str,
    /// The release, as upstream readers report the one they bound.
    pub(crate) version: SchemaVersion,
}

/// The schema of every release this adapter reads, the newest first.
pub(crate) fn schemas() -> [&'static Schema; 3] {
    [ifc4x3(), ifc4(), ifc2x3()]
}

impl Release {
    /// The newest other release this adapter reads that declares the entity
    /// `name`, by its label; `None` where none does.
    pub(crate) fn declared_elsewhere(&self, name: &str) -> Option<&'static str> {
        [
            (SchemaVersion::Ifc4x3, "IFC4X3", ifc4x3()),
            (SchemaVersion::Ifc4, "IFC4", ifc4()),
            (SchemaVersion::Ifc2x3, "IFC2X3", ifc2x3()),
        ]
        .into_iter()
        .filter(|(version, ..)| *version != self.version)
        .find(|(_, _, schema)| schema.entity(name).is_some())
        .map(|(_, label, _)| label)
    }

    /// The release a header declares, when it declares exactly one supported one.
    pub(crate) fn from_header(schemas: &[String]) -> Option<Self> {
        let [token] = schemas else {
            return None;
        };
        match SchemaVersion::from_header_token(token)? {
            SchemaVersion::Ifc2x3 => Some(Self {
                schema: ifc2x3(),
                label: "IFC2X3",
                type_system: IFC2X3_TYPE_SYSTEM,
                version: SchemaVersion::Ifc2x3,
            }),
            SchemaVersion::Ifc4 => Some(Self {
                schema: ifc4(),
                label: "IFC4",
                type_system: IFC4_TYPE_SYSTEM,
                version: SchemaVersion::Ifc4,
            }),
            // `ifc-properties` (≥ 0.4.1) resolves IFC4X3 ADD2 exactly.
            SchemaVersion::Ifc4x3 => Some(Self {
                schema: ifc4x3(),
                label: "IFC4X3",
                type_system: IFC4X3_TYPE_SYSTEM,
                version: SchemaVersion::Ifc4x3,
            }),
            // IFC4X1 and IFC4X2 (and any release added upstream later) are
            // bundled by `ifc-schema` but read by none of the services this
            // adapter binds; never alias them to a neighbouring release.
            _ => None,
        }
    }
}
