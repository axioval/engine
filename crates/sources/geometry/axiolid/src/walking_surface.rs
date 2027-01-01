//! Stair flights, ramps and headroom from registered meshes.
//!
//! ADR 0004: this module measures positions; whether a riser is too high or
//! a ramp too steep is a rule's decision.
//!
//! Only a closed, outward-facing mesh is measured, since whether a face
//! looks up is read from its winding.
//!
//! - **Flights** are measured from the planes plane detection finds
//!   (axiolid/kernel#131; see `flight.rs`): treads are the level planes
//!   facing up, the walking direction of a straight flight and the walking
//!   line of a turning one are derived from the treads, never the
//!   placement, since a source's placement axes say nothing about which way
//!   a flight climbs. A tread's centre lying off the line from the lowest
//!   tread's centre to the highest's by more than [`STRAIGHT_TOLERANCE`]
//!   (plus twice a tessellation's chord deviation) makes the flight a
//!   turning one. A tessellated flight is measured as intervals widened by
//!   its chord deviation, never exactly.
//! - A flight in **one piece** starts its first riser at its lowest point.
//!   One in several pieces (separate treads on stringers) does not carry the
//!   floor it starts from: it is walked on the level faces the `separate`
//!   module tells from the edges of stringers and rails, from the slab or
//!   space floor under its lowest tread, or its storey's elevation, which
//!   the host states ([`AxiolidWalkingSurfaceService::with_slab`]).
//! - A ramp's **runs** are the connected sets of upward-facing sloped faces
//!   flatter than 45°; each must be planar within [`PLANAR_TOLERANCE`], and
//!   its direction is its plane's steepest ascent. Horizontal faces between
//!   runs are landings, not runs.
//! - **Headroom** is the least vertical distance from a walking face to a
//!   requested obstacle's faces directly above it, over the plan region they
//!   share. It is computed in floating point and widened by a numerical
//!   margin, so it is never exact. An obstacle whose faces over the walking
//!   surface lie both below and above it crosses the surface and is refused.
//! - **Widths** are stated only for a tread or run that fills a rectangle
//!   along its walking direction: every edge on the boundary of its faces
//!   lies on a side of the rectangle its positions span, and its plan area
//!   is that rectangle's. Anything else has no measured width.
//! - A **landing** is the connected set of upward level faces of one
//!   requested candidate (or of a ramp itself, never of a flight) at the
//!   elevation of the end, reaching into the plan strip between the end's
//!   walking surface and the end of its body, grown by [`LANDING_REACH`],
//!   across the end's width. Several such surfaces are refused, since their
//!   union is not measured; one that fills a rectangle along the leaving
//!   direction is measured, any other only found. A turning flight's end is
//!   placed along its end tread's own direction, square to its nosing; an
//!   end on a winder is refused.
//! - **Handrails** are the requested rails running along a flight's nosing
//!   line or a run's surface, parallel to it in plan, a turning flight's
//!   part by part (the `handrail` module).
//! - The **clearance below** a subject is the least height of its
//!   downward-facing faces above the downward-facing level faces (the floor)
//!   of a requested space, over the plan region they share, leaving out the
//!   region where a face of the subject lies flush on that floor: the
//!   subject rests there, and nobody stands under it.

use axioval_ir::wording::Listed as _;
use std::collections::BTreeMap;

mod arrival;
mod clear_width;
mod handrail;
mod rail_ends;
pub(crate) mod separate;

use axiolid_core::{Point3, Tolerance};
use axiolid_mesh::{TriMesh, TriangleMeshView, audit_mesh, component_count};
use axioval_engine::{
    Arrival, ClearWidthEvidence, ClearWidthRequest, ClearanceBelow, ClearanceBelowRequest,
    ElevationInterval, HIGHEST_RISER, HandrailEvidence, HandrailRequest, Headroom, HeadroomRequest,
    Landing, LandingClearWidthEvidence, LandingClearWidthRequest, LandingEvidence, LandingExtent,
    LandingRequest, MeasuredInterval, MetricDirection, RailEndsEvidence, RailEndsRequest,
    SlopedRun, SlopedSurface, TreadFlight, TreadFlightRequest, WalkingEnd, WalkingLine,
    WalkingSurfaceError, WalkingSurfaceService,
};
use axioval_ir::{Evidence, ObjectId};

use crate::content::Declared;
use crate::flight::{TreadFrame, plan_diagonal};
use crate::geometry::{AxiolidGeometry, Triangle, mesh_extent, triangles};

/// Mesh audit tolerance, as tight as the other services'.
const LINEAR_TOLERANCE: f64 = 1e-9;
const ANGULAR_TOLERANCE: f64 = 1e-9;

/// How far, in metres, a tread's centre may lie beside the line through the
/// lowest and highest treads' centres before the flight counts as turning.
pub const STRAIGHT_TOLERANCE: f64 = 1e-6;

/// How far, relative to the coordinates' magnitude, a corner of a ramp run
/// may lie off the run's plane before the run counts as warped.
pub const PLANAR_TOLERANCE: f64 = 1e-9;

/// How far, relative to the coordinates' magnitude, a face's corners may
/// differ in elevation and still be level: the rounding a placement
/// transform leaves in coordinates, a few units in the last place.
pub const LEVEL_TOLERANCE: f64 = 64.0 * f64::EPSILON;

/// Relative numerical margin on a headroom, scaled by the coordinates'
/// magnitude and the slopes of the two faces.
const HEADROOM_MARGIN: f64 = 1e-9;

/// How far, in metres, a landing may stand off the end of a flight or run
/// and still meet it: the rounding two objects' placements leave, not a
/// modelling gap.
pub const LANDING_REACH: f64 = 1e-6;

/// Half a unit in the last place of a single-precision number, relative to
/// the power of two at or below it: the most rounding to one moves a value.
const SINGLE_ROUNDING: f64 = 1.0 / 16_777_216.0;

/// The most, in metres, a corner may be taken as rounded off whatever the
/// size of its body, so that no skew anyone could see is ever rounding.
pub const MOST_ROUNDING: f64 = STRAIGHT_TOLERANCE;

/// How far a corner of a body may lie, in any direction, from where it was
/// before its coordinates were rounded to single precision about the body
/// itself (#516).
///
/// A tool keeping coordinates of magnitude `m` in single precision moves
/// each by at most `2⁻²⁴ m`, half a unit in the last place; a body modelled
/// about its own origin has none larger than its extent, taken here as the
/// diagonal `D` of its box, which no placement changes. All three
/// coordinates move a corner by at most `√3` of that, taken as two:
/// `D / 2²³`, 0.2 µm for a flight 1.5 m across. Rounding about an origin
/// far from the body moves corners farther and is not covered: such a body
/// stays as unmeasured as it was. Never more than [`MOST_ROUNDING`].
#[must_use]
pub fn coordinate_rounding<'p>(points: impl Iterator<Item = &'p Point3>) -> f64 {
    let (min, max) = points.fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(mut min, mut max), point| {
            for (axis, value) in point.to_array().into_iter().enumerate() {
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
            (min, max)
        },
    );
    let [x, y, z] = [0, 1, 2].map(|axis| (max[axis] - min[axis]).max(0.0));
    (2.0 * SINGLE_ROUNDING * x.hypot(y).hypot(z)).min(MOST_ROUNDING)
}

/// The rectangle `faces` fill along `frame`, read strictly first; else as
/// corners rounded to single precision ([`coordinate_rounding`]) along a
/// direction known only within `tilt` radians. Every side is widened by the
/// slack both leave, returned with it; zero for a strict one.
fn rounded_rectangle(
    faces: &[Triangle],
    frame: &PlanFrame,
    tilt: f64,
) -> Result<Option<(Rectangle, f64)>, WalkingSurfaceError> {
    // Its sides turn with a direction that may.
    if tilt == 0.0
        && let Some(strict) = rectangle(faces, frame, 0.0)?
    {
        return Ok(Some((strict, 0.0)));
    }
    let slack = 2.0f64.mul_add(
        coordinate_rounding(faces.iter().flatten()),
        tilt * plan_diagonal(faces.iter().flatten()),
    );
    Ok(rectangle(faces, frame, slack)?.map(|sides| (sides, slack)))
}

/// The rectangle a rail fills along `frame`, as [`rounded_rectangle`] reads it
/// or, where its ends are no straight lines in plan, up to them
/// ([`cut_rectangle`]): its sides, the slack and how deep the ends reach.
fn rail_rectangle(
    faces: &[Triangle],
    frame: &PlanFrame,
    tilt: f64,
) -> Result<Option<(Rectangle, f64, f64)>, WalkingSurfaceError> {
    if let Some((sides, slack)) = rounded_rectangle(faces, frame, tilt)? {
        return Ok(Some((sides, slack, 0.0)));
    }
    let slack = 2.0f64.mul_add(
        coordinate_rounding(faces.iter().flatten()),
        tilt * plan_diagonal(faces.iter().flatten()),
    );
    Ok(cut_rectangle(faces, frame, slack)?.map(|(sides, depth)| (sides, slack, depth)))
}

/// The `(lowest, highest)` positions of a rectangle along a direction and
/// across it.
type Rectangle = [(ElevationInterval, ElevationInterval); 2];

/// Measures stair flights, ramps and headroom over registered meshes.
#[derive(Debug)]
pub struct AxiolidWalkingSurfaceService {
    geometry: AxiolidGeometry,
    floors: Declared<separate::Floors>,
}

impl AxiolidWalkingSurfaceService {
    /// Creates a service over the supplied geometry, which may hold several
    /// sources: each measurement cites the measured object's own source.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry) -> Self {
        Self {
            geometry,
            floors: Declared::default(),
        }
    }

    /// Declares an object a slab, whose top a stair in several pieces may
    /// stand on.
    #[must_use]
    pub fn with_slab(mut self, slab: ObjectId) -> Self {
        self.floors.slabs.insert(slab);
        self
    }

    /// Declares an object a space, whose floor a stair in several pieces may
    /// stand on.
    #[must_use]
    pub fn with_space(mut self, space: ObjectId) -> Self {
        self.floors.spaces.insert(space);
        self
    }

    /// Declares an object a stair or a flight of one, which another flight
    /// may lead to.
    #[must_use]
    pub fn with_stair(mut self, stair: ObjectId) -> Self {
        self.floors.stairs.insert(stair);
        self
    }

    /// States a storey's elevation, in metres in the frame the meshes are
    /// in: the floor a flight of its source leads to where no slab or space
    /// floor lies at its top. One that is not finite states nothing.
    #[must_use]
    pub fn with_storey(mut self, storey: ObjectId, elevation: f64) -> Self {
        if elevation.is_finite() {
            self.floors.levels.insert(storey, elevation);
        }
        self
    }

    /// States the storey a stair belongs to and its elevation, in metres in
    /// the frame the meshes are in, or why that is unknown: where the first
    /// riser of a stair in several pieces starts when no slab or space
    /// floor lies under it.
    #[must_use]
    pub fn with_storey_elevation(
        mut self,
        stair: ObjectId,
        storey: ObjectId,
        elevation: Result<f64, String>,
    ) -> Self {
        let elevation = elevation.and_then(|elevation| {
            if elevation.is_finite() {
                Ok(elevation)
            } else {
                Err("it is not finite".to_owned())
            }
        });
        self.floors.storeys.insert(stair, (storey, elevation));
        self
    }

    /// The pieces of a body in several, `None` for one in one piece.
    fn separate(&self, solid: &Solid<'_>) -> Option<separate::Separate<'_>> {
        (component_count(solid.mesh) != 1)
            .then(|| separate::Separate::new(&self.geometry, &self.floors, solid))
    }

    /// The faces a stair in several pieces is walked on; `None` for a body
    /// in one piece.
    fn walked(
        &self,
        object: &ObjectId,
        solid: &Solid<'_>,
    ) -> Result<Option<Vec<Triangle>>, WalkingSurfaceError> {
        let Some(separate) = self.separate(solid) else {
            return Ok(None);
        };
        let levels = separate.levels(object, solid, level_tolerance(solid))?;
        Ok(Some(
            levels
                .iter()
                .flat_map(|(_, _, members)| members.iter().map(|index| solid.soup[*index]))
                .collect(),
        ))
    }
}

/// How a face of a closed, outward-facing body looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Facing {
    /// Upward and exactly horizontal: a tread or landing.
    Level,
    /// Upward and flatter than 45°: a walking slope.
    Sloped,
    /// Anything else: steep, vertical or facing down.
    Other,
}

/// The plan cross product of a triangle (twice its signed plan area) and a
/// bound under which its sign is not trusted.
pub(crate) fn plan_cross([a, b, c]: &Triangle) -> (f64, f64) {
    let first = (b.x - a.x) * (c.y - a.y);
    let second = (b.y - a.y) * (c.x - a.x);
    (
        first - second,
        8.0 * f64::EPSILON * (first.abs() + second.abs()),
    )
}

/// The full normal of a triangle, from its winding.
fn normal([first, second, third]: &Triangle) -> [f64; 3] {
    let cross = (*second - *first).cross(*third - *first);
    [cross.x, cross.y, cross.z]
}

/// The steepness of a face: horizontal over vertical normal component.
fn gradient(triangle: &Triangle) -> f64 {
    let [x, y, z] = normal(triangle);
    x.hypot(y) / z.abs()
}

/// Whether a face is level: its corners' elevations agree up to the
/// rounding a placement transform leaves in coordinates.
fn is_level(triangle: &Triangle) -> bool {
    let (low, high) = elevations(triangle);
    let scale = triangle.iter().fold(1.0_f64, |scale, p| {
        scale.max(p.x.abs()).max(p.y.abs()).max(p.z.abs())
    });
    high - low <= LEVEL_TOLERANCE * scale
}

/// The lowest and highest corner elevation of a face.
fn elevations(triangle: &Triangle) -> (f64, f64) {
    triangle
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
            (low.min(p.z), high.max(p.z))
        })
}

fn facing(object: &ObjectId, triangle: &Triangle) -> Result<Facing, WalkingSurfaceError> {
    let (cross, bound) = plan_cross(triangle);
    let level = is_level(triangle);
    if cross.abs() <= bound {
        if level {
            return Err(WalkingSurfaceError::Unsupported(message!(
                "a horizontal face of {object} is too small to tell whether it faces up",
                object
            )));
        }
        return Ok(Facing::Other);
    }
    if cross < 0.0 {
        return Ok(Facing::Other);
    }
    if level {
        return Ok(Facing::Level);
    }
    let steepness = gradient(triangle);
    if steepness < 1.0 - 1e-9 {
        Ok(Facing::Sloped)
    } else if steepness > 1.0 + 1e-9 {
        Ok(Facing::Other)
    } else {
        Err(WalkingSurfaceError::Unsupported(message!(
            "a face of {object} slopes at 45°, neither walkable nor steep",
            object
        )))
    }
}

/// A body this service can read faces of.
pub(crate) struct Solid<'a> {
    pub(crate) mesh: &'a TriMesh,
    pub(crate) soup: Vec<Triangle>,
    /// How far the true surface may lie from the mesh: zero for an exact
    /// mesh, the chord deviation for a tessellation.
    pub(crate) deviation: f64,
}

impl AxiolidWalkingSurfaceService {
    fn solid(&self, object: &ObjectId) -> Result<Solid<'_>, WalkingSurfaceError> {
        self.body(object, false)
    }

    /// A closed, outward-facing body; with `curved`, a tessellation of
    /// curved faces too, and the caller widens what it measures by the
    /// chord deviation.
    fn body(&self, object: &ObjectId, curved: bool) -> Result<Solid<'_>, WalkingSurfaceError> {
        solid_body(&self.geometry, object, curved)
    }
}

/// The flight of `object` walked along its centre line, measured from a
/// geometry set: as [`WalkingSurfaceService::measure_tread_flight`] does.
pub(crate) fn tread_flight(
    geometry: &AxiolidGeometry,
    object: &ObjectId,
) -> Result<TreadFlight, WalkingSurfaceError> {
    let solid = solid_body(geometry, object, true)?;
    if component_count(solid.mesh) != 1 {
        return Err(WalkingSurfaceError::Unsupported(message!(
            "{object} is in several pieces (separate treads); its first riser needs the floor it starts from, which it does not carry",
            object
        )));
    }
    crate::flight::measure(&TreadFlightRequest::new(object.clone()), &solid)
}

/// How far a level face's corners may differ in elevation where only which
/// faces are walked on is asked: the placement's rounding, the body's
/// deviation and the rounding of its coordinates.
fn level_tolerance(solid: &Solid<'_>) -> f64 {
    let points = || solid.soup.iter().flatten();
    let scale = points().fold(1.0_f64, |scale, p| {
        scale.max(p.x.abs()).max(p.y.abs()).max(p.z.abs())
    });
    LEVEL_TOLERANCE.mul_add(
        scale,
        2.0 * (solid.deviation + coordinate_rounding(points())),
    )
}

/// The sloped runs of `object`, measured from a geometry set: as
/// [`WalkingSurfaceService::measure_sloped_runs`] does.
pub(crate) fn sloped_runs(
    geometry: &AxiolidGeometry,
    object: &ObjectId,
) -> Result<SlopedSurface, WalkingSurfaceError> {
    let solid = solid_body(geometry, object, false)?;
    let mut sloped: Vec<usize> = Vec::new();
    for (index, triangle) in solid.soup.iter().enumerate() {
        if facing(object, triangle)? == Facing::Sloped {
            sloped.push(index);
        }
    }
    if sloped.is_empty() {
        return Err(WalkingSurfaceError::Unsupported(message!(
            "{object} has no sloped face looking up, so no ramp run",
            object
        )));
    }
    let mut runs = Vec::new();
    for component in connected(solid.mesh, &sloped) {
        let faces: Vec<Triangle> = component.iter().map(|index| solid.soup[*index]).collect();
        runs.push(run(object, &faces)?);
    }
    runs.sort_by(|a, b| {
        a.bottom()
            .lower_metres()
            .total_cmp(&b.bottom().lower_metres())
    });
    let exact = runs.iter().all(SlopedRun::is_exact);
    let evidence = Evidence {
        source: object.source.clone(),
        locator: locator!("sloped-runs:{object}", object),
        exact,
        witness: None,
        place: None,
    };
    SlopedSurface::try_new(object.clone(), runs, evidence)
}

/// A closed, outward-facing body of a geometry set; with `curved`, a
/// tessellation of curved faces too, and the caller widens what it measures
/// by the chord deviation.
fn solid_body<'g>(
    geometry: &'g AxiolidGeometry,
    object: &ObjectId,
    curved: bool,
) -> Result<Solid<'g>, WalkingSurfaceError> {
    if geometry.has_no_body(object) {
        return Err(WalkingSurfaceError::Unavailable(message!(
            "{object} is declared to have no body",
            object
        )));
    }
    if let Some((_, reason)) = geometry.unmeasured_of(object) {
        return Err(WalkingSurfaceError::Unavailable(message!(
            "{object} has a body that was not measured: {reason}",
            object,
            reason
        )));
    }
    let mesh = geometry
        .mesh(object)
        .ok_or_else(|| WalkingSurfaceError::UnknownObject(object.clone()))?;
    if !curved && geometry.is_tessellated(object) {
        return Err(WalkingSurfaceError::InexactGeometry(message!(
            "{object} is a tessellation of curved faces, whose faces are chords of its surface",
            object
        )));
    }
    let deviation = geometry
        .fidelity(object)
        .map_err(|_| {
            WalkingSurfaceError::Unavailable(message!(
                "{object} has an invalid chord deviation",
                object
            ))
        })?
        .deviation_metres();
    let tolerance = Tolerance::new(LINEAR_TOLERANCE, ANGULAR_TOLERANCE)
        .map_err(|_| WalkingSurfaceError::Unavailable("invalid audit tolerance".into()))?;
    let health = audit_mesh(mesh, tolerance);
    if !health.is_surface_usable() {
        return Err(WalkingSurfaceError::Unavailable(message!(
            "the mesh of {object} cannot be read",
            object
        )));
    }
    if !health.is_closed_two_manifold() {
        return Err(WalkingSurfaceError::Unsupported(message!(
            "the mesh of {object} is not a closed surface, so which faces look up is unknown",
            object
        )));
    }
    let soup = triangles(mesh);
    // Summed about a corner of the body, so site coordinates do not flip
    // the sign (#452).
    let volume = crate::face_normals::signed_volume(&soup);
    if volume <= 0.0 {
        return Err(WalkingSurfaceError::Unsupported(message!(
            "the mesh of {object} faces inward, so which faces look up is unknown",
            object
        )));
    }
    Ok(Solid {
        mesh,
        soup,
        deviation,
    })
}

/// The headroom above a subject's walking surface, measured from a
/// geometry set: as [`WalkingSurfaceService::measure_headroom`] does.
pub(crate) fn headroom(
    geometry: &AxiolidGeometry,
    request: &HeadroomRequest,
) -> Result<Headroom, WalkingSurfaceError> {
    let subject = request.subject();
    let solid = solid_body(geometry, subject, false)?;
    let mut walking = Vec::new();
    for triangle in &solid.soup {
        if facing(subject, triangle)? != Facing::Other {
            walking.push(*triangle);
        }
    }
    if walking.is_empty() {
        return Err(WalkingSurfaceError::Unsupported(message!(
            "{subject} has no walking face looking up",
            subject
        )));
    }
    headroom_over(geometry, request, &walking)
}

/// The headroom above the faces `walking` of the request's subject.
fn headroom_over(
    geometry: &AxiolidGeometry,
    request: &HeadroomRequest,
    walking: &[Triangle],
) -> Result<Headroom, WalkingSurfaceError> {
    let subject = request.subject();
    let reach = plan_box(walking.iter());
    let reach_bottom = walking
        .iter()
        .flatten()
        .fold(f64::INFINITY, |low, point| low.min(point.z));
    let mut clearances: Vec<(ObjectId, MeasuredInterval)> = Vec::new();
    for obstacle in request.obstacles() {
        if geometry.has_no_body(obstacle) {
            continue;
        }
        if let Some((_, reason)) = geometry.unmeasured_of(obstacle) {
            return Err(WalkingSurfaceError::Unavailable(message!(
                "obstacle {obstacle} has a body that was not measured: {reason}",
                obstacle,
                reason
            )));
        }
        let mesh = geometry
            .mesh(obstacle)
            .ok_or_else(|| WalkingSurfaceError::UnknownObject(obstacle.clone()))?;
        // The mesh box, grown by a tessellation's chord deviation so it
        // encloses the true body.
        let Some((min, max)) = geometry.enclosing_extent(obstacle) else {
            if mesh_extent(mesh).is_none() {
                continue;
            }
            return Err(WalkingSurfaceError::Unavailable(message!(
                "obstacle {obstacle} has an invalid chord deviation",
                obstacle
            )));
        };
        if max[0] < reach.0[0]
            || min[0] > reach.1[0]
            || max[1] < reach.0[1]
            || min[1] > reach.1[1]
            || max[2] < reach_bottom
        {
            continue;
        }
        if geometry.is_tessellated(obstacle) {
            return Err(WalkingSurfaceError::InexactGeometry(message!(
                "obstacle {obstacle} near {subject} is a tessellation of curved faces",
                obstacle,
                subject
            )));
        }
        let faces = triangles(mesh);
        let Some((low, high, margin)) = gaps(walking, &faces) else {
            continue;
        };
        if high <= margin {
            // Wholly below the walking surface, or resting on it flush.
            continue;
        }
        if low < -margin {
            return Err(WalkingSurfaceError::Unsupported(message!(
                "obstacle {obstacle} crosses the walking surface of {subject}",
                obstacle,
                subject
            )));
        }
        let clearance = MeasuredInterval::try_new((low - margin).max(0.0), low.max(0.0) + margin)?;
        clearances.push((obstacle.clone(), clearance));
    }
    let least = clearances
        .iter()
        .map(|(_, clearance)| *clearance)
        .reduce(|least, clearance| {
            MeasuredInterval::try_new(
                least.lower().min(clearance.lower()),
                least.upper().min(clearance.upper()),
            )
            .unwrap_or(least)
        });
    let governing: Vec<ObjectId> = least.map_or_else(Vec::new, |least| {
        clearances
            .iter()
            .filter(|(_, clearance)| clearance.lower() <= least.upper())
            .map(|(obstacle, _)| obstacle.clone())
            .collect()
    });
    let evidence = Evidence {
        source: subject.source.clone(),
        locator: locator!("headroom:{subject}", subject),
        exact: false,
        witness: None,
        place: None,
    };
    Headroom::try_new(request.clone(), least, governing, evidence)
}

/// A position known exactly.
fn exact(value: f64) -> Result<ElevationInterval, WalkingSurfaceError> {
    ElevationInterval::exact(value).map_err(|_| WalkingSurfaceError::InvalidMeasurement)
}

/// Positions of points along a horizontal direction.
pub(crate) struct Projection {
    axis: [f64; 3],
    pub(crate) on_axis: bool,
}

impl Projection {
    pub(crate) fn new(direction: MetricDirection) -> Self {
        let axis = direction.components();
        let on_axis = axis.iter().filter(|component| **component != 0.0).count() == 1;
        Self { axis, on_axis }
    }

    /// `(lowest, highest)` positions of `points`, each an interval.
    pub(crate) fn span<'p>(
        &self,
        points: impl Iterator<Item = &'p Point3>,
    ) -> Result<(ElevationInterval, ElevationInterval), WalkingSurfaceError> {
        let mut lowest = (f64::INFINITY, f64::INFINITY);
        let mut highest = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for point in points {
            let terms = [point.x * self.axis[0], point.y * self.axis[1]];
            let projected = terms[0] + terms[1];
            // A coordinate axis reads one coordinate exactly. Otherwise two
            // products and a sum round by at most 2u·Σ|terms|, and the
            // stored unit direction is off unit length by a few u: 8ε of
            // the coordinates covers both.
            let rounding = if self.on_axis {
                0.0
            } else {
                8.0 * f64::EPSILON * (point.x.abs() + point.y.abs()).max(f64::MIN_POSITIVE)
            };
            let (low, high) = (projected - rounding, projected + rounding);
            lowest = (lowest.0.min(low), lowest.1.min(high));
            highest = (highest.0.max(low), highest.1.max(high));
        }
        let interval = |(low, high): (f64, f64)| {
            ElevationInterval::try_new(low, high)
                .map_err(|_| WalkingSurfaceError::InvalidMeasurement)
        };
        Ok((interval(lowest)?, interval(highest)?))
    }
}

/// The plan direction from `from` to `to`, exactly a coordinate axis when
/// the two share a coordinate.
#[allow(clippy::float_cmp)]
pub(crate) fn plan_direction(
    from: [f64; 2],
    to: [f64; 2],
) -> Result<MetricDirection, WalkingSurfaceError> {
    let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
    let vector = if dy == 0.0 {
        [dx.signum(), 0.0, 0.0]
    } else if dx == 0.0 {
        [0.0, dy.signum(), 0.0]
    } else {
        [dx, dy, 0.0]
    };
    MetricDirection::try_new(vector).map_err(|_| WalkingSurfaceError::InvalidMeasurement)
}

impl AxiolidWalkingSurfaceService {
    /// The flight a request asks for, up to the floor it leads to, and
    /// each tread's rectangle along its walking direction where it fills
    /// one.
    fn led_flight(
        &self,
        request: &TreadFlightRequest,
    ) -> Result<(TreadFlight, Vec<Option<TreadFrame>>), WalkingSurfaceError> {
        let solid = self.body(request.object(), true)?;
        let (flight, frames) =
            crate::flight::measure_framed(request, &solid, self.separate(&solid).as_ref())?;
        let flight = arrival::arrive(&self.geometry, &self.floors, flight, &solid)?;
        Ok((flight, frames))
    }

    /// The flight of `object` walked along its centre line, and each
    /// tread's rectangle along its walking direction where it fills one.
    pub(crate) fn framed_flight(
        &self,
        object: &ObjectId,
    ) -> Result<(TreadFlight, Vec<Option<TreadFrame>>), WalkingSurfaceError> {
        self.led_flight(&TreadFlightRequest::new(object.clone()))
    }
}

crate::content::measured_content!(
    AxiolidWalkingSurfaceService,
    |service| service.geometry,
    service
        .geometry
        .state("walking-surface", None, Some(service.floors.digest()))
);

impl WalkingSurfaceService for AxiolidWalkingSurfaceService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn measure_tread_flight(
        &self,
        request: &TreadFlightRequest,
    ) -> Result<TreadFlight, WalkingSurfaceError> {
        self.led_flight(request).map(|(flight, _)| flight)
    }

    fn measure_sloped_runs(&self, object: &ObjectId) -> Result<SlopedSurface, WalkingSurfaceError> {
        sloped_runs(&self.geometry, object)
    }

    fn measure_headroom(&self, request: &HeadroomRequest) -> Result<Headroom, WalkingSurfaceError> {
        let subject = request.subject();
        let solid = self.solid(subject)?;
        // Nobody walks on the rails and stringers of a stair in pieces.
        match self.walked(subject, &solid) {
            Ok(None) => headroom(&self.geometry, request),
            Ok(Some(walking)) if !walking.is_empty() => {
                headroom_over(&self.geometry, request, &walking)
            }
            Ok(Some(_)) => Err(WalkingSurfaceError::Unsupported(message!(
                "{subject} has no walking face looking up",
                subject
            ))),
            // A ramp in pieces is walked on its sloped faces.
            Err(_) if separate::slopes(subject, &solid, level_tolerance(&solid)) => {
                headroom(&self.geometry, request)
            }
            Err(error) => Err(error),
        }
    }

    fn measure_landing(
        &self,
        request: &LandingRequest,
    ) -> Result<LandingEvidence, WalkingSurfaceError> {
        let subject = request.subject();
        let end = self.walking_end(subject, request.end())?;
        let frame = PlanFrame::new(end.direction);
        let mut carriers: Vec<&ObjectId> = request.candidates().iter().collect();
        if end.ramp {
            carriers.push(subject);
        }
        let mut found: Vec<(ObjectId, Vec<Triangle>)> = Vec::new();
        for carrier in carriers {
            for surface in self.meeting_surfaces(carrier, subject, &end, &frame)? {
                found.push((carrier.clone(), surface));
            }
        }
        if found.len() > 1 {
            let names = found
                .iter()
                .map(|(carrier, _)| carrier.to_string())
                .collect::<Vec<_>>()
                .listed(", ");
            return Err(WalkingSurfaceError::Unsupported(message!(
                "several level surfaces meet the end of {subject} ({names}); their union is not measured",
                subject,
                names
            )));
        }
        let landing = found.pop().map(|(carrier, faces)| {
            let extent = rounded_rectangle(&faces, &frame, end.tilt)
                .ok()
                .flatten()
                .and_then(|([(_, far), (left, right)], _)| {
                    if far.lower_metres() > end.edge.upper_metres() {
                        LandingExtent::try_new(far, left, right).ok()
                    } else {
                        None
                    }
                });
            Landing::new(carrier, extent)
        });
        // Where the floor at an end is stated by a storey only, or not
        // known, a landing not found is not shown missing.
        // One that no candidate may be, a step around the end, is missing at
        // whatever elevation; a request naming none asks where the end lies,
        // which a further riser would move.
        let maybe = if request.candidates().is_empty() {
            end.moves
        } else {
            end.open
                && request
                    .candidates()
                    .iter()
                    .any(|candidate| self.may_land(candidate, subject, &end, &frame))
        };
        if landing.is_none() && maybe {
            return Err(WalkingSurfaceError::Unsupported(message!(
                "no candidate landing meets {subject} at the elevation its own treads or a stated storey give; the floor beyond it is not known{why}",
                subject,
                why = end.why
            )));
        }
        let exact = end.edge.is_exact()
            && landing
                .as_ref()
                .and_then(Landing::extent)
                .is_none_or(|extent| {
                    let (left, right) = extent.sides();
                    extent.far().is_exact() && left.is_exact() && right.is_exact()
                });
        let evidence = Evidence {
            source: subject.source.clone(),
            locator: locator!("landing:{subject}", subject),
            exact,
            witness: None,
            place: None,
        };
        let (low, high) = end.across;
        let (middle, off) = (
            f64::midpoint(low, high),
            (end.edge.upper_metres() - end.edge.lower_metres()) / 2.0,
        );
        let middle = ElevationInterval::try_new(middle - off, middle + off);
        let found =
            LandingEvidence::try_new(request.clone(), end.direction, end.edge, landing, evidence)?;
        Ok(match middle {
            Ok(middle) => found.with_middle(middle),
            Err(_) => found,
        })
    }

    fn measure_clearance_below(
        &self,
        request: &ClearanceBelowRequest,
    ) -> Result<ClearanceBelow, WalkingSurfaceError> {
        let subject = request.subject();
        let solid = self.solid(subject)?;
        let mut under = Vec::new();
        for triangle in &solid.soup {
            let (cross, bound) = plan_cross(triangle);
            if cross < -bound {
                under.push(*triangle);
            }
        }
        let reach = plan_box(under.iter());
        let mut clearances: Vec<(ObjectId, MeasuredInterval)> = Vec::new();
        for space in request.spaces() {
            if self.geometry.has_no_body(space) {
                continue;
            }
            if let Some((_, reason)) = self.geometry.unmeasured_of(space) {
                return Err(WalkingSurfaceError::Unavailable(message!(
                    "space {space} has a body that was not measured: {reason}",
                    space,
                    reason
                )));
            }
            let mesh = self
                .geometry
                .mesh(space)
                .ok_or_else(|| WalkingSurfaceError::UnknownObject(space.clone()))?;
            let Some((min, max)) = self.geometry.enclosing_extent(space) else {
                if mesh_extent(mesh).is_none() {
                    continue;
                }
                return Err(WalkingSurfaceError::Unavailable(message!(
                    "space {space} has an invalid chord deviation",
                    space
                )));
            };
            if under.is_empty()
                || max[0] < reach.0[0]
                || min[0] > reach.1[0]
                || max[1] < reach.0[1]
                || min[1] > reach.1[1]
            {
                continue;
            }
            let floor_solid = self.solid(space)?;
            let floor: Vec<Triangle> = floor_solid
                .soup
                .iter()
                .filter(|triangle| {
                    let (cross, bound) = plan_cross(triangle);
                    cross < -bound && is_level(triangle)
                })
                .copied()
                .collect();
            let Some((low, margin)) = below(subject, space, &floor, &under)? else {
                continue;
            };
            let clearance =
                MeasuredInterval::try_new((low - margin).max(0.0), low.max(0.0) + margin)?;
            clearances.push((space.clone(), clearance));
        }
        let least =
            clearances
                .iter()
                .map(|(_, clearance)| *clearance)
                .reduce(|least, clearance| {
                    MeasuredInterval::try_new(
                        least.lower().min(clearance.lower()),
                        least.upper().min(clearance.upper()),
                    )
                    .unwrap_or(least)
                });
        let governing: Vec<ObjectId> = least.map_or_else(Vec::new, |least| {
            clearances
                .iter()
                .filter(|(_, clearance)| clearance.lower() <= least.upper())
                .map(|(space, _)| space.clone())
                .collect()
        });
        let evidence = Evidence {
            source: subject.source.clone(),
            locator: locator!("clearance-below:{subject}", subject),
            exact: false,
            witness: None,
            place: None,
        };
        ClearanceBelow::try_new(request.clone(), least, governing, evidence)
    }

    fn measure_handrails(
        &self,
        request: &HandrailRequest,
    ) -> Result<HandrailEvidence, WalkingSurfaceError> {
        self.handrails(request)
    }

    fn measure_rail_ends(
        &self,
        request: &RailEndsRequest,
    ) -> Result<RailEndsEvidence, WalkingSurfaceError> {
        self.rail_ends(request)
    }

    fn measure_clear_width(
        &self,
        request: &ClearWidthRequest,
    ) -> Result<ClearWidthEvidence, WalkingSurfaceError> {
        self.clear_width(request)
    }

    fn measure_landing_clear_width(
        &self,
        request: &LandingClearWidthRequest,
    ) -> Result<LandingClearWidthEvidence, WalkingSurfaceError> {
        self.landing_clear_width(request)
    }
}

/// The triangles of `faces` (indices into the mesh) connected through
/// shared mesh edges, each component in ascending index order.
fn connected(mesh: &TriMesh, faces: &[usize]) -> Vec<Vec<usize>> {
    fn find(parent: &mut [usize], mut node: usize) -> usize {
        while parent[node] != node {
            parent[node] = parent[parent[node]];
            node = parent[node];
        }
        node
    }
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    let mut edges: BTreeMap<(u64, u64), usize> = BTreeMap::new();
    for (position, face) in faces.iter().enumerate() {
        let corners = mesh.triangle(*face);
        for i in 0..3 {
            let (from, to) = (corners[i], corners[(i + 1) % 3]);
            let key = (from.min(to), from.max(to));
            if let Some(other) = edges.insert(key, position) {
                let (left, right) = (find(&mut parent, other), find(&mut parent, position));
                parent[left.max(right)] = left.min(right);
            }
        }
    }
    let mut components: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (position, face) in faces.iter().enumerate() {
        let root = find(&mut parent, position);
        components.entry(root).or_default().push(*face);
    }
    components.into_values().collect()
}

/// One planar sloped run.
#[allow(clippy::float_cmp)]
fn run(object: &ObjectId, faces: &[Triangle]) -> Result<SlopedRun, WalkingSurfaceError> {
    let reference = faces
        .iter()
        .max_by(|a, b| {
            let area = |t: &Triangle| {
                let [x, y, z] = normal(t);
                x.hypot(y).hypot(z)
            };
            area(a).total_cmp(&area(b))
        })
        .ok_or(WalkingSurfaceError::InvalidMeasurement)?;
    let [nx, ny, nz] = normal(reference);
    let length = nx.hypot(ny).hypot(nz);
    let scale = faces.iter().flatten().fold(1.0_f64, |scale, p| {
        scale.max(p.x.abs()).max(p.y.abs()).max(p.z.abs())
    });
    let origin = reference[0];
    for point in faces.iter().flatten() {
        let offset = *point - origin;
        let distance = (nx * offset.x + ny * offset.y + nz * offset.z).abs() / length;
        if distance > PLANAR_TOLERANCE * scale {
            return Err(WalkingSurfaceError::Unsupported(message!(
                "a sloped run of {object} is not planar",
                object
            )));
        }
    }
    // Along an edge with one plan coordinate fixed, the height changes only
    // with the other: no change at all proves the plane level that way, so
    // the run climbs exactly along a coordinate axis.
    let level_along = |fixed: usize| {
        faces.iter().any(|face| {
            (0..3).any(|i| {
                let (p, q) = (face[i].to_array(), face[(i + 1) % 3].to_array());
                p[fixed] == q[fixed] && p[1 - fixed] != q[1 - fixed] && p[2] == q[2]
            })
        })
    };
    // The plane rises against the plan part of its outward normal.
    let vector = if level_along(0) && level_along(1) {
        return Err(WalkingSurfaceError::InvalidMeasurement);
    } else if level_along(0) {
        // Level along y: climbs along x.
        [-nx.signum(), 0.0, 0.0]
    } else if level_along(1) {
        [0.0, -ny.signum(), 0.0]
    } else {
        [-nx, -ny, 0.0]
    };
    let direction =
        MetricDirection::try_new(vector).map_err(|_| WalkingSurfaceError::InvalidMeasurement)?;
    let (start, end) = Projection::new(direction).span(faces.iter().flatten())?;
    let (bottom, top) = faces
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), point| {
            (low.min(point.z), high.max(point.z))
        });
    let run = SlopedRun::try_new(direction, exact(bottom)?, exact(top)?, start, end)?;
    match rectangle(faces, &PlanFrame::new(direction), 0.0)? {
        Some([_, (left, right)]) => run.with_sides(left, right),
        None => Ok(run),
    }
}

/// The plan bounding box of some triangles.
fn plan_box<'t>(faces: impl Iterator<Item = &'t Triangle>) -> ([f64; 2], [f64; 2]) {
    faces.flatten().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(min, max), p| {
            (
                [min[0].min(p.x), min[1].min(p.y)],
                [max[0].max(p.x), max[1].max(p.y)],
            )
        },
    )
}

/// The height of `triangle`'s plane over plan point `(x, y)`.
fn height(triangle: &Triangle, x: f64, y: f64) -> f64 {
    let [nx, ny, nz] = normal(triangle);
    let a = triangle[0];
    a.z - (nx * (x - a.x) + ny * (y - a.y)) / nz
}

/// The least and greatest height of `obstacle`'s faces above the walking
/// faces, over the plan regions they share with positive area, and the
/// numerical margin on both. `None` when they share none.
fn gaps(walking: &[Triangle], obstacle: &[Triangle]) -> Option<(f64, f64, f64)> {
    let mut found: Option<(f64, f64, f64)> = None;
    for over in obstacle {
        let (cross, bound) = plan_cross(over);
        if cross.abs() <= bound {
            // Edge-on in plan: its lowest points lie on faces that are not.
            continue;
        }
        let clip: Vec<[f64; 2]> = if cross > 0.0 {
            over.iter().map(|p| [p.x, p.y]).collect()
        } else {
            over.iter().rev().map(|p| [p.x, p.y]).collect()
        };
        let slope_over = gradient(over);
        for under in walking {
            let polygon = clip_convex(under.iter().map(|p| [p.x, p.y]).collect(), &clip);
            let scale = over.iter().chain(under.iter()).fold(1.0_f64, |scale, p| {
                scale.max(p.x.abs()).max(p.y.abs()).max(p.z.abs())
            });
            if polygon.len() < 3 || area(&polygon) <= 1e-12 * scale * scale {
                continue;
            }
            let margin = HEADROOM_MARGIN * scale * (1.0 + slope_over + gradient(under));
            for [x, y] in polygon {
                let gap = height(over, x, y) - height(under, x, y);
                found = Some(match found {
                    None => (gap, gap, margin),
                    Some((low, high, most)) => (low.min(gap), high.max(gap), most.max(margin)),
                });
            }
        }
    }
    found
}

/// The unsigned area of a plan polygon, summed about its first vertex so
/// site coordinates do not cancel it away (#452).
fn area(polygon: &[[f64; 2]]) -> f64 {
    let Some(&[ox, oy]) = polygon.first() else {
        return 0.0;
    };
    let n = polygon.len();
    (0..n)
        .map(|i| {
            let (p, q) = (polygon[i], polygon[(i + 1) % n]);
            let (p, q) = ([p[0] - ox, p[1] - oy], [q[0] - ox, q[1] - oy]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum::<f64>()
        .abs()
        / 2.0
}

/// `subject` clipped to the convex counter-clockwise polygon `clip`
/// (Sutherland–Hodgman).
fn clip_convex(subject: Vec<[f64; 2]>, clip: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut output = subject;
    for (index, start) in clip.iter().enumerate() {
        let end = clip[(index + 1) % clip.len()];
        let side = |point: [f64; 2]| {
            (end[0] - start[0]) * (point[1] - start[1])
                - (end[1] - start[1]) * (point[0] - start[0])
        };
        let input = std::mem::take(&mut output);
        for (corner, from) in input.iter().enumerate() {
            let to = input[(corner + 1) % input.len()];
            let (inside_from, inside_to) = (side(*from), side(to));
            if inside_from >= 0.0 {
                output.push(*from);
            }
            if (inside_from >= 0.0) != (inside_to >= 0.0) {
                let share = inside_from / (inside_from - inside_to);
                output.push([
                    from[0] + share * (to[0] - from[0]),
                    from[1] + share * (to[1] - from[1]),
                ]);
            }
        }
        if output.is_empty() {
            break;
        }
    }
    output
}

/// Plan positions along a horizontal direction and across it (a quarter
/// turn anticlockwise), as [`axioval_engine::across`] defines it.
pub(crate) struct PlanFrame {
    along: [f64; 2],
    across: [f64; 2],
    on_axis: bool,
}

impl PlanFrame {
    #[allow(clippy::float_cmp)]
    pub(crate) fn new(direction: MetricDirection) -> Self {
        let [x, y, _] = direction.components();
        Self {
            along: [x, y],
            across: [-y, x],
            on_axis: x == 0.0 || y == 0.0,
        }
    }

    /// The plan point at a position along and across the direction.
    fn unmap(&self, along: f64, across: f64) -> [f64; 2] {
        [
            along * self.along[0] + across * self.across[0],
            along * self.along[1] + across * self.across[1],
        ]
    }

    /// A point's positions along and across the direction. Along a
    /// coordinate axis each reads one coordinate exactly.
    fn map(&self, x: f64, y: f64) -> [f64; 2] {
        [
            x * self.along[0] + y * self.along[1],
            x * self.across[0] + y * self.across[1],
        ]
    }

    /// A bound on the rounding of [`Self::map`] at a point, as
    /// [`Projection::span`] bounds it.
    fn rounding(&self, x: f64, y: f64) -> f64 {
        if self.on_axis {
            0.0
        } else {
            8.0 * f64::EPSILON * (x.abs() + y.abs()).max(f64::MIN_POSITIVE)
        }
    }
}

/// The direction opposite `direction`.
fn reversed(direction: MetricDirection) -> Result<MetricDirection, WalkingSurfaceError> {
    let [x, y, z] = direction.components();
    MetricDirection::try_new([-x, -y, -z]).map_err(|_| WalkingSurfaceError::InvalidMeasurement)
}

/// A position measured along the opposite direction.
fn negated(position: ElevationInterval) -> Result<ElevationInterval, WalkingSurfaceError> {
    ElevationInterval::try_new(-position.upper_metres(), -position.lower_metres())
        .map_err(|_| WalkingSurfaceError::InvalidMeasurement)
}

/// A position interval from sure bounds.
fn interval((lower, upper): (f64, f64)) -> Result<ElevationInterval, WalkingSurfaceError> {
    ElevationInterval::try_new(lower, upper).map_err(|_| WalkingSurfaceError::InvalidMeasurement)
}

/// A point's key for matching edges between faces: its exact coordinates,
/// with negative zero read as zero.
fn key(point: &Point3) -> [u64; 3] {
    [point.x + 0.0, point.y + 0.0, point.z + 0.0].map(f64::to_bits)
}

/// An edge by the exact coordinates of its ends, in order.
type EdgeKey = ([u64; 3], [u64; 3]);

/// How many faces share an edge, and its ends.
type EdgeUse = (usize, Point3, Point3);

/// The edges of `faces` by the exact coordinates of their ends, with how
/// many faces share each.
fn edge_counts(faces: &[Triangle]) -> BTreeMap<EdgeKey, EdgeUse> {
    let mut edges: BTreeMap<EdgeKey, EdgeUse> = BTreeMap::new();
    for face in faces {
        for i in 0..3 {
            let (a, b) = (face[i], face[(i + 1) % 3]);
            let (ka, kb) = (key(&a), key(&b));
            let entry = edges.entry((ka.min(kb), ka.max(kb))).or_insert((0, a, b));
            entry.0 += 1;
        }
    }
    edges
}

/// The rectangle `faces` fill along and across `frame`: the `(lowest,
/// highest)` positions along it and across it, when every edge on the
/// boundary of the faces lies on one of the rectangle's sides and their plan
/// area is the rectangle's; `None` otherwise.
///
/// A region whose boundary lies on a rectangle's sides is that rectangle, so
/// its width holds all along its length. Along a coordinate axis positions
/// are exact and an edge must lie exactly on a side; along any other
/// direction both are widened by the rounding of the projection. With
/// `slack` (a tessellation's displacement of its corners), an edge within
/// it of a side lies on that side, the area may fall short by the band it
/// sweeps along the sides, and every side widens by it, so the positions
/// still hold wherever the region's boundary may lie.
pub(crate) fn rectangle(
    faces: &[Triangle],
    frame: &PlanFrame,
    slack: f64,
) -> Result<Option<Rectangle>, WalkingSurfaceError> {
    Ok(filled(faces, frame, slack, false)?.map(|(sides, _)| sides))
}

/// [`rectangle`] of a bar whose ends may have any shape: cut square, a
/// sloping round one ends in half an ellipse in plan. How deep the ends reach
/// comes with it, no more than the bar is wide; between them it is as wide
/// all along, and each end lies within that depth of the side given.
fn cut_rectangle(
    faces: &[Triangle],
    frame: &PlanFrame,
    slack: f64,
) -> Result<Option<(Rectangle, f64)>, WalkingSurfaceError> {
    filled(faces, frame, slack, true)
}

fn filled(
    faces: &[Triangle],
    frame: &PlanFrame,
    slack: f64,
    cut: bool,
) -> Result<Option<(Rectangle, f64)>, WalkingSurfaceError> {
    if faces.is_empty() {
        return Ok(None);
    }
    let mut lowest = [(f64::INFINITY, f64::INFINITY); 2];
    let mut highest = [(f64::NEG_INFINITY, f64::NEG_INFINITY); 2];
    let mut scale = 1.0_f64;
    for point in faces.iter().flatten() {
        let mapped = frame.map(point.x, point.y);
        let rounding = frame.rounding(point.x, point.y);
        scale = scale.max(point.x.abs()).max(point.y.abs());
        for axis in 0..2 {
            let (low, high) = (mapped[axis] - rounding, mapped[axis] + rounding);
            lowest[axis] = (lowest[axis].0.min(low), lowest[axis].1.min(high));
            highest[axis] = (highest[axis].0.max(low), highest[axis].1.max(high));
        }
    }
    let tolerance = slack
        + if frame.on_axis {
            0.0
        } else {
            32.0 * f64::EPSILON * scale
        };
    let on =
        |value: f64, (low, high): (f64, f64)| value >= low - tolerance && value <= high + tolerance;
    let width = highest[1].1 - lowest[1].0;
    let mut depth = 0.0_f64;
    for (count, a, b) in edge_counts(faces).into_values() {
        if count > 2 {
            return Ok(None);
        }
        if count == 2 {
            continue;
        }
        let (a, b) = (frame.map(a.x, a.y), frame.map(b.x, b.y));
        let on_side = (0..2).any(|axis| {
            [lowest[axis], highest[axis]]
                .iter()
                .any(|side| on(a[axis], *side) && on(b[axis], *side))
        });
        if !on_side {
            let within = f64::min(a[0].max(b[0]) - lowest[0].0, highest[0].1 - a[0].min(b[0]));
            if !cut || within > width {
                return Ok(None);
            }
            depth = depth.max(within);
        }
    }
    // Between the ends the boundary runs along the sides alone, so what lies
    // there is covered all across; there has to be more of it than of them.
    if depth > 0.0 && highest[0].0 - lowest[0].1 < 4.0 * depth {
        return Ok(None);
    }
    let middle = |(low, high): (f64, f64)| f64::midpoint(low, high);
    let rectangle =
        (middle(highest[0]) - middle(lowest[0])) * (middle(highest[1]) - middle(lowest[1]));
    let covered: f64 = faces
        .iter()
        .map(|face| plan_cross(face).0.abs() / 2.0)
        .sum();
    let perimeter =
        2.0 * ((middle(highest[0]) - middle(lowest[0])) + (middle(highest[1]) - middle(lowest[1])));
    let rounding = slack.mul_add(perimeter, 1e-9 * rectangle + 1e-12 * scale * scale);
    if covered - rectangle > rounding || rectangle - covered > rounding + 2.0 * depth * width {
        return Ok(None);
    }
    let side = |(low, high): (f64, f64)| interval((low - slack, high + slack));
    let sides = [
        (
            side((lowest[0].0, lowest[0].1 + depth))?,
            side((highest[0].0 - depth, highest[0].1))?,
        ),
        (side(lowest[1])?, side(highest[1])?),
    ];
    Ok(Some((sides, depth)))
}

/// Where a landing is looked for at one end of a flight or run.
struct EndGeometry {
    /// Whether the subject is a ramp, which may carry its own landings.
    ramp: bool,
    /// The horizontal direction leaving the subject at the end.
    direction: MetricDirection,
    /// The end's arrival line along `direction`.
    edge: ElevationInterval,
    /// The elevation of the walking surface at the end.
    elevation: ElevationInterval,
    /// The stretch along `direction` a landing must reach into: from where
    /// the walking surface ends to where the body ends.
    reach: (f64, f64),
    /// The end's sure width across `direction`.
    across: (f64, f64),
    /// How far `direction` may lie off the one the subject's corners stood
    /// for before they were rounded ([`TreadFrame::tilt`]).
    tilt: f64,
    /// Whether the floor at this end is not the subject's own to state, so a
    /// landing not found there may stand at another elevation.
    open: bool,
    /// Whether a further riser may move the end's arrival line.
    moves: bool,
    /// Why, as a clause after `not known`, where the flight says it.
    why: String,
}

/// The positions across a leaving direction of sides measured across the
/// opposite one: the sure interior between them.
fn sides_across(
    sides: Option<(ElevationInterval, ElevationInterval)>,
    reverse: bool,
    subject: &ObjectId,
) -> Result<(f64, f64), WalkingSurfaceError> {
    let Some((left, right)) = sides else {
        return Err(WalkingSurfaceError::Unsupported(message!(
            "the end of {subject} fills no rectangle, so its width is not measured",
            subject
        )));
    };
    Ok(if reverse {
        (-right.lower_metres(), -left.upper_metres())
    } else {
        (left.upper_metres(), right.lower_metres())
    })
}

impl AxiolidWalkingSurfaceService {
    #[allow(clippy::too_many_lines)]
    fn walking_end(
        &self,
        subject: &ObjectId,
        end: WalkingEnd,
    ) -> Result<EndGeometry, WalkingSurfaceError> {
        match end {
            WalkingEnd::FlightBottom | WalkingEnd::FlightTop => {
                let (flight, frames) = self.framed_flight(subject)?;
                let bottom = end == WalkingEnd::FlightBottom;
                let index = if bottom {
                    0
                } else {
                    flight.treads().len().saturating_sub(1)
                };
                let (Some(tread), Some(last)) =
                    (flight.treads().get(index), flight.treads().last())
                else {
                    return Err(WalkingSurfaceError::InvalidMeasurement);
                };
                // The end tread's direction and its positions along it: a
                // straight flight's own, a turning flight's end tread's
                // rectangle square to its nosing.
                let (climbing, (front, back), sides) = match flight.walking_line() {
                    WalkingLine::Straight(direction) => {
                        (*direction, (tread.front(), tread.back()), tread.sides())
                    }
                    WalkingLine::Turning(_) => {
                        let which = if bottom { "bottom" } else { "top" };
                        let frame = frames.get(index).copied().flatten().ok_or_else(|| {
                            WalkingSurfaceError::Unsupported(message!("{subject} is a turning flight whose {which} tread fills no rectangle square to its nosing (a winder), so the landing at its {which} has no direction", subject, which))
                        })?;
                        (frame.direction, frame.along, Some(frame.sides))
                    }
                };
                let tilt = frames
                    .get(index)
                    .copied()
                    .flatten()
                    .map_or(0.0, |frame| frame.tilt);
                let direction = if bottom {
                    reversed(climbing)?
                } else {
                    climbing
                };
                // Where the body ends along the leaving direction; of one in
                // several pieces, what is walked on, never a rail.
                let frame = PlanFrame::new(direction);
                let solid = self.solid(subject)?;
                let walked = self.walked(subject, &solid)?;
                let body_end = walked
                    .as_ref()
                    .unwrap_or(&solid.soup)
                    .iter()
                    .flatten()
                    .fold(f64::NEG_INFINITY, |end, p| {
                        end.max(frame.map(p.x, p.y)[0] + frame.rounding(p.x, p.y))
                    });
                if bottom {
                    let edge = negated(front)?;
                    Ok(EndGeometry {
                        ramp: false,
                        direction,
                        edge,
                        elevation: flight.base(),
                        reach: (edge.lower_metres(), body_end),
                        across: sides_across(sides, true, subject)?,
                        tilt,
                        open: separate::starts_at_storey(&flight),
                        moves: false,
                        why: String::new(),
                    })
                } else {
                    // A floor found beyond the last tread may stand off its
                    // back edge as far as it was looked for.
                    let body_end = match flight.arrival() {
                        Arrival::Floor(_) | Arrival::Storey(_) => {
                            body_end.max(back.upper_metres() + separate::EDGE)
                        }
                        _ => body_end,
                    };
                    let (edge, elevation) = if flight.ends_in_riser() {
                        (back, flight.top())
                    } else {
                        (front, last.elevation())
                    };
                    Ok(EndGeometry {
                        ramp: false,
                        direction,
                        edge,
                        elevation,
                        reach: (back.lower_metres(), body_end),
                        across: sides_across(sides, false, subject)?,
                        tilt,
                        // Of a stair in pieces, or one whose last riser is
                        // open, the floor beyond is not known.
                        open: match flight.arrival() {
                            Arrival::Open(_) | Arrival::Storey(_) | Arrival::Finish { .. } => true,
                            Arrival::Unmodelled => walked.is_some(),
                            Arrival::Shown | Arrival::Floor(_) => false,
                        },
                        moves: flight.open_end().is_some(),
                        why: flight
                            .open_end()
                            .map_or_else(String::new, |why| message!(": {why}", why)),
                    })
                }
            }
            WalkingEnd::RunBottom(index) | WalkingEnd::RunTop(index) => {
                let ramp = self.measure_sloped_runs(subject)?;
                let run = ramp.runs().get(index).ok_or_else(|| {
                    WalkingSurfaceError::Unsupported(message!(
                        "{subject} has no run {index} of {runs}",
                        subject,
                        index = index + 1,
                        runs = ramp.runs().len()
                    ))
                })?;
                let bottom = matches!(end, WalkingEnd::RunBottom(_));
                let (direction, edge, elevation) = if bottom {
                    (
                        reversed(run.direction())?,
                        negated(run.start())?,
                        run.bottom(),
                    )
                } else {
                    (run.direction(), run.end(), run.top())
                };
                Ok(EndGeometry {
                    ramp: true,
                    direction,
                    edge,
                    elevation,
                    reach: (edge.lower_metres(), edge.upper_metres()),
                    across: sides_across(run.sides(), bottom, subject)?,
                    tilt: 0.0,
                    open: false,
                    moves: false,
                    why: String::new(),
                })
            }
        }
    }

    /// Whether a candidate's box reaches the end within a step of its
    /// elevation: whether it may be the landing of an end whose floor is not
    /// known.
    fn may_land(
        &self,
        carrier: &ObjectId,
        subject: &ObjectId,
        end: &EndGeometry,
        frame: &PlanFrame,
    ) -> bool {
        if carrier == subject || self.geometry.shares_body(subject, carrier) {
            return false;
        }
        let Some((min, max)) = self.geometry.enclosing_extent(carrier) else {
            return !self.geometry.has_no_body(carrier);
        };
        let corners = [
            [min[0], min[1]],
            [max[0], min[1]],
            [max[0], max[1]],
            [min[0], max[1]],
        ]
        .map(|[x, y]| frame.map(x, y));
        let strip = [
            (end.reach.0 - separate::EDGE, end.reach.1 + separate::EDGE),
            end.across,
        ];
        max[2] > end.elevation.lower_metres() - HIGHEST_RISER
            && min[2] < end.elevation.upper_metres() + HIGHEST_RISER
            && (0..2).all(|axis| {
                corners.iter().any(|corner| corner[axis] <= strip[axis].1)
                    && corners.iter().any(|corner| corner[axis] >= strip[axis].0)
            })
    }

    /// The connected level surfaces of `carrier` at the end's elevation that
    /// reach into the end's strip.
    fn meeting_surfaces(
        &self,
        carrier: &ObjectId,
        subject: &ObjectId,
        end: &EndGeometry,
        frame: &PlanFrame,
    ) -> Result<Vec<Vec<Triangle>>, WalkingSurfaceError> {
        if self.geometry.has_no_body(carrier) {
            return Ok(Vec::new());
        }
        if let Some((_, reason)) = self.geometry.unmeasured_of(carrier) {
            return Err(WalkingSurfaceError::Unavailable(message!(
                "candidate landing {carrier} has a body that was not measured: {reason}",
                carrier,
                reason
            )));
        }
        let mesh = self
            .geometry
            .mesh(carrier)
            .ok_or_else(|| WalkingSurfaceError::UnknownObject(carrier.clone()))?;
        let Some((min, max)) = self.geometry.enclosing_extent(carrier) else {
            if mesh_extent(mesh).is_none() {
                return Ok(Vec::new());
            }
            return Err(WalkingSurfaceError::Unavailable(message!(
                "candidate landing {carrier} has an invalid chord deviation",
                carrier
            )));
        };
        let scale = end.elevation.upper_metres().abs().max(1.0);
        let level = LEVEL_TOLERANCE * scale;
        let (low, high) = (
            end.elevation.lower_metres() - level,
            end.elevation.upper_metres() + level,
        );
        let rounding = coordinate_rounding(mesh.positions.iter());
        if max[2] < low - rounding || min[2] > high + rounding {
            return Ok(Vec::new());
        }
        // The extent's plan corners along and across the leaving direction.
        let strip = (
            (end.reach.0 - LANDING_REACH, end.reach.1 + LANDING_REACH),
            end.across,
        );
        let corners = [
            [min[0], min[1]],
            [max[0], min[1]],
            [max[0], max[1]],
            [min[0], max[1]],
        ]
        .map(|[x, y]| frame.map(x, y));
        let apart = (0..2).any(|axis| {
            let (from, to) = if axis == 0 { strip.0 } else { strip.1 };
            let slack = 1e-9 * scale;
            corners.iter().all(|corner| corner[axis] < from - slack)
                || corners.iter().all(|corner| corner[axis] > to + slack)
        });
        if apart {
            return Ok(Vec::new());
        }
        if self.geometry.is_tessellated(carrier) {
            return Err(WalkingSurfaceError::InexactGeometry(message!(
                "candidate landing {carrier} at the end of {subject} is a tessellation of curved faces",
                carrier,
                subject
            )));
        }
        let solid = self.solid(carrier)?;
        let mut faces = Vec::new();
        for triangle in &solid.soup {
            let (bottom, top) = elevations(triangle);
            // A face whose corners were rounded lies off level, and off the
            // end's elevation, by no more than each of them may.
            let (cross, bound) = plan_cross(triangle);
            let rounded = cross > bound
                && top - bottom <= 2.0 * rounding
                && bottom >= low - rounding
                && top <= high + rounding;
            if rounded
                || (facing(carrier, triangle)? == Facing::Level && bottom >= low && top <= high)
            {
                faces.push(*triangle);
            }
        }
        Ok(components(&faces)
            .into_iter()
            .filter(|surface| touches(surface, frame, strip.0, strip.1))
            .collect())
    }
}

/// `faces` split into sets connected through shared edges, matched by the
/// exact coordinates of their ends.
fn components(faces: &[Triangle]) -> Vec<Vec<Triangle>> {
    fn find(parent: &mut [usize], mut node: usize) -> usize {
        while parent[node] != node {
            parent[node] = parent[parent[node]];
            node = parent[node];
        }
        node
    }
    let mut parent: Vec<usize> = (0..faces.len()).collect();
    let mut edges: BTreeMap<([u64; 3], [u64; 3]), usize> = BTreeMap::new();
    for (position, face) in faces.iter().enumerate() {
        for i in 0..3 {
            let (a, b) = (key(&face[i]), key(&face[(i + 1) % 3]));
            if let Some(other) = edges.insert((a.min(b), a.max(b)), position) {
                let (left, right) = (find(&mut parent, other), find(&mut parent, position));
                parent[left.max(right)] = left.min(right);
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<Triangle>> = BTreeMap::new();
    for (position, face) in faces.iter().enumerate() {
        let root = find(&mut parent, position);
        groups.entry(root).or_default().push(*face);
    }
    groups.into_values().collect()
}

/// Whether some face covers part of the strip between `along` and `across`
/// positions with positive plan area.
fn touches(faces: &[Triangle], frame: &PlanFrame, along: (f64, f64), across: (f64, f64)) -> bool {
    if along.0 >= along.1 || across.0 >= across.1 {
        return false;
    }
    let strip = [
        [along.0, across.0],
        [along.1, across.0],
        [along.1, across.1],
        [along.0, across.1],
    ];
    let least = 1e-6 * (along.1 - along.0) * (across.1 - across.0);
    faces.iter().any(|face| {
        let polygon = counter_clockwise(face.iter().map(|p| frame.map(p.x, p.y)).collect());
        let clipped = clip_convex(polygon, &strip);
        clipped.len() >= 3 && area(&clipped) > least
    })
}

/// A polygon's corners in counter-clockwise order.
fn counter_clockwise(mut polygon: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let n = polygon.len();
    let Some(&[ox, oy]) = polygon.first() else {
        return polygon;
    };
    // About the first corner, so site coordinates do not flip the sign
    // (#452).
    let signed: f64 = (0..n)
        .map(|i| {
            let (p, q) = (polygon[i], polygon[(i + 1) % n]);
            let (p, q) = ([p[0] - ox, p[1] - oy], [q[0] - ox, q[1] - oy]);
            p[0] * q[1] - q[0] * p[1]
        })
        .sum();
    if signed < 0.0 {
        polygon.reverse();
    }
    polygon
}

/// The part of `polygon` on the left of the line from `a` to `b` (`left`),
/// or on its right.
fn half_plane(polygon: &[[f64; 2]], a: [f64; 2], b: [f64; 2], left: bool) -> Vec<[f64; 2]> {
    let side = |point: [f64; 2]| {
        let value = (b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0]);
        if left { value } else { -value }
    };
    let mut output = Vec::new();
    for (corner, from) in polygon.iter().enumerate() {
        let to = polygon[(corner + 1) % polygon.len()];
        let (inside_from, inside_to) = (side(*from), side(to));
        if inside_from >= 0.0 {
            output.push(*from);
        }
        if (inside_from >= 0.0) != (inside_to >= 0.0) {
            let share = inside_from / (inside_from - inside_to);
            output.push([
                from[0] + share * (to[0] - from[0]),
                from[1] + share * (to[1] - from[1]),
            ]);
        }
    }
    output
}

/// The plan area, in square metres, below which two polygons only touch: a
/// square micrometre.
const TOUCHING_AREA: f64 = 1e-12;

/// `polygon` less the convex counter-clockwise `hole`, as convex pieces.
///
/// One the hole takes nothing from stays whole. Cutting it along the lines of
/// the hole's edges all the same made pieces of nothing taken, whose number
/// grew with every hole beside it until memory ran out (#610).
fn subtract(polygon: Vec<[f64; 2]>, hole: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let taken = clip_convex(polygon.clone(), hole);
    if taken.len() < 3 || area(&taken) <= TOUCHING_AREA {
        return vec![polygon];
    }
    let mut pieces = Vec::new();
    let mut rest = polygon;
    for (index, a) in hole.iter().enumerate() {
        let b = hole[(index + 1) % hole.len()];
        let outside = half_plane(&rest, *a, b, false);
        if outside.len() >= 3 {
            pieces.push(outside);
        }
        rest = half_plane(&rest, *a, b, true);
        if rest.len() < 3 {
            return pieces;
        }
    }
    // What remains lies inside the hole.
    pieces
}

/// The least height of the `under` faces above the `floor` faces, over the
/// plan regions they share with positive area and away from where an
/// `under` face lies flush on the floor, and the numerical margin on it.
/// `None` when they share no such region; refused when the subject crosses
/// the floor.
fn below(
    subject: &ObjectId,
    space: &ObjectId,
    floor: &[Triangle],
    under: &[Triangle],
) -> Result<Option<(f64, f64)>, WalkingSurfaceError> {
    let plan = |t: &Triangle| counter_clockwise(t.iter().map(|p| [p.x, p.y]).collect());
    let mut found: Option<(f64, f64)> = None;
    for ground in floor {
        let ground_plan = plan(ground);
        let mut flush: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut open: Vec<(&Triangle, Vec<[f64; 2]>, f64, f64)> = Vec::new();
        for face in under {
            let polygon = clip_convex(ground_plan.clone(), &plan(face));
            let scale = face.iter().chain(ground.iter()).fold(1.0_f64, |scale, p| {
                scale.max(p.x.abs()).max(p.y.abs()).max(p.z.abs())
            });
            let least = 1e-12 * scale * scale;
            if polygon.len() < 3 || area(&polygon) <= least {
                continue;
            }
            let margin = HEADROOM_MARGIN * scale * (1.0 + gradient(face) + gradient(ground));
            let flat = polygon
                .iter()
                .all(|[x, y]| (height(face, *x, *y) - height(ground, *x, *y)).abs() <= margin);
            if flat {
                flush.push(polygon);
            } else {
                open.push((face, polygon, margin, least));
            }
        }
        for (face, polygon, margin, least) in open {
            let mut pieces = vec![polygon];
            for hole in &flush {
                pieces = pieces
                    .into_iter()
                    .flat_map(|piece| subtract(piece, hole))
                    .collect();
            }
            for piece in pieces {
                if area(&piece) <= least {
                    continue;
                }
                let gaps = piece
                    .iter()
                    .map(|[x, y]| height(face, *x, *y) - height(ground, *x, *y));
                let (low, high) = gaps.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), g| {
                    (l.min(g), h.max(g))
                });
                if high <= margin {
                    // Below the floor, or flush on it.
                    continue;
                }
                if low < -margin {
                    return Err(WalkingSurfaceError::Unsupported(message!(
                        "{subject} crosses the floor of {space}",
                        subject,
                        space
                    )));
                }
                found = Some(match found {
                    None => (low, margin),
                    Some((least, most)) => (least.min(low), most.max(margin)),
                });
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod subtract_tests {
    use super::{area, subtract};

    /// A tread over a floor of `count` by `count` squares, two triangles
    /// each, turned so that no edge of one runs along the other's.
    fn left_of(count: u32) -> Vec<Vec<[f64; 2]>> {
        let (sin, cos) = 0.3_f64.sin_cos();
        let side = 4.0 / f64::from(count);
        let mut rest = vec![vec![[1.0, 1.0], [2.2, 1.0], [2.2, 1.3], [1.0, 1.3]]];
        for x in 0..count {
            for y in 0..count {
                let at = |dx: u32, dy: u32| {
                    let (u, v) = (f64::from(x + dx) * side, f64::from(y + dy) * side);
                    [u * cos - v * sin + 0.5, u * sin + v * cos - 1.0]
                };
                // Every tenth square is missing from the floor.
                if (x + y) % 10 == 9 {
                    continue;
                }
                for hole in [
                    [at(0, 0), at(1, 0), at(1, 1)],
                    [at(0, 0), at(1, 1), at(0, 1)],
                ] {
                    rest = rest
                        .into_iter()
                        .flat_map(|piece| subtract(piece, &hole))
                        .collect();
                }
            }
        }
        rest
    }

    /// #610: what a floor of many triangles leaves open of a tread is a few
    /// pieces however many triangles lie beside it, and as large as before.
    #[test]
    fn a_floor_of_many_triangles_leaves_few_pieces() {
        for count in [4, 20, 60] {
            let pieces = left_of(count);
            assert!(
                pieces.len() < 40 * count as usize,
                "{count}: {}",
                pieces.len()
            );
            let open: f64 = pieces.iter().map(|piece| area(piece)).sum();
            assert!(open < 0.36, "{count}: {open}");
        }
        // Beside every hole, a piece stays the one it was.
        let square = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let beside = [[2.0, 0.2], [3.0, 0.4], [2.0, 0.6]];
        assert_eq!(subtract(square.clone(), &beside), [square]);
    }
}
