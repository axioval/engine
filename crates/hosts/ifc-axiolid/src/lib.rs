//! IFC body geometry as Axiolid meshes, registered into a check's session.
//!
//! This is host composition, not an adapter: `axioval-ifc` must not know
//! Axiolid and `axioval-axiolid` must not know IFC, so the host reads the
//! same model bytes a second time, meshes each product with `ifc-geometry`,
//! and hands the meshes to the geometry services under the object
//! identities the IFC session already uses. This crate is that composition
//! as a library, so every host (the `axioval` command line, a web service,
//! a desktop application, a batch runner) attaches the same geometry the
//! parity harness proves. It sits in the host layer, the one place allowed
//! to depend on both adapters.
//!
//! A host imports each model into an [`EvidenceSession`] through the IFC
//! adapter (federating several with `EvidenceSession::federate`), keeps
//! each source's bytes in [`ModelBytes`], and calls [`attach`]:
//!
//! ```no_run
//! # fn run(session: axioval_engine::EvidenceSession, bytes: axioval_host_ifc_axiolid::ModelBytes)
//! # -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
//! use axioval_host_ifc_axiolid::{Options, attach};
//!
//! let (session, report) = attach(session, &bytes, Options::meshes(false))?;
//! for (object, reason) in &report.unmeasured {
//!     eprintln!("{object}: {reason}");
//! }
//! # let _ = session;
//! # Ok(())
//! # }
//! ```
//!
//! With several models, every source is meshed into one geometry set under
//! its own source-qualified identities, and every service is bound to all
//! the session's snapshots. A clash between objects of two files is then an
//! ordinary pair of the set.
//!
//! Geometry is never re-aligned: each source is meshed in its own model
//! coordinates, so the set is one frame only for sources that share the
//! first source's coordinate system (`compare_coordinate_systems` with the
//! default tolerances: the same world frame, and the same map conversion or
//! none on either side). A source that does not, or whose coordinate system
//! cannot be read, contributes its physical objects as unmeasured with the
//! reason, so every geometric check touching them is not evaluated rather
//! than measured in the wrong place. A host that knows the models overlay
//! as delivered can declare it ([`Options::with_declared_shared_frame`]):
//! a source whose frame is left open only by statements its file does not
//! make, or makes ambiguously, is then measured in the first source's
//! frame and named in [`GeometryReport::declared_frame_sources`]; one
//! whose stated frame differs stays unmeasured.
//!
//! Every object ends up in exactly one of three states, because the geometry
//! services treat them differently:
//!
//! - **meshed**, either exactly (every face planar, so the mesh is the shape)
//!   or as a tessellation within the deviation the compiler certifies;
//! - **no body**: it occupies no material (a storey, a zone, an opening);
//! - **unmeasured**: it is physical but could not be meshed. Measurements it
//!   could affect refuse rather than act as if it were not there.
//!
//! A group (a zone) has no body, but its plan footprint is the union of its
//! members', so the bridge also declares every group's membership.
//!
//! A physical product with no body of its own that is decomposed into parts
//! (`IfcRelAggregates`, at any depth: a stair into flights and landings, a
//! roof into slabs, a wall into layers) is measured as the union of its
//! parts' bodies (`AxiolidGeometry::compose`): exact when every part is,
//! tessellated within the largest deviation of its parts otherwise, with an
//! exact body where every part has one. If any part is unmeasured, the whole
//! is too, with a reason naming the first such part. A product with no body
//! and no parts stays unmeasured: as `no shape representation` when it has
//! no representation at all, which is model data its author can fix and is
//! also reported once per object as the integrity warning
//! [`NO_SHAPE_REPRESENTATION`] (as an obstacle it obstructs nothing,
//! `AxiolidGeometry::with_shapeless`, #458; every measurement of the
//! product itself stays not evaluated), or as `no body representation; it has …`
//! naming the identifiers of the representations it has, none of which the
//! bridge measures as a body. The whole
//! keeps its own identity, and a whole and its own parts share material, so
//! no pairwise rule ever pairs them (`ProximityService::shares_body`).
//!
//! With [`Options::exact_boundaries`], a body whose lowered graph has an
//! exact construction (a rigidly placed extrusion, revolution or swept disk,
//! one less its extruded openings or clipped by half-spaces, or several
//! such items; see
//! `axioval_axiolid::exact_boundary`) also gets its exact boundary
//! registered beside the mesh, built from the same graph the mesh is compiled
//! from, so placement and mirroring are the mesh's own. The proximity service
//! then certifies distances between curved bodies the chord deviation would
//! leave open. A boundary is registered only when its extent agrees with the
//! mesh's within the chord deviation, and only when some tessellated body
//! has one: two exact meshes are never certified, so boundaries of planar
//! bodies alone would be built for nothing.
//!
//! Every tessellated body also gets the height its construction states
//! exactly, whatever its plan outline (`axioval_axiolid::certified_vertical_extent`:
//! an extrusion with horizontal caps spans them, a tilted one lies in its
//! profile's box, a faceted mesh or B-rep spans its vertices, a difference
//! lies within its subject's), read from the same graph and registered where it agrees
//! with the mesh, so a curved slab whose flat top is a floor stays at it
//! instead of rising its chord deviation into the room above (#393).
//!
//! A product on an IFC4X3 `IfcLinearPlacement` is placed where its linear
//! expression puts it: every lowering derives the frame from the basis
//! curve through `ifc-geometry`'s evaluator-taking entry points
//! (`LoweringSession::with_curve_evaluator`,
//! `product_world_transform_with_evaluator`, openbimrs/ifc#353) with the
//! Axiolid reference evaluator, in IFC4.3's (tangent, left, up) frame
//! (#355). A cached `CartesianPosition` is checked against the derived one
//! (`CachedPositionPolicy::Verify`, #354): farther apart than the model's
//! tolerance leaves the product unmeasured with both positions named. An
//! `IfcParameterValue` along an alignment is refused by name (#347). Where
//! the derivation would ignore a frame the file states (a `PlacementRelTo`
//! or a basis curve placed off the identity, openbimrs/ifc#357), the
//! product is unmeasured with that reason (`Linear`), never misplaced.
//!
//! Relationships derived from geometry (`axioval:derived.*`) need to know
//! which objects are spaces and which are doors, windows or openings. An
//! opening occupies no material, so its void is meshed separately and handed
//! to the derivation alone.
//!
//! The same void is registered with the geometry as the opening's
//! (`AxiolidGeometry::with_void`, #383): the opening stays bodiless, so no
//! clash, obstacle, support, space boundary, facade or route ever sees it,
//! but the proximity handle's view measuring voids and the extents measure
//! it as the solid of its void where a rule names it (a distance to a duct
//! through it, a duct contained in it, its height).
//!
//! A host is meshed net of its openings (`lower_product_net_with`). Since
//! `ifc-geometry` 0.13 (openbimrs/ifc#388) the openings are subtracted in
//! the host's own frame and one `Instance` with the host's world transform
//! sits above the result, so a flush opening keeps the coincidence its file
//! states however far out a georeferenced site lies; the mesh and the exact
//! boundary walk through that `Instance` like any placement. In an
//! IFC4 or IFC4X3 file, an `IfcOpeningElement` whose every representation is
//! `Reference` is taken as already applied (`ReferenceOnlyOpenings::
//! TakeAsApplied`, openbimrs/ifc#351): IFC4 states that such a
//! representation "is not subtracted, it is provided in addition to the hole
//! in the Body shape representation of the voided element", as Reference
//! View exports author it. The host is measured from its `Body` as authored,
//! its evidence names the openings (`;applied-openings:`), and the result
//! lists each with the reason. Such an opening's void is its `Reference`
//! solid. An opening with no representation, or with any other
//! representation, is refused as before and leaves its host unmeasured; an
//! IFC2X3 file states no such reading, so none is taken there.

// `message!`, the wording of every message, in scope throughout.
#[macro_use(message)]
extern crate axioval_ir;

/// This crate's message catalogue, for a host to compile
/// ([`axioval_ir::wording::Catalogue`]).
pub const MESSAGES: axioval_ir::wording::CatalogueFiles = axioval_ir::wording::CatalogueFiles {
    owner: "axioval-host-ifc-axiolid",
    en: include_str!("../messages/en.json"),
    de: include_str!("../messages/de.json"),
};

use crate::library::Worded as _;
use axioval_ir::wording::Listed as _;
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use axiolid_contracts::{ExecutionOptions, GeomError};
use axiolid_core::{BooleanOperator, Tolerance, Transform3};
use axiolid_curve::{Curve2, Curve3};
use axiolid_evaluate::ReferenceCurveEvaluator;
use axiolid_mesh_boolean_boolmesh::BoolmeshBoolean;
use axiolid_mesh_compile::deviation::{COINCIDENT_OPERANDS, MESH_TO_EXACT, SNAPPED_OPERANDS};
use axiolid_mesh_compile::{
    DeviationBound, DeviationContribution, DeviationPath, DeviationReport, ReferenceMeshCompiler,
};
use axiolid_mesh_compile_contract::MeshCompiler;
use axiolid_model::{
    GeometryGraph, GeometryGraphBuilder, GeometryNode, NodeId, SolidOperation, SurfaceRelation,
};
use axiolid_primitive::Primitive;
use axiolid_profile::{Profile, SectionProfile};
use axiolid_surface::Surface;
use axioval_axiolid::{
    AxiolidBoundaryCoverageService, AxiolidContactService, AxiolidDerivedRelationshipService,
    AxiolidEnvelopeMembershipService, AxiolidFacadeAreaService, AxiolidFreeSpaceService,
    AxiolidGeometry, AxiolidGroundService, AxiolidGuardService, AxiolidLeafGlazingService,
    AxiolidLinearQuantityService, AxiolidMetricRoutingService, AxiolidPlanAreaService,
    AxiolidPlanSpanService, AxiolidProximityService, AxiolidSightService, AxiolidSpaceService,
    AxiolidTriangleCountService, AxiolidVerticalExtentService, AxiolidWalkabilityService,
    AxiolidWalkingSurfaceService, ExactBoundary, VerticalExtentBounds, certified_vertical_extent,
    difference_subjects,
};
use axioval_engine::{
    AlignmentServiceHandle, BodyContainment, BoundaryCoverageServiceHandle, ContactServiceHandle,
    CoordinateSystemError, CoordinateSystemServiceHandle, DerivedRelationshipServiceHandle,
    EnvelopeMembershipError, EnvelopeMembershipEvidence, EnvelopeMembershipRequest,
    EnvelopeMembershipService, EnvelopeMembershipServiceHandle, EvidenceSession,
    FacadeAreaServiceHandle, FreeSpaceServiceHandle, GuardServiceHandle, KeptMeasurements,
    LeafGlazingServiceHandle, LinearQuantityServiceHandle, LocalOrigin, LocalOrigins,
    MemberAxisServiceHandle, MetricRoutingServiceHandle, Parallelism, PlanAreaServiceHandle,
    PlanSpanServiceHandle, PropertyRequest, PropertyResolution, PropertyResolutionServiceHandle,
    ProximityRequest, ProximityService, ProximityServiceHandle, RelationshipEdgesRequest,
    RelationshipQuery, RelationshipSelectionRequest, RelationshipSelectionServiceHandle,
    SemanticRelationship, SightServiceHandle, SourceSnapshot, SpaceServiceHandle,
    TerrainServiceHandle, TraversalDirection, TriangleCountServiceHandle,
    TypeHierarchyServiceHandle, VerticalExtentServiceHandle, WalkabilityServiceHandle,
    WalkingSurfaceServiceHandle,
};
use axioval_ir::{ObjectId, PropertyValue, SourceId};
use axioval_rules::{CoordinateAspect, CoordinateTolerance, compare_coordinate_systems};
use ifc_geometry::constraint::local::PlacementResolver;
use ifc_geometry::lower::{
    AppliedReason, LoweringSession, NetOptions, ReferenceOnlyOpenings, lower_connection_surface,
    lower_product_net_with, lower_product_representation, lower_representation_item,
};
use ifc_geometry::{CachedPositionPolicy, GeometryError, RepresentationPurpose, Transform};
use ifc_model::{EntityId, Model};
use ifc_spatial::relation::boundary::{ConnectionGeometryAnomaly, SpaceBoundary};
use ifc_spatial::{SpatialAnomaly, SpatialKind, SpatialTree};
use std::sync::{Arc, OnceLock};

pub use axioval_city::LodChoice;
pub use city::PlacedSource;
pub use cloud::{
    DEFAULT_POINT_CLOUD_REACH_METRES, PointCloudFrame, PointCloudInput, PointCloudRecord,
    PointClouds,
};
pub use derived::{DEFAULT_TOLERANCE_METRES, DerivedMatch, MatchedBy, Matching, Unmatched};
pub use model_data::ModelDataCauses;
pub use prepared::KeptBodies;

mod alignment;
mod authored_faces;
mod axes;
mod chain;
mod city;
mod cloud;
mod derived;
mod glazing;
mod library;
mod local_frame;
mod model_data;
mod outer_bound;
mod prepared;
mod prepared_bytes;
mod proof;
mod records;
mod sliver;
mod timings;
mod warped;

/// Linear tolerance handed to the mesh compiler: with no explicit chord
/// budget, its chord budget. Each tessellated mesh is declared with the
/// deviation the compiler certifies for it (`compile_mesh_with_deviation`,
/// axiolid/kernel#232): this budget where its construction proves it, the
/// bound it computed otherwise, and none at all (the body unmeasured)
/// where it has no bound.
const TOLERANCE: Tolerance = Tolerance::MILLIMETRE;

/// The mesh compiler `ifc-geometry` lowers for, whose deviation reports
/// are its own claim about its meshes.
type Compiler = ReferenceMeshCompiler<BoolmeshBoolean>;

/// Graph nodes the planarity check visits before calling a product curved.
const NODE_BUDGET: usize = 100_000;

/// Entity types that occupy no material. Names from both IFC2X3 and IFC4;
/// a name a release does not declare simply matches nothing.
const NO_BODY: &[&str] = &[
    "IfcSpatialElement",
    "IfcSpatialStructureElement",
    "IfcFeatureElementSubtraction",
    "IfcVirtualElement",
    "IfcAnnotation",
    "IfcGrid",
    "IfcPort",
    "IfcStructuralItem",
    "IfcStructuralActivity",
];

/// What the bridge did, for the host to report.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct GeometryReport {
    /// Objects meshed exactly: every face planar, so the mesh is the shape.
    pub exact: usize,
    /// Objects meshed as a tessellation within the deviation the compiler
    /// certifies.
    pub tessellated: usize,
    /// Objects that occupy no material (storeys, zones, openings).
    pub no_body: usize,
    /// Openings among them measured as the solids of their voids, which
    /// distance, containment and extents answer for when a rule names
    /// them (#383); never material to clash with or stand on.
    pub voids: usize,
    /// Meshed objects registered with their exact boundary as well.
    pub exact_boundaries: usize,
    /// Wholes with no body of their own measured as the union of their
    /// parts; each is counted as exact or tessellated as well.
    pub composed: usize,
    /// Physical objects that could not be meshed, with the reason.
    pub unmeasured: Vec<(ObjectId, String)>,
    /// Facts about the model data found while meshing, once per object:
    /// every physical product with no shape representation and no parts
    /// ([`NO_SHAPE_REPRESENTATION`]), every product unmeasured for a
    /// face whose boundary crosses or runs back along itself
    /// ([`SELF_INTERSECTING_FACE`]); every product whose openings remove its
    /// whole body ([`VOIDED_BODY`]); and every measured product whose body
    /// is open because its faces, as authored, leave edges bounding one
    /// face only ([`OPEN_SURFACE`]). Their measurements that need what is
    /// missing stay not evaluated.
    pub model_data: Vec<ModelData>,
    /// Openings taken as already applied to a measured host's `Body`:
    /// host, opening and the reason, in identity order.
    pub applied_openings: Vec<(ObjectId, ObjectId, String)>,
    /// Every opening voiding a whole measured through its parts that was
    /// decided by geometry: whole, opening and the parts it was subtracted
    /// from (none where they are already cut by it, or it misses them), in
    /// the order decided.
    pub whole_openings: Vec<(ObjectId, ObjectId, Vec<ObjectId>)>,
    /// Every meshed object's triangles in model coordinates, kept only
    /// when asked for ([`Options::keep_meshes`]), for a host to draw
    /// without meshing a second time.
    pub meshes: BTreeMap<ObjectId, KeptMesh>,
    /// Sources whose colour resolver refused them, with the reason, sorted
    /// by source (#472): every kept mesh of such a source has no colour
    /// because the colours could not be read, not because the model states
    /// none. Empty unless meshes are kept ([`Options::keep_meshes`]).
    pub colour_unreadable_sources: Vec<(SourceId, String)>,
    /// Kept meshes whose own product's colour the resolver refused (items
    /// stating different colours, an ambiguous material), with the reason,
    /// sorted by object (#472). A product that states no colour is not
    /// listed, nor is one of a source in [`Self::colour_unreadable_sources`].
    pub colour_refused: Vec<(ObjectId, String)>,
    /// The origin of the local frame the models are measured in, in
    /// model metres (east, north), when they are placed far out (#372).
    pub local_origin: Option<[f64; 2]>,
    /// Sources measured in the first source's frame only because the host
    /// declared that every source shares one frame as delivered
    /// ([`Options::declared_shared_frame`], #382): their files state no
    /// frame to compare, or state it ambiguously. Their alignment was
    /// declared, not read. In session order; never the first source.
    pub declared_frame_sources: Vec<SourceId>,
    /// Every city model placed beside the reference model through the map
    /// both name (#192), in source order. One that could not be placed is
    /// not listed; its objects are unmeasured with the reason.
    pub placed_sources: Vec<PlacedSource>,
    /// Every point cloud the bodies are compared with
    /// ([`Options::with_point_clouds`], #191), in the order given: how many
    /// points were kept, and why none is compared with where one could not
    /// be placed or held.
    pub point_clouds: Vec<PointCloudRecord>,
    /// Every object of a derived source superseded by its original
    /// ([`Options::with_derived_from`], #390), with how it was matched,
    /// sorted by the derived object.
    pub superseded: Vec<DerivedMatch>,
    /// How many objects of the derived sources stay evaluated, by cause.
    /// Empty without a derived source.
    pub derived_unmatched: BTreeMap<Unmatched, usize>,
    /// Physical objects left unmeshed because no rule can ask about them
    /// ([`Options::with_only`], #410): neither meshed, bodiless nor
    /// unmeasured, and counted in none of those.
    pub not_meshed: usize,
    /// The watch over the objects left out, armed once every service was
    /// registered ([`Self::reached_left_out`]).
    left_out: Option<axioval_axiolid::LeftOutWatch>,
}

impl GeometryReport {
    /// Whether a question asked of the registered services after
    /// [`attach`] returned reached an object left unmeshed
    /// ([`Options::with_only`]), or every object at once: the answers it
    /// got assumed that object absent, so a host must not keep them and
    /// should attach every object and ask again. Always false when every
    /// object was meshed.
    #[must_use]
    pub fn reached_left_out(&self) -> bool {
        self.left_out
            .as_ref()
            .is_some_and(axioval_axiolid::LeftOutWatch::reached)
    }
}

/// Every service handle type [`attach`] may register, with its name: what a
/// host that leaves geometry out of a run, or meshes only some objects,
/// watches the session for ([`EvidenceSession::watching`]), so it learns
/// whether a rule asked for one after all (#410).
#[must_use]
pub fn service_types() -> Vec<(std::any::TypeId, &'static str)> {
    use axioval_engine::{
        AlignmentServiceHandle, BoundaryCoverageServiceHandle, ContactServiceHandle,
        DerivedRelationshipServiceHandle, DrivingServiceHandle, EnvelopeMembershipServiceHandle,
        FacadeAreaServiceHandle, FreeSpaceServiceHandle, GuardServiceHandle,
        LeafGlazingServiceHandle, LinearQuantityServiceHandle, LocalOrigins,
        MemberAxisServiceHandle, MetricRoutingServiceHandle, PlanAreaServiceHandle,
        PlanSpanServiceHandle, PointCloudServiceHandle, ProximityServiceHandle, ServiceWatch,
        SightServiceHandle, SpaceServiceHandle, TerrainServiceHandle, TriangleCountServiceHandle,
        VerticalExtentServiceHandle, WalkabilityServiceHandle, WalkingSurfaceServiceHandle,
    };
    vec![
        ServiceWatch::of::<ContactServiceHandle>(),
        ServiceWatch::of::<FreeSpaceServiceHandle>(),
        ServiceWatch::of::<SpaceServiceHandle>(),
        ServiceWatch::of::<BoundaryCoverageServiceHandle>(),
        ServiceWatch::of::<GuardServiceHandle>(),
        ServiceWatch::of::<LinearQuantityServiceHandle>(),
        ServiceWatch::of::<PlanAreaServiceHandle>(),
        ServiceWatch::of::<PlanSpanServiceHandle>(),
        ServiceWatch::of::<PointCloudServiceHandle>(),
        ServiceWatch::of::<TriangleCountServiceHandle>(),
        ServiceWatch::of::<VerticalExtentServiceHandle>(),
        ServiceWatch::of::<WalkingSurfaceServiceHandle>(),
        ServiceWatch::of::<SightServiceHandle>(),
        ServiceWatch::of::<ProximityServiceHandle>(),
        ServiceWatch::of::<EnvelopeMembershipServiceHandle>(),
        ServiceWatch::of::<WalkabilityServiceHandle>(),
        ServiceWatch::of::<MetricRoutingServiceHandle>(),
        ServiceWatch::of::<FacadeAreaServiceHandle>(),
        ServiceWatch::of::<LeafGlazingServiceHandle>(),
        ServiceWatch::of::<DerivedRelationshipServiceHandle>(),
        ServiceWatch::of::<AlignmentServiceHandle>(),
        ServiceWatch::of::<TerrainServiceHandle>(),
        ServiceWatch::of::<MemberAxisServiceHandle>(),
        ServiceWatch::of::<DrivingServiceHandle>(),
        ServiceWatch::of::<LocalOrigins>(),
    ]
}

/// The integrity code of a physical product with no shape representation
/// and no parts: it has no geometry at all, so it is unmeasured, never
/// measured as empty.
pub const NO_SHAPE_REPRESENTATION: &str = "shape.no-representation";

/// The integrity code of a product whose body has a face the mesh compiler
/// refuses because the face's boundary, as written, crosses itself or runs
/// back along itself: that boundary bounds no region, so no surface fills
/// it (#298).
pub const SELF_INTERSECTING_FACE: &str = "shape.self-intersecting-face";

/// The integrity code of a product whose openings remove its whole body:
/// its `Body` meshes to a solid, and nothing is left once the openings
/// voiding it are subtracted, as when a frame is voided by the opening
/// meant for the wall around it.
pub const VOIDED_BODY: &str = "shape.voided-body";

/// Why a mesh is refused when compilation leaves no triangle.
const NO_TRIANGLES: &str = "mesh compilation produced no triangles";

/// The reason a product is unmeasured when its openings remove its whole
/// body, `count` of them subtracted.
fn voided_body_reason(count: usize) -> String {
    message!(
        "its openings remove its whole body: nothing is left once the {count} opening(s) voiding it are subtracted",
        count
    )
}

/// Whether `reason` is [`voided_body_reason`]'s.
fn voided_body(reason: &str) -> bool {
    reason
        .strip_prefix("its openings remove its whole body: nothing is left once the ")
        .and_then(|rest| rest.strip_suffix(" opening(s) voiding it are subtracted"))
        .is_some_and(|count| count.parse::<usize>().is_ok())
}
/// The integrity code of a measured product whose mesh is no closed solid
/// because its `Body` items' faces, as authored, leave edges that bound one
/// face only (an `IfcOpenShell`, a face set stated not closed, or a shell
/// whose faces do not meet): its body is an open surface, which bounds no
/// inside. Measurements that need one (a clash between two such bodies, the
/// room a body takes up above a floor) stay not evaluated (#311).
pub const OPEN_SURFACE: &str = "shape.open-surface";

/// The integrity code of a product whose geometry `ifc-geometry` refuses
/// as geometrically invalid (`GeometryError::Degenerate`, "… is
/// geometrically invalid: …"): the file parses, but what it states cannot
/// exist, such as a composite curve whose segments leave a gap or a
/// boundary point off its plane. It has no body to measure (#357).
pub const INVALID_GEOMETRY: &str = "shape.invalid-geometry";

/// The entity and why, when `reason` is `ifc-geometry` refusing the
/// product's own geometry as geometrically invalid
/// (`GeometryError::Degenerate`, displayed `#<id> (<TYPE>) is
/// geometrically invalid: <detail>`). An opening that cannot be subtracted
/// is not read here: the host's own geometry is valid.
fn invalid_geometry(reason: &str) -> Option<(&str, &str)> {
    let (entity, detail) = reason.split_once(" is geometrically invalid: ")?;
    let (id, kind) = entity.strip_prefix('#')?.split_once(" (")?;
    let kind = kind.strip_suffix(')')?;
    (id.parse::<u64>().is_ok()
        && !kind.is_empty()
        && kind
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && !detail.is_empty())
    .then_some((entity, detail))
}

/// The integrity code of an unmeasured `reason` that is a fact about the
/// model data, `None` for any other.
fn model_data_code(reason: &str) -> Option<&'static str> {
    if reason == Bodiless::Shapeless.reason() {
        Some(NO_SHAPE_REPRESENTATION)
    } else if voided_body(reason) {
        Some(VOIDED_BODY)
    } else if self_intersecting_face(reason).is_some() {
        Some(SELF_INTERSECTING_FACE)
    } else if invalid_geometry(reason).is_some() {
        Some(INVALID_GEOMETRY)
    } else {
        None
    }
}

/// The locator detail of a model-data integrity `code`, as in
/// `ifc:<fingerprint>:<detail>:<local id>`.
fn model_data_detail(code: &str) -> &str {
    if code == NO_SHAPE_REPRESENTATION {
        "no-shape"
    } else {
        code.strip_prefix("shape.").unwrap_or(code)
    }
}

/// A meshed object's triangles as [`attach`] kept them
/// ([`Options::keep_meshes`]): positions in metres in the model's own
/// coordinates (placed, and moved back from any local frame the bridge
/// measured in), and triangles indexing them.
///
/// Every position is finite and every index names a position.
///
/// It carries the product's surface colour when the model gives it one
/// ([`Self::colour`], #380).
#[derive(Clone, Debug, PartialEq)]
pub struct KeptMesh {
    positions: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    colour: Option<KeptColour>,
}

impl KeptMesh {
    /// The vertices, in model metres.
    pub fn positions(&self) -> &[[f64; 3]] {
        &self.positions
    }

    /// The triangles, each three indices into [`Self::positions`].
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    /// The product's surface colour, exactly what the model states for it:
    /// `None` (never a guess, never a default) when:
    ///
    /// - nothing colours the product, or its items state different colours;
    /// - the product is a composed whole (no Body of its own), even if its
    ///   material has a styled representation;
    /// - its material is ambiguous (a layer or profile set naming several
    ///   materials, a constituent set without a shape aspect for the item),
    ///   which covers most layered walls and slabs without item styles;
    /// - the resolver fails for the product's source (for example one
    ///   malformed styled item, layer assignment or shape aspect), which
    ///   leaves every mesh of that source without a colour.
    ///
    /// A refusal (not an unstyled product) is recorded in
    /// [`GeometryReport::colour_unreadable_sources`] or
    /// [`GeometryReport::colour_refused`] (#472).
    ///
    /// See [`KeptColour`].
    pub fn colour(&self) -> Option<KeptColour> {
        self.colour
    }

    /// The vertices and triangles, taken apart.
    pub fn into_parts(self) -> (Vec<[f64; 3]>, Vec<[u32; 3]>) {
        (self.positions, self.triangles)
    }
}

/// The surface colour of a [`KeptMesh`]'s product, as the model's styles
/// state it.
///
/// One colour per product: what `openbim-ifc`'s `ColourResolver::product_colour`
/// returns for it. The resolver's cascade is the item's own `IfcStyledItem`,
/// then its styled presentation layer, then the styled representation of the
/// product's material; the item's style wins over the layer's, and both win
/// over the material's. A product whose Body items carry different colours
/// (one painted, one not, or two colours) has no one colour: the resolver
/// refuses it, so the mesh's colour is `None` rather than the first item's.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct KeptColour {
    /// Red, green and blue, each in `[0, 1]`.
    pub rgb: [f64; 3],
    /// Transparency in `[0, 1]`, 0 opaque. `None` when the model states
    /// none, which the standard reads as opaque.
    pub transparency: Option<f64>,
}

/// A fact about the model data the bridge found, for the host to report as
/// an integrity warning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelData {
    /// The integrity code, such as [`NO_SHAPE_REPRESENTATION`].
    pub code: &'static str,
    /// What is wrong, naming the object.
    pub message: String,
    /// `ifc:<fingerprint>:<detail>`, as the IFC adapter locates its own.
    pub locator: String,
}

/// Why a product with no `Body` of its own is unmeasured when it has no
/// parts either.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Bodiless {
    /// No representation at all (`Representation` is `$`, or lists none):
    /// model data.
    Shapeless,
    /// Representations none of which is measured as a body, by identifier
    /// (`unidentified` for one stating none), or none when they cannot be
    /// read.
    Shapes(Vec<String>),
}

impl Bodiless {
    /// Reads `product`'s representations.
    fn of(model: &Model, product: EntityId) -> Self {
        let Some(entity) = model.get(product) else {
            return Self::Shapes(Vec::new());
        };
        // `$` or absent is no representation; a value that is no reference
        // (text, a number, `*`) is a representation read wrongly, which
        // refuses as having some, never as having none.
        let Some(value) = ifc_geometry::Slots::new(product, entity).opt(PRODUCT_REPRESENTATION)
        else {
            return Self::Shapeless;
        };
        let Some(shape) = value.as_ref_id() else {
            return Self::Shapes(Vec::new());
        };
        let Some(representations) = model.get(shape).and_then(|entity| {
            ifc_geometry::ProductShape::new(shape, entity)
                .representations()
                .ok()
        }) else {
            return Self::Shapes(Vec::new());
        };
        if representations.is_empty() {
            return Self::Shapeless;
        }
        let mut identifiers: Vec<String> = representations
            .into_iter()
            .map(|id| {
                model
                    .get(id)
                    .and_then(|entity| ifc_geometry::Representation::new(id, entity).identifier())
                    .filter(|identifier| !identifier.trim().is_empty())
                    .unwrap_or_else(|| "unidentified".to_owned())
            })
            .collect();
        identifiers.sort();
        identifiers.dedup();
        Self::Shapes(identifiers)
    }

    /// The unmeasured reason.
    fn reason(&self) -> String {
        match self {
            Self::Shapeless => "no shape representation".to_owned(),
            Self::Shapes(identifiers) if identifiers.is_empty() => {
                "no body representation".to_owned()
            }
            Self::Shapes(identifiers) => {
                message!(
                    "no body representation; it has {identifiers}",
                    identifiers = identifiers.listed(", ")
                )
            }
        }
    }
}

/// How [`attach`] meshes the model.
#[derive(Clone, Debug)]
#[non_exhaustive]
// Independent switches a host sets one at a time, not states of one choice.
#[allow(clippy::struct_excessive_bools)]
pub struct Options {
    /// Keep every meshed object's triangles in [`GeometryReport::meshes`],
    /// for display (BCF snapshots, a viewer).
    pub keep_meshes: bool,
    /// Build and register exact boundaries where the construction is exact.
    pub exact_boundaries: bool,
    /// Print each phase's time on stderr, one line per phase as
    /// `timing: <seconds> s geometry: <phase>`.
    pub timings: bool,
    /// The frame the models are measured in (#372).
    pub frame: Frame,
    /// The host declares that every source shares the first source's frame
    /// as delivered (#382). A source whose file states no frame the bridge
    /// can compare (no `Model` context, so no world frame; a map conversion
    /// on one side only) or states it ambiguously is then measured in the
    /// first source's frame and named in
    /// [`GeometryReport::declared_frame_sources`]. A source whose stated
    /// frame is known to differ beyond the tolerance, or whose statement
    /// cannot be read or compared, stays unmeasured: the declaration covers
    /// missing statements, never contradicting ones. Off by default.
    pub declared_shared_frame: bool,
    /// Sources derived from another source, as (derived, original) pairs
    /// ([`Self::with_derived_from`], #390). Empty by default.
    pub derived_from: Vec<(SourceId, SourceId)>,
    /// How derived objects are matched to the originals.
    pub derived_matching: Matching,
    /// The tolerance, in metres, within which a derived object's body must
    /// be its original's to be superseded by it
    /// ([`DEFAULT_TOLERANCE_METRES`] unless stated).
    pub derived_tolerance_metres: f64,
    /// The only objects whose bodies are asked about ([`Self::with_only`],
    /// #410); every object when `None`, the default.
    pub only: Option<BTreeSet<ObjectId>>,
    /// The level of detail the objects of city models are measured at, the
    /// highest each states unless chosen ([`Self::with_city_lod`]).
    pub city_lod: LodChoice,
    /// The point clouds bodies are compared with
    /// ([`Self::with_point_clouds`]), none by default.
    pub point_clouds: Option<PointClouds>,
    /// Whether the geometry services keep what they built for later
    /// requests: the free-space service's placement scenes and obstacle
    /// footprints. On by default. Off only to show that no answer depends
    /// on what was kept (the determinism gate, #441); every answer is
    /// then built afresh, and the same.
    pub reuse: bool,
    /// How many threads prepare the objects' bodies, one unless stated
    /// ([`Self::with_parallelism`]).
    pub parallelism: Parallelism,
    /// Where bodies are kept for the next [`attach`]
    /// ([`Self::with_kept_bodies`]), nowhere by default.
    pub kept_bodies: Option<KeptBodies>,
    /// The store the run keeps its measurements in
    /// ([`Self::with_kept_measurements`]).
    pub kept_measurements: Option<KeptMeasurements>,
}

impl Default for Options {
    fn default() -> Self {
        Self::meshes(false)
    }
}

/// The frame [`attach`] measures models in (#372).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frame {
    /// About a local origin where the models are placed far from theirs
    /// (`local_frame`, #372), else their model coordinates.
    #[default]
    Local,
    /// Always their model coordinates: for sessions whose geometry is
    /// compared with another session's, which may choose another origin.
    Model,
}

impl Options {
    /// Meshes only, keeping them when `keep` is set.
    pub fn meshes(keep: bool) -> Self {
        Self {
            keep_meshes: keep,
            exact_boundaries: false,
            timings: false,
            frame: Frame::Local,
            declared_shared_frame: false,
            derived_from: Vec::new(),
            derived_matching: Matching::ById,
            derived_tolerance_metres: DEFAULT_TOLERANCE_METRES,
            only: None,
            city_lod: LodChoice::Highest,
            point_clouds: None,
            reuse: true,
            parallelism: Parallelism::SERIAL,
            kept_bodies: None,
            kept_measurements: None,
        }
    }

    /// The same, preparing bodies on up to `parallelism` threads (#679).
    /// What is registered and reported is the same on any number of them.
    /// Each thread holds the body it is at work on, so more of them take
    /// more memory while they prepare.
    #[must_use]
    pub fn with_parallelism(self, parallelism: Parallelism) -> Self {
        Self {
            parallelism,
            ..self
        }
    }

    /// The same, reusing the bodies `kept` holds of sources whose bytes are
    /// unchanged and leaving it this [`attach`]'s bodies (#679), for a host
    /// checking several models again of which one changed. What is
    /// registered and reported is the same as without. Without
    /// [`Self::reuse`] the store is neither read nor written.
    #[must_use]
    pub fn with_kept_bodies(self, kept: KeptBodies) -> Self {
        Self {
            kept_bodies: Some(kept),
            ..self
        }
    }

    /// The same, for a run that keeps its measurements in `kept`.
    ///
    /// Each source is known as the one it was in the revisions `kept` holds
    /// measurements of ([`KeptMeasurements::recognise`], #710), so that a model
    /// whose file bears another name now is measured as a revision of it. And
    /// where `kept` has a file, bodies are read from it and written to it, as
    /// [`KeptBodies`] keeps them in memory (#709): one is reused where the
    /// records it is meshed from are the same, by the same program. What is
    /// reported is the same as without.
    #[must_use]
    pub fn with_kept_measurements(self, kept: KeptMeasurements) -> Self {
        Self {
            kept_measurements: Some(kept),
            ..self
        }
    }

    /// The same, the services keeping nothing for later requests unless
    /// `reuse` is set ([`Self::reuse`]).
    #[must_use]
    pub fn with_reuse(self, reuse: bool) -> Self {
        Self { reuse, ..self }
    }

    /// The same, meshing only what measuring `objects` as among all the
    /// others needs (#410): each of them, every product sharing a
    /// decomposition with one (a whole measured through its parts, its
    /// parts, the wholes it is a part of, and their openings), every
    /// opening voiding one and every element an opening among them voids.
    /// Every other physical object is left out
    /// ([`GeometryReport::not_meshed`]): neither meshed, bodiless nor
    /// unmeasured. Every service is registered as ever, over what is
    /// meshed; a host whose rules ask nothing of geometry attaches none
    /// ([`unattached`]). Each object it meshes is measured exactly as
    /// it would be among all the others; a question reaching a left-out
    /// object ([`GeometryReport::reached_left_out`]) means the answers
    /// cannot be kept. Ignored with a derived source
    /// ([`Self::with_derived_from`]), which compares every object.
    #[must_use]
    pub fn with_only(self, objects: BTreeSet<ObjectId>) -> Self {
        Self {
            only: Some(objects),
            ..self
        }
    }

    /// The same, measuring the objects of city models at the level of
    /// detail `lod`. An object stating none of it is unmeasured, never
    /// measured at another.
    #[must_use]
    pub fn with_city_lod(self, lod: LodChoice) -> Self {
        Self {
            city_lod: lod,
            ..self
        }
    }

    /// The same, comparing bodies with the point clouds `clouds`: each is
    /// placed beside the reference model, and the points near a body are
    /// kept and served
    /// ([`PointCloudServiceHandle`](axioval_engine::PointCloudServiceHandle)).
    /// A cloud that cannot be placed, or whose points do not fit the memory
    /// budget, leaves every comparison refused with the reason
    /// ([`GeometryReport::point_clouds`]); a file that cannot be read is an
    /// error of [`attach`].
    #[must_use]
    pub fn with_point_clouds(self, clouds: PointClouds) -> Self {
        Self {
            point_clouds: Some(clouds),
            ..self
        }
    }

    /// The same, declaring that `derived` was derived from `original`
    /// (#390): a model exported from another keeping copies of its
    /// objects, or another export of one authoring model with different
    /// exchange settings. Each object of `derived` matched to one of
    /// `original` ([`Self::with_derived_matching`]) whose body is the
    /// original's within [`Self::derived_tolerance_metres`] in the shared
    /// world frame is declared superseded by it, so every rule evaluates
    /// the original once. An object whose identity with an original cannot
    /// be established stays evaluated: the safe side is double reporting,
    /// never hiding. Repeat for several derived sources; a source derived
    /// from two, from itself, or one that is itself the original of
    /// another derived source is refused by [`attach`].
    #[must_use]
    pub fn with_derived_from(mut self, derived: SourceId, original: SourceId) -> Self {
        self.derived_from.push((derived, original));
        self
    }

    /// The same, matching derived objects as `matching` says.
    #[must_use]
    pub fn with_derived_matching(self, matching: Matching) -> Self {
        Self {
            derived_matching: matching,
            ..self
        }
    }

    /// The same, matching derived bodies within `metres`. A tolerance
    /// that is negative or not finite is refused by [`attach`].
    #[must_use]
    pub fn with_derived_tolerance(self, metres: f64) -> Self {
        Self {
            derived_tolerance_metres: metres,
            ..self
        }
    }

    /// The same, declaring that every source shares the first source's
    /// frame as delivered when `declared` is set
    /// ([`Self::declared_shared_frame`]).
    #[must_use]
    pub fn with_declared_shared_frame(self, declared: bool) -> Self {
        Self {
            declared_shared_frame: declared,
            ..self
        }
    }

    /// The same, printing each phase's time on stderr when `on` is set.
    #[must_use]
    pub fn with_timings(self, on: bool) -> Self {
        Self {
            timings: on,
            ..self
        }
    }

    /// The same, measured in model coordinates when `model` is set.
    #[must_use]
    pub fn with_model_frame(self, model: bool) -> Self {
        Self {
            frame: if model { Frame::Model } else { Frame::Local },
            ..self
        }
    }

    /// The same, with exact boundaries when `exact` is set.
    #[must_use]
    pub fn with_exact_boundaries(self, exact: bool) -> Self {
        Self {
            exact_boundaries: exact,
            ..self
        }
    }
}

/// Each source's model bytes, keyed by the source the session imported them as.
pub type ModelBytes = BTreeMap<SourceId, Vec<u8>>;

/// One parsed model and its unit scale, per source.
struct Parsed {
    model: Model,
    /// The model's unit scale, or why its units cannot be resolved (no
    /// declared length unit, an unreadable or an ambiguous one). Nothing is
    /// measured from such a source, never read in a default scale.
    units: Result<ifc_geometry::units::UnitScale, String>,
    /// How the host's openings are subtracted: `Reference`-only openings
    /// taken as applied in an IFC4 or IFC4X3 file ([`net_options`]).
    net: NetOptions,
    /// Linear placements whose derivation would ignore a stated frame.
    linear: Linear,
}

impl Parsed {
    /// The unit scale, or the reason the source is unmeasured.
    fn units(&self) -> Result<&ifc_geometry::units::UnitScale, String> {
        self.units.as_ref().map_err(Clone::clone)
    }
}

/// The curve evaluator every `IfcLinearPlacement` is derived with: the
/// Axiolid reference evaluator, global `+Z` up.
static EVALUATOR: ReferenceCurveEvaluator = ReferenceCurveEvaluator::new();

/// What a cached `CartesianPosition` is: checked against the position the
/// linear expression derives, and a mismatch beyond the model's tolerance
/// refused (`GeometryError::CachedPlacementMismatch`), never placed.
const CACHED_POSITIONS: CachedPositionPolicy = CachedPositionPolicy::Verify;

/// A lowering session deriving linear placements through [`EVALUATOR`].
fn session<'a>(model: &'a Model, units: &'a ifc_geometry::units::UnitScale) -> LoweringSession<'a> {
    LoweringSession::new(model, units)
        .with_curve_evaluator(&EVALUATOR)
        .with_cached_position_policy(CACHED_POSITIONS)
}

/// `product`'s world transform in metres, a linear placement derived
/// through [`EVALUATOR`].
fn world_transform(
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    product: EntityId,
) -> Result<Transform, GeometryError> {
    ifc_geometry::product_world_transform_with_evaluator(
        model,
        units,
        product,
        &EVALUATOR,
        CACHED_POSITIONS,
    )
}

/// `IfcObjectPlacement.PlacementRelTo`, `IfcLinearPlacement.RelativePlacement`,
/// `IfcAxis2PlacementLinear.Location` and
/// `IfcPointByDistanceExpression.BasisCurve`.
const PLACEMENT_REL_TO: usize = 0;
const RELATIVE_PLACEMENT: usize = 1;
const LINEAR_LOCATION: usize = 0;
const BASIS_CURVE: usize = 4;

/// `IfcProduct.ObjectPlacement`.
const OBJECT_PLACEMENT: usize = 5;

/// IFC4X3 positioning elements whose representations hold alignment curves.
const ALIGNMENTS: &[&str] = &[
    "IFCALIGNMENT",
    "IFCALIGNMENTHORIZONTAL",
    "IFCALIGNMENTVERTICAL",
    "IFCALIGNMENTCANT",
    "IFCALIGNMENTSEGMENT",
    "IFCLINEARPOSITIONINGELEMENT",
];

/// How far, in metres and in each axis component, a frame may lie from the
/// identity and still be the identity: floating-point rounding.
const IDENTITY: f64 = 1e-9;

/// The `IfcLinearPlacement`s of one model whose derivation would ignore a
/// frame the file states, each with the reason.
///
/// `ifc-geometry` 0.10 evaluates the basis curve in world coordinates and
/// ignores the placement's `PlacementRelTo` (openbimrs/ifc#357). Both are
/// harmless at the identity, so only these refuse: a `PlacementRelTo` whose
/// world frame is not the identity or cannot be resolved; a basis curve
/// held by a representation of a product placed off the identity (the
/// representation context's world coordinate system above the product's
/// placement); and a basis curve held by no representation (an alignment's
/// curve nested under another one) while some alignment of the model is
/// placed off the identity, since its frame is then not known. A product
/// on such a placement, or voided by an opening on one, is unmeasured with
/// the reason, never placed where the derivation alone puts it.
#[derive(Debug, Default)]
struct Linear {
    refused: BTreeMap<EntityId, String>,
}

impl Linear {
    /// Every linear placement of `model` refused, with the reason.
    fn scan(model: &Model, units: &ifc_geometry::units::UnitScale) -> Self {
        let placements = model.ids_of_type("IFCLINEARPLACEMENT");
        if placements.is_empty() {
            return Self::default();
        }
        let curves: BTreeMap<EntityId, EntityId> = placements
            .iter()
            .filter_map(|&placement| Some((placement, basis_curve(model, placement)?)))
            .collect();
        let owners = curve_owners(model, &curves.values().copied().collect());
        let refused = placements
            .iter()
            .filter_map(|&placement| {
                let reason = relative_to(model, units, placement).err().or_else(|| {
                    let curve = curves.get(&placement)?;
                    curve_frame(model, units, *curve, owners.get(curve)).err()
                })?;
                Some((
                    placement,
                    message!("{placement} (IFCLINEARPLACEMENT): {reason}, which deriving the placement does not compose (openbimrs/ifc#357), so the product is not placed", placement, reason),
                ))
            })
            .collect();
        Self { refused }
    }

    /// Why `product`'s own placement is refused, `None` when it is not.
    fn own_refusal(&self, model: &Model, product: EntityId) -> Option<String> {
        let placement =
            ifc_geometry::Slots::new(product, model.get(product)?).opt_ref(OBJECT_PLACEMENT)?;
        self.refused.get(&placement).cloned()
    }

    /// Why `product` cannot be placed: its own placement, or that of an
    /// opening voiding it, is refused. `None` otherwise.
    fn refusal(&self, model: &Model, product: EntityId) -> Option<String> {
        if self.refused.is_empty() {
            return None;
        }
        std::iter::once(product)
            .chain(ifc_geometry::openings_of(model, product))
            .find_map(|object| {
                let placement = ifc_geometry::Slots::new(object, model.get(object)?)
                    .opt_ref(OBJECT_PLACEMENT)?;
                let reason = self.refused.get(&placement)?;
                Some(if object == product {
                    reason.clone()
                } else {
                    message!(
                        "its opening {object} is not placed: {reason}",
                        object,
                        reason
                    )
                })
            })
    }
}

/// The basis curve of a linear placement's `IfcPointByDistanceExpression`,
/// if it states one; anything else is the lowering's to refuse.
fn basis_curve(model: &Model, placement: EntityId) -> Option<EntityId> {
    let relative =
        ifc_geometry::Slots::new(placement, model.get(placement)?).opt_ref(RELATIVE_PLACEMENT)?;
    let location =
        ifc_geometry::Slots::new(relative, model.get(relative)?).opt_ref(LINEAR_LOCATION)?;
    let point = model.get(location)?;
    point
        .is_type("IFCPOINTBYDISTANCEEXPRESSION")
        .then(|| ifc_geometry::Slots::new(location, point).opt_ref(BASIS_CURVE))
        .flatten()
}

/// Whether a linear placement's `PlacementRelTo`, if any, is the identity.
fn relative_to(
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    placement: EntityId,
) -> Result<(), String> {
    let entity = model
        .get(placement)
        .ok_or_else(|| message!("{placement} does not exist", placement))?;
    let Some(relative) = ifc_geometry::Slots::new(placement, entity).opt_ref(PLACEMENT_REL_TO)
    else {
        return Ok(());
    };
    let frame = PlacementResolver::new()
        .world_transform(model, relative)
        .map_err(|error| {
            message!(
                "its PlacementRelTo {relative} cannot be resolved ({error})",
                relative,
                error = error.worded()
            )
        })?
        .to_metres(units);
    if frame.is_identity(IDENTITY) {
        Ok(())
    } else {
        Err(message!(
            "its PlacementRelTo {relative} places it off the identity",
            relative
        ))
    }
}

/// For each of `curves`, the products and representations holding it as
/// an item.
fn curve_owners(
    model: &Model,
    curves: &BTreeSet<EntityId>,
) -> BTreeMap<EntityId, Vec<(EntityId, EntityId)>> {
    let mut holding: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
    for type_name in ["IFCSHAPEREPRESENTATION", "IFCTOPOLOGYREPRESENTATION"] {
        for (id, entity) in model.of_type(type_name) {
            let items = ifc_geometry::Representation::new(id, entity)
                .items()
                .unwrap_or_default();
            let held: Vec<EntityId> = items
                .into_iter()
                .filter(|item| curves.contains(item))
                .collect();
            if !held.is_empty() {
                holding.insert(id, held);
            }
        }
    }
    let mut owners: BTreeMap<EntityId, Vec<(EntityId, EntityId)>> = BTreeMap::new();
    if holding.is_empty() {
        return owners;
    }
    for product in ifc_geometry::geometric_products(model) {
        let Some(shape) = model.get(product).and_then(|entity| {
            ifc_geometry::Slots::new(product, entity).opt_ref(PRODUCT_REPRESENTATION)
        }) else {
            continue;
        };
        let Some(representations) = model.get(shape).and_then(|entity| {
            ifc_geometry::ProductShape::new(shape, entity)
                .representations()
                .ok()
        }) else {
            continue;
        };
        for representation in representations {
            for curve in holding.get(&representation).into_iter().flatten() {
                owners
                    .entry(*curve)
                    .or_default()
                    .push((product, representation));
            }
        }
    }
    owners
}

/// Whether `curve` lies in world coordinates: every product holding it is
/// placed at the identity, or, held by none, every alignment of the model.
fn curve_frame(
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    curve: EntityId,
    owners: Option<&Vec<(EntityId, EntityId)>>,
) -> Result<(), String> {
    if let Some(owners) = owners.filter(|owners| !owners.is_empty()) {
        for &(product, representation) in owners {
            let placement = ifc_geometry::product_world_transform(model, units, product)
                .map_err(|error| {
                    message!("the placement of {product}, which holds its basis curve {curve}, cannot be resolved ({error})", product, curve, error = error.worded())
                })?;
            let frame = context_frame(model, units, representation).ok_or_else(|| {
                message!("the context of {representation}, which holds its basis curve {curve}, cannot be read", representation, curve)
            })?;
            if !frame.compose(&placement).is_identity(IDENTITY) {
                return Err(message!(
                    "its basis curve {curve} is held by {product}, which is placed off the identity",
                    curve,
                    product
                ));
            }
        }
        return Ok(());
    }
    for type_name in ALIGNMENTS {
        for (alignment, entity) in model.of_type(type_name) {
            if ifc_geometry::Slots::new(alignment, entity)
                .opt_ref(OBJECT_PLACEMENT)
                .is_none()
            {
                continue;
            }
            let placed = ifc_geometry::product_world_transform(model, units, alignment)
                .is_ok_and(|placement| placement.is_identity(IDENTITY));
            if !placed {
                return Err(message!(
                    "its basis curve {curve} is held by no representation, and the alignment {alignment} is placed off the identity, so the curve's frame is not known",
                    curve,
                    alignment
                ));
            }
        }
    }
    Ok(())
}

/// The net lowering options for a file of `schema`: an
/// `IfcOpeningElement` whose every representation is `Reference` is taken
/// as already applied to its host's `Body` where the release states that
/// such a representation is not subtracted (IFC4 ADD2 TC1 and IFC4X3,
/// `IfcOpeningElement`; openbimrs/ifc#351). IFC2X3 states no such reading,
/// and an unknown release none either, so there it is refused as before.
fn net_options(schema: Option<&str>) -> NetOptions {
    let states_reference_openings = matches!(schema, Some("IFC4" | "IFC4X3"));
    NetOptions::default().with_reference_only_openings(if states_reference_openings {
        ReferenceOnlyOpenings::TakeAsApplied
    } else {
        ReferenceOnlyOpenings::Refuse
    })
}

/// Why `reason` lets an opening be taken as applied, as the result states
/// it; `None` for a reason this bridge does not know, which is refused.
fn applied_reason(reason: AppliedReason) -> Option<&'static str> {
    match reason {
        AppliedReason::ReferenceRepresentationOnly => Some(
            "every representation of the opening is 'Reference', which IFC4 states is \
             provided in addition to the hole in the host's Body, not subtracted",
        ),
        _ => None,
    }
}

/// How the sources' frames relate to the first source's.
#[derive(Default)]
struct Alignment {
    /// The sources whose geometry is not in the first source's frame, with
    /// the reason.
    unaligned: BTreeMap<SourceId, String>,
    /// The sources measured in it only on the host's declaration, in
    /// session order.
    declared: Vec<SourceId>,
}

/// Whether two sources' coordinate systems leave their frames unknown only
/// for statements one of them does not make, so a declaration that they
/// share one frame contradicts nothing: no world frame or map conversion
/// differs, and the only unknown is a world frame stated by one or neither
/// (a map conversion on one side only is in `georeferenced`).
fn only_unstated(consistency: &axioval_rules::CoordinateConsistency) -> bool {
    let places = |aspect: &CoordinateAspect| {
        matches!(
            aspect,
            CoordinateAspect::WorldFrame | CoordinateAspect::MapConversion
        )
    };
    !consistency
        .differences
        .iter()
        .any(|(aspect, _)| places(aspect))
        && consistency
            .unknown
            .iter()
            .filter(|(aspect, _)| places(aspect))
            .all(|(aspect, _)| *aspect == CoordinateAspect::WorldFrame)
}

/// The sources whose geometry is not in the first source's frame, with
/// the reason, and, with `declared` (#382), those measured in it on that
/// declaration alone. Empty for a single source.
fn alignment(session: &EvidenceSession, snapshots: &[SourceSnapshot], declared: bool) -> Alignment {
    let Some((first, others)) = snapshots.split_first() else {
        return Alignment::default();
    };
    let reference = first.source();
    let others = others.iter().map(SourceSnapshot::source);
    let Some(service) = session.service::<CoordinateSystemServiceHandle>() else {
        return Alignment {
            unaligned: others
                .map(|source| {
                    (
                        source.clone(),
                        "no coordinate-system service states whether its geometry shares the frame of the other models".to_owned(),
                    )
                })
                .collect(),
            declared: Vec::new(),
        };
    };
    let base = service.coordinate_system(reference);
    let mut alignment = Alignment::default();
    for source in others {
        // `Some(reason)` when the frames are not known to be one; the flag
        // says whether only missing or ambiguous statements leave it open.
        let open: Option<(String, bool)> = match (&base, service.coordinate_system(source)) {
            (Err(error), other) => Some((
                message!(
                    "the coordinate system of `{reference}` cannot be read, so its frame and this model's are not known to be one: {error}",
                    reference,
                    error
                ),
                matches!(error, CoordinateSystemError::Ambiguous(_))
                    && matches!(other, Ok(_) | Err(CoordinateSystemError::Ambiguous(_))),
            )),
            (Ok(_), Err(error)) => Some((
                message!(
                    "`{source}` is not known to be in the coordinate system of `{reference}`, for its own cannot be read ({unread})",
                    source,
                    reference,
                    unread = error
                ),
                matches!(error, CoordinateSystemError::Ambiguous(_)),
            )),
            (Ok(base), Ok(system)) => {
                let consistency =
                    compare_coordinate_systems(base, &system, CoordinateTolerance::default());
                consistency.shares_frame().err().map(|difference| {
                    let apart = consistency
                        .differences
                        .iter()
                        .any(|(aspect, _)| aspect.places_geometry());
                    let reason = if apart {
                        message!(
                            "`{source}` is not in the coordinate system of `{reference}` ({difference})",
                            source,
                            reference,
                            difference
                        )
                    } else {
                        message!(
                            "`{source}` is not known to be in the coordinate system of `{reference}` ({unstated})",
                            source,
                            reference,
                            unstated = difference
                        )
                    };
                    (reason, only_unstated(&consistency))
                })
            }
        };
        match open {
            None => {}
            Some((_, true)) if declared => alignment.declared.push(source.clone()),
            Some((reason, _)) => {
                alignment.unaligned.insert(source.clone(), reason);
            }
        }
    }
    alignment
}

/// Parses the model of every snapshot's source.
fn parse(
    snapshots: &[SourceSnapshot],
    models: &ModelBytes,
) -> Result<BTreeMap<SourceId, Parsed>, Box<dyn Error + Send + Sync>> {
    let mut parsed = BTreeMap::new();
    for snapshot in snapshots {
        let source = snapshot.source();
        // A source with no bytes (one from another adapter, say) has no
        // geometry input: it parses to an empty model with unresolvable
        // units, so every service refuses it with this reason (#431).
        let Some(bytes) = models.get(source) else {
            parsed.insert(
                source.clone(),
                Parsed {
                    model: Model::default(),
                    units: Err(message!("source `{source}` has no geometry input", source)),
                    net: NetOptions::default(),
                    linear: Linear::default(),
                },
            );
            continue;
        };
        // A city model has no IFC model: `city` meshes its objects, and
        // every reader of IFC facts finds none.
        if city::is_city(bytes) {
            parsed.insert(
                source.clone(),
                Parsed {
                    model: Model::default(),
                    units: Err(message!("source `{source}` is a city model", source)),
                    net: NetOptions::default(),
                    linear: Linear::default(),
                },
            );
            continue;
        }
        // An ifcXML source is read by the adapter's reader, with its
        // refusals, into the model its STEP form parses to.
        let model = if axioval_ifc::is_ifc_xml(bytes) {
            axioval_ifc::read_ifc_xml(bytes).map_err(|error| error.to_string())
        } else {
            axioval_ifc::read_ifc_step(bytes).map_err(|error| error.to_string())
        }
        .map_err(|error| message!("{document}: {error}", document = source.document, error))?;
        let units = ifc_geometry::units::resolve(&model).map_err(|error| {
            message!(
                "its model's units cannot be resolved: {error}",
                error = error.worded()
            )
        });
        let net = net_options(snapshot.schema());
        // Nothing is placed in a source whose units do not resolve, so
        // there is no linear placement to scan.
        let linear = units
            .as_ref()
            .map_or_else(|_| Linear::default(), |units| Linear::scan(&model, units));
        parsed.insert(
            source.clone(),
            Parsed {
                model,
                units,
                net,
                linear,
            },
        );
    }
    Ok(parsed)
}

/// Meshes every source's model and registers geometry services for
/// `session`, bound to all its snapshots.
///
/// `models` holds each source's bytes, keyed by the source the session
/// imported them as. `options` says whether meshes are kept and exact
/// boundaries registered. Policy choices IFC does not state, such as which
/// surfaces are walkable or which spaces bound the envelope, are the rules'
/// own selections, carried in each request; the bridge declares none of them.
///
/// A source with no entry in `models` has no geometry input (#431): the
/// services stay bound to it, every one of its objects is unmeasured with a
/// reason naming it, and its storeys, space boundaries, openings and
/// glazing are refusals, as for a source whose units do not resolve. The
/// first source with bytes is the reference frame of the others.
///
/// # Errors
///
/// Returns an error when no source has bytes, the bytes of one do not parse
/// (the session already parsed them, so this means they changed) or a
/// service cannot be registered.
// One pass over the objects, each ending in exactly one state; splitting
// it would scatter that invariant.
#[allow(clippy::too_many_lines)]
pub fn attach(
    session: EvidenceSession,
    models: &ModelBytes,
    options: Options,
) -> Result<(EvidenceSession, GeometryReport), Box<dyn Error + Send + Sync>> {
    let snapshots: Vec<SourceSnapshot> = session.snapshots().cloned().collect();
    if snapshots.is_empty() {
        return Err("geometry needs a session over at least one source".into());
    }
    let cities = city::read(models)?;
    let clouds = options.point_clouds.map(cloud::open).transpose()?;
    // The reference frame is the first source that has bytes: one without
    // cannot be in any frame. A city model is placed beside an IFC model,
    // never the other way round, so it is the reference only among its like.
    let with_model = |city: bool| {
        snapshots.iter().find(|snapshot| {
            models.contains_key(snapshot.source()) && cities.contains_key(snapshot.source()) == city
        })
    };
    let Some(first) = with_model(false).or_else(|| with_model(true)) else {
        return Err("geometry needs model bytes for at least one source".into());
    };
    // Consumed here; every other option is a copy.
    let derived_from = options.derived_from;
    derived::validate(&session, &derived_from, options.derived_tolerance_metres)?;
    // Set-level evidence (free space, guard, envelope, storey residuals) is
    // cited under one source; evidence about one object cites its own.
    let source = first.source().clone();
    let mut clock = timings::Stopwatch::new(options.timings);
    // Sources without bytes are refused per object, not compared to a frame,
    // and city models are placed through the map.
    let with_bytes: Vec<SourceSnapshot> = snapshots
        .iter()
        .filter(|snapshot| {
            models.contains_key(snapshot.source()) && !cities.contains_key(snapshot.source())
        })
        .cloned()
        .collect();
    // A derived source is compared object by object with its original.
    let only = options.only.filter(|_| derived_from.is_empty());
    let mut parsed = parse(&snapshots, models)?;
    // A model placed far out is measured about a local origin (#372).
    let origins = if options.frame == Frame::Model {
        None
    } else if let Some(city) = cities.get(&source) {
        city::origin(city)
            .map(|origin| LocalOrigins::new(cities.keys().map(|source| (source.clone(), origin))))
    } else {
        local_frame::localize(&mut parsed, &source)
    }
    .unwrap_or_default();
    let origin = origins.of(&source);
    clock.lap("geometry: parse");
    let hierarchy = session
        .service::<TypeHierarchyServiceHandle>()
        .ok_or("the session has no type hierarchy to classify objects with")?
        .clone();
    let is_a = |id: &ObjectId, ancestor: &str, kinds: &BTreeMap<ObjectId, String>| {
        kinds
            .get(id)
            .is_some_and(|kind| hierarchy.is_a(&id.source, kind, ancestor).unwrap_or(false))
    };
    let kinds: BTreeMap<ObjectId, String> = session
        .project()
        .objects()
        .map(|object| (object.id.clone(), object.kind().to_owned()))
        .collect();
    let is_a = |id: &ObjectId, ancestor: &str| is_a(id, ancestor, &kinds);

    // What only IFC states is read of the IFC objects alone.
    let ifc_kinds: BTreeMap<ObjectId, String> = kinds
        .iter()
        .filter(|(id, _)| !cities.contains_key(&id.source))
        .map(|(id, kind)| (id.clone(), kind.clone()))
        .collect();

    let relationships = session.service::<RelationshipSelectionServiceHandle>();
    let parts = decompositions(relationships, &ifc_kinds);
    // Every object some rule may ask about, with what measuring it as
    // among all the others needs (#410); `None` for every object.
    let wanted = only.map(|mut only| {
        let floors = floors_at(&only, &kinds, &is_a);
        only.extend(floors);
        wanted(
            &only,
            parts.as_ref().ok(),
            &voiding(relationships, &ifc_kinds),
            &parsed,
            &|id| bodied(id, &is_a),
        )
    });
    // The physical objects left out, neither meshed, bodiless nor
    // unmeasured.
    let mut left_out: BTreeSet<ObjectId> = BTreeSet::new();

    let Alignment {
        unaligned,
        declared: mut declared_frame_sources,
    } = alignment(&session, &with_bytes, options.declared_shared_frame);
    // A source whose units do not resolve is measured in no frame either;
    // it is refused per object below, with that reason.
    declared_frame_sources.retain(|source| parsed.get(source).is_some_and(|p| p.units.is_ok()));
    let backend = ifc_geometry::compile::default_backend();
    let identities = axioval_ifc::identities(
        parsed
            .iter()
            .map(|(source, parsed)| (source, &parsed.model)),
    );
    let identities = match &options.kept_measurements {
        Some(kept) => kept.recognise(identities),
        None => identities,
    };
    let mut geometry = AxiolidGeometry::new()
        .with_local_origins(origins.clone())
        .with_identities(Arc::new(identities));
    let mut report = GeometryReport {
        local_origin: (!origin.is_zero()).then(|| origin.metres()),
        declared_frame_sources,
        ..GeometryReport::default()
    };
    let cities = city::Cities::place(
        &session,
        cities,
        (&source, origin),
        (options.city_lod, options.declared_shared_frame),
        &mut report,
    );
    let wanted = wanted.map(|wanted| cities.with_parts(&wanted));
    let moved: BTreeMap<SourceId, SourceId> = report
        .placed_sources
        .iter()
        .filter(|placed| !cities.holds(&placed.reference))
        .map(|placed| (placed.source.clone(), placed.reference.clone()))
        .collect();
    let mut voids: Vec<(ObjectId, Void)> = Vec::new();
    // The boundary each tessellated body has, and how those of planar ones
    // are built.
    let mut boundaries: Vec<(ObjectId, ExactBoundary)> = Vec::new();
    let mut later: Vec<(ObjectId, prepared::Wanted)> = Vec::new();
    // Physical products with no body of their own, measured through their
    // parts once every part is.
    let mut wholes: Vec<ObjectId> = Vec::new();
    // Why each whole is unmeasured if it has no parts.
    let mut unbodied: BTreeMap<ObjectId, Bodiless> = BTreeMap::new();
    // The box each whole's `Box` representation states, if any.
    let mut stated: BTreeMap<ObjectId, ([f64; 3], [f64; 3])> = BTreeMap::new();
    // Openings some measured host's `Body` already carries.
    let mut applied_openings: BTreeSet<ObjectId> = BTreeSet::new();
    // Bodies meshed, registered once every whole's openings are subtracted
    // from the parts they cut.
    let mut bodies: BTreeMap<ObjectId, Body> = BTreeMap::new();
    // Measured products whose authored faces leave edges open, with how
    // many.
    let mut open_surfaces: Vec<(ObjectId, usize)> = Vec::new();

    // What each object is asked for, none where it is not to be meshed:
    // prepared on several threads, merged below in the objects' order.
    let preparing = prepared::Preparing::new(
        &backend,
        &parsed,
        options.exact_boundaries,
        options.parallelism,
        (
            options.kept_bodies.as_ref().filter(|_| options.reuse),
            options.kept_measurements.as_ref().filter(|_| options.reuse),
        ),
        (models, &origins),
    );
    let mut asked: Vec<(ObjectId, prepared::Wanted)> = Vec::new();
    for object in session.project().objects() {
        let id = &object.id;
        let measured = parsed.get(&id.source).is_some_and(|p| p.units.is_ok())
            && !unaligned.contains_key(&id.source);
        if !measured
            || cities.holds(&id.source)
            || wanted.as_ref().is_some_and(|wanted| !wanted.contains(id))
        {
            continue;
        }
        let Ok(entity) = prepared::record(id) else {
            continue;
        };
        if bodied(id, &is_a) {
            asked.push((id.clone(), prepared::Wanted::Body(entity)));
        } else if is_a(id, "IfcOpeningElement") {
            asked.push((id.clone(), prepared::Wanted::Void(entity)));
        }
    }
    let ready = preparing.all(&asked);
    let mut ready: BTreeMap<ObjectId, prepared::Prepared> = asked
        .into_iter()
        .zip(ready)
        .filter_map(|((id, _), ready)| Some((id, ready?)))
        .collect();

    for object in session.project().objects() {
        let id = object.id.clone();
        if cities.holds(&id.source) {
            continue;
        }
        let Some(Parsed { units, .. }) = parsed.get(&id.source) else {
            return Err(message!("no model for source `{source}`", source = id.source).into());
        };
        // Neither needs a body, nor is one missing where it has none.
        let is_space = is_a(&id, "IfcSpace") || is_a(&id, "IfcSite");
        let bodiless = !bodied(&id, &is_a);
        // Why this source's objects are unmeasured: its units first, then
        // its frame, then the object's own id.
        let refusal = units
            .as_ref()
            .err()
            .or_else(|| unaligned.get(&id.source))
            .cloned()
            .or_else(|| prepared::record(&id).err());
        // An opening's void is meshed too, so it is left out alike.
        if wanted.as_ref().is_some_and(|wanted| !wanted.contains(&id))
            && (!bodiless || is_a(&id, "IfcOpeningElement"))
        {
            left_out.insert(id);
            continue;
        }
        if bodiless {
            if is_a(&id, "IfcOpeningElement") {
                match (refusal, ready.remove(&id)) {
                    (Some(reason), _) => voids.push((id.clone(), Err(reason))),
                    (None, Some(prepared::Prepared::Void(void))) => voids.push((id.clone(), void)),
                    (None, _) => unreachable!("the void of every opening measured is prepared"),
                }
            }
            geometry = geometry.with_no_body(id);
            report.no_body += 1;
            continue;
        }
        if let Some(reason) = refusal {
            report.unmeasured.push((id.clone(), reason.clone()));
            geometry = geometry.with_unmeasured(id, reason);
            continue;
        }
        match ready.remove(&id) {
            Some(prepared::Prepared::Body(body, open)) => {
                if let Some(open) = open {
                    open_surfaces.push((id.clone(), open));
                }
                bodies.insert(id, *body);
            }
            // A space without a body is still no material; it cannot be
            // measured itself, but it obstructs nothing.
            Some(prepared::Prepared::Bodiless(..)) if is_space => {
                geometry = geometry.with_no_body(id);
                report.no_body += 1;
            }
            Some(prepared::Prepared::Bodiless(why, bound)) => {
                // Kept for the whole in case its parts cannot measure it.
                if let Some(bound) = bound {
                    stated.insert(id.clone(), bound);
                }
                unbodied.insert(id.clone(), why);
                wholes.push(id);
            }
            Some(prepared::Prepared::Unmeasured(unmeasured)) => {
                let prepared::Unmeasured {
                    reason,
                    bounds,
                    enclosure,
                } = *unmeasured;
                report.unmeasured.push((id.clone(), reason.clone()));
                geometry = geometry.with_unmeasured(id.clone(), reason);
                if let Some(boxes) = bounds {
                    geometry = geometry.with_unmeasured_bounds(id.clone(), boxes);
                }
                if let Some((enclosure, kept)) = enclosure {
                    geometry = geometry.with_unmeasured_enclosure(
                        id.clone(),
                        enclosure.mesh,
                        fit_deviation(enclosure.fit),
                        enclosure.height,
                    );
                    // The openings of a whole it is a part of may take more
                    // from it.
                    let alone = parts
                        .as_ref()
                        .is_ok_and(|parts| !parts.values().any(|parts| parts.contains(&id)));
                    if alone {
                        geometry = geometry.with_unmeasured_points(id, kept);
                    }
                }
            }
            Some(
                prepared::Prepared::Void(_)
                | prepared::Prepared::Cut(_)
                | prepared::Prepared::Boundary(_),
            )
            | None => {
                unreachable!("the body of every product measured is prepared")
            }
        }
    }

    let objects: Vec<&ObjectId> = kinds.keys().collect();
    geometry = cities.register(
        &backend,
        &objects,
        (wanted.as_ref(), &mut left_out),
        geometry,
        (&mut report, options.keep_meshes),
        |source| {
            session
                .snapshots()
                .find(|snapshot| snapshot.source() == source)
                .map_or_else(String::new, |snapshot| snapshot.fingerprint().to_owned())
        },
    );
    clock.lap("geometry: mesh");
    report.not_meshed = left_out.len();
    geometry = geometry.with_left_out(left_out);
    let geometry_watch = geometry.left_out();
    let mut cuts = WholeOpenings::decide(
        &backend,
        &parsed,
        &wholes,
        parts.as_ref().ok(),
        &bodies,
        &voids,
    );
    cuts.subtract(&preparing, &mut bodies, &mut report);
    for (part, (reason, bound)) in std::mem::take(&mut cuts.unmeasured_parts) {
        let uncut = bodies.remove(&part);
        report.unmeasured.push((part.clone(), reason.clone()));
        geometry = geometry.with_unmeasured(part.clone(), reason);
        if let Some((min, max)) = bound {
            geometry = geometry.with_unmeasured_bound(part.clone(), min, max);
        }
        // A whole's openings only take material from the part: its body
        // before them encloses it (#401).
        if let Some(uncut) = uncut {
            geometry = geometry.with_unmeasured_enclosure(
                part,
                uncut.mesh,
                fit_deviation(uncut.fit),
                uncut.height,
            );
        }
    }
    for (id, body) in bodies {
        if !body.applied.is_empty() {
            let openings = body.applied.iter().map(|(opening, _)| opening.clone());
            geometry = geometry.with_applied_openings(id.clone(), openings.collect());
            for (opening, reason) in &body.applied {
                applied_openings.insert(opening.clone());
                report
                    .applied_openings
                    .push((id.clone(), opening.clone(), (*reason).to_owned()));
            }
        }
        if let Some(openings) = cuts.subtracted.get(&id) {
            geometry = geometry.with_whole_openings(id.clone(), openings.clone());
        }
        if options.keep_meshes
            && let Some(kept) = kept_mesh(&body.mesh, origins.of(&id.source))
        {
            report.meshes.insert(id.clone(), kept);
        }
        match body.boundary {
            Boundary::None => {}
            Boundary::Built(boundary) => boundaries.push((id.clone(), *boundary)),
            Boundary::Later => later.extend(entity_id(&id).map(|entity| {
                // In the order they were subtracted from its mesh.
                let openings = cuts.subtracted.get(&id).into_iter().flatten();
                let openings = openings.filter_map(entity_id).collect();
                (id.clone(), prepared::Wanted::Boundary(entity, openings))
            })),
        }
        match body.fit {
            Fit::Exact => {
                geometry = geometry.with_mesh(id, body.mesh);
                report.exact += 1;
            }
            Fit::Within(deviation) => {
                geometry = geometry.with_tessellated_mesh(id.clone(), body.mesh, deviation);
                if let Some(height) = body.height {
                    geometry = geometry.with_vertical_extent_bounds(id, height);
                }
                report.tessellated += 1;
            }
        }
    }
    // The openings a whole's parts are taken to carry, by the file's word.
    for openings in cuts.applied.values() {
        applied_openings.extend(openings.iter().map(|(opening, _)| opening.clone()));
    }
    clock.lap("geometry: whole openings");
    geometry = with_boundaries(geometry, boundaries, later, &preparing, &mut report);
    drop(preparing);
    clock.lap("geometry: exact boundaries");
    report.applied_openings.sort();
    // An opening taken as applied has no `Body` to mesh its void from; its
    // `Reference` solid is the void the file authors.
    for (id, void) in &mut voids {
        if void.is_err()
            && applied_openings.contains(id)
            && let (Some(parsed), Some(entity)) = (parsed.get(&id.source), entity_id(id))
            // A source without resolvable units keeps the void's refusal.
            && let Ok(units) = parsed.units()
        {
            *void = reference_void(&backend, &parsed.model, units, &parsed.linear, entity);
        }
    }

    let holding = wholes_of(parts.as_ref().ok());
    let (composed, model_data_wholes) = Composer {
        geometry,
        parts,
        wholes: wholes.iter().cloned().collect(),
        bodiless: unbodied,
        stated,
        decided: BTreeSet::new(),
        openings: cuts,
        report: &mut report,
        keep_meshes: options.keep_meshes,
        origins: origins.clone(),
        model_data: BTreeMap::new(),
    }
    .compose_all(&wholes);
    geometry = composed;
    if options.keep_meshes {
        colour_meshes(
            &parsed,
            &mut report.meshes,
            &mut report.colour_unreadable_sources,
            &mut report.colour_refused,
            |source| cities.holds(source),
        );
        clock.lap("geometry: colours");
    }
    geometry = with_voids(geometry, &voids, &mut report);
    report.applied_openings.sort();
    clock.lap("geometry: compose wholes");
    // Every body stands: the clouds' points near one are kept.
    let scan = match clouds {
        Some(clouds) => {
            let beside = cloud::Beside {
                session: &session,
                cities: cities.models(),
                reference: &source,
                origin,
                declared: options.declared_shared_frame,
            };
            let (service, records) = clouds.serve(&beside, &geometry, &objects)?;
            report.point_clouds = records;
            clock.lap("geometry: point clouds");
            Some(service)
        }
        None => None,
    };
    report.unmeasured.sort_by(|a, b| a.0.cmp(&b.0));
    for (object, reason) in &report.unmeasured {
        axioval_ir::wording::note_cause(object, reason);
    }
    open_surfaces.sort();
    let open_cities = std::mem::take(&mut report.model_data);
    report.model_data = model_data_notes(
        &report.unmeasured,
        &model_data_wholes,
        &open_surfaces,
        &snapshots,
        &kinds,
    );
    report.model_data.extend(open_cities);
    for (group, members) in groups(relationships, &ifc_kinds, &is_a) {
        geometry = match members {
            Ok(members) => geometry.with_group(group, members),
            Err(reason) => geometry.with_undecided_group(group, reason),
        };
    }
    clock.lap("geometry: groups");
    let envelope = envelope_service(&session, &geometry, &source, &kinds, &is_a, options.timings)?;
    let space = (
        space_service(&parsed, &geometry, &source, &kinds, &is_a),
        linear_service(&geometry, &voids),
        boundary_service(&backend, &parsed, &geometry, &kinds, &is_a),
        plan_area_service(&geometry, &source, &voids),
    );
    let walking = walking_service(&parsed, &geometry, &kinds, &holding, &is_a);
    clock.lap("geometry: space services");
    let routes = route_services(&geometry, &source, &kinds, &is_a, &voids);
    clock.lap("geometry: route services");
    let derived = derived_service(&geometry, &parsed, &kinds, &is_a, voids);
    clock.lap("geometry: derived relationships");
    // Sections cut, and envelopes are swept past, the same bodies every
    // other service measures.
    let alignments = alignment::alignment_service(
        &parsed,
        &kinds.keys().cloned().collect::<Vec<_>>(),
        geometry.clone(),
    );
    let ground: Vec<(ObjectId, LocalOrigin)> = kinds
        .keys()
        .filter(|id| is_a(id, "IfcSite") && !geometry.has_no_body(id))
        .map(|id| (id.clone(), origins.of(&id.source)))
        .collect();
    let ground = (!ground.is_empty()).then(|| AxiolidGroundService::new(geometry.clone(), ground));
    let facade = facade_service(&geometry, &kinds, &is_a);
    // Shared by what reads the models lazily, on a rule's first question.
    let parsed = Arc::new(parsed);
    let axes = axes::Axes::new(parsed.clone(), unaligned.clone());
    let driving = axioval_axiolid::driving::driving(geometry.clone());
    // Door bodies item by item, read on a door's first leaf-glazing request.
    let glazing = AxiolidLeafGlazingService::new(
        snapshots.clone(),
        Arc::new(glazing::BodyItems::new(parsed)),
    );
    clock.lap("geometry: alignments and facades");
    // Object frames and door leaves in the frame the bodies are measured in,
    // and a city model's coordinate system the one its bodies were moved to.
    let session = session
        .with_local_origins(origins)?
        .with_placed_sources(moved)?;
    let session = match scan {
        Some(scan) => session.with_host_service(scan, &snapshots)?,
        None => session,
    };
    let session = register(
        session,
        &snapshots,
        (geometry, options.reuse),
        (space, walking),
        envelope,
        routes,
    )?
    .with_host_service(FacadeAreaServiceHandle::new(Arc::new(facade)), &snapshots)?
    .with_host_service(LeafGlazingServiceHandle::new(Arc::new(glazing)), &snapshots)?
    .with_host_service(MemberAxisServiceHandle::new(Arc::new(axes)), &snapshots)?
    .with_host_service(driving, &snapshots)?;
    let session = match ground {
        Some(ground) => {
            session.with_host_service(TerrainServiceHandle::new(Arc::new(ground)), &snapshots)?
        }
        None => session,
    }
    .with_derived_relationships(
        DerivedRelationshipServiceHandle::new(Arc::new(derived)),
        &snapshots,
    )?
    // Stations, offsets and heights of reference points along the
    // sources' alignments.
    .with_host_service(
        AlignmentServiceHandle::new(Arc::new(alignments)),
        &snapshots,
    )?;
    clock.lap("geometry: register services");
    // Copies a derived source keeps of its original's objects, compared
    // through the services just registered, in the shared world frame.
    report.left_out = geometry_watch;
    let (session, matched) = derived::supersede(
        session,
        &derived_from,
        options.derived_matching,
        options.derived_tolerance_metres,
        axioval_ifc::IFC_GLOBAL_ID,
    )?;
    report.superseded = matched.matches;
    report.derived_unmatched = matched.unmatched;
    if !derived_from.is_empty() {
        clock.lap("geometry: derived sources");
    }
    // Every service is built: only a rule's question reaches an object left
    // out from here on.
    if let Some(watch) = &report.left_out {
        watch.arm();
    }
    Ok((session, report))
}

/// Whether `id` may have a body of its own: a product that is no spatial
/// element, opening, virtual element, annotation, grid, port or
/// structural item ([`NO_BODY`]), and every space and site, whose body is
/// the ground (#607).
fn bodied(id: &ObjectId, is_a: &impl Fn(&ObjectId, &str) -> bool) -> bool {
    is_a(id, "IfcProduct")
        && (is_a(id, "IfcSpace")
            || is_a(id, "IfcSite")
            || !NO_BODY.iter().any(|ancestor| is_a(id, ancestor)))
}

/// What a host that attaches no geometry at all, because no rule of its
/// check asks anything of it (#410), reports in place of [`attach`]'s
/// report: every object that may have a body (and every opening, whose
/// void [`attach`] would mesh) left out ([`GeometryReport::not_meshed`]),
/// every other bodiless. It reads no model and registers nothing.
///
/// # Errors
///
/// The session has no type hierarchy to tell them apart.
pub fn unattached(
    session: &EvidenceSession,
) -> Result<GeometryReport, Box<dyn Error + Send + Sync>> {
    let hierarchy = session
        .service::<TypeHierarchyServiceHandle>()
        .ok_or("the session has no type hierarchy to classify objects with")?;
    let is_a = |id: &ObjectId, ancestor: &str| {
        session.project().object(id).is_some_and(|object| {
            hierarchy
                .is_a(&id.source, object.kind(), ancestor)
                .unwrap_or(false)
        })
    };
    let mut report = GeometryReport::default();
    for object in session.project().objects() {
        if bodied(&object.id, &is_a)
            || is_a(&object.id, "IfcOpeningElement")
            || [
                axioval_cityjson::CITYJSON_SOURCE,
                axioval_citygml::CITYGML_SOURCE,
            ]
            .contains(&object.id.source.system.as_str())
        {
            report.not_meshed += 1;
        } else {
            report.no_body += 1;
        }
    }
    Ok(report)
}

/// Each element and the openings voiding it, from the session's
/// `IfcRelVoidsElement` edges; empty where they cannot be read, so only the
/// models' own statements ([`ifc_geometry::openings_of`]) add any.
fn voiding(
    relationships: Option<&RelationshipSelectionServiceHandle>,
    kinds: &BTreeMap<ObjectId, String>,
) -> BTreeMap<ObjectId, Vec<ObjectId>> {
    let mut voids: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    let Some(relationships) = relationships else {
        return voids;
    };
    let edges = SemanticRelationship::try_new("IfcRelVoidsElement")
        .ok()
        .and_then(|relationship| {
            RelationshipEdgesRequest::try_new(kinds.keys().cloned().collect(), relationship).ok()
        })
        .and_then(|request| relationships.edges(&request).ok());
    for edge in edges
        .iter()
        .flat_map(axioval_engine::CompleteRelationshipEdges::edges)
    {
        voids
            .entry(edge.relating.clone())
            .or_default()
            .push(edge.related.clone());
    }
    voids
}

/// The objects [`attach`] meshes to measure `only` exactly as among all
/// the others (#410): each of them; every product sharing a decomposition
/// with one through products that may have a body (`bodied`), since a
/// whole is measured through its parts; every opening voiding such a
/// whole, which cuts its parts; and every element an opening among them
/// voids, which decides whether its `Reference` void is taken as applied.
/// Spatial elements are never crossed: a storey aggregating spaces
/// measures none of them.
fn wanted(
    only: &BTreeSet<ObjectId>,
    parts: Option<&BTreeMap<ObjectId, Vec<ObjectId>>>,
    voiding: &BTreeMap<ObjectId, Vec<ObjectId>>,
    parsed: &BTreeMap<SourceId, Parsed>,
    bodied: &impl Fn(&ObjectId) -> bool,
) -> BTreeSet<ObjectId> {
    // Decomposition edges both ways, and each opening's elements.
    let mut linked: BTreeMap<&ObjectId, Vec<&ObjectId>> = BTreeMap::new();
    for (whole, wholes_parts) in parts.into_iter().flatten() {
        for part in wholes_parts {
            if bodied(whole) && bodied(part) {
                linked.entry(whole).or_default().push(part);
                linked.entry(part).or_default().push(whole);
            }
        }
    }
    let mut voided: BTreeMap<&ObjectId, Vec<&ObjectId>> = BTreeMap::new();
    for (element, openings) in voiding {
        for opening in openings {
            voided.entry(opening).or_default().push(element);
        }
    }
    let mut wanted: BTreeSet<ObjectId> = BTreeSet::new();
    let mut pending: Vec<ObjectId> = only.iter().cloned().collect();
    while let Some(id) = pending.pop() {
        if !wanted.insert(id.clone()) {
            continue;
        }
        pending.extend(
            linked
                .get(&id)
                .into_iter()
                .flatten()
                .map(|other| (*other).clone()),
        );
        // An opening's elements, which decide whether it is taken as
        // applied, with what measuring them needs in turn.
        pending.extend(
            voided
                .get(&id)
                .into_iter()
                .flatten()
                .map(|element| (*element).clone()),
        );
        // A whole's openings cut its parts, so their voids are measured.
        let whole = parts
            .and_then(|parts| parts.get(&id))
            .is_some_and(|parts| bodied(&id) && parts.iter().any(bodied));
        if !whole {
            continue;
        }
        let stated = parsed
            .get(&id.source)
            .zip(entity_id(&id))
            .map(|(source, entity)| ifc_geometry::openings_of(&source.model, entity))
            .unwrap_or_default();
        pending.extend(voiding.get(&id).cloned().unwrap_or_default());
        pending.extend(stated.into_iter().filter_map(|opening| {
            ObjectId::new(id.source.clone(), format!("#{}", opening.0)).ok()
        }));
    }
    wanted
}

/// Registers each opening's void, measured as the solid of space it keeps
/// free (#383): exact or tessellated as its mesh is, or unmeasured with the
/// reason. Each opening stays bodiless, so no service iterating bodies
/// (clash candidates, obstacles, supports, space boundaries, facades,
/// routes) sees it; only the services measuring voids, asked about the
/// opening by name, do.
fn with_voids(
    mut geometry: AxiolidGeometry,
    voids: &[(ObjectId, Void)],
    report: &mut GeometryReport,
) -> AxiolidGeometry {
    for (id, void) in voids {
        geometry = match void {
            Ok((mesh, Fit::Exact)) => geometry.with_void(id.clone(), mesh.clone()),
            Ok((mesh, Fit::Within(deviation))) => {
                geometry.with_tessellated_void(id.clone(), mesh.clone(), *deviation)
            }
            Err(reason) => geometry.with_unmeasured_void(id.clone(), reason.clone()),
        };
        report.voids += usize::from(void.is_ok());
    }
    geometry
}

/// Every whole's parts, from the session's `IfcRelAggregates` edges, or
/// why they cannot be read.
fn decompositions(
    relationships: Option<&RelationshipSelectionServiceHandle>,
    kinds: &BTreeMap<ObjectId, String>,
) -> Result<BTreeMap<ObjectId, Vec<ObjectId>>, String> {
    let relationships = relationships
        .ok_or("the session has no relationship service to read decompositions with")?;
    let request = RelationshipEdgesRequest::try_new(
        kinds.keys().cloned().collect(),
        SemanticRelationship::try_new("IfcRelAggregates").map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let listing = relationships
        .edges(&request)
        .map_err(|error| error.to_string())?;
    let mut parts: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for edge in listing.edges() {
        parts
            .entry(edge.relating.clone())
            .or_default()
            .push(edge.related.clone());
    }
    Ok(parts)
}

/// Each part's wholes, from [`decompositions`].
fn wholes_of(
    parts: Option<&BTreeMap<ObjectId, Vec<ObjectId>>>,
) -> BTreeMap<ObjectId, Vec<ObjectId>> {
    let mut wholes: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for (whole, parts) in parts.into_iter().flatten() {
        for part in parts {
            wholes.entry(part.clone()).or_default().push(whole.clone());
        }
    }
    wholes
}

/// Whether an object is a stair or a flight of one.
fn is_stair(id: &ObjectId, is_a: &impl Fn(&ObjectId, &str) -> bool) -> bool {
    is_a(id, "IfcStair") || is_a(id, "IfcStairFlight")
}

/// The slabs and spaces whose floors a stair of `only` may start its first
/// riser from (#517) or lead to (#533), and the stairs one of its flights
/// may lead to: every one where `only` holds a stair, since which lies at
/// its ends is known only once they are meshed.
fn floors_at(
    only: &BTreeSet<ObjectId>,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
) -> BTreeSet<ObjectId> {
    if !only.iter().any(|id| is_stair(id, is_a)) {
        return BTreeSet::new();
    }
    kinds
        .keys()
        .filter(|id| is_a(id, "IfcSlab") || is_a(id, "IfcSpace") || is_stair(id, is_a))
        .cloned()
        .collect()
}

/// Measures every physical product with no body of its own through its
/// parts, innermost wholes first.
struct Composer<'r> {
    geometry: AxiolidGeometry,
    /// Every whole's parts, or why decompositions cannot be read.
    parts: Result<BTreeMap<ObjectId, Vec<ObjectId>>, String>,
    /// The products with no body of their own.
    wholes: BTreeSet<ObjectId>,
    /// Why each of them is unmeasured if it has no parts.
    bodiless: BTreeMap<ObjectId, Bodiless>,
    /// The box a whole's `Box` representation states.
    stated: BTreeMap<ObjectId, ([f64; 3], [f64; 3])>,
    /// Wholes measured or left unmeasured, and those being decided.
    decided: BTreeSet<ObjectId>,
    /// What the wholes' own openings did to their parts.
    openings: WholeOpenings,
    report: &'r mut GeometryReport,
    keep_meshes: bool,
    /// The local frames the models are measured in.
    origins: LocalOrigins,
    /// Wholes unmeasured only because parts are unmeasured for model data,
    /// each with the code of the part named and that part.
    model_data: ModelDataWholes,
}

/// Each whole unmeasured only through parts unmeasured for model data, with
/// the model-data code of the part its refusal names and that part.
type ModelDataWholes = BTreeMap<ObjectId, (&'static str, ObjectId)>;

impl Composer<'_> {
    fn compose_all(mut self, wholes: &[ObjectId]) -> (AxiolidGeometry, ModelDataWholes) {
        for whole in wholes {
            self.compose(whole);
        }
        (self.geometry, self.model_data)
    }

    /// The model-data code and part a whole of `parts` that could not be
    /// composed is unmeasured through, when every part is measured, has no
    /// body, or is unmeasured for model data (#357): the first unmeasured
    /// part in identity order, the one the compose refusal names. `None`
    /// when any part is unmeasured for another reason or undescribed.
    fn model_data_part(&self, parts: &[ObjectId]) -> Option<(&'static str, ObjectId)> {
        let mut parts = parts.to_vec();
        parts.sort();
        parts.dedup();
        let mut named = None;
        for part in parts {
            if self.geometry.is_unmeasured(&part) {
                let code = match self.model_data.get(&part) {
                    Some((code, _)) => *code,
                    None => self
                        .report
                        .unmeasured
                        .iter()
                        .find(|(id, _)| *id == part)
                        .and_then(|(_, reason)| model_data_code(reason))?,
                };
                named.get_or_insert((code, part));
            } else if self.geometry.mesh(&part).is_none() && !self.geometry.has_no_body(&part) {
                return None;
            }
        }
        named
    }

    /// Decides `whole` after every part of it that is a whole itself. A
    /// part still being decided (a decomposition cycle) has no body yet, so
    /// the compose refuses it by name.
    fn compose(&mut self, whole: &ObjectId) {
        if !self.decided.insert(whole.clone()) {
            return;
        }
        let bodiless = self
            .bodiless
            .get(whole)
            .map_or_else(|| "no body representation".to_owned(), Bodiless::reason);
        let parts = match &self.parts {
            Ok(decompositions) => decompositions.get(whole).cloned().unwrap_or_default(),
            Err(error) => {
                let reason = message!(
                    "{bodiless}, and whether it decomposes into parts that carry its body cannot be read: {error}",
                    bodiless,
                    error
                );
                self.unmeasured(whole, reason, None);
                return;
            }
        };
        if parts.is_empty() {
            // No representation and no parts: unmeasured as a subject, but
            // no body for free space to avoid (#458), never bodiless.
            if matches!(self.bodiless.get(whole), Some(Bodiless::Shapeless)) {
                let geometry = std::mem::take(&mut self.geometry);
                self.geometry = geometry.with_shapeless(whole.clone(), bodiless.clone());
                self.report.unmeasured.push((whole.clone(), bodiless));
            } else {
                self.unmeasured(whole, bodiless, None);
            }
            return;
        }
        for part in &parts {
            if self.wholes.contains(part) {
                self.compose(part);
            }
        }
        if let Some(reason) = self.openings.refused.get(whole).cloned() {
            // Cutting only takes material away, so its parts' boxes and
            // bodies still bound it.
            let bound = self.geometry.parts_bounds(&parts);
            self.unmeasured(
                whole,
                message!("no body representation of its own, and {reason}", reason),
                bound,
            );
            self.enclose(whole, &parts);
            return;
        }
        match self.geometry.compose(&parts) {
            Ok(body) => {
                if body.is_exact() {
                    self.report.exact += 1;
                } else {
                    self.report.tessellated += 1;
                }
                if body.has_exact_body() {
                    self.report.exact_boundaries += 1;
                }
                if self.keep_meshes
                    && let Some(kept) = kept_mesh(body.mesh(), self.origins.of(&whole.source))
                {
                    self.report.meshes.insert(whole.clone(), kept);
                }
                self.report.composed += 1;
                let mut geometry =
                    std::mem::take(&mut self.geometry).with_composed_body(whole.clone(), body);
                if let Some(applied) = self.openings.applied.get(whole) {
                    let openings = applied.iter().map(|(opening, _)| opening.clone());
                    geometry = geometry.with_applied_openings(whole.clone(), openings.collect());
                    for (opening, reason) in applied {
                        self.report.applied_openings.push((
                            whole.clone(),
                            opening.clone(),
                            (*reason).to_owned(),
                        ));
                    }
                }
                if let Some(openings) = self.openings.subtracted.get(whole) {
                    geometry = geometry.with_whole_openings(whole.clone(), openings.clone());
                }
                self.geometry = geometry;
            }
            Err(error) => {
                if let Some(part) = self.model_data_part(&parts) {
                    self.model_data.insert(whole.clone(), part);
                }
                // Its body is the union of its parts', so it lies within
                // the union of their bodies' boxes and declared boxes.
                let bound = self.geometry.parts_bounds(&parts);
                self.unmeasured(
                    whole,
                    message!("no body representation of its own, and {error}", error),
                    bound,
                );
                self.enclose(whole, &parts);
            }
        }
    }

    /// Encloses `whole`, unmeasured, in its parts' bodies, those before an
    /// opening that could not be subtracted included (#569).
    fn enclose(&mut self, whole: &ObjectId, parts: &[ObjectId]) {
        if let Some((mesh, deviation)) = self.geometry.parts_enclosure(parts) {
            let geometry = std::mem::take(&mut self.geometry);
            self.geometry =
                geometry.with_unmeasured_enclosure(whole.clone(), mesh, deviation, None);
        }
    }

    /// Leaves `whole` unmeasured, bounded by its parts' boxes when they
    /// give some, else by the box its file states, else nowhere.
    fn unmeasured(&mut self, whole: &ObjectId, reason: String, parts: Option<Vec<Extent>>) {
        let mut geometry = std::mem::take(&mut self.geometry);
        geometry = geometry.with_unmeasured(whole.clone(), reason.clone());
        if let Some(boxes) = parts.or_else(|| self.stated.get(whole).map(|bound| vec![*bound])) {
            geometry = geometry.with_unmeasured_bounds(whole.clone(), boxes);
        }
        self.geometry = geometry;
        self.report.unmeasured.push((whole.clone(), reason));
    }
}

/// A shared volume no larger than this, in cubic metres, is the rounding of
/// two bodies that only touch, as the derived `intersects` reads it.
const TOUCHING_VOLUME: f64 = 1e-12;

/// Surfaces closer than this, in metres, touch.
const ON_SURFACE: f64 = 1e-9;

/// A box `(min, max)` in world metres.
type Extent = ([f64; 3], [f64; 3]);

/// What the openings voiding a whole measured through its parts do to
/// those parts (#223).
///
/// An `IfcRelVoidsElement` on a whole voids its material, which is its
/// parts'. Where the parts are already cut (a Reference View export) the
/// opening's body touches them at most; where they are uncut (a design
/// transfer export) it reaches into their material. Each opening is
/// subtracted from each part whose material it is shown to reach into
/// deeper than [`TOUCHING_DEPTH`] ([`cuts`]): a part it only touches or
/// misses keeps its body. Where that cannot be decided the opening is
/// subtracted too (#562): what it voids is what of the part lies in it,
/// however little, so the part less the opening is the body either way, with
/// the deviation the compiler certifies for it. Where the compiler cannot
/// and it takes only slivers off a part, the part stands for itself cut
/// within the deviation shown ([`sliver`], #575). A part it cannot be
/// subtracted from otherwise, or which lies wholly within the opening, is unmeasured
/// naming the opening, and so is every whole it is a part of; a whole one of whose openings has no body to decide with is
/// unmeasured naming it. An opening the file states is already applied
/// (`Reference` only, as for hosts) is taken as applied to the whole.
#[derive(Debug, Default)]
struct WholeOpenings {
    /// The wholes' openings that cut each part, with the whole each voids.
    cut: BTreeMap<ObjectId, Vec<(ObjectId, ObjectId)>>,
    /// Why it is undecided whether openings among [`Self::cut`] cut a part,
    /// told where they cannot be subtracted from it.
    undecided: BTreeMap<ObjectId, Vec<String>>,
    /// The voids of the openings decided.
    voids: BTreeMap<ObjectId, (axiolid_mesh::TriMesh, Fit)>,
    /// Parts left unmeasured by a whole's opening, with the reason and
    /// the box their uncut body gives.
    unmeasured_parts: BTreeMap<ObjectId, (String, Option<Extent>)>,
    /// Wholes left unmeasured by an opening of their own, with the reason.
    refused: BTreeMap<ObjectId, String>,
    /// Openings of a whole taken as already applied to its parts, with the
    /// reason.
    applied: BTreeMap<ObjectId, Vec<(ObjectId, &'static str)>>,
    /// The wholes' openings subtracted from each body: a part's, and each
    /// whole's that part is a piece of, at any depth.
    subtracted: BTreeMap<ObjectId, Vec<ObjectId>>,
    /// The measured parts of each whole, at any depth.
    leaves: BTreeMap<ObjectId, BTreeSet<ObjectId>>,
    /// Each whole's opening decided by geometry, with the parts it cuts.
    decided: Vec<(ObjectId, ObjectId, Vec<ObjectId>)>,
}

impl WholeOpenings {
    /// Decides, for each whole's opening, which of its measured parts it
    /// cuts. Nothing when decompositions cannot be read: every whole is
    /// left unmeasured then.
    fn decide(
        backend: &Compiler,
        parsed: &BTreeMap<SourceId, Parsed>,
        wholes: &[ObjectId],
        parts: Option<&BTreeMap<ObjectId, Vec<ObjectId>>>,
        bodies: &BTreeMap<ObjectId, Body>,
        voids: &[(ObjectId, Void)],
    ) -> Self {
        let mut decided = Self::default();
        let Some(parts) = parts else {
            return decided;
        };
        let voids: BTreeMap<&ObjectId, &Void> = voids.iter().map(|(id, void)| (id, void)).collect();
        let wholes_set: BTreeSet<&ObjectId> = wholes.iter().collect();
        for whole in wholes {
            let mut leaves = BTreeSet::new();
            collect_leaves(whole, parts, &wholes_set, &mut BTreeSet::new(), &mut leaves);
            leaves.retain(|leaf| bodies.contains_key(leaf));
            decided.leaves.insert(whole.clone(), leaves);
        }
        for whole in wholes {
            let (Some(source), Some(entity)) = (parsed.get(&whole.source), entity_id(whole)) else {
                continue;
            };
            for opening in ifc_geometry::openings_of(&source.model, entity) {
                decided.decide_opening(backend, source, whole, opening, bodies, &voids);
                if decided.refused.contains_key(whole) {
                    break;
                }
            }
        }
        decided
    }

    fn decide_opening(
        &mut self,
        backend: &Compiler,
        source: &Parsed,
        whole: &ObjectId,
        opening: EntityId,
        bodies: &BTreeMap<ObjectId, Body>,
        voids: &BTreeMap<&ObjectId, &Void>,
    ) {
        let id = match ObjectId::new(whole.source.clone(), format!("#{}", opening.0)) {
            Ok(id) => id,
            Err(error) => {
                self.refused.insert(
                    whole.clone(),
                    message!(
                        "its opening #{opening} cannot be named: {error}",
                        opening = opening.0,
                        error
                    ),
                );
                return;
            }
        };
        if source.net.reference_only_openings == ReferenceOnlyOpenings::TakeAsApplied
            && reference_only(&source.model, opening)
            && let Some(reason) = applied_reason(AppliedReason::ReferenceRepresentationOnly)
        {
            self.applied
                .entry(whole.clone())
                .or_default()
                .push((id, reason));
            return;
        }
        let void = match voids.get(&id) {
            Some(void) => (*void).clone(),
            None => source
                .units()
                .and_then(|units| {
                    mesh(
                        backend,
                        &source.model,
                        units,
                        &source.linear,
                        opening,
                        false,
                        NetOptions::default(),
                    )
                })
                .and_then(|meshed| {
                    meshed
                        .map(|body| (body.mesh, body.fit))
                        .ok_or_else(|| "no body representation".into())
                }),
        };
        let (void, fit) = match void {
            Ok(void) => void,
            Err(reason) => {
                self.refused.insert(
                    whole.clone(),
                    message!("whether its opening {id} cuts its parts cannot be decided, so it cannot be subtracted from them: {reason}", id, reason),
                );
                return;
            }
        };
        let mut cut = Vec::new();
        let leaves = self.leaves.get(whole).cloned().unwrap_or_default();
        for leaf in leaves {
            if self.unmeasured_parts.contains_key(&leaf) {
                continue;
            }
            let Some(body) = bodies.get(&leaf) else {
                continue;
            };
            let refuse = |reason: String| (reason, body_box(body));
            match cuts(&leaf, body, &id, &void, fit) {
                Cut::Cuts => {
                    self.cut
                        .entry(leaf.clone())
                        .or_default()
                        .push((id.clone(), whole.clone()));
                    cut.push(leaf);
                }
                Cut::Clear => {}
                Cut::Inside => {
                    let reason = message!(
                        "it lies wholly within the opening {id} voiding {whole}, which it is a part of",
                        id,
                        whole
                    );
                    self.unmeasured_parts.insert(leaf, refuse(reason));
                }
                Cut::Undecided(why) => {
                    let reason = message!(
                        "whether the opening {id} voiding {whole}, which it is a part of, cuts it is undecided: {why}",
                        id,
                        whole,
                        why
                    );
                    self.undecided.entry(leaf.clone()).or_default().push(reason);
                    self.cut
                        .entry(leaf.clone())
                        .or_default()
                        .push((id.clone(), whole.clone()));
                    cut.push(leaf);
                }
            }
        }
        self.voids.insert(id.clone(), (void, fit));
        self.decided.push((whole.clone(), id, cut));
    }

    /// Whether `openings` take only slivers off `part`'s body, which then
    /// stands for the body cut within the deviation shown ([`sliver`]).
    fn slivers(
        &self,
        part: &ObjectId,
        openings: &[ObjectId],
        bodies: &mut BTreeMap<ObjectId, Body>,
    ) -> bool {
        let voids: Option<Vec<_>> = openings
            .iter()
            .map(|opening| self.voids.get(opening).map(|(void, fit)| (void, *fit)))
            .collect();
        let (Some(voids), Some(body)) = (voids, bodies.get_mut(part)) else {
            return false;
        };
        let Some(deviation) = sliver::within(&body.mesh, body.fit, &voids) else {
            return false;
        };
        // What was built of the part uncut is none of the body cut, but
        // nothing taken off raises its top or lowers its bottom: a floor cut
        // so still ends where it did, not its deviation higher.
        body.height = sliver::height(&body.mesh, body.fit, body.height);
        body.fit = Fit::Within(deviation);
        body.boundary = Boundary::None;
        true
    }

    /// Re-meshes each part cut by a whole's opening with those openings
    /// subtracted, or leaves it unmeasured naming them, and records which
    /// openings each body had subtracted, the wholes' included.
    fn subtract(
        &mut self,
        preparing: &prepared::Preparing<'_>,
        bodies: &mut BTreeMap<ObjectId, Body>,
        report: &mut GeometryReport,
    ) {
        let mut done: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
        // Each part to be cut, with its openings: what one is cut to says
        // nothing of another, so they are cut on several threads and merged
        // in order.
        let mut asked = Vec::new();
        let mut cutting: Vec<(&ObjectId, Vec<ObjectId>, Option<usize>)> = Vec::new();
        for (part, openings) in &self.cut {
            if self.unmeasured_parts.contains_key(part) || !bodies.contains_key(part) {
                continue;
            }
            let mut ids: Vec<ObjectId> = openings
                .iter()
                .map(|(opening, _)| opening.clone())
                .collect();
            ids.sort();
            ids.dedup();
            let entities: Vec<EntityId> = ids.iter().filter_map(entity_id).collect();
            let index = entity_id(part)
                .filter(|_| entities.len() == ids.len())
                .map(|entity| {
                    asked.push((part.clone(), prepared::Wanted::Cut(entity, entities)));
                    asked.len() - 1
                });
            cutting.push((part, ids, index));
        }
        let mut ready = preparing.all(&asked);
        for (part, ids, index) in cutting {
            let Some(bound) = bodies.get(part).map(body_box) else {
                continue;
            };
            let names = ids
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .listed(", ");
            let cut = match index.and_then(|index| ready[index].take()) {
                Some(prepared::Prepared::Cut(cut)) => *cut,
                _ => Err("not a STEP instance id".to_owned()),
            };
            match cut {
                Ok(Some(body)) => {
                    bodies.insert(part.clone(), body);
                    done.insert(part.clone(), ids);
                }
                Ok(None) => {}
                // Taking off slivers no thicker than it can be declared off,
                // it is the part cut as it stands (#575).
                Err(_) if self.slivers(part, &ids, bodies) => {
                    done.insert(part.clone(), ids);
                }
                Err(error) => {
                    let reason = match self.undecided.get(part) {
                        Some(why) => message!(
                            "{why}, and the whole's opening(s) {names} cannot be subtracted from it: {error}",
                            why = why.listed("; "),
                            names,
                            error
                        ),
                        None => message!(
                            "the whole's opening(s) {names} cut it but cannot be subtracted from it: {error}",
                            names,
                            error
                        ),
                    };
                    self.unmeasured_parts.insert(part.clone(), (reason, bound));
                }
            }
        }
        for (whole, leaves) in &self.leaves {
            let openings: BTreeSet<&ObjectId> = leaves
                .iter()
                .filter_map(|leaf| done.get(leaf))
                .flatten()
                .collect();
            if !openings.is_empty() {
                self.subtracted
                    .insert(whole.clone(), openings.into_iter().cloned().collect());
            }
        }
        for (whole, opening, parts) in std::mem::take(&mut self.decided) {
            let parts = parts
                .into_iter()
                .filter(|part| done.get(part).is_some_and(|ids| ids.contains(&opening)))
                .collect();
            report.whole_openings.push((whole, opening, parts));
        }
        self.subtracted.extend(done);
    }
}

/// Every part of `whole` that is no whole itself, at any depth.
fn collect_leaves(
    whole: &ObjectId,
    parts: &BTreeMap<ObjectId, Vec<ObjectId>>,
    wholes: &BTreeSet<&ObjectId>,
    visited: &mut BTreeSet<ObjectId>,
    leaves: &mut BTreeSet<ObjectId>,
) {
    if !visited.insert(whole.clone()) {
        return;
    }
    for part in parts.get(whole).into_iter().flatten() {
        if wholes.contains(part) {
            collect_leaves(part, parts, wholes, visited, leaves);
        } else {
            leaves.insert(part.clone());
        }
    }
}

/// Whether a whole's opening cuts a part's material.
#[derive(Debug, PartialEq)]
enum Cut {
    /// Shown to reach into the part's material beyond the touching depth.
    Cuts,
    /// Shown to touch it at most.
    Clear,
    /// The part lies wholly within the opening.
    Inside,
    /// Neither, with why.
    Undecided(String),
}

/// Whether `opening`'s void cuts `part`'s material deeper than
/// [`TOUCHING_DEPTH`].
///
/// Apart beyond both deviations is [`Cut::Clear`]. The bodies are decided
/// cell by cell of the opening ([`OpeningCell`], [`cell_cut`]):
/// each connected piece of its mesh is one convex cell when it is convex
/// (an extruded rectangle, as exporters write most openings), one prism
/// per cap triangle when it is an extrusion of any other profile, and
/// otherwise the cells its own planes split its box into (a rebated
/// window written as one Brep, #316), with the convex cell holding it to
/// decide it clear where one of those cannot; a piece too complex to split
/// is only bounded by that cell. What that leaves open is read from the
/// certified volume the two share ([`shared_volume_cut`]). Anything still
/// open is undecided, never a guess either way, and the opening is then
/// subtracted ([`WholeOpenings::decide_opening`]).
fn cuts(
    part: &ObjectId,
    body: &Body,
    opening: &ObjectId,
    void: &axiolid_mesh::TriMesh,
    fit: Fit,
) -> Cut {
    let deviation = |fit: Fit| match fit {
        Fit::Exact => 0.0,
        Fit::Within(deviation) => deviation,
    };
    let slack = deviation(body.fit) + deviation(fit);
    if let (Some(first), Some(second)) = (mesh_box(&body.mesh), mesh_box(void))
        && (0..3).any(|axis| {
            first.0[axis] - second.1[axis] > slack + ON_SURFACE
                || second.0[axis] - first.1[axis] > slack + ON_SURFACE
        })
    {
        return Cut::Clear;
    }
    let mut open = false;
    for (cells, hull) in OpeningCell::pieces(void) {
        // A sheet of an opening may reach through the whole part: known only
        // within a deviation it is left to the subtraction, not passed over.
        let mut piece_open =
            slack > 0.0 && cells.iter().all(|cell| cell.thinner_than(TOUCHING_DEPTH));
        for cell in &cells {
            match cell_cut(&body.mesh, cell, slack) {
                Some(Cut::Clear) => {}
                Some(decided) => return decided,
                None => piece_open = true,
            }
        }
        if piece_open
            && let Some(hull) = hull
            && cell_cut(&body.mesh, &hull, slack) == Some(Cut::Clear)
            && !(slack > 0.0 && hull.thinner_than(TOUCHING_DEPTH))
        {
            piece_open = false;
        }
        open |= piece_open;
    }
    if !open {
        return Cut::Clear;
    }
    shared_volume_cut(part, body, opening, void, fit)
}

/// A convex region of an opening, as the half-spaces bounding it.
#[derive(Debug)]
struct OpeningCell {
    /// Outward unit normals and offsets: `n · x <= d` inside.
    planes: Vec<([f64; 3], f64)>,
    /// Whether the cell lies within the opening; otherwise it only holds
    /// a piece of it.
    within: bool,
    /// A point inside: the mean of the corners it was built from.
    centre: [f64; 3],
    /// The corners it was built from, which span its width along each of
    /// its planes.
    corners: Vec<[f64; 3]>,
}

impl OpeningCell {
    /// The cells of every connected piece of `mesh`.
    #[cfg(test)]
    fn all(mesh: &axiolid_mesh::TriMesh) -> Vec<Self> {
        Self::pieces(mesh)
            .into_iter()
            .flat_map(|(cells, _)| cells)
            .collect()
    }

    /// The cells of every connected piece of `mesh` (triangles joined by
    /// shared indices), each with the convex cell holding it where its
    /// cells are those of its planes ([`Self::piece`]).
    fn pieces(mesh: &axiolid_mesh::TriMesh) -> Vec<(Vec<Self>, Option<Self>)> {
        let count = mesh.positions.len();
        let mut parent: Vec<usize> = (0..count).collect();
        let triangles: Vec<[usize; 3]> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|corners| [corners[0], corners[1], corners[2]].map(|corner| corner as usize))
            .filter(|corners| corners.iter().all(|corner| *corner < count))
            .collect();
        for corners in &triangles {
            for other in &corners[1..] {
                let (a, b) = (
                    union_root(&mut parent, corners[0]),
                    union_root(&mut parent, *other),
                );
                parent[a] = b;
            }
        }
        let mut pieces: BTreeMap<usize, Vec<[usize; 3]>> = BTreeMap::new();
        for corners in triangles {
            let key = union_root(&mut parent, corners[0]);
            pieces.entry(key).or_default().push(corners);
        }
        let points: Vec<[f64; 3]> = mesh.positions.iter().map(|p| [p.x, p.y, p.z]).collect();
        pieces
            .into_values()
            .map(|triangles| Self::piece(&points, &triangles))
            .collect()
    }

    /// The cells of one closed piece, and for a piece split into the
    /// cells of its planes ([`Self::arrangement`]) the convex cell holding
    /// it besides, which may still decide it clear where one of those
    /// cells cannot.
    fn piece(points: &[[f64; 3]], triangles: &[[usize; 3]]) -> (Vec<Self>, Option<Self>) {
        let corners: Vec<[f64; 3]> = triangles
            .iter()
            .flatten()
            .copied()
            .collect::<BTreeSet<usize>>()
            .into_iter()
            .map(|index| points[index])
            .collect();
        // About a corner of the piece, so site coordinates do not flip the
        // sign that orients its planes (#452).
        let origin = triangles.first().map_or([0.0; 3], |[a, _, _]| points[*a]);
        let volume: f64 = triangles
            .iter()
            .map(|corners| {
                let [a, b, c] = corners.map(|index| sub(points[index], origin));
                dot(a, cross(b, c))
            })
            .sum();
        let sign = volume.signum();
        let planes: Vec<([f64; 3], f64)> = triangles
            .iter()
            .filter_map(|[a, b, c]| {
                let normal = cross(sub(points[*b], points[*a]), sub(points[*c], points[*a]));
                let length = dot(normal, normal).sqrt();
                (length > MIN_FACE_AREA && volume != 0.0).then(|| {
                    let unit = normal.map(|value| sign * value / length);
                    (unit, dot(unit, points[*a]))
                })
            })
            .collect();
        let slack = CONVEX_SLACK + rounding(&corners);
        let convex = !planes.is_empty()
            && planes.iter().all(|(normal, offset)| {
                corners
                    .iter()
                    .all(|corner| dot(*normal, *corner) - offset <= slack)
            });
        if convex {
            let cell = Self {
                centre: mean(&corners),
                planes,
                within: true,
                corners,
            };
            return (vec![cell], None);
        }
        if let Some(prisms) = Self::prisms(points, triangles, &planes, &corners, slack) {
            return (prisms, None);
        }
        let hull = Self::hull(&planes, corners);
        match Self::arrangement(points, triangles, &planes, &hull.corners, sign, slack) {
            Some(cells) => (cells, Some(hull)),
            None => (vec![hull], None),
        }
    }

    /// The convex cell holding a piece: bounded by the slabs its own faces
    /// and the axes span.
    fn hull(planes: &[([f64; 3], f64)], corners: Vec<[f64; 3]>) -> Self {
        let mut normals: Vec<[f64; 3]> = planes.iter().map(|(normal, _)| *normal).collect();
        normals.extend([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        let mut bounds = Vec::with_capacity(2 * normals.len());
        for normal in normals {
            let (low, high) =
                corners
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), corner| {
                        let value = dot(normal, *corner);
                        (low.min(value), high.max(value))
                    });
            bounds.push((normal, high));
            bounds.push((normal.map(|value| -value), -low));
        }
        Self {
            planes: bounds,
            within: false,
            centre: mean(&corners),
            corners,
        }
    }

    /// The prisms of a piece extruded from a profile of any shape: its
    /// corners lie on two parallel planes, each on the first one moved by
    /// one extrusion vector onto the second, and each cap triangle on the
    /// first plane sweeps one convex prism. `None` for anything else.
    fn prisms(
        points: &[[f64; 3]],
        triangles: &[[usize; 3]],
        planes: &[([f64; 3], f64)],
        corners: &[[f64; 3]],
        slack: f64,
    ) -> Option<Vec<Self>> {
        for (normal, _) in planes {
            let values: Vec<f64> = corners.iter().map(|corner| dot(*normal, *corner)).collect();
            let low = values.iter().copied().fold(f64::INFINITY, f64::min);
            let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if high - low <= slack
                || values
                    .iter()
                    .any(|value| value - low > slack && high - value > slack)
            {
                continue;
            }
            let on = |point: [f64; 3], level: f64| (dot(*normal, point) - level).abs() <= slack;
            let bottom: Vec<[f64; 3]> = corners
                .iter()
                .copied()
                .filter(|corner| on(*corner, low))
                .collect();
            let top: Vec<[f64; 3]> = corners
                .iter()
                .copied()
                .filter(|corner| on(*corner, high))
                .collect();
            if bottom.len() != top.len() || bottom.len() < 3 {
                continue;
            }
            let near =
                |a: [f64; 3], b: [f64; 3]| (0..3).all(|axis| (a[axis] - b[axis]).abs() <= slack);
            let Some(vector) = top.iter().map(|end| sub(*end, bottom[0])).find(|vector| {
                bottom.iter().all(|start| {
                    let moved = std::array::from_fn(|axis| start[axis] + vector[axis]);
                    top.iter().any(|end| near(moved, *end))
                })
            }) else {
                continue;
            };
            let mut prisms = Vec::new();
            for [a, b, c] in triangles {
                let cap = [points[*a], points[*b], points[*c]];
                if !cap.iter().all(|corner| on(*corner, low)) {
                    continue;
                }
                if let Some(prism) = Self::prism(cap, vector) {
                    prisms.push(prism);
                }
            }
            if !prisms.is_empty() {
                return Some(prisms);
            }
        }
        None
    }

    /// The convex cells of a piece of any other shape (a stepped opening
    /// with a rebate, written as one faceted Brep): its box split by every
    /// plane its faces lie on. No cell of that arrangement meets a face
    /// inside, so each lies wholly within the piece or wholly outside it,
    /// as the winding number of its centre tells (`orientation`, the sign
    /// of the piece's volume, inside); the cells within it are the piece.
    /// `None` when the piece states no plane, too many planes or its box
    /// too many cells, or a cell's centre does not tell: a winding number
    /// off a whole one, or any but none and one, as a piece crossing
    /// itself has.
    fn arrangement(
        points: &[[f64; 3]],
        triangles: &[[usize; 3]],
        planes: &[([f64; 3], f64)],
        corners: &[[f64; 3]],
        orientation: f64,
        slack: f64,
    ) -> Option<Vec<Self>> {
        if planes.is_empty() {
            return None;
        }
        let mut distinct: Vec<([f64; 3], f64)> = Vec::new();
        for (normal, offset) in planes {
            // One orientation per plane: its largest component positive.
            let largest = normal.iter().copied().fold(0.0_f64, |largest, value| {
                if value.abs() > largest.abs() {
                    value
                } else {
                    largest
                }
            });
            let sign = largest.signum();
            let (normal, offset) = (normal.map(|value| sign * value), sign * offset);
            let same = |(other, at): &([f64; 3], f64)| {
                (0..3).all(|axis| (other[axis] - normal[axis]).abs() <= CONVEX_SLACK)
                    && (at - offset).abs() <= slack
            };
            if !distinct.iter().any(same) {
                distinct.push((normal, offset));
            }
        }
        if distinct.len() > MAX_CELL_PLANES {
            return None;
        }
        let (low, high) = corners.iter().fold(
            ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
            |(low, high), corner| {
                (
                    std::array::from_fn(|axis| low[axis].min(corner[axis])),
                    std::array::from_fn(|axis| high[axis].max(corner[axis])),
                )
            },
        );
        let mut cells = vec![Polytope::cuboid(low, high)];
        for (normal, offset) in distinct {
            let mut split = Vec::with_capacity(cells.len());
            for cell in cells {
                match cell.split(normal, offset, slack) {
                    Some((below, above)) => split.extend([below, above]),
                    None => split.push(cell),
                }
            }
            if split.len() > MAX_CELLS {
                return None;
            }
            cells = split;
        }
        let mut within = Vec::new();
        for cell in cells {
            let corners = cell.corners();
            let centre = mean(&corners);
            let winding = orientation
                * winding(
                    triangles
                        .iter()
                        .map(|[a, b, c]| [points[*a], points[*b], points[*c]]),
                    centre,
                );
            let inside = (winding - 1.0).abs() <= 0.1;
            if !inside && winding.abs() > 0.1 {
                return None;
            }
            if inside {
                within.push(Self {
                    planes: cell.faces.iter().map(|(plane, _)| *plane).collect(),
                    within: true,
                    centre,
                    corners,
                });
            }
        }
        (!within.is_empty()).then_some(within)
    }

    /// The triangle `cap` swept by `vector`; `None` when it bounds no
    /// volume.
    fn prism(cap: [[f64; 3]; 3], vector: [f64; 3]) -> Option<Self> {
        let unit = |normal: [f64; 3]| {
            let length = dot(normal, normal).sqrt();
            (length > MIN_FACE_AREA).then(|| normal.map(|value| value / length))
        };
        let [a, b, c] = cap;
        let mut base = unit(cross(sub(b, a), sub(c, a)))?;
        if dot(base, vector) > 0.0 {
            base = base.map(|value| -value);
        }
        if dot(base, vector).abs() <= MIN_FACE_AREA {
            return None;
        }
        let top = std::array::from_fn(|axis| a[axis] + vector[axis]);
        let mut planes = vec![
            (base, dot(base, a)),
            (base.map(|value| -value), -dot(base, top)),
        ];
        for (start, end, other) in [(a, b, c), (b, c, a), (c, a, b)] {
            let mut side = unit(cross(sub(end, start), vector))?;
            if dot(side, sub(other, start)) > 0.0 {
                side = side.map(|value| -value);
            }
            planes.push((side, dot(side, start)));
        }
        let centre =
            std::array::from_fn(|axis| (a[axis] + b[axis] + c[axis]) / 3.0 + 0.5 * vector[axis]);
        let shifted = |point: [f64; 3]| std::array::from_fn(|axis| point[axis] + vector[axis]);
        Some(Self {
            planes,
            within: true,
            centre,
            corners: vec![a, b, c, shifted(a), shifted(b), shifted(c)],
        })
    }

    /// How deep `point` lies inside the cell's planes; negative outside.
    fn depth(&self, point: [f64; 3]) -> f64 {
        self.planes
            .iter()
            .map(|(normal, offset)| offset - dot(*normal, point))
            .fold(f64::INFINITY, f64::min)
    }

    /// Whether the cell's core (its planes moved in by `depth`) holds no
    /// ball: the cell is no wider than `2 depth` across one of its planes,
    /// and a ball inside it is no wider than the cell.
    fn thinner_than(&self, depth: f64) -> bool {
        self.planes.iter().any(|(normal, offset)| {
            self.corners
                .iter()
                .map(|corner| offset - dot(*normal, *corner))
                .fold(0.0_f64, f64::max)
                <= 2.0 * depth
        })
    }

    /// Whether some point of the triangle lies at least `depth` inside
    /// the planes: the triangle clipped by each plane moved in by it.
    fn reached(&self, triangle: [[f64; 3]; 3], depth: f64) -> bool {
        let mut polygon: Vec<[f64; 3]> = triangle.to_vec();
        for (normal, offset) in &self.planes {
            let limit = offset - depth;
            let mut kept = Vec::with_capacity(polygon.len() + 1);
            for (index, point) in polygon.iter().enumerate() {
                let next = polygon[(index + 1) % polygon.len()];
                let (here, there) = (dot(*normal, *point) - limit, dot(*normal, next) - limit);
                if here <= 0.0 {
                    kept.push(*point);
                }
                if (here < 0.0 && there > 0.0) || (here > 0.0 && there < 0.0) {
                    let t = here / (here - there);
                    kept.push(std::array::from_fn(|axis| {
                        point[axis] + t * (next[axis] - point[axis])
                    }));
                }
            }
            if kept.is_empty() {
                return false;
            }
            polygon = kept;
        }
        true
    }
}

/// A piece of an opening states no more planes than this, and its box
/// holds no more cells, for [`OpeningCell::arrangement`] to split it.
const MAX_CELL_PLANES: usize = 64;
const MAX_CELLS: usize = 4096;

/// A plane as its outward unit normal and offset: `n · x <= d` inside.
type Plane = ([f64; 3], f64);

/// A convex polytope, as its faces: each the plane it lies on and its
/// corners in order.
#[derive(Debug, Clone)]
struct Polytope {
    faces: Vec<(Plane, Vec<[f64; 3]>)>,
}

impl Polytope {
    /// The box from `low` to `high`.
    fn cuboid(low: [f64; 3], high: [f64; 3]) -> Self {
        let mut faces = Vec::with_capacity(6);
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for (sign, level) in [(-1.0, low[axis]), (1.0, high[axis])] {
                let corner = |a: f64, b: f64| {
                    let mut point = [0.0; 3];
                    point[axis] = level;
                    point[u] = a;
                    point[v] = b;
                    point
                };
                let mut normal = [0.0; 3];
                normal[axis] = sign;
                faces.push((
                    (normal, sign * level),
                    vec![
                        corner(low[u], low[v]),
                        corner(high[u], low[v]),
                        corner(high[u], high[v]),
                        corner(low[u], high[v]),
                    ],
                ));
            }
        }
        Self { faces }
    }

    /// Its distinct corners.
    fn corners(&self) -> Vec<[f64; 3]> {
        let mut corners: Vec<[f64; 3]> = Vec::new();
        for point in self.faces.iter().flat_map(|(_, polygon)| polygon) {
            if !corners.contains(point) {
                corners.push(*point);
            }
        }
        corners
    }

    /// The two parts the plane `n · x = d` splits it into, below and
    /// above; `None` when its corners do not reach beyond `slack` on both
    /// sides, or the cut states no face.
    fn split(&self, normal: [f64; 3], offset: f64, slack: f64) -> Option<(Self, Self)> {
        let side = |point: &[f64; 3]| {
            let distance = dot(normal, *point) - offset;
            if distance > slack {
                1
            } else if distance < -slack {
                -1
            } else {
                0
            }
        };
        let corners = self.corners();
        if !corners.iter().any(|corner| side(corner) < 0)
            || !corners.iter().any(|corner| side(corner) > 0)
        {
            return None;
        }
        let mut cap: Vec<[f64; 3]> = corners
            .iter()
            .copied()
            .filter(|corner| side(corner) == 0)
            .collect();
        let (mut below, mut above) = (Vec::new(), Vec::new());
        for (plane, polygon) in &self.faces {
            let (mut low, mut high) = (Vec::new(), Vec::new());
            for (index, point) in polygon.iter().enumerate() {
                let next = polygon[(index + 1) % polygon.len()];
                let (here, there) = (side(point), side(&next));
                if here <= 0 {
                    low.push(*point);
                }
                if here >= 0 {
                    high.push(*point);
                }
                if here * there < 0 {
                    let (from, to) = (dot(normal, *point) - offset, dot(normal, next) - offset);
                    let t = from / (from - to);
                    let crossing =
                        std::array::from_fn(|axis| point[axis] + t * (next[axis] - point[axis]));
                    low.push(crossing);
                    high.push(crossing);
                    if !cap.contains(&crossing) {
                        cap.push(crossing);
                    }
                }
            }
            if low.len() >= 3 {
                below.push((*plane, low));
            }
            if high.len() >= 3 {
                above.push((*plane, high));
            }
        }
        if cap.len() < 3 {
            return None;
        }
        // The cut face's corners in order about their mean.
        let centre = mean(&cap);
        let helper = if normal[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u = cross(normal, helper);
        let v = cross(normal, u);
        let angle = |point: &[f64; 3]| {
            let from = sub(*point, centre);
            dot(from, v).atan2(dot(from, u))
        };
        cap.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
        below.push(((normal, offset), cap.clone()));
        above.push(((normal.map(|value| -value), -offset), cap));
        Some((Self { faces: below }, Self { faces: above }))
    }
}

/// The mean of some points.
fn mean(points: &[[f64; 3]]) -> [f64; 3] {
    let count = points.iter().fold(0.0, |count, _| count + 1.0);
    std::array::from_fn(|axis| points.iter().map(|point| point[axis]).sum::<f64>() / count)
}

/// The rounding of a plane's offset at the coordinates of `points`.
fn rounding(points: &[[f64; 3]]) -> f64 {
    64.0 * f64::EPSILON
        * points
            .iter()
            .flatten()
            .fold(1.0_f64, |largest, value| largest.max(value.abs()))
}

/// The representative of `at` in a union-find forest, halving the path.
fn union_root(parent: &mut [usize], mut at: usize) -> usize {
    while parent[at] != at {
        parent[at] = parent[parent[at]];
        at = parent[at];
    }
    at
}

/// Planes of an opening piece whose corners lie off them by less than this,
/// in metres, still bound a convex piece.
const CONVEX_SLACK: f64 = 1e-9;

/// Twice the area, in square metres, below which a face of an opening
/// piece states no plane: its normal is rounding.
const MIN_FACE_AREA: f64 = 1e-12;

/// How deep, in metres, an opening may reach into a part and still only
/// touch it: the coordinate precision IFC exporters state for their
/// models (`IfcGeometricRepresentationContext.Precision`, commonly 1e-5),
/// within which a hole a part already carries and the opening that made it
/// are written apart.
const TOUCHING_DEPTH: f64 = 1e-5;

/// Whether one cell of an opening cuts a part deeper than
/// [`TOUCHING_DEPTH`]; `None` where this cannot tell. The part's true
/// surface and the opening's lie within `slack` of their meshes together.
///
/// The cell's core (its planes moved in by the depth) is convex. The part
/// reaches into it with its surface, so material of the part lies in it
/// ([`Cut::Cuts`]); or its surface stays out of the core, which then lies
/// wholly inside the part ([`Cut::Cuts`]: a cavity) or wholly outside
/// ([`Cut::Clear`]), as the winding number of the core's centre tells. A
/// part all of whose corners lie in a cell's core lies within the opening
/// ([`Cut::Inside`]). For a cell that only holds a piece of the opening,
/// only a part clear of its core is decided. Material of the part left in
/// the opening is then at most `2 TOUCHING_DEPTH` thick: within the depth
/// of its faces, or of the faces between its cells.
///
/// With a slack the depths are the meshes' own (#562): a point of the true
/// part deeper than `TOUCHING_DEPTH` in the true opening has one of the mesh
/// within the slack of it, deeper than the depth less the slack in the cell,
/// so a mesh staying out of that core shows the part clear; and a point of
/// the mesh deeper than the depth and the slack together shows it cut.
/// Between the two it stays open, as everything but a cut does where the
/// slack is no less than the depth.
fn cell_cut(part: &axiolid_mesh::TriMesh, cell: &OpeningCell, slack: f64) -> Option<Cut> {
    let (clear, deep) = (TOUCHING_DEPTH - slack, TOUCHING_DEPTH + slack);
    if clear > 0.0 && cell.thinner_than(clear) {
        return Some(Cut::Clear);
    }
    if cell.within
        && !part.positions.is_empty()
        && part
            .positions
            .iter()
            .all(|p| cell.depth([p.x, p.y, p.z]) > deep)
    {
        return Some(Cut::Inside);
    }
    let point = |index: u32| {
        let p = part.positions[index as usize];
        [p.x, p.y, p.z]
    };
    let reached = |depth: f64| {
        part.indices.as_chunks::<3>().0.iter().any(|corners| {
            cell.reached(
                [point(corners[0]), point(corners[1]), point(corners[2])],
                depth,
            )
        })
    };
    if reached(deep) {
        return cell.within.then_some(Cut::Cuts);
    }
    if slack > 0.0 && (clear <= 0.0 || reached(clear)) {
        return None;
    }
    if cell.depth(cell.centre) <= deep {
        return None;
    }
    let winding = winding_number(part, cell.centre);
    let whole = winding.round();
    if (winding - whole).abs() > 0.1 {
        return None;
    }
    if whole == 0.0 {
        Some(Cut::Clear)
    } else {
        cell.within.then_some(Cut::Cuts)
    }
}

/// The generalized winding number of a closed mesh about `point`, by the
/// solid angle of each triangle (Van Oosterom and Strackee).
fn winding_number(mesh: &axiolid_mesh::TriMesh, point: [f64; 3]) -> f64 {
    let corner = |index: u32| {
        let p = mesh.positions[index as usize];
        [p.x, p.y, p.z]
    };
    winding(
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|corners| [corner(corners[0]), corner(corners[1]), corner(corners[2])]),
        point,
    )
}

/// The generalized winding number of closed triangles about `point`.
fn winding(triangles: impl Iterator<Item = [[f64; 3]; 3]>, point: [f64; 3]) -> f64 {
    let angle: f64 = triangles
        .map(|triangle| {
            let [a, b, c] = triangle.map(|corner| sub(corner, point));
            let (la, lb, lc) = (dot(a, a).sqrt(), dot(b, b).sqrt(), dot(c, c).sqrt());
            let numerator = dot(a, cross(b, c));
            let denominator = la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb;
            2.0 * numerator.atan2(denominator)
        })
        .sum();
    angle / (4.0 * std::f64::consts::PI)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Whether `opening`'s void cuts `part`'s body by the volume they share,
/// as the proximity service certifies it: the part inside the opening is
/// [`Cut::Inside`]; the opening inside the part, or a shared volume beyond
/// a layer [`TOUCHING_DEPTH`] thick over the opening's faces where the two
/// can meet ([`contact_area`]), is [`Cut::Cuts`]: material of the part
/// within that depth of the opening's faces fills no more, so some of it
/// lies deeper (#316). Apart, or a shared volume within the rounding of
/// bodies that only touch (`TOUCHING_VOLUME`), is [`Cut::Clear`]; anything
/// between is undecided. A volume never shows that nothing reaches deeper
/// than the depth, so clear stays at rounding: a layer over the faces would
/// pass centimetres of material reaching into a small patch. A penetration
/// witness is no proof here: a point on a face an opening shares with a
/// hole already cut reads deep.
fn shared_volume_cut(
    part: &ObjectId,
    body: &Body,
    opening: &ObjectId,
    void: &axiolid_mesh::TriMesh,
    fit: Fit,
) -> Cut {
    let register =
        |geometry: AxiolidGeometry, id: &ObjectId, mesh: &axiolid_mesh::TriMesh, fit| match fit {
            Fit::Exact => geometry.with_mesh(id.clone(), mesh.clone()),
            Fit::Within(deviation) => {
                geometry.with_tessellated_mesh(id.clone(), mesh.clone(), deviation)
            }
        };
    let probe = register(
        register(AxiolidGeometry::new(), part, &body.mesh, body.fit),
        opening,
        void,
        fit,
    );
    let measured = match ProximityRequest::try_new(part.clone(), opening.clone())
        .and_then(|request| AxiolidProximityService::new(probe).measure_proximity(&request))
    {
        Ok(measured) => measured,
        Err(error) => {
            return Cut::Undecided(message!(
                "they cannot be measured: {error}",
                error = axioval_ir::wording::debugged(&error)
            ));
        }
    };
    match measured.containment() {
        Some(BodyContainment::SubjectInsideCounterpart) => return Cut::Inside,
        // The opening, an item of it, or an item of the part in the opening:
        // some of the part's material fills the opening, not all of it.
        Some(
            BodyContainment::CounterpartInsideSubject
            | BodyContainment::SubjectPartInsideCounterpart
            | BodyContainment::CounterpartPartInsideSubject,
        ) => return Cut::Cuts,
        None => {}
    }
    if measured.separation_interval_metres().0 > ON_SURFACE {
        return Cut::Clear;
    }
    let deviation = |fit: Fit| match fit {
        Fit::Exact => 0.0,
        Fit::Within(deviation) => deviation,
    };
    let area = body_box(body).map_or(0.0, |(min, max)| {
        let grow = TOUCHING_DEPTH + deviation(fit) + ON_SURFACE;
        contact_area(
            void,
            (min.map(|value| value - grow), max.map(|value| value + grow)),
        )
    });
    let layer = TOUCHING_VOLUME.max(area * TOUCHING_DEPTH);
    match measured.intersection_volume() {
        Some(volume) if volume.shared().lower_cubic_metres() > layer => Cut::Cuts,
        Some(volume) if volume.shared().upper_cubic_metres() <= TOUCHING_VOLUME => Cut::Clear,
        Some(volume) => Cut::Undecided(message!(
            "they meet, and the volume they share, {lower_cubic_metres} to {upper_cubic_metres} m³, is neither within the rounding of bodies that only touch, {TOUCHING_VOLUME} m³, nor beyond {layer} m³, a layer 10 µm thick over the {area} m² of the opening's faces where they can meet",
            lower_cubic_metres = format!("{:.3e}", volume.shared().lower_cubic_metres()),
            upper_cubic_metres = format!("{:.3e}", volume.shared().upper_cubic_metres()),
            TOUCHING_VOLUME = format!("{:.0e}", TOUCHING_VOLUME),
            layer = format!("{:.3e}", layer),
            area = format!("{:.3e}", area)
        )),
        None => Cut::Undecided("they meet, and the volume they share cannot be measured".into()),
    }
}

/// The area, in square metres, of `mesh`'s triangles inside the box
/// `(min, max)`: each clipped by the box's six planes.
fn contact_area(mesh: &axiolid_mesh::TriMesh, (min, max): Extent) -> f64 {
    let point = |index: u32| {
        let p = mesh.positions[index as usize];
        [p.x, p.y, p.z]
    };
    let mut area = 0.0;
    for corners in mesh.indices.as_chunks::<3>().0 {
        let mut polygon = vec![point(corners[0]), point(corners[1]), point(corners[2])];
        for axis in 0..3 {
            for (sign, level) in [(-1.0, min[axis]), (1.0, max[axis])] {
                // Keep `sign * x[axis] <= sign * level`.
                let outside = |p: &[f64; 3]| sign * (p[axis] - level);
                let mut kept = Vec::with_capacity(polygon.len() + 1);
                for (index, here) in polygon.iter().enumerate() {
                    let next = polygon[(index + 1) % polygon.len()];
                    let (from, to) = (outside(here), outside(&next));
                    if from <= 0.0 {
                        kept.push(*here);
                    }
                    if (from < 0.0 && to > 0.0) || (from > 0.0 && to < 0.0) {
                        let t = from / (from - to);
                        kept.push(std::array::from_fn(|axis| {
                            here[axis] + t * (next[axis] - here[axis])
                        }));
                    }
                }
                polygon = kept;
                if polygon.len() < 3 {
                    break;
                }
            }
            if polygon.len() < 3 {
                break;
            }
        }
        if polygon.len() < 3 {
            continue;
        }
        let normal = polygon[1..]
            .windows(2)
            .map(|pair| cross(sub(pair[0], polygon[0]), sub(pair[1], polygon[0])))
            .fold([0.0; 3], |sum, part| {
                std::array::from_fn(|axis| sum[axis] + part[axis])
            });
        area += dot(normal, normal).sqrt() / 2.0;
    }
    area
}

/// A mesh's box; `None` for an empty one.
fn mesh_box(mesh: &axiolid_mesh::TriMesh) -> Option<Extent> {
    let mut points = mesh.positions.iter();
    let first = points.next()?;
    let start = ([first.x, first.y, first.z], [first.x, first.y, first.z]);
    Some(points.fold(start, |(min, max), point| {
        let point = [point.x, point.y, point.z];
        (
            std::array::from_fn(|axis| min[axis].min(point[axis])),
            std::array::from_fn(|axis| max[axis].max(point[axis])),
        )
    }))
}

/// The box a body's true shape lies within: its mesh's, grown by its chord
/// deviation. Cutting only takes material away, so it bounds the body cut
/// too.
fn body_box(body: &Body) -> Option<Extent> {
    let (min, max) = mesh_box(&body.mesh)?;
    let grow = match body.fit {
        Fit::Exact => 0.0,
        Fit::Within(deviation) => deviation,
    };
    Some((min.map(|value| value - grow), max.map(|value| value + grow)))
}

/// Whether `opening` is an `IfcOpeningElement` (or `IfcOpeningStandardCase`)
/// whose representations are all, and only, `Reference`: the reading
/// `ifc-geometry` takes an opening as applied by (openbimrs/ifc#351), read
/// here for a whole, which lowering never sees as a host. Anything
/// unreadable is no such statement.
fn reference_only(model: &Model, opening: EntityId) -> bool {
    let Some(entity) = model.get(opening) else {
        return false;
    };
    if !(entity.type_name.eq_ignore_ascii_case("IFCOPENINGELEMENT")
        || entity
            .type_name
            .eq_ignore_ascii_case("IFCOPENINGSTANDARDCASE"))
    {
        return false;
    }
    let Some(shape) = ifc_geometry::Slots::new(opening, entity).opt_ref(PRODUCT_REPRESENTATION)
    else {
        return false;
    };
    let Some(representations) = model.get(shape).and_then(|entity| {
        ifc_geometry::ProductShape::new(shape, entity)
            .representations()
            .ok()
    }) else {
        return false;
    };
    !representations.is_empty()
        && representations.into_iter().all(|id| {
            model.get(id).is_some_and(|entity| {
                ifc_geometry::Representation::new(id, entity)
                    .identifier()
                    .as_deref()
                    == Some("Reference")
            })
        })
}

/// Every product left unmeasured for a fact about the model data, once
/// each, as an integrity warning: no shape representation (and no parts),
/// a face whose boundary crosses or runs back along itself, openings that
/// remove the whole body, or geometry invalid as written; every whole in
/// `wholes`, unmeasured only through parts unmeasured for such a fact,
/// with its part's code; then every measured product in `open_surfaces`,
/// whose authored faces leave edges bounding one face only.
fn model_data_notes(
    unmeasured: &[(ObjectId, String)],
    wholes: &ModelDataWholes,
    open_surfaces: &[(ObjectId, usize)],
    snapshots: &[SourceSnapshot],
    kinds: &BTreeMap<ObjectId, String>,
) -> Vec<ModelData> {
    let fingerprint = |id: &ObjectId| {
        snapshots
            .iter()
            .find(|snapshot| *snapshot.source() == id.source)
            .map_or("", SourceSnapshot::fingerprint)
            .to_owned()
    };
    let kind = |id: &ObjectId| kinds.get(id).map_or("", String::as_str).to_owned();
    let open = open_surfaces.iter().map(|(id, edges)| {
        let (fingerprint, kind, local) = (fingerprint(id), kind(id), &id.local_id);
        let edges = if *edges == 1 {
            "an edge that bounds".to_owned()
        } else {
            message!("{edges} edges that bound", edges)
        };
        ModelData {
            code: OPEN_SURFACE,
            message: message!("{local} {kind} has faces that, as authored, leave {edges} one face only, so its body is an open surface with no inside; measurements that need one are not evaluated", local, kind, edges),
            locator: format!("ifc:{fingerprint}:open-surface:{local}"),
        }
    });
    unmeasured
        .iter()
        .filter_map(|(id, reason)| {
            let (fingerprint, kind) = (fingerprint(id), kind(id));
            let local = &id.local_id;
            if let Some((code, part)) = wholes.get(id) {
                let part_kind = kinds.get(part).map_or("", String::as_str);
                return Some(ModelData {
                    code,
                    message: message!("{local} {kind} has no body of its own, and its part {part} {part_kind} is unmeasured for its model data ({code}); every measurement of it is not evaluated", local, kind, part = part.local_id, part_kind, code),
                    locator: format!("ifc:{fingerprint}:{}:{local}", model_data_detail(code)),
                });
            }
            let code = model_data_code(reason)?;
            let message = match code {
                NO_SHAPE_REPRESENTATION => message!("{local} {kind} has no shape representation and no parts; every measurement of it is not evaluated", local, kind),
                VOIDED_BODY => message!("{local} {kind} has openings that remove its whole body; every measurement of it is not evaluated", local, kind),
                SELF_INTERSECTING_FACE => message!("{local} {kind} has a face whose boundary {reason}, so it bounds no region; every measurement of it is not evaluated", local, kind, reason = self_intersecting_face(reason)?),
                _ => {
                    let (entity, detail) = invalid_geometry(reason)?;
                    message!("{local} {kind} has geometry that cannot exist as written ({entity} is geometrically invalid: {detail}); every measurement of it is not evaluated", local, kind, entity, detail)
                }
            };
            Some(ModelData {
                code,
                message,
                locator: format!("ifc:{fingerprint}:{}:{local}", model_data_detail(code)),
            })
        })
        .chain(open)
        .collect()
}

/// What is wrong with a face's boundary, when `reason` is the mesh
/// compiler refusing to triangulate a face because one of its rings, as
/// written, crosses itself or runs back along itself (#298).
///
/// The compiler's ring checks are exact on the face's projection onto its
/// plane. On the corpus behind #298 every such crossing lies at least
/// 10 um inside the other edge, far above rounding, or follows from a
/// boundary that runs back along itself. A hole joined to the outer
/// boundary by a seam traversed both ways is not read as model data: it
/// bounds a region, triangulated on surface paths since axiolid-construct
/// 0.3.16 and refused by its own name in an extruded profile
/// (axiolid/kernel#270). Neither is a ring refused for other reasons.
fn self_intersecting_face(reason: &str) -> Option<&'static str> {
    let refusal = reason.strip_prefix("mesh compilation refused: invalid geometry input: ")?;
    let (face, ring) = refusal.split_once(" cannot be triangulated: ")?;
    if face != "planar face" && !face.starts_with("authored polygon face ") {
        return None;
    }
    let ring = ring
        .strip_prefix("its rings do not bound a region: ")
        .unwrap_or(ring);
    let defect = if let Some(defect) = ring.strip_prefix("profile outer ring ") {
        defect
    } else {
        let (hole, defect) = ring.strip_prefix("profile hole ")?.split_once(' ')?;
        hole.parse::<usize>().ok()?;
        defect
    };
    if defect == "intersects itself" {
        return Some("crosses itself");
    }
    let vertex = defect.strip_prefix("folds back on itself at vertex ")?;
    vertex
        .parse::<usize>()
        .ok()
        .map(|_| "runs back along itself")
}

/// Registers the boundaries that agree with their meshes, when one of them
/// is a tessellated body's: only a tessellated pair is ever certified. Those of
/// planar bodies, `later`, are built only then.
fn with_boundaries(
    mut geometry: AxiolidGeometry,
    tessellated: Vec<(ObjectId, ExactBoundary)>,
    later: Vec<(ObjectId, prepared::Wanted)>,
    preparing: &prepared::Preparing<'_>,
    report: &mut GeometryReport,
) -> AxiolidGeometry {
    let agree = |geometry: &AxiolidGeometry, boundaries: Vec<(ObjectId, ExactBoundary)>| {
        boundaries
            .into_iter()
            .filter(|(id, boundary)| geometry.check_exact_boundary(id, boundary).is_ok())
            .collect::<Vec<_>>()
    };
    let tessellated = agree(&geometry, tessellated);
    // Each body is built as among every object, so one without a boundary
    // here has none however many are meshed (#545).
    if tessellated.is_empty() {
        // A planar body may have one, which no question asks for: a pair is
        // certified where one of the two is tessellated, and that one has none.
        let candidates = later.into_iter().map(|(id, _)| id).collect();
        return geometry.with_exact_bodies_settled(&candidates);
    }
    let built = preparing.all(&later);
    let planar = later
        .into_iter()
        .zip(built)
        .filter_map(|((id, _), built)| match built {
            Some(prepared::Prepared::Boundary(Some(boundary))) => Some((id, *boundary)),
            _ => None,
        })
        .collect();
    let planar = agree(&geometry, planar);
    let candidates = tessellated.iter().chain(&planar);
    let candidates = candidates.map(|(id, _)| id.clone()).collect();
    geometry = geometry.with_exact_bodies_settled(&candidates);
    // The construction bounds a tessellated body's extent closer than its
    // chord deviation does (a slab's top stays at the floor).
    for (id, boundary) in &tessellated {
        let (outer, inner) = boundary.extent_bounds();
        geometry = geometry.with_extent_bounds(id.clone(), outer, Some(inner));
    }
    for (id, boundary) in tessellated.into_iter().chain(planar) {
        geometry = geometry.with_exact_body(id, boundary.into_body());
        report.exact_boundaries += 1;
    }
    geometry
}

/// Registers every geometry service over `geometry`, bound to `snapshots`.
fn register(
    session: EvidenceSession,
    snapshots: &[SourceSnapshot],
    (geometry, reuse): (AxiolidGeometry, bool),
    ((space, shelves, boundaries, plan_areas), walking): (
        (
            AxiolidSpaceService,
            AxiolidLinearQuantityService,
            AxiolidBoundaryCoverageService,
            AxiolidPlanAreaService,
        ),
        AxiolidWalkingSurfaceService,
    ),
    envelope: LazyEnvelope,
    (walkability, routing): (AxiolidWalkabilityService, AxiolidMetricRoutingService),
) -> Result<EvidenceSession, Box<dyn Error + Send + Sync>> {
    let source = snapshots
        .first()
        .ok_or("geometry needs a session over at least one source")?
        .source()
        .clone();
    let bound = snapshots;
    let session = session
        .with_host_service(
            ContactServiceHandle::new(Arc::new(AxiolidContactService::new(geometry.clone()))),
            bound,
        )?
        .with_host_service(
            FreeSpaceServiceHandle::new(Arc::new(
                AxiolidFreeSpaceService::new(geometry.clone(), source.clone()).with_reuse(reuse),
            )),
            bound,
        )?
        .with_host_service(SpaceServiceHandle::new(Arc::new(space)), bound)?
        // Spaces and their declared boundaries are IFC facts.
        .with_host_service(
            BoundaryCoverageServiceHandle::new(Arc::new(boundaries)),
            bound,
        )?
        // Walking surfaces are the guard rule's selection, carried in each
        // request; the host declares none of its own.
        .with_host_service(
            GuardServiceHandle::new(Arc::new(AxiolidGuardService::new(
                geometry.clone(),
                source.clone(),
            ))),
            bound,
        )?
        // Doors and openings are the shelf rule's selection, carried in each
        // request; the bridge hands over the voids of bodiless openings.
        .with_host_service(LinearQuantityServiceHandle::new(Arc::new(shelves)), bound)?
        .with_host_service(
            // Effects continue through the voids of bodiless openings.
            PlanAreaServiceHandle::new(Arc::new(plan_areas)),
            bound,
        )?
        .with_host_service(
            PlanSpanServiceHandle::new(Arc::new(AxiolidPlanSpanService::new(
                geometry.clone(),
                source.clone(),
            ))),
            bound,
        )?
        // Counts the triangles of the meshes this bridge produced, so a
        // count follows its chord budget for curved bodies.
        .with_host_service(
            TriangleCountServiceHandle::new(Arc::new(AxiolidTriangleCountService::new(
                geometry.clone(),
            ))),
            bound,
        )?
        .with_host_service(
            VerticalExtentServiceHandle::new(Arc::new(AxiolidVerticalExtentService::new(
                geometry.clone(),
            ))),
            bound,
        )?
        // Treads, ramp runs and headroom from the same meshes; obstacles are
        // the rule's selection, carried in each request, while the floors a
        // stair in several pieces may start from are IFC facts.
        .with_host_service(WalkingSurfaceServiceHandle::new(Arc::new(walking)), bound)?
        // Eyes, targets and blockers are the visibility rule's selection,
        // carried in each request.
        .with_host_service(
            SightServiceHandle::new(Arc::new(AxiolidSightService::new(geometry.clone()))),
            bound,
        )?
        // Openings are no material: the handle measures bodies, and its
        // view measuring voids answers for an opening a rule names (#383).
        .with_host_service(
            {
                let proximity = AxiolidProximityService::new(geometry);
                let voids = proximity.measuring_voids();
                ProximityServiceHandle::new(Arc::new(proximity)).with_voids(Arc::new(voids))
            },
            bound,
        )?
        // Bounding spaces are the envelope rule's selection, carried in each
        // request; the host declares only what the model states external.
        .with_host_service(
            EnvelopeMembershipServiceHandle::new(Arc::new(envelope)),
            bound,
        )?
        // Walkable surfaces, entrances and obstacles are the walkability
        // rule's selection; metric routing's are IFC classes.
        .with_host_service(WalkabilityServiceHandle::new(Arc::new(walkability)), bound)?
        .with_host_service(MetricRoutingServiceHandle::new(Arc::new(routing)), bound)?;
    Ok(session)
}

/// Members of every group (`IfcGroup`: zones, systems), so a bodiless zone
/// has the union of its members' footprints.
///
/// Membership is `IfcRelAssignsToGroup`, read through the session's
/// relationship service over every object. A refused answer, or no service
/// at all, leaves the membership undecided: the group's footprint is then
/// unavailable, never the empty footprint of a group that groups nothing.
fn groups(
    relationships: Option<&RelationshipSelectionServiceHandle>,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
) -> Vec<(ObjectId, Result<Vec<ObjectId>, String>)> {
    let everything: Vec<ObjectId> = kinds.keys().cloned().collect();
    let members = |group: &ObjectId| -> Result<Vec<ObjectId>, String> {
        let relationships =
            relationships.ok_or("the session has no relationship service to read groups with")?;
        let query = RelationshipQuery::Related {
            relationship: SemanticRelationship::try_new("IfcRelAssignsToGroup")
                .map_err(|error| error.to_string())?,
            direction: TraversalDirection::Forward,
            follow_chain: false,
        };
        let request =
            RelationshipSelectionRequest::try_new(group.clone(), everything.clone(), query)
                .map_err(|error| error.to_string())?;
        let selection = relationships
            .select(&request)
            .map_err(|error| error.to_string())?;
        Ok(selection.candidates().to_vec())
    };
    kinds
        .keys()
        .filter(|id| is_a(id, "IfcGroup"))
        .map(|group| (group.clone(), members(group)))
        .collect()
}

/// The IFC classes whose elements close spaces off, with their subtypes: an
/// envelope space is drawn to the outer faces where they line its outline
/// (#535). Coverings and furnishings stand in rooms and close nothing.
const SEPARATING: [&str; 6] = [
    "IfcWall",
    "IfcCurtainWall",
    "IfcWindow",
    "IfcDoor",
    "IfcSlab",
    "IfcRoof",
];

/// Envelope membership declarations: what the model states external.
///
/// Which spaces bound the envelope is the envelope rule's selection, carried
/// in each request, so the bridge declares none. Each meshed object's
/// `IsExternal`, from whichever property set states it, is its declaration:
/// `true` external, `false` internal. An object without exactly one such
/// boolean stays undeclared and its rule reports not evaluated; absent is not
/// internal. A bounding space's own declaration is ignored by the adapter.
///
/// The declarations are read on the first request ([`LazyEnvelope`]): a run
/// whose rules never ask for envelope membership resolves no `IsExternal`.
fn envelope_service(
    session: &EvidenceSession,
    geometry: &AxiolidGeometry,
    source: &SourceId,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
    timings: bool,
) -> Result<LazyEnvelope, Box<dyn Error + Send + Sync>> {
    let properties = session
        .service::<PropertyResolutionServiceHandle>()
        .ok_or("the session has no property service to read declarations with")?
        .clone();
    Ok(LazyEnvelope {
        properties,
        geometry: geometry.clone(),
        source: source.clone(),
        objects: kinds.keys().cloned().collect(),
        separating: kinds
            .keys()
            .filter(|id| SEPARATING.iter().any(|class| is_a(id, class)))
            .cloned()
            .collect(),
        timings,
        declared: OnceLock::new(),
    })
}

/// The envelope membership service, its declarations read once, on the
/// first request ([`envelope_service`]).
struct LazyEnvelope {
    properties: PropertyResolutionServiceHandle,
    geometry: AxiolidGeometry,
    source: SourceId,
    objects: Vec<ObjectId>,
    /// The elements that close spaces off ([`SEPARATING`]).
    separating: Vec<ObjectId>,
    /// Whether reading the declarations prints its time (`Options::timings`).
    timings: bool,
    /// The service itself, made on the first request from the model's
    /// declarations: part of the source, not a value a check derives
    /// (#443).
    declared: OnceLock<AxiolidEnvelopeMembershipService>,
}

impl LazyEnvelope {
    /// The service with every meshed object's declaration, in one pass over
    /// the objects: the property service indexes the model's property
    /// relationships once, so each object reads only its own sets.
    fn declare(&self) -> AxiolidEnvelopeMembershipService {
        let mut clock = timings::Stopwatch::new(self.timings);
        let value = |object: &ObjectId, name: &str| -> Option<PropertyValue> {
            let request = PropertyRequest::try_new(object.clone(), None, name).ok()?;
            match self.properties.resolve(&request).ok()? {
                PropertyResolution::Present(resolved) => Some(resolved.property().value.clone()),
                PropertyResolution::Absent(_) => None,
            }
        };
        let mut service =
            AxiolidEnvelopeMembershipService::new(self.geometry.clone(), self.source.clone());
        for element in &self.separating {
            service = service.with_separating_element(element.clone());
        }
        for object in &self.objects {
            if self.geometry.mesh(object).is_none() {
                continue;
            }
            match value(object, "IsExternal") {
                Some(PropertyValue::Boolean(true)) => {
                    service = service.with_declared_external(object.clone());
                }
                Some(PropertyValue::Boolean(false)) => {
                    service = service.with_declared_internal(object.clone());
                }
                _ => {}
            }
        }
        clock.lap("geometry: envelope declarations (first request)");
        service
    }
}

impl EnvelopeMembershipService for LazyEnvelope {
    fn measure_envelope_membership(
        &self,
        request: &EnvelopeMembershipRequest,
    ) -> Result<EnvelopeMembershipEvidence, EnvelopeMembershipError> {
        self.declared
            .get_or_init(|| self.declare())
            .measure_envelope_membership(request)
    }
}

/// An opening's meshed void and how it stands for the void, or why it has
/// none.
type Void = Result<(axiolid_mesh::TriMesh, Fit), String>;

/// Relationships derived from geometry, over the model's spaces, its
/// doors, windows and openings, and its walls and slabs.
///
/// Every `IfcSpace` is a space, every `IfcDoor`, `IfcWindow` and
/// `IfcOpeningElement` an opening, and every `IfcWall` and `IfcSlab` (with
/// their subtypes) a separating element for `adjacent-across`; all are IFC
/// facts. A void that could not
/// be meshed is declared unmeasured, so the derivation refuses it rather than
/// finding no space beside it.
fn derived_service(
    geometry: &AxiolidGeometry,
    parsed: &BTreeMap<SourceId, Parsed>,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
    voids: Vec<(ObjectId, Void)>,
) -> AxiolidDerivedRelationshipService {
    let mut service = AxiolidDerivedRelationshipService::new(geometry.clone());
    for id in kinds.keys() {
        if is_a(id, "IfcSpace") {
            service = service.with_space(id.clone());
        } else if is_a(id, "IfcDoor") || is_a(id, "IfcWindow") {
            service = service.with_opening(id.clone());
        } else if is_a(id, "IfcWall") || is_a(id, "IfcSlab") {
            service = service.with_separating_element(id.clone());
        }
    }
    for (id, void) in voids {
        service = match void {
            Ok((mesh, Fit::Exact)) => service.with_opening_void(id, mesh),
            Ok((mesh, Fit::Within(deviation))) => {
                service.with_tessellated_opening_void(id, mesh, deviation)
            }
            Err(reason) => service.with_unmeasured_opening_void(id, reason),
        };
    }
    with_levels(service, parsed, kinds, is_a)
}

/// A storey's world height, or why it has none.
type Height = Result<f64, String>;

/// A storey's source and spatial parent: the storeys whose heights order
/// its band.
type Parent = (SourceId, Option<EntityId>);

/// A storey's world height, or why it has none: a placement that cannot be
/// derived, one in a source whose units do not resolve, or a tilted one.
fn storey_height(source: &Parsed, entity: EntityId) -> Height {
    source
        .linear
        .refusal(&source.model, entity)
        .map_or_else(|| Ok(()), Err)
        .and_then(|()| source.units())
        .and_then(|units| world_transform(&source.model, units, entity).map_err(|e| e.worded()))
        .and_then(|frame| {
            let up = frame.basis[2];
            if up[0].abs() > 1e-12 || up[1].abs() > 1e-12 || (up[2] - 1.0).abs() > 1e-12 {
                Err("the storey's placement is tilted".to_owned())
            } else {
                Ok(frame.origin[2])
            }
        })
}

/// Declares every `IfcBuildingStorey` a level for `spans-level`: its band
/// runs from its placement's height up to the next storey's of the same
/// parent (open above for the highest). A storey whose placement cannot be
/// read or is tilted has no band, so every request refuses. Storeys sharing
/// a height share one band (up to the next greater height), and a space that
/// may reach it refuses, as it cannot be told to which of them it belongs.
fn with_levels(
    mut service: AxiolidDerivedRelationshipService,
    parsed: &BTreeMap<SourceId, Parsed>,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
) -> AxiolidDerivedRelationshipService {
    let trees: BTreeMap<&SourceId, SpatialTree> = parsed
        .iter()
        .map(|(source, Parsed { model, .. })| (source, SpatialTree::build(model)))
        .collect();
    let mut siblings: BTreeMap<Parent, Vec<(ObjectId, Height)>> = BTreeMap::new();
    for id in kinds.keys().filter(|id| is_a(id, "IfcBuildingStorey")) {
        let (Some(entity), Some(source)) = (entity_id(id), parsed.get(&id.source)) else {
            continue;
        };
        let parent = trees
            .get(&id.source)
            .and_then(|tree| tree.node(entity))
            .and_then(|node| node.parent);
        let height = storey_height(source, entity);
        siblings
            .entry((id.source.clone(), parent))
            .or_default()
            .push((id.clone(), height));
    }
    for levels in siblings.into_values() {
        let mut heights: Vec<f64> = levels
            .iter()
            .filter_map(|(_, height)| height.as_ref().ok().copied())
            .collect();
        heights.sort_by(f64::total_cmp);
        for (level, height) in levels {
            service = match height {
                Err(reason) => service.with_unmeasured_level(level, reason),
                #[allow(clippy::float_cmp)]
                Ok(height) => {
                    // The band ends at the next *distinct* elevation, so
                    // storeys at one elevation have the same band.
                    let top = heights.iter().copied().find(|other| *other > height);
                    if heights.iter().filter(|other| **other == height).count() > 1 {
                        service.with_shared_level(
                            level,
                            height,
                            top,
                            "another storey shares its elevation",
                        )
                    } else {
                        service.with_level(level, height, top)
                    }
                }
            };
        }
    }
    service
}

/// Plan areas over `geometry`, with the exact voids of bodiless openings so
/// an effect can continue through them; any other void is unmeasured.
fn plan_area_service(
    geometry: &AxiolidGeometry,
    source: &SourceId,
    voids: &[(ObjectId, Void)],
) -> AxiolidPlanAreaService {
    voids.iter().fold(
        AxiolidPlanAreaService::new(geometry.clone(), source.clone()),
        |service, (id, void)| match void {
            Ok((mesh, Fit::Exact)) => service.with_opening_void(id.clone(), mesh.clone()),
            Ok((_, Fit::Within(_))) | Err(_) => service.with_unmeasured_opening_void(id.clone()),
        },
    )
}

/// Shelf lengths over `geometry`, with the voids of bodiless openings so a
/// shelf rule can place their clearances.
fn linear_service(
    geometry: &AxiolidGeometry,
    voids: &[(ObjectId, Void)],
) -> AxiolidLinearQuantityService {
    voids.iter().fold(
        AxiolidLinearQuantityService::new(geometry.clone()),
        |service, (id, void)| match void {
            Ok((mesh, Fit::Exact)) => service.with_opening_void(id.clone(), mesh.clone()),
            Ok((mesh, Fit::Within(deviation))) => {
                service.with_tessellated_opening_void(id.clone(), mesh.clone(), *deviation)
            }
            Err(_) => service.with_unmeasured_opening_void(id.clone()),
        },
    )
}

/// The walkability and metric-routing services over `geometry`. Every
/// `IfcSpace` is a volume walked in; any other surface a rule selects may be
/// a slab walked on (#514).
fn route_services(
    geometry: &AxiolidGeometry,
    source: &SourceId,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
    voids: &[(ObjectId, Void)],
) -> (AxiolidWalkabilityService, AxiolidMetricRoutingService) {
    (
        kinds.keys().filter(|id| is_a(id, "IfcSpace")).fold(
            walkability_service(geometry, source, voids),
            |service, id| service.with_volume(id.clone()),
        ),
        routing_service(geometry, source, kinds, is_a, voids),
    )
}

/// Walkable regions over the surfaces, entrances and obstacles each request
/// selects. The bridge only hands over the voids of opening elements, which
/// have no body of their own. IFC states no door clear width the bridge can
/// trust (a door's overall width includes its lining), so none is declared:
/// a door bounds route widths from above only.
fn walkability_service(
    geometry: &AxiolidGeometry,
    source: &SourceId,
    voids: &[(ObjectId, Void)],
) -> AxiolidWalkabilityService {
    voids.iter().fold(
        AxiolidWalkabilityService::new(geometry.clone(), source.clone()),
        |service, (id, void)| match void {
            Ok((mesh, Fit::Exact)) => service.with_opening_void(id.clone(), mesh.clone()),
            Ok((mesh, Fit::Within(_))) => {
                service.with_tessellated_opening_void(id.clone(), mesh.clone())
            }
            Err(reason) => service.with_unmeasured_opening_void(id.clone(), reason.clone()),
        },
    )
}

/// Metric routes over every `IfcSpace` as a walkable surface, every `IfcDoor`
/// and opening element as a portal, and every stair, ramp (and their flights)
/// and transport element as a vertical connector; all are IFC facts. Every
/// other body obstructs. Windows are not portals: a window filling an opening
/// obstructs it.
fn routing_service(
    geometry: &AxiolidGeometry,
    source: &SourceId,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
    voids: &[(ObjectId, Void)],
) -> AxiolidMetricRoutingService {
    let mut service = AxiolidMetricRoutingService::new(geometry.clone(), source.clone());
    for id in kinds.keys() {
        if is_a(id, "IfcSpace") {
            service = service.with_surface(id.clone());
        } else if is_a(id, "IfcDoor") {
            service = service.with_portal(id.clone());
        } else if CONNECTORS.iter().any(|connector| is_a(id, connector)) {
            service = service.with_connector(id.clone());
        }
    }
    for (id, void) in voids {
        service = match void {
            Ok((mesh, Fit::Exact)) => service.with_opening_void(id.clone(), mesh.clone()),
            Ok((mesh, Fit::Within(_))) => {
                service.with_tessellated_opening_void(id.clone(), mesh.clone())
            }
            Err(reason) => service.with_unmeasured_opening_void(id.clone(), reason.clone()),
        };
    }
    service
}

/// Entity types that join levels. Names from both IFC2X3 and IFC4.
const CONNECTORS: &[&str] = &[
    "IfcStair",
    "IfcStairFlight",
    "IfcRamp",
    "IfcRampFlight",
    "IfcTransportElement",
];

/// Facade areas, with every `IfcSpace` as the interior a face may look into.
///
/// Which objects are spaces is an IFC fact. Whether a wall is external is
/// not this bridge's to decide: the rule selects the walls it measures.
fn facade_service(
    geometry: &AxiolidGeometry,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
) -> AxiolidFacadeAreaService {
    kinds.keys().filter(|id| is_a(id, "IfcSpace")).fold(
        AxiolidFacadeAreaService::new(geometry.clone()),
        |service, id| service.with_space(id.clone()),
    )
}

/// Space-boundary coverage over every `IfcSpace` and the space boundaries
/// the model declares for it (`IfcRelSpaceBoundary` and its subtypes).
///
/// Which boundaries a space has is an IFC fact, so every declared boundary
/// is registered: with its connection surface meshed in the space body's
/// coordinates, or unmeasured with the reason, so its space is refused
/// rather than measured without it. A boundary stating no connection
/// geometry, one that is not a surface, and any surface the lowering or
/// compiler refuses are unmeasured.
fn boundary_service(
    backend: &Compiler,
    parsed: &BTreeMap<SourceId, Parsed>,
    geometry: &AxiolidGeometry,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
) -> AxiolidBoundaryCoverageService {
    let mut service = AxiolidBoundaryCoverageService::new(geometry.clone());
    for id in kinds.keys().filter(|id| is_a(id, "IfcSpace")) {
        service = service.with_space(id.clone());
    }
    for (
        source,
        Parsed {
            model,
            units,
            linear,
            ..
        },
    ) in parsed
    {
        let object = |entity: EntityId| ObjectId {
            source: source.clone(),
            local_id: entity.to_string(),
        };
        for boundary in ifc_spatial::relation::boundary::all(model) {
            let Some(space) = boundary.space.map(object).filter(|id| is_a(id, "IfcSpace")) else {
                continue;
            };
            let element = boundary
                .element
                .map(object)
                .filter(|id| kinds.contains_key(id));
            let id = object(boundary.id);
            // A source without resolvable units has no surface to mesh: the
            // boundary is unmeasured, so its space is refused.
            let surface = units.as_ref().map_err(Clone::clone).and_then(|units| {
                boundary_surface(backend, model, units, linear, &boundary, &space)
            });
            service = match surface {
                Ok((mesh, Fit::Exact)) => service.with_boundary(space, id, element, mesh),
                Ok((mesh, Fit::Within(deviation))) => {
                    service.with_tessellated_boundary(space, id, element, mesh, deviation)
                }
                Err(reason) => service.with_unmeasured_boundary(space, id, element, reason),
            };
        }
    }
    service
}

/// One boundary's connection surface as a mesh in the coordinates of its
/// space's body, and how it stands for the surface.
///
/// `ifc-spatial` reads the boundary's `ConnectionGeometry` and `ifc-geometry`
/// lowers its `SurfaceOnRelatingElement`: a surface, a face surface or a
/// face-based surface model; point, curve and volume connections are refused.
/// The surface is stated in the relating space's object coordinates, so it
/// is lowered in the frame `ifc-geometry` places the space's body in: the
/// body context's world coordinate system above the space's placement
/// (`product_representation_frame`, openbimrs/ifc#164). A curve-bounded
/// plane takes that frame on its basis plane only, its boundaries staying
/// in the plane's parameters (openbimrs/ifc#163).
fn boundary_surface(
    backend: &Compiler,
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    linear: &Linear,
    boundary: &SpaceBoundary,
    space: &ObjectId,
) -> Result<(axiolid_mesh::TriMesh, Fit), String> {
    let connection = match boundary.connection_geometry(model) {
        Ok(Some(connection)) => connection,
        Ok(None) => return Err("the boundary states no connection geometry".into()),
        Err(ConnectionGeometryAnomaly::Dangling { target, .. }) => {
            return Err(message!(
                "the connection geometry {target} does not exist",
                target
            ));
        }
        Err(ConnectionGeometryAnomaly::WrongKind {
            target, type_name, ..
        }) => {
            return Err(message!(
                "{target} is a {type_name}, not a connection geometry",
                target,
                type_name
            ));
        }
        Err(anomaly) => {
            return Err(message!(
                "unreadable connection geometry: {anomaly}",
                anomaly = axioval_ir::wording::debugged(&anomaly)
            ));
        }
    };
    let frame = space_frame(model, units, linear, space)?;
    let reach = entity_id(space).map_or(0.0, |space| chain::placement_reach(model, units, space));
    let mut session = session(model, units);
    let root = lower_connection_surface(&mut session, connection, frame)
        .map_err(|error| error.worded())?;
    let lowered = session.finish(root).map_err(|error| error.worded())?;
    compile(backend, &lowered.graph, lowered.root, reach).map_err(|reason| {
        // Corners within the tolerance are one to the compiler, and what is
        // left of the ring is a line or a point (#563).
        if reason.contains("distinct points, need at least") {
            message!(
                "its stated boundary is narrower than {tolerance}, so it bounds no surface",
                tolerance = small_length(TOLERANCE.linear())
            )
        } else {
            reason
        }
    })
}

/// How a compiled mesh stands for the surface it was compiled from.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fit {
    /// Every face is planar: the mesh is the shape.
    Exact,
    /// Curved: every point of the true surface lies within this many
    /// metres of the mesh, and every point of the mesh within as many of the
    /// true surface, as the compiler certifies it both ways
    /// ([`declared_width`]).
    Within(f64),
}

/// What the compiler certifies of a mesh.
#[derive(Clone, Debug, PartialEq)]
enum Certified {
    /// How the mesh stands for the surface.
    Fit(Fit),
    /// Every point of the true surface lies within `within` metres of the
    /// mesh, and nothing says how far the mesh may lie from the surface:
    /// the body lies near the mesh, but nothing is measured on it. `why`
    /// names the parts without the other direction.
    OneWay { within: f64, why: String },
}

/// `root` compiled into a mesh, and how it stands for the surface.
///
/// A planar body is exact, and compiled without a deviation report, which
/// would only measure what its planarity already proves. A curved one is
/// declared with the deviation the compiler certifies (axiolid/kernel#232):
/// the chord budget where its construction proves it (`Proven`), the bound
/// it computed for this mesh where that is larger or smaller (`Certified`),
/// as returned, and both ways (`DeviationReport::two_sided`, #413): a
/// service widens what it reads of the mesh by the deviation, which holds
/// the true value only where the mesh has no material farther off either. A
/// mesh certified one way only is refused by name ([`declared_width`]). A boolean is certified by measuring
/// its mesh against the exact compiler's result (#235: a wall with a round window, a beam cut by
/// round holes, a wall clipped by its roof), which costs time per curved
/// boolean. A mesh it cannot bound (`Unbounded`: a boolean the exact
/// compiler refuses, a tapered extrusion, a sectioned spine, ...) is
/// refused with the paths that have no bound, so the object is unmeasured
/// rather than declared within a tolerance nothing proves.
///
/// Authored faces warped off their plane by more than rounding (polygon
/// mesh faces, and B-rep faces given only by their loops) make either kind
/// tessellated, declared within the width of the slab their corners span:
/// as the compiler reports it for a B-rep ([`warped_width`]), measured here
/// for a polygon mesh ([`warped::polygon_warp`], #537), whose warp the
/// compiler reports only beyond its tolerance. A body that cuts or is cut
/// by one is measured by [`warped_boolean`], or left unmeasured.
///
/// Either fit then counts the rounding of the mesh's coordinates
/// ([`placed`]): a mesh placed far from the origin is no longer exact. `reach`
/// is the largest magnitude met along its placement chain, `0.0` for a mesh
/// not placed by one.
fn compile(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
    reach: f64,
) -> Result<(axiolid_mesh::TriMesh, Fit), String> {
    match compile_unplaced(backend, graph, root)? {
        (mesh, Certified::Fit(fit)) => {
            let fit = placed(&mesh, fit, reach);
            Ok((mesh, fit))
        }
        (_, Certified::OneWay { why, .. }) => Err(why),
    }
}

/// `root` compiled into a mesh the body lies near, and how near: every point
/// of the true surface lies within that many metres of the mesh. Unlike
/// [`compile`]'s, the mesh may have material nowhere near the body, so it
/// bounds where the body can be and measures nothing.
fn compile_near(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
    reach: f64,
) -> Result<(axiolid_mesh::TriMesh, f64), String> {
    let (mesh, certified) = compile_unplaced(backend, graph, root)?;
    let fit = match certified {
        Certified::Fit(fit) => fit,
        Certified::OneWay { within, .. } => Fit::Within(within),
    };
    let near = match placed(&mesh, fit, reach) {
        Fit::Exact => 0.0,
        Fit::Within(deviation) => deviation,
    };
    Ok((mesh, near))
}

/// Coordinates up to this many metres from the origin round by no more
/// than [`placement_rounding`] of it, about 1.5e-11 m: a mesh within it
/// keeps how its construction stands for the shape. Every model placed in
/// local coordinates lies within it; one placed in map coordinates (a
/// projected grid's eastings and northings, hundreds of kilometres out)
/// does not. The rounding is well within what exact evidence allows
/// ([`axioval_engine::comparison::SURFACE_ROUNDING`]), and so is
/// [`ON_SURFACE`], the move or warp a body keeps its exactness with.
const EXACT_REACH: f64 = 4096.0;

/// A bound on how far rounding moved a vertex of a mesh whose coordinates
/// reach `magnitude` metres off the solid it was compiled from: the
/// rounding of the placements applied to it and of the coordinates they
/// produce, a few units in the last place of the largest one, taken as
/// generously as the proximity service bounds the rounding of a distance
/// between such points (16 machine epsilons of the magnitude).
fn placement_rounding(magnitude: f64) -> f64 {
    16.0 * f64::EPSILON * magnitude
}

/// How a compiled mesh stands for its shape once its coordinates' rounding
/// is counted (engine#368).
///
/// A placement far from the origin rounds the mesh's coordinates: 5600 km
/// out to about 1e-9 m. The placed mesh is then not the solid, however
/// exact its construction, and a value read from it (a volume, an area, a
/// distance) is the rounded mesh's: a planar wall less its openings
/// measured 2.2075750000614 m3 there, an interval excluding its true
/// 2.207575. Beyond [`EXACT_REACH`] the mesh is declared within
/// [`placement_rounding`] of its largest magnitude, added to any bound its
/// construction carries, so every service widens what it reads from it as
/// it widens a tessellation. Within the reach the rounding is the one each
/// coordinate of the model carries already, and the fit stands.
///
/// The magnitude is the larger of the mesh's largest coordinate and `reach`,
/// the largest met composing its placement ([`chain::placement_reach`],
/// engine#369): a chain cancelling a site at +5.6e6 m against a building at
/// -5.6e6 m rounds at 5.6e6 m while its coordinates look small.
fn placed(mesh: &axiolid_mesh::TriMesh, fit: Fit, reach: f64) -> Fit {
    let magnitude = mesh
        .positions
        .iter()
        .flat_map(|point| [point.x, point.y, point.z])
        .fold(0.0_f64, |largest, value| largest.max(value.abs()));
    // An infinite coordinate is left to the services, which refuse it.
    if !magnitude.is_finite() {
        return fit;
    }
    // The placement composed through larger magnitudes than it yields
    // rounded at them.
    let magnitude = magnitude.max(reach);
    let rounding = placement_rounding(magnitude);
    match fit {
        Fit::Exact if magnitude <= EXACT_REACH => Fit::Exact,
        Fit::Exact => Fit::Within(rounding),
        Fit::Within(bound) => Fit::Within((bound + rounding).next_up()),
    }
}

/// [`compile`] before the rounding of the mesh's coordinates is counted.
fn compile_unplaced(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
) -> Result<(axiolid_mesh::TriMesh, Certified), String> {
    let options = ExecutionOptions::new(TOLERANCE);
    let leaves = authored_leaves(graph, root)?;
    let mut warped = Vec::new();
    let mut widest = 0.0_f64;
    for &(leaf, stated) in &leaves.under_boolean {
        // A polygon mesh is measured where it is read; a B-rep's faces the
        // compiler reports, however little warped.
        let width = if let Some(width) = stated {
            (width > 0.0).then_some(width)
        } else {
            let (_, report) = backend
                .compile_mesh_with_deviation(graph, leaf, &options)
                .map_err(|error| compilation_refused(&error))?;
            warped_width(&report)
        };
        if let Some(width) = width {
            warped.push(leaf);
            widest = widest.max(width);
        }
    }
    if !warped.is_empty() {
        return warped_boolean(backend, graph, root, &warped, widest)
            .map(|(mesh, fit)| (mesh, Certified::Fit(fit)))
            .map_err(|why| {
                if why == NO_TRIANGLES {
                    return why;
                }
                message!("an authored face warped off its plane (its corners span a slab {widest} wide) is an operand of a boolean, and nothing bounds how far the boolean's result lies from its mesh: {why}", widest = small_length(widest), why)
            });
    }
    if planar(graph, root, &mut NODE_BUDGET.clone()) {
        // A planar boolean is compiled without a report too, which would
        // measure it against the exact compiler's result and tripled the
        // 76 MB model's meshing time (95 s to 310 s, #306). That the mesh is
        // the boolean is proven instead (`proof`, #548), up to the rounding
        // the compiler may snap its operands onto each other by
        // (axiolid/kernel#276); only one that is not is asked a report for.
        if !leaves.outside_boolean {
            let mesh = backend
                .compile_mesh(graph, root, &options)
                .map_err(|error| compilation_refused(&error))?;
            let (mesh, fit) = match unproven(backend, graph, root, &options, &mesh) {
                None => (mesh, Fit::Exact),
                Some(why) => match without_skins(backend, graph, root, &options) {
                    Some(mesh) => (mesh, Fit::Exact),
                    None => reported(backend, graph, root, &options, why)?,
                },
            };
            if mesh.triangle_count() == 0 {
                return Err(NO_TRIANGLES.into());
            }
            return Ok((mesh, Certified::Fit(fit)));
        }
        // Planar but for warped faces, which only the report finds, as it
        // finds operands the compiler snapped onto each other (#276). Its
        // booleans have planar operands, none of them warped (above), so
        // their meshes are exact but for those snaps, unless the report
        // measures one of them farther from the exact compiler's result
        // than rounding (`planar_width`). A report without a bound names a
        // face the mesh lacks (a surface model's face whose lobes' areas
        // cancel): the mesh is not the body.
        let (outcome, report) = backend
            .compile_mesh_with_deviation(graph, root, &options)
            .map_err(|error| compilation_refused(&error))?;
        if outcome.mesh.triangle_count() == 0 {
            return Err(NO_TRIANGLES.into());
        }
        declared_width(&report).map_err(|one_way| one_way.why)?;
        let width = planar_width(&report).unwrap_or(0.0).max(leaves.warp);
        let fit = if width > 0.0 {
            Fit::Within(width)
        } else {
            Fit::Exact
        };
        return Ok((outcome.mesh, Certified::Fit(fit)));
    }
    // No operand is warped here, so a faceted one is its triangles.
    let meshed = if leaves.under_boolean.is_empty() || leaves.outside_boolean {
        None
    } else {
        faceted_as_meshes(backend, graph, root, &options)
    };
    let (graph, root) = meshed
        .as_ref()
        .map_or((graph, root), |(graph, root)| (graph, *root));
    let (outcome, report) = backend
        .compile_mesh_with_deviation(graph, root, &options)
        .map_err(|error| compilation_refused(&error))?;
    let mesh = outcome.mesh;
    if mesh.triangle_count() == 0 {
        return Err(NO_TRIANGLES.into());
    }
    // Beside curved parts too, a polygon mesh counts by its own warp.
    let certified = match declared_width(&report) {
        Ok(width) => Certified::Fit(Fit::Within(width.max(leaves.warp))),
        Err(Undeclared { near: None, why }) => return Err(why),
        Err(Undeclared {
            near: Some(bound),
            why,
        }) => Certified::OneWay {
            within: bound.max(leaves.warp),
            why,
        },
    };
    Ok((mesh, certified))
}

/// The booleans `mesh`, compiled from the planar body `root`, is not proven
/// to be ([`proof::is_boolean`]), by the first's reason; `None` when it is
/// proven or has none. A body of several members is the members' meshes side
/// by side, so each boolean among them is compiled and proven alone.
fn unproven(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
    options: &ExecutionOptions,
    mesh: &axiolid_mesh::TriMesh,
) -> Option<proof::Unproven> {
    /// The booleans outside any other, and the number of members.
    fn members(
        graph: &GeometryGraph,
        id: NodeId,
        budget: &mut usize,
        booleans: &mut Vec<NodeId>,
    ) -> Option<usize> {
        *budget = budget.checked_sub(1)?;
        match graph.get(id) {
            Some(GeometryNode::Instance(instance)) => {
                members(graph, instance.source, budget, booleans)
            }
            Some(GeometryNode::Collection(children)) => children
                .iter()
                .map(|child| members(graph, *child, budget, booleans))
                .sum(),
            Some(GeometryNode::SolidOperation(SolidOperation::Boolean { .. })) => {
                booleans.push(id);
                Some(1)
            }
            _ => Some(1),
        }
    }
    let mut booleans = Vec::new();
    match members(graph, root, &mut NODE_BUDGET.clone(), &mut booleans) {
        None => Some(proof::Unproven::Budget),
        Some(_) if booleans.is_empty() => None,
        Some(1) => proof::is_boolean(backend, graph, root, options, mesh).err(),
        Some(_) => booleans.into_iter().find_map(|boolean| {
            let Ok(alone) = backend.compile_mesh(graph, boolean, options) else {
                return Some(proof::Unproven::Operand);
            };
            proof::is_boolean(backend, graph, boolean, options, &alone).err()
        }),
    }
}

/// The boolean `root` where a mesh of it is not proven for skins thinner
/// than rounding, compiled again so that it has none and proven; `None`
/// where that does not prove it either.
///
/// Composed storey placements leave an opening up to some 1e-12 m short of
/// the face it opens in (#306), and the compiler moves an operand onto
/// another's face only within 16 epsilons of the coordinates the result is
/// placed at (axiolid/kernel#312). Placed 2^18 m away and brought back that
/// is 0.93 nm, within [`ON_SURFACE`], for 0.03 nm of rounding. How it came
/// about does not matter: the proof is against the operands as they are.
fn without_skins(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
    options: &ExecutionOptions,
) -> Option<axiolid_mesh::TriMesh> {
    let away = axiolid_core::Vec3::splat(f64::from(1 << 18));
    let far = || {
        let mut copy = FacetedCopy::new(backend, graph, options);
        let source = copy.node(root)?;
        let mut builder = copy.builder;
        let placed = builder
            .push(GeometryNode::Instance(axiolid_model::Instance {
                source,
                transform: Transform3::from_translation(away),
            }))
            .ok()?;
        let graph = builder.finish(vec![placed]).ok()?;
        let mut mesh = backend.compile_mesh(&graph, placed, options).ok()?;
        for point in &mut mesh.positions {
            *point -= away;
        }
        Some(mesh)
    };
    let proven = |mesh: &axiolid_mesh::TriMesh| {
        proof::is_boolean(backend, graph, root, options, mesh).is_ok()
    };
    // Or nothing but skins is left of it.
    far()
        .filter(proven)
        .or_else(|| Some(axiolid_mesh::TriMesh::new(Vec::new(), Vec::new())).filter(proven))
}

/// Why a planar boolean's mesh is refused.
fn not_its_boolean(why: proof::Unproven) -> String {
    message!(
        "its mesh is not shown to be the boolean it is authored as: {why}",
        why = why.words()
    )
}

/// A planar body whose mesh is not proven to be its boolean, as the
/// compiler's report measures it against the exact compiler's result: within
/// the width certified both ways, exact where that is rounding, refused where
/// there is none.
fn reported(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
    options: &ExecutionOptions,
    why: proof::Unproven,
) -> Result<(axiolid_mesh::TriMesh, Fit), String> {
    let meshed = faceted_as_meshes(backend, graph, root, options);
    let (graph, root) = meshed
        .as_ref()
        .map_or((graph, root), |(graph, root)| (graph, *root));
    let (outcome, report) = backend
        .compile_mesh_with_deviation(graph, root, options)
        .map_err(|error| compilation_refused(&error))?;
    let width = report.two_sided.ok_or_else(|| not_its_boolean(why))?;
    let fit = if width > ON_SURFACE {
        Fit::Within(width)
    } else {
        Fit::Exact
    };
    Ok((outcome.mesh, fit))
}

/// Why a report's body is not declared within a width.
#[derive(Debug, PartialEq)]
struct Undeclared {
    /// How far the true surface may lie from the mesh, where that direction
    /// is certified.
    near: Option<f64>,
    why: String,
}

/// The width a compiled body is declared within: how far the true surface
/// and the mesh lie from each other, both ways
/// (`DeviationReport::two_sided`, axiolid/kernel#492).
///
/// Every reader widens what it measures on the mesh by it, which holds the
/// true value only if the mesh has no material farther from the body
/// either (#413). Where the compiler certifies one direction only, the
/// width is refused by the name of the part without the other: a tube along
/// an ellipse, a B-spline or an elevated or banked curve, and a corner
/// mitred beside an arc. A boolean whose exact result has cylinders, cones,
/// spheres, tori (axiolid/kernel#348) or elliptical faces
/// (axiolid/kernel#514) is measured both ways.
fn declared_width(report: &DeviationReport) -> Result<f64, Undeclared> {
    let certified = |bound: Option<f64>| bound.filter(|bound| bound.is_finite() && *bound >= 0.0);
    if let Some(width) = certified(report.two_sided) {
        return Ok(width);
    }
    let Some(near) = certified(report.bound) else {
        return Err(Undeclared {
            near: None,
            why: uncertified(report),
        });
    };
    let parts: BTreeSet<String> = report
        .contributions
        .iter()
        .filter(|contribution| contribution.mesh_to_exact.is_none())
        .map(part_name)
        .collect();
    Err(Undeclared {
        near: Some(near),
        why: message!(
            "the mesh compiler certifies how far the true surface lies from its mesh ({near}), but not how far its mesh may lie from the surface ({paths}), so nothing is measured on it",
            near = small_length(near),
            paths = parts.into_iter().collect::<Vec<_>>().listed("; ")
        ),
    })
}

/// A part of a report certified one way only, as a reason names it.
fn part_name(contribution: &DeviationContribution) -> String {
    let path = match contribution.path {
        DeviationPath::SweptDisk => "a tube along a curve",
        DeviationPath::FixedReferenceSweep => "a profile swept with a fixed reference",
        DeviationPath::SurfaceCurveSweep => "a profile swept along a surface",
        DeviationPath::StationedSpine | DeviationPath::SectionedSpine => "sections along a curve",
        DeviationPath::BRepFace => "a face of a boundary representation",
        // The detail says how it was measured, not what is curved.
        DeviationPath::Boolean => {
            return "a boolean whose result has an elliptical or B-spline face".to_owned();
        }
        _ => "a curved part",
    };
    if contribution.detail.is_empty() {
        path.to_owned()
    } else {
        message!("{path}: {detail}", path, detail = contribution.detail)
    }
}

/// `root` compiled into a mesh where an operand of a boolean, one of
/// `warped`, has a face warped off its plane by up to `width`, and the bound
/// both ways between the mesh and the solid of any reading of those faces
/// (#526).
///
/// The bound is the sum of two: how far the mesh lies from the exact boolean
/// of the operands flattened to their triangles, which the compiler measures
/// both ways where that result is planar
/// (`DeviationReport::two_sided`), and how far that
/// boolean lies from the boolean of any other reading ([`warped::reach`]).
/// The compiler stops measuring within the chord error asked for only once
/// it knows of a deviation, so one of the warp's own size is asked for: the
/// shape is planar, and its mesh is the same whatever is asked. A mesh that
/// is its exact result but for rounding it measures on, to the rounding or
/// to its limit of work, whatever is asked: up to seconds for a body of 30
/// triangles, and a bound far above the distance where the limit ends it.
fn warped_boolean(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
    warped: &[NodeId],
    width: f64,
) -> Result<(axiolid_mesh::TriMesh, Fit), String> {
    /// A chord error the compiler reaches without searching to the limits of
    /// its rounding.
    const LEAST_CHORD: f64 = 1e-6;
    if !planar(graph, root, &mut NODE_BUDGET.clone()) {
        return Err("a curved operand's boolean is bounded one way only".into());
    }
    let options = ExecutionOptions::new(TOLERANCE);
    let reach = warped::reach(backend, graph, root, warped, &options)?;
    let chord = (4.0 * width).clamp(LEAST_CHORD, TOLERANCE.linear());
    let meshed = faceted_as_meshes(backend, graph, root, &options);
    let flattened = if meshed.is_some() { width } else { 0.0 };
    let (graph, root) = meshed
        .as_ref()
        .map_or((graph, root), |(graph, root)| (graph, *root));
    let (outcome, report) = backend
        .compile_mesh_with_deviation(
            graph,
            root,
            &options.clone().with_chord_error(chord).unwrap_or(options),
        )
        .map_err(|error| compilation_refused(&error))?;
    if outcome.mesh.triangle_count() == 0 {
        return Err(NO_TRIANGLES.into());
    }
    // The shape is planar, so a boolean measured one way only has no other
    // reading to fall back on.
    let measured = report.two_sided.ok_or_else(|| {
        report
            .unbounded()
            .next()
            .and_then(|contribution| match contribution.bound {
                DeviationBound::Unbounded(reason) => Some(reason),
                _ => None,
            })
            .unwrap_or("the mesh compiler bounds the boolean one way only")
    })?;
    Ok((
        outcome.mesh,
        Fit::Within((reach + measured + flattened).next_up()),
    ))
}

/// The part of `graph` under `root` with every planar B-rep replaced by the
/// triangles the compiler makes of it, and its root there. `None` where none
/// is to be replaced, or a node is of a kind not copied here.
///
/// The exact compiler, which a report measures booleans against, reads a
/// faceted operand as those triangles itself. Since axiolid-mesh-compile
/// 0.3.52 it refuses one whose plane faces it reports a rounding error off
/// their planes (5e-17 m for a box whose corners are no binary fractions) as
/// neither plane nor warped, so the operand is handed over as the mesh. The
/// report then lacks the operand's own bound: the caller adds the width of
/// its warped faces.
fn faceted_as_meshes(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
    options: &ExecutionOptions,
) -> Option<(GeometryGraph, NodeId)> {
    let mut copy = FacetedCopy::new(backend, graph, options);
    let root = copy.node(root)?;
    let graph = copy.builder.finish(vec![root]).ok()?;
    copy.replaced.then_some((graph, root))
}

/// The graph of `body`, lowered in `session`, less the bodies of `openings`,
/// and its root.
fn less_openings(
    backend: &Compiler,
    mut session: LoweringSession<'_>,
    body: NodeId,
    openings: &[EntityId],
) -> Result<(GeometryGraph, NodeId), String> {
    let mut tools = Vec::with_capacity(openings.len());
    for &opening in openings {
        let tool = lower_product_representation(&mut session, opening, RepresentationPurpose::Body)
            .map_err(|error| {
                message!(
                    "the opening #{opening}: {error}",
                    opening = opening.0,
                    error = error.worded()
                )
            })?
            .ok_or_else(|| {
                message!(
                    "the opening #{opening} has no body representation",
                    opening = opening.0
                )
            })?;
        tools.push(tool);
    }
    let mut refused = None;
    let mut root = body;
    for (&opening, &tool) in openings.iter().zip(&tools) {
        match session.node_for(
            opening,
            GeometryNode::SolidOperation(SolidOperation::Boolean {
                left: root,
                right: tool,
                operator: BooleanOperator::Difference,
            }),
        ) {
            Ok(cut) => root = cut,
            Err(error) => {
                refused = Some(message!(
                    "the opening #{opening} cannot be subtracted: {error}",
                    opening = opening.0,
                    error = error.worded()
                ));
                break;
            }
        }
    }
    match refused {
        None => {
            let lowered = session.finish(root).map_err(|e| e.worded())?;
            Ok((lowered.graph, lowered.root))
        }
        // A body of several items is no operand: each of its solids is.
        Some(refused) => {
            let all = std::iter::once(body).chain(tools).collect();
            let all = session
                .node(GeometryNode::Collection(all))
                .and_then(|all| session.finish(all))
                .map_err(|e| e.worded())?;
            solids_less(backend, &all.graph, all.root).ok_or(refused)
        }
    }
}

/// The first member of the collection `all` less every other, as a graph of
/// its own and its root. A boolean's operand is one solid, and a body of
/// several items lowers to a collection, possibly placed: so, as
/// `(A ∪ B) \ O = (A \ O) ∪ (B \ O)`, each solid of the first is cut by each of
/// the others'. `None` where a node is of a kind not copied here.
fn solids_less(
    backend: &Compiler,
    graph: &GeometryGraph,
    all: NodeId,
) -> Option<(GeometryGraph, NodeId)> {
    let options = ExecutionOptions::new(TOLERANCE);
    let mut copy = FacetedCopy::new(backend, graph, &options);
    copy.keep_faceted = true;
    let GeometryNode::Collection(members) = graph.get(all)? else {
        return None;
    };
    let (body, tools) = members.split_first()?;
    let mut heads = Vec::new();
    copy.solids(*body, None, &mut heads)?;
    let mut cuts = Vec::new();
    for tool in tools {
        copy.solids(*tool, None, &mut cuts)?;
    }
    for head in &mut heads {
        for tool in &cuts {
            let boolean = SolidOperation::Boolean {
                left: *head,
                right: *tool,
                operator: BooleanOperator::Difference,
            };
            *head = copy
                .builder
                .push(GeometryNode::SolidOperation(boolean))
                .ok()?;
        }
    }
    let root = match heads.as_slice() {
        [] => return None,
        [head] => *head,
        _ => copy.builder.push(GeometryNode::Collection(heads)).ok()?,
    };
    Some((copy.builder.finish(vec![root]).ok()?, root))
}

struct FacetedCopy<'a> {
    /// Whether planar B-reps are copied as they are.
    keep_faceted: bool,
    backend: &'a Compiler,
    graph: &'a GeometryGraph,
    options: &'a ExecutionOptions,
    builder: GeometryGraphBuilder,
    copied: BTreeMap<usize, NodeId>,
    replaced: bool,
    budget: usize,
}

impl<'a> FacetedCopy<'a> {
    fn new(backend: &'a Compiler, graph: &'a GeometryGraph, options: &'a ExecutionOptions) -> Self {
        Self {
            keep_faceted: false,
            backend,
            graph,
            options,
            builder: GeometryGraphBuilder::new(),
            copied: BTreeMap::new(),
            replaced: false,
            budget: NODE_BUDGET,
        }
    }

    /// Copies the solids of `id`, a body of any number of items, each placed
    /// by the instances above the collections it lies in (`outer`).
    fn solids(
        &mut self,
        id: NodeId,
        outer: Option<Transform3>,
        found: &mut Vec<NodeId>,
    ) -> Option<()> {
        self.budget = self.budget.checked_sub(1)?;
        match self.graph.get(id)? {
            GeometryNode::Collection(members) => {
                for member in members {
                    self.solids(*member, outer, found)?;
                }
            }
            GeometryNode::Instance(instance) if self.collects(instance.source)? => {
                let inner = instance.transform;
                let transform = outer.map_or(inner, |outer| outer * inner);
                self.solids(instance.source, Some(transform), found)?;
            }
            _ => {
                let source = self.node(id)?;
                found.push(match outer {
                    None => source,
                    Some(transform) => self
                        .builder
                        .push(GeometryNode::Instance(axiolid_model::Instance {
                            source,
                            transform,
                        }))
                        .ok()?,
                });
            }
        }
        Some(())
    }

    /// Whether `id` is a collection, or an instance of one.
    fn collects(&self, mut id: NodeId) -> Option<bool> {
        for _ in 0..NODE_BUDGET {
            match self.graph.get(id)? {
                GeometryNode::Instance(instance) => id = instance.source,
                node => return Some(matches!(node, GeometryNode::Collection(_))),
            }
        }
        None
    }

    fn node(&mut self, id: NodeId) -> Option<NodeId> {
        if let Some(copied) = self.copied.get(&id.index()) {
            return Some(*copied);
        }
        self.budget = self.budget.checked_sub(1)?;
        let mut node = self.graph.get(id)?.clone();
        let alone = node.references().is_empty();
        match &mut node {
            GeometryNode::BRep(_) if self.keep_faceted && alone => {}
            GeometryNode::BRep(_)
                if !self.keep_faceted && planar(self.graph, id, &mut NODE_BUDGET.clone()) =>
            {
                self.replaced = true;
                node = GeometryNode::TriMesh(
                    self.backend
                        .compile_mesh(self.graph, id, self.options)
                        .ok()?,
                );
            }
            GeometryNode::TriMesh(_)
            | GeometryNode::PolygonMesh(_)
            | GeometryNode::BoundingBox(_)
            | GeometryNode::HalfSpace(_)
            | GeometryNode::Primitive(_)
            | GeometryNode::Curve2(_)
            | GeometryNode::Profile(_) => {}
            GeometryNode::Instance(instance) => instance.source = self.node(instance.source)?,
            GeometryNode::Collection(children) => {
                for child in children {
                    *child = self.node(*child)?;
                }
            }
            GeometryNode::SolidOperation(
                SolidOperation::Extrusion { profile, .. }
                | SolidOperation::Revolution { profile, .. },
            ) => *profile = self.node(*profile)?,
            GeometryNode::SolidOperation(
                SolidOperation::Boolean {
                    left: one,
                    right: other,
                    ..
                }
                | SolidOperation::BoundedHalfSpace {
                    half_space: one,
                    boundary: other,
                    ..
                }
                | SolidOperation::BoundedHalfSpaceAlongZ {
                    half_space: one,
                    boundary: other,
                    ..
                },
            ) => {
                *one = self.node(*one)?;
                *other = self.node(*other)?;
            }
            _ => return None,
        }
        let copied = self.builder.push(node).ok()?;
        self.copied.insert(id.index(), copied);
        Some(copied)
    }
}

/// A length well below a metre, in the unit that shows it to three digits:
/// 10 nm and 0.4 mm are both `0.000 m`.
fn small_length(metres: f64) -> String {
    let (value, unit) = if metres >= 1e-3 {
        (metres * 1e3, "mm")
    } else if metres >= 1e-6 {
        (metres * 1e6, "µm")
    } else {
        (metres * 1e9, "nm")
    };
    let digits = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    axioval_ir::wording::quantity(format!("{value:.digits$}"), unit)
}

/// The details under which the mesh compiler reports a face warped off
/// its plane beyond the tolerance: an authored polygon face (#254) and a
/// B-rep face that declares no surface (#257).
const WARPED_FACES: [&str; 2] = [
    "non-planar authored face",
    "non-planar face without a surface",
];

/// The largest bound the compiler reports for warped faces, `None` when
/// it reports none.
///
/// A face whose corners leave its plane has no single true surface
/// (axiolid/kernel#254): the two triangulations of a quad, a bilinear
/// patch and the face flattened onto its fit plane are all readings of
/// it. Since axiolid-mesh-compile 0.3.14 (#257, #261) the compiler reports
/// such a face, authored or a faceted B-rep face, `Certified` with the
/// width of the slab its corners (holes included) span about its fit
/// plane, which holds every reading and the mesh: a saddle with corners
/// at `±h` reports `2 h`, a square with one corner lifted by `h` about
/// `h / 2`, the gap between its two triangulations. The bound is scaled
/// by every placement above the face. Since axiolid-mesh-compile 0.3.31
/// (axiolid/kernel#343) a faceted face reports its width unless its corners
/// are exactly coplanar, within the tolerance too, so a zero bound means
/// planar. A width no larger than [`ON_SURFACE`] (a planar face whose
/// corners a turned placement rounded off its plane) is rounding, as a
/// snapped operand's move is in [`planar_width`], and keeps the body exact.
fn warped_width(report: &DeviationReport) -> Option<f64> {
    report
        .contributions
        .iter()
        .filter(|contribution| WARPED_FACES.contains(&contribution.detail))
        .filter_map(|contribution| contribution.bound.value())
        .filter(|width| *width > ON_SURFACE)
        .reduce(f64::max)
}

/// The bound a planar body's mesh is declared within: the largest of the
/// widths of its warped faces ([`warped_width`]) and of the moves by which
/// the compiler snapped a boolean's operands onto each other
/// (`deviation::SNAPPED_OPERANDS`, axiolid/kernel#276). A difference whose
/// opening stops a rounding error short of its host's face leaves no skin
/// that thin since axiolid-mesh-compile 0.3.16: the compiler moves the
/// operands' vertices within the tolerance onto each other's faces first,
/// and reports the largest move, so the mesh is the boolean of operands
/// moved by at most that much, not exact. A move no larger than
/// [`ON_SURFACE`] (an opening exported a few 1e-15 m short of the face)
/// is rounding, the distance at which every service reads two points as
/// one, and keeps the body exact. Operand faces the exact boolean read as
/// one surface within tolerance (`deviation::COINCIDENT_OPERANDS`, since
/// axiolid-mesh-compile 0.3.27, axiolid/kernel#324) are an operand move of
/// the same kind and declared alike; a curved body's report bound already
/// holds them.
///
/// A boolean's mesh measured farther than [`ON_SURFACE`] from the exact
/// compiler's result (`deviation::MESH_TO_EXACT`, #413) holds material that
/// result lacks: a skin the exact boolean read away within the tolerance.
/// Which of the two is the body is not known here, so it is declared within
/// the report's bound both ways. `None` when it
/// reports none of these.
fn planar_width(report: &DeviationReport) -> Option<f64> {
    let extra = report.contributions.iter().any(|contribution| {
        contribution.detail == MESH_TO_EXACT
            && contribution
                .bound
                .value()
                .is_some_and(|beyond| beyond > ON_SURFACE)
    });
    if extra && let Some(bound) = report.two_sided {
        return Some(bound);
    }
    let snapped = report
        .contributions
        .iter()
        .filter(|contribution| {
            [SNAPPED_OPERANDS, COINCIDENT_OPERANDS].contains(&contribution.detail)
        })
        .filter_map(|contribution| contribution.bound.value())
        .filter(|moved| *moved > ON_SURFACE)
        .reduce(f64::max);
    match (warped_width(report), snapped) {
        (Some(warped), Some(snapped)) => Some(warped.max(snapped)),
        (warped, snapped) => warped.or(snapped),
    }
}

/// Where the faces that can be warped (polygon meshes, and B-reps with a
/// face given only by its loops) enter a body.
#[derive(Debug, Default)]
struct AuthoredLeaves {
    /// Whether one enters other than as a boolean operand.
    outside_boolean: bool,
    /// The largest warp of a polygon mesh's face outside the booleans
    /// ([`warped::polygon_warp`]), zero for none. The compiler reports only
    /// one beyond its tolerance (#537).
    warp: f64,
    /// The nodes entering a boolean as (part of) an operand, a polygon mesh
    /// with its warp as placed.
    under_boolean: Vec<(NodeId, Option<f64>)>,
}

/// The faces under `root` that can be warped, walked through instances,
/// collections and boolean operands.
///
/// A boolean cut by or cutting a warped face moves its section by more
/// than any bound on its operands covers (#235), and the compiler reports
/// no bound for it: the exact compiler, which the report measures a
/// boolean against, refuses polygon meshes and B-reps. So each such node
/// under a boolean is measured alone ([`warped_boolean`]). A graph too
/// large to walk is refused.
fn authored_leaves(graph: &GeometryGraph, root: NodeId) -> Result<AuthoredLeaves, String> {
    fn visit(
        graph: &GeometryGraph,
        id: NodeId,
        transform: &Transform3,
        boolean: bool,
        budget: &mut usize,
        leaves: &mut AuthoredLeaves,
    ) -> Result<(), String> {
        if *budget == 0 {
            return Err(
                "the geometry graph is too large to find the authored faces that may be warped"
                    .into(),
            );
        }
        *budget -= 1;
        let warp = match graph.get(id) {
            Some(GeometryNode::Instance(instance)) => {
                let placed = *transform * instance.transform;
                return visit(graph, instance.source, &placed, boolean, budget, leaves);
            }
            Some(GeometryNode::Collection(children)) => {
                for child in children {
                    visit(graph, *child, transform, boolean, budget, leaves)?;
                }
                return Ok(());
            }
            Some(GeometryNode::SolidOperation(SolidOperation::Boolean { left, right, .. })) => {
                visit(graph, *left, transform, true, budget, leaves)?;
                return visit(graph, *right, transform, true, budget, leaves);
            }
            Some(GeometryNode::PolygonMesh(mesh)) => Some(warped::polygon_warp(mesh, transform)),
            Some(GeometryNode::BRep(brep))
                if brep.faces().iter().any(|face| face.surface.is_none()) =>
            {
                None
            }
            _ => return Ok(()),
        };
        if boolean {
            match leaves
                .under_boolean
                .iter_mut()
                .find(|(leaf, _)| *leaf == id)
            {
                Some((_, known)) => *known = known.zip(warp).map(|(known, warp)| known.max(warp)),
                None => leaves.under_boolean.push((id, warp)),
            }
        } else {
            leaves.outside_boolean = true;
            leaves.warp = leaves.warp.max(warp.unwrap_or(0.0));
        }
        Ok(())
    }
    let mut leaves = AuthoredLeaves::default();
    visit(
        graph,
        root,
        &Transform3::IDENTITY,
        false,
        &mut NODE_BUDGET.clone(),
        &mut leaves,
    )?;
    Ok(leaves)
}

/// Why a mesh has no certified deviation: the paths the compiler
/// names unbounded, each with its reason.
fn uncertified(report: &DeviationReport) -> String {
    let paths: Vec<String> = report
        .contributions
        .iter()
        .filter_map(|contribution| match contribution.bound {
            DeviationBound::Unbounded(reason) => Some(reason.to_owned()),
            _ => None,
        })
        .collect();
    message!(
        "the mesh compiler certifies no bound on how far the true surface lies from its mesh ({paths}), so it is not declared within the {linear} m chord tolerance",
        paths = if paths.is_empty() {
            "no path reported one".to_owned()
        } else {
            paths.listed("; ")
        },
        linear = TOLERANCE.linear()
    )
}

/// Why the mesh compiler refused a body, which leaves it unmeasured.
///
/// A body whose surface needs more steps round an axis than the kernel
/// takes (4096 a turn) to stay within the chord tolerance is refused with
/// `BudgetExceeded` rather than meshed more coarsely (axiolid/kernel#231):
/// its mesh would break the deviation declared for it, so it is not
/// measured at all.
fn compilation_refused(error: &GeomError) -> String {
    match error {
        GeomError::BudgetExceeded { resource } => message!(
            "mesh compilation refused: keeping the surface within the {linear} m chord tolerance needs more {resource} than the kernel's budget allows, and a coarser mesh would break that tolerance",
            linear = TOLERANCE.linear(),
            resource
        ),
        error => message!("mesh compilation refused: {error}", error = error.worded()),
    }
}

/// The frame a space's body is placed in, as lowering places it: the world
/// coordinate system of its body representation's context above its
/// placement. A space with no body representation has only its placement;
/// its coverage is refused for want of a body anyway.
fn space_frame(
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    linear: &Linear,
    space: &ObjectId,
) -> Result<Transform, String> {
    let entity = entity_id(space).ok_or("the space is not a STEP instance")?;
    if let Some(reason) = linear.refusal(model, entity) {
        return Err(reason);
    }
    match ifc_geometry::product_representation_frame_with_evaluator(
        model,
        units,
        entity,
        RepresentationPurpose::Body,
        &EVALUATOR,
        CACHED_POSITIONS,
    ) {
        Ok(Some(frame)) => Ok(frame),
        Ok(None) => world_transform(model, units, entity).map_err(|error| error.worded()),
        Err(error) => Err(error.worded()),
    }
}

/// One product's meshed body.
#[derive(Clone, Debug)]
struct Body {
    mesh: axiolid_mesh::TriMesh,
    /// How the mesh stands for the body.
    fit: Fit,
    /// The exact boundary built from the same graph.
    boundary: Boundary,
    /// The elevations the same graph states exactly
    /// (`certified_vertical_extent`), for a tessellated mesh whose
    /// construction states them.
    height: Option<VerticalExtentBounds>,
    /// Openings taken as already applied to the body, with the reason
    /// ([`applied`]); empty when every opening was subtracted.
    applied: Vec<(ObjectId, &'static str)>,
    /// What lowering reported as taken as applied, before [`applied`]
    /// names it.
    taken: Vec<ifc_geometry::lower::TakenAsApplied>,
}

/// The exact boundary of a [`Body`].
#[derive(Clone, Debug)]
enum Boundary {
    /// None: not asked for, or not exactly constructible.
    None,
    /// That of a tessellated body.
    Built(Box<ExactBoundary>),
    /// One of a planar body may be built, from the graph its mesh was built of.
    /// Its mesh is exact already, so it serves only beside a tessellated body
    /// that has one ([`with_boundaries`]), and building it costs more than
    /// meshing does.
    Later,
}

/// `body` with the openings taken as applied named under the source of
/// `host`, each with its reason. An opening taken for a reason this bridge
/// does not know leaves the host unmeasured, naming it.
fn applied(host: &ObjectId, body: Option<Body>) -> Meshed {
    let Some(mut body) = body else {
        return Ok(None);
    };
    for taken in std::mem::take(&mut body.taken) {
        let opening = format!("#{}", taken.opening.0);
        let Some(reason) = applied_reason(taken.reason) else {
            return Err(message!(
                "the opening {opening} is taken as already applied for a reason this bridge does not know: {reason}",
                opening,
                reason = axioval_ir::wording::debugged(&taken.reason)
            ));
        };
        let opening = ObjectId::new(host.source.clone(), opening).map_err(|error| {
            message!(
                "the opening #{opening}: {error}",
                opening = taken.opening.0,
                error
            )
        })?;
        body.applied.push((opening, reason));
    }
    Ok(Some(body))
}

/// One product's body, as [`mesh`] returns it.
type Meshed = Result<Option<Body>, String>;

/// Gives each kept mesh its product's colour (#380). One resolver per model,
/// built only when meshes are kept. A model whose resolver cannot be built,
/// or a product it refuses, leaves the colour `None` and is recorded with
/// the reason (#472); a product that states no colour is not.
fn colour_meshes(
    parsed: &BTreeMap<SourceId, Parsed>,
    meshes: &mut BTreeMap<ObjectId, KeptMesh>,
    unreadable: &mut Vec<(SourceId, String)>,
    refused: &mut Vec<(ObjectId, String)>,
    is_city: impl Fn(&SourceId) -> bool,
) {
    // A city model's materials are not read, so its meshes have no colour.
    let sources: BTreeSet<SourceId> = meshes
        .keys()
        .map(|id| id.source.clone())
        .filter(|source| !is_city(source))
        .collect();
    let mut resolvers: BTreeMap<SourceId, openbim_ifc::ColourResolver<'_>> = BTreeMap::new();
    for source in sources {
        let Some(parsed) = parsed.get(&source) else {
            continue;
        };
        match openbim_ifc::ColourResolver::new(&parsed.model) {
            Ok(resolver) => {
                resolvers.insert(source, resolver);
            }
            Err(error) => unreadable.push((source, axioval_ir::wording::quoted(&error))),
        }
    }
    for (id, mesh) in meshes {
        let Some((resolver, entity)) = resolvers.get(&id.source).zip(entity_id(id)) else {
            continue;
        };
        mesh.colour = match resolver.product_colour(entity) {
            Ok(colour) => colour.map(|colour| KeptColour {
                rgb: colour.rgb,
                transparency: colour.transparency,
            }),
            Err(error) => {
                refused.push((id.clone(), axioval_ir::wording::quoted(&error)));
                None
            }
        };
    }
}

/// A mesh's triangles kept for display, in model coordinates: a mesh
/// measured in a local frame is moved back by its `origin` (#372). `None`
/// when a position is not finite or a triangle names a vertex that does
/// not exist.
fn kept_mesh(mesh: &axiolid_mesh::TriMesh, origin: LocalOrigin) -> Option<KeptMesh> {
    let positions: Vec<[f64; 3]> = mesh
        .positions
        .iter()
        .map(|p| origin.point_to_model([p.x, p.y, p.z]))
        .collect();
    let triangles: Vec<[u32; 3]> = mesh.triangles().collect();
    let finite = positions.iter().flatten().all(|c| c.is_finite());
    let indexed = triangles
        .iter()
        .flatten()
        .all(|&index| (index as usize) < positions.len());
    (finite && indexed).then_some(KeptMesh {
        positions,
        triangles,
        colour: None,
    })
}

fn entity_id(id: &ObjectId) -> Option<EntityId> {
    id.local_id.strip_prefix('#')?.parse().ok().map(EntityId)
}

/// `IfcProduct.Representation`.
const PRODUCT_REPRESENTATION: usize = 6;

/// The world box, in metres, that a product's `Box` representation states:
/// every `IfcBoundingBox` item's eight corners placed as the product's
/// representations are (the context's `WorldCoordinateSystem` above the
/// placement chain) and enclosed. A box is authored in the
/// representation's own axes, so its corners are placed one by one, never
/// its corner and extents as world axes.
///
/// `None` when the product states no box or any part of it cannot be read:
/// an unmeasured product without one may be anywhere.
fn stated_box(
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    linear: &Linear,
    product: EntityId,
) -> Option<([f64; 3], [f64; 3])> {
    if linear.refusal(model, product).is_some() {
        return None;
    }
    let shape =
        ifc_geometry::Slots::new(product, model.get(product)?).opt_ref(PRODUCT_REPRESENTATION)?;
    let representations = ifc_geometry::ProductShape::new(shape, model.get(shape)?)
        .representations()
        .ok()?;
    let placement = world_transform(model, units, product).ok()?;
    let mut bound: Option<([f64; 3], [f64; 3])> = None;
    for id in representations {
        let representation = ifc_geometry::Representation::new(id, model.get(id)?);
        if !representation
            .identifier()
            .is_some_and(|identifier| identifier.eq_ignore_ascii_case("Box"))
        {
            continue;
        }
        let frame = context_frame(model, units, id)?.compose(&placement);
        for item in representation.items().ok()? {
            let entity = model.get(item)?;
            if !entity.type_name.eq_ignore_ascii_case("IFCBOUNDINGBOX") {
                return None;
            }
            let item = ifc_geometry::solid::BoundingBox::new(item, entity);
            let corner = item.corner_point(model).ok()?.coordinates_3d().ok()?;
            let size = item.checked_dimensions().ok()?;
            for index in 0..8 {
                let local: [f64; 3] = std::array::from_fn(|axis| {
                    let far = (index >> axis) & 1 == 1;
                    units.length(corner[axis] + if far { size[axis] } else { 0.0 })
                });
                let world = frame.apply(local);
                if world.iter().any(|value| !value.is_finite()) {
                    return None;
                }
                bound = Some(match bound {
                    None => (world, world),
                    Some((min, max)) => (
                        std::array::from_fn(|axis| min[axis].min(world[axis])),
                        std::array::from_fn(|axis| max[axis].max(world[axis])),
                    ),
                });
            }
        }
    }
    bound
}

/// One product's net body (openings subtracted, or taken as applied as
/// `net` says), whether it is exact, and with `boundary` its exact boundary
/// where the lowered graph has one.
fn mesh(
    backend: &Compiler,
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    linear: &Linear,
    product: EntityId,
    boundary: bool,
    net: NetOptions,
) -> Meshed {
    mesh_less(backend, model, units, linear, product, boundary, net, &[])
}

/// [`mesh`], with the `Body` of each of `openings` subtracted from the net
/// body as well, in the order given: the openings voiding a whole the
/// product is a part of, which cut it (#223). Each is lowered by its own
/// placement and subtracted in world coordinates; a product whose net body
/// is several solids, or an opening whose `Body` is, is refused by the
/// graph by name, never cut in part.
#[allow(clippy::too_many_arguments)] // `mesh`'s inputs and the openings
fn mesh_less(
    backend: &Compiler,
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    linear: &Linear,
    product: EntityId,
    boundary: bool,
    net: NetOptions,
    openings: &[EntityId],
) -> Meshed {
    let net_options = net;
    let Some((graph, root, net)) =
        lowered_less(backend, model, units, linear, product, net, openings)?
    else {
        return if openings.is_empty() {
            Ok(None)
        } else {
            Err("it has no body to subtract the openings from".into())
        };
    };
    let reach = std::iter::once(&product)
        .chain(openings)
        .map(|object| chain::placement_reach(model, units, *object))
        .fold(0.0_f64, f64::max);
    let (mesh, fit) = match compile(backend, &graph, root, reach) {
        // Removed whole only by the openings of a whole it is part of (its
        // own net body was measured before): not its own openings' voided
        // body (#310); the caller names the whole's openings.
        Err(reason) if reason == NO_TRIANGLES && !openings.is_empty() => {
            return Err("nothing of it is left outside the openings".into());
        }
        Err(reason) if reason == NO_TRIANGLES && !net.subtractions.is_empty() => {
            return Err(
                if gross_has_triangles(backend, model, units, product, net_options) {
                    voided_body_reason(net.subtractions.len())
                } else {
                    reason
                },
            );
        }
        compiled => compiled?,
    };
    // Built from the graph the mesh was compiled from, so it carries the
    // same placement; anything without an exact construction keeps its
    // mesh alone.
    let boundary = match fit {
        _ if !boundary => Boundary::None,
        Fit::Exact => Boundary::Later,
        Fit::Within(_) => axioval_axiolid::exact_boundary(&graph, root)
            .map_or(Boundary::None, |boundary| {
                Boundary::Built(Box::new(boundary))
            }),
    };
    // A tessellated body's height, where its construction states it
    // exactly whatever its plan profile (#393): a curved slab's flat top
    // then stays at the floor instead of rising its chord deviation.
    let height = matches!(fit, Fit::Within(_))
        .then(|| certified_vertical_extent(&graph, root).ok())
        .flatten();
    Ok(Some(Body {
        mesh,
        fit,
        boundary,
        height,
        applied: Vec::new(),
        taken: net.taken_as_applied,
    }))
}

/// The graph [`mesh_less`] compiles, with its root and what its own openings
/// did; `None` without a body.
#[allow(clippy::type_complexity)] // The three are taken apart at once.
fn lowered_less(
    backend: &Compiler,
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    linear: &Linear,
    product: EntityId,
    net: NetOptions,
    openings: &[EntityId],
) -> Result<Option<(GeometryGraph, NodeId, ifc_geometry::lower::NetLowering)>, String> {
    if let Some(reason) = std::iter::once(&product)
        .chain(openings)
        .find_map(|object| linear.refusal(model, *object))
    {
        return Err(reason);
    }
    let mut session = session(model, units);
    let Some(net) = lower_product_net_with(&mut session, product, net).map_err(|e| e.worded())?
    else {
        return Ok(None);
    };
    let (graph, root) = less_openings(backend, session, net.root, openings)?;
    Ok(Some((graph, root, net)))
}

/// Whether `product`'s gross `Body`, before its openings are subtracted,
/// compiles to a mesh with triangles: then a net body that compiles to none
/// was removed whole by the openings (model data, [`VOIDED_BODY`]). The
/// exact compiler that found the net body empty is the one every other
/// measurement trusts; anything refused here keeps the plain reason.
fn gross_has_triangles(
    backend: &Compiler,
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    product: EntityId,
    net: NetOptions,
) -> bool {
    let mut session = session(model, units);
    let Ok(Some(net)) = lower_product_net_with(&mut session, product, net) else {
        return false;
    };
    let Ok(lowered) = session.finish(net.gross) else {
        return false;
    };
    let reach = chain::placement_reach(model, units, product);
    compile_near(backend, &lowered.graph, lowered.root, reach)
        .is_ok_and(|(mesh, _)| mesh.triangle_count() > 0)
}

/// The world box that `product`'s gross `Body`, before the openings voiding
/// it are subtracted, lies within, for a product whose net body is
/// unmeasured (#301). The net body is the gross body less its openings,
/// so it lies inside the gross body's extent: the gross mesh's extent,
/// grown by the deviation certified for it when it is tessellated.
///
/// `None` when the product has no opening to subtract (its gross body is
/// the net one that failed) or its gross body is refused too.
fn gross_bound(
    backend: &Compiler,
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    linear: &Linear,
    product: EntityId,
    net: NetOptions,
) -> Option<([f64; 3], [f64; 3])> {
    if linear.refusal(model, product).is_some() {
        return None;
    }
    let mut session = session(model, units);
    let net = lower_product_net_with(&mut session, product, net).ok()??;
    if net.subtractions.is_empty() {
        return None;
    }
    let lowered = session.finish(net.gross).ok()?;
    let reach = chain::placement_reach(model, units, product);
    let (mesh, grown) = compile_near(backend, &lowered.graph, lowered.root, reach).ok()?;
    let mut positions = mesh.positions.iter().copied();
    let first = positions.next()?;
    let (min, max) = positions.fold((first, first), |(min, max), p| (min.min(p), max.max(p)));
    let (min, max) = ((min - grown).to_array(), (max + grown).to_array());
    min.iter()
        .chain(&max)
        .all(|value| value.is_finite())
        .then_some((min, max))
}

/// A closed solid an unmeasured product's net body lies within (#401):
/// the first subject of its differences, outermost first, the mesh
/// compiler measures with a certified bound
/// ([`axioval_axiolid::difference_subjects`]): its gross body before its
/// openings, else an authored difference's subject. A difference only
/// removes material from its subject. The subject is compiled in its own
/// frame and placed by the transform above it; under a scale its
/// deviation grows by the placement's largest stretch (bounded by the
/// Frobenius norm of its linear part) and the coordinates' rounding, as
/// [`placed`] counts it. Its elevations are the net body's certified ones
/// (`certified_vertical_extent` reads a difference within its subject).
///
/// With it, the corners of the subject the net body surely keeps
/// ([`kept_corners`], #526).
///
/// `None` when the body is no difference, or no subject is measured.
fn enclosure(
    backend: &Compiler,
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    linear: &Linear,
    product: EntityId,
    net: NetOptions,
) -> Option<(Body, Vec<[f64; 3]>)> {
    /// Subjects compiled before giving up: each is a body the compiler
    /// may refuse at length.
    const MOST_SUBJECTS: usize = 4;
    if linear.refusal(model, product).is_some() {
        return None;
    }
    let mut session = session(model, units);
    let net = lower_product_net_with(&mut session, product, net).ok()??;
    let lowered = session.finish(net.root).ok()?;
    let reach = chain::placement_reach(model, units, product);
    let height = certified_vertical_extent(&lowered.graph, lowered.root).ok();
    for (subject, transform) in difference_subjects(&lowered.graph, lowered.root)
        .into_iter()
        .take(MOST_SUBJECTS)
    {
        let Ok((mut mesh, fit)) = compile(backend, &lowered.graph, subject, reach) else {
            continue;
        };
        let fit = if transform == axiolid_core::Transform3::IDENTITY {
            fit
        } else {
            let stretch = [
                axiolid_core::Vec3::X,
                axiolid_core::Vec3::Y,
                axiolid_core::Vec3::Z,
            ]
            .iter()
            .map(|axis| transform.transform_vector3(*axis).length_squared())
            .sum::<f64>()
            .sqrt();
            for point in &mut mesh.positions {
                *point = transform.transform_point3(*point);
            }
            match fit {
                Fit::Exact => placed(&mesh, Fit::Exact, reach),
                Fit::Within(deviation) => {
                    placed(&mesh, Fit::Within((deviation * stretch).next_up()), reach)
                }
            }
        };
        if !finite_mesh(&mesh) {
            continue;
        }
        let kept = kept_corners(backend, &lowered.graph, lowered.root, subject, &mesh);
        return Some((
            Body {
                mesh,
                fit,
                boundary: Boundary::None,
                height,
                applied: Vec::new(),
                taken: Vec::new(),
            },
            kept,
        ));
    }
    None
}

/// The corners of `mesh`, the placed mesh of `subject`, that the difference
/// `root` surely keeps: where the subject is a planar solid its mesh's
/// corners are its own, whatever way a warped face is read, and one that
/// lies outside every tool subtracted from it, clear of the tool's surface
/// by more than that lies from its mesh, has material of the subject beside
/// it that no tool takes. So the net body reaches it, though nobody can say
/// what shape it has (#526).
///
/// Empty where the subject or a tool is curved, a tool is refused, or a
/// union or clip lies between: nothing is then known to be kept.
fn kept_corners(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
    subject: NodeId,
    mesh: &axiolid_mesh::TriMesh,
) -> Vec<[f64; 3]> {
    /// Corners times tool triangles compared before giving up.
    const MOST_WORK: usize = 10_000_000;
    let mut budget = NODE_BUDGET;
    if !planar(graph, subject, &mut budget) {
        return Vec::new();
    }
    let mut kept: Vec<[f64; 3]> = Vec::new();
    let mut seen = BTreeSet::new();
    for &index in &mesh.indices {
        if seen.insert(index)
            && let Some(point) = mesh.positions.get(index as usize)
        {
            kept.push(point.to_array());
        }
    }
    let mut transform = axiolid_core::Transform3::IDENTITY;
    let mut id = root;
    let mut work = 0;
    while id != subject {
        match graph.get(id) {
            Some(GeometryNode::Instance(instance)) => {
                transform *= instance.transform;
                id = instance.source;
            }
            Some(GeometryNode::Collection(children)) if children.len() == 1 => id = children[0],
            Some(GeometryNode::SolidOperation(SolidOperation::Boolean {
                left,
                right,
                operator: BooleanOperator::Difference,
            })) => {
                let Ok((tool, Certified::Fit(fit))) = compile_unplaced(backend, graph, *right)
                else {
                    return Vec::new();
                };
                if !planar(graph, *right, &mut budget)
                    || !axiolid_mesh::audit_mesh(&tool, TOLERANCE).is_closed_two_manifold()
                {
                    return Vec::new();
                }
                work += kept.len() * tool.triangle_count();
                if work > MOST_WORK {
                    return Vec::new();
                }
                let stretch = transform
                    .matrix3
                    .to_cols_array()
                    .iter()
                    .map(|v| v * v)
                    .sum::<f64>();
                let clear = fit_deviation(fit).unwrap_or(0.0) * stretch.sqrt() + 2.0 * ON_SURFACE;
                let corner =
                    |index: u32| transform.transform_point3(tool.positions[index as usize]);
                let triangles: Vec<[axiolid_core::Point3; 3]> = tool
                    .indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| t.map(corner))
                    .collect();
                kept.retain(|point| {
                    let at = axiolid_core::Point3::from_array(*point);
                    let turns = winding(
                        triangles.iter().map(|t| t.map(|corner| corner.to_array())),
                        *point,
                    );
                    turns.abs() < 0.1
                        && triangles.iter().all(|triangle| {
                            // A triangle without area bounds nothing its
                            // neighbours do not.
                            axiolid_measure::closest_point_on_triangle(at, *triangle)
                                .map_or(true, |nearest| (nearest - at).length() > clear)
                        })
                });
                id = *left;
            }
            _ => return Vec::new(),
        }
    }
    kept
}

/// Whether every coordinate of `mesh` is finite.
fn finite_mesh(mesh: &axiolid_mesh::TriMesh) -> bool {
    mesh.positions
        .iter()
        .all(|point| point.x.is_finite() && point.y.is_finite() && point.z.is_finite())
}

/// The chord deviation a fit declares, `None` when the mesh is exact.
fn fit_deviation(fit: Fit) -> Option<f64> {
    match fit {
        Fit::Exact => None,
        Fit::Within(deviation) => Some(deviation),
    }
}

/// The void of an opening taken as already applied: its `Reference`
/// solid, every item of every `Reference` representation placed as its
/// representations are (the context's world coordinate system above the
/// placement chain) and compiled as a body is. An opening with any other
/// representation was never taken as applied, so one here is refused, as
/// is a `Reference` that is not a closed solid (#473).
fn reference_void(
    backend: &Compiler,
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    linear: &Linear,
    opening: EntityId,
) -> Void {
    if let Some(reason) = linear.refusal(model, opening) {
        return Err(reason);
    }
    let entity = model
        .get(opening)
        .ok_or_else(|| message!("the opening {opening} does not exist", opening))?;
    let shape = ifc_geometry::Slots::new(opening, entity)
        .opt_ref(PRODUCT_REPRESENTATION)
        .ok_or("the opening has no representation")?;
    let representations = ifc_geometry::ProductShape::new(
        shape,
        model
            .get(shape)
            .ok_or_else(|| message!("the representation {shape} does not exist", shape))?,
    )
    .representations()
    .map_err(|error| error.worded())?;
    let placement = world_transform(model, units, opening).map_err(|error| error.worded())?;
    let mut session = session(model, units);
    let mut roots = Vec::new();
    for id in representations {
        let representation = ifc_geometry::Representation::new(
            id,
            model
                .get(id)
                .ok_or_else(|| message!("the representation {id} does not exist", id))?,
        );
        if representation.identifier().as_deref() != Some("Reference") {
            return Err(message!(
                "the representation {id} of the opening is not 'Reference'",
                id
            ));
        }
        let frame = context_frame(model, units, id)
            .ok_or_else(|| message!("the context of the representation {id} is unreadable", id))?
            .compose(&placement);
        for item in representation.items().map_err(|error| error.worded())? {
            roots.push(
                lower_representation_item(&mut session, item, frame)
                    .map_err(|error| error.worded())?,
            );
        }
    }
    let root = match roots.as_slice() {
        [] => return Err("the opening's Reference representation holds no item".into()),
        [root] => *root,
        _ => session
            .node_for(opening, GeometryNode::Collection(roots))
            .map_err(|error| error.worded())?,
    };
    let lowered = session.finish(root).map_err(|error| error.worded())?;
    let reach = chain::placement_reach(model, units, opening);
    let (mesh, fit) = compile(backend, &lowered.graph, lowered.root, reach)?;
    // A void is a solid: the audit, never the label, says it is closed.
    if !axiolid_mesh::audit_mesh(&mesh, TOLERANCE).is_closed_two_manifold() {
        return Err("the opening's Reference representation is not a closed solid".into());
    }
    Ok((mesh, fit))
}

/// The frame a representation's context places it in: the context's
/// `WorldCoordinateSystem` in metres, the identity when it states none;
/// `None` when it cannot be read.
fn context_frame(
    model: &Model,
    units: &ifc_geometry::units::UnitScale,
    representation: EntityId,
) -> Option<Transform> {
    match ifc_geometry::context_of(model, representation)
        .and_then(|context| context.world_coordinate_system(model))
    {
        Some(system) => Some(
            ifc_geometry::resource::placement::axis_placement_transform(
                model,
                system,
                model.get(system)?,
            )
            .ok()?
            .to_metres(units),
        ),
        None => Some(Transform::identity()),
    }
}

/// Whether every face under `id` is planar, so its mesh is its exact shape.
///
/// Conservative: only structures known to stay planar count, and anything
/// else, including an exhausted budget, is treated as curved. A planar
/// product mis-called curved only loses exactness; the reverse would present
/// a chord approximation as exact.
fn planar(graph: &GeometryGraph, id: NodeId, budget: &mut usize) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    let Some(node) = graph.get(id) else {
        return false;
    };
    match node {
        GeometryNode::TriMesh(_)
        | GeometryNode::PolygonMesh(_)
        | GeometryNode::BoundingBox(_)
        | GeometryNode::HalfSpace(_)
        | GeometryNode::Primitive(Primitive::Block { .. }) => true,
        // An affine placement maps planes to planes.
        GeometryNode::Instance(instance) => planar(graph, instance.source, budget),
        GeometryNode::Collection(children) => {
            children.iter().all(|child| planar(graph, *child, budget))
        }
        GeometryNode::SolidOperation(SolidOperation::Extrusion { profile, .. }) => {
            planar(graph, *profile, budget)
        }
        GeometryNode::SolidOperation(SolidOperation::Boolean { left, right, .. }) => {
            planar(graph, *left, budget) && planar(graph, *right, budget)
        }
        // A plane cut down to the prism of a polygon, along its normal or
        // along the boundary's `z` (axiolid/kernel#321): planes only, for
        // a prism oblique to the plane and a non-convex polygon too. Since
        // ifc-geometry 0.28 every `IfcPolygonalBoundedHalfSpace` arrives
        // along `z` (openbimrs/ifc#515); a boundary with an arc sweeps a
        // cylinder and is curved.
        GeometryNode::SolidOperation(
            SolidOperation::BoundedHalfSpace {
                half_space,
                boundary,
                ..
            }
            | SolidOperation::BoundedHalfSpaceAlongZ {
                half_space,
                boundary,
                ..
            },
        ) => {
            planar(graph, *half_space, budget)
                && matches!(
                    graph.get(*boundary),
                    Some(GeometryNode::Curve2(Curve2::Line(_) | Curve2::Polyline(_)))
                )
        }
        GeometryNode::Profile(profile) => polygonal(profile),
        // A plane bounded by straight boundaries (a space boundary's
        // connection surface): its triangles are the region.
        GeometryNode::SurfaceRelation(SurfaceRelation::CurveBounded {
            basis, boundaries, ..
        }) => {
            matches!(
                graph.get(*basis),
                Some(GeometryNode::Surface(Surface::Plane(_)))
            ) && boundaries.iter().all(|boundary| {
                matches!(
                    graph.get(*boundary),
                    Some(
                        GeometryNode::Curve3(Curve3::Line(_) | Curve3::Polyline(_))
                            | GeometryNode::Curve2(Curve2::Line(_) | Curve2::Polyline(_))
                    )
                )
            })
        }
        // A faceted B-rep: every face on a plane (or given only by its
        // polygon, which IFC requires to be planar) and every edge straight.
        GeometryNode::BRep(brep) => {
            brep.faces().iter().all(|face| {
                face.surface.is_none_or(|surface| {
                    matches!(
                        graph.get(surface),
                        Some(GeometryNode::Surface(Surface::Plane(_)))
                    )
                })
            }) && brep.edges().iter().all(|edge| {
                edge.curve.is_none_or(|curve| {
                    matches!(
                        graph.get(curve),
                        Some(GeometryNode::Curve3(Curve3::Line(_) | Curve3::Polyline(_)))
                    )
                })
            })
        }
        _ => false,
    }
}

fn polygonal(profile: &Profile) -> bool {
    let straight = |curve: &Curve2| matches!(curve, Curve2::Line(_) | Curve2::Polyline(_));
    let sharp = |radius: Option<f64>| radius.is_none_or(|r| r == 0.0);
    match profile {
        Profile::Rectangle(rectangle) => {
            sharp(rectangle.outer_radius) && sharp(rectangle.inner_radius)
        }
        // A section meshes from its exact contour (axiolid-mesh-compile
        // 0.3.5): straight edges, sloped ones included, are exact and only
        // its fillets and rounded edges are chorded.
        Profile::Section(section) => match section {
            SectionProfile::I {
                fillet_radius,
                flange_edge_radius,
                ..
            } => sharp(*fillet_radius) && sharp(*flange_edge_radius),
            SectionProfile::AsymmetricI {
                bottom_fillet_radius,
                bottom_flange_edge_radius,
                top_fillet_radius,
                top_flange_edge_radius,
                ..
            } => [
                bottom_fillet_radius,
                bottom_flange_edge_radius,
                top_fillet_radius,
                top_flange_edge_radius,
            ]
            .into_iter()
            .all(|radius| sharp(*radius)),
            SectionProfile::L {
                fillet_radius,
                edge_radius,
                ..
            }
            | SectionProfile::U {
                fillet_radius,
                edge_radius,
                ..
            }
            | SectionProfile::Z {
                fillet_radius,
                edge_radius,
                ..
            } => sharp(*fillet_radius) && sharp(*edge_radius),
            SectionProfile::T {
                fillet_radius,
                flange_edge_radius,
                web_edge_radius,
                ..
            } => sharp(*fillet_radius) && sharp(*flange_edge_radius) && sharp(*web_edge_radius),
            SectionProfile::C {
                internal_fillet_radius,
                ..
            } => sharp(*internal_fillet_radius),
            SectionProfile::Trapezium { .. } => true,
            _ => false,
        },
        Profile::Contour(contour) => std::iter::once(&contour.outer)
            .chain(&contour.holes)
            .flat_map(|ring| &ring.segments)
            .all(|segment| straight(&segment.curve)),
        Profile::Derived { basis, .. } => polygonal(basis),
        Profile::Composite(parts) => parts.iter().all(polygonal),
        _ => false,
    }
}

/// Each source's spatial tree, with what it places twice.
///
/// Storeys come from each source's own spatial tree, so an object's storey
/// is always one of its own model's. An element the file places twice, or
/// anything under a structure aggregated twice, gets no storey: the tree
/// keeps one of the two parents, and a guessed storey would move floor area
/// between storeys without saying so.
struct Trees<'p>(BTreeMap<&'p SourceId, (SpatialTree, BTreeSet<EntityId>)>);

impl<'p> Trees<'p> {
    fn new(parsed: &'p BTreeMap<SourceId, Parsed>) -> Self {
        Self(
            parsed
                .iter()
                .map(|(source, Parsed { model, .. })| {
                    let tree = SpatialTree::build(model);
                    let ambiguous: BTreeSet<EntityId> = tree
                        .anomalies()
                        .iter()
                        .filter_map(|anomaly| match anomaly {
                            SpatialAnomaly::ContainedTwice { element, .. } => Some(*element),
                            SpatialAnomaly::AggregatedTwice { child, .. } => Some(*child),
                            _ => None,
                        })
                        .collect();
                    (source, (tree, ambiguous))
                })
                .collect(),
        )
    }

    /// The storey `id` is on, if the tree places it on one, once.
    fn storey_of(&self, id: &ObjectId) -> Option<ObjectId> {
        let entity = entity_id(id)?;
        let (tree, ambiguous) = self.0.get(&id.source)?;
        let mut chain = vec![entity];
        chain.extend(tree.container_of(entity));
        let start = *chain.last()?;
        chain.extend(tree.ancestors(start));
        if chain.iter().any(|link| ambiguous.contains(link)) {
            return None;
        }
        chain
            .into_iter()
            .skip(1)
            .find(|link| {
                tree.node(*link)
                    .is_some_and(|node| node.kind == SpatialKind::Storey)
            })
            .map(|storey| ObjectId {
                source: id.source.clone(),
                local_id: storey.to_string(),
            })
    }
}

/// Walking surfaces over `geometry`, with the floors a stair may start from
/// (#517) and lead to (#533): every slab and space, every stair and flight,
/// every storey's elevation as `spans-level` reads it, and each stair's and
/// flight's own storey. A flight is on the storey of the stair it is a part of; one of
/// several wholes is on none.
fn walking_service(
    parsed: &BTreeMap<SourceId, Parsed>,
    geometry: &AxiolidGeometry,
    kinds: &BTreeMap<ObjectId, String>,
    holding: &BTreeMap<ObjectId, Vec<ObjectId>>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
) -> AxiolidWalkingSurfaceService {
    /// Wholes climbed from a part before giving up on a cyclic model.
    const MOST_WHOLES: usize = 8;
    let trees = Trees::new(parsed);
    let mut service = AxiolidWalkingSurfaceService::new(geometry.clone());
    for id in kinds.keys() {
        if is_a(id, "IfcSlab") {
            service = service.with_slab(id.clone());
        } else if is_a(id, "IfcSpace") {
            service = service.with_space(id.clone());
        } else if is_a(id, "IfcBuildingStorey") {
            if let Some((entity, source)) = entity_id(id).zip(parsed.get(&id.source))
                && let Ok(height) = storey_height(source, entity)
            {
                service = service.with_storey(id.clone(), height);
            }
        } else if is_stair(id, is_a) {
            service = service.with_stair(id.clone());
            let mut at = id;
            let mut storey = trees.storey_of(at);
            for _ in 0..MOST_WHOLES {
                let (None, Some([whole])) = (&storey, holding.get(at).map(Vec::as_slice)) else {
                    break;
                };
                at = whole;
                storey = trees.storey_of(at);
            }
            let Some(storey) = storey else { continue };
            let Some((entity, source)) = entity_id(&storey).zip(parsed.get(&id.source)) else {
                continue;
            };
            let height = storey_height(source, entity);
            service = service.with_storey_elevation(id.clone(), storey, height);
        }
    }
    service
}

/// Space validation needs roles and storeys ([`Trees`]), which are IFC
/// facts.
fn space_service(
    parsed: &BTreeMap<SourceId, Parsed>,
    geometry: &AxiolidGeometry,
    source: &SourceId,
    kinds: &BTreeMap<ObjectId, String>,
    is_a: &impl Fn(&ObjectId, &str) -> bool,
) -> AxiolidSpaceService {
    let trees = Trees::new(parsed);
    let mut service = AxiolidSpaceService::new(geometry.clone(), source.clone());
    for id in kinds.keys() {
        let (Some(entity), Some((tree, _))) = (entity_id(id), trees.0.get(&id.source)) else {
            continue;
        };
        if is_a(id, "IfcSpace") {
            service = service.with_space(id.clone());
        } else if is_a(id, "IfcSlab") {
            service = service.with_slab(id.clone());
        } else if is_a(id, "IfcRoof") {
            service = service.with_roof(id.clone());
        } else if is_a(id, "IfcBuilding") {
            service = service.with_building(id.clone());
        }
        let is_structure = tree.node(entity).is_some();
        if (!is_structure || is_a(id, "IfcSpace"))
            && !geometry.has_no_body(id)
            && let Some(storey) = trees.storey_of(id)
        {
            service = service.with_storey(id.clone(), storey);
        }
    }
    service
}

#[cfg(test)]
mod tests {
    use super::attach;
    use axioval_engine::{
        MetricPoint, MetricRouteOutcome, MetricRouteRequest, MetricRoutingServiceHandle,
        MobilityProfile, WalkabilityRequest, WalkabilityRouteOutcome, WalkabilityServiceHandle,
    };
    use axioval_ifc::import_ifc_session;
    use axioval_ir::ObjectId;

    /// The reason a host's openings remove its whole body is told apart
    /// from an empty compilation and from anything else (#310).
    #[test]
    fn only_openings_removing_the_whole_body_read_as_a_voided_body() {
        assert!(super::voided_body(&super::voided_body_reason(1)));
        assert!(super::voided_body(&super::voided_body_reason(12)));
        assert_eq!(
            super::voided_body_reason(2),
            "its openings remove its whole body: nothing is left once the 2 opening(s) \
             voiding it are subtracted"
        );
        for other in [
            super::NO_TRIANGLES,
            "its openings remove its whole body: nothing is left once the x opening(s) \
             voiding it are subtracted",
            "its openings remove its whole body",
        ] {
            assert!(!super::voided_body(other), "{other}");
        }
    }

    /// Only the compiler's refusals of a face ring that crosses or runs
    /// back along itself are model data (#298); a ring overlapping itself
    /// (a keyhole, axiolid/kernel#270), a triangulation finding no ear
    /// (axiolid/kernel#269) and refusals of anything but a face are not.
    #[test]
    fn only_a_face_ring_crossing_or_folding_back_is_model_data() {
        use super::self_intersecting_face as defect;
        let refused = "mesh compilation refused: invalid geometry input: ";
        for (reason, expected) in [
            (
                "planar face cannot be triangulated: profile outer ring intersects itself",
                Some("crosses itself"),
            ),
            (
                "authored polygon face 0 cannot be triangulated: its rings do not bound a \
                 region: profile outer ring intersects itself",
                Some("crosses itself"),
            ),
            (
                "planar face cannot be triangulated: profile outer ring folds back on itself \
                 at vertex 6",
                Some("runs back along itself"),
            ),
            (
                "authored polygon face 3 cannot be triangulated: its rings do not bound a \
                 region: profile hole 2 intersects itself",
                Some("crosses itself"),
            ),
            (
                "authored polygon face 21 cannot be triangulated: its rings do not bound a \
                 region: profile outer ring overlaps itself",
                None,
            ),
            (
                "planar face cannot be triangulated: profile hole 0 touches or crosses the \
                 outer ring",
                None,
            ),
            ("profile outer ring intersects itself", None),
            (
                "planar face cannot be triangulated: profile outer ring folds back on itself \
                 at vertex x",
                None,
            ),
        ] {
            assert_eq!(defect(&format!("{refused}{reason}")), expected, "{reason}");
        }
        assert_eq!(
            defect(
                "mesh compilation refused: numerically degenerate input: planar face cannot be \
                 triangulated: profile triangulation found no ear among 5 remaining vertices"
            ),
            None
        );
        assert_eq!(
            defect("profile outer ring intersects itself"),
            None,
            "not a mesh compilation refusal"
        );
    }

    /// Rooms `#16` (x 0..4) and `#26` (x 4.2..8.2) with a 0.9 m door body
    /// `#40` in the gap between them, and nothing else.
    fn rooms_and_door() -> String {
        let body = |first: u32, x: f64, y: f64, dx: f64, dy: f64, depth: f64| {
            let [point, position, profile, solid, shape] = [0, 1, 2, 3, 4].map(|o| first + o);
            format!(
                "#{point}=IFCCARTESIANPOINT(({x},{y}));\n\
                 #{position}=IFCAXIS2PLACEMENT2D(#{point},$);\n\
                 #{profile}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{position},{dx},{dy});\n\
                 #{solid}=IFCEXTRUDEDAREASOLID(#{profile},#2,#4,{depth});\n\
                 #{shape}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{solid}));\n\
                 #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}));\n",
                first + 5
            )
        };
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #3=IFCLOCALPLACEMENT($,#2);\n\
             #4=IFCDIRECTION((0.,0.,1.));\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #9001=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #9002=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
             #9003=IFCUNITASSIGNMENT((#9001,#9002));\n\
             #9004=IFCPROJECT('0000000000000000009004',$,'P',$,$,$,$,(#5),#9003);\n\
             {}#16=IFCSPACE('0000000000000000000016',$,$,$,$,#3,#15,$,.ELEMENT.,$,$);\n\
             {}#26=IFCSPACE('0000000000000000000026',$,$,$,$,#3,#25,$,.ELEMENT.,$,$);\n\
             {}#40=IFCDOOR('0000000000000000000040',$,$,$,$,#3,#35,$,2.1,0.9,$,$,$);\n\
             ENDSEC;\nEND-ISO-10303-21;\n",
            body(10, 2.0, 2.0, 4.0, 4.0, 3.0),
            body(20, 6.2, 2.0, 4.0, 4.0, 3.0),
            body(30, 4.1, 2.0, 0.1, 0.9, 2.1),
        )
    }

    /// Each kept mesh carries its product's colour from the full style
    /// cascade: styled item, presentation layer, material; an unstyled
    /// product has none (#380).
    #[test]
    fn kept_meshes_carry_the_colour_the_styles_state() {
        let extra = "\
            #50=IFCCARTESIANPOINT((9.,9.));\n\
            #51=IFCAXIS2PLACEMENT2D(#50,$);\n\
            #52=IFCRECTANGLEPROFILEDEF(.AREA.,$,#51,1.,1.);\n\
            #53=IFCEXTRUDEDAREASOLID(#52,#2,#4,1.);\n\
            #54=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#53));\n\
            #55=IFCPRODUCTDEFINITIONSHAPE($,$,(#54));\n\
            #56=IFCWALL('0000000000000000000056',$,$,$,$,#3,#55,$,$);\n\
            #60=IFCCOLOURRGB($,1.,0.,0.);\n\
            #61=IFCSURFACESTYLERENDERING(#60,0.25,$,$,$,$,$,$,.FLAT.);\n\
            #62=IFCSURFACESTYLE($,.BOTH.,(#61));\n\
            #63=IFCSTYLEDITEM(#13,(#62),$);\n\
            #64=IFCCOLOURRGB($,0.,1.,0.);\n\
            #65=IFCSURFACESTYLERENDERING(#64,$,$,$,$,$,$,$,.FLAT.);\n\
            #66=IFCSURFACESTYLE($,.BOTH.,(#65));\n\
            #67=IFCPRESENTATIONLAYERWITHSTYLE('L',$,(#23),$,.T.,.F.,.F.,(#66));\n\
            #70=IFCCOLOURRGB($,0.,0.,1.);\n\
            #71=IFCSURFACESTYLERENDERING(#70,0.5,$,$,$,$,$,$,.FLAT.);\n\
            #72=IFCSURFACESTYLE($,.BOTH.,(#71));\n\
            #73=IFCSTYLEDITEM($,(#72),$);\n\
            #74=IFCSTYLEDREPRESENTATION(#5,$,$,(#73));\n\
            #75=IFCMATERIAL('Steel',$,$);\n\
            #76=IFCMATERIALDEFINITIONREPRESENTATION($,$,(#74),#75);\n\
            #77=IFCRELASSOCIATESMATERIAL('0000000000000000000077',$,$,$,(#40),#75);\n\
            #80=IFCEXTRUDEDAREASOLID(#52,#2,#4,2.);\n\
            #81=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#53,#80));\n\
            #82=IFCPRODUCTDEFINITIONSHAPE($,$,(#81));\n\
            #83=IFCWALL('0000000000000000000083',$,$,$,$,#3,#82,$,$);\n\
            #84=IFCCOLOURRGB($,1.,1.,0.);\n\
            #85=IFCSURFACESTYLESHADING(#84,$);\n\
            #86=IFCSURFACESTYLE($,.BOTH.,(#85));\n\
            #87=IFCSTYLEDITEM(#80,(#86),$);\n\
            #90=IFCWALL('0000000000000000000090',$,$,$,$,$,$,$,$);\n\
            #91=IFCRELAGGREGATES('0000000000000000000091',$,$,$,#90,(#56));\n\
            #92=IFCRELASSOCIATESMATERIAL('0000000000000000000092',$,$,$,(#90),#75);\n";

        let bytes =
            rooms_and_door().replace("ENDSEC;\nEND-ISO", &format!("{extra}ENDSEC;\nEND-ISO"));
        assert!(bytes.contains("#77="), "{bytes}");
        let session = import_ifc_session("styled.ifc", bytes.as_bytes()).unwrap();
        let models: super::ModelBytes = session
            .snapshots()
            .map(|snapshot| (snapshot.source().clone(), bytes.as_bytes().to_vec()))
            .collect();
        let options = super::Options {
            keep_meshes: true,
            ..super::Options::default()
        };
        let (session, report) = attach(session, &models, options).unwrap();
        let source = session.snapshots().next().unwrap().source().clone();
        let colour = |local: &str| {
            let id = ObjectId {
                source: source.clone(),
                local_id: local.to_owned(),
            };
            report
                .meshes
                .get(&id)
                .unwrap_or_else(|| panic!("{local}: {report:?}"))
                .colour()
        };
        let kept = |rgb, transparency| Some(super::KeptColour { rgb, transparency });
        assert_eq!(colour("#16"), kept([1.0, 0.0, 0.0], Some(0.25)));
        assert_eq!(colour("#26"), kept([0.0, 1.0, 0.0], None));
        assert_eq!(colour("#40"), kept([0.0, 0.0, 1.0], Some(0.5)));
        assert_eq!(colour("#56"), None);
        // Two Body items styled differently (one painted, one not) have no
        // one colour.
        assert_eq!(colour("#83"), None);
        // A composed whole has no Body of its own, so no colour, even
        // though its material is styled.
        assert_eq!(colour("#90"), None);
        // Only the disagreeing product is reported as refused; the unstyled
        // and the composed ones state no colour and the source reads fine.
        assert!(report.colour_unreadable_sources.is_empty());
        let refused: Vec<&str> = report
            .colour_refused
            .iter()
            .map(|(id, _)| id.local_id.as_str())
            .collect();
        assert_eq!(refused, ["#83"], "{:?}", report.colour_refused);
        assert!(
            report.colour_refused[0].1.contains("differ"),
            "{:?}",
            report.colour_refused
        );
    }

    /// A malformed styled item refuses the colour of the product whose
    /// lookup reaches it, by name, and no source as a whole (since
    /// ifc-style 0.6.3 a malformed assignment refuses only those lookups);
    /// no mesh gets a guessed colour (#472).
    #[test]
    fn a_product_reaching_a_malformed_styled_item_is_refused_its_colour() {
        let extra = "#50=IFCSTYLEDITEM((#13),(),$);\n";
        let bytes =
            rooms_and_door().replace("ENDSEC;\nEND-ISO", &format!("{extra}ENDSEC;\nEND-ISO"));
        let session = import_ifc_session("bad.ifc", bytes.as_bytes()).unwrap();
        let models: super::ModelBytes = session
            .snapshots()
            .map(|snapshot| (snapshot.source().clone(), bytes.as_bytes().to_vec()))
            .collect();
        let options = super::Options {
            keep_meshes: true,
            ..super::Options::default()
        };
        let (session, report) = attach(session, &models, options).unwrap();
        let source = session.snapshots().next().unwrap().source().clone();
        assert!(!report.meshes.is_empty());
        assert!(report.meshes.values().all(|mesh| mesh.colour().is_none()));
        assert!(report.colour_unreadable_sources.is_empty(), "{report:?}");
        let [(object, reason)] = report.colour_refused.as_slice() else {
            panic!("{:?}", report.colour_refused);
        };
        assert_eq!(object.source, source);
        assert_eq!(object.local_id, "#16");
        assert!(reason.contains("#50"), "{reason}");
    }

    /// Without any style nothing is reported: unstyled is not a refusal.
    #[test]
    fn unstyled_meshes_report_no_colour_refusal() {
        let bytes = rooms_and_door();
        let session = import_ifc_session("plain.ifc", bytes.as_bytes()).unwrap();
        let models: super::ModelBytes = session
            .snapshots()
            .map(|snapshot| (snapshot.source().clone(), bytes.as_bytes().to_vec()))
            .collect();
        let options = super::Options {
            keep_meshes: true,
            ..super::Options::default()
        };
        let (_, report) = attach(session, &models, options).unwrap();
        assert!(!report.meshes.is_empty());
        assert!(report.colour_unreadable_sources.is_empty());
        assert!(report.colour_refused.is_empty());
    }

    #[test]
    fn geometry_registers_walkability_and_metric_routing() {
        let bytes = rooms_and_door();
        let session = import_ifc_session("rooms.ifc", bytes.as_bytes()).unwrap();
        let models: super::ModelBytes = session
            .snapshots()
            .map(|snapshot| (snapshot.source().clone(), bytes.as_bytes().to_vec()))
            .collect();
        let (session, report) = attach(session, &models, super::Options::default()).unwrap();
        assert_eq!(report.exact, 3, "{report:?}");
        let id = |local: &str| ObjectId {
            source: session.snapshots().next().unwrap().source().clone(),
            local_id: local.to_owned(),
        };

        let walkability = session.service::<WalkabilityServiceHandle>().unwrap();
        let request = |width: f64| {
            WalkabilityRequest::try_new(
                vec![id("#16"), id("#26")],
                vec![id("#40")],
                Vec::new(),
                width,
                None,
                true,
                false,
            )
            .unwrap()
        };
        // IFC states no clear width the bridge trusts, so a door that could
        // pass stays undecided, and one too narrow blocks.
        let wide_enough = walkability.snapshot(&request(0.8)).unwrap();
        assert_eq!(
            wide_enough.route_between(&id("#16"), &id("#26")).unwrap(),
            WalkabilityRouteOutcome::Indeterminate
        );
        let too_narrow = walkability.snapshot(&request(1.0)).unwrap();
        assert_eq!(
            too_narrow.route_between(&id("#16"), &id("#26")).unwrap(),
            WalkabilityRouteOutcome::Unreachable
        );

        let routing = session.service::<MetricRoutingServiceHandle>().unwrap();
        let route = MetricRouteRequest::new(
            MetricPoint::try_new(id("#16"), [1.0, 2.0, 0.0]).unwrap(),
            MetricPoint::try_new(id("#26"), [7.0, 2.0, 0.0]).unwrap(),
            MobilityProfile::try_new(0.5, 2.0, 0.02, 0.06).unwrap(),
        );
        assert!(matches!(
            routing.route(&route).unwrap(),
            MetricRouteOutcome::Blocked(_)
        ));
    }

    /// A model that declares no length unit is not read in metres: every
    /// bodied object is unmeasured with the reason, and nothing is meshed.
    #[test]
    fn a_model_without_a_declared_length_unit_is_unmeasured() {
        let declared = rooms_and_door();
        let undeclared = declared.replace(",#9003);", ",$);");
        assert_ne!(declared, undeclared);
        let attached = |bytes: &str| {
            let session = import_ifc_session("rooms.ifc", bytes.as_bytes()).unwrap();
            let models: super::ModelBytes = session
                .snapshots()
                .map(|snapshot| (snapshot.source().clone(), bytes.as_bytes().to_vec()))
                .collect();
            let options = super::Options {
                keep_meshes: true,
                ..super::Options::default()
            };
            attach(session, &models, options).unwrap().1
        };

        let measured = attached(&declared);
        assert_eq!((measured.exact, measured.unmeasured.len()), (3, 0));
        assert_eq!(measured.meshes.len(), 3);

        let refused = attached(&undeclared);
        assert_eq!(refused.exact + refused.tessellated, 0, "{refused:?}");
        assert!(refused.meshes.is_empty(), "{refused:?}");
        assert_eq!(refused.unmeasured.len(), 3, "{refused:?}");
        for (id, reason) in &refused.unmeasured {
            assert!(
                reason.contains("units cannot be resolved"),
                "{id}: {reason}"
            );
        }
    }

    /// The services that read a unit-less source's storeys and space
    /// boundaries hold them unmeasured with the units' reason, never absent
    /// (an absent boundary or storey height would read as none).
    #[test]
    fn a_unit_less_sources_levels_and_boundaries_are_unmeasured_not_absent() {
        let bytes = rooms_and_door()
            .replace(",#9003);", ",$);")
            .replace(
                "ENDSEC;\nEND-ISO-10303-21;",
                "#60=IFCBUILDINGSTOREY('0000000000000000000060',$,'0',$,$,#3,$,$,.ELEMENT.,0.);\n\
                 #61=IFCRELSPACEBOUNDARY('0000000000000000000061',$,$,$,#16,#40,$,.PHYSICAL.,.INTERNAL.);\n\
                 ENDSEC;\nEND-ISO-10303-21;",
            );
        let session = import_ifc_session("rooms.ifc", bytes.as_bytes()).unwrap();
        let snapshots: Vec<_> = session.snapshots().cloned().collect();
        let source = snapshots[0].source().clone();
        let models: super::ModelBytes = [(source.clone(), bytes.as_bytes().to_vec())].into();
        let parsed = super::parse(&snapshots, &models).unwrap();
        assert!(parsed[&source].units.is_err());

        let kinds: std::collections::BTreeMap<ObjectId, String> = session
            .project()
            .objects()
            .map(|object| (object.id.clone(), object.kind().to_owned()))
            .collect();
        let is_a = |id: &ObjectId, ancestor: &str| {
            kinds
                .get(id)
                .is_some_and(|kind| kind.eq_ignore_ascii_case(ancestor))
        };
        let geometry = axioval_axiolid::AxiolidGeometry::new();

        let storey = super::storey_height(&parsed[&source], super::EntityId(60));
        let reason = storey.unwrap_err();
        assert!(reason.contains("units cannot be resolved"), "{reason}");

        let backend = ifc_geometry::compile::default_backend();
        let boundaries = super::boundary_service(&backend, &parsed, &geometry, &kinds, &is_a);
        let boundaries = format!("{boundaries:?}");
        assert!(boundaries.contains("#61"), "{boundaries}");
        assert!(
            boundaries.contains("units cannot be resolved"),
            "{boundaries}"
        );
    }

    /// A source with no bytes (#431) leaves a federated one measured: its
    /// objects are unmeasured with a reason naming it, whichever source it
    /// is, and the first source with bytes is the reference frame.
    #[test]
    fn a_source_without_bytes_is_unmeasured_and_the_others_still_measure() {
        let bytes = rooms_and_door();
        for bytes_less in ["a.ifc", "b.ifc"] {
            let first = import_ifc_session("a.ifc", bytes.as_bytes()).unwrap();
            let second = axioval_ifc::import_ifc_session("b.ifc", bytes.as_bytes()).unwrap();
            let session = axioval_engine::EvidenceSession::federate([first, second]).unwrap();
            let models: super::ModelBytes = session
                .snapshots()
                .filter(|snapshot| snapshot.source().document != bytes_less)
                .map(|snapshot| (snapshot.source().clone(), bytes.as_bytes().to_vec()))
                .collect();
            let (_, report) = attach(session, &models, super::Options::default()).unwrap();
            assert_eq!(report.exact, 3, "{bytes_less}: {report:?}");
            assert_eq!(report.unmeasured.len(), 3, "{bytes_less}: {report:?}");
            for (id, reason) in &report.unmeasured {
                assert_eq!(id.source.document, bytes_less, "{id}");
                assert!(reason.contains("has no geometry input"), "{reason}");
                assert!(reason.contains(bytes_less), "{reason}");
            }
        }
    }

    /// With no bytes at all there is nothing to mesh: an error, not a report.
    #[test]
    fn a_session_with_no_bytes_at_all_is_an_error() {
        let bytes = rooms_and_door();
        let session = import_ifc_session("a.ifc", bytes.as_bytes()).unwrap();
        let Err(error) = attach(
            session,
            &super::ModelBytes::new(),
            super::Options::default(),
        ) else {
            panic!("attach over no bytes succeeded");
        };
        assert!(error.to_string().contains("at least one source"), "{error}");
    }

    /// A unit-less source's opening and its wall are unmeasured or bodiless,
    /// never meshed in metres, and a second source with units is unaffected.
    #[test]
    fn a_unit_less_source_leaves_a_federated_one_measured() {
        let declared = rooms_and_door();
        let undeclared = declared.replace(",#9003);", ",$);");
        let first = import_ifc_session("a.ifc", declared.as_bytes()).unwrap();
        let second = axioval_ifc::import_ifc_session("b.ifc", undeclared.as_bytes()).unwrap();
        let session = axioval_engine::EvidenceSession::federate([first, second]).unwrap();
        let models: super::ModelBytes = session
            .snapshots()
            .map(|snapshot| {
                let bytes = if snapshot.source().document == "a.ifc" {
                    &declared
                } else {
                    &undeclared
                };
                (snapshot.source().clone(), bytes.as_bytes().to_vec())
            })
            .collect();
        let (_, report) = attach(session, &models, super::Options::default()).unwrap();
        assert_eq!(report.exact, 3, "{report:?}");
        assert_eq!(report.unmeasured.len(), 3, "{report:?}");
        for (id, reason) in &report.unmeasured {
            assert_eq!(id.source.document, "b.ifc", "{id}");
            assert!(reason.contains("units cannot be resolved"), "{reason}");
        }
    }

    /// Threads and kept bodies change nothing of what is reported, and only
    /// a source whose bytes are the same is spared its meshing (#679).
    #[test]
    fn bodies_prepared_on_threads_or_kept_are_those_of_a_fresh_serial_attach() {
        let plain = wall_with_openings(&[
            (Cut::Box(1.0, 2.0, 1.0, 2.0), -0.1, 0.35),
            (Cut::Disk(3.5, 1.5, 0.4), -0.1, 0.35),
        ]);
        let rooms = rooms_and_door();
        let attached =
            |sources: [&str; 2], threads: usize, kept: Option<&super::KeptBodies>, reuse| {
                let names = ["a.ifc", "b.ifc"];
                let sessions = [0, 1].map(|at| {
                    axioval_ifc::import_ifc_session(names[at], sources[at].as_bytes()).unwrap()
                });
                let session = axioval_engine::EvidenceSession::federate(sessions).unwrap();
                let models: super::ModelBytes = session
                    .snapshots()
                    .map(|snapshot| {
                        let at = usize::from(snapshot.source().document == names[1]);
                        (snapshot.source().clone(), sources[at].as_bytes().to_vec())
                    })
                    .collect();
                let mut options = super::Options::meshes(true)
                    .with_exact_boundaries(true)
                    .with_reuse(reuse)
                    .with_parallelism(super::Parallelism::new(threads.try_into().unwrap()));
                if let Some(kept) = kept {
                    options = options.with_kept_bodies(kept.clone());
                }
                format!("{:?}", attach(session, &models, options).unwrap().1)
            };
        let run = |sources, threads, kept| attached(sources, threads, kept, true);
        // One room a millimetre wider, so `b.ifc` differs in one body.
        let wider = rooms.replacen("#11,4,4)", "#11,4.001,4)", 1);
        assert_ne!(rooms, wider);
        let fresh = run([&plain, &rooms], 1, None);
        let fresh_wider = run([&plain, &wider], 1, None);
        assert_ne!(fresh, fresh_wider);
        assert_eq!(run([&plain, &rooms], 4, None), fresh);

        let kept = super::KeptBodies::new();
        assert_eq!(run([&plain, &rooms], 4, Some(&kept)), fresh);
        let all = kept.len();
        assert_eq!(kept.reused(), 0);
        assert_eq!(run([&plain, &rooms], 4, Some(&kept)), fresh);
        assert_eq!(kept.reused(), all);
        // Without reuse the store is left as it is.
        let unused = super::KeptBodies::new();
        assert_eq!(attached([&plain, &rooms], 4, Some(&unused), false), fresh);
        assert!(unused.is_empty());
        assert_eq!(run([&plain, &wider], 4, Some(&kept)), fresh_wider);
        assert!(0 < kept.reused() && kept.reused() < all, "{kept:?}");
        // The bodies of `b.ifc` as it was are gone, never taken for these.
        assert_eq!(run([&plain, &rooms], 1, Some(&kept)), fresh);
        assert!(kept.reused() < all);
    }

    /// In a model that changed only what the change touches is prepared again
    /// (#688), and the report is that of a fresh attach: a body with its own
    /// opening moved, one with another profile, a file numbered anew, and one
    /// whose units change for all.
    #[test]
    fn a_changed_model_keeps_the_bodies_whose_records_are_the_same() {
        let plain = two_walls_with_an_opening();
        let kept = super::KeptBodies::new();
        let run = |text: &str, kept: Option<&super::KeptBodies>| {
            let session = import_ifc_session("a.ifc", text.as_bytes()).unwrap();
            let source = session.snapshots().next().unwrap().source().clone();
            let models = super::ModelBytes::from([(source, text.as_bytes().to_vec())]);
            let mut options = super::Options::meshes(true).with_exact_boundaries(true);
            if let Some(kept) = kept {
                options = options.with_kept_bodies(kept.clone());
            }
            format!("{:?}", attach(session, &models, options).unwrap().1)
        };
        run(&plain, Some(&kept));
        let all = kept.len();
        assert_eq!(all, 3, "two walls and an opening");
        // What is edited, and how many of the three stay.
        let numbered = {
            let mut text = String::new();
            let mut rest = plain.as_str();
            while let Some(at) = rest.find('#') {
                let (before, from) = rest.split_at(at + 1);
                let digits = from.len() - from.trim_start_matches(char::is_numeric).len();
                let number: u64 = from[..digits].parse().unwrap();
                text.push_str(before);
                text.push_str(&(number + 5000).to_string());
                rest = &from[digits..];
            }
            text + rest
        };
        for (what, from, to, stay) in [
            ("a name", "'Second'", "'Renamed'", 2),
            ("the opening's place", "(1.,-0.1,1.)", "(1.2,-0.1,1.)", 1),
            ("the second wall's profile", ",3.,0.2)", ",3.5,0.2)", 2),
            ("the owner", "'Somebody'", "'Somebody else'", 3),
            ("the unit", ".LENGTHUNIT.,$", ".LENGTHUNIT.,.DECI.", 0),
        ] {
            let edited = plain.replacen(from, to, 1);
            assert_ne!(edited, plain, "{what}");
            run(&plain, Some(&kept));
            assert_eq!(run(&edited, Some(&kept)), run(&edited, None), "{what}");
            assert_eq!(kept.reused(), stay, "{what}");
        }
        run(&plain, Some(&kept));
        assert_eq!(run(&numbered, Some(&kept)), run(&numbered, None));
        assert_eq!(kept.reused(), all, "numbered anew");
        // What the file no longer has is let go.
        assert_eq!(kept.len(), all);
    }

    /// Two walls, the first with a hole.
    fn two_walls_with_an_opening() -> String {
        let wall = |at: u32, name: &str, x: &str, sides: &str| {
            format!(
                "#{at}=IFCCARTESIANPOINT(({x}));\n#{}=IFCAXIS2PLACEMENT3D(#{at},$,$);\n\
                 #{}=IFCLOCALPLACEMENT(#13,#{});\n\
                 #{}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#15,{sides});\n\
                 #{}=IFCEXTRUDEDAREASOLID(#{},#12,#14,3.);\n\
                 #{}=IFCSHAPEREPRESENTATION(#10,'Body','SweptSolid',(#{}));\n\
                 #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
                 #{}=IFCWALL('{at:022}',#5,'{name}',$,$,#{},#{},$,$);\n",
                at + 1,
                at + 2,
                at + 1,
                at + 3,
                at + 4,
                at + 3,
                at + 5,
                at + 4,
                at + 6,
                at + 5,
                at + 7,
                at + 2,
                at + 6,
            )
        };
        let opening = wall(300, "Hole", "1.,-0.1,1.", "1.,1.")
            .replace("IFCWALL", "IFCOPENINGELEMENT")
            .replace(",3.);", ",1.);");
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('a','t',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCPERSON($,'Somebody',$,$,$,$,$,$);\n#2=IFCORGANIZATION($,'Office',$,$,$);\n\
             #3=IFCPERSONANDORGANIZATION(#1,#2,$);\n#4=IFCAPPLICATION(#2,'1','Tool','tool');\n\
             #5=IFCOWNERHISTORY(#3,#4,$,.NOCHANGE.,$,$,$,1);\n\
             #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n#7=IFCUNITASSIGNMENT((#6));\n\
             #8=IFCCARTESIANPOINT((0.,0.,0.));\n#12=IFCAXIS2PLACEMENT3D(#8,$,$);\n\
             #10=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#12,$);\n\
             #13=IFCLOCALPLACEMENT($,#12);\n#14=IFCDIRECTION((0.,0.,1.));\n\
             #16=IFCCARTESIANPOINT((0.,0.));\n#15=IFCAXIS2PLACEMENT2D(#16,$);\n\
             #9=IFCPROJECT('0000000000000000000009',#5,'P',$,$,$,$,(#10),#7);\n\
             {}{}{opening}#400=IFCRELVOIDSELEMENT('0000000000000000000400',#5,$,$,#107,#307);\n\
             ENDSEC;\nEND-ISO-10303-21;\n",
            wall(100, "First", "0.,0.,0.", "4.,0.2"),
            wall(200, "Second", "0.,5.,0.", "3.,0.2"),
        )
    }

    /// A section without fillets or rounded edges meshes to its exact
    /// contour, so its mesh is exact; any radius makes it a tessellation.
    #[test]
    fn only_sharp_sections_are_polygonal() {
        use super::polygonal;
        use axiolid_profile::{Profile, SectionProfile};

        let i = |fillet_radius| {
            Profile::Section(SectionProfile::I {
                depth: 0.3,
                width: 0.3,
                web_thickness: 0.011,
                flange_thickness: 0.019,
                fillet_radius,
                flange_edge_radius: None,
                flange_slope: Some(0.1),
            })
        };
        assert!(polygonal(&i(None)));
        assert!(polygonal(&i(Some(0.0))));
        assert!(!polygonal(&i(Some(0.027))));
        let c = |internal_fillet_radius| {
            Profile::Section(SectionProfile::C {
                depth: 0.2,
                width: 0.1,
                wall_thickness: 0.004,
                girth: 0.02,
                internal_fillet_radius,
            })
        };
        assert!(polygonal(&c(None)));
        assert!(!polygonal(&c(Some(0.004))));
        assert!(polygonal(&Profile::Section(SectionProfile::Trapezium {
            bottom_x: 0.4,
            top_x: 0.2,
            y: 0.3,
            top_offset: -0.05,
        })));
    }

    /// A unit box `[0, 1]^3` whose top corners `(0, 0)`, `(1, 0)`, `(1, 1)`
    /// and `(0, 1)` are raised by `top` metres, as an `IfcFacetedBrep`
    /// (`faceted`) or an `IfcPolygonalFaceSet`, the body of proxy `#90`.
    /// Its side faces stay planar (each keeps its two top corners in its
    /// vertical plane); its top quad is warped unless `top` is planar.
    fn top_box(top: [f64; 4], faceted: bool) -> String {
        use std::fmt::Write as _;
        let corners = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0 + top[0]],
            [1.0, 0.0, 1.0 + top[1]],
            [1.0, 1.0, 1.0 + top[2]],
            [0.0, 1.0, 1.0 + top[3]],
        ];
        // Outward: bottom, top, front, right, back, left.
        let faces: [[usize; 4]; 6] = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let mut data = String::new();
        let item = if faceted {
            for (index, [x, y, z]) in corners.iter().enumerate() {
                writeln!(
                    data,
                    "#{}=IFCCARTESIANPOINT(({x:?},{y:?},{z:?}));",
                    20 + index
                )
                .unwrap();
            }
            let mut face_ids = Vec::new();
            for (index, face) in faces.iter().enumerate() {
                let [poly, bound, id] = [0, 1, 2].map(|o| 30 + 3 * index + o);
                let points: Vec<String> = face.iter().map(|c| format!("#{}", 20 + c)).collect();
                writeln!(
                    data,
                    "#{poly}=IFCPOLYLOOP(({}));\n#{bound}=IFCFACEOUTERBOUND(#{poly},.T.);\n\
                     #{id}=IFCFACE((#{bound}));",
                    points.join(",")
                )
                .unwrap();
                face_ids.push(format!("#{id}"));
            }
            writeln!(
                data,
                "#60=IFCCLOSEDSHELL(({}));\n#61=IFCFACETEDBREP(#60);",
                face_ids.join(",")
            )
            .unwrap();
            "#62=IFCSHAPEREPRESENTATION(#5,'Body','Brep',(#61));\n"
        } else {
            let points: Vec<String> = corners
                .iter()
                .map(|[x, y, z]| format!("({x:?},{y:?},{z:?})"))
                .collect();
            writeln!(
                data,
                "#20=IFCCARTESIANPOINTLIST3D(({}),$);",
                points.join(",")
            )
            .unwrap();
            let mut face_ids = Vec::new();
            for (index, face) in faces.iter().enumerate() {
                let indices: Vec<String> = face.iter().map(|c| (c + 1).to_string()).collect();
                writeln!(
                    data,
                    "#{}=IFCINDEXEDPOLYGONALFACE(({}));",
                    30 + index,
                    indices.join(",")
                )
                .unwrap();
                face_ids.push(format!("#{}", 30 + index));
            }
            writeln!(
                data,
                "#61=IFCPOLYGONALFACESET(#20,.T.,({}),$);",
                face_ids.join(",")
            )
            .unwrap();
            "#62=IFCSHAPEREPRESENTATION(#5,'Body','Tessellation',(#61));\n"
        };
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #3=IFCLOCALPLACEMENT($,#2);\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #7=IFCUNITASSIGNMENT((#6));\n\
             #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
             {data}{item}#63=IFCPRODUCTDEFINITIONSHAPE($,$,(#62));\n\
             #90=IFCBUILDINGELEMENTPROXY('0000000000000000000090',$,$,$,$,#3,#63,$,$);\n\
             ENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    /// How `top_box`'s body is meshed.
    fn top_fit(top: [f64; 4], faceted: bool) -> Result<super::Fit, String> {
        let model = axioval_ifc::read_ifc_step(top_box(top, faceted).as_bytes()).unwrap();
        let units = ifc_geometry::units::resolve(&model).unwrap();
        let backend = ifc_geometry::compile::default_backend();
        super::mesh(
            &backend,
            &model,
            &units,
            &super::Linear::default(),
            ifc_model::EntityId(90),
            false,
            super::NetOptions::default(),
        )
        .map(|body| body.expect("a body").fit)
    }

    /// What a body keeps its exactness with is within what exact evidence
    /// states (#369): the rounding of coordinates at the reach, and a move
    /// or warp taken for rounding.
    #[test]
    fn an_exact_body_lies_within_the_rounding_exact_evidence_states() {
        use axioval_engine::comparison::SURFACE_ROUNDING;
        // All three coordinates of a corner may round.
        let reach = 3.0_f64.sqrt() * super::placement_rounding(super::EXACT_REACH);
        assert!(reach <= SURFACE_ROUNDING, "{reach}");
        const { assert!(super::ON_SURFACE <= SURFACE_ROUNDING) };
    }

    /// The box's top with its corner `(1, 1)` lifted by `lift`.
    fn lifted(lift: f64) -> [f64; 4] {
        [0.0, 0.0, lift, 0.0]
    }

    #[test]
    fn a_lifted_corner_is_declared_within_the_gap_between_its_readings() {
        // axiolid/kernel#254, #257, #261: the top quad with one corner
        // lifted 5 cm is warped. Its two triangulations (one per diagonal)
        // are both readings of it; at the centre the diagonal through the
        // lifted corner passes `lift / 2` above the other's triangle
        // `(1,0,1) (1,1,1+lift) (0,1,1)`, whose unit normal is
        // `(-lift, -lift, 1)` normalised. The compiler reports the slab
        // width of the corners about the fit plane, about `lift / 2`, for
        // the polygon mesh and the faceted B-rep alike; it must cover that
        // gap, and stay below the twice-the-warp the bridge declared before.
        for lift in [0.05_f64, 0.25] {
            let apart = (lift / 2.0) / (1.0 + 2.0 * lift * lift).sqrt();
            for faceted in [true, false] {
                let Ok(super::Fit::Within(bound)) = top_fit(lifted(lift), faceted) else {
                    panic!("{faceted}: {:?}", top_fit(lifted(lift), faceted));
                };
                assert!(
                    apart <= bound && bound <= lift / 2.0 + 1e-12,
                    "{faceted}: {apart} <= {bound} <= {}",
                    lift / 2.0
                );
            }
        }
        // A face warped within the compiler's tolerance is declared too: a
        // faceted one as the compiler reports it (axiolid/kernel#343), a
        // polygon mesh's as measured here (#537). Corners a single-precision
        // export rounded leave it planar in a polygon mesh.
        for faceted in [true, false] {
            assert_eq!(
                top_fit(lifted(0.0), faceted),
                Ok(super::Fit::Exact),
                "{faceted}"
            );
            for lift in [5e-4_f64, 1e-5, 5e-7] {
                let apart = (lift / 2.0) / (1.0 + 2.0 * lift * lift).sqrt();
                let Ok(super::Fit::Within(bound)) = top_fit(lifted(lift), faceted) else {
                    panic!("{faceted}: {:?}", top_fit(lifted(lift), faceted));
                };
                assert!(
                    apart <= bound && bound <= lift / 2.0 + 1e-12,
                    "{faceted}: {apart} <= {bound}"
                );
            }
        }
        // The unit cube's diagonal over 2^23 is 2.1e-7 m.
        assert_eq!(top_fit(lifted(4e-7), false), Ok(super::Fit::Exact));
        assert!(matches!(
            top_fit(lifted(4e-7), true),
            Ok(super::Fit::Within(_))
        ));
    }

    #[test]
    fn a_saddle_is_declared_within_the_full_spread_of_its_corners() {
        // A top whose corners alternate `+h` and `-h`: its two
        // triangulations pass `h` above and below the fit plane at the
        // centre, `2 h` apart, which the bound must cover (the largest
        // corner distance `h` would not).
        let h = 0.02;
        for faceted in [true, false] {
            let Ok(super::Fit::Within(bound)) = top_fit([h, -h, h, -h], faceted) else {
                panic!("{faceted}: {:?}", top_fit([h, -h, h, -h], faceted));
            };
            assert!(
                2.0 * h <= bound && bound <= 2.0 * h * (1.0 + 1e-9),
                "{faceted}: {bound}"
            );
        }
    }

    /// A unit box as an `IfcFacetedBrep` (proxy `#90`) with a triangular
    /// pocket half a metre deep in its top. The pocket's rim corner
    /// `(1, 0.5, 1)` lies inside the top face's outer edge
    /// `(1, 0, 1)-(1, 1, 1)`, which the right face shares, when `rim` is
    /// one; below one the pocket stands clear of it.
    fn pocket_box(rim: f64) -> String {
        use std::fmt::Write as _;
        let points = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
            [rim, 0.5, 1.0],
            [0.5, 0.75, 1.0],
            [0.5, 0.25, 1.0],
            [rim, 0.5, 0.5],
            [0.5, 0.75, 0.5],
            [0.5, 0.25, 0.5],
        ];
        // Outward, each with its holes: bottom, front, right, back, left,
        // the top round the pocket's rim, the pocket's walls and floor.
        let faces: [(&[usize], &[usize]); 10] = [
            (&[0, 3, 2, 1], &[]),
            (&[0, 1, 5, 4], &[]),
            (&[1, 2, 6, 5], &[]),
            (&[2, 3, 7, 6], &[]),
            (&[3, 0, 4, 7], &[]),
            (&[4, 5, 6, 7], &[8, 10, 9]),
            (&[10, 8, 11, 13], &[]),
            (&[9, 10, 13, 12], &[]),
            (&[8, 9, 12, 11], &[]),
            (&[11, 12, 13], &[]),
        ];
        let mut data = String::new();
        for (index, [x, y, z]) in points.iter().enumerate() {
            writeln!(
                data,
                "#{}=IFCCARTESIANPOINT(({x:?},{y:?},{z:?}));",
                100 + index
            )
            .unwrap();
        }
        let mut next = 200;
        let mut face_ids = Vec::new();
        for (outer, hole) in faces {
            let mut bounds = Vec::new();
            for (ring, kind) in [(outer, "IFCFACEOUTERBOUND"), (hole, "IFCFACEBOUND")] {
                if ring.is_empty() {
                    continue;
                }
                let corners: Vec<String> = ring.iter().map(|c| format!("#{}", 100 + c)).collect();
                writeln!(
                    data,
                    "#{next}=IFCPOLYLOOP(({}));\n#{}={kind}(#{next},.T.);",
                    corners.join(","),
                    next + 1
                )
                .unwrap();
                bounds.push(format!("#{}", next + 1));
                next += 2;
            }
            writeln!(data, "#{next}=IFCFACE(({}));", bounds.join(",")).unwrap();
            face_ids.push(format!("#{next}"));
            next += 1;
        }
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #3=IFCLOCALPLACEMENT($,#2);\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #7=IFCUNITASSIGNMENT((#6));\n\
             #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
             {data}#60=IFCCLOSEDSHELL(({}));\n#61=IFCFACETEDBREP(#60);\n\
             #62=IFCSHAPEREPRESENTATION(#5,'Body','Brep',(#61));\n\
             #63=IFCPRODUCTDEFINITIONSHAPE($,$,(#62));\n\
             #90=IFCBUILDINGELEMENTPROXY('0000000000000000000090',$,$,$,$,#3,#63,$,$);\n\
             ENDSEC;\nEND-ISO-10303-21;\n",
            face_ids.join(",")
        )
    }

    #[test]
    fn a_vertex_on_another_rings_edge_is_welded_into_a_closed_solid() {
        // axiolid-mesh-compile 0.3.14 triangulates a B-rep face whose
        // rings touch (#262): the pocket's rim corner is inserted into the
        // top face's outer edge. The right face, which shares that edge,
        // kept it whole there, leaving a T-junction the mesh audit read as
        // open. Since 0.3.15 the compiler welds a shared edge through every
        // corner inserted into it (axiolid/kernel#265), so the touching
        // pocket closes as the clear one does.
        let health = |rim: f64| {
            let model = axioval_ifc::read_ifc_step(pocket_box(rim).as_bytes()).unwrap();
            let units = ifc_geometry::units::resolve(&model).unwrap();
            let backend = ifc_geometry::compile::default_backend();
            let body = super::mesh(
                &backend,
                &model,
                &units,
                &super::Linear::default(),
                ifc_model::EntityId(90),
                false,
                super::NetOptions::default(),
            )
            .unwrap()
            .expect("a body");
            assert_eq!(body.fit, super::Fit::Exact);
            axiolid_mesh::audit_mesh(&body.mesh, super::TOLERANCE)
        };
        let touching = health(1.0);
        assert!(touching.is_closed_two_manifold(), "{touching:?}");
        let clear = health(0.9);
        assert!(clear.is_closed_two_manifold(), "{clear:?}");
    }

    /// A polygon-mesh box from the origin, `side` metres a side, with its
    /// far corner lifted by `lift`.
    fn lifted_box(side: f64, lift: f64) -> axiolid_mesh::PolygonMesh {
        use axiolid_core::Vec3;
        use axiolid_mesh::{PolygonFace, PolygonMesh};
        let mut corners = [Vec3::ZERO; 8];
        for (index, corner) in corners.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let bit = |shift: usize| ((index >> shift) & 1) as f64 * side;
            *corner = Vec3::new(bit(0), bit(1), bit(2));
        }
        corners[7].z += lift;
        let face = |outer: [u32; 4]| PolygonFace {
            outer: outer.to_vec(),
            holes: Vec::new(),
        };
        PolygonMesh {
            positions: corners.to_vec(),
            faces: vec![
                face([0, 2, 3, 1]),
                face([4, 5, 7, 6]),
                face([0, 1, 5, 4]),
                face([1, 3, 7, 5]),
                face([3, 2, 6, 7]),
                face([2, 0, 4, 6]),
            ],
        }
    }

    /// A unit box with its corner `(1, 1, 1)` lifted 5 cm, placed by
    /// `transform`, in a graph with a box half its side when `cut` names
    /// which operand of a difference the first is.
    fn warped_graph(
        transform: axiolid_core::Transform3,
        cut: Option<bool>,
    ) -> (axiolid_model::GeometryGraph, axiolid_model::NodeId) {
        use axiolid_model::{GeometryGraphBuilder, GeometryNode, Instance, SolidOperation};
        let mut builder = GeometryGraphBuilder::new();
        let mesh = builder
            .push(GeometryNode::PolygonMesh(lifted_box(1.0, 0.05)))
            .unwrap();
        let mut root = builder
            .push(GeometryNode::Instance(Instance {
                source: mesh,
                transform,
            }))
            .unwrap();
        if let Some(subject) = cut {
            let block = builder
                .push(GeometryNode::PolygonMesh(lifted_box(0.5, 0.0)))
                .unwrap();
            let (left, right) = if subject {
                (root, block)
            } else {
                (block, root)
            };
            root = builder
                .push(GeometryNode::SolidOperation(SolidOperation::Boolean {
                    left,
                    right,
                    operator: axiolid_core::BooleanOperator::Difference,
                }))
                .unwrap();
        }
        (builder.finish(vec![root]).unwrap(), root)
    }

    #[test]
    fn a_reported_warp_grows_with_its_placement_and_widens_a_boolean() {
        use axiolid_core::{Transform3, Vec3};
        let backend = ifc_geometry::compile::default_backend();
        let fit = |transform, cut| {
            let (graph, root) = warped_graph(transform, cut);
            super::compile(&backend, &graph, root, 0.0).map(|(_, fit)| fit)
        };
        let within = |fit: Result<super::Fit, String>| match fit {
            Ok(super::Fit::Within(bound)) => bound,
            other => panic!("{other:?}"),
        };
        let plain = within(fit(Transform3::IDENTITY, None));
        assert!(0.02 < plain && plain <= 0.025 + 1e-12, "{plain}");
        // A rotation keeps it (up to the stretch bound's margin), a scale
        // by two doubles it.
        let turned = within(fit(Transform3::from_rotation_z(0.6), None));
        assert!(
            plain * (1.0 - 1e-9) <= turned && turned <= plain * (1.0 + 1e-9),
            "{plain} {turned}"
        );
        let scaled = within(fit(Transform3::from_scale(Vec3::splat(2.0)), None));
        assert!(
            2.0 * plain * (1.0 - 1e-9) <= scaled && scaled <= 2.0 * plain * (1.0 + 1e-9),
            "{plain} {scaled}"
        );
        // Less a block in its corner, its warped top out of the block's
        // reach, the box lies as near its readings as uncut, and the mesh
        // as near one of them again.
        let cut = within(fit(Transform3::IDENTITY, Some(true)));
        assert!(plain <= cut && cut <= 4.0 * plain, "{plain} {cut}");
        // The block lies within the box: nothing of it is left.
        let empty = fit(Transform3::IDENTITY, Some(false)).unwrap_err();
        assert_eq!(empty, super::NO_TRIANGLES);
    }

    /// Step 1 of #413: beside a warped face outside it, a planar boolean
    /// whose mesh the compiler measures away from its exact result is
    /// declared within that, not within the warp alone; one that is its
    /// exact result, within the warp. The reports are the compiler's own
    /// but for the measured distance: since mesh-compile 0.3.50 the exact
    /// compiler keeps the 0.5 mm skin that used to show one.
    #[test]
    fn a_planar_boolean_away_from_its_exact_result_widens_the_body() {
        use axiolid_core::{BooleanOperator, Transform3, Vec3};
        use axiolid_model::{GeometryGraphBuilder, GeometryNode, Instance, SolidOperation};
        let backend = ifc_geometry::compile::default_backend();
        let mut builder = GeometryGraphBuilder::new();
        let mut placed = |mesh, transform| {
            let source = builder.push(GeometryNode::PolygonMesh(mesh)).unwrap();
            builder
                .push(GeometryNode::Instance(Instance { source, transform }))
                .unwrap()
        };
        let left = placed(lifted_box(1.0, 0.0), Transform3::IDENTITY);
        let right = placed(
            lifted_box(0.5, 0.0),
            Transform3::from_translation(Vec3::new(0.25, 0.25, 0.75)),
        );
        let beside = placed(
            lifted_box(1.0, 0.01),
            Transform3::from_translation(Vec3::new(3.0, 0.0, 0.0)),
        );
        let cut = builder
            .push(GeometryNode::SolidOperation(SolidOperation::Boolean {
                left,
                right,
                operator: BooleanOperator::Difference,
            }))
            .unwrap();
        let root = builder
            .push(GeometryNode::Collection(vec![cut, beside]))
            .unwrap();
        let graph = builder.finish(vec![root]).unwrap();
        let (_, mut report) = backend
            .compile_mesh_with_deviation(
                &graph,
                root,
                &super::ExecutionOptions::new(super::TOLERANCE),
            )
            .unwrap();
        let warp = super::warped_width(&report).unwrap();
        assert_eq!(super::planar_width(&report), Some(warp));
        assert_eq!(
            super::compile_unplaced(&backend, &graph, root).map(|(_, fit)| fit),
            Ok(super::Certified::Fit(super::Fit::Within(warp)))
        );
        let other_way = report
            .contributions
            .iter_mut()
            .find(|contribution| contribution.detail == super::MESH_TO_EXACT)
            .unwrap();
        other_way.bound = super::DeviationBound::Certified(0.5);
        report.two_sided = Some(0.5);
        assert_eq!(super::planar_width(&report), Some(0.5));
    }

    /// The graph of a tube of radius 0.1 m along `directrix`.
    fn tube_graph(
        directrix: axiolid_curve::Curve3,
        parameter_range: Option<(f64, f64)>,
    ) -> (axiolid_model::GeometryGraph, axiolid_model::NodeId) {
        use axiolid_model::{GeometryGraphBuilder, GeometryNode, SolidOperation};
        let mut builder = GeometryGraphBuilder::new();
        let directrix = builder.push(GeometryNode::Curve3(directrix)).unwrap();
        let root = builder
            .push(GeometryNode::SolidOperation(SolidOperation::SweptDisk {
                directrix,
                radius: 0.1,
                inner_radius: None,
                parameter_range,
                fillet_radius: None,
            }))
            .unwrap();
        (builder.finish(vec![root]).unwrap(), root)
    }

    /// A plate of 1 m by 1 m by 0.2 m less `hole` through it.
    fn plate_with_a_hole(
        hole: axiolid_profile::Profile,
    ) -> (axiolid_model::GeometryGraph, axiolid_model::NodeId) {
        use axiolid_model::{GeometryGraphBuilder, GeometryNode, SolidOperation};
        use axiolid_profile::{Profile, RectangleProfile};
        let mut builder = GeometryGraphBuilder::new();
        let mut extruded = |profile, depth| {
            let profile = builder.push(GeometryNode::Profile(profile)).unwrap();
            builder
                .push(GeometryNode::SolidOperation(SolidOperation::Extrusion {
                    profile,
                    direction: axiolid_core::Vec3::Z,
                    depth,
                }))
                .unwrap()
        };
        let left = extruded(
            Profile::Rectangle(RectangleProfile {
                x: 1.0,
                y: 1.0,
                thickness: None,
                outer_radius: None,
                inner_radius: None,
            }),
            0.2,
        );
        let right = extruded(hole, 0.2);
        let root = builder
            .push(GeometryNode::SolidOperation(SolidOperation::Boolean {
                left,
                right,
                operator: axiolid_core::BooleanOperator::Difference,
            }))
            .unwrap();
        (builder.finish(vec![root]).unwrap(), root)
    }

    fn straight() -> axiolid_curve::Curve3 {
        use axiolid_core::Point3;
        axiolid_curve::Curve3::Polyline(axiolid_curve::Polyline3 {
            points: vec![Point3::new(-1.0, 0.0, 0.0), Point3::new(1.0, 0.0, 0.0)],
            closed: false,
        })
    }

    fn elliptical() -> axiolid_curve::Curve3 {
        use axiolid_core::{Point3, Vec3};
        axiolid_curve::Curve3::Ellipse(axiolid_curve::Ellipse3 {
            frame: axiolid_core::Frame3 {
                origin: Point3::ZERO,
                x: Vec3::X,
                y: Vec3::Y,
                z: Vec3::Z,
            },
            semi_axis_x: 1.0,
            semi_axis_y: 0.6,
        })
    }

    /// Only a width certified both ways is declared (#413). A tube along an
    /// ellipse, whose mesh the compiler does not measure against the exact
    /// tube, is refused by name and only bounds where the body is; a
    /// straight one is declared.
    #[test]
    fn a_mesh_certified_one_way_only_is_not_measured() {
        let backend = ifc_geometry::compile::default_backend();
        let (graph, root) = tube_graph(straight(), None);
        assert!(matches!(
            super::compile(&backend, &graph, root, 0.0),
            Ok((_, super::Fit::Within(width))) if width <= 1.01 * super::TOLERANCE.linear()
        ));
        let (graph, root) = tube_graph(elliptical(), Some((0.3, 1.8)));
        let refused = super::compile(&backend, &graph, root, 0.0).unwrap_err();
        assert!(
            refused.contains("not how far its mesh may lie from the surface")
                && refused.contains("a tube along a curve"),
            "{refused}"
        );
        // The tube is still within the bound of its mesh: the box around it
        // holds the tube, here its end at the parameter 1.8.
        let (mesh, near) = super::compile_near(&backend, &graph, root, 0.0).unwrap();
        assert!(
            near > 0.0 && near <= 2.0 * super::TOLERANCE.linear(),
            "{near}"
        );
        let (min, max) = super::mesh_box(&mesh).unwrap();
        let end = [1.8_f64.cos(), 0.6 * 1.8_f64.sin()];
        assert!((0..2).all(|axis| min[axis] - near <= end[axis] && end[axis] <= max[axis] + near));
    }

    /// A boolean with a round cut is certified both ways
    /// (axiolid/kernel#348) and declared, and so is one with an elliptical
    /// cut (axiolid/kernel#514); a whole with a part certified one way beside
    /// one certified both ways is refused by name.
    #[test]
    fn a_boolean_with_a_round_or_an_elliptical_cut_is_measured() {
        use axiolid_profile::{CircleProfile, EllipseProfile, Profile};
        let backend = ifc_geometry::compile::default_backend();
        let round = Profile::Circle(CircleProfile {
            radius: 0.25,
            thickness: None,
        });
        let (graph, root) = plate_with_a_hole(round);
        assert!(matches!(
            super::compile(&backend, &graph, root, 0.0),
            Ok((_, super::Fit::Within(width))) if width <= 2.0 * super::TOLERANCE.linear()
        ));
        let (_, mut beside) = backend
            .compile_mesh_with_deviation(
                &graph,
                root,
                &super::ExecutionOptions::new(super::TOLERANCE),
            )
            .unwrap();
        let elliptical = Profile::Ellipse(EllipseProfile {
            semi_axis_x: 0.3,
            semi_axis_y: 0.2,
        });
        let (graph, root) = plate_with_a_hole(elliptical);
        assert!(matches!(
            super::compile(&backend, &graph, root, 0.0),
            Ok((_, super::Fit::Within(width))) if width <= 2.0 * super::TOLERANCE.linear()
        ));
        let mut tube = beside.contributions[0];
        tube.path = axiolid_mesh_compile::DeviationPath::SweptDisk;
        tube.detail = "";
        tube.mesh_to_exact = None;
        beside.contributions.push(tube);
        beside.two_sided = None;
        let refused = super::declared_width(&beside).unwrap_err();
        assert_eq!(refused.near, beside.bound);
        assert!(
            refused.why.contains("(a tube along a curve)"),
            "{refused:?}"
        );
    }

    /// A mesh with material farther from the body than the bound its report
    /// states one way (#413): the width declared is the other direction's,
    /// so what is measured holds the true value; without that direction
    /// nothing is declared.
    #[test]
    fn material_beyond_a_one_sided_bound_is_never_measured_within_it() {
        let backend = ifc_geometry::compile::default_backend();
        let (graph, root) = tube_graph(straight(), None);
        let (_, mut report) = backend
            .compile_mesh_with_deviation(
                &graph,
                root,
                &super::ExecutionOptions::new(super::TOLERANCE),
            )
            .unwrap();
        report.contributions[0].mesh_to_exact = Some(0.4);
        report.two_sided = Some(0.4);
        assert!(report.bound < Some(0.01));
        assert_eq!(super::declared_width(&report), Ok(0.4));
        report.contributions[0].mesh_to_exact = None;
        report.two_sided = None;
        assert!(super::declared_width(&report).is_err());
        // A part without any bound leaves nothing to say where the body is.
        report.contributions[0].bound = super::DeviationBound::Unbounded("no exact result");
        report.bound = None;
        let refused = super::declared_width(&report).unwrap_err();
        assert_eq!(refused.near, None);
        assert!(refused.why.contains("no exact result"), "{refused:?}");
    }

    #[test]
    fn a_small_length_is_printed_in_a_unit_that_tells_it() {
        let text = |metres| super::small_length(metres);
        assert_eq!(text(1e-8), "10.0 nm");
        assert_eq!(text(5e-7), "500 nm");
        assert_eq!(text(4e-4), "400 µm");
        assert_eq!(text(0.025), "25.0 mm");
    }

    /// A wall #90 4 m long (`x` -2 to 2), 0.35 m thick and 16 m high,
    /// clipped by `IfcPolygonalBoundedHalfSpace` #21 down its full height
    /// within a square 0.5 m across at its end (`x` 1.5 to 2): the material
    /// below the plane `z = 16` inside the boundary is removed, leaving
    /// 3.5 m x 0.35 m x 16 m = 19.6 m3.
    fn tall_wall_with_a_small_clip() -> String {
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCLOCALPLACEMENT($,#2);\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCUNITASSIGNMENT((#6));\n\
         #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
         #10=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,4.,0.35);\n\
         #11=IFCDIRECTION((0.,0.,1.));\n\
         #12=IFCEXTRUDEDAREASOLID(#10,#2,#11,16.);\n\
         #13=IFCCARTESIANPOINT((1.75,0.,16.));\n\
         #14=IFCAXIS2PLACEMENT3D(#13,$,$);\n\
         #15=IFCPLANE(#14);\n\
         #16=IFCCARTESIANPOINT((-0.25,-0.25));\n\
         #17=IFCCARTESIANPOINT((0.25,-0.25));\n\
         #18=IFCCARTESIANPOINT((0.25,0.25));\n\
         #19=IFCCARTESIANPOINT((-0.25,0.25));\n\
         #20=IFCPOLYLINE((#16,#17,#18,#19,#16));\n\
         #21=IFCPOLYGONALBOUNDEDHALFSPACE(#15,.T.,#14,#20);\n\
         #22=IFCBOOLEANCLIPPINGRESULT(.DIFFERENCE.,#12,#21);\n\
         #62=IFCSHAPEREPRESENTATION(#5,'Body','Clipping',(#22));\n\
         #63=IFCPRODUCTDEFINITIONSHAPE($,$,(#62));\n\
         #90=IFCWALL('0000000000000000000090',$,$,$,$,#3,#63,$,$);\n\
         ENDSEC;\nEND-ISO-10303-21;\n"
            .to_owned()
    }

    /// The volume a closed triangle mesh encloses, and its surface area.
    fn enclosed_volume_and_area(mesh: &axiolid_mesh::TriMesh) -> (f64, f64) {
        let origin = mesh.positions[0];
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|corners| {
                let [a, b, c] = [0, 1, 2].map(|k| mesh.positions[corners[k] as usize] - origin);
                (a.dot(b.cross(c)) / 6.0, (b - a).cross(c - a).length() / 2.0)
            })
            .fold((0.0, 0.0), |(volume, area), (v, a)| (volume + v, area + a))
    }

    /// engine#412 (axiolid/kernel#325): a tall wall clipped within a small
    /// boundary down its full height is measured, the clip cut through the
    /// whole wall since axiolid-mesh-compile 0.3.27. Before, the compiler
    /// cut only twice the boundary's extent deep and the mesh kept a strip
    /// 4 m high (more than 1 m3) the clip removes, so the body was refused.
    /// Its volume, within the surface its fit allows, holds the exact
    /// 19.6 m3 and stays tight, and its extents are the clipped wall's.
    #[test]
    fn a_small_bounded_clip_over_a_tall_wall_is_cut_through_and_measured() {
        let model = axioval_ifc::read_ifc_step(tall_wall_with_a_small_clip().as_bytes()).unwrap();
        let units = ifc_geometry::units::resolve(&model).unwrap();
        let backend = ifc_geometry::compile::default_backend();
        let exact = 3.5 * 0.35 * 16.0;

        let body = super::mesh(
            &backend,
            &model,
            &units,
            &super::Linear::default(),
            ifc_model::EntityId(90),
            false,
            super::NetOptions::default(),
        )
        .unwrap()
        .expect("a body");
        let deviation = match body.fit {
            super::Fit::Exact => 0.0,
            super::Fit::Within(bound) => bound,
        };
        assert!(deviation <= super::TOLERANCE.linear(), "{deviation}");
        // Every point of the true surface lies within `deviation` of the
        // mesh, so the true volume lies within its area times that, plus
        // the rounding of summing the mesh's volume.
        let (volume, area) = enclosed_volume_and_area(&body.mesh);
        let slack = area * deviation + 1e-9;
        let (low, high) = (volume - slack, volume + slack);
        assert!(
            low <= exact && exact <= high,
            "[{low}, {high}] against {exact}"
        );
        assert!(high - low < 1e-6, "[{low}, {high}]");

        // The clip reaches the wall's foot, so its end stops at x = 1.5 for
        // the wall's whole height of 16 m.
        let (min, max) = super::mesh_box(&body.mesh).expect("triangles");
        for (axis, (low, high)) in [(-2.0, 1.5), (-0.175, 0.175), (0.0, 16.0)]
            .into_iter()
            .enumerate()
        {
            assert!(
                (min[axis] - low).abs() <= deviation + 1e-9
                    && (max[axis] - high).abs() <= deviation + 1e-9,
                "axis {axis}: {min:?} {max:?}"
            );
        }

        // Its elevations are stated by its construction as well: a clip
        // only removes material from the extrusion it cuts.
        let mut session = super::session(&model, &units);
        let root = ifc_geometry::lower::lower_product_representation(
            &mut session,
            ifc_model::EntityId(90),
            ifc_geometry::RepresentationPurpose::Body,
        )
        .unwrap()
        .expect("a body");
        let lowered = session.finish(root).unwrap();
        let height = super::certified_vertical_extent(&lowered.graph, lowered.root).unwrap();
        let (bottom, top) = height.outer;
        assert!(
            (-1e-9..=0.0).contains(&bottom) && (16.0..16.0 + 1e-9).contains(&top),
            "{height:?}"
        );
    }

    /// A quarter-ring wall #29 about the origin (radii 4.8 to 5, 0 to 90
    /// degrees, 3 m high) voided by opening #49, an annular sector between
    /// `inner` and `outer` from 40 to 50 degrees and `z` 1 to 2: each
    /// profile an `IfcIndexedPolyCurve` of two arcs and two lines.
    fn curved_wall_with_an_opening(outer: f64, inner: f64) -> String {
        let sector = |first: u32, (outer, inner): (f64, f64), (from, to): (f64, f64)| {
            let middle = f64::midpoint(from, to);
            let at = |r: f64, angle: f64| format!("({:?},{:?})", r * angle.cos(), r * angle.sin());
            let [list, curve, profile] = [0, 1, 2].map(|offset| first + offset);
            format!(
                "#{list}=IFCCARTESIANPOINTLIST2D(({},{},{},{},{},{}),$);\n\
                 #{curve}=IFCINDEXEDPOLYCURVE(#{list},(IFCARCINDEX((1,2,3)),IFCLINEINDEX((3,4)),\
                 IFCARCINDEX((4,5,6)),IFCLINEINDEX((6,1))),.F.);\n\
                 #{profile}=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{curve});\n",
                at(outer, from),
                at(outer, middle),
                at(outer, to),
                at(inner, to),
                at(inner, middle),
                at(inner, from),
            )
        };
        let (from, to) = (40.0_f64.to_radians(), 50.0_f64.to_radians());
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #3=IFCLOCALPLACEMENT($,#2);\n\
             #4=IFCDIRECTION((0.,0.,1.));\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #7=IFCUNITASSIGNMENT((#6));\n\
             #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
             {}#25=IFCEXTRUDEDAREASOLID(#22,#2,#4,3.);\n\
             #26=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#25));\n\
             #27=IFCPRODUCTDEFINITIONSHAPE($,$,(#26));\n\
             #29=IFCWALL('0000000000000000000029',$,$,$,$,#3,#27,$,$);\n\
             {}#43=IFCCARTESIANPOINT((0.,0.,1.));\n\
             #44=IFCAXIS2PLACEMENT3D(#43,$,$);\n\
             #45=IFCEXTRUDEDAREASOLID(#42,#44,#4,1.);\n\
             #46=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#45));\n\
             #47=IFCPRODUCTDEFINITIONSHAPE($,$,(#46));\n\
             #49=IFCOPENINGELEMENT('0000000000000000000049',$,$,$,$,#3,#47,$,.OPENING.);\n\
             #50=IFCRELVOIDSELEMENT('0000000000000000000050',$,$,$,#29,#49);\n\
             ENDSEC;\nEND-ISO-10303-21;\n",
            sector(20, (5.0, 4.8), (0.0, std::f64::consts::FRAC_PI_2)),
            sector(40, (outer, inner), (from, to)),
        )
    }

    /// engine#403 (axiolid/kernel#324): a curved wall whose opening or
    /// niche shares its curved faces, cut through the full thickness with
    /// both cylinders coincident, flush with the inner face, or with its
    /// inner arc a unit in the last place inside it, was unmeasured: the
    /// exact boolean the deviation is measured against refused it ("exact
    /// boolean whose kept faces do not sew into a solid"). Since
    /// axiolid-mesh-compile 0.3.27 it reads the coincident faces as one
    /// surface within tolerance, reports that move, and the wall is
    /// measured within a certified bound. Its volume, within the surface
    /// that bound allows, holds the annular sectors' closed form.
    ///
    /// Two of the three meshes keep skins across the opening, no thicker
    /// than a chord's sag, where the operands' facets differ: the arcs'
    /// centres, read back from three points each, agree to 4e-14 m, just
    /// past the 16 machine epsilons the compiler takes for rounding there.
    /// Since 0.3.53 it measures the mesh against the exact wall too
    /// (axiolid/kernel#348), so those walls are declared within half the
    /// opening's width and the niche's depth, and what is read of them holds
    /// the true value. Once their meshes are clean they join the other.
    #[test]
    fn a_curved_wall_with_a_flush_opening_is_measured_within_a_certified_bound() {
        let ring = |outer: f64, inner: f64, sweep: f64, height: f64| {
            0.5 * sweep * (outer * outer - inner * inner) * height
        };
        let wall = ring(5.0, 4.8, std::f64::consts::FRAC_PI_2, 3.0);
        for (name, outer, inner, within) in [
            ("through", 5.0, 4.8, 0.5),
            ("flush niche", 4.9, 4.8, super::TOLERANCE.linear()),
            ("niche an ulp inside", 4.9, 4.8_f64.next_down(), 0.15),
        ] {
            let model =
                axioval_ifc::read_ifc_step(curved_wall_with_an_opening(outer, inner).as_bytes())
                    .unwrap();
            let units = ifc_geometry::units::resolve(&model).unwrap();
            let backend = ifc_geometry::compile::default_backend();
            let body = super::mesh(
                &backend,
                &model,
                &units,
                &super::Linear::default(),
                ifc_model::EntityId(29),
                false,
                super::NetOptions::default(),
            )
            .unwrap_or_else(|reason| panic!("{name}: {reason}"))
            .unwrap_or_else(|| panic!("{name}: no body"));
            let super::Fit::Within(bound) = body.fit else {
                panic!("{name}: a curved wall measured as exact");
            };
            assert!(bound > 0.0 && bound <= within, "{name}: {bound}");
            let exact = wall - ring(outer, inner.max(4.8), 10.0_f64.to_radians(), 1.0);
            let (volume, area) = enclosed_volume_and_area(&body.mesh);
            let slack = area * bound + 1e-9;
            assert!(
                (volume - exact).abs() <= slack,
                "{name}: {volume} m3 against {exact} m3 within {slack}"
            );
            // Cut, not the uncut wall.
            assert!(
                wall - volume > slack || within > super::TOLERANCE.linear(),
                "{name}: {volume} m3, {wall} m3 uncut"
            );
        }
    }

    /// An annular-sector wall #29 about the origin (radii 6 to 6.25, 0 to
    /// 60 degrees, 3 m high) voided by one opening per `(from, to)` pair of
    /// angles: a wedge with radial sides from radius 5 to 7 and `z` 0.5 to
    /// 2.5, each its own `IfcOpeningElement` in the order given.
    fn curved_wall_with_a_row_of_openings(openings: &[(f64, f64)]) -> String {
        use std::fmt::Write as _;
        let at = |r: f64, angle: f64| format!("({:?},{:?})", r * angle.cos(), r * angle.sin());
        let (from, to) = (0.0, std::f64::consts::FRAC_PI_3);
        let middle = f64::midpoint(from, to);
        let mut data = format!(
            "#20=IFCCARTESIANPOINTLIST2D(({},{},{},{},{},{}),$);\n\
             #21=IFCINDEXEDPOLYCURVE(#20,(IFCARCINDEX((1,2,3)),IFCLINEINDEX((3,4)),\
             IFCARCINDEX((4,5,6)),IFCLINEINDEX((6,1))),.F.);\n\
             #22=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#21);\n\
             #25=IFCEXTRUDEDAREASOLID(#22,#2,#4,3.);\n\
             #26=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#25));\n\
             #27=IFCPRODUCTDEFINITIONSHAPE($,$,(#26));\n\
             #29=IFCWALL('0000000000000000000029',$,$,$,$,#3,#27,$,$);\n\
             #30=IFCCARTESIANPOINT((0.,0.,0.5));\n\
             #31=IFCAXIS2PLACEMENT3D(#30,$,$);\n",
            at(6.25, from),
            at(6.25, middle),
            at(6.25, to),
            at(6.0, to),
            at(6.0, middle),
            at(6.0, from),
        );
        for (index, &(from, to)) in openings.iter().enumerate() {
            let first = 100 + 10 * u32::try_from(index).unwrap();
            let [list, curve, profile, solid, shape, product, opening, rel] =
                [0, 1, 2, 3, 4, 5, 6, 7].map(|offset| first + offset);
            write!(
                data,
                "#{list}=IFCCARTESIANPOINTLIST2D(({},{},{},{}),$);\n\
                 #{curve}=IFCINDEXEDPOLYCURVE(#{list},(IFCLINEINDEX((1,2,3,4,1))),.F.);\n\
                 #{profile}=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{curve});\n\
                 #{solid}=IFCEXTRUDEDAREASOLID(#{profile},#31,#4,2.);\n\
                 #{shape}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{solid}));\n\
                 #{product}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}));\n\
                 #{opening}=IFCOPENINGELEMENT('{opening:022}',$,$,$,$,#3,#{product},$,.OPENING.);\n\
                 #{rel}=IFCRELVOIDSELEMENT('{rel:022}',$,$,$,#29,#{opening});\n",
                at(5.0, from),
                at(7.0, from),
                at(7.0, to),
                at(5.0, to),
            )
            .unwrap();
        }
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #3=IFCLOCALPLACEMENT($,#2);\n\
             #4=IFCDIRECTION((0.,0.,1.));\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #7=IFCUNITASSIGNMENT((#6));\n\
             #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
             {data}ENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    /// engine#417 (axiolid/kernel#332): a curved wall whose openings abut,
    /// each side reaching 15 µm or 0.6 mm past its neighbour's (the
    /// kernel's own configuration), or reach a few micrometres past the
    /// wall's ends, was unmeasured: the exact boolean the deviation is
    /// measured against met "a point too close to a face boundary to
    /// classify", so the mesh had no certified bound. Since
    /// axiolid-mesh-compile 0.3.28 the boolean is cut again at a finer
    /// tolerance and such points are classified exactly, and the wall is
    /// measured within a certified bound under the millimetre. Its volume,
    /// within the surface that bound allows, holds the sectors' closed
    /// form.
    #[test]
    fn a_curved_wall_with_abutting_openings_is_measured_within_a_certified_bound() {
        let ring = |sweep: f64, height: f64| 0.5 * sweep * (6.25 * 6.25 - 6.0 * 6.0) * height;
        let wall = ring(std::f64::consts::FRAC_PI_3, 3.0);
        let deg = f64::to_radians;
        // Angles 2.5e-6 and 1e-4 are 15 µm and 0.6 mm at the wall.
        let (drift, near) = (2.5e-6, 1e-4);
        for (name, openings, removed) in [
            (
                "abutting each other",
                vec![
                    (deg(20.0), deg(26.0)),
                    (deg(14.0), deg(20.0) + drift),
                    (deg(8.0), deg(14.0) + drift),
                    (deg(26.0) - near, deg(32.0)),
                    (deg(40.0), deg(48.0)),
                ],
                deg(24.0) + deg(8.0),
            ),
            (
                "past the wall's ends",
                vec![
                    (-drift, deg(6.0)),
                    (deg(6.0) - drift, deg(12.0)),
                    (deg(52.0), deg(60.0) + drift),
                ],
                deg(12.0) + deg(8.0),
            ),
        ] {
            let model = axioval_ifc::read_ifc_step(
                curved_wall_with_a_row_of_openings(&openings).as_bytes(),
            )
            .unwrap();
            let units = ifc_geometry::units::resolve(&model).unwrap();
            let backend = ifc_geometry::compile::default_backend();
            let body = super::mesh(
                &backend,
                &model,
                &units,
                &super::Linear::default(),
                ifc_model::EntityId(29),
                false,
                super::NetOptions::default(),
            )
            .unwrap_or_else(|reason| panic!("{name}: {reason}"))
            .unwrap_or_else(|| panic!("{name}: no body"));
            let super::Fit::Within(bound) = body.fit else {
                panic!("{name}: a curved wall measured as exact");
            };
            assert!(
                bound > 0.0 && bound < super::TOLERANCE.linear(),
                "{name}: {bound}"
            );
            let exact = wall - ring(removed, 2.0);
            let (volume, area) = enclosed_volume_and_area(&body.mesh);
            let slack = area * bound + 1e-9;
            assert!(
                (volume - exact).abs() <= slack,
                "{name}: {volume} m3 against {exact} m3 within {slack}"
            );
        }
    }

    /// An opening's profile on a wall's elevation (`x` right, `z` up).
    #[derive(Clone, Copy)]
    enum Cut {
        /// The box over `x0..x1` and `z0..z1`.
        Box(f64, f64, f64, f64),
        /// The disk of radius `r` about `(x, z)`.
        Disk(f64, f64, f64),
    }

    /// A wall #29 5 m long, 0.25 m thick and 3 m high (a corner at the
    /// origin, its length along `x`) voided by one opening per
    /// `(cut, back, depth)`: the cut extruded along `-y` from `y = back` by
    /// `depth`, each its own `IfcOpeningElement` in the order given.
    fn wall_with_openings(openings: &[(Cut, f64, f64)]) -> String {
        use std::fmt::Write as _;
        let mut data = String::from(
            "#35=IFCCARTESIANPOINT((2.5,0.125));\n\
             #36=IFCAXIS2PLACEMENT2D(#35,$);\n\
             #34=IFCRECTANGLEPROFILEDEF(.AREA.,$,#36,5.,0.25);\n\
             #40=IFCEXTRUDEDAREASOLID(#34,#2,#4,3.);\n\
             #41=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#40));\n\
             #42=IFCPRODUCTDEFINITIONSHAPE($,$,(#41));\n\
             #29=IFCWALLSTANDARDCASE('0000000000000000000029',$,$,$,$,#3,#42,$,.STANDARD.);\n\
             #43=IFCDIRECTION((0.,-1.,0.));\n\
             #44=IFCDIRECTION((1.,0.,0.));\n",
        );
        for (index, &(cut, back, depth)) in openings.iter().enumerate() {
            let first = 100 + 10 * u32::try_from(index).unwrap();
            let [
                at,
                place,
                centre,
                at2d,
                profile,
                solid,
                shape,
                product,
                opening,
                rel,
            ] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(|offset| first + offset);
            let (x, z, profile_def) = match cut {
                Cut::Box(x0, x1, z0, z1) => (
                    f64::midpoint(x0, x1),
                    f64::midpoint(z0, z1),
                    format!(
                        "IFCRECTANGLEPROFILEDEF(.AREA.,$,#{at2d},{:?},{:?})",
                        x1 - x0,
                        z1 - z0
                    ),
                ),
                Cut::Disk(x, z, r) => {
                    (x, z, format!("IFCCIRCLEPROFILEDEF(.AREA.,$,#{at2d},{r:?})"))
                }
            };
            write!(
                data,
                "#{at}=IFCCARTESIANPOINT((0.,{back:?},0.));\n\
                 #{place}=IFCAXIS2PLACEMENT3D(#{at},#43,#44);\n\
                 #{centre}=IFCCARTESIANPOINT(({x:?},{z:?}));\n\
                 #{at2d}=IFCAXIS2PLACEMENT2D(#{centre},$);\n\
                 #{profile}={profile_def};\n\
                 #{solid}=IFCEXTRUDEDAREASOLID(#{profile},#{place},#4,{depth:?});\n\
                 #{shape}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{solid}));\n\
                 #{product}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}));\n\
                 #{opening}=IFCOPENINGELEMENT('{opening:022}',$,$,$,$,#3,#{product},$,.OPENING.);\n\
                 #{rel}=IFCRELVOIDSELEMENT('{rel:022}',$,$,$,#29,#{opening});\n",
            )
            .unwrap();
        }
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #3=IFCLOCALPLACEMENT($,#2);\n\
             #4=IFCDIRECTION((0.,0.,1.));\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #7=IFCUNITASSIGNMENT((#6));\n\
             #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
             {data}ENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    /// engine#418 (axiolid/kernel#334): a wall less a door and a window
    /// whose caps lie `e` outside and inside its faces, two windows
    /// abutting `e` apart (the kernel's own configuration, `e` up to
    /// `3e-8`) and a round window was unmeasured: the exact boolean the
    /// deviation is measured against reads such faces as one surface
    /// within tolerance, and its result's loops close only within those
    /// readings, which the deviation measurement refused ("an exact face's
    /// loops do not close in its parameters"), so the mesh had no
    /// certified bound. A wall of flat faces only is planar, compiled
    /// exact without a report, and never meets it; the round window takes
    /// the report. Since axiolid-mesh-compile 0.3.30 the measurement
    /// admits the readings the boolean took, and a wall whose caps lie on
    /// its faces is measured within a certified bound under the
    /// millimetre. Its volume, within the surface that bound allows,
    /// holds the closed form. Since 0.3.44 a mesh with more shells than
    /// the exact result is not bounded (axiolid/kernel#392): caps `e` off
    /// the faces leave such a shell, unmeasured by that name.
    #[test]
    fn a_wall_with_openings_coinciding_within_the_booleans_readings_names_an_extra_shell() {
        let t = 0.25;
        // The door and the first window go through (their caps read as
        // flush), the abutting windows remove `3.8..4.8` together, and the
        // disk of radius 0.3 about x = 2.0, z = 1.5 goes through.
        let flat = 1.0 * 2.2 + 1.0 * 1.0 + 1.0 * 0.5;
        let disk = std::f64::consts::PI * 0.3 * 0.3;
        let exact = (5.0 * 3.0 - flat - disk) * t;
        for e in [0.0, 1e-8, 3e-8] {
            let name = format!("e = {e:e}");
            let openings = [
                // A door on the bottom face, its caps `e` outside the wall's.
                (Cut::Box(0.5, 1.5, 0.0, 2.2), t + e, t + 2.0 * e),
                // A window, its caps `e` inside them.
                (Cut::Box(2.5, 3.5, 1.0, 2.0), t - e, t - 2.0 * e),
                // Two abutting windows through the wall, the shared side `e` apart.
                (Cut::Box(3.8, 4.3, 0.5, 1.0), 0.3, 0.35),
                (Cut::Box(4.3 - e, 4.8, 0.5, 1.0), 0.3, 0.35),
                (Cut::Disk(2.0, 1.5, 0.3), t + 0.1, t + 0.2),
            ];
            let model =
                axioval_ifc::read_ifc_step(wall_with_openings(&openings).as_bytes()).unwrap();
            let units = ifc_geometry::units::resolve(&model).unwrap();
            let backend = ifc_geometry::compile::default_backend();
            let compiled = super::mesh(
                &backend,
                &model,
                &units,
                &super::Linear::default(),
                ifc_model::EntityId(29),
                false,
                super::NetOptions::default(),
            );
            if e > 0.0 {
                let reason = compiled
                    .err()
                    .unwrap_or_else(|| panic!("{name}: measured with its extra shell"));
                assert!(
                    reason.contains("more shells than the exact result"),
                    "{name}: {reason}"
                );
                continue;
            }
            let body = compiled
                .unwrap_or_else(|reason| panic!("{name}: {reason}"))
                .unwrap_or_else(|| panic!("{name}: no body"));
            let super::Fit::Within(bound) = body.fit else {
                panic!("{name}: a wall with a round window measured as exact");
            };
            assert!(
                bound > 0.0 && bound < super::TOLERANCE.linear(),
                "{name}: {bound}"
            );
            let (volume, area) = enclosed_volume_and_area(&body.mesh);
            let slack = area * bound + 1e-9;
            assert!(
                (volume - exact).abs() <= slack,
                "{name}: {volume} m3 against {exact} m3 within {slack}"
            );
        }
    }

    /// engine#224, openbimrs/ifc#355: a product on a linear placement with
    /// a positive `OffsetLateral` lies to the LEFT of the basis curve's
    /// direction, and its local Z is up. The curve runs along +Y, so left
    /// is -X: a 1 m square column 3 m tall, 5 m along and 2 m left, spans
    /// x -2.5..-1.5, y 4.5..5.5 and z 0..3. Before 0.10 it moved right and
    /// its Z lay along the lateral.
    #[test]
    fn a_lateral_offset_places_a_product_left_of_its_curve_and_upright() {
        let model = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4X3_ADD2'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #4=IFCDIRECTION((0.,0.,1.));\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #9001=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #9002=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
             #9003=IFCUNITASSIGNMENT((#9001,#9002));\n\
             #9004=IFCPROJECT('0000000000000000009004',$,'P',$,$,$,$,(#5),#9003);\n\
             #90=IFCPOLYLINE((#1,#91));\n\
             #91=IFCCARTESIANPOINT((0.,20.,0.));\n\
             #92=IFCPOINTBYDISTANCEEXPRESSION(IFCLENGTHMEASURE(5.),2.,$,$,#90);\n\
             #93=IFCAXIS2PLACEMENTLINEAR(#92,$,$);\n\
             #94=IFCLINEARPLACEMENT($,#93,$);\n\
             #95=IFCCARTESIANPOINT((0.,0.));\n\
             #96=IFCAXIS2PLACEMENT2D(#95,$);\n\
             #97=IFCRECTANGLEPROFILEDEF(.AREA.,$,#96,1.,1.);\n\
             #98=IFCEXTRUDEDAREASOLID(#97,#2,#4,3.);\n\
             #99=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#98));\n\
             #100=IFCPRODUCTDEFINITIONSHAPE($,$,(#99));\n\
             #101=IFCBUILDINGELEMENTPROXY('0000000000000000000101',$,$,$,$,#94,#100,$,$);\n\
             ENDSEC;\nEND-ISO-10303-21;\n";
        let model = axioval_ifc::read_ifc_step(model.as_bytes()).unwrap();
        let units = ifc_geometry::units::resolve(&model).unwrap();
        let linear = super::Linear::scan(&model, &units);
        assert!(linear.refused.is_empty(), "{linear:?}");
        let backend = ifc_geometry::compile::default_backend();
        let body = super::mesh(
            &backend,
            &model,
            &units,
            &linear,
            ifc_model::EntityId(101),
            false,
            super::NetOptions::default(),
        )
        .unwrap()
        .expect("a body");
        let (mut min, mut max) = ([f64::MAX; 3], [f64::MIN; 3]);
        for point in &body.mesh.positions {
            for (axis, value) in [point.x, point.y, point.z].into_iter().enumerate() {
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
        for (got, want) in min
            .into_iter()
            .chain(max)
            .zip([-2.5, 4.5, 0.0, -1.5, 5.5, 3.0])
        {
            assert!((got - want).abs() < 1e-9, "{min:?} {max:?}");
        }
    }

    /// engine#218: only IFC4 and IFC4X3 state that a `Reference`
    /// representation of an opening is not subtracted.
    #[test]
    fn reference_openings_are_taken_as_applied_only_where_the_release_says_so() {
        use ifc_geometry::lower::ReferenceOnlyOpenings;
        for (schema, policy) in [
            (Some("IFC4"), ReferenceOnlyOpenings::TakeAsApplied),
            (Some("IFC4X3"), ReferenceOnlyOpenings::TakeAsApplied),
            (Some("IFC2X3"), ReferenceOnlyOpenings::Refuse),
            (Some("IFC4X1"), ReferenceOnlyOpenings::Refuse),
            (None, ReferenceOnlyOpenings::Refuse),
        ] {
            assert_eq!(
                super::net_options(schema).reference_only_openings,
                policy,
                "{schema:?}"
            );
        }
    }

    /// An opening taken as applied has its `Reference` solid as its void,
    /// placed as its representation is: a 1 m prism at x 1.5..2.5 lifted
    /// 2 m by the opening's placement.
    #[test]
    fn an_applied_openings_void_is_its_reference_solid() {
        let model = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #4=IFCDIRECTION((0.,0.,1.));\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #9001=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #9002=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
             #9003=IFCUNITASSIGNMENT((#9001,#9002));\n\
             #9004=IFCPROJECT('0000000000000000009004',$,'P',$,$,$,$,(#5),#9003);\n\
             #6=IFCCARTESIANPOINT((0.,0.,2.));\n\
             #7=IFCAXIS2PLACEMENT3D(#6,$,$);\n\
             #8=IFCLOCALPLACEMENT($,#7);\n\
             #200=IFCRECTANGLEPROFILEDEF(.AREA.,$,#201,1.,1.);\n\
             #201=IFCAXIS2PLACEMENT2D(#202,$);\n\
             #202=IFCCARTESIANPOINT((2.,0.));\n\
             #205=IFCEXTRUDEDAREASOLID(#200,#2,#4,1.);\n\
             #206=IFCSHAPEREPRESENTATION(#5,'Reference','SweptSolid',(#205));\n\
             #207=IFCPRODUCTDEFINITIONSHAPE($,$,(#206));\n\
             #208=IFCOPENINGELEMENT('0000000000000000000208',$,$,$,$,#8,#207,$,.OPENING.);\n\
             #210=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#205));\n\
             #211=IFCPRODUCTDEFINITIONSHAPE($,$,(#206,#210));\n\
             #212=IFCOPENINGELEMENT('0000000000000000000212',$,$,$,$,#8,#211,$,.OPENING.);\n\
             ENDSEC;\nEND-ISO-10303-21;\n";
        let model = axioval_ifc::read_ifc_step(model.as_bytes()).unwrap();
        let units = ifc_geometry::units::resolve(&model).unwrap();
        let backend = ifc_geometry::compile::default_backend();
        let (mesh, fit) = super::reference_void(
            &backend,
            &model,
            &units,
            &super::Linear::default(),
            ifc_model::EntityId(208),
        )
        .unwrap();
        assert_eq!(fit, super::Fit::Exact);
        let (mut min, mut max) = ([f64::MAX; 3], [f64::MIN; 3]);
        for point in &mesh.positions {
            for (axis, value) in [point.x, point.y, point.z].into_iter().enumerate() {
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
        for (got, want) in min
            .into_iter()
            .chain(max)
            .zip([1.5, -0.5, 2.0, 2.5, 0.5, 3.0])
        {
            assert!((got - want).abs() < 1e-9, "{min:?} {max:?}");
        }
        // An opening with a `Body` beside its `Reference` was never taken
        // as applied; its void is refused here.
        let refusal = super::reference_void(
            &backend,
            &model,
            &units,
            &super::Linear::default(),
            ifc_model::EntityId(212),
        )
        .unwrap_err();
        assert!(refusal.contains("not 'Reference'"), "{refusal}");
    }

    /// An opening authored only as a `Reference` `IfcPolygonalFaceSet` is
    /// measured as the solid of its void when the face set is closed, and
    /// refused, naming what is missing, when it is open (#473).
    #[test]
    fn a_reference_only_opening_is_a_void_when_its_face_set_is_closed() {
        let model = |faces: &str, closed: &str| {
            format!(
                "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
                 #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
                 #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
                 #3=IFCLOCALPLACEMENT($,#2);\n\
                 #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
                 #9001=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
                 #9003=IFCUNITASSIGNMENT((#9001));\n\
                 #9004=IFCPROJECT('0000000000000000009004',$,'P',$,$,$,$,(#5),#9003);\n\
                 #200=IFCCARTESIANPOINTLIST3D(((0.,0.,0.),(1.,0.,0.),(1.,1.,0.),(0.,1.,0.),\
                 (0.,0.,1.),(1.,0.,1.),(1.,1.,1.),(0.,1.,1.)));\n\
                 #201=IFCINDEXEDPOLYGONALFACE((1,4,3,2));\n\
                 #202=IFCINDEXEDPOLYGONALFACE((1,2,6,5));\n\
                 #203=IFCINDEXEDPOLYGONALFACE((3,4,8,7));\n\
                 #204=IFCINDEXEDPOLYGONALFACE((4,1,5,8));\n\
                 #205=IFCINDEXEDPOLYGONALFACE((2,3,7,6));\n\
                 #206=IFCINDEXEDPOLYGONALFACE((5,6,7,8));\n\
                 #207=IFCPOLYGONALFACESET(#200,{closed},({faces}),$);\n\
                 #208=IFCSHAPEREPRESENTATION(#5,'Reference','Tessellation',(#207));\n\
                 #209=IFCPRODUCTDEFINITIONSHAPE($,$,(#208));\n\
                 #29=IFCOPENINGELEMENT('0000000000000000000029',$,$,$,$,#3,#209,$,.OPENING.);\n\
                 ENDSEC;\nEND-ISO-10303-21;\n"
            )
        };
        let attached = |bytes: &str| {
            let session = import_ifc_session("opening.ifc", bytes.as_bytes()).unwrap();
            let models: super::ModelBytes = session
                .snapshots()
                .map(|snapshot| (snapshot.source().clone(), bytes.as_bytes().to_vec()))
                .collect();
            attach(session, &models, super::Options::default())
                .unwrap()
                .1
        };
        let closed = attached(&model("#201,#202,#203,#204,#205,#206", ".T."));
        assert_eq!(closed.voids, 1, "{closed:?}");
        let open = attached(&model("#201,#202,#203,#204,#205", ".F."));
        assert_eq!(open.voids, 0, "{open:?}");
    }

    /// A closed, outward box from `min` to `max`.
    fn cuboid([x0, y0, z0]: [f64; 3], [x1, y1, z1]: [f64; 3]) -> axiolid_mesh::TriMesh {
        use axiolid_core::Point3;
        axiolid_mesh::TriMesh::new(
            vec![
                Point3::new(x0, y0, z0),
                Point3::new(x1, y0, z0),
                Point3::new(x1, y1, z0),
                Point3::new(x0, y1, z0),
                Point3::new(x0, y0, z1),
                Point3::new(x1, y0, z1),
                Point3::new(x1, y1, z1),
                Point3::new(x0, y1, z1),
            ],
            vec![
                0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0,
                7, 3, 1, 2, 6, 1, 6, 5,
            ],
        )
    }

    /// Two meshes as one, unjoined.
    fn joined(
        first: &axiolid_mesh::TriMesh,
        second: &axiolid_mesh::TriMesh,
    ) -> axiolid_mesh::TriMesh {
        let offset = u32::try_from(first.positions.len()).unwrap();
        let mut positions = first.positions.clone();
        positions.extend(second.positions.iter().copied());
        let mut indices = first.indices.clone();
        indices.extend(second.indices.iter().map(|index| index + offset));
        axiolid_mesh::TriMesh::new(positions, indices)
    }

    /// Whether `opening` cuts a part meshed as `part` within `fit`.
    fn decide(
        part: axiolid_mesh::TriMesh,
        fit: super::Fit,
        opening: &axiolid_mesh::TriMesh,
    ) -> super::Cut {
        use axioval_ir::SourceId;
        let source = SourceId::new("ifc-step", "model.ifc").unwrap();
        let body = super::Body {
            mesh: part,
            fit,
            boundary: super::Boundary::None,
            height: None,
            applied: Vec::new(),
            taken: Vec::new(),
        };
        super::cuts(
            &ObjectId::new(source.clone(), "#1").unwrap(),
            &body,
            &ObjectId::new(source, "#2").unwrap(),
            opening,
            super::Fit::Exact,
        )
    }

    /// A whole's opening cuts a part only where it reaches into its
    /// material beyond the touching depth (#223): an opening through an
    /// uncut part or inside it cuts; one flush with a hole already cut,
    /// within the depth of it, or apart, does not; a part inside the
    /// opening is told apart; and a tessellated part merely touching the
    /// opening is undecided, never taken as cut or clear.
    #[test]
    fn a_wholes_opening_cuts_a_part_only_where_it_reaches_into_its_material() {
        use super::{Cut, Fit};
        let door = cuboid([1.5, -0.2, 0.0], [2.5, 0.2, 2.1]);

        // An uncut layer through the door, exact or tessellated.
        let layer = cuboid([0.0, -0.1, 0.0], [4.0, 0.0, 3.0]);
        assert_eq!(decide(layer.clone(), Fit::Exact, &door), Cut::Cuts);
        assert_eq!(decide(layer, Fit::Within(0.001), &door), Cut::Cuts);
        // The layer's piece left of the hole already cut: flush.
        let left = cuboid([0.0, -0.1, 0.0], [1.5, 0.0, 3.0]);
        assert_eq!(decide(left.clone(), Fit::Exact, &door), Cut::Clear);
        // Apart, and a block within the door.
        let apart = cuboid([3.0, -0.1, 0.0], [4.0, 0.0, 3.0]);
        assert_eq!(decide(apart, Fit::Exact, &door), Cut::Clear);
        let block = cuboid([1.9, -0.1, 0.5], [2.1, 0.0, 1.5]);
        assert_eq!(decide(block, Fit::Exact, &door), Cut::Inside);
        // A tessellated piece flush with the hole: its true surface may
        // reach into the door by its deviation.
        assert!(
            matches!(decide(left, Fit::Within(0.001), &door), Cut::Undecided(_)),
            "a tessellated touch is undecided"
        );
        // Written 5 µm into the hole's jamb, the opening only touches the
        // piece; 50 µm into it, it cuts.
        for (reach, expected) in [(5e-6, Cut::Clear), (5e-5, Cut::Cuts)] {
            let piece = cuboid([0.0, -0.1, 0.0], [1.5 + reach, 0.0, 3.0]);
            assert_eq!(decide(piece, Fit::Exact, &door), expected, "{reach}");
        }
        // A sliver of an opening across the jamb, nowhere 20 µm thick,
        // holds no core: it cuts nothing beyond the touching depth.
        let sliver = axiolid_mesh::TriMesh::new(
            vec![
                axiolid_core::Point3::new(1.499_995, -0.1, 0.0),
                axiolid_core::Point3::new(1.499_995, 0.0, 0.0),
                axiolid_core::Point3::new(1.499_995, -0.05, 1.0),
                axiolid_core::Point3::new(1.500_005, -0.05, 0.5),
            ],
            vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3],
        );
        let left = cuboid([0.0, -0.1, 0.0], [1.5, 0.0, 3.0]);
        assert_eq!(decide(left, Fit::Exact, &sliver), Cut::Clear);
        // An opening wholly inside a part's material (a cavity) cuts it.
        let cavity = cuboid([1.0, -0.15, 0.5], [1.2, -0.05, 0.7]);
        let solid = cuboid([0.0, -0.2, 0.0], [2.0, 0.0, 1.0]);
        assert_eq!(decide(solid, Fit::Exact, &cavity), Cut::Cuts);
    }

    /// An opening of several pieces is read piece by piece, and one of a
    /// profile that is not convex prism by prism (#223): a frame and leaf
    /// written as two boxes, and an L-shaped opening whose notch a part
    /// fills flush, are decided as their shapes are, not as their boxes.
    #[test]
    fn a_wholes_opening_of_several_pieces_or_any_profile_is_read_by_its_shape() {
        use super::{Cut, Fit};
        use axiolid_core::Point3;

        let framed = joined(
            &cuboid([1.5, -0.2, 0.0], [1.6, 0.2, 2.1]),
            &cuboid([1.6, -0.2, 0.0], [2.5, 0.2, 2.1]),
        );
        let left = cuboid([0.0, -0.1, 0.0], [1.5, 0.0, 3.0]);
        assert_eq!(decide(left, Fit::Exact, &framed), Cut::Clear);
        let layer = cuboid([0.0, -0.1, 0.0], [4.0, 0.0, 3.0]);
        assert_eq!(decide(layer.clone(), Fit::Exact, &framed), Cut::Cuts);

        // The L of x 1.5..2.5, y -0.2..0.2 less x 1.5..2.0, y 0..0.2,
        // extruded 2.1 m up; caps triangulated, sides as quads.
        let profile = [
            [1.5, -0.2],
            [2.5, -0.2],
            [2.5, 0.2],
            [2.0, 0.2],
            [2.0, 0.0],
            [1.5, 0.0],
        ];
        let mut positions: Vec<Point3> = profile
            .iter()
            .map(|[x, y]| Point3::new(*x, *y, 0.0))
            .collect();
        positions.extend(profile.iter().map(|[x, y]| Point3::new(*x, *y, 2.1)));
        let mut indices = Vec::new();
        for [a, b, c] in [[0u32, 1, 4], [1, 2, 4], [2, 3, 4], [0, 4, 5]] {
            indices.extend([a, c, b, a + 6, b + 6, c + 6]);
        }
        for i in 0..6u32 {
            let j = (i + 1) % 6;
            indices.extend([i, j, j + 6, i, j + 6, i + 6]);
        }
        let notched = axiolid_mesh::TriMesh::new(positions, indices);
        // One prism per cap triangle, each within the opening.
        let cells = super::OpeningCell::all(&notched);
        assert_eq!(cells.len(), 4, "{cells:?}");
        assert!(cells.iter().all(|cell| cell.within), "{cells:?}");
        // A layer filling the notch, flush with the L's inner faces, is
        // clear of every prism; its box would hold it.
        let filling = cuboid([0.0, 0.0, 0.0], [2.0, 0.1, 3.0]);
        for cell in &cells {
            assert_eq!(
                super::cell_cut(&filling, cell, 0.0),
                Some(Cut::Clear),
                "{cell:?}"
            );
        }
        assert_eq!(decide(filling, Fit::Exact, &notched), Cut::Clear);
        assert_eq!(decide(layer, Fit::Exact, &notched), Cut::Cuts);
    }

    /// The closed, outward mesh of the cells of the grid `lines` that
    /// `filled` picks, turned by `angle` about the vertical and moved by
    /// `offset`.
    fn blocks(
        lines: [&[f64]; 3],
        filled: impl Fn([usize; 3]) -> bool,
        angle: f64,
        offset: [f64; 3],
    ) -> axiolid_mesh::TriMesh {
        let counts = lines.map(|line| line.len() - 1);
        let mut corners: std::collections::BTreeMap<[usize; 3], u32> =
            std::collections::BTreeMap::new();
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        let (sin, cos) = angle.sin_cos();
        let mut corner = |grid: [usize; 3]| {
            *corners.entry(grid).or_insert_with(|| {
                let [x, y, z] = [0, 1, 2].map(|axis| lines[axis][grid[axis]]);
                positions.push(axiolid_core::Point3::new(
                    offset[0] + cos * x - sin * y,
                    offset[1] + sin * x + cos * y,
                    offset[2] + z,
                ));
                u32::try_from(positions.len() - 1).unwrap()
            })
        };
        for i in 0..counts[0] {
            for j in 0..counts[1] {
                for k in 0..counts[2] {
                    let cell = [i, j, k];
                    if !filled(cell) {
                        continue;
                    }
                    for axis in 0..3 {
                        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                        for side in [0usize, 1] {
                            let neighbour = if side == 1 {
                                Some(cell[axis] + 1).filter(|index| *index < counts[axis])
                            } else {
                                cell[axis].checked_sub(1)
                            };
                            if neighbour.is_some_and(|index| {
                                let mut next = cell;
                                next[axis] = index;
                                filled(next)
                            }) {
                                continue;
                            }
                            let at = |a: usize, b: usize| {
                                let mut grid = cell;
                                grid[axis] += side;
                                grid[u] += a;
                                grid[v] += b;
                                grid
                            };
                            // Counter-clockwise about +axis; reversed below.
                            let mut quad = [at(0, 0), at(1, 0), at(1, 1), at(0, 1)];
                            if side == 0 {
                                quad.reverse();
                            }
                            let quad = quad.map(&mut corner);
                            indices.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]]);
                        }
                    }
                }
            }
        }
        axiolid_mesh::TriMesh::new(positions, indices)
    }

    /// A rebated window opening, written as one faceted Brep whose steps
    /// make it neither convex nor an extrusion, is read cell by convex
    /// cell of its own planes (#316). Turned and far from the origin, as
    /// corpus m13's openings are, its layers already cut flush with it
    /// share only rounding with it, and the cells decide them clear; a
    /// layer it reaches 50 µm into or runs through is cut, one 5 µm into
    /// only touched.
    #[test]
    fn a_wholes_stepped_opening_is_read_cell_by_cell_of_its_planes() {
        use super::{Cut, Fit};
        let (angle, offset) = (0.101_06, [88.9, -16.9, -1.67]);
        // The leaf's rebate: x 1.5..2.5 and z 1..2 for y -0.2..0, x 1.45..2.55
        // and z 1..2.05 for y 0..0.2.
        let window = blocks(
            [
                &[1.45, 1.5, 2.5, 2.55],
                &[-0.2, 0.0, 0.2],
                &[1.0, 2.0, 2.05],
            ],
            |[i, j, k]| j == 1 || (i == 1 && k == 0),
            angle,
            offset,
        );
        let cells = super::OpeningCell::all(&window);
        assert!(
            cells.len() > 1 && cells.iter().all(|cell| cell.within),
            "{cells:?}"
        );
        // A layer, 4 m by 3 m, with a hole (its x and z) already cut.
        let layer = |y: [f64; 2], [x0, x1]: [f64; 2], [z0, z1]: [f64; 2]| {
            blocks(
                [&[0.0, x0, x1, 4.0], &y, &[0.0, z0, z1, 3.0]],
                |[i, _, k]| i != 1 || k != 1,
                angle,
                offset,
            )
        };
        let front = layer([-0.1, 0.0], [1.5, 2.5], [1.0, 2.0]);
        assert_eq!(decide(front, Fit::Exact, &window), Cut::Clear);
        let back = layer([0.0, 0.1], [1.45, 2.55], [1.0, 2.05]);
        assert_eq!(decide(back, Fit::Exact, &window), Cut::Clear);
        for (reach, expected) in [(5e-6, Cut::Clear), (5e-5, Cut::Cuts)] {
            let back = layer([0.0, 0.1], [1.45 + reach, 2.55], [1.0, 2.05]);
            assert_eq!(decide(back, Fit::Exact, &window), expected, "{reach}");
        }
        let uncut = blocks(
            [&[0.0, 4.0], &[0.0, 0.1], &[0.0, 3.0]],
            |_| true,
            angle,
            offset,
        );
        assert_eq!(decide(uncut, Fit::Exact, &window), Cut::Cuts);
    }

    /// A part known within nanometres to micrometres, as one with faces
    /// warped by the rounding of their corners is, is decided as an exact
    /// one is (#562): touched along its jamb, it is clear, reached a
    /// micrometre into too, a millimetre into cut. So are a needle and a
    /// sheet reaching deep into the opening, however little they hold.
    /// Turned, and at a site's coordinates.
    #[test]
    fn a_wholes_opening_cuts_a_part_known_within_a_deviation_only_where_it_reaches() {
        use super::{Cut, Fit};
        for (angle, offset) in [
            (0.0, [0.0; 3]),
            (0.101_06, [88.9, -16.9, -1.67]),
            (0.7, [2911.0, -1873.0, 207.0]),
        ] {
            // A door from x 1.5 to 2.5, and the piece of a wall left of it.
            let door = blocks(
                [&[1.5, 2.5], &[-0.2, 0.2], &[0.0, 2.1]],
                |_| true,
                angle,
                offset,
            );
            let piece = |reach: f64| {
                blocks(
                    [&[0.0, 1.5 + reach], &[-0.1, 0.0], &[0.0, 3.0]],
                    |_| true,
                    angle,
                    offset,
                )
            };
            for within in [2e-9, 1.5e-7, 4e-6, 9e-6] {
                let fit = Fit::Within(within);
                for (reach, expected) in [
                    (-1e-6, Cut::Clear),
                    (0.0, Cut::Clear),
                    (5e-7, Cut::Clear),
                    (1e-3, Cut::Cuts),
                    (0.1, Cut::Cuts),
                ] {
                    assert_eq!(
                        decide(piece(reach), fit, &door),
                        expected,
                        "{within}, {reach}, turned {angle}"
                    );
                }
                // The piece with a fin 5 µm thick reaching 0.4 m into the
                // door, and with a needle of that thickness both ways.
                for high in [1.0, 5e-6] {
                    let fin = joined(
                        &piece(0.0),
                        &blocks(
                            [&[1.4, 1.9], &[-0.05, -0.049_995], &[1.0, 1.0 + high]],
                            |_| true,
                            angle,
                            offset,
                        ),
                    );
                    assert_eq!(decide(fin, fit, &door), Cut::Cuts, "{within}, {high}");
                }
                // An opening 5 µm thin through half the piece is not passed
                // over: what it removes reaches deep.
                let slit = blocks(
                    [&[0.5, 1.5], &[-0.2, 0.2], &[1.0, 1.000_005]],
                    |_| true,
                    angle,
                    offset,
                );
                let slitted = decide(piece(0.0), fit, &slit);
                assert_ne!(slitted, Cut::Clear, "{within}, turned {angle}");
            }
            // As loosely as the depth a touch may have, or more, clear is
            // never claimed.
            for within in [1e-5, 2.6e-5, 1e-3] {
                let touching = decide(piece(0.0), Fit::Within(within), &door);
                assert!(matches!(touching, Cut::Undecided(_)), "{touching:?}");
            }
        }
    }

    /// What the cells leave to the certified shared volume cuts only
    /// beyond their depth (#316): a shared volume beyond a layer 10 µm
    /// thick over the opening's faces where the two can meet cuts, one
    /// within the rounding of bodies that only touch is clear, and one
    /// between, a tessellated layer 5 µm into the jamb or flush with it
    /// within 1 mm, stays undecided, never cut.
    #[test]
    fn a_wholes_opening_cuts_by_volume_only_beyond_the_cut_tests_depth() {
        use super::{Cut, Fit};
        let door = cuboid([1.5, -0.2, 0.0], [2.5, 0.2, 2.1]);
        // The door's jamb, 0.1 m by 2.1 m, is all the layer can meet:
        // 10 µm over it is 2.1e-6 m³.
        let area = super::contact_area(&door, ([0.0, -0.1, 0.0], [1.5, 0.0, 3.0]));
        assert!((area - 0.21).abs() < 1e-9, "{area}");

        let source = axioval_ir::SourceId::new("ifc-step", "model.ifc").unwrap();
        let by_volume = |part: axiolid_mesh::TriMesh, fit| {
            let body = super::Body {
                mesh: part,
                fit,
                boundary: super::Boundary::None,
                height: None,
                applied: Vec::new(),
                taken: Vec::new(),
            };
            super::shared_volume_cut(
                &ObjectId::new(source.clone(), "#1").unwrap(),
                &body,
                &ObjectId::new(source.clone(), "#2").unwrap(),
                &door,
                Fit::Exact,
            )
        };
        let left = cuboid([0.0, -0.1, 0.0], [1.5, 0.0, 3.0]);
        assert_eq!(by_volume(left.clone(), Fit::Exact), Cut::Clear);
        let Cut::Undecided(why) = by_volume(left, Fit::Within(0.001)) else {
            panic!("a tessellated touch within 1 mm is undecided");
        };
        // Its box, grown by its deviation, reaches a little more.
        assert!(
            why.contains("nor beyond 2.144e-6 m³, a layer 10 µm thick over the 2.144e-1 m²"),
            "{why}"
        );
        // 5 µm into the jamb shares 1e-6 m³: no cut, and no touch either.
        let touching = cuboid([0.0, -0.1, 0.0], [1.500_005, 0.0, 3.0]);
        assert!(
            matches!(by_volume(touching, Fit::Within(1e-9)), Cut::Undecided(_)),
            "within the depth by volume is undecided"
        );
        // 1 mm into it shares 2.1e-4 m³.
        let into = cuboid([0.0, -0.1, 0.0], [1.501, 0.0, 3.0]);
        assert_eq!(by_volume(into, Fit::Within(1e-9)), Cut::Cuts);
    }
}
