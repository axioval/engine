//! Space validation measured from application-supplied geometry.
//!
//! ADR 0004: every method here measures one aspect and fails independently.
//! A model missing slabs still yields clear heights; an unmeasurable space
//! does not suppress the storey residual.
//!
//! Roles (which object is a space, a slab, a roof, a storey) are semantic
//! facts a mesh does not carry, so the host declares them. Inferring a role
//! from geometry alone would present a guess as a measurement. A cap,
//! boundary or overlap request that names its own elements replaces the
//! declared defaults: the rule then says what bounds or intersects a space.

mod areas;
mod by_height;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axioval_engine::{
    Apart, Asked, BoundaryRequest, Cap, CapCoverage, CapRequest, ClearHeightEvidence, Containment,
    ContentDigest, DerivationStore, FloorAreaByHeight, HeightBand, MeasuredContent,
    OVERLAP_AREA_EPSILON_M2, OverlapReading, OverlapRequest, PlanDepth, SpaceAspect, SpaceError,
    SpaceOverlap, SpaceService, SupportCounts, UnallocatedRegion, revision,
};
use axioval_ir::renumbering::Identities;
use axioval_ir::{Evidence, ObjectId, SourceId};

use crate::content::Declared;
use crate::free_space::{known_within, within_deviation};
use crate::geometry::{AxiolidGeometry, Extent, Triangle, VerticalBounds, extent_gap, triangles};
use crate::planar::{
    BoundedOverlap, Morphology, PlanarRefusal, boundary_rings, bounded_footprint,
    bounded_plan_overlap, footprint_polygons, morphology, plan_frame, plan_overlay, polygon_area,
    ring_segments, snapping_area,
};
use crate::walkable::in_ring;
use axiolid_core::{Point2, Point3};
use axiolid_measure::closest_points_on_segments;
use axiolid_mesh::TriMesh;
use axiolid_overlay::{FillRule, OverlayInput, OverlayOperation, Polygon, Region};

/// Areas below this are numerical dust, not a measured overlap.
///
/// Two bodies sharing a hairline sliver in plan have not been shown to
/// intersect; without a floor, projection noise would read as a real clash.
const AREA_EPSILON_M2: f64 = 1.0e-9;

/// Fraction of a body's plan area that must lie inside another to count as
/// containment rather than partial overlap.
///
/// Not 1.0: a contained body whose boundary grazes its container would
/// otherwise be demoted to a partial overlap and reported as a clash.
const CONTAINMENT_RATIO: f64 = 0.999;

/// How far an element may sit from a cap plane and still cap it.
const CAP_PLANE_TOLERANCE_M: f64 = 1.0e-6;

/// How far an unmeasured object's declared bound may lie from a space and
/// still be taken to reach it: the rounding of placing that bound in world
/// coordinates, which the host computes from the source.
const BOUND_MARGIN_M: f64 = 1.0e-6;

/// How far from a body's footprint a plan point still stands on it: a wall's
/// face lies on the space boundary it bounds, and the point halfway along
/// that boundary is rounded to either side of it. [`plan_rounding`] of the
/// coordinates comes on top.
const ON_FOOTPRINT_M: f64 = 1.0e-9;

/// One storey's geometry while unallocated floor regions are measured.
#[derive(Default)]
struct StoreyBodies {
    /// Non-space bodies contributing floor area.
    floor: Vec<Triangle>,
    /// Spaces that account for part of that floor.
    spaces: Vec<Triangle>,
}

/// What a declared object is, for the purposes of space validation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Role {
    Space,
    Slab,
    Roof,
}

/// Measures space geometry using Axiolid.
pub struct AxiolidSpaceService {
    /// Shared with the plan areas the check's store keeps of it
    /// ([`areas`]).
    geometry: AxiolidGeometry,
    source: SourceId,
    roles: Declared<BTreeMap<ObjectId, Role>>,
    /// Which storey each object belongs to, as the host declares it.
    storeys: Declared<BTreeMap<ObjectId, ObjectId>>,
    buildings: Declared<BTreeSet<ObjectId>>,
}

impl AxiolidSpaceService {
    /// Creates a service over the supplied geometry.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry, source: SourceId) -> Self {
        Self {
            geometry,
            source,
            roles: Declared::default(),
            storeys: Declared::default(),
            buildings: Declared::default(),
        }
    }

    /// Declares an object to be a space.
    #[must_use]
    pub fn with_space(mut self, space: ObjectId) -> Self {
        self.roles.insert(space, Role::Space);
        self
    }

    /// Declares an object to be a slab.
    #[must_use]
    pub fn with_slab(mut self, slab: ObjectId) -> Self {
        self.roles.insert(slab, Role::Slab);
        self
    }

    /// Declares an object to be a roof.
    #[must_use]
    pub fn with_roof(mut self, roof: ObjectId) -> Self {
        self.roles.insert(roof, Role::Roof);
        self
    }

    /// Assigns an object to a storey.
    #[must_use]
    pub fn with_storey(mut self, object: ObjectId, storey: ObjectId) -> Self {
        self.storeys.insert(object, storey);
        self
    }

    /// Declares a building the model contains.
    #[must_use]
    pub fn with_building(mut self, building: ObjectId) -> Self {
        self.buildings.insert(building);
        self
    }

    /// Whether an unmeasured object is one space validation scans: a
    /// declared space, slab, roof or storey member, or an element a request
    /// names.
    fn concerns(&self, object: &ObjectId, requested: &[ObjectId]) -> bool {
        self.roles.contains_key(object)
            || self.storeys.contains_key(object)
            || requested.binary_search(object).is_ok()
    }

    /// Refuses the model-wide `aspect` while any declared space, slab, roof
    /// or storey member could not be measured: it scans every one of them,
    /// and one missing would change the residuals.
    fn complete(&self, aspect: SpaceAspect) -> Result<(), SpaceError> {
        let blockers: Vec<ObjectId> = self
            .geometry
            .unmeasured()
            .map(|(object, _)| object)
            .filter(|object| self.concerns(object, &[]))
            .cloned()
            .collect();
        if blockers.is_empty() {
            Ok(())
        } else {
            Err(SpaceError::unmeasured(aspect, blockers))
        }
    }

    /// Refuses `aspect` of `space` while an unmeasured object could change
    /// it: a declared role, storey member or `requested` element that
    /// `affects` accepts and that may lie within `reach` of the space (in
    /// plan when `plan` is set; only of its plane `at` a cap, when set).
    ///
    /// Only a bound the host declared
    /// ([`AxiolidGeometry::with_unmeasured_bounds`]) places an unmeasured
    /// object, which then blocks a space only where one of its boxes may
    /// lie within reach; one without may be anywhere, so it refuses every
    /// space. The
    /// refusal names every object that blocks this space.
    #[allow(clippy::too_many_arguments)]
    fn complete_near(
        &self,
        aspect: SpaceAspect,
        space: &ObjectId,
        requested: &[ObjectId],
        reach: f64,
        plan: bool,
        at: Option<Cap>,
        affects: impl Fn(&ObjectId) -> bool,
    ) -> Result<(), SpaceError> {
        let extent = self.geometry.enclosing_extent(space).map(|(min, max)| {
            // A cap element must reach the cap's plane: the space's lowest
            // or highest point, as its coverage is measured.
            let plane = match at {
                None => return (min, max),
                Some(Cap::Top) => max[2],
                Some(Cap::Bottom) => min[2],
            };
            ([min[0], min[1], plane], [max[0], max[1], plane])
        });
        let blockers: Vec<ObjectId> = self
            .geometry
            .unmeasured_as(UNMEASURED)
            .map(|(object, _)| object)
            .filter(|object| {
                *object != space
                    && self.concerns(object, requested)
                    && affects(object)
                    && match (&extent, self.geometry.unmeasured_bound(object)) {
                        (Some(extent), Some(bound)) => bound
                            .iter()
                            .any(|piece| extent_gap(extent, piece, plan) <= reach + BOUND_MARGIN_M),
                        _ => true,
                    }
            })
            .cloned()
            .collect();
        if blockers.is_empty() {
            Ok(())
        } else {
            Err(SpaceError::unmeasured(aspect, blockers))
        }
    }

    /// The shape of a room that is no material ([`AxiolidGeometry::with_room`])
    /// and how far its true one may lie from it: what is measured of the room
    /// alone reads it. Nothing measured against other bodies does, as no body
    /// of the set is a room.
    fn room(&self, space: &ObjectId) -> Result<Option<(&TriMesh, f64)>, SpaceError> {
        self.geometry.room(space).transpose().map_err(|why| {
            SpaceError::Unshaped(message!(
                "the shape of {space} is not known: {why}",
                space,
                why
            ))
        })
    }

    /// The triangles of the space `aspect` measures, refused by name when
    /// the space itself could not be measured.
    fn subject(&self, aspect: SpaceAspect, space: &ObjectId) -> Result<Vec<Triangle>, SpaceError> {
        if self.geometry.is_unmeasured(space) {
            return Err(SpaceError::unmeasured(aspect, vec![space.clone()]));
        }
        self.triangles_of(space)
    }

    /// Whether `candidate` may form `request`'s cap: one of the requested
    /// elements when the request names them, otherwise a declared slab (or,
    /// for the top cap, roof).
    fn caps(&self, request: &CapRequest, candidate: &ObjectId) -> bool {
        if let Some(elements) = request.elements() {
            return elements.binary_search(candidate).is_ok();
        }
        let role = self.role(candidate);
        match request.cap() {
            Cap::Top => matches!(role, Some(Role::Slab | Role::Roof)),
            Cap::Bottom => role == Some(Role::Slab),
        }
    }

    /// The objects with a mesh, in [`AxiolidGeometry::objects`] order, less
    /// those lying apart from the space in plan: a candidate whose
    /// enclosing box (its mesh's, grown by its chord deviation) and
    /// `subject`'s share no point, so their footprints share no area and
    /// neither can contain or cover the other. Such a candidate is never
    /// measured, so a footprint the overlay refuses elsewhere on the storey
    /// cannot refuse this space. Without a box either way it is measured.
    /// Nothing else of the set is read, so what a space measures holds
    /// whatever stands elsewhere (#549).
    fn beside<'s>(&'s self, subject: Option<&Extent>) -> Vec<(&'s ObjectId, &'s TriMesh)> {
        match subject {
            Some(subject) => self.geometry.within(subject, true),
            None => self.geometry.objects().collect(),
        }
    }

    /// [`plan_area`] of `object`'s body: the check's, measured once for
    /// every aspect, rule and thread asking ([`areas::PlanFootprints`]),
    /// refusal included; outside a check, measured for this read alone.
    fn footprint(
        &self,
        object: &ObjectId,
        tolerance: axiolid_core::Tolerance,
    ) -> Result<Arc<PlanArea>, SpaceError> {
        let key = areas::FootprintKey::new(&self.geometry, object, tolerance);
        DerivationStore::derive_current::<areas::PlanFootprints>(&key)
            .map_err(|_| SpaceError::Unavailable)?
            .as_ref()
            .clone()
    }

    /// [`shared_area`] of `space`'s body and `candidate`'s: the check's,
    /// measured once for the pair in this order ([`areas::SharedPlanAreas`]),
    /// refusal included.
    fn shared(
        &self,
        space: &ObjectId,
        candidate: &ObjectId,
        tolerance: axiolid_core::Tolerance,
    ) -> Result<SharedArea, SpaceError> {
        let key = areas::SharedKey::new(&self.geometry, (space, candidate), tolerance);
        DerivationStore::derive_current::<areas::SharedPlanAreas>(&key)
            .map_err(|_| SpaceError::Unavailable)?
            .as_ref()
            .clone()
    }

    fn role(&self, object: &ObjectId) -> Option<Role> {
        self.roles.get(object).copied()
    }

    fn is_space(&self, object: &ObjectId) -> bool {
        self.role(object) == Some(Role::Space)
    }

    /// An object's chord deviation, zero for an exact mesh. One that bounds
    /// nothing refuses: no bracket holds the true body.
    fn deviation(&self, object: &ObjectId) -> Result<f64, SpaceError> {
        self.geometry
            .deviation(object)
            .ok_or_else(|| unbounded(object))
    }

    /// Where an object's true body begins and ends vertically (#305):
    /// points for an exact mesh, its mesh's widened by its deviation and
    /// narrowed by certified extent bounds otherwise.
    fn vertical(&self, object: &ObjectId) -> Result<VerticalBounds, SpaceError> {
        self.geometry
            .vertical_bounds(object)
            .ok_or_else(|| unbounded(object))
    }

    /// Triangles of a declared object, or `Unavailable` when it has no mesh.
    fn triangles_of(&self, object: &ObjectId) -> Result<Vec<Triangle>, SpaceError> {
        let mesh = self.geometry.mesh(object).ok_or(SpaceError::Unavailable)?;
        let triangles = triangles(mesh);
        if triangles.is_empty() {
            return Err(SpaceError::Unavailable);
        }
        Ok(triangles)
    }
}

/// A plan area measured without the slivers the overlay refuses: the true
/// area lies in `[lower, upper]`, and `polygons` hold the measured part.
pub(crate) struct PlanArea {
    lower: f64,
    upper: f64,
    polygons: Vec<Polygon>,
}

impl PlanArea {
    /// The same area with `band` more uncertainty either way: the bracket a
    /// tessellated outline leaves it in.
    fn widened(&self, band: f64) -> Self {
        Self {
            lower: (self.lower - band).max(0.0),
            upper: self.upper + band,
            polygons: self.polygons.clone(),
        }
    }

    fn of(bounded: BoundedOverlap) -> Self {
        let lower: f64 = bounded.polygons.iter().map(polygon_area).sum();
        Self {
            lower,
            upper: lower + bounded.slivers,
            polygons: bounded.polygons,
        }
    }

    /// Whether the slivers left out could add anything.
    fn uncertain(&self) -> bool {
        self.upper > self.lower
    }
}

/// The bounds of a plan area two bodies share, as [`PlanArea`]'s: the
/// decisions read no more of it, so a service keeps no more (#371).
#[derive(Clone, Copy, Debug)]
pub(crate) struct SharedArea {
    lower: f64,
    upper: f64,
}

impl SharedArea {
    fn of(area: &PlanArea) -> Self {
        Self {
            lower: area.lower,
            upper: area.upper,
        }
    }

    /// The same area with `band` more uncertainty either way, as
    /// [`PlanArea::widened`].
    fn widened(self, band: f64) -> Self {
        Self {
            lower: (self.lower - band).max(0.0),
            upper: self.upper + band,
        }
    }
}

/// Why a decision is refused when the slivers left out of the plan
/// overlay could change it.
const SLIVERS_COULD_DECIDE: &str = "the slivers of near-vertical faces the plan overlay refuses \
 (RepeatedVertex, ZeroArea) could change the plan area this decision rests on";

/// Why a reported area is refused when the slivers left out of the plan
/// overlay could move it by more than the overlay's own rounding.
const SLIVERS_EXCEED_ROUNDING: &str = "the slivers of near-vertical faces the plan overlay \
 refuses (RepeatedVertex, ZeroArea) could change the area by more than the overlay's \
 rounding";

/// Why a depth is refused when the plan overlay's disc erosions leave it
/// open: the inscribed erosion found no disc and the circumscribed one still
/// holds a region (#425).
const DEPTH_UNDECIDED: &str = "the plan overlay's disc erosions leave undecided whether the \
 shared plan region holds a disc wider than the tolerance";

/// Why unallocated regions are refused beside a tessellated storey body
/// (engine#454).
///
/// Such a body lies anywhere within its chord deviation `d` of its mesh: a
/// curved one, or one with a face warped off its plane by a slab `d` wide.
/// A region's area would move by at most `2·P·d + π·d²` along its boundary
/// of length `P`, but which regions there are can change too: two regions
/// closer than `2·d` may be one, and a neck narrower than that may part
/// one in two, which no band on an area bounds. A region states its area
/// as a point, so the decision cannot be bounded and is refused rather
/// than read off the mesh.
const TESSELLATED_REGIONS: &str = "a tessellated storey body moves the unallocated regions' \
 boundaries within its deviation, which can join or part regions, and a region's area is a \
 point";

/// A plan-overlay refusal that leaving the slivers out did not remove,
/// with the overlay's reason, or the overlay budget's (#419); never a zero
/// area.
fn refused(error: &PlanarRefusal) -> SpaceError {
    SpaceError::Refused(error.reason())
}

/// Plan area of a triangle set: the union of its shadows, so overlapping
/// triangles of one body are not counted twice.
fn plan_area(
    triangles: &[Triangle],
    tolerance: axiolid_core::Tolerance,
) -> Result<PlanArea, SpaceError> {
    bounded_footprint(triangles, tolerance)
        .map(PlanArea::of)
        .map_err(|error| refused(&error))
}

/// Plan area shared by two triangle sets.
fn shared_area(
    first: &[Triangle],
    second: &[Triangle],
    tolerance: axiolid_core::Tolerance,
) -> Result<PlanArea, SpaceError> {
    bounded_plan_overlap(first, second, tolerance)
        .map(PlanArea::of)
        .map_err(|error| refused(&error))
}

/// Whether the plan region `subject` and `other` share holds a disc wider
/// than `width` (#425), as [`PlanDepth`] states it.
///
/// A region of area below that of a disc of the width holds none, so it is
/// not deeper without any erosion. Otherwise the shared region is eroded by
/// a disc of radius `width / 2`: the inscribed erosion (`erode_inner`)
/// leaving anything proves a wider disc; the circumscribed one
/// (`erode_outer`) leaving nothing proves none; both together leave it open
/// and it is refused.
///
/// The slivers left out of the region could still enlarge it, by an area `a`
/// at most. A disc of radius `r` in it and them has no point farther than
/// `t` from the region where `a < 1.2 t²` and `t <= r`: the part of the disc
/// within `t` of the point is larger than that, so not all slivers. The region
/// grown by `t` then holds the disc, and is not deeper where that erodes to
/// nothing (#564).
fn plan_depth(
    subject: &[Triangle],
    other: &[Triangle],
    shared: SharedArea,
    width: f64,
    tolerance: axiolid_core::Tolerance,
) -> Result<PlanDepth, SpaceError> {
    let depth = |deeper| PlanDepth::try_new(width, deeper);
    // A disc of this width has this area; the margin keeps rounding from
    // deciding a region just that big.
    let disc = 0.25 * std::f64::consts::PI * width * width;
    if shared.upper < disc * (1.0 - 8.0 * f64::EPSILON) {
        return depth(false);
    }
    let measured = shared_area(subject, other, tolerance)?;
    if measured.polygons.is_empty() {
        return Err(SpaceError::Refused(SLIVERS_COULD_DECIDE));
    }
    if width == 0.0 {
        return depth(true);
    }
    let region = Region::new(measured.polygons, tolerance)
        .map_err(|error| refused(&PlanarRefusal::Overlay(error)))?;
    let eroded = |kind| morphology(&region, kind, width / 2.0, tolerance).map_err(|e| refused(&e));
    if !eroded(Morphology::ErodeInner)?.is_empty() {
        return depth(true);
    }
    if !eroded(Morphology::ErodeOuter)?.is_empty() {
        return Err(SpaceError::Refused(DEPTH_UNDECIDED));
    }
    let left_out = shared.upper - shared.lower;
    if left_out > 0.0 {
        let near = (left_out / 1.2).sqrt();
        if near >= width / 2.0 {
            return Err(SpaceError::Refused(SLIVERS_COULD_DECIDE));
        }
        let grown = morphology(&region, Morphology::DilateOuter, near, tolerance)
            .map_err(|error| refused(&error))?;
        if !morphology(&grown, Morphology::ErodeOuter, width / 2.0, tolerance)
            .map_err(|error| refused(&error))?
            .is_empty()
        {
            return Err(SpaceError::Refused(SLIVERS_COULD_DECIDE));
        }
    }
    depth(false)
}

/// Whether the plan region two bodies share holds a disc wider than `width`,
/// where each lies within `deviation` of its mesh (`subject`, `other`) and
/// their meshes share `shared`, the bodies themselves up to `band` more or
/// less; `None` where that leaves it open (#564).
///
/// A disc of diameter `w` in the true shared region has its centre `w / 2`
/// inside both true outlines, each within the deviation `d` of its mesh's, so
/// `w / 2 - d` inside both meshes': their shared region holds a disc of
/// diameter `w - 2 d`. The same holds the other way round. So a mesh region
/// without a disc of `width - 2 d` shows there is none of `width`, and one with
/// a disc wider than `width + 2 d` shows one wider than `width`. An area below
/// the disc's own holds none, whatever its shape.
fn depth_within(
    (subject, other): (&[Triangle], &[Triangle]),
    (shared, band): (SharedArea, f64),
    width: f64,
    deviation: f64,
    tolerance: axiolid_core::Tolerance,
) -> Result<Option<PlanDepth>, SpaceError> {
    let disc = 0.25 * std::f64::consts::PI * width * width;
    if shared.upper + band < disc * (1.0 - 8.0 * f64::EPSILON) {
        return PlanDepth::try_new(width, false).map(Some);
    }
    // The outlines are the overlay's, snapped within its tolerance.
    let moved = 2.0 * (deviation + 2.0 * tolerance.linear());
    let deeper = |width| plan_depth(subject, other, shared, width, tolerance).map(|d| d.deeper());
    if width > moved && !deeper(width - moved)? {
        PlanDepth::try_new(width, false).map(Some)
    } else if deeper(width + moved)? {
        PlanDepth::try_new(width, true).map(Some)
    } else {
        Ok(None)
    }
}

/// Whether `outer` surely holds all of `inner`, their outlines nowhere nearer
/// than `apart`: no edge of the one near an edge of the other, `inner` begun
/// inside, and none of `outer`'s rings begun inside `inner` (a hole). What
/// moves neither outline by more than half of that leaves it so (#564).
fn holds(outer: &[Polygon], inner: &[Polygon], apart: f64) -> bool {
    let rings = |polygons: &'_ [Polygon]| -> Vec<Vec<Point2>> {
        polygons
            .iter()
            .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
            .map(|ring| ring.points.clone())
            .collect()
    };
    let (outer_rings, inner_rings) = (rings(outer), rings(inner));
    let begin = |rings: &[Vec<Point2>], polygons: &[Polygon], within: bool| {
        rings
            .iter()
            .all(|ring| ring.first().is_some_and(|p| inside(polygons, *p) == within))
    };
    if inner_rings.is_empty()
        || !begin(&inner_rings, outer, true)
        || !begin(&outer_rings, inner, false)
    {
        return false;
    }
    let edges = |rings: &[Vec<Point2>]| -> Vec<[Point3; 2]> {
        let lift = |p: Point2| Point3::new(p.x, p.y, 0.0);
        rings
            .iter()
            .flat_map(|ring| {
                (0..ring.len()).map(|k| [lift(ring[k]), lift(ring[(k + 1) % ring.len()])])
            })
            .collect()
    };
    let inner_edges = edges(&inner_rings);
    edges(&outer_rings).iter().all(|a| {
        inner_edges.iter().all(|b| {
            closest_points_on_segments(*a, *b)
                .is_ok_and(|pair| pair.distance_squared > apart * apart)
        })
    })
}

/// Whether `shared` holds at least [`CONTAINMENT_RATIO`] of a positive
/// `area`, for every value the slivers allow; `None` when they could tip
/// it.
fn contains(area: &PlanArea, shared: &SharedArea) -> Option<bool> {
    if area.lower > 0.0 && shared.lower >= area.upper * CONTAINMENT_RATIO {
        Some(true)
    } else if area.upper <= 0.0 || shared.upper < area.lower * CONTAINMENT_RATIO {
        Some(false)
    } else {
        None
    }
}

/// The covered part of a cap whose whole area is `whole`.
///
/// `covered` is the intersection with the subject footprint, so it cannot
/// exceed `whole` but by the overlay's snapping of the two separate
/// arrangements (axiolid/kernel#173): a cap covered over all its area can
/// measure a hair more than the area itself. Within that `rounding` the two
/// are one area; beyond it `CapCoverage::try_new` rejects the incoherent
/// pair, which is where the invariant belongs.
fn within_rounding(whole: f64, covered: f64, rounding: f64) -> f64 {
    if covered > whole && covered - whole <= rounding {
        whole
    } else {
        covered
    }
}

/// A plan box `(min, max)`.
type Box2 = ([f64; 2], [f64; 2]);

/// The plan box of `polygons` grown by `grow`; `None` for none.
fn plan_box(polygons: &[Polygon], grow: f64) -> Option<Box2> {
    let mut points = polygons
        .iter()
        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
        .flat_map(|ring| ring.points.iter());
    let first = points.next()?;
    let (min, max) = points.fold(([first.x, first.y], [first.x, first.y]), |(min, max), p| {
        (
            [min[0].min(p.x), min[1].min(p.y)],
            [max[0].max(p.x), max[1].max(p.y)],
        )
    });
    Some((
        [min[0] - grow, min[1] - grow],
        [max[0] + grow, max[1] + grow],
    ))
}

/// The length of segment `a`-`b` inside `bounds` (Liang-Barsky), `None`
/// when it misses it.
fn clipped_length(a: Point2, b: Point2, bounds: &Box2) -> Option<f64> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-dx, a.x - bounds.0[0]),
        (dx, bounds.1[0] - a.x),
        (-dy, a.y - bounds.0[1]),
        (dy, bounds.1[1] - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 <= t1).then(|| (t1 - t0) * dx.hypot(dy))
}

/// An upper bound on how much a footprint whose outline may lie up to
/// `deviation` off `polygons`' outline can differ in area from theirs
/// within `near` (everywhere without it): the `deviation`-neighbourhood of
/// every outline edge meeting `near` grown by `deviation`, each at most
/// `2·d·ℓ + π·d²` for the length `ℓ` it runs inside, as the plan-area
/// service bounds a tessellated footprint (#305). Zero for an exact one.
fn deviation_band(polygons: &[Polygon], deviation: f64, near: Option<Box2>) -> f64 {
    if deviation <= 0.0 {
        return 0.0;
    }
    let near = near.map(|(min, max)| {
        (
            [min[0] - deviation, min[1] - deviation],
            [max[0] + deviation, max[1] + deviation],
        )
    });
    polygons
        .iter()
        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
        .flat_map(ring_segments)
        .filter_map(|(a, b)| match &near {
            Some(bounds) => clipped_length(a, b, bounds),
            None => Some((b.x - a.x).hypot(b.y - a.y)),
        })
        .map(|length| 2.0 * deviation * length + std::f64::consts::PI * deviation * deviation)
        .sum()
}

/// Whether two values whose difference lies in `difference` (`low`,
/// `high`) differ by less than `limit`: possibly, and surely.
fn within(difference: (f64, f64), limit: f64) -> (bool, bool) {
    let possible = difference.0 < limit && difference.1 > -limit;
    let sure = difference.0 > -limit && difference.1 < limit;
    (possible, sure)
}

/// The range of `first - second` for values in the two ranges.
fn difference(first: (f64, f64), second: (f64, f64)) -> (f64, f64) {
    (first.0 - second.1, first.1 - second.0)
}

/// How far two coincident spaces' spans may differ.
const SPAN_MATCH_M: f64 = 1.0e-6;

/// The refusal of an object whose deviation from its mesh nothing bounds.
fn unbounded(object: &ObjectId) -> SpaceError {
    SpaceError::Approximate(message!(
        "nothing bounds how far {object} lies from its mesh",
        object
    ))
}

/// Vertical span of a triangle set as `(min_z, max_z)`.
fn vertical_span(triangles: &[Triangle]) -> Option<(f64, f64)> {
    let mut span: Option<(f64, f64)> = None;
    for point in triangles.iter().flatten() {
        span = Some(match span {
            None => (point.z, point.z),
            Some((lo, hi)) => (lo.min(point.z), hi.max(point.z)),
        });
    }
    span
}

/// Height of the vertical overlap between two spans, zero when disjoint.
fn overlapping_height(first: (f64, f64), second: (f64, f64)) -> f64 {
    (first.1.min(second.1) - first.0.max(second.0)).max(0.0)
}

/// How far the height `space` and `other` share stays clear of the space's
/// floor and of its ceiling, the nearer, as `(lower, upper)` over what their
/// bounds allow (#564).
fn clearance(space: &VerticalBounds, other: &VerticalBounds) -> (f64, f64) {
    let below = (
        other.bottom.0 - space.bottom.1,
        other.bottom.1 - space.bottom.0,
    );
    let above = (space.top.0 - other.top.1, space.top.1 - other.top.0);
    (below.0.min(above.0).max(0.0), below.1.min(above.1).max(0.0))
}

/// How `subject` sits relative to `other`, given their shared plan area.
///
/// Containment is decided on the plan footprint each body actually has: a
/// body almost entirely inside another is contained, not merely overlapping.
/// `None` when the slivers left out of the overlay could change the class.
fn containment(subject: &PlanArea, other: &PlanArea, shared: &SharedArea) -> Option<Containment> {
    if contains(subject, shared)? {
        Some(Containment::SubjectInsideOther)
    } else if contains(other, shared)? {
        Some(Containment::OtherInsideSubject)
    } else {
        Some(Containment::Partial)
    }
}

/// Every unmeasured object, with what is declared of it
/// ([`AxiolidSpaceService::complete_near`]).
const UNMEASURED: &str = "unmeasured";
/// Every declaration.
const DECLARED: &str = "declared";

/// The role and storey a host declared of an object are facts about it, as
/// its body is; the service itself answers from nothing else.
impl MeasuredContent for AxiolidSpaceService {
    fn identities(&self) -> Option<&Arc<Identities>> {
        self.geometry.identities()
    }

    fn state(&self) -> ContentDigest {
        self.geometry.state("space", Some(&self.source), None)
    }

    fn object(&self, object: &ObjectId) -> ContentDigest {
        ContentDigest::of(&(
            self.geometry.digest_of(object),
            self.roles.get(object),
            self.storeys.get(object),
        ))
    }

    fn every(&self) -> ContentDigest {
        ContentDigest::of(&(self.geometry.digest_of_every(), self.aspect(DECLARED)))
    }

    fn all_within(&self, region: Extent, plan: bool, known: &dyn Fn(&ObjectId) -> bool) -> bool {
        self.geometry.all_within(&region, plan, known)
    }

    fn aspect(&self, aspect: &'static str) -> Option<ContentDigest> {
        match aspect {
            UNMEASURED => Some(ContentDigest::of(
                &self
                    .geometry
                    .facts()
                    .unmeasured
                    .keys()
                    .map(|object| (object, self.object(object)))
                    .collect::<Vec<_>>(),
            )),
            DECLARED => Some(ContentDigest::of(&(
                self.roles.digest(),
                self.storeys.digest(),
                self.buildings.digest(),
            ))),
            _ => None,
        }
    }

    fn apart(&self, apart: &Apart) -> bool {
        self.geometry.holds_apart(apart)
    }

    fn ask_again(&self, asked: Asked<'_>) {
        self.geometry.ask_again(asked);
    }
}

impl SpaceService for AxiolidSpaceService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn measure_duplicates(&self, space: &ObjectId) -> Result<Vec<ObjectId>, SpaceError> {
        let aspect = SpaceAspect::Duplicates;
        let subject = self.subject(aspect, space)?;
        // Only another space can duplicate it, and only one meeting it.
        self.complete_near(aspect, space, &[], 0.0, false, None, |candidate| {
            self.is_space(candidate)
        })?;
        let tolerance = tolerance()?;
        vertical_span(&subject).ok_or(SpaceError::Unavailable)?;
        let deviation = self.deviation(space)?;
        let span = self.vertical(space)?;
        let extent = self.geometry.enclosing_extent(space);
        let mut subject_area: Option<PlanArea> = None;

        let mut duplicates = Vec::new();
        for (candidate, mesh) in self.beside(extent.as_ref()) {
            if candidate == space || !self.is_space(candidate) {
                continue;
            }
            let other = triangles(mesh);
            // Coincident means each body is essentially the other: mutual
            // containment in plan AND the same vertical extent. Plan alone
            // would call a stacked space on the storey above a duplicate.
            if vertical_span(&other).is_none() {
                continue;
            }
            let other_deviation = self.deviation(candidate)?;
            let other_span = self.vertical(candidate)?;
            // Spans a deviation leaves within the match either way or not.
            let (bottom, bottom_sure) =
                within(difference(span.bottom, other_span.bottom), SPAN_MATCH_M);
            let (top, top_sure) = within(difference(span.top, other_span.top), SPAN_MATCH_M);
            if !(bottom && top) {
                continue;
            }
            let subject_area = if let Some(area) = &subject_area {
                area
            } else {
                let measured = self.footprint(space, tolerance)?;
                let band = deviation_band(&measured.polygons, deviation, None);
                subject_area.insert(measured.widened(band))
            };
            let measured = self.footprint(candidate, tolerance)?;
            let other_area =
                measured.widened(deviation_band(&measured.polygons, other_deviation, None));
            // The shared area moves by what either outline may move within
            // the other's box.
            let shared = self.shared(space, candidate, tolerance)?.widened(
                deviation_band(
                    &subject_area.polygons,
                    deviation,
                    plan_box(&other_area.polygons, other_deviation),
                ) + deviation_band(
                    &other_area.polygons,
                    other_deviation,
                    plan_box(&subject_area.polygons, deviation),
                ),
            );
            // A pair the slivers left out, or a chord deviation, could make
            // or unmake is refused, never passed.
            let mutual = match (
                contains(subject_area, &shared),
                contains(&other_area, &shared),
            ) {
                (Some(false), _) | (_, Some(false)) => false,
                (Some(true), Some(true)) if bottom_sure && top_sure => true,
                _ if deviation > 0.0 || other_deviation > 0.0 => {
                    return Err(SpaceError::Approximate(message!(
                        "whether {space} and {candidate} are one space twice is open: {known}",
                        space,
                        candidate,
                        known = known_within(&[(space, deviation), (candidate, other_deviation)])
                    )));
                }
                _ => return Err(SpaceError::Refused(SLIVERS_COULD_DECIDE)),
            };
            if mutual {
                duplicates.push(candidate.clone());
            }
        }
        Ok(duplicates)
    }

    fn measure_clear_height(&self, space: &ObjectId) -> Result<ClearHeightEvidence, SpaceError> {
        // Measured from the space's own body: no other object changes it.
        let room = self.room(space)?;
        let subject = match room {
            Some((mesh, _)) => triangles(mesh),
            None => self.subject(SpaceAspect::ClearHeight, space)?,
        };
        let (floor, ceiling) = vertical_span(&subject).ok_or(SpaceError::Unavailable)?;
        let deviation = match room {
            Some((_, deviation)) => deviation,
            None => self.deviation(space)?,
        };
        if deviation == 0.0 {
            return ClearHeightEvidence::try_new(
                space.clone(),
                (ceiling - floor).max(0.0),
                Evidence::exact(space.source.clone(), "axiolid:space"),
            );
        }
        // A tessellated space's floor and ceiling each lie within its
        // vertical bounds, so its height lies between the nearest and the
        // farthest they allow (#305).
        let (least, greatest) = if room.is_some() {
            let height = ceiling - floor;
            (height - 2.0 * deviation, height + 2.0 * deviation)
        } else {
            let span = self.vertical(space)?;
            (span.top.0 - span.bottom.1, span.top.1 - span.bottom.0)
        };
        ClearHeightEvidence::try_bracketed(
            space.clone(),
            least.max(0.0),
            greatest.max(0.0),
            Evidence::exact(
                space.source.clone(),
                locator!(
                    "axiolid:space{within_deviation}",
                    within_deviation = within_deviation(&[(space.clone(), deviation)])
                ),
            ),
        )
    }

    fn measure_floor_area_by_height(
        &self,
        space: &ObjectId,
        band: &HeightBand,
    ) -> Result<FloorAreaByHeight, SpaceError> {
        // Measured from the space's own body: no other object changes it.
        if self.geometry.is_unmeasured(space) {
            return Err(SpaceError::unmeasured(
                SpaceAspect::FloorAreaByHeight,
                vec![space.clone()],
            ));
        }
        let (mesh, deviation) = match self.room(space)? {
            Some(room) => room,
            None => (
                self.geometry.mesh(space).ok_or(SpaceError::Unavailable)?,
                self.deviation(space)?,
            ),
        };
        let bounds = by_height::measure(mesh, deviation, band)?;
        let known = if deviation > 0.0 {
            within_deviation(&[(space.clone(), deviation)])
        } else {
            String::new()
        };
        FloorAreaByHeight::try_new(
            space.clone(),
            bounds,
            Evidence::exact(
                space.source.clone(),
                locator!("axiolid:space:floor-area-by-height{known}", known),
            ),
        )
    }

    fn measure_boundary_gaps(
        &self,
        space: &ObjectId,
        request: &BoundaryRequest,
    ) -> Result<Vec<axioval_engine::BoundaryGap>, SpaceError> {
        let aspect = SpaceAspect::BoundaryGaps;
        let subject = self.subject(aspect, space)?;
        // Coverage is judged in plan alone, so an element on another storey
        // may cover the boundary too.
        self.complete_near(
            aspect,
            space,
            request.elements().unwrap_or_default(),
            0.0,
            true,
            None,
            |candidate| self.bounds(request.elements(), candidate),
        )?;
        // A tessellated space's boundary is chords: its gaps' lengths are
        // not the true ones.
        let deviation = self.deviation(space)?;
        if deviation > 0.0 {
            return Err(SpaceError::Approximate(message!(
                "the boundary of {space} has no exact length: {known}",
                space,
                known = known_within(&[(space, deviation)])
            )));
        }
        let tolerance = tolerance()?;
        // Only a body whose box comes this near the space in plan stands on
        // its boundary; none farther off is read (#549).
        let extent = self.geometry.enclosing_extent(space).map(|(min, max)| {
            (
                min.map(|v| v - BOUND_MARGIN_M),
                max.map(|v| v + BOUND_MARGIN_M),
            )
        });
        let mut bounding = Vec::new();
        for (candidate, mesh) in self.beside(extent.as_ref()) {
            if candidate == space || !self.bounds(request.elements(), candidate) {
                continue;
            }
            // A boundary point covers or misses a tessellated body surely
            // only farther than its deviation from its outline.
            let deviation = self.deviation(candidate)?;
            let curved = if deviation > 0.0 {
                let outline = self.footprint(candidate, tolerance)?.polygons.clone();
                Some((outline, deviation))
            } else {
                None
            };
            bounding.push(Bounding {
                object: candidate,
                body: triangles(mesh),
                curved,
            });
        }
        // Unioning the triangle soup collapses interior edges, leaving the
        // real perimeter: the shared edge between two triangles of one slab is
        // not boundary, and walking it as such would report phantom gaps.
        let rings = boundary_rings(&subject, tolerance).ok_or(SpaceError::Unavailable)?;

        let mut gaps = Vec::new();
        for ring in &rings {
            let mut uncovered_run = 0.0;
            let mut covering: Vec<ObjectId> = Vec::new();
            for (a, b) in ring_segments(ring) {
                let length = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
                let midpoint = Point2::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y));
                let coverer = covering_element(space, &bounding, midpoint)?;
                match coverer {
                    Some(element) => {
                        // A covered segment closes the current run. The gap
                        // carries the elements bounding it, so a reviewer can
                        // open the walls the uncovered stretch runs between.
                        if uncovered_run > 0.0 {
                            if !covering.contains(&element) {
                                covering.push(element);
                            }
                            gaps.push(axioval_engine::BoundaryGap::try_new(
                                uncovered_run,
                                std::mem::take(&mut covering),
                            )?);
                            uncovered_run = 0.0;
                        } else if !covering.contains(&element) {
                            // Remember the element preceding a future run.
                            covering.clear();
                            covering.push(element);
                        }
                    }
                    None => uncovered_run += length,
                }
            }
            if uncovered_run > 0.0 {
                gaps.push(axioval_engine::BoundaryGap::try_new(
                    uncovered_run,
                    covering,
                )?);
            }
        }
        Ok(gaps)
    }

    #[allow(clippy::too_many_lines)]
    fn measure_overlaps(
        &self,
        space: &ObjectId,
        request: &OverlapRequest,
    ) -> Result<Vec<SpaceOverlap>, SpaceError> {
        let width = request.contact_width_metres();
        if !(width.is_finite() && width >= 0.0) {
            return Err(SpaceError::InvalidQuantity);
        }
        let requested = request.elements();
        let aspect = SpaceAspect::Overlaps;
        let subject = self.subject(aspect, space)?;
        let chosen = |candidate: &ObjectId| {
            requested.is_none_or(|elements| elements.binary_search(candidate).is_ok())
        };
        // An overlap needs shared plan area and shared height.
        self.complete_near(
            aspect,
            space,
            requested.unwrap_or_default(),
            0.0,
            false,
            None,
            chosen,
        )?;
        let tolerance = tolerance()?;
        let subject_span = vertical_span(&subject).ok_or(SpaceError::Unavailable)?;
        let deviation = self.deviation(space)?;
        let span = self.vertical(space)?;
        let extent = self.geometry.enclosing_extent(space);
        let mut subject_area = None;
        // The subject's own outline, for the band of a tessellated pair.
        let mut subject_outline: Option<Arc<PlanArea>> = None;

        let mut overlaps = Vec::new();
        for (candidate, mesh) in self.beside(extent.as_ref()) {
            if candidate == space || !chosen(candidate) {
                continue;
            }
            let other = triangles(mesh);
            let Some(other_span) = vertical_span(&other) else {
                continue;
            };
            // Bodies on different storeys share plan area without touching:
            // the vertical overlap is what makes it a real intersection.
            let other_deviation = self.deviation(candidate)?;
            if deviation > 0.0 || other_deviation > 0.0 {
                // A tessellated pair is apart where no reading of their
                // bounds overlaps, in height or in plan (#305).
                let other_bounds = self.vertical(candidate)?;
                let high =
                    span.top.1.min(other_bounds.top.1) - span.bottom.0.max(other_bounds.bottom.0);
                if high <= 0.0 {
                    continue;
                }
                let low =
                    span.top.0.min(other_bounds.top.0) - span.bottom.1.max(other_bounds.bottom.1);
                let clearance = clearance(&span, &other_bounds);
                let touches = high <= width && clearance.1 <= width;
                let shared = self.shared(space, candidate, tolerance)?;
                let outline = match &subject_outline {
                    Some(outline) => outline,
                    None => subject_outline.insert(self.footprint(space, tolerance)?),
                };
                let other_outline = self.footprint(candidate, tolerance)?;
                let band = deviation_band(
                    &outline.polygons,
                    deviation,
                    plan_box(&other_outline.polygons, other_deviation),
                ) + deviation_band(
                    &other_outline.polygons,
                    other_deviation,
                    plan_box(&outline.polygons, deviation),
                );
                if shared.upper + band <= AREA_EPSILON_M2 {
                    continue;
                }
                // Every bound of the overlap holds whatever true bodies lie
                // within the deviations, and so does what they decide (#564).
                let own_area = outline.widened(deviation_band(&outline.polygons, deviation, None));
                let other_area = other_outline.widened(deviation_band(
                    &other_outline.polygons,
                    other_deviation,
                    None,
                ));
                let mut widened = shared.widened(band);
                let apart = deviation + other_deviation + 4.0 * tolerance.linear();
                let class = if holds(&other_outline.polygons, &outline.polygons, apart) {
                    Some(Containment::SubjectInsideOther)
                } else if holds(&outline.polygons, &other_outline.polygons, apart) {
                    Some(Containment::OtherInsideSubject)
                } else {
                    containment(&own_area, &other_area, &widened)
                };
                let mut depth = None;
                if class.is_none_or(|class| class == Containment::Partial)
                    && !touches
                    && widened.upper >= OVERLAP_AREA_EPSILON_M2
                {
                    depth = depth_within(
                        (&subject, &other),
                        (shared, band),
                        width,
                        deviation.max(other_deviation),
                        tolerance,
                    )?;
                    // A region holding the disc is no smaller than it.
                    if depth.is_some_and(|depth| depth.deeper()) {
                        let disc = 0.25 * std::f64::consts::PI * width * width;
                        widened.lower = widened.lower.max(disc * (1.0 - 8.0 * f64::EPSILON));
                    }
                }
                let overlap = SpaceOverlap::try_new(
                    candidate.clone(),
                    self.is_space(candidate),
                    (widened.lower, widened.upper),
                    high,
                    // Where a deviation leaves open whether one holds the
                    // other, what is read holds either way.
                    class.unwrap_or(Containment::Partial),
                    depth,
                )?
                .with_height_bounds(low.max(0.0), high)?
                .with_clearance(clearance.0, clearance.1)?;
                let reading = match overlap.reading(width) {
                    // Little area or depth is contact only where neither
                    // holds the other.
                    OverlapReading::Contact if class.is_none() && !touches => {
                        OverlapReading::Undecided
                    }
                    reading => reading,
                };
                match reading {
                    OverlapReading::Undecided => {
                        return Err(SpaceError::Approximate(message!(
                            "whether {space} and {candidate} overlap or only touch is open: {known}",
                            space,
                            candidate,
                            known =
                                known_within(&[(space, deviation), (candidate, other_deviation)])
                        )));
                    }
                    OverlapReading::Contact if widened.lower <= AREA_EPSILON_M2 => {}
                    _ => overlaps.push(overlap),
                }
                continue;
            }
            let height = overlapping_height(subject_span, other_span);
            if height <= 0.0 {
                continue;
            }
            let shared = self.shared(space, candidate, tolerance)?;
            if shared.upper <= AREA_EPSILON_M2 {
                continue;
            }
            let subject_area = match &subject_area {
                Some(area) => area,
                None => subject_area.insert(self.footprint(space, tolerance)?),
            };
            let class = containment(
                subject_area,
                &*self.footprint(candidate, tolerance)?,
                &shared,
            )
            .ok_or(SpaceError::Refused(SLIVERS_COULD_DECIDE))?;
            // Only a partial overlap higher than the tolerance, or clear of
            // floor and ceiling, and over more than dust has a depth to read;
            // the rest read by height or area.
            let exactly = |(low, high)| VerticalBounds {
                bottom: (low, low),
                top: (high, high),
            };
            let clearance = clearance(&exactly(subject_span), &exactly(other_span));
            let depth = (class == Containment::Partial
                && (height > width || clearance.1 > width)
                && shared.upper >= OVERLAP_AREA_EPSILON_M2)
                .then(|| plan_depth(&subject, &other, shared, width, tolerance))
                .transpose()?;
            // Every reading of the overlap must hold at both ends of what
            // the slivers allow, so it is read at the request's width.
            let overlap = SpaceOverlap::try_new(
                candidate.clone(),
                self.is_space(candidate),
                (shared.lower, shared.upper),
                height,
                class,
                depth,
            )?
            .with_clearance(clearance.0, clearance.1)?;
            match (overlap.reading(width), shared.lower <= AREA_EPSILON_M2) {
                (OverlapReading::Undecided, _) | (OverlapReading::Intersection, true) => {
                    return Err(SpaceError::Refused(SLIVERS_COULD_DECIDE));
                }
                // Dust, and never an intersection: nothing reads it.
                (OverlapReading::Contact, true) => continue,
                _ => {}
            }
            if shared.upper - shared.lower > snapping_area(&subject_area.polygons) {
                return Err(SpaceError::Refused(SLIVERS_EXCEED_ROUNDING));
            }
            overlaps.push(overlap);
        }
        Ok(overlaps)
    }

    #[allow(clippy::too_many_lines)]
    fn measure_cap_coverage(
        &self,
        space: &ObjectId,
        request: &CapRequest,
    ) -> Result<CapCoverage, SpaceError> {
        let cap = request.cap();
        let aspect = SpaceAspect::CapCoverage(cap);
        let subject = self.subject(aspect, space)?;
        // A cap element meets the space's cap plane and its plan footprint.
        self.complete_near(
            aspect,
            space,
            request.elements().unwrap_or_default(),
            CAP_PLANE_TOLERANCE_M,
            false,
            Some(cap),
            |candidate| self.caps(request, candidate),
        )?;
        let tolerance = tolerance()?;
        let whole = self.footprint(space, tolerance)?;
        // A footprint measured empty is an incoherent quantity; one only the
        // slivers left out could give area is not measured at all.
        if whole.lower <= 0.0 && whole.uncertain() {
            return Err(SpaceError::Refused(SLIVERS_COULD_DECIDE));
        }
        let (floor, ceiling) = vertical_span(&subject).ok_or(SpaceError::Unavailable)?;
        let extent = self.geometry.enclosing_extent(space);
        let deviation = self.deviation(space)?;
        let span = self.vertical(space)?;
        // Where the cap's plane may lie.
        let plane = match cap {
            Cap::Top => span.top,
            Cap::Bottom => span.bottom,
        };
        // Tessellated cap elements and those a deviation may or may not put
        // at the plane, bracketed: the sure cover and the possible one, and
        // the bands their outlines may move within the space's box.
        let mut bracketed = deviation > 0.0;
        let (mut sure, mut sure_band) = (Vec::new(), 0.0);
        let (mut possible, mut possible_band) = (Vec::new(), 0.0);

        let mut covering = Vec::new();
        let mut cover = Vec::new();
        for (candidate, mesh) in self.beside(extent.as_ref()) {
            // Only cap elements cap a space; a wall crossing the ceiling
            // plane is not a cap. The space never caps itself.
            if candidate == space || !self.caps(request, candidate) {
                continue;
            }
            let other = triangles(mesh);
            let Some((low, high)) = vertical_span(&other) else {
                continue;
            };
            let other_deviation = self.deviation(candidate)?;
            if deviation > 0.0 || other_deviation > 0.0 {
                // The element sits at the plane surely, possibly or not,
                // whichever reading of both bodies' bounds is true.
                let bounds = self.vertical(candidate)?;
                let reaches = |from: f64, to: f64, bottom: f64, top: f64| {
                    from >= bottom - CAP_PLANE_TOLERANCE_M && to <= top + CAP_PLANE_TOLERANCE_M
                };
                let may = reaches(plane.1, plane.0, bounds.bottom.0, bounds.top.1);
                let must = reaches(plane.0, plane.1, bounds.bottom.1, bounds.top.0);
                if !may {
                    continue;
                }
                let shared = self.shared(space, candidate, tolerance)?;
                let outline = self.footprint(candidate, tolerance)?;
                let band = deviation_band(
                    &outline.polygons,
                    other_deviation,
                    plan_box(&whole.polygons, deviation),
                );
                if shared.upper + band <= AREA_EPSILON_M2 {
                    continue;
                }
                bracketed = true;
                if must {
                    if shared.lower - band > AREA_EPSILON_M2 {
                        covering.push(candidate.clone());
                    }
                    sure.extend(other.iter().copied());
                    sure_band += band;
                }
                possible.extend(other.iter().copied());
                possible_band += band;
                continue;
            }
            // The element must actually sit at the cap it is claimed to cover.
            let plane = match cap {
                Cap::Top => ceiling,
                Cap::Bottom => floor,
            };
            if plane < low - CAP_PLANE_TOLERANCE_M || plane > high + CAP_PLANE_TOLERANCE_M {
                continue;
            }
            let shared = self.shared(space, candidate, tolerance)?;
            if shared.upper <= AREA_EPSILON_M2 {
                continue;
            }
            // An element the slivers alone could make cover counts towards
            // the covered area, which bounds it either way; it is cited only
            // where it surely covers more than dust.
            if shared.lower > AREA_EPSILON_M2 {
                covering.push(candidate.clone());
            }
            sure.extend(other.iter().copied());
            possible.extend(other.iter().copied());
            cover.extend(other);
        }
        if bracketed {
            // Every area an interval the true one lies in (#305): the
            // space's outline may move by its deviation, each tessellated
            // element's within the space's box by its own.
            let own = deviation_band(&whole.polygons, deviation, None);
            let whole = (whole.lower - own, whole.upper + own);
            if whole.0 <= 0.0 {
                return Err(SpaceError::Approximate(message!(
                    "whether {space} has any plan area is open: {known}",
                    space,
                    known = known_within(&[(space, deviation)])
                )));
            }
            let upper = if possible.is_empty() {
                0.0
            } else {
                shared_area(&subject, &possible, tolerance)?.upper + possible_band + own
            };
            let lower = if sure.is_empty() {
                0.0
            } else {
                (shared_area(&subject, &sure, tolerance)?.lower - sure_band - own).max(0.0)
            };
            let upper = upper.min(whole.1);
            return CapCoverage::try_bracketed(whole, (lower.min(upper), upper), covering);
        }

        // The cover is one footprint under the non-zero rule: two slabs
        // meeting over the space count their shared edge once, never twice.
        let covered = shared_area(&subject, &cover, tolerance)?;
        let rounding = snapping_area(&whole.polygons);
        if whole.upper - whole.lower > rounding || covered.upper - covered.lower > rounding {
            return Err(SpaceError::Refused(SLIVERS_EXCEED_ROUNDING));
        }
        let covered = within_rounding(whole.lower, covered.lower, rounding);
        CapCoverage::try_new(whole.lower, covered, covering)
    }

    fn measure_unallocated_regions(&self) -> Result<Vec<UnallocatedRegion>, SpaceError> {
        self.complete(SpaceAspect::UnallocatedRegions)?;
        let tolerance = tolerance()?;
        // Regions are cut from every storey-assigned body, so any tessellated
        // one (a curved body, or a face warped off its plane) moves their
        // boundaries; a region's area is a point, so it is refused by name.
        if self
            .storeys
            .keys()
            .any(|object| self.geometry.is_tessellated(object))
        {
            return Err(SpaceError::Refused(TESSELLATED_REGIONS));
        }
        let mut per_storey: BTreeMap<ObjectId, StoreyBodies> = BTreeMap::new();
        for (object, storey) in self.storeys.iter() {
            let Some(mesh) = self.geometry.mesh(object) else {
                continue;
            };
            let entry = per_storey.entry(storey.clone()).or_default();
            let body = triangles(mesh);
            if self.is_space(object) {
                entry.spaces.extend(body);
            } else {
                entry.floor.extend(body);
            }
        }

        let mut regions = Vec::new();
        for (storey, bodies) in per_storey {
            if bodies.floor.is_empty() {
                continue;
            }
            // Each polygon of the floor less the spaces is one connected
            // region: judged apart, a hole is not hidden among small shafts.
            let floor =
                footprint_polygons(&bodies.floor, tolerance).ok_or(SpaceError::Unavailable)?;
            let spaces =
                footprint_polygons(&bodies.spaces, tolerance).ok_or(SpaceError::Unavailable)?;
            // The storey's gross floor area, each region's share of it.
            let gross: f64 = floor.iter().map(polygon_area).sum();
            let left = if spaces.is_empty() || floor.is_empty() {
                floor
            } else {
                plan_overlay(
                    &OverlayInput {
                        frame: plan_frame(),
                        polygons: floor,
                    },
                    &OverlayInput {
                        frame: plan_frame(),
                        polygons: spaces,
                    },
                    OverlayOperation::Difference,
                    FillRule::NonZero,
                    tolerance,
                )
                .map_err(|error| refused(&error))?
                .polygons
            };
            for region in left {
                let area = polygon_area(&region);
                if area <= AREA_EPSILON_M2 {
                    continue;
                }
                regions.push(
                    UnallocatedRegion::try_new(storey.clone(), area, self.surrounding(&region))?
                        .with_floor_area(gross)?,
                );
            }
        }
        Ok(regions)
    }

    /// Counts the declared roles, measured or not: an unmeasured slab is
    /// still a slab, and no body is read.
    fn measure_support_counts(&self) -> Result<SupportCounts, SpaceError> {
        revision::note_aspect(DECLARED);
        let mut slabs = 0usize;
        let mut roofs = 0usize;
        for role in self.roles.values() {
            match role {
                Role::Slab => slabs += 1,
                Role::Roof => roofs += 1,
                Role::Space => {}
            }
        }
        Ok(SupportCounts::new(
            slabs,
            roofs,
            self.buildings.iter().cloned().collect(),
        ))
    }

    fn evidence(&self) -> Evidence {
        Evidence::exact(self.source.clone(), "axiolid:space")
    }
}

impl AxiolidSpaceService {
    /// Whether `candidate` may cover a space boundary: one of `elements` when
    /// a request names them, otherwise any body that is not a space.
    fn bounds(&self, elements: Option<&[ObjectId]>, candidate: &ObjectId) -> bool {
        match elements {
            Some(elements) => elements.binary_search(candidate).is_ok(),
            None => !self.is_space(candidate),
        }
    }
}

/// A body near a space in plan that may cover a stretch of its boundary.
struct Bounding<'s> {
    object: &'s ObjectId,
    body: Vec<Triangle>,
    /// A tessellated body's outline and deviation.
    curved: Option<(Vec<Polygon>, f64)>,
}

/// The first of `bounding` covering a point on the space boundary, if any.
///
/// "Covered" means a bounding object other than the space itself has plan
/// footprint at that point: a wall standing on the boundary covers it, and
/// an unbounded stretch has nothing there. Its distance from the
/// footprint decides ([`stands_on`]); a point too near that to tell, with
/// no other body covering it, is refused. A tessellated body covers it
/// surely when the point lies inside its outline farther than its
/// deviation, and misses it surely farther than that from its footprint;
/// between, the point is refused too (#305).
fn covering_element(
    space: &ObjectId,
    bounding: &[Bounding<'_>],
    point: Point2,
) -> Result<Option<ObjectId>, SpaceError> {
    let mut undecided = Vec::new();
    for Bounding {
        object,
        body,
        curved,
    } in bounding
    {
        let covers = match curved {
            Some((outline, deviation)) => {
                if inside(outline, point) && outline_distance(outline, point) > *deviation {
                    Some(true)
                } else {
                    stands_on(body, point, *deviation).filter(|stands| !stands)
                }
            }
            None => stands_on(body, point, 0.0),
        };
        match covers {
            Some(true) => return Ok(Some((*object).clone())),
            Some(false) => {}
            None => undecided.push((
                *object,
                curved.as_ref().map_or(0.0, |(_, deviation)| *deviation),
            )),
        }
    }
    if !undecided.is_empty() {
        let known = known_within(&undecided);
        return Err(SpaceError::Approximate(if known.is_empty() {
            message!(
                "whether {candidate} stands on a point of the boundary of {space} is open within rounding",
                candidate = undecided[0].0,
                space
            )
        } else {
            message!(
                "whether an element stands on a point of the boundary of {space} is open: {known}",
                space,
                known
            )
        }));
    }
    Ok(None)
}

impl AxiolidSpaceService {
    /// The bodies whose footprint may meet `region`'s boundary: the floor it
    /// lies in, and the spaces and elements around it. Sampled at every
    /// vertex and edge midpoint of its rings, so a reviewer can open what
    /// encloses the unallocated area.
    fn surrounding(&self, region: &Polygon) -> Vec<ObjectId> {
        let samples: Vec<Point2> = std::iter::once(&region.outer)
            .chain(&region.holes)
            .flat_map(ring_segments)
            .flat_map(|(a, b)| {
                [
                    a,
                    Point2::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y)),
                ]
            })
            .collect();
        self.geometry
            .objects()
            .filter(|(_, mesh)| {
                let body = triangles(mesh);
                samples
                    .iter()
                    .any(|point| stands_on(&body, *point, 0.0) != Some(false))
            })
            .map(|(object, _)| object.clone())
            .collect()
    }
}

/// The distance from `point` to the nearest outline edge of `polygons`.
fn outline_distance(polygons: &[Polygon], point: Point2) -> f64 {
    polygons
        .iter()
        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
        .flat_map(ring_segments)
        .map(|(a, b)| segment_distance(a, b, point))
        .fold(f64::INFINITY, f64::min)
}

/// The distance from `point` to the segment from `a` to `b`.
fn segment_distance(a: Point2, b: Point2, point: Point2) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((point.x - a.x) * dx + (point.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (point.x - a.x - t * dx).hypot(point.y - a.y - t * dy)
}

/// Whether `point` lies in one of `polygons`, holes excluded.
fn inside(polygons: &[Polygon], point: Point2) -> bool {
    polygons.iter().any(|polygon| {
        in_ring(&polygon.outer, point) && !polygon.holes.iter().any(|hole| in_ring(hole, point))
    })
}

/// Whether a plan point stands on a triangle set's projected footprint, its
/// edge included and `deviation` allowed for, or `None` where the
/// coordinates' rounding could decide it.
///
/// An upright face projects to a segment and holds the points on it alone,
/// not those in line with it (#559).
fn stands_on(triangles: &[Triangle], point: Point2, deviation: f64) -> Option<bool> {
    let distance = footprint_distance(triangles, point);
    let rounding = plan_rounding(triangles, point);
    let reach = deviation + ON_FOOTPRINT_M + 2.0 * rounding;
    if distance + rounding <= reach {
        Some(true)
    } else if distance - rounding > reach {
        Some(false)
    } else {
        None
    }
}

/// What placing, halving and subtracting plan coordinates of this size may
/// move a distance between them by.
fn plan_rounding(triangles: &[Triangle], point: Point2) -> f64 {
    let largest = triangles
        .iter()
        .flatten()
        .flat_map(|corner| [corner.x, corner.y])
        .chain([point.x, point.y])
        .fold(0.0, |largest: f64, value| largest.max(value.abs()));
    16.0 * f64::EPSILON * largest
}

/// The distance from a plan point to a triangle set's projected footprint,
/// zero inside it.
fn footprint_distance(triangles: &[Triangle], point: Point2) -> f64 {
    let mut nearest = f64::INFINITY;
    for triangle in triangles {
        let [a, b, c] = triangle.map(|corner| Point2::new(corner.x, corner.y));
        // No point of the triangle is nearer than its box.
        let beyond = |p: f64, q: f64, r: f64, at: f64| {
            (p.min(q).min(r) - at).max(at - p.max(q).max(r)).max(0.0)
        };
        if beyond(a.x, b.x, c.x, point.x).hypot(beyond(a.y, b.y, c.y, point.y)) >= nearest {
            continue;
        }
        let sides = [(a, b), (b, c), (c, a)].map(|(from, to)| side(from, to, point));
        if sides.iter().all(|side| *side == Some(true))
            || sides.iter().all(|side| *side == Some(false))
        {
            return 0.0;
        }
        for (from, to) in [(a, b), (b, c), (c, a)] {
            nearest = nearest.min(segment_distance(from, to, point));
        }
    }
    nearest
}

/// Whether `point` lies left of the line from `from` to `to`, or `None`
/// within rounding of it: there it is no farther from the line, nor inside a
/// triangle from its edge, than that rounding.
fn side(from: Point2, to: Point2, point: Point2) -> Option<bool> {
    let left = (to.x - from.x) * (point.y - from.y);
    let right = (to.y - from.y) * (point.x - from.x);
    let rounding = 4.0 * f64::EPSILON * (left.abs() + right.abs());
    let turn = left - right;
    (turn.abs() > rounding).then_some(turn > 0.0)
}

/// The audit tolerance every measurement here shares.
fn tolerance() -> Result<axiolid_core::Tolerance, SpaceError> {
    axiolid_core::Tolerance::new(1.0e-9, 1.0e-9).map_err(|_| SpaceError::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(lower: f64, upper: f64) -> PlanArea {
        PlanArea {
            lower,
            upper,
            polygons: Vec::new(),
        }
    }

    fn shared(lower: f64, upper: f64) -> SharedArea {
        SharedArea { lower, upper }
    }

    /// An upright face projects to a segment: only the points on it stand on
    /// the face, wherever it lies and however it is turned (#559).
    #[test]
    fn a_point_in_line_with_an_upright_face_does_not_stand_on_it() {
        for degrees in 0..360_u32 {
            let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
            for origin in [0.0, 1.0e3, 5.6e6] {
                let at = |along: f64, z: f64| {
                    axiolid_core::Point3::new(origin + along * cos, origin + along * sin, z)
                };
                let plan = |along: f64| Point2::new(at(along, 0.0).x, at(along, 0.0).y);
                let face = [
                    [at(0.0, 0.0), at(1.0, 0.0), at(0.0, 3.0)],
                    [at(1.0, 0.0), at(1.0, 3.0), at(0.0, 3.0)],
                ];
                for on in [0.0, 0.25, 0.5, 1.0] {
                    assert_eq!(
                        stands_on(&face, plan(on), 0.0),
                        Some(true),
                        "{degrees} {on}"
                    );
                }
                for off in [-50.0, -1.0, -1.0e-3, 1.001, 2.0, 50.0] {
                    assert_eq!(
                        stands_on(&face, plan(off), 0.0),
                        Some(false),
                        "{degrees} {off}"
                    );
                }
            }
        }
    }

    /// A point on a floor's inside, edge or corner stands on it, one beyond
    /// the reach does not, and between the two rounding leaves it open.
    #[test]
    fn a_point_near_the_edge_is_decided_by_bounds() {
        let p = |x, y| axiolid_core::Point3::new(x, y, 0.0);
        let floor = [
            [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0)],
            [p(0.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)],
        ];
        for (x, y) in [
            (1.0, 1.0),
            (2.0, 2.0),
            (0.0, 2.0),
            (4.0, 4.0),
            (-1.0e-15, 2.0),
        ] {
            assert_eq!(stands_on(&floor, Point2::new(x, y), 0.0), Some(true));
        }
        assert_eq!(
            stands_on(&floor, Point2::new(-1.0e-8, 2.0), 0.0),
            Some(false)
        );
        assert_eq!(
            stands_on(&floor, Point2::new(-1.0e-8, 2.0), 1.0e-6),
            Some(true)
        );
        let edge = ON_FOOTPRINT_M + 2.0 * plan_rounding(&floor, Point2::new(0.0, 2.0));
        assert_eq!(stands_on(&floor, Point2::new(-edge, 2.0), 0.0), None);
    }

    /// Containment is decided only where every area the slivers allow
    /// agrees; between, it is undecided, so a duplicate is refused rather
    /// than passed.
    #[test]
    fn slivers_that_could_tip_containment_leave_it_undecided() {
        let whole = area(16.0, 16.0);
        assert_eq!(contains(&whole, &shared(16.0, 16.0)), Some(true));
        assert_eq!(contains(&whole, &shared(8.0, 8.0)), Some(false));
        // The slivers could lift the shared area over the ratio.
        assert_eq!(contains(&whole, &shared(15.9, 16.0)), None);
        // Or the whole beyond it.
        assert_eq!(contains(&area(15.99, 16.1), &shared(15.99, 15.99)), None);
        // An area only the slivers give is no footprint to contain.
        assert_eq!(contains(&area(0.0, 1e-9), &shared(0.0, 1e-9)), None);
        assert_eq!(contains(&area(0.0, 0.0), &shared(0.0, 0.0)), Some(false));
        assert_eq!(
            containment(&whole, &area(32.0, 32.0), &shared(15.9, 16.0)),
            None
        );
        assert_eq!(
            containment(&whole, &area(32.0, 32.0), &shared(4.0, 4.0)),
            Some(Containment::Partial)
        );
    }

    /// A cap covered over all its area may measure a hair above it from the
    /// overlay's snapping; within that rounding it is the whole area, and
    /// beyond it the incoherence is left for the evidence to reject.
    #[test]
    fn a_covered_area_past_the_whole_by_rounding_is_the_whole() {
        // As measured on a real space, the cover's arrangement snapped apart.
        let (whole, covered) = (0.499_999_999_759_893_4, 0.499_999_999_885_403_67);
        assert!(CapCoverage::try_new(whole, covered, Vec::new()).is_err());
        let kept = within_rounding(whole, covered, 1e-7);
        assert!((kept - whole).abs() < f64::MIN_POSITIVE);
        assert!(CapCoverage::try_new(whole, kept, Vec::new()).is_ok());
        assert!((within_rounding(whole, 0.25, 1e-7) - 0.25).abs() < f64::MIN_POSITIVE);
        assert!((within_rounding(whole, 0.6, 1e-7) - 0.6).abs() < f64::MIN_POSITIVE);
    }

    /// A refusal names the overlay and its error, never the bare
    /// "unavailable" a missing body gives.
    #[test]
    fn an_overlay_refusal_names_the_overlays_error() {
        let message = refused(&PlanarRefusal::Overlay(
            axiolid_overlay::OverlayError::SelfIntersection,
        ))
        .to_string();
        assert!(message.contains("plan overlay"), "{message}");
        assert!(message.contains("SelfIntersection"), "{message}");
        assert_ne!(
            refused(&PlanarRefusal::Overlay(
                axiolid_overlay::OverlayError::RepeatedVertex,
            )),
            SpaceError::Unavailable
        );
        let message = SpaceError::Refused(SLIVERS_COULD_DECIDE).to_string();
        assert!(message.contains("RepeatedVertex"), "{message}");
    }
}
