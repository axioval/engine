//! Batteries-included facade for the Axioval rule engine.
//!
//! Re-exports are grouped the way the workspace is: the source-neutral
//! contracts and engine are always present, and each source adapter appears
//! under a module named for the format or library it adapts, behind a feature
//! of the same name. Output sinks follow the same rule (`bcf`, `bcf_api`
//! for BCF API servers, `bcf_snapshot` for viewpoint images, `xlsx` for
//! spreadsheet workbooks, and `html` for HTML reports). Package archives
//! are read through `mcs` (`.mcs` rule sets and template libraries), which
//! shares the facade's `axioval-ir` types, as does `binary`, the binary
//! interchange format of packages, reports, tables and meshes. Host compositions
//! of several adapters come from the host layer: `ifc_geometry` (feature
//! `ifc-geometry`) meshes IFC bodies and registers them as the Axiolid
//! geometry services of an IFC session, with city models
//! (features `citygml` and `cityjson`) placed beside them and its bodies
//! compared with point clouds (feature `pointcloud`).
#![forbid(unsafe_code)]

pub use axioval_engine as engine;
pub use axioval_ir as ir;
pub use axioval_rules as rules;

#[cfg(feature = "axiolid")]
pub use axioval_axiolid as axiolid;
#[cfg(feature = "bcf")]
pub use axioval_bcf as bcf;
#[cfg(feature = "bcf-api")]
pub use axioval_bcf_api as bcf_api;
#[cfg(feature = "bcf-snapshot")]
pub use axioval_bcf_snapshot as bcf_snapshot;
#[cfg(feature = "binary")]
pub use axioval_binary as binary;
#[cfg(feature = "city")]
pub use axioval_city as city;
#[cfg(feature = "citygml")]
pub use axioval_citygml as citygml;
#[cfg(feature = "cityjson")]
pub use axioval_cityjson as cityjson;
#[cfg(feature = "ifc-geometry")]
pub use axioval_host_ifc_axiolid as ifc_geometry;
#[cfg(feature = "html")]
pub use axioval_html as html;
#[cfg(feature = "icdd")]
pub use axioval_icdd as icdd;
#[cfg(feature = "ifc")]
pub use axioval_ifc as ifc;
#[cfg(feature = "mcs")]
pub use axioval_mcs as mcs;
#[cfg(feature = "pointcloud")]
pub use axioval_pointcloud as pointcloud;
#[cfg(feature = "xlsx")]
pub use axioval_xlsx as xlsx;

/// Builds the maintained trusted capability registry.
///
/// # Errors
///
/// Returns an error if two maintained capabilities declare the same stable ID.
pub fn default_registry() -> Result<engine::CapabilityRegistry, engine::EngineError> {
    rules::register_builtins(engine::CapabilityRegistry::new())
}

/// The words of every format the enabled features read, for telling where rules
/// name one ([`engine::neutrality`]).
#[must_use]
pub fn source_words() -> Vec<&'static dyn engine::neutrality::SourceWords> {
    vec![
        #[cfg(feature = "ifc")]
        &ifc::IfcWords,
        #[cfg(feature = "city")]
        &city::CityWords,
    ]
}

/// The authoring catalogue of the default registry, with the concept
/// vocabulary of `packages`: what a rule may be built from, as versioned
/// JSON (see [`engine::catalogue`]).
///
/// # Errors
///
/// When the registry cannot be built or a capability lacks catalogue
/// texts.
pub fn catalogue(
    packages: &[ir::DefinitionPackage],
) -> Result<engine::catalogue::Catalogue, Box<dyn std::error::Error + Send + Sync>> {
    Ok(rules::catalogue::catalogue(&default_registry()?, packages)?)
}

/// The message catalogues of every crate the enabled features link, in the
/// languages of [`ir::wording::Locale`]: what words a report's messages by
/// code ([`ir::Report::word`]).
///
/// # Errors
///
/// When two crates give one code different texts, which the message gate
/// excludes.
pub fn messages() -> Result<ir::wording::Catalogue, ir::wording::CatalogueError> {
    ir::wording::Catalogue::compile(&message_files())
}

/// The catalogue files [`messages`] compiles, for a host with messages of
/// its own to compile beside them.
#[must_use]
pub fn message_files() -> Vec<ir::wording::CatalogueFiles> {
    vec![
        ir::wording::MESSAGES,
        engine::MESSAGES,
        rules::MESSAGES,
        #[cfg(feature = "ifc")]
        ifc::MESSAGES,
        #[cfg(feature = "axiolid")]
        axiolid::MESSAGES,
        #[cfg(feature = "ifc-geometry")]
        ifc_geometry::MESSAGES,
        #[cfg(feature = "city")]
        city::MESSAGES,
        #[cfg(feature = "citygml")]
        citygml::MESSAGES,
        #[cfg(feature = "cityjson")]
        cityjson::MESSAGES,
        #[cfg(feature = "pointcloud")]
        pointcloud::MESSAGES,
    ]
}
