//! Plan spans: the longest plan diagonal of a footprint, and the distance
//! between two footprints' centres or farthest points.
//!
//! ADR 0004: this module measures lengths; whether a room's exits lie far
//! enough apart is a rule's decision.
//!
//! A footprint is the union of its projected triangles, so every point of it
//! lies in the convex hull of the triangles' vertices, and so does every
//! vertex of the hull lie in the footprint. The distance between two points
//! is convex in each, so its maximum over a footprint is reached at hull
//! vertices: the longest diagonal is the largest distance between two hull
//! vertices, and the farthest span between two footprints the largest
//! distance between a hull vertex of each. No polygon boundary is walked.
//!
//! A centre is the footprint's centroid, from the plan overlay the plan-area
//! service measures with, so overlapping parts count once.
//!
//! A planar mesh is the object's shape and measures exactly. A tessellated
//! mesh lies within its chord deviation `d` of the true surface, and so does
//! its footprint of the true one. A longest diagonal is then within `2d`, a
//! farthest span within the two deviations added. A centroid moves only
//! through the band of area `b = 2·P·d + π·d²` where the footprints can
//! differ, whose points lie within `R + d` of the measured centroid (`R` the
//! farthest hull vertex from it): by at most `b·(R + d) / (A − b)` for a
//! measured area `A`. A footprint no larger than its band has no bounded
//! centre and is refused.
//!
//! The rectangle of least area enclosing a footprint comes from the
//! overlay's rotating calipers over every plan vertex: the choice of
//! orientation is exact, only the output is rounded, by at most the
//! kernel's stated `error` for the centre, every corner and every half
//! extent. Two corners `2L` apart along the long side (`L` the longer half
//! extent) then fix each axis within `asin(e / (L − e))`. A rectangle along
//! the coordinate axes (its first axis exactly `(1, 0)`, which the exact
//! choice returns only for an edge along x) turns nothing, so it is taken
//! from the extreme coordinates instead: exact whenever their differences
//! and sums are. A tessellated
//! footprint lies within `d` of the true one, so the true footprint's
//! extents along the measured axes lie within `d` of the measured ones, but
//! which orientation encloses the true footprint with least area is not
//! known: its orientation is unproven. A footprint whose coordinates only
//! rounded (its deviation within `geometry::ROUNDED_WITHIN`, a body placed
//! in map coordinates) is not refused for it: `rounded_rectangle` bounds
//! every orientation the true one may have, and it is one where they all
//! agree (#523). Coordinates 100 km out are measured about a point of the
//! footprint's own, exactly moved there. Several orientations of least area
//! (up to quarter turns) are tied, unless they are one within the rounding
//! of the footprint's coordinates (`merge_near_ties`, #519) or of corners an
//! authoring tool rounded to single precision (`rounded_rectangle`, #522).
//!
//! A section, the intersection of several exact footprints, takes its width
//! and length from the same rectangle over its outer vertices, and only
//! when its orientation is unique: another rectangle of least area may have
//! other sides. A tessellated member refuses, since the short side of a
//! least-area rectangle does not grow monotonically with the shape, so no
//! chord band bounds it. Recesses are the pockets between a footprint's
//! outer boundary and its convex hull, and a tessellated footprint refuses:
//! its chords make and hide recesses.
//!
//! A centre lies inside its footprint when it lies inside the measured one
//! farther from every boundary edge than the centre's own uncertainty plus
//! the chord deviation, outside likewise, and undecided otherwise: a centre
//! on the boundary of an exact footprint is undecided too.
//!
//! Corridor ends come from the footprint's region skeleton; see
//! `corridor_end.rs`.

use axioval_ir::wording::Listed as _;
use std::sync::Arc;

use axiolid_core::{Point2, Point3};
use axiolid_overlay::{
    FillRule, OverlayInput, OverlayOperation, Polygon, RectangleError, Ring, minimum_area_rectangle,
};
use axioval_engine::{
    CentrePlacement, CorridorEndRequest, CorridorEnds, PlanAreaError, PlanCentre, PlanLength,
    PlanOutline, PlanRecess, PlanRecesses, PlanRectangle, PlanSection, PlanSpan, PlanSpanError,
    PlanSpanService, RectangleOrientation, SideDistanceRequest, SideDistances,
};
use axioval_ir::{Evidence, ObjectId, SourceId};

mod farthest;
mod kept;
mod recesses;
mod section;

use self::recesses::Bounded;
use self::section::{Known, Shared};
use crate::corridor_end::corridor_ends;
use crate::geometry::{AxiolidGeometry, Extent, ROUNDED_WITHIN, Triangle};
use crate::plan_area::{AxiolidPlanAreaService, Footprint, band, tolerance};
use crate::planar::{
    OVERLAY_SNAP, PlanarRefusal, footprint_polygons, hull_of, plan_footprint, plan_frame,
    plan_overlay, polygon_area, polygon_moments, ring_area, ring_segments,
};
use crate::walking_surface::coordinate_rounding;

/// A point in plan.
type Point = (f64, f64);

/// Measures plan spans of registered meshes using Axiolid.
#[derive(Debug)]
pub struct AxiolidPlanSpanService {
    footprints: AxiolidPlanAreaService,
    source: SourceId,
}

impl AxiolidPlanSpanService {
    /// Creates a service over the supplied geometry.
    ///
    /// Footprints are gathered as the plan-area service gathers them, so a
    /// declared group spans the union of its members.
    #[must_use]
    pub fn new(geometry: AxiolidGeometry, source: SourceId) -> Self {
        Self {
            footprints: AxiolidPlanAreaService::new(geometry, source.clone()),
            source,
        }
    }

    /// The objects of `listed` that do not lie apart from `region` in plan
    /// ([`AxiolidGeometry::near`]).
    pub(crate) fn near<'a>(&self, listed: &'a [ObjectId], region: &Extent) -> Vec<&'a ObjectId> {
        self.footprints.geometry().near(listed, region, true)
    }

    /// Whether the host declared the object bodiless.
    pub(crate) fn has_no_body(&self, object: &ObjectId) -> bool {
        self.footprints.has_no_body(object)
    }

    pub(crate) fn footprint(&self, object: &ObjectId) -> Result<Footprint, PlanSpanError> {
        self.footprints.measure(object).map_err(unread)
    }

    /// The object's footprint about `origin`, over settled corners where they
    /// rounded ([`AxiolidPlanAreaService::known`]).
    fn known(&self, object: &ObjectId, origin: [f64; 2]) -> Result<Footprint, PlanSpanError> {
        self.footprints.known(object, origin).map_err(unread)
    }

    /// The object's plan triangles and their deviation, whose union nobody
    /// asks for ([`AxiolidPlanAreaService::shadow`]).
    pub(crate) fn shadow(&self, object: &ObjectId) -> Result<(Vec<Triangle>, f64), PlanSpanError> {
        self.footprints.shadow(object).map_err(unread)
    }

    /// Boxes the object surely lies within, `None` where nothing bounds it.
    pub(crate) fn plan_boxes(&self, object: &ObjectId) -> Option<Vec<Extent>> {
        self.footprints.boxes(object)
    }

    /// What spans read of `object`'s footprint, kept for every pair it is in
    /// ([`kept::PlanShapes`]); its centre only with `centred`.
    fn shape(&self, object: &ObjectId, centred: bool) -> Result<Arc<kept::Shape>, PlanSpanError> {
        kept::shape(&self.footprints, object, centred)
    }

    /// The convex hull of `object`'s footprint, refused when it has no point.
    fn hull(object: &ObjectId, footprint: &Footprint) -> Result<Vec<Point>, PlanSpanError> {
        let hull = convex_hull(&footprint.soup);
        if hull.is_empty() {
            return Err(PlanSpanError::Unavailable(message!(
                "{object} has no footprint (no body)",
                object
            )));
        }
        Ok(hull)
    }

    /// The centroid of `object`'s footprint and how far the true one can lie
    /// from it.
    fn centre(
        object: &ObjectId,
        footprint: &Footprint,
        hull: &[Point],
    ) -> Result<(Point, f64), PlanSpanError> {
        Self::located(object, footprint, hull).map(|(centre, slack, _)| (centre, slack))
    }

    /// The centroid of a footprint and how far the true one may lie from it.
    pub(crate) fn centre_of(
        object: &ObjectId,
        footprint: &Footprint,
    ) -> Result<(Point, f64), PlanSpanError> {
        let hull = Self::hull(object, footprint)?;
        Self::centre(object, footprint, &hull)
    }

    /// As [`Self::centre`], with the measured footprint's polygons.
    fn located(
        object: &ObjectId,
        footprint: &Footprint,
        hull: &[Point],
    ) -> Result<(Point, f64, Vec<Polygon>), PlanSpanError> {
        let tolerance = tolerance()
            .map_err(|_| PlanSpanError::Unavailable("invalid overlay tolerance".into()))?;
        let polygons = footprint_polygons(&footprint.soup, tolerance).ok_or_else(|| {
            PlanSpanError::Unavailable(message!(
                "the footprint of {object} cannot be computed",
                object
            ))
        })?;
        let (area, x, y) = polygons
            .iter()
            .map(polygon_moments)
            .fold((0.0, 0.0, 0.0), |(a, x, y), (pa, px, py)| {
                (a + pa, x + px, y + py)
            });
        if area <= 0.0 {
            return Err(PlanSpanError::Unavailable(message!(
                "{object}'s footprint has no area, so it has no centre",
                object
            )));
        }
        let centre = (x / area, y / area);
        if footprint.deviation == 0.0 {
            return Ok((centre, 0.0, polygons));
        }
        let slack = band(footprint.perimeter, footprint.deviation);
        if area <= slack {
            return Err(PlanSpanError::Unavailable(message!(
                "{object}'s footprint is too small for its chord deviation to bound its centre",
                object
            )));
        }
        let reach = hull
            .iter()
            .map(|point| distance(*point, centre))
            .fold(0.0, f64::max);
        Ok((
            centre,
            slack * (reach + footprint.deviation) / (area - slack),
            polygons,
        ))
    }

    fn length(
        &self,
        measured: f64,
        slack: f64,
        locator: String,
    ) -> Result<PlanLength, PlanSpanError> {
        if slack == 0.0 {
            return PlanLength::try_new(
                measured,
                measured,
                Evidence::exact(self.source.clone(), locator),
            );
        }
        PlanLength::try_new(
            (measured - slack).max(0.0),
            measured + slack,
            Evidence {
                source: self.source.clone(),
                locator,
                exact: false,
                witness: None,
                place: None,
            },
        )
    }

    /// A length in `[lower, upper]` metres, exact exactly when a point.
    fn interval(
        &self,
        (lower, upper): (f64, f64),
        locator: String,
    ) -> Result<PlanLength, PlanSpanError> {
        #[allow(clippy::float_cmp)]
        let exact = lower == upper;
        PlanLength::try_new(
            lower,
            upper,
            Evidence {
                source: self.source.clone(),
                locator,
                exact,
                witness: None,
                place: None,
            },
        )
    }
}

/// Why a footprint could not be read, as this service states it.
fn unread(error: PlanAreaError) -> PlanSpanError {
    match error {
        PlanAreaError::UnknownObject(object) => PlanSpanError::UnknownObject(object),
        PlanAreaError::Unavailable(reason) => PlanSpanError::Unavailable(reason),
        other => PlanSpanError::Unavailable(other.to_string()),
    }
}

/// How far, in radians, an axis fixed by two corners `2 * long` apart can
/// turn when each corner may move by `error`: a quarter turn when the
/// corners may meet.
fn axis_error(long: f64, error: f64) -> f64 {
    if error == 0.0 {
        return 0.0;
    }
    if long <= error {
        return std::f64::consts::FRAC_PI_2;
    }
    (error / (long - error)).min(1.0).asin()
}

/// A `(lower, upper)` interval of lengths.
trait Widened {
    /// The interval grown by `margin` each way, never below zero.
    fn widened(self, margin: f64) -> Self;
}

impl Widened for (f64, f64) {
    fn widened(self, margin: f64) -> Self {
        ((self.0 - margin).max(0.0), self.1 + margin)
    }
}

/// `a + b` rounded, and its rounding error, exactly (two-sum).
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let back = sum - a;
    (sum, (a - (sum - back)) + (b - back))
}

/// Half of `high - low`, as an interval holding the exact value.
fn half_width((low, high): (f64, f64)) -> (f64, f64) {
    let (difference, error) = two_sum(high, -low);
    let (lower, upper) = if error > 0.0 {
        (difference, difference.next_up())
    } else if error < 0.0 {
        (difference.next_down(), difference)
    } else {
        (difference, difference)
    };
    (0.5 * lower.max(0.0), 0.5 * upper)
}

/// The midpoint of `low` and `high`, and how far the exact one can lie
/// from it.
fn midpoint((low, high): (f64, f64)) -> (f64, f64) {
    let (sum, error) = two_sum(low, high);
    let radius = if error == 0.0 {
        0.0
    } else {
        0.5 * (sum.next_up() - sum)
    };
    (0.5 * sum, radius)
}

/// The least-area rectangle enclosing a set of plan points, every value
/// bounded: the one rectangle `measure_rectangle`, sections and the shelf
/// layout all use.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Enclosing {
    /// The measured centre.
    pub(crate) centre: [f64; 2],
    /// How far the true centre can lie from [`Self::centre`].
    pub(crate) radius: f64,
    /// Two unit axes, the second the first turned a quarter
    /// counter-clockwise.
    pub(crate) axes: [[f64; 2]; 2],
    /// How far, in radians, each true axis can be turned.
    pub(crate) turn: f64,
    /// `(lower, upper)` half extents along the axes.
    pub(crate) halves: [(f64, f64); 2],
    /// How well the orientation is known.
    pub(crate) orientation: RectangleOrientation,
}

impl Enclosing {
    /// The short and the long side, each `(lower, upper)`: only for a
    /// unique orientation, since another rectangle of least area may have
    /// other sides.
    pub(crate) fn sides(&self) -> Option<[(f64, f64); 2]> {
        if self.orientation != RectangleOrientation::Unique {
            return None;
        }
        let [(a0, a1), (b0, b1)] = self.halves;
        Some([
            (2.0 * a0.min(b0), 2.0 * a1.min(b1)),
            (2.0 * a0.max(b0), 2.0 * a1.max(b1)),
        ])
    }
}

/// The rectangle the kernel chose, with its half extents as numbers.
struct Chosen {
    axes: [[f64; 2]; 2],
    centre: [f64; 2],
    halves: [f64; 2],
}

/// What the other near-least orientations of a footprint say of the chosen
/// rectangle.
enum Merged {
    /// No other orientation encloses the footprint with a different
    /// rectangle: nothing to merge.
    Alone,
    /// Every orientation of near-least area has the chosen rectangle within
    /// the rounding bound; the chosen one's intervals grow to hold theirs.
    Agree {
        /// The farthest another rectangle's centre lies from the chosen one.
        centre_gap: f64,
        /// How far, in radians, another's axes lie from the chosen ones
        /// (up to quarter turns), with their own rounding.
        turn_gap: f64,
        /// The half extents of the others, each `(lower, upper)`, in the
        /// order of the chosen rectangle's axes.
        halves: [(f64, f64); 2],
    },
    /// Another orientation of near-least area encloses the footprint with
    /// a rectangle of other sides (or other axes): the orientation is tied.
    Differ,
}

/// Whether the least-area orientation is one, once the rounding of the
/// footprint's own coordinates is counted.
///
/// The kernel decides the least area exactly, over the coordinates it is
/// given. A building turned against the project's axes places a plain
/// rectangle's corners with rounding (`placement_rounding`, 16 machine
/// epsilons of the largest coordinate `M`, about 1e-15 m at 10 m), so the
/// four corners are not exactly a rectangle: the orientation along one edge
/// and the one along the next, a quarter turn on, enclose slightly different
/// areas, or by chance exactly equal ones that the kernel counts as two
/// orientations. Either way the same rectangle is meant.
///
/// Each corner lies within `16 ε M` of the exact one, so a side (a
/// difference of two projections) within `32 ε M` of the exact side and two
/// measurements of one side within `64 ε M` of each other: the bound `e`
/// used here, for half extents too (generous by two), and it is the kernel's
/// own fallback bound for a rotated rectangle's rounding. Every hull edge is
/// tried as an orientation, with its rectangle's half extents `h`, and one
/// is near least when its area `4 h0 h1` lies within `4 e (h0 + h1 + l0 +
/// l1) + 8 e^2` of the least one `l`: each of the four half extents moving
/// by `e`. The near-least orientations are one if their half extents agree
/// within `4 e` (in some order; that area admits a shorter half extent up to
/// `2 e (1 + short / long)` off, at most `4 e`) and their axes agree up to quarter turns
/// within twice the axis error `e` allows over the shorter side, the least
/// certain edge an orientation is read from; otherwise they are tied.
///
/// `tied` says the kernel counted several orientations. Half extents that
/// come out equal to the last digit do not settle that count: the axes
/// still decide whether it is one rectangle.
fn merge_near_ties(points: &[Point2], chosen: &Chosen, tied: bool) -> Merged {
    let hull = hull_of(points.iter().map(|p| (p.x, p.y)).collect());
    if hull.len() < 3 {
        return Merged::Alone;
    }
    let size = hull
        .iter()
        .fold(0.0_f64, |size, (x, y)| size.max(x.abs()).max(y.abs()));
    let e = 64.0 * f64::EPSILON * size;
    let mut found = Vec::with_capacity(hull.len());
    for (index, a) in hull.iter().enumerate() {
        let b = hull[(index + 1) % hull.len()];
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        if length == 0.0 {
            continue;
        }
        let u = [dx / length, dy / length];
        let v = [-u[1], u[0]];
        let span = |axis: [f64; 2]| {
            hull.iter()
                .map(|p| p.0 * axis[0] + p.1 * axis[1])
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), t| {
                    (low.min(t), high.max(t))
                })
        };
        let ((u0, u1), (v0, v1)) = (span(u), span(v));
        let (mu, mv) = (f64::midpoint(u0, u1), f64::midpoint(v0, v1));
        found.push((
            [u, v],
            [u[0] * mu + v[0] * mv, u[1] * mu + v[1] * mv],
            [0.5 * (u1 - u0), 0.5 * (v1 - v0)],
        ));
    }
    let area = |halves: &[f64; 2]| 4.0 * halves[0] * halves[1];
    let Some(least) = found
        .iter()
        .min_by(|a, b| area(&a.2).total_cmp(&area(&b.2)))
        .map(|least| least.2)
    else {
        return Merged::Alone;
    };
    let near: Vec<_> = found
        .iter()
        .filter(|(_, _, h)| {
            let slack = 4.0 * e * (h[0] + h[1] + least[0] + least[1]) + 8.0 * e * e;
            area(h) <= area(&least) + slack
        })
        .collect();
    let sorted = |h: &[f64; 2]| [h[0].min(h[1]), h[0].max(h[1])];
    #[allow(clippy::float_cmp)]
    let identical = near.iter().all(|(_, _, h)| sorted(h) == sorted(&least));
    let [short, long] = sorted(&chosen.halves);
    let allowed = 2.0 * axis_error(short, e);
    let (mut centre_gap, mut turn_gap) = (0.0_f64, 0.0_f64);
    let mut merged = [(f64::INFINITY, f64::NEG_INFINITY); 2];
    for (axes, centre, h) in near {
        let (own, other) = (sorted(h), sorted(&least));
        if (own[0] - other[0]).abs() > 4.0 * e || (own[1] - other[1]).abs() > 4.0 * e {
            return Merged::Differ;
        }
        let u = chosen.axes[0];
        let angle = (u[0] * axes[0][1] - u[1] * axes[0][0])
            .atan2(u[0] * axes[0][0] + u[1] * axes[0][1])
            .rem_euclid(std::f64::consts::FRAC_PI_2);
        let angle = angle.min(std::f64::consts::FRAC_PI_2 - angle);
        if angle > allowed {
            return Merged::Differ;
        }
        turn_gap = turn_gap.max(angle);
        centre_gap =
            centre_gap.max((centre[0] - chosen.centre[0]).hypot(centre[1] - chosen.centre[1]) + e);
        // Pair each half extent with the chosen one it is nearer to.
        let straight = (h[0] - chosen.halves[0]).abs() + (h[1] - chosen.halves[1]).abs();
        let crossed = (h[0] - chosen.halves[1]).abs() + (h[1] - chosen.halves[0]).abs();
        let paired = if straight <= crossed {
            [h[0], h[1]]
        } else {
            [h[1], h[0]]
        };
        for (slot, value) in merged.iter_mut().zip(paired) {
            *slot = (slot.0.min(value - e).max(0.0), slot.1.max(value + e));
        }
    }
    if identical && !tied {
        return Merged::Alone;
    }
    Merged::Agree {
        centre_gap,
        turn_gap: turn_gap + axis_error(long, e),
        halves: merged,
    }
}

/// How far each corner of a footprint may lie off where it was before it was
/// rounded to single precision ([`coordinate_rounding`]).
fn corner_rounding(points: &[Point2]) -> f64 {
    let corners: Vec<Point3> = points.iter().map(|p| Point3::new(p.x, p.y, 0.0)).collect();
    coordinate_rounding(corners.iter())
}

/// The farthest, in radians, the orientations a rounded footprint may have
/// may lie apart, or one of them from the chosen: past it they are not one.
const ONE_ORIENTATION: f64 = 1e-3;

/// The least-area rectangle of every shape within `deviation` of the plan
/// hull of `points`, as one: `None` where they may have several.
///
/// Write `w(t)` for the extent of the measured hull along the direction at
/// angle `t`, `A(t) = w(t) w(t + 90°)` for the area of its enclosing
/// rectangle, `D` for its diameter and `d` for `deviation`.
///
/// 1. A shape within `d` of the hull has every extent within `2d` of it. So
///    its least area is at most `(u + 2d)(v + 2d)` for the measured least
///    rectangle `u × v`, and at the angle `t` where it takes it, `A(t) <=
///    (u + 2d)(v + 2d) + 4dD =: T`, every extent being at most `D`.
/// 2. `A` has period 90°. Between two neighbouring angles at which a
///    rectangle's side lies along a hull edge, the corners it rests on are
///    fixed, and `A` is `p cos(t - a) q cos(t - b)`, half `p q (cos(2t - a -
///    b) + cos(a - b))`: with both extents positive, `2t - a - b` stays
///    within half a turn of zero, where the cosine first rises and then
///    falls. Hence where `A` exceeds `T` at two points of such a stretch it
///    does between them.
/// 3. So for a `reach` with `A > T` at that distance inside both ends of
///    every stretch longer than twice it, every `t` with `A(t) <= T` lies
///    within `2 * reach` of an edge angle with `A <= T`. The reach is sought by
///    doubling, up to `most_turn`.
/// 4. An extent changes by at most `D` per radian. So the sides of the
///    shape's rectangle lie within `2 D reach + 2d` of those at such an edge
///    angle, its centre, two midpoints of such extents along turned axes, within three times that,
///    and its axes within `2 * reach`.
///
/// The hull over all those edge angles, their quarter turns matched, holds
/// the true rectangle; they are one orientation where none lies farther
/// than `most_turn` from the chosen one: [`ONE_ORIENTATION`] for corners that
/// rounded.
fn rounded_rectangle(
    points: &[Point2],
    chosen: &Chosen,
    deviation: f64,
    most_turn: f64,
) -> Option<Enclosing> {
    use std::f64::consts::FRAC_PI_2;
    let hull = hull_of(points.iter().map(|p| (p.x, p.y)).collect());
    if hull.len() < 3 {
        return None;
    }
    let diameter = farthest(&hull, &hull);
    // The rounding of the projections below counts as deviation.
    let size = hull
        .iter()
        .fold(0.0_f64, |size, (x, y)| size.max(x.abs()).max(y.abs()));
    let deviation = deviation + 64.0 * f64::EPSILON * size;
    let span = |[x, y]: [f64; 2]| {
        hull.iter()
            .map(|p| p.0 * x + p.1 * y)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), t| {
                (low.min(t), high.max(t))
            })
    };
    let at = |angle: f64| {
        let (sin, cos) = angle.sin_cos();
        [span([cos, sin]), span([-sin, cos])]
    };
    let area = |[u, v]: [(f64, f64); 2]| (u.1 - u.0) * (v.1 - v.0);
    let mut edges: Vec<f64> = (0..hull.len())
        .map(|index| {
            let (a, b) = (hull[index], hull[(index + 1) % hull.len()]);
            (b.1 - a.1).atan2(b.0 - a.0).rem_euclid(FRAC_PI_2)
        })
        .collect();
    edges.sort_by(f64::total_cmp);
    let least = edges
        .iter()
        .map(|angle| at(*angle))
        .min_by(|a, b| area(*a).total_cmp(&area(*b)))?;
    let grown = |(low, high): (f64, f64)| high - low + 2.0 * deviation;
    let most = grown(least[0]) * grown(least[1]) + 4.0 * deviation * diameter;
    let mut reach = 4.0 * deviation / diameter;
    let clear = |reach: f64| {
        (0..edges.len()).all(|index| {
            let start = edges[index];
            let end = edges
                .get(index + 1)
                .copied()
                .unwrap_or(edges[0] + FRAC_PI_2);
            end - start <= 2.0 * reach
                || (area(at(start + reach)) > most && area(at(end - reach)) > most)
        })
    };
    while !clear(reach) {
        reach *= 2.0;
        if reach > most_turn {
            return None;
        }
    }
    let own = chosen.axes[0][1].atan2(chosen.axes[0][0]);
    let (mut turn, mut radius) = (0.0_f64, 0.0_f64);
    let mut halves = [(f64::INFINITY, f64::NEG_INFINITY); 2];
    let slack = diameter.mul_add(2.0 * reach, 2.0 * deviation);
    for angle in edges.into_iter().filter(|angle| area(at(*angle)) <= most) {
        // The quarter turn that brings this rectangle's axes nearest to the
        // chosen ones.
        let quarters = ((own - angle) / FRAC_PI_2).round();
        let angle = quarters.mul_add(FRAC_PI_2, angle);
        turn = turn.max((angle - own).abs());
        let sides = at(angle);
        let (sin, cos) = angle.sin_cos();
        let [u, v] = sides.map(|(low, high)| f64::midpoint(low, high));
        let centre = [u.mul_add(cos, -(v * sin)), u.mul_add(sin, v * cos)];
        radius = radius.max((centre[0] - chosen.centre[0]).hypot(centre[1] - chosen.centre[1]));
        for (half, (low, high)) in halves.iter_mut().zip(sides) {
            let extent = high - low;
            *half = (
                half.0.min(0.5 * (extent - slack)).max(0.0),
                half.1.max(f64::midpoint(extent, slack)),
            );
        }
    }
    let turn = turn + 2.0 * reach;
    (turn <= most_turn).then_some(Enclosing {
        centre: chosen.centre,
        radius: radius + 3.0 * slack,
        axes: chosen.axes,
        turn,
        halves,
        orientation: RectangleOrientation::Unique,
    })
}

/// Coordinates from which a rectangle is taken about a point of its own
/// footprint, as a band footprint is.
const LOCAL_FROM: f64 = 1.0e5;

/// The least-area rectangle around `points`, as [`rectangle_near`] takes it,
/// about a plan point of their own where they lie [`LOCAL_FROM`] out: moving
/// them there is exact (every coordinate is within a factor of two of the
/// point's), and moving the centre back rounds by what its radius is grown.
pub(crate) fn least_area_rectangle(
    points: &[Point2],
    deviation: f64,
) -> Result<Enclosing, RectangleError> {
    let origin = |axis: fn(&Point2) -> f64| {
        points
            .first()
            .map(axis)
            .filter(|value| value.abs() >= LOCAL_FROM)
            .map_or(0.0, f64::floor)
    };
    let (x, y) = (origin(|p| p.x), origin(|p| p.y));
    if x == 0.0 && y == 0.0 {
        return rectangle_near(points, deviation);
    }
    let near: Vec<Point2> = points
        .iter()
        .map(|p| Point2::new(p.x - x, p.y - y))
        .collect();
    let rectangle = rectangle_near(&near, deviation)?;
    let ((cx, ex), (cy, ey)) = (
        two_sum(rectangle.centre[0], x),
        two_sum(rectangle.centre[1], y),
    );
    Ok(Enclosing {
        centre: [cx, cy],
        radius: rectangle.radius + ex.abs() + ey.abs(),
        ..rectangle
    })
}

/// The least-area rectangle around `points`, lying within `deviation` of
/// the true shape's vertices: a positive deviation widens the centre and
/// the half extents and leaves the orientation unproven unless it is no more
/// than rounding ([`ROUNDED_WITHIN`]), and several orientations of least
/// area are tied, unless they are one for corners rounded to single precision ([`rounded_rectangle`], strict first as every
/// such reading, [`coordinate_rounding`]).
fn rectangle_near(points: &[Point2], deviation: f64) -> Result<Enclosing, RectangleError> {
    let measured = minimum_area_rectangle(points)?;
    let rectangle = measured.rectangle;
    let mut orientation = if deviation > 0.0 {
        RectangleOrientation::Unproven
    } else if measured.evidence.minimal_orientations > 1 {
        RectangleOrientation::Tied
    } else {
        RectangleOrientation::Unique
    };
    let axes = rectangle.axes.map(|axis| [axis.x, axis.y]);
    // Along the coordinate axes nothing is turned: the extremes are input
    // coordinates, and only their differences and sums round.
    #[allow(clippy::float_cmp)]
    let (centre, mut radius, mut halves, mut turn) = if axes[0] == [1.0, 0.0] {
        let extremes = |coordinate: fn(&Point2) -> f64| {
            points
                .iter()
                .map(coordinate)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
                    (low.min(value), high.max(value))
                })
        };
        let (x, y) = (extremes(|p| p.x), extremes(|p| p.y));
        let (cx, rx) = midpoint(x);
        let (cy, ry) = midpoint(y);
        ([cx, cy], rx + ry, [half_width(x), half_width(y)], 0.0)
    } else {
        let error = measured.evidence.error;
        let [a, b] = rectangle.half_extents;
        (
            [rectangle.centre.x, rectangle.centre.y],
            error,
            [(a, a).widened(error), (b, b).widened(error)],
            axis_error(a.max(b), error),
        )
    };
    let chosen = Chosen {
        axes,
        centre,
        halves: [
            f64::midpoint(halves[0].0, halves[0].1),
            f64::midpoint(halves[1].0, halves[1].1),
        ],
    };
    // Within what a mesh far out rounded by, then as corners rounded before.
    if deviation > 0.0
        && deviation <= ROUNDED_WITHIN
        && let Some(rounded) = rounded_rectangle(points, &chosen, deviation, ONE_ORIENTATION)
            .or_else(|| {
                rounded_rectangle(
                    points,
                    &chosen,
                    deviation + corner_rounding(points),
                    ONE_ORIENTATION,
                )
            })
    {
        return Ok(rounded);
    }
    if deviation == 0.0 {
        let tied = orientation == RectangleOrientation::Tied;
        match merge_near_ties(points, &chosen, tied) {
            Merged::Alone => {}
            Merged::Agree {
                centre_gap,
                turn_gap,
                halves: merged,
            } => {
                // The tie was rounding: every near-least orientation has
                // the same rectangle within the rounding bound, so it is
                // one orientation, and the measurement covers all of them.
                orientation = RectangleOrientation::Unique;
                radius += centre_gap;
                turn += turn_gap;
                for (half, other) in halves.iter_mut().zip(merged) {
                    *half = (half.0.min(other.0), half.1.max(other.1));
                }
            }
            Merged::Differ => orientation = RectangleOrientation::Tied,
        }
        if orientation == RectangleOrientation::Tied {
            let rounding = corner_rounding(points);
            if let Some(rounded) = rounded_rectangle(points, &chosen, rounding, ONE_ORIENTATION) {
                return Ok(rounded);
            }
        }
    }
    Ok(Enclosing {
        centre,
        radius: radius + deviation,
        axes,
        turn,
        halves: halves.map(|half| half.widened(deviation)),
        orientation,
    })
}

/// Whether `point` lies inside the polygons, outside them, or too close to
/// a boundary edge (within `margin`) to tell.
fn placement(polygons: &[Polygon], point: Point, margin: f64) -> CentrePlacement {
    let rings = || {
        polygons
            .iter()
            .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
    };
    let nearest = rings()
        .flat_map(ring_segments)
        .map(|(a, b)| segment_distance(point, (a.x, a.y), (b.x, b.y)))
        .fold(f64::INFINITY, f64::min);
    if nearest <= margin {
        return CentrePlacement::Undecided;
    }
    let inside = polygons.iter().any(|polygon| {
        encloses(&polygon.outer, point) && !polygon.holes.iter().any(|hole| encloses(hole, point))
    });
    if inside {
        CentrePlacement::Inside
    } else {
        CentrePlacement::Outside
    }
}

/// Whether a point off the ring's boundary lies inside it (crossing count).
fn encloses(ring: &Ring, (x, y): Point) -> bool {
    let mut inside = false;
    for (a, b) in ring_segments(ring) {
        if (a.y > y) != (b.y > y) && x < a.x + (y - a.y) * (b.x - a.x) / (b.y - a.y) {
            inside = !inside;
        }
    }
    inside
}

/// The distance from `point` to the segment from `a` to `b`.
fn segment_distance(point: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        (((point.0 - a.0) * dx + (point.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    distance(point, (a.0 + t * dx, a.1 + t * dy))
}

fn distance(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// The convex hull of the triangles' plan vertices, with collinear points
/// dropped; a segment's hull is its two ends.
fn convex_hull(triangles: &[Triangle]) -> Vec<Point> {
    hull_of(
        triangles
            .iter()
            .flatten()
            .map(|point| (point.x, point.y))
            .collect(),
    )
}

/// Pockets shallower than this are not reported as recesses: the overlay
/// rounds its output to a grid (axiolid/kernel#173), which can bend a
/// straight wall by about `1.5e-8` of the plan's extent.
const RECESS_RESOLUTION: f64 = 1e-6;

/// A recess: its mouth's ends, its width and its depth.
type Pocket = (Point, Point, f64, f64);

/// The recesses of polygons' outer boundaries against their convex hulls.
///
/// On a simple counter-clockwise outer ring, the ring vertices on the hull's
/// boundary (its vertices, and ring vertices lying on its edges) follow the
/// hull in order. Between two consecutive ones, any further ring vertices
/// bound a pocket; its mouth joins the two, which lie on one hull edge, since
/// a hull vertex between them would be a boundary vertex between them. The
/// depth is the farthest pocket vertex from the mouth's line: distance to a
/// line is linear on each side of it, so a vertex attains it. Holes are
/// enclosed courtyards, not recesses, and are not walked.
fn pockets(polygons: &[Polygon]) -> Vec<Pocket> {
    let mut found = Vec::new();
    for polygon in polygons {
        let mut ring: Vec<Point> = polygon.outer.points.iter().map(|p| (p.x, p.y)).collect();
        let signed: f64 = (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                a.0 * b.1 - b.0 * a.1
            })
            .sum();
        if signed < 0.0 {
            ring.reverse();
        }
        let hull = hull_of(ring.clone());
        if hull.len() < 3 {
            continue;
        }
        let on_hull: Vec<usize> = (0..ring.len())
            .filter(|index| {
                let point = ring[*index];
                hull.contains(&point)
                    || (0..hull.len()).any(|edge| {
                        segment_distance(point, hull[edge], hull[(edge + 1) % hull.len()])
                            <= RECESS_RESOLUTION
                    })
            })
            .collect();
        for (position, &start) in on_hull.iter().enumerate() {
            let end = on_hull[(position + 1) % on_hull.len()];
            let (a, b) = (ring[start], ring[end]);
            let width = distance(a, b);
            if width <= 0.0 {
                continue;
            }
            let mut index = (start + 1) % ring.len();
            let mut depth = 0.0_f64;
            while index != end {
                let p = ring[index];
                let cross = (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
                depth = depth.max(cross.abs() / width);
                index = (index + 1) % ring.len();
            }
            if depth > RECESS_RESOLUTION {
                found.push((a, b, width, depth));
            }
        }
    }
    found
}

/// The largest distance between a point of `first` and a point of `second`.
fn farthest(first: &[Point], second: &[Point]) -> f64 {
    first
        .iter()
        .flat_map(|a| second.iter().map(move |b| distance(*a, *b)))
        .fold(0.0, f64::max)
}

crate::content::measured_content!(
    AxiolidPlanSpanService,
    |service| service.footprints.geometry(),
    service.footprints.state("plan-span")
);

impl PlanSpanService for AxiolidPlanSpanService {
    fn content(&self) -> Option<&dyn axioval_engine::MeasuredContent> {
        Some(self)
    }

    fn measure_diameter(&self, object: &ObjectId) -> Result<PlanLength, PlanSpanError> {
        let shape = self.shape(object, false)?;
        let hull = shape.hull.as_ref().map_err(Clone::clone)?;
        self.length(
            farthest(hull, hull),
            2.0 * shape.deviation,
            locator!("plan-diameter:{object}", object),
        )
    }

    fn measure_span(
        &self,
        first: &ObjectId,
        second: &ObjectId,
        between: PlanSpan,
    ) -> Result<PlanLength, PlanSpanError> {
        let centred = matches!(between, PlanSpan::Centres);
        let one = self.shape(first, centred)?;
        let other = self.shape(second, centred)?;
        let one_hull = one.hull.as_ref().map_err(Clone::clone)?;
        let other_hull = other.hull.as_ref().map_err(Clone::clone)?;
        let locator = locator!(
            "plan-span:{between}:{first}:{second}",
            between = between.name(),
            first,
            second
        );
        match between {
            PlanSpan::Farthest => self.length(
                farthest(one_hull, other_hull),
                one.deviation + other.deviation,
                locator,
            ),
            PlanSpan::Centres => {
                let (a, a_slack) = one.centre()?;
                let (b, b_slack) = other.centre()?;
                self.length(distance(a, b), a_slack + b_slack, locator)
            }
        }
    }

    fn measure_centre(&self, object: &ObjectId) -> Result<PlanCentre, PlanSpanError> {
        let footprint = self.footprint(object)?;
        let hull = Self::hull(object, &footprint)?;
        let (centre, slack, polygons) = Self::located(object, &footprint, &hull)?;
        let placement = placement(&polygons, centre, slack + footprint.deviation);
        // Reported in model coordinates (#372).
        let shown = self
            .footprints
            .local_origin(&object.source)
            .to_model([centre.0, centre.1]);
        let locator = locator!(
            "plan-centre:{object}:({shown:.6},{shown_2:.6}):{boundary}",
            object,
            shown = shown[0],
            shown_2 = shown[1],
            boundary = match placement {
                CentrePlacement::Inside => "inside",
                CentrePlacement::Outside => "outside",
                CentrePlacement::Undecided => "on-boundary",
            }
        );
        let evidence = Evidence {
            source: object.source.clone(),
            locator,
            exact: slack == 0.0,
            witness: None,
            place: None,
        };
        PlanCentre::try_new(
            object.clone(),
            [centre.0, centre.1],
            slack,
            placement,
            evidence,
        )
    }

    fn measure_rectangle(&self, object: &ObjectId) -> Result<PlanRectangle, PlanSpanError> {
        // Its corners alone decide it, whatever their union.
        let (soup, deviation) = self.footprints.shadow(object).map_err(unread)?;
        let points: Vec<Point2> = soup
            .iter()
            .flatten()
            .map(|point| Point2::new(point.x, point.y))
            .collect();
        let Enclosing {
            centre,
            radius: slack,
            axes,
            turn,
            halves,
            orientation,
        } = least_area_rectangle(&points, deviation).map_err(|error| match error {
            RectangleError::Empty => {
                PlanSpanError::Unavailable(message!("{object} has no footprint (no body)", object))
            }
            _ => PlanSpanError::InvalidMeasurement,
        })?;
        #[allow(clippy::float_cmp)]
        let exact = slack == 0.0
            && turn == 0.0
            && halves.iter().all(|(low, high)| low == high)
            && orientation == RectangleOrientation::Unique;
        let shown = self
            .footprints
            .local_origin(&object.source)
            .to_model([centre[0], centre[1]]);
        let locator = locator!(
            "plan-rectangle:{object}:({shown:.6},{shown_2:.6}):{orientation}",
            object,
            shown = shown[0],
            shown_2 = shown[1],
            orientation = orientation.name()
        );
        let evidence = Evidence {
            source: object.source.clone(),
            locator,
            exact,
            witness: None,
            place: None,
        };
        PlanRectangle::try_new(
            object.clone(),
            centre,
            slack,
            axes,
            turn,
            halves,
            orientation,
            evidence,
        )
    }
    fn measure_farthest_place(
        &self,
        request: &axioval_engine::FarthestPlaceRequest,
    ) -> Result<axioval_engine::FarthestPlace, PlanSpanError> {
        self.farthest_place(request)
    }

    fn measure_outline(&self, object: &ObjectId) -> Result<PlanOutline, PlanSpanError> {
        let about = self.footprints.origin_of(object);
        let footprint = self.known(object, about)?;
        let polygons = Self::polygons(object, &footprint.soup)?;
        if polygons.is_empty() {
            return Err(PlanSpanError::Unavailable(message!(
                "{object} has no footprint (no body)",
                object
            )));
        }
        let rings: Vec<Vec<[f64; 2]>> = polygons
            .iter()
            .flat_map(|polygon| {
                std::iter::once((&polygon.outer, 1.0))
                    .chain(polygon.holes.iter().map(|hole| (hole, -1.0)))
            })
            .map(|(ring, side)| {
                let mut points: Vec<[f64; 2]> = ring
                    .points
                    .iter()
                    .map(|point| [point.x + about[0], point.y + about[1]])
                    .collect();
                if side * ring_area(ring) < 0.0 {
                    points.reverse();
                }
                points
            })
            .collect();
        // The overlay's grid moves corners beside the deviation, and adding
        // the origin back rounds them.
        let magnitude = polygons
            .iter()
            .flat_map(|polygon| &polygon.outer.points)
            .flat_map(|point| [point.x.abs(), point.y.abs()])
            .fold(1.0, f64::max);
        let within = footprint.deviation
            + OVERLAY_SNAP * magnitude
            + 4.0 * f64::EPSILON * (magnitude + about[0].abs().max(about[1].abs()));
        let locator = locator!("plan-outline:{object}:{rings}", object, rings = rings.len());
        PlanOutline::try_new(
            object.clone(),
            rings,
            within,
            Evidence {
                source: object.source.clone(),
                locator,
                exact: footprint.deviation == 0.0,
                witness: None,
                place: None,
            },
        )
    }
    fn measure_recesses(&self, object: &ObjectId) -> Result<PlanRecesses, PlanSpanError> {
        let about = self.footprints.origin_of(object);
        let footprint = self.known(object, about)?;
        let polygons = Self::polygons(object, &footprint.soup)?;
        if polygons.is_empty() {
            return Err(PlanSpanError::Unavailable(message!(
                "{object} has no footprint (no body)",
                object
            )));
        }
        let mut recesses = Vec::new();
        let origin = self.footprints.local_origin(&object.source);
        let found: Vec<Bounded> = if footprint.deviation > 0.0 {
            recesses::recesses(&polygons, footprint.deviation, footprint.is_rounded()).map_err(
                |why| {
                    PlanSpanError::Unavailable(message!(
                        "{object} {inexact}, known within {deviation} m: {why}",
                        object,
                        inexact = footprint.inexact(),
                        deviation = format!("{:.1e}", footprint.deviation),
                        why
                    ))
                },
            )?
        } else {
            pockets(&polygons)
                .into_iter()
                .map(|(a, b, width, depth)| Bounded {
                    mouth: [a, b],
                    width: (width, width),
                    depth: (depth, depth),
                })
                .collect()
        };
        for Bounded {
            mouth: [a, b],
            width,
            depth,
        } in found
        {
            let [a, b] = [a, b].map(|(x, y)| (x + about[0], y + about[1]));
            let (shown_a, shown_b) = (origin.to_model([a.0, a.1]), origin.to_model([b.0, b.1]));
            let locator = locator!(
                "plan-recess:{object}:\
                 ({shown_a:.6},{shown_a_2:.6})-({shown_b:.6},{shown_b_2:.6})",
                object,
                shown_a = shown_a[0],
                shown_a_2 = shown_a[1],
                shown_b = shown_b[0],
                shown_b_2 = shown_b[1]
            );
            recesses.push(PlanRecess::try_new(
                [[a.0, a.1], [b.0, b.1]],
                self.interval(width, locator!("{locator}:width", locator))?,
                self.interval(depth, locator!("{locator}:depth", locator))?,
            )?);
        }
        let locator = locator!(
            "plan-recesses:{object}:{recesses}",
            object,
            recesses = recesses.len()
        );
        PlanRecesses::try_new(
            object.clone(),
            recesses,
            Evidence {
                source: object.source.clone(),
                locator,
                exact: footprint.deviation == 0.0,
                witness: None,
                place: None,
            },
        )
    }

    fn measure_section(&self, objects: &[ObjectId]) -> Result<PlanSection, PlanSpanError> {
        let tolerance = tolerance()
            .map_err(|_| PlanSpanError::Unavailable("invalid overlay tolerance".into()))?;
        // The section is one place, so all are measured about one point.
        let about = objects
            .first()
            .map_or([0.0, 0.0], |object| self.footprints.origin_of(object));
        let mut footprints = Vec::with_capacity(objects.len());
        for object in objects {
            let footprint = self.known(object, about)?;
            let polygons = Self::polygons(object, &footprint.soup)?;
            if polygons.is_empty() {
                return Err(PlanSpanError::Unavailable(message!(
                    "{object} has no footprint (no body)",
                    object
                )));
            }
            footprints.push((footprint, polygons));
        }
        if footprints.iter().any(|(known, _)| known.deviation > 0.0) {
            return self.bounded_section(objects, footprints, tolerance);
        }
        let mut section: Option<Vec<Polygon>> = None;
        for (_, own) in &footprints {
            section = Some(match section {
                None => own.clone(),
                Some(current) if current.is_empty() => current,
                Some(current) => match intersect(current, own.clone(), tolerance) {
                    Ok(shared) => shared,
                    // The corners of one may lie nanometres off another's.
                    Err(refusal) if !refusal.is_budget() => {
                        return self.bounded_section(objects, footprints, tolerance);
                    }
                    Err(refusal) => {
                        return Err(PlanSpanError::Unavailable(message!(
                            "the section through {objects} cannot be computed{note}",
                            objects = listed(objects),
                            note = refusal.note()
                        )));
                    }
                },
            });
        }
        let polygons = section.unwrap_or_default();
        let area: f64 = polygons.iter().map(polygon_area).sum();
        let locator = locator!("plan-section:{listed}", listed = listed(objects));
        let sides = if polygons.is_empty() || area <= 0.0 {
            None
        } else {
            let points: Vec<Point2> = polygons
                .iter()
                .flat_map(|polygon| polygon.outer.points.iter().copied())
                .collect();
            // The same rectangle `measure_rectangle` answers: its sides are
            // the section's only for a unique orientation.
            let rectangle = least_area_rectangle(&points, 0.0).map_err(|_| {
                PlanSpanError::Unavailable(message!(
                    "the section {locator} has no rectangle",
                    locator
                ))
            })?;
            let [short, long] = rectangle.sides().ok_or_else(|| {
                PlanSpanError::Unavailable(message!("several orientations enclose the section {locator} with the least area, so its width is not known", locator))
            })?;
            Some((
                self.interval(short, locator!("{locator}:width", locator))?,
                self.interval(long, locator!("{locator}:length", locator))?,
            ))
        };
        let area = if sides.is_some() { area } else { 0.0 };
        PlanSection::try_new(
            objects.to_vec(),
            (area, area),
            sides,
            Evidence::exact(self.source.clone(), locator!("{locator}:area", locator)),
        )
    }

    fn measure_corridor_ends(
        &self,
        request: &CorridorEndRequest,
    ) -> Result<CorridorEnds, PlanSpanError> {
        let about = self.footprints.origin_of(request.space());
        let space = self.known(request.space(), about)?;
        let subjects = request
            .subjects()
            .iter()
            .map(|subject| Ok((subject.clone(), self.known(subject, about)?)))
            .collect::<Result<Vec<_>, PlanSpanError>>()?;
        let origin = self.footprints.local_origin(&request.space().source);
        corridor_ends(request, &space, &subjects, (about, origin))
    }

    fn measure_side_distances(
        &self,
        request: &SideDistanceRequest,
    ) -> Result<SideDistances, PlanSpanError> {
        crate::side_distance::measure(self, request)
    }
}

/// The objects as evidence and refusals list them.
fn listed(objects: &[ObjectId]) -> String {
    let names: Vec<String> = objects.iter().map(ToString::to_string).collect();
    names.listed(",")
}

/// `(lower, upper)` with the rounding of either sum taken outward: a part in
/// a billion, far more than sums of a few thousand terms round by.
fn two_sided(lower: f64, upper: f64) -> (f64, f64) {
    (lower * (1.0 - 1e-9), upper * (1.0 + 1e-9))
}

impl AxiolidPlanSpanService {
    /// The section through footprints of which one is known only within a
    /// deviation, or whose corners lie nanometres off one another: every
    /// other one is then read within its coordinates' rounding (see
    /// [`section`]).
    fn bounded_section(
        &self,
        objects: &[ObjectId],
        footprints: Vec<(Footprint, Vec<Polygon>)>,
        tolerance: axiolid_core::Tolerance,
    ) -> Result<PlanSection, PlanSpanError> {
        let rounded = footprints.iter().all(|(known, _)| known.is_rounded());
        let known: Vec<Known> = footprints
            .into_iter()
            .map(|(footprint, polygons)| Known {
                deviation: if footprint.deviation > 0.0 {
                    footprint.deviation
                } else {
                    coordinate_rounding(footprint.soup.iter().flatten())
                },
                polygons,
            })
            .collect();
        let shared = section::section(&known, rounded, tolerance).map_err(|why| {
            PlanSpanError::Unavailable(message!(
                "the footprints of {objects}: {why}",
                objects = listed(objects),
                why
            ))
        })?;
        let locator = locator!("plan-section:{listed}", listed = listed(objects));
        let (area, sides) = match shared {
            Shared::Nothing => ((0.0, 0.0), None),
            Shared::Section {
                area,
                sides: [short, long],
            } => (
                area,
                Some((
                    self.interval(short, locator!("{locator}:width", locator))?,
                    self.interval(long, locator!("{locator}:length", locator))?,
                )),
            ),
        };
        PlanSection::try_new(
            objects.to_vec(),
            area,
            sides,
            Evidence {
                source: self.source.clone(),
                locator: locator!("{locator}:area", locator),
                exact: area == (0.0, 0.0),
                witness: None,
                place: None,
            },
        )
    }

    /// The plan union of `object`'s triangles.
    fn polygons(object: &ObjectId, soup: &[Triangle]) -> Result<Vec<Polygon>, PlanSpanError> {
        let tolerance = tolerance()
            .map_err(|_| PlanSpanError::Unavailable("invalid overlay tolerance".into()))?;
        plan_footprint(soup, tolerance).map_err(|refusal| {
            PlanSpanError::Unavailable(message!(
                "the footprint of {object} cannot be computed{note}",
                object,
                note = refusal.note()
            ))
        })
    }
}

/// The intersection of two polygon sets, each filled as its non-zero union,
/// held to the overlay budget (#432).
fn intersect(
    first: Vec<Polygon>,
    second: Vec<Polygon>,
    tolerance: axiolid_core::Tolerance,
) -> Result<Vec<Polygon>, PlanarRefusal> {
    let first = OverlayInput {
        frame: plan_frame(),
        polygons: first,
    };
    let second = OverlayInput {
        frame: plan_frame(),
        polygons: second,
    };
    plan_overlay(
        &first,
        &second,
        OverlayOperation::Intersection,
        FillRule::NonZero,
        tolerance,
    )
    .map(|result| result.polygons)
}

#[cfg(test)]
mod tests {
    use axiolid_core::Point3;

    use axiolid_overlay::{Polygon, Ring};
    use axioval_engine::CentrePlacement;

    use super::{convex_hull, farthest, placement};

    /// A section through footprints whose edges are past the overlay
    /// budget is refused by name before it is built (#432).
    #[test]
    fn a_section_past_the_overlay_budget_is_refused_by_name() {
        let square = Polygon {
            outer: ring(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]),
            holes: Vec::new(),
        };
        let tolerance = axiolid_core::Tolerance::new(1e-9, 1e-9).unwrap();
        let refused = super::intersect(vec![square], crate::planar::sliver_polygons(), tolerance)
            .unwrap_err();
        assert!(refused.is_budget(), "{refused:?}");
        assert!(
            refused.note().ends_with(&format!(
                "past the overlay budget of {} pairs",
                crate::planar::budget::OVERLAY_PAIRS
            )),
            "{}",
            refused.note()
        );
    }

    fn ring(points: &[(f64, f64)]) -> Ring {
        Ring {
            points: points
                .iter()
                .map(|(x, y)| axiolid_core::Point2::new(*x, *y))
                .collect(),
        }
    }

    #[test]
    fn a_centre_is_placed_inside_outside_or_on_the_boundary() {
        // A 4 x 4 square with a 2 x 2 hole in its middle.
        let square = Polygon {
            outer: ring(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]),
            holes: vec![ring(&[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)])],
        };
        let polygons = [square];
        assert_eq!(
            placement(&polygons, (0.5, 2.0), 0.0),
            CentrePlacement::Inside
        );
        assert_eq!(
            placement(&polygons, (2.0, 2.0), 0.0),
            CentrePlacement::Outside
        );
        assert_eq!(
            placement(&polygons, (5.0, 2.0), 0.0),
            CentrePlacement::Outside
        );
        assert_eq!(
            placement(&polygons, (0.0, 2.0), 0.0),
            CentrePlacement::Undecided
        );
        // Within the margin of an edge, either side is possible.
        assert_eq!(
            placement(&polygons, (0.5, 2.0), 0.6),
            CentrePlacement::Undecided
        );
    }

    fn triangle(points: [(f64, f64); 3]) -> [Point3; 3] {
        points.map(|(x, y)| Point3::new(x, y, 0.0))
    }

    #[test]
    fn the_hull_drops_interior_and_collinear_points() {
        let hull = convex_hull(&[
            triangle([(0.0, 0.0), (4.0, 0.0), (2.0, 1.0)]),
            triangle([(4.0, 0.0), (4.0, 3.0), (2.0, 0.0)]),
            triangle([(0.0, 3.0), (4.0, 3.0), (0.0, 0.0)]),
        ]);
        assert_eq!(hull, [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]);
    }

    #[test]
    fn a_hull_diameter_matches_every_vertex_pair() {
        // An L-shaped footprint: its longest diagonal joins two outer corners.
        let soup = [
            triangle([(0.0, 0.0), (6.0, 0.0), (6.0, 2.0)]),
            triangle([(0.0, 0.0), (6.0, 2.0), (0.0, 2.0)]),
            triangle([(0.0, 2.0), (2.0, 2.0), (2.0, 5.0)]),
            triangle([(0.0, 2.0), (2.0, 5.0), (0.0, 5.0)]),
        ];
        let vertices: Vec<(f64, f64)> = soup.iter().flatten().map(|p| (p.x, p.y)).collect();
        let hull = convex_hull(&soup);
        #[allow(clippy::float_cmp)]
        {
            assert_eq!(farthest(&hull, &hull), farthest(&vertices, &vertices));
        }
        assert!((farthest(&hull, &hull) - 61.0_f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn a_segment_is_its_own_hull() {
        let hull = convex_hull(&[triangle([(0.0, 0.0), (1.0, 0.0), (3.0, 0.0)])]);
        assert_eq!(hull, [(0.0, 0.0), (3.0, 0.0)]);
        assert!((farthest(&hull, &hull) - 3.0).abs() < 1e-12);
    }

    /// Rectangles, near squares, trapezoids, L shapes and octagons turned
    /// and moved by up to a deviation: what is answered as one orientation
    /// holds the sides, axes and centre of the shape as it was, and a shape
    /// with several stays without one.
    #[test]
    fn a_rounded_rectangle_holds_that_of_the_shape_before_rounding() {
        use axioval_engine::RectangleOrientation;
        let mut state = 7_u64;
        let mut unit = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            #[allow(clippy::cast_precision_loss)]
            let unit = (state >> 32) as f64 / (1_u64 << 32) as f64;
            unit
        };
        let (mut known, mut open) = (0, 0);
        for case in 0..3000 {
            let (a, b) = (2.0f64.mul_add(unit(), 1.0), 5.0f64.mul_add(unit(), 1.0));
            let plan: Vec<(f64, f64)> = match case % 5 {
                0 => vec![(0.0, 0.0), (a, 0.0), (a, b), (0.0, b)],
                1 => vec![(0.0, 0.0), (a, 0.0), (a, a + 1e-6 * b), (0.0, a + 1e-6 * b)],
                2 => vec![(0.0, 0.0), (b, 0.0), (0.7 * b, a), (0.0, a)],
                3 => vec![
                    (0.0, 0.0),
                    (b, 0.0),
                    (b, 0.3),
                    (0.4, 0.3),
                    (0.4, a),
                    (0.0, a),
                ],
                _ => (0..8)
                    .map(|k| (std::f64::consts::FRAC_PI_4 * f64::from(k)).sin_cos())
                    .map(|(y, x)| (a * x, a * y))
                    .collect(),
            };
            let (sin, cos) = (7.0 * unit()).sin_cos();
            let deviation: f64 = [1e-9, 2e-8, 1e-6][case / 5 % 3];
            let turned: Vec<_> = plan
                .iter()
                .map(|(x, y)| axiolid_core::Point2::new(x * cos - y * sin, x * sin + y * cos))
                .collect();
            let moved: Vec<_> = turned
                .iter()
                .map(|p| {
                    let (dy, dx) = (7.0 * unit()).sin_cos();
                    axiolid_core::Point2::new(
                        deviation.mul_add(0.99 * dx, p.x),
                        deviation.mul_add(0.99 * dy, p.y),
                    )
                })
                .collect();
            let hull = super::hull_of(moved.iter().map(|p| (p.x, p.y)).collect());
            let kernel = super::minimum_area_rectangle(&moved).unwrap().rectangle;
            let chosen = super::Chosen {
                axes: kernel.axes.map(|axis| [axis.x, axis.y]),
                centre: [kernel.centre.x, kernel.centre.y],
                halves: kernel.half_extents,
            };
            assert!(hull.len() >= 3);
            let Some(rounded) =
                super::rounded_rectangle(&moved, &chosen, deviation, super::ONE_ORIENTATION)
            else {
                open += 1;
                continue;
            };
            assert_eq!(rounded.orientation, RectangleOrientation::Unique);
            assert_ne!(case % 5, 4, "an octagon has four orientations");
            known += 1;
            let truth = super::minimum_area_rectangle(&turned).unwrap().rectangle;
            // The quarter turn matching the true axes to the chosen ones.
            let [ux, uy] = rounded.axes[0];
            let dot = truth.axes[0].x * ux + truth.axes[0].y * uy;
            let swapped = dot.abs() < 0.5;
            let near = if swapped {
                truth.axes[1]
            } else {
                truth.axes[0]
            };
            let turn = (near.x * uy - near.y * ux).abs().asin();
            assert!(
                turn <= rounded.turn + 1e-12,
                "{case}: {turn} {}",
                rounded.turn
            );
            let mut halves = truth.half_extents;
            if swapped {
                halves.reverse();
            }
            for (half, (low, high)) in halves.into_iter().zip(rounded.halves) {
                assert!(low - 1e-12 <= half && half <= high + 1e-12, "{case}");
                assert!(high - low <= 1000.0 * deviation, "{case}: {low}..{high}");
            }
            let off =
                (truth.centre.x - rounded.centre[0]).hypot(truth.centre.y - rounded.centre[1]);
            assert!(off <= rounded.radius + 1e-12, "{case}");
        }
        assert!(known > 1500 && open >= 600, "{known} {open}");
    }
}
