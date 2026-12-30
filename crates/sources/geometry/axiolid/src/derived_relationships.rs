//! Relationships derived from geometry: element to space, opening to space,
//! space to group space, space to the levels it spans, between two bodies
//! sharing volume, and a wall or slab to the spaces beside its faces.
//!
//! ADR 0004: this module measures which spaces an object lies in, borders or
//! falls within; whether a count or a comparison over them passes is a
//! capability's decision. Which objects are spaces and which are openings is
//! semantic, so the host declares them as plain `ObjectId`s; this crate never
//! reads a source schema.
//!
//! Every derivation compares exact planar bodies. An opening's probes are
//! decided against tessellated ones too, within both deviations
//! (`derived_relationships/probe.rs`), and so are the points and footprints of
//! the rest (`derived_relationships/within.rs`): what the deviations leave
//! open refuses, naming both. So does an
//! unmeasured or bodiless space, since it could be the answer, and a point
//! lying on a space's boundary, where inside and outside are undecided.

mod kept;
mod probe;
mod within;

use axioval_ir::wording::Listed as _;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use axiolid_core::{Point2, Point3, Ray3, Tolerance, Vec2, Vec3};
use axiolid_measure::{WindingMesh, closest_point_on_triangle};
use axiolid_mesh::{TriMesh, TriangleMeshView, audit_mesh};
use axiolid_ray_mesh::intersect_triangle;
use axioval_engine::{
    Bounds3, CompleteRelationshipSelection, ContentDigest, Derivation, DerivationStore,
    DerivedEdge as Edge, DerivedEdges as Derived, DerivedRelationshipService, ProximityError,
    ProximityRequest, ProximityService, RelationshipQuery, RelationshipSelectionError,
    RelationshipSelectionRequest, TraversalDirection,
};
use axioval_ir::{Evidence, ObjectId};

use self::probe::{Passage, Probe};
use self::within::Near;
use crate::adjacent_across;
use crate::geometry::{AxiolidGeometry, Extent, Triangle, extent_gap, mesh_extent, triangles};
use crate::plan_area::{self, LOCAL_FROM};
use crate::proximity::AxiolidProximityService;
use crate::walking_surface::coordinate_rounding;

/// Distance below which a point is taken to lie on a surface, and the
/// tolerance handed to the kernel's predicates.
const ON_SURFACE: f64 = 1e-9;

/// How far past an opening's face each probe starts, so a face flush with a
/// space boundary does not start the probe on that boundary.
const PROBE_OFFSET: f64 = 1e-6;

/// A point is inside a closed body when its winding number reaches one half.
const INSIDE_WINDING: f64 = 0.5;

/// A shared volume no larger than this, in cubic metres, is the rounding of
/// two bodies that only touch.
const TOUCHING_VOLUME: f64 = 1e-12;

/// The largest faces of two bodies whose planes are tried as the one they
/// touch along.
const MOST_NORMALS: usize = 256;

type Cached = Result<Arc<Derived>, String>;

/// Whether two bodies share volume: the note citing how, `None` when they
/// do not, or why it is undecided.
type Pair = Result<Option<String>, String>;

/// A shape the host supplied for an opening that has no material body.
#[derive(Clone, Debug)]
enum Void {
    Mesh(TriMesh, Option<f64>),
    Unmeasured(String),
}

/// A subject's shape: its mesh and whether it is a tessellation.
struct Shape<'a> {
    mesh: &'a TriMesh,
    tessellated: bool,
    /// How far the true surface may lie from the mesh.
    deviation: f64,
}

/// A declared space ready to be probed, as the check's store keeps it
/// ([`kept::SpaceBodies`]).
pub(crate) struct KeptSpace {
    id: ObjectId,
    triangles: Vec<Triangle>,
    extent: Extent,
    tessellated: bool,
    /// How far its true surface may lie from its mesh.
    deviation: f64,
}

/// A declared space that cannot be probed (not a closed solid, no body, an
/// unmeasured one), kept with why and the extent it may occupy, so a read
/// that cannot meet it is still decided ([`unknown_meets`]).
pub(crate) struct UnknownSpace {
    id: ObjectId,
    reason: String,
    /// The mesh's extent widened by the chord deviation; `None` when the
    /// space has no usable mesh, so it may be anywhere.
    extent: Option<Extent>,
}

/// The declared spaces: those that can be probed and those that cannot.
#[derive(Default)]
pub(crate) struct KeptSpaces {
    usable: Vec<KeptSpace>,
    unknown: Vec<UnknownSpace>,
}

/// The space nearest to the reference point of `subject`, at `point_text`, of
/// those `near` it: the only one that may be the nearest, and surely near.
fn nearest_of(
    subject: &ObjectId,
    mut near: Vec<(Near, &ObjectId)>,
    point_text: &str,
) -> Result<Derived, String> {
    near.sort_by(|(a, one), (b, other)| {
        a.distance
            .total_cmp(&b.distance)
            .then_with(|| one.cmp(other))
    });
    // The nearest is no farther than any surely near one may be.
    let farthest = near
        .iter()
        .filter(|(space, _)| space.sure)
        .map(|(space, _)| space.distance + space.within)
        .fold(f64::INFINITY, f64::min);
    near.retain(|(space, _)| space.distance - space.within <= farthest + ON_SURFACE);
    if let Some((space, id)) = near.iter().find(|(space, _)| !space.sure) {
        return Err(message!(
            "whether space {id} lies within the tolerances of {subject} is undecided: its surface is {plan:.6} m off in plan and {rise:.6} m in height, known within {within:.6} m",
            id,
            subject,
            plan = space.plan,
            rise = space.rise,
            within = space.within
        ));
    }
    match near.as_slice() {
        [] => Ok(Derived {
            edges: Vec::new(),
            notes: vec![format!("{subject}:in-no-space{point_text}")],
        }),
        [(_, first), (_, second), ..] => Err(message!(
            "spaces {first} and {second} are equally near {subject}",
            first,
            second,
            subject
        )),
        [(found, space)] => Ok(Derived {
            edges: vec![Edge {
                target: (*space).clone(),
                note: format!(
                    "nearest{point_text}:distance={:.6}:horizontal={:.6}:vertical={:.6}",
                    found.distance, found.plan, found.rise
                ),
            }],
            notes: Vec::new(),
        }),
    }
}

/// How each of an opening's two probes passes every space it may meet.
fn passages<'s, 'b>(
    probe: &Probe,
    (spaces, unknown): (&'s [SpaceBody<'b>], &[UnknownSpace]),
    reach: f64,
) -> Result<Vec<(&'s SpaceBody<'b>, [Passage; 2])>, String> {
    let normal = Vec3::new(probe.normal.x, probe.normal.y, 0.0);
    let mut passages: Vec<(&SpaceBody<'_>, [Passage; 2])> = Vec::new();
    for (index, (sign, start)) in probe.starts.iter().enumerate() {
        let direction = normal * *sign;
        let end = *start + direction * reach;
        let segment: Extent = (start.min(end).to_array(), start.max(end).to_array());
        // A space that cannot be probed may begin on the probe.
        unknown_meets(unknown, |extent| {
            extent_gap(&segment, extent, false) <= probe.radius + ON_SURFACE
        })?;
        for space in spaces {
            let distance = probe.radius + space.deviation + ON_SURFACE;
            if extent_gap(&segment, &space.extent, false) > distance {
                continue;
            }
            let passed = probe::passage(
                (*start, direction, reach),
                space.mesh,
                space.triangles,
                distance,
            )?;
            if let Some((_, sides)) = passages.iter_mut().find(|(other, _)| other.id == space.id) {
                sides[index] = passed;
            } else {
                let mut sides = [Passage::Outside; 2];
                sides[index] = passed;
                passages.push((space, sides));
            }
        }
    }
    Ok(passages)
}

/// The spaces beside each face of an opening, its probes and the spaces
/// known within deviations: what [`probe`] shows whatever the true ones are.
fn adjacent_within(
    subject: &ObjectId,
    (probe, own): (&Probe, f64),
    (spaces, unknown): (&[SpaceBody<'_>], &[UnknownSpace]),
    reach: f64,
) -> Result<Derived, String> {
    let normal_text = format!("({:.6},{:.6})", probe.normal.x, probe.normal.y);
    let known = |space: &SpaceBody<'_>| {
        message!(
            "{space} is known within {deviation:.6} m and opening {subject} within {own:.6} m",
            space = space.id,
            deviation = space.deviation,
            subject,
            own
        )
    };
    let passages = passages(probe, (spaces, unknown), reach)?;
    // A space holding both faces encloses the opening; it is on no side.
    let mut beside = Vec::new();
    for (space, sides) in passages {
        if sides == [Passage::Sure(0.0, 0.0); 2] {
            continue;
        }
        if sides.iter().all(|side| side.earliest() == Some(0.0)) {
            return Err(message!(
                "whether space {space} encloses opening {subject} or lies on both its sides is undecided: {space_2}",
                space = space.id,
                subject,
                space_2 = known(space)
            ));
        }
        beside.push((space, sides));
    }
    let mut derived = Derived::default();
    for (index, (sign, _)) in probe.starts.iter().enumerate() {
        let side = if *sign > 0.0 { "+" } else { "-" };
        let latest = beside
            .iter()
            .filter_map(|(_, sides)| match sides[index] {
                Passage::Sure(_, latest) => Some(latest),
                _ => None,
            })
            .fold(f64::INFINITY, f64::min);
        // Whatever may be entered no later than the first surely is.
        let mut first: Vec<_> = beside
            .iter()
            .map(|(space, sides)| (*space, sides[index]))
            .filter(|(_, passed)| {
                passed
                    .earliest()
                    .is_some_and(|earliest| earliest <= latest + ON_SURFACE)
            })
            .collect();
        first.sort_by(|a, b| a.0.id.cmp(b.0.id));
        if let Some((space, _)) = first
            .iter()
            .find(|(_, passed)| matches!(passed, Passage::Possible(_)))
        {
            return Err(message!(
                "whether space {space} begins within {reach} m of the {side} face of opening {subject} is undecided: {space_2}, and the probe runs that near its surface",
                space = space.id,
                reach,
                side,
                subject,
                space_2 = known(space)
            ));
        }
        if let [(one, _), (other, _), ..] = first.as_slice()
            && first
                .iter()
                .any(|(_, passed)| *passed != Passage::Sure(0.0, 0.0))
        {
            return Err(message!(
                "which of spaces {one} and {other} begins first beyond the {side} face of opening {subject} is undecided: {one_2}, {other_2}",
                one = one.id,
                other = other.id,
                side,
                subject,
                one_2 = known(one),
                other_2 = known(other)
            ));
        }
        if first.is_empty() {
            derived.notes.push(format!(
                "{subject}:side={side}{normal_text}:outside:reach={reach}"
            ));
        }
        for (space, passed) in first {
            if let Passage::Sure(earliest, latest) = passed {
                derived.edges.push(Edge {
                    target: space.id.clone(),
                    note: format!("side={side}{normal_text}:entered={earliest:.6}..{latest:.6}"),
                });
            }
        }
    }
    Ok(derived)
}

/// Refuses a read that an unknown space may take part in: `near` says
/// whether a space's widened extent can meet what the read touches. Every
/// unknown space that may is named with its reason, in identity order.
fn unknown_meets(
    unknown: &[UnknownSpace],
    mut near: impl FnMut(&Extent) -> bool,
) -> Result<(), String> {
    let reasons: Vec<&str> = unknown
        .iter()
        .filter(|space| space.extent.as_ref().is_none_or(&mut near))
        .map(|space| space.reason.as_str())
        .collect();
    if reasons.is_empty() {
        Ok(())
    } else {
        Err(reasons.listed("; "))
    }
}

/// A declared space ready to be probed, read from what the store keeps.
struct SpaceBody<'a> {
    id: &'a ObjectId,
    mesh: &'a TriMesh,
    triangles: &'a [Triangle],
    extent: Extent,
    tessellated: bool,
    deviation: f64,
}

/// Derives space relationships from supplied geometry and declarations.
///
/// The host declares which objects are spaces ([`Self::with_space`]) and
/// which are doors, windows or openings ([`Self::with_opening`]). An opening
/// is probed through its own mesh; one the host declares bodiless, such as a
/// void cut into a wall, is probed through the shape given with
/// [`Self::with_opening_void`].
pub struct AxiolidDerivedRelationshipService {
    declared: Arc<Declared>,
}

/// A declared level's height band, bottom and top (open above for the
/// highest).
#[derive(Clone, Debug)]
enum Level {
    /// A band no other level shares.
    Measured(f64, Option<f64>),
    /// The band a level shares with another at the same elevation, which
    /// of them a space belongs to being unstated: a space whose extent
    /// cannot reach the band is decided, one that may reach it refuses.
    Shared(f64, Option<f64>, String),
    /// A level with no band at all, or an invalid one: it could be the
    /// answer for any space.
    Unmeasured(String),
}

/// Whether `bottom` and `top` bound a band: finite, `top` above `bottom`.
fn valid_band(bottom: f64, top: Option<f64>) -> bool {
    bottom.is_finite() && top.is_none_or(|top| top.is_finite() && top > bottom)
}

/// What a derived-relationship service derives over: the geometry and the
/// host's declarations. What it derives of them (each subject's edges, the
/// declared spaces' bodies, each pair's intersection) is the check's
/// derivation store's, keyed over this state ([`kept`], #443): it keeps
/// nothing of its own.
#[derive(Clone)]
pub(crate) struct Declared {
    /// Shared with the proximity measurements `intersects` reads, whose
    /// bodies the store indexes over it.
    geometry: AxiolidGeometry,
    spaces: BTreeSet<ObjectId>,
    /// Each declared level's height band, bottom and top (open above for
    /// the highest), or why it has none.
    levels: BTreeMap<ObjectId, Level>,
    openings: BTreeSet<ObjectId>,
    /// Walls and slabs, the subjects of `adjacent-across`.
    separators: BTreeSet<ObjectId>,
    voids: BTreeMap<ObjectId, Void>,
    /// The digest of all but the geometry, taken once.
    digest: OnceLock<ContentDigest>,
}

crate::content::measured_content!(
    Declared,
    |service| service.geometry,
    service.geometry.state(
        "derived-relationships",
        None,
        Some(*service.digest.get_or_init(|| ContentDigest::of(&(
            &service.spaces,
            &service.levels,
            &service.openings,
            &service.separators,
            &service.voids,
        ))))
    )
);

impl AxiolidDerivedRelationshipService {
    /// Creates a service over the supplied geometry.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry) -> Self {
        Self {
            declared: Arc::new(Declared {
                geometry,
                spaces: BTreeSet::new(),
                levels: BTreeMap::new(),
                openings: BTreeSet::new(),
                separators: BTreeSet::new(),
                voids: BTreeMap::new(),
                digest: OnceLock::new(),
            }),
        }
    }

    /// The declarations, changed by `declare`: unshared while the host
    /// declares, so changed in place.
    fn declare(self, declare: impl FnOnce(&mut Declared)) -> Self {
        let mut declared =
            Arc::try_unwrap(self.declared).unwrap_or_else(|shared| (*shared).clone());
        declare(&mut declared);
        declared.digest = OnceLock::new();
        Self {
            declared: Arc::new(declared),
        }
    }

    /// Declares a space: a target of every derivation and a subject of the
    /// group-space derivation.
    #[must_use]
    pub fn with_space(self, space: ObjectId) -> Self {
        self.declare(|declared| {
            declared.spaces.insert(space);
        })
    }

    /// Declares a level (a storey) and its height band, the target of
    /// `spans-level`: from `bottom` up to `top`, the next level's elevation,
    /// or open above for the highest level. Which objects are levels and
    /// which level comes next is semantic, so the host states both.
    #[must_use]
    pub fn with_level(self, level: ObjectId, bottom: f64, top: Option<f64>) -> Self {
        let band = if valid_band(bottom, top) {
            Level::Measured(bottom, top)
        } else {
            Level::Unmeasured(message!(
                "level {level} has no height band from {bottom} to {top}",
                level,
                bottom,
                top = format!("{:?}", top)
            ))
        };
        self.declare(|declared| {
            declared.levels.insert(level, band);
        })
    }

    /// Declares a level whose band, from `bottom` up to `top` (the next
    /// elevation above, open for the highest), another level shares, so
    /// which of them a space belongs to is not stated. A `spans-level`
    /// request decides a space whose extent cannot reach the band and
    /// refuses one that may, naming `reason`.
    #[must_use]
    pub fn with_shared_level(
        self,
        level: ObjectId,
        bottom: f64,
        top: Option<f64>,
        reason: impl Into<String>,
    ) -> Self {
        let band = if valid_band(bottom, top) {
            Level::Shared(bottom, top, reason.into())
        } else {
            Level::Unmeasured(message!(
                "level {level} has no height band from {bottom} to {top}",
                level,
                bottom,
                top = format!("{:?}", top)
            ))
        };
        self.declare(|declared| {
            declared.levels.insert(level, band);
        })
    }

    /// Declares a level whose band the host could not state, such as one
    /// sharing its elevation with another level. A `spans-level` request
    /// refuses while it could be the answer.
    #[must_use]
    pub fn with_unmeasured_level(self, level: ObjectId, reason: impl Into<String>) -> Self {
        self.declare(|declared| {
            declared
                .levels
                .insert(level, Level::Unmeasured(reason.into()));
        })
    }

    /// Declares a door, window or opening, the subjects of `adjacent-space`.
    #[must_use]
    pub fn with_opening(self, opening: ObjectId) -> Self {
        self.declare(|declared| {
            declared.openings.insert(opening);
        })
    }

    /// Declares a separating element, a wall or a slab, the subject of
    /// `adjacent-across`. Which objects separate spaces is semantic, so the
    /// host declares them; the derivation refuses one whose body is neither
    /// a straight wall nor a flat slab.
    #[must_use]
    pub fn with_separating_element(self, element: ObjectId) -> Self {
        self.declare(|declared| {
            declared.separators.insert(element);
        })
    }

    /// Declares an opening and the exact planar shape of its void, for an
    /// opening the geometry declares bodiless.
    #[must_use]
    pub fn with_opening_void(self, opening: ObjectId, mesh: TriMesh) -> Self {
        self.declare(|declared| {
            declared.openings.insert(opening.clone());
            declared.voids.insert(opening, Void::Mesh(mesh, None));
        })
    }

    /// Declares an opening whose void is a tessellation of curved faces. It
    /// is never probed: its faces are approximate.
    #[must_use]
    pub fn with_tessellated_opening_void(
        self,
        opening: ObjectId,
        mesh: TriMesh,
        chord_deviation_metres: f64,
    ) -> Self {
        self.declare(|declared| {
            declared.openings.insert(opening.clone());
            declared
                .voids
                .insert(opening, Void::Mesh(mesh, Some(chord_deviation_metres)));
        })
    }

    /// Declares an opening whose void the host could not mesh.
    #[must_use]
    pub fn with_unmeasured_opening_void(
        self,
        opening: ObjectId,
        reason: impl Into<String>,
    ) -> Self {
        self.declare(|declared| {
            declared.openings.insert(opening.clone());
            declared
                .voids
                .insert(opening, Void::Unmeasured(reason.into()));
        })
    }
}

impl Declared {
    /// Whether `object` can have edges under `derivation`.
    fn is_subject(&self, derivation: &Derivation, object: &ObjectId) -> bool {
        match derivation {
            Derivation::ContainedInSpace { .. } => !self.spaces.contains(object),
            Derivation::AdjacentSpace { .. } => self.openings.contains(object),
            Derivation::AdjacentAcross { .. } => self.separators.contains(object),
            Derivation::OverlappingGroupSpace { .. } | Derivation::SpansLevel { .. } => {
                self.spaces.contains(object)
            }
            // Answered pair by pair in `Walk::step`, never from edge lists.
            Derivation::Intersects => false,
        }
    }

    /// Whether `object` can be the end of an edge under `derivation`.
    fn is_target(&self, derivation: &Derivation, object: &ObjectId) -> bool {
        match derivation {
            Derivation::SpansLevel { .. } => self.levels.contains_key(object),
            _ => self.spaces.contains(object),
        }
    }

    /// Why `derivation` says nothing of `object`, asked in `direction`;
    /// `None` where it does, if only that nothing is related.
    fn undefined(
        &self,
        derivation: &Derivation,
        object: &ObjectId,
        direction: TraversalDirection,
    ) -> Option<String> {
        if matches!(derivation, Derivation::Intersects) {
            return None;
        }
        let from = self.is_subject(derivation, object);
        let to = self.is_target(derivation, object);
        let defined = match direction {
            TraversalDirection::Forward => from,
            TraversalDirection::Backward => to,
            TraversalDirection::Either => from || to,
        };
        if defined {
            return None;
        }
        Some(match (direction, derivation) {
            (TraversalDirection::Backward, Derivation::SpansLevel { .. }) => message!(
                "it leads to storeys of known elevation, and {object} is not known as one",
                object
            ),
            (TraversalDirection::Backward, _) => {
                message!(
                    "it leads to spaces, and {object} is not known as one",
                    object
                )
            }
            (_, Derivation::ContainedInSpace { .. }) => {
                message!(
                    "it leads from what lies in spaces, and {object} is a space itself",
                    object
                )
            }
            (_, Derivation::AdjacentSpace { .. }) => message!(
                "it leads from doors, windows and openings, and {object} is not known as one",
                object
            ),
            (_, Derivation::AdjacentAcross { .. }) => message!(
                "it leads from walls and slabs that separate spaces, and {object} is not known as one",
                object
            ),
            (_, _) => message!(
                "it leads from spaces, and {object} is not known as one",
                object
            ),
        })
    }

    /// How far `object`'s true surface may lie from its mesh.
    fn deviation(&self, object: &ObjectId) -> Result<f64, String> {
        self.geometry
            .fidelity(object)
            .map(|fidelity| fidelity.deviation_metres())
            .map_err(|error| {
                message!(
                    "the fidelity of {object} is unknown: {error}",
                    object,
                    error = axioval_ir::wording::debugged(&error)
                )
            })
    }

    /// A subject's shape: `None` when the host declared it bodiless and gave
    /// no void, so it occupies no place.
    fn shape(&self, object: &ObjectId) -> Result<Option<Shape<'_>>, String> {
        match self.voids.get(object) {
            Some(Void::Mesh(mesh, deviation)) => {
                return Ok(Some(Shape {
                    mesh,
                    tessellated: deviation.is_some(),
                    deviation: deviation.unwrap_or(0.0),
                }));
            }
            Some(Void::Unmeasured(reason)) => {
                return Err(message!(
                    "the void of {object} was not measured: {reason}",
                    object,
                    reason
                ));
            }
            None => {}
        }
        if let Some(mesh) = self.geometry.mesh(object) {
            return Ok(Some(Shape {
                mesh,
                tessellated: self.geometry.is_tessellated(object),
                deviation: self.deviation(object)?,
            }));
        }
        if let Some((_, reason)) = self.geometry.unmeasured_of(object) {
            return Err(message!(
                "{object} has a body that was not measured: {reason}",
                object,
                reason
            ));
        }
        if self.geometry.has_no_body(object) {
            return Ok(None);
        }
        Err(message!("{object} has no described geometry", object))
    }

    /// Every declared space: each with a closed body ready to probe, and
    /// each other kept unknown with its reason and the extent it may occupy.
    fn space_bodies(&self) -> KeptSpaces {
        let mut kept = KeptSpaces::default();
        for space in &self.spaces {
            match self.usable_space(space) {
                Ok(usable) => kept.usable.push(usable),
                Err(reason) => kept.unknown.push(UnknownSpace {
                    id: space.clone(),
                    reason,
                    extent: self.possible_extent(space),
                }),
            }
        }
        kept
    }

    /// The extent a space without a usable body may occupy: its mesh's,
    /// widened by its chord deviation. `None` without a finite mesh.
    fn possible_extent(&self, space: &ObjectId) -> Option<Extent> {
        let (min, max) = mesh_extent(self.geometry.mesh(space)?)?;
        let deviation = self.geometry.fidelity(space).ok()?.deviation_metres();
        let bounds = [min, max, [deviation; 3]];
        if !bounds.iter().flatten().all(|value| value.is_finite()) || deviation < 0.0 {
            return None;
        }
        Some((min.map(|v| v - deviation), max.map(|v| v + deviation)))
    }

    /// A declared space with a closed exact-or-tessellated body, or why it
    /// has none.
    fn usable_space(&self, space: &ObjectId) -> Result<KeptSpace, String> {
        let Some(mesh) = self.geometry.mesh(space) else {
            return Err(if self.geometry.is_unmeasured(space) {
                message!("space {space} has a body that was not measured", space)
            } else {
                message!(
                    "space {space} has no body, so what lies in it is undecided",
                    space
                )
            });
        };
        let health = audit_mesh(mesh, tolerance()?);
        if !health.is_surface_usable()
            || health.degenerate_triangles != 0
            || !health.is_closed_two_manifold()
        {
            return Err(message!(
                "space {space} is not a closed solid, so it has no inside",
                space
            ));
        }
        let extent =
            mesh_extent(mesh).ok_or_else(|| message!("space {space} has an empty mesh", space))?;
        Ok(KeptSpace {
            id: space.clone(),
            triangles: triangles(mesh),
            extent,
            tessellated: self.geometry.is_tessellated(space),
            deviation: self.deviation(space)?,
        })
    }

    /// The kept spaces as bodies to probe, each with its mesh.
    fn bodies<'a>(&'a self, kept: &'a [KeptSpace]) -> Result<Vec<SpaceBody<'a>>, String> {
        kept.iter()
            .map(|space| {
                let mesh = self
                    .geometry
                    .mesh(&space.id)
                    .ok_or_else(|| message!("space {space} has no body", space = space.id))?;
                Ok(SpaceBody {
                    id: &space.id,
                    mesh,
                    triangles: &space.triangles,
                    extent: space.extent,
                    tessellated: space.tessellated,
                    deviation: space.deviation,
                })
            })
            .collect()
    }

    /// The edges of one subject under `derivation`: the check's, derived
    /// once for every request, rule and thread asking ([`kept::DerivedEdges`]).
    fn derived(self: &Arc<Self>, derivation: &Derivation, subject: &ObjectId) -> Cached {
        let key = kept::EdgesKey::new(self, derivation, subject);
        DerivationStore::derive_current::<kept::DerivedEdges>(&key)
            .map_err(|error| error.to_string())?
            .as_ref()
            .clone()
    }

    /// The edges of one subject under `derivation`, the declared spaces'
    /// bodies read from `spaces` where the derivation probes them.
    fn derive_edges(
        &self,
        derivation: &Derivation,
        subject: &ObjectId,
        spaces: impl FnOnce() -> Result<Arc<KeptSpaces>, String>,
    ) -> Result<Derived, String> {
        if let (true, Derivation::SpansLevel { overlap_metres }) =
            (self.is_subject(derivation, subject), derivation)
        {
            self.spans(subject, *overlap_metres)
        } else if self.is_subject(derivation, subject) {
            let kept = spaces()?;
            let unknown = kept.unknown.as_slice();
            let spaces = self.bodies(&kept.usable)?;
            let spaces = spaces.as_slice();
            match derivation {
                Derivation::ContainedInSpace {
                    horizontal_metres,
                    vertical_metres,
                } => self.contained(
                    subject,
                    (spaces, unknown),
                    *horizontal_metres,
                    *vertical_metres,
                ),
                Derivation::AdjacentSpace { reach_metres } => {
                    self.adjacent(subject, (spaces, unknown), *reach_metres)
                }
                Derivation::OverlappingGroupSpace {
                    minimum_ratio,
                    vertical_metres,
                } => Self::group(subject, (spaces, unknown), *minimum_ratio, *vertical_metres),
                Derivation::AdjacentAcross {
                    tolerance_metres,
                    overlap_metres,
                } => self.across(
                    subject,
                    (spaces, unknown),
                    *tolerance_metres,
                    *overlap_metres,
                ),
                Derivation::SpansLevel { .. } | Derivation::Intersects => {
                    unreachable!("levels are derived above, intersections pair by pair")
                }
            }
        } else {
            Ok(Derived::default())
        }
    }

    /// The spaces containing a subject's reference point, the centre of its
    /// extent, or else the nearest one within the tolerances.
    fn contained(
        &self,
        subject: &ObjectId,
        (spaces, unknown): (&[SpaceBody<'_>], &[UnknownSpace]),
        horizontal: f64,
        vertical: f64,
    ) -> Result<Derived, String> {
        let Some(shape) = self.shape(subject)? else {
            // Declared bodiless: it occupies no place, so it is in no space.
            return Ok(Derived::default());
        };
        // How far the true reference point may lie from the measured one.
        let off = 3.0_f64.sqrt() * shape.deviation;
        let (min, max) = mesh_extent(shape.mesh)
            .ok_or_else(|| message!("{subject} has an empty mesh", subject))?;
        let point = (Point3::from_array(min) + Point3::from_array(max)) * 0.5;
        let reach = horizontal.hypot(vertical);
        let probe: Extent = (point.to_array(), point.to_array());
        // A space that cannot be probed may hold the point or lie within
        // the tolerances of it.
        unknown_meets(unknown, |extent| {
            extent_gap(&probe, extent, false) <= reach + off + ON_SURFACE
        })?;
        let mut containing = Vec::new();
        let mut near = Vec::new();
        for space in spaces {
            let within = off + space.deviation;
            if extent_gap(&probe, &space.extent, false) > reach + within {
                continue;
            }
            let nearest = nearest_point(point, space.triangles)?;
            let distance = (nearest - point).length();
            if distance <= within + ON_SURFACE {
                return Err(if within > 0.0 {
                    message!(
                        "whether space {id} holds the reference point of {subject} is undecided: it lies {distance:.6} m from the space's surface, known within {within:.6} m",
                        id = space.id,
                        subject,
                        distance,
                        within
                    )
                } else {
                    message!(
                        "the reference point of {subject} lies on the boundary of space {id}",
                        subject,
                        id = space.id
                    )
                });
            }
            if inside(space.mesh, point)? {
                containing.push(space.id);
            } else if let Some(found) = within::near(
                point,
                space.triangles,
                nearest,
                within,
                (horizontal, vertical),
            )? {
                near.push((found, space.id));
            }
        }
        // Reported in model coordinates (#372).
        let [x, y, z] = self
            .geometry
            .local_origin(&subject.source)
            .point_to_model([point.x, point.y, point.z]);
        let point_text = format!("({x:.6},{y:.6},{z:.6})");
        if !containing.is_empty() {
            return Ok(Derived {
                edges: containing
                    .into_iter()
                    .map(|space| Edge {
                        target: space.clone(),
                        note: format!("contains-point{point_text}"),
                    })
                    .collect(),
                notes: Vec::new(),
            });
        }
        nearest_of(subject, near, &point_text)
    }

    /// The spaces a probe first enters on each side of an opening.
    #[allow(clippy::too_many_lines)]
    fn adjacent(
        &self,
        subject: &ObjectId,
        (spaces, unknown): (&[SpaceBody<'_>], &[UnknownSpace]),
        reach: f64,
    ) -> Result<Derived, String> {
        let shape = self
            .shape(subject)?
            .ok_or_else(|| message!("opening {subject} has no shape to probe from", subject))?;
        let (min, max) = mesh_extent(shape.mesh)
            .ok_or_else(|| message!("{subject} has an empty mesh", subject))?;
        let plan: Vec<Point2> = (0..shape.mesh.position_count())
            .map(|index| {
                let position = shape.mesh.position(index);
                Point2::new(position.x, position.y)
            })
            .collect();
        let within = |deviation: f64| {
            let probe = Probe::of(&plan, (min[2], max[2]), deviation, reach).ok_or_else(|| {
                message!(
                    "opening {subject} has no single direction through its thickness",
                    subject
                )
            })?;
            adjacent_within(subject, (&probe, deviation), (spaces, unknown), reach)
        };
        if shape.tessellated {
            return within(shape.deviation);
        }
        // Corners rounded apart leave directions as narrow as one another a
        // little apart: no single one as written, but one within that.
        let Some(axis) = thin_axis(&plan) else {
            return within(coordinate_rounding(shape.mesh.positions.iter()));
        };
        let elevation = f64::midpoint(min[2], max[2]);
        let normal = Vec3::new(axis.normal.x, axis.normal.y, 0.0);
        let centre = Point3::new(axis.centre.x, axis.centre.y, elevation);
        let starts = [1.0, -1.0].map(|sign| {
            (
                sign,
                centre + normal * (sign * (axis.thickness * 0.5 + PROBE_OFFSET)),
            )
        });
        let normal_text = format!("({:.6},{:.6})", axis.normal.x, axis.normal.y);

        // Which spaces could each probe reach at all.
        let mut sides: Vec<(f64, Vec<(f64, &ObjectId)>)> = Vec::new();
        let mut inside_at: BTreeMap<&ObjectId, [bool; 2]> = BTreeMap::new();
        let mut entries: Vec<Vec<(f64, &ObjectId)>> = vec![Vec::new(), Vec::new()];
        for (index, (sign, start)) in starts.iter().enumerate() {
            let direction = normal * *sign;
            let end = *start + direction * reach;
            let segment: Extent = (start.min(end).to_array(), start.max(end).to_array());
            // A space that cannot be probed may begin on the probe.
            unknown_meets(unknown, |extent| {
                extent_gap(&segment, extent, false) <= ON_SURFACE
            })?;
            for space in spaces {
                let gap = extent_gap(&segment, &space.extent, false);
                if space.tessellated && gap <= space.deviation + ON_SURFACE {
                    return within(0.0);
                }
                if gap > 0.0 {
                    continue;
                }
                let nearest = nearest_point(*start, space.triangles)?;
                if (nearest - *start).length() <= ON_SURFACE {
                    return Err(message!(
                        "a probe from opening {subject} starts on the boundary of space {space}",
                        subject,
                        space = space.id
                    ));
                }
                if inside(space.mesh, *start)? {
                    inside_at.entry(space.id).or_default()[index] = true;
                    entries[index].push((0.0, space.id));
                } else if let Some(t) = first_hit(*start, direction, reach, space.triangles)? {
                    entries[index].push((t, space.id));
                }
            }
        }
        // A space holding both faces encloses the opening; it is on no side.
        let enclosing: BTreeSet<&ObjectId> = inside_at
            .into_iter()
            .filter(|(_, at)| at[0] && at[1])
            .map(|(space, _)| space)
            .collect();
        for (index, (sign, _)) in starts.iter().enumerate() {
            let mut found: Vec<(f64, &ObjectId)> = entries[index]
                .iter()
                .filter(|(_, space)| !enclosing.contains(space))
                .copied()
                .collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
            let first = found.first().map(|(t, _)| *t);
            found.retain(|(t, _)| first.is_some_and(|first| *t - first <= ON_SURFACE));
            sides.push((*sign, found));
        }
        let mut derived = Derived::default();
        for (sign, found) in sides {
            let side = if sign > 0.0 { "+" } else { "-" };
            if found.is_empty() {
                derived.notes.push(format!(
                    "{subject}:side={side}{normal_text}:outside:reach={reach}"
                ));
            }
            for (t, space) in found {
                derived.edges.push(Edge {
                    target: space.clone(),
                    note: format!("side={side}{normal_text}:entered={t:.6}"),
                });
            }
        }
        Ok(derived)
    }

    /// The spaces beside each face of a wall or slab (see
    /// [`crate::adjacent_across`]): every space surely within `tolerance`
    /// of a face along `overlap`, each face beside none noted. A space that
    /// may or may not be beside a face refuses the answer.
    fn across(
        &self,
        subject: &ObjectId,
        (spaces, unknown): (&[SpaceBody<'_>], &[UnknownSpace]),
        tolerance: f64,
        overlap: f64,
    ) -> Result<Derived, String> {
        let Some(shape) = self.shape(subject)? else {
            // Declared bodiless: it has no faces, so no space is beside it.
            return Ok(Derived {
                edges: Vec::new(),
                notes: vec![format!("{subject}:no-body")],
            });
        };
        let own = shape.deviation;
        let separator = adjacent_across::separator(subject, shape.mesh)?;
        let normal = separator.normal_text();
        let extent = mesh_extent(shape.mesh)
            .ok_or_else(|| message!("{subject} has an empty mesh", subject))?;
        // A space that cannot be probed may be beside a face.
        unknown_meets(unknown, |space| {
            extent_gap(&extent, space, false) <= tolerance + own + ON_SURFACE
        })?;
        let mut derived = Derived::default();
        let mut sides = [false, false];
        for space in spaces.iter().filter(|space| space.id != subject) {
            let theirs = space.deviation;
            if extent_gap(&extent, &space.extent, false) > tolerance + own + theirs + ON_SURFACE {
                continue;
            }
            for beside in adjacent_across::beside(
                subject,
                &separator,
                own,
                space.id,
                space.mesh,
                theirs,
                (tolerance, overlap),
            )? {
                let side = if beside.sign > 0.0 { '+' } else { '-' };
                sides[usize::from(beside.sign < 0.0)] = true;
                derived.edges.push(Edge {
                    target: space.id.clone(),
                    note: format!("side={side}{normal}:overlap={:.6}", beside.overlap),
                });
            }
        }
        for (index, side) in ['+', '-'].into_iter().enumerate() {
            if !sides[index] {
                derived.notes.push(format!(
                    "{subject}:side={side}{normal}:none:tolerance={tolerance}"
                ));
            }
        }
        Ok(derived)
    }

    /// The levels a space spans: every level whose band its vertical
    /// extent reaches at least `overlap` metres into, or at least half its
    /// own height, so a space lying within one level always spans it. A
    /// tessellated extent is widened by its chord deviation, and a level it
    /// may or may not span refuses the answer.
    fn spans(&self, subject: &ObjectId, overlap: f64) -> Result<Derived, String> {
        let Some(shape) = self.shape(subject)? else {
            return Err(message!(
                "space {subject} has no body, so the levels it spans are undecided",
                subject
            ));
        };
        let (low, high) = mesh_extent(shape.mesh)
            .ok_or_else(|| message!("space {subject} has an empty mesh", subject))?;
        let deviation = if shape.tessellated {
            self.geometry
                .fidelity(subject)
                .map_err(|error| {
                    message!(
                        "the fidelity of {subject} is unknown: {error}",
                        subject,
                        error
                    )
                })?
                .deviation_metres()
        } else {
            0.0
        };
        let (bottom, top) = (low[2], high[2]);
        let height = top - bottom;
        // The reach a level needs, at the most and least the height may be.
        let (sure_need, possible_need) = (
            overlap.min(height / 2.0 + deviation),
            overlap.min((height - 2.0 * deviation).max(0.0) / 2.0),
        );
        let mut derived = Derived::default();
        for (level, band) in &self.levels {
            let (floor, ceiling, shared) = match band {
                Level::Measured(floor, ceiling) => (*floor, *ceiling, None),
                Level::Shared(floor, ceiling, reason) => (*floor, *ceiling, Some(reason)),
                Level::Unmeasured(reason) => return Err(reason.clone()),
            };
            let ceiling = ceiling.unwrap_or(f64::INFINITY);
            // The least and most the extent can reach into the band.
            let least = (top - deviation).min(ceiling) - (bottom + deviation).max(floor);
            let most = (top + deviation).min(ceiling) - (bottom - deviation).max(floor);
            if let Some(reason) = shared {
                if most > 0.0 && most >= possible_need {
                    return Err(message!(
                        "whether space {subject} spans level {level} is undecided: {reason}, and its extent {bottom}..{top} ± {deviation} may reach into the band from {floor}",
                        subject,
                        level,
                        reason,
                        bottom,
                        top,
                        deviation,
                        floor
                    ));
                }
            } else if least > 0.0 && least >= sure_need {
                derived.edges.push(Edge {
                    target: level.clone(),
                    note: format!(
                        "bottom={bottom}:top={top}:deviation={deviation}:band={floor}..{}:reach={least}",
                        if ceiling.is_finite() {
                            ceiling.to_string()
                        } else {
                            "open".into()
                        }
                    ),
                });
            } else if most > 0.0 && most >= possible_need {
                return Err(message!(
                    "whether space {subject} spans level {level} is undecided: its extent {bottom}..{top} ± {deviation} reaches between {least} and {most} into the band from {floor}",
                    subject,
                    level,
                    bottom,
                    top,
                    deviation,
                    least,
                    most,
                    floor
                ));
            }
        }
        Ok(derived)
    }

    /// Whether the bodies of `a` and `b` share volume, decided once per
    /// pair from the proximity measurement: one inside the other, a witness
    /// point deeper inside than the chord deviations allow, or a certified
    /// shared volume above rounding. Bodies apart at the surface, or sharing
    /// no more than rounding, only touch; products measured through their
    /// parts are decided part by part. A bodiless object shares nothing;
    /// an unmeasured one whose certified bound may reach the other, two open
    /// surfaces, or a volume that may be either is undecided.
    fn intersects(self: &Arc<Self>, a: &ObjectId, b: &ObjectId) -> Pair {
        if a == b {
            return Ok(None);
        }
        let key = kept::PairKey::new(self, a, b);
        DerivationStore::derive_current::<kept::IntersectingPairs>(&key)
            .map_err(|error| error.to_string())?
            .as_ref()
            .clone()
    }

    /// [`Self::intersects`], measured: the pair as its coordinates are
    /// ([`Self::pair_as_written`]), then as they may have rounded.
    ///
    /// Products measured through their parts (#211) meet where their parts
    /// do: the union of the one's parts shares volume with that of the
    /// other's exactly where some part of the one does with some part of the
    /// other. So unless the whole pair shares nothing, every pair of parts
    /// decides on its own as two single products would (#518): one sharing
    /// volume decides for the products, and they are undecided only where a
    /// pair of parts is and none shares any.
    ///
    /// Two single bodies that share volume, or may, only touch where they
    /// lie on two sides of a plane but for the rounding of their coordinates
    /// ([`Self::parted_within_rounding`]).
    fn measure_intersection(&self, a: &ObjectId, b: &ObjectId) -> Pair {
        let whole = self.pair_as_written(a, b);
        if matches!(whole, Ok(None)) || self.geometry.shares_body(a, b) {
            return whole;
        }
        let (ones, others) = (self.geometry.pieces(a), self.geometry.pieces(b));
        if ones.len() * others.len() == 1 {
            return match whole {
                Ok(Some(_)) | Err(_) if self.parted_within_rounding(a, b) => Ok(None),
                whole => whole,
            };
        }
        let mut undecided = None;
        for one in &ones {
            for other in &others {
                match self.measure_intersection(one, other) {
                    Ok(None) => {}
                    // The whole pair's own measurement is the one to cite.
                    Ok(Some(note)) => {
                        return match whole {
                            Ok(Some(whole)) => Ok(Some(whole)),
                            _ => Ok(Some(format!("parts={one}|{other}:{note}"))),
                        };
                    }
                    Err(reason) => {
                        undecided.get_or_insert(reason);
                    }
                }
            }
        }
        match (undecided, whole) {
            (None, _) => Ok(None),
            (Some(_), Ok(Some(whole))) => Ok(Some(whole)),
            (Some(reason), _) => Err(reason),
        }
    }

    /// Whether `a` and `b` only touch, for all their coordinates tell: some
    /// direction has all of `a` before all of `b`, but for a slab no thicker
    /// than their coordinates may have rounded.
    ///
    /// Let every corner lie within `r_a` and `r_b` (`coordinate_rounding`
    /// and the declared deviation) of where it was meant. Bodies meant to
    /// touch along a plane then reach past it by at most those, so into one
    /// another by `r_a + r_b` along its normal. Conversely, whatever two
    /// bodies share lies in both their ranges along any direction, so where
    /// those overlap by no more than `r_a + r_b`, the volume shared is a
    /// slab that thin, which the rounding alone may have made; an overlap
    /// any deeper everywhere is never taken for one. A direction is tried
    /// for each of the [`MOST_NORMALS`] largest faces, the plane two bodies
    /// touch along being a face of one; bodies touching otherwise (a step in
    /// a step) stay as written. The slab must be thin beside both bodies:
    /// one thinner than four times it is no wall whose side it could be. A
    /// chord approximation is no rounded body and stays as measured.
    fn parted_within_rounding(&self, a: &ObjectId, b: &ObjectId) -> bool {
        if !self.geometry.is_rounded(a) || !self.geometry.is_rounded(b) {
            return false;
        }
        let (Some(first), Some(second)) = (self.geometry.mesh(a), self.geometry.mesh(b)) else {
            return false;
        };
        let rounding = |object: &ObjectId, mesh: &TriMesh| {
            coordinate_rounding(mesh.positions.iter())
                + self
                    .geometry
                    .fidelity(object)
                    .map_or(0.0, |fidelity| fidelity.deviation_metres())
        };
        let within = rounding(a, first) + rounding(b, second);
        let mut normals: Vec<(f64, Vec3)> = triangles(first)
            .into_iter()
            .chain(triangles(second))
            .filter_map(|[a, b, c]| {
                let normal = (b - a).cross(c - a);
                let length = normal.length();
                (length > 0.0 && length.is_finite()).then(|| (length, normal / length))
            })
            .collect();
        normals.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Measured about a corner of the first, so that a projection rounds
        // with the bodies' size and not with where they lie.
        let Some(origin) = first.positions.first().copied() else {
            return false;
        };
        let range = |mesh: &TriMesh, normal: Vec3| {
            mesh.positions
                .iter()
                .map(|point| (*point - origin).dot(normal))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                    (low.min(at), high.max(at))
                })
        };
        normals.into_iter().take(MOST_NORMALS).any(|(_, normal)| {
            let (one, other) = (range(first, normal), range(second, normal));
            let shared = (one.1 - other.0).min(other.1 - one.0);
            let thinnest = (one.1 - one.0).min(other.1 - other.0);
            shared <= within && thinnest > 4.0 * within
        })
    }

    /// Whether `a` and `b` share volume with their coordinates as written.
    fn pair_as_written(&self, a: &ObjectId, b: &ObjectId) -> Pair {
        if let Some(apart) = self.bounded_apart(a, b) {
            return apart;
        }
        let (Some(first), Some(second)) = (self.body_extent(a)?, self.body_extent(b)?) else {
            // Declared bodiless: it occupies no place.
            return Ok(None);
        };
        let slack = self.deviation(a)? + self.deviation(b)?;
        if extent_gap(&first, &second, false) > slack + ON_SURFACE {
            return Ok(None);
        }
        // A view of the same geometry: its bodies are indexed once per
        // check, keyed over it.
        let proximity = AxiolidProximityService::over(self.geometry.clone());
        let request = ProximityRequest::try_new(a.clone(), b.clone()).map_err(|error| {
            message!(
                "{a} and {b} cannot be measured: {error}",
                a,
                b,
                error = axioval_ir::wording::debugged(&error)
            )
        })?;
        let measured = match proximity.measure_proximity(&request) {
            Ok(measured) => measured,
            Err(ProximityError::NoBody) => return Ok(None),
            Err(error) => {
                return Err(message!(
                    "whether {a} and {b} share volume is undecided: {error}",
                    a,
                    b,
                    error
                ));
            }
        };
        let separation = measured.separation_metres();
        if let Some(containment) = measured.containment() {
            return Ok(Some(format!(
                "contained={containment:?}:separation={separation:.6}"
            )));
        }
        if measured.separation_interval_metres().0 > ON_SURFACE {
            return Ok(None);
        }
        let Some(depth) = measured.penetration_metres() else {
            return Err(message!(
                "neither {a} nor {b} is a closed solid, so whether they share volume is undecided",
                a,
                b
            ));
        };
        if depth > slack + ON_SURFACE {
            return Ok(Some(format!(
                "separation={separation:.6}:penetration={depth:.6}"
            )));
        }
        match measured.intersection_volume() {
            Some(volume) if volume.shared().lower_cubic_metres() > TOUCHING_VOLUME => {
                Ok(Some(format!(
                    "separation={separation:.6}:shared-volume={:.9}",
                    volume.shared().lower_cubic_metres()
                )))
            }
            Some(volume) if volume.shared().upper_cubic_metres() <= TOUCHING_VOLUME => Ok(None),
            _ => Err(message!(
                "whether {a} and {b} share volume or only touch is undecided: they meet, the deepest witness reaches {depth:.9} m and the shared volume is not bounded away from rounding",
                a,
                b,
                depth
            )),
        }
    }

    /// Whether `a` and `b` share volume, where one is unmeasured and the
    /// host certified a bound of it (#507); `None` where neither is, which
    /// the measurement decides.
    ///
    /// Each body lies within its boxes: an unmeasured one within its
    /// certified bound, a measured one within its mesh's extent grown by its
    /// chord deviation. Boxes farther apart than [`ON_SURFACE`], the gap past
    /// which measured bodies only touch, hold no common point, so whatever
    /// the unmeasured body is, the two share nothing. Boxes any nearer
    /// decide nothing: the pair stays undecided, naming the body.
    fn bounded_apart(&self, a: &ObjectId, b: &ObjectId) -> Option<Pair> {
        let (unmeasured, reason, boxes, other) =
            [(a, b), (b, a)].into_iter().find_map(|(one, other)| {
                let (one, reason) = self.geometry.unmeasured_of(one)?;
                Some((one, reason, self.geometry.certified_boxes(one)?, other))
            })?;
        if self.geometry.has_no_body(other) {
            return Some(Ok(None));
        }
        let others = self.geometry.certified_boxes(other).or_else(|| {
            self.geometry
                .enclosing_extent(other)
                .map(|extent| vec![extent])
        })?;
        let apart = boxes.iter().all(|one| {
            others
                .iter()
                .all(|other| extent_gap(one, other, false) > ON_SURFACE)
        });
        Some(if apart {
            Ok(None)
        } else {
            Err(message!(
                "{unmeasured} has a body that was not measured ({reason}) and may meet {other} within its bound",
                unmeasured,
                reason,
                other
            ))
        })
    }

    /// An object's extent: `None` when the host declared it bodiless.
    fn body_extent(&self, object: &ObjectId) -> Result<Option<Extent>, String> {
        if self.geometry.has_no_body(object) {
            return Ok(None);
        }
        if let Some(mesh) = self.geometry.mesh(object) {
            return mesh_extent(mesh)
                .map(Some)
                .ok_or_else(|| message!("{object} has an empty mesh", object));
        }
        if let Some((_, reason)) = self.geometry.unmeasured_of(object) {
            return Err(message!(
                "{object} has a body that was not measured: {reason}",
                object,
                reason
            ));
        }
        Err(message!("{object} has no described geometry", object))
    }

    /// The larger spaces covering at least `ratio` of a space's footprint.
    fn group(
        subject: &ObjectId,
        (spaces, unknown): (&[SpaceBody<'_>], &[UnknownSpace]),
        ratio: f64,
        vertical: f64,
    ) -> Result<Derived, String> {
        let Some(own) = spaces.iter().find(|space| space.id == subject) else {
            return Err(unknown
                .iter()
                .find(|space| space.id == *subject)
                .map_or_else(
                    || message!("space {subject} has no body", subject),
                    |space| space.reason.clone(),
                ));
        };
        // A space that cannot be probed may overlap the footprint.
        unknown_meets(unknown, |extent| {
            let rise = (extent.0[2] - own.extent.1[2])
                .max(own.extent.0[2] - extent.1[2])
                .max(0.0);
            extent_gap(&own.extent, extent, true) <= own.deviation + ON_SURFACE
                && rise <= vertical + own.deviation
        })?;
        let tolerance = tolerance()?;
        // Far out both are measured about a point of the space's own.
        let origin = if own.extent.0[0].abs().max(own.extent.0[1].abs()) >= LOCAL_FROM {
            [own.extent.0[0].floor(), own.extent.0[1].floor()]
        } else {
            [0.0, 0.0]
        };
        let footprint = |space: &SpaceBody<'_>| {
            plan_area::about(space.id, space.triangles.to_vec(), space.deviation, origin)
                .map_err(|error| error.to_string())
        };
        let known = footprint(own)?;
        if within::area(&known).0 <= ON_SURFACE {
            return Err(message!("space {subject} has no footprint", subject));
        }
        let mut derived = Derived::default();
        for other in spaces.iter().filter(|space| space.id != subject) {
            let off = own.deviation + other.deviation;
            let rise = (other.extent.0[2] - own.extent.1[2])
                .max(own.extent.0[2] - other.extent.1[2])
                .max(0.0);
            if extent_gap(&own.extent, &other.extent, true) > off || rise > vertical + off {
                continue;
            }
            let theirs = footprint(other)?;
            let covering = within::covering(&known, &theirs, tolerance).ok_or_else(|| {
                message!(
                    "the overlap of {subject} and {id} cannot be computed",
                    subject,
                    id = other.id
                )
            })?;
            let (least, most) = covering.share;
            if covering.larger == Some(false) || most < ratio {
                continue;
            }
            // Ends apart by no more than their rounding are as near as asked.
            let near = rise <= vertical || (known.is_rounded() && theirs.is_rounded());
            if covering.larger.is_none() || least < ratio || !near {
                return Err(message!(
                    "whether space {id} is larger than {subject} and covers it is undecided: it covers between {least:.6} and {most:.6} of it, {rise:.6} m apart in height, {id_2} known within {deviation:.6} m and {subject} within {deviation_2:.6} m",
                    id = other.id,
                    subject,
                    least,
                    most,
                    rise,
                    id_2 = other.id,
                    deviation = theirs.deviation,
                    deviation_2 = known.deviation
                ));
            }
            #[allow(clippy::float_cmp)]
            let covers = if least == most {
                format!("{least:.6}")
            } else {
                format!("{least:.6}..{most:.6}")
            };
            derived.edges.push(Edge {
                target: other.id.clone(),
                note: format!("covers={covers}:vertical-gap={rise:.6}"),
            });
        }
        Ok(derived)
    }
}

/// One request's traversal: the subjects' edges and the evidence cited.
struct Walk<'s> {
    service: &'s Arc<Declared>,
    derivation: Derivation,
    identity: String,
    cited: BTreeSet<String>,
}

impl Walk<'_> {
    fn edges(&mut self, subject: &ObjectId) -> Cached {
        self.service.derived(&self.derivation, subject)
    }

    /// Cites a subject's edges (only those to `target` when given) and its
    /// notes.
    fn cite(&mut self, subject: &ObjectId, derived: &Derived, target: Option<&ObjectId>) {
        let identity = &self.identity;
        for edge in &derived.edges {
            if target.is_none_or(|target| *target == edge.target) {
                self.cited.insert(format!(
                    "{identity}:{subject}->{}:{}",
                    edge.target, edge.note
                ));
            }
        }
        for note in &derived.notes {
            self.cited.insert(format!("{identity}:{note}"));
        }
    }

    /// The objects one step from `current`.
    fn step(
        &mut self,
        current: &ObjectId,
        direction: TraversalDirection,
        domain: &BTreeSet<&ObjectId>,
    ) -> Result<Vec<ObjectId>, String> {
        let mut found = Vec::new();
        if matches!(self.derivation, Derivation::Intersects) {
            // Symmetric: every direction reaches the same bodies.
            for other in domain {
                if let Some(note) = self.service.intersects(current, other)? {
                    let identity = &self.identity;
                    self.cited
                        .insert(format!("{identity}:{current}->{other}:{note}"));
                    found.push((*other).clone());
                }
            }
            return Ok(found);
        }
        if matches!(
            direction,
            TraversalDirection::Forward | TraversalDirection::Either
        ) {
            let derived = self.edges(current)?;
            self.cite(current, &derived, None);
            found.extend(derived.edges.iter().map(|edge| edge.target.clone()));
        }
        // Every edge ends at a space (or a level), so only one has subjects.
        if matches!(
            direction,
            TraversalDirection::Backward | TraversalDirection::Either
        ) && self.service.is_target(&self.derivation, current)
        {
            for subject in domain {
                let derived = self.edges(subject)?;
                if derived.edges.iter().any(|edge| edge.target == *current) {
                    self.cite(subject, &derived, Some(current));
                    found.push((*subject).clone());
                }
            }
        }
        Ok(found)
    }

    /// Everything the query reaches from `anchor`, the anchor included.
    fn reach(
        &mut self,
        anchor: &ObjectId,
        universe: &[ObjectId],
        query: &RelationshipQuery,
    ) -> Result<BTreeSet<ObjectId>, String> {
        let mut reached = BTreeSet::new();
        match query {
            RelationshipQuery::Related {
                direction,
                follow_chain,
                ..
            } => {
                // Subjects a backward step may reach: the universe, and for
                // the group derivation every space, since a chain climbs
                // through them.
                let mut domain: BTreeSet<&ObjectId> = universe.iter().collect();
                if matches!(self.derivation, Derivation::OverlappingGroupSpace { .. }) {
                    domain.extend(self.service.spaces.iter());
                }
                let mut seen = BTreeSet::from([anchor.clone()]);
                let mut frontier = vec![anchor.clone()];
                while !frontier.is_empty() {
                    let mut next = Vec::new();
                    for current in &frontier {
                        for object in self.step(current, *direction, &domain)? {
                            reached.insert(object.clone());
                            if seen.insert(object.clone()) {
                                next.push(object);
                            }
                        }
                    }
                    if !follow_chain {
                        break;
                    }
                    frontier = next;
                }
            }
            RelationshipQuery::SharedGroup { .. }
                if matches!(self.derivation, Derivation::Intersects) =>
            {
                return Err("`intersects` relates bodies, not groups".into());
            }
            RelationshipQuery::SharedGroup { .. } => {
                let own = self.edges(anchor)?;
                self.cite(anchor, &own, None);
                let groups: BTreeSet<&ObjectId> =
                    own.edges.iter().map(|edge| &edge.target).collect();
                for member in universe {
                    let derived = self.edges(member)?;
                    if derived
                        .edges
                        .iter()
                        .any(|edge| groups.contains(&edge.target))
                    {
                        self.cite(member, &derived, None);
                        reached.insert(member.clone());
                    }
                }
            }
        }
        Ok(reached)
    }
}

impl DerivedRelationshipService for AxiolidDerivedRelationshipService {
    fn derive(
        &self,
        derivation: &Derivation,
        request: &RelationshipSelectionRequest,
    ) -> Result<CompleteRelationshipSelection, RelationshipSelectionError> {
        let identity = derivation.to_string();
        let anchor = request.anchor();
        let universe = request.candidate_universe();
        let direction = match request.query() {
            RelationshipQuery::Related { direction, .. } => *direction,
            RelationshipQuery::SharedGroup { .. } => TraversalDirection::Forward,
        };
        if let Some(why) = self.declared.undefined(derivation, anchor, direction) {
            return Err(RelationshipSelectionError::NotDefined(message!(
                "`{identity}`: {why}",
                identity,
                why
            )));
        }
        let mut walk = Walk {
            service: &self.declared,
            derivation: *derivation,
            identity: identity.clone(),
            cited: BTreeSet::new(),
        };
        let mut reached = walk
            .reach(anchor, universe, request.query())
            .map_err(|reason| {
                RelationshipSelectionError::Unavailable(message!(
                    "{identity}: {reason}",
                    identity,
                    reason
                ))
            })?;
        reached.remove(anchor);
        let candidates = universe
            .iter()
            .filter(|candidate| reached.contains(*candidate))
            .cloned()
            .collect();
        // The scan locator makes an empty answer reviewable: every subject
        // was measured against every declared space.
        // Cited under the anchor's source: in a set over several sources the
        // derivation is about the anchor.
        let cite = |locator| Evidence::exact(anchor.source.clone(), locator);
        let scanned = if matches!(derivation, Derivation::Intersects) {
            format!(
                "{universe_count} candidate(s)",
                universe_count = universe.len()
            )
        } else {
            format!("{spaces} space(s)", spaces = self.declared.spaces.len())
        };
        let mut evidence = vec![cite(format!("{identity}:derived-from:{anchor}:{scanned}"))];
        evidence.extend(walk.cited.into_iter().map(cite));
        CompleteRelationshipSelection::try_new(request.clone(), candidates, evidence)
    }

    fn enclosing_box(&self, object: &ObjectId) -> Option<Bounds3> {
        let (min, max) = self.declared.possible_extent(object)?;
        Bounds3::try_new(min, max).ok()
    }
}

fn tolerance() -> Result<Tolerance, String> {
    Tolerance::new(ON_SURFACE, ON_SURFACE).map_err(|_| "invalid tolerance".to_owned())
}

/// Whether `point` lies inside the closed body `mesh`.
pub(crate) fn inside(mesh: &TriMesh, point: Point3) -> Result<bool, String> {
    let winding = WindingMesh::prepare(mesh, tolerance()?).map_err(|error| {
        message!(
            "winding number unavailable: {error}",
            error = axioval_ir::wording::debugged(&error)
        )
    })?;
    let number = winding.winding_number(point).map_err(|error| {
        message!(
            "winding number unavailable: {error}",
            error = axioval_ir::wording::debugged(&error)
        )
    })?;
    Ok(number.value.abs() >= INSIDE_WINDING)
}

/// The point of `triangles` nearest `point`.
fn nearest_point(point: Point3, triangles: &[Triangle]) -> Result<Point3, String> {
    let mut best: Option<(f64, Point3)> = None;
    for triangle in triangles {
        let candidate = closest_point_on_triangle(point, *triangle).map_err(|error| {
            message!(
                "closest point unavailable: {error}",
                error = axioval_ir::wording::debugged(&error)
            )
        })?;
        let distance = (candidate - point).length_squared();
        if best.is_none_or(|(least, _)| distance < least) {
            best = Some((distance, candidate));
        }
    }
    best.map(|(_, point)| point)
        .ok_or_else(|| "empty mesh".to_owned())
}

/// Distance along the unit `direction` at which a ray from `start` first
/// meets `triangles`, when that is within `reach`.
pub(crate) fn first_hit(
    start: Point3,
    direction: Vec3,
    reach: f64,
    triangles: &[Triangle],
) -> Result<Option<f64>, String> {
    let ray = Ray3 {
        origin: start,
        direction,
    };
    let tolerance = tolerance()?;
    let mut first: Option<f64> = None;
    for (index, triangle) in triangles.iter().enumerate() {
        let hit = intersect_triangle(&ray, *triangle, tolerance, index).map_err(|error| {
            message!(
                "ray intersection unavailable: {error}",
                error = axioval_ir::wording::debugged(&error)
            )
        })?;
        if let Some(hit) = hit.filter(|hit| (0.0..=reach).contains(&hit.t)) {
            first = Some(first.map_or(hit.t, |least: f64| least.min(hit.t)));
        }
    }
    Ok(first)
}

/// The direction through an opening's thickness, from its plan points.
pub(crate) struct Axis {
    /// Unit plan normal, canonically signed: `x` positive, or `x` zero and
    /// `y` positive.
    pub(crate) normal: Vec2,
    pub(crate) thickness: f64,
    pub(crate) centre: Point2,
}

/// The narrowest direction across the convex hull of `points`, found by
/// rotating calipers over the hull's edges; `None` for a degenerate hull or
/// when two directions are equally narrow.
pub(crate) fn thin_axis(points: &[Point2]) -> Option<Axis> {
    let hull = convex_hull(points);
    if hull.len() < 3 {
        return None;
    }
    let mut widths: Vec<(f64, Vec2)> = Vec::new();
    for index in 0..hull.len() {
        let edge = hull[(index + 1) % hull.len()] - hull[index];
        let length = edge.length();
        if length <= ON_SURFACE {
            continue;
        }
        let mut normal = Vec2::new(-edge.y, edge.x) / length;
        if normal.x < -ON_SURFACE || (normal.x.abs() <= ON_SURFACE && normal.y < 0.0) {
            normal = -normal;
        }
        // Adding zero turns a negative zero positive, so the normal prints
        // the same for every opening facing that way.
        let normal = Vec2::new(normal.x + 0.0, normal.y + 0.0);
        let (low, high) = span(&hull, normal);
        widths.push((high - low, normal));
    }
    widths.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (thickness, normal) = *widths.first()?;
    if thickness <= ON_SURFACE {
        return None;
    }
    // Opposite hull edges share an axis; another axis just as narrow leaves
    // the direction through the opening undecided.
    if widths.iter().skip(1).any(|(width, other)| {
        *width - thickness <= ON_SURFACE && normal.perp_dot(*other).abs() > ON_SURFACE
    }) {
        return None;
    }
    let along = normal.perp();
    let (low, high) = span(&hull, normal);
    let (first, last) = span(&hull, along);
    let centre = normal * f64::midpoint(low, high) + along * f64::midpoint(first, last);
    Some(Axis {
        normal,
        thickness,
        centre,
    })
}

pub(crate) fn span(points: &[Point2], direction: Vec2) -> (f64, f64) {
    points
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
            let along = point.dot(direction);
            (low.min(along), high.max(along))
        })
}

/// Andrew's monotone chain, counter-clockwise, without collinear points.
pub(crate) fn convex_hull(points: &[Point2]) -> Vec<Point2> {
    let mut sorted: Vec<Point2> = points.to_vec();
    sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    sorted.dedup();
    if sorted.len() < 3 {
        return sorted;
    }
    let cross = |o: Point2, a: Point2, b: Point2| (a - o).perp_dot(b - o);
    let mut hull: Vec<Point2> = Vec::with_capacity(sorted.len() * 2);
    for pass in 0..2 {
        let start = hull.len();
        let iter: Box<dyn Iterator<Item = &Point2>> = if pass == 0 {
            Box::new(sorted.iter())
        } else {
            Box::new(sorted.iter().rev())
        };
        for point in iter {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], *point) <= 0.0
            {
                hull.pop();
            }
            hull.push(*point);
        }
        hull.pop();
    }
    hull
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thin_axis_crosses_a_rotated_slab_and_refuses_a_square() {
        let angle = 0.3_f64;
        let (along, across) = (
            Vec2::new(angle.cos(), angle.sin()),
            Vec2::new(-angle.sin(), angle.cos()),
        );
        let corners: Vec<Point2> = [(0.0, 0.0), (0.9, 0.0), (0.9, 0.2), (0.0, 0.2)]
            .into_iter()
            .map(|(u, v)| Point2::new(5.0, 1.0) + along * u + across * v)
            .collect();
        let axis = thin_axis(&corners).unwrap();
        assert!((axis.thickness - 0.2).abs() < 1e-9);
        assert!(axis.normal.perp_dot(across).abs() < 1e-9);
        let centre = Point2::new(5.0, 1.0) + along * 0.45 + across * 0.1;
        assert!((axis.centre - centre).length() < 1e-9);

        let square = [
            Point2::new(0.0, 0.0),
            Point2::new(1.0, 0.0),
            Point2::new(1.0, 1.0),
            Point2::new(0.0, 1.0),
        ];
        assert!(thin_axis(&square).is_none());
    }
}
