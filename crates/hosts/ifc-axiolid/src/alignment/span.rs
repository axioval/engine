//! The least and the greatest station of a body along an alignment: the
//! [`AlignmentService`](axioval_engine::AlignmentService)'s spans (#624).
//!
//! # The station of every point of a body
//!
//! A point `p` stands at the plan distance `s` of its nearest foot on the
//! centreline `c`, a root of `g(s; p) = (p - c(s)) . c'(s)`. Where
//!
//! ```text
//! -g'(s; p) = |c'(s)|^2 - (p - c(s)) . c''(s) >= m > 0
//! ```
//!
//! over a window of the curve, `g` falls through it once, so `p` stands
//! before `s` exactly when `g(s; p) < 0`: on one side of a straight line, the
//! normal at `s`. The points of a triangle, being convex, therefore reach no
//! farther along the curve than its corners do, and the greatest distance of
//! a whole set of triangles is the root of the greatest `g` over their
//! corners, the least the root of the least `g`. Nothing is read off an edge
//! or a box, so the result does not depend on how the model is turned.
//!
//! # The window
//!
//! With the corners within `r` of a centre `q`, and `q` within `D` of some
//! point of the curve, every point of the set lies within `D + r` of the
//! curve, so its nearest foot lies where the curve comes within `D + 2r` of
//! `q`. The curve is bisected and the stretches surely farther dropped
//! (`|c'|` bounded by [`curve_derivative_bounds3`]); the rest is the window.
//! One window over which `m > 0` is certified decides the set. A set that
//! leaves two windows (a hairpin), or lies too near a centre of curvature,
//! is split, down to single triangles cut in two; what is still undecided
//! after [`BUDGET`] sets may stand at two places and is refused as
//! ambiguous. A point before the start or beyond the end has no station, so
//! a body reaching over either is refused as off the range.
//!
//! A body lies within its mesh's deviation `e` of the mesh, which moves
//! either root by at most `e |c'| / m`: that widens both ends, as the
//! evaluator's stated accuracy does ([`slack`]).

use axiolid_curve::{Curve2, Curve3, Elevated3, ElevationLaw};
use axiolid_evaluate::bound::{continuity_breaks2, curve_derivative_bounds3};
use axiolid_evaluate::{elevated_derivative, elevated_point};
use axiolid_mesh::TriMesh;
use axioval_axiolid::AxiolidGeometry;
use axioval_engine::{AlignmentError, AlignmentRequest, AlignmentSpan};
use axioval_ir::ObjectId;

use crate::library::Worded as _;

use super::{Centreline, IfcAlignmentService, Refusal, evidence, interval, slack, stations};

/// Sets of triangles one span may look at before it is refused.
const BUDGET: usize = 1_024;

/// Width, in metres of plan distance, to which a root is bisected.
const ROOT: f64 = 1e-10;

/// The least `m` a window is taken with: below it the point is next to a
/// centre of curvature, and its foot moves many times as fast as it does.
const STEEP: f64 = 0.02;

type Point = [f64; 2];
type Bounds = (f64, f64);

/// Why one set of triangles is not decided.
enum Undecided {
    /// A smaller set may be.
    Split,
    Refused(Refusal),
}

impl From<Refusal> for Undecided {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

/// The centreline's plan alone: the curve at height zero, so that a bound of
/// its derivatives holds nothing of the gradient line.
struct Plan<'c> {
    centreline: &'c Centreline,
    curve: Curve3,
    /// Where the plan may turn a corner.
    corners: Vec<f64>,
}

/// The plan point and derivative at one distance.
struct At {
    point: Point,
    along: Point,
}

impl At {
    fn speed(&self) -> f64 {
        self.along[0].hypot(self.along[1])
    }

    fn g(&self, p: Point) -> f64 {
        (p[0] - self.point[0]) * self.along[0] + (p[1] - self.point[1]) * self.along[1]
    }
}

fn apart(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl<'c> Plan<'c> {
    fn of(centreline: &'c Centreline) -> Self {
        let plan = centreline.elevated().plan.as_ref().clone();
        let corners = match plan {
            // Tangent-continuous by construction, at joins too.
            Curve2::Line(_) | Curve2::Intrinsic(_) | Curve2::Chain(_) => Vec::new(),
            _ => continuity_breaks2(&plan, 1),
        };
        Self {
            centreline,
            curve: Curve3::Elevated(Elevated3::new(
                plan,
                ElevationLaw::Polynomial {
                    coefficients: vec![0.0],
                },
            )),
            corners,
        }
    }

    fn at(&self, distance: f64) -> Result<At, Refusal> {
        let Curve3::Elevated(level) = &self.curve else {
            unreachable!("the plan is held at a height");
        };
        let unevaluated = |error: axiolid_contracts::GeomError| {
            Refusal::Unavailable(message!(
                "the centreline cannot be evaluated at {at} m ({error})",
                at = distance,
                error = error.worded()
            ))
        };
        let point = elevated_point(level, distance).map_err(unevaluated)?;
        let along = elevated_derivative(level, distance).map_err(unevaluated)?;
        Ok(At {
            point: [point.x, point.y],
            along: [along.x, along.y],
        })
    }

    /// Bounds of `|c'|` and `|c''|` over `[a, b]`.
    fn bounds(&self, a: f64, b: f64) -> Result<Bounds, Refusal> {
        let mut cuts = vec![a];
        cuts.extend(
            self.centreline
                .breaks
                .iter()
                .copied()
                .filter(|at| *at > a && *at < b),
        );
        cuts.push(b);
        let (mut first, mut second) = (0.0_f64, 0.0_f64);
        for pair in cuts.windows(2) {
            let bounds =
                curve_derivative_bounds3(&self.curve, pair[0], pair[1]).ok_or_else(|| {
                    Refusal::Unavailable(message!(
                        "the centreline has no certified derivative bound over [{pair}, {pair_2}] m",
                        pair = pair[0],
                        pair_2 = pair[1]
                    ))
                })?;
            first = first.max(bounds.first);
            second = second.max(bounds.second);
        }
        Ok((first, second))
    }

    /// The whole curve, split at its breaks, last piece first.
    fn whole(&self) -> Vec<Bounds> {
        let mut cuts = vec![0.0];
        cuts.extend(self.centreline.breaks.iter().copied());
        cuts.push(self.centreline.length);
        cuts.windows(2)
            .rev()
            .map(|pair| (pair[0], pair[1]))
            .collect()
    }

    /// How near `q` surely comes to the curve, to within `fine`.
    fn nearest(&self, q: Point, fine: f64) -> Result<f64, Refusal> {
        let mut best = apart(self.at(0.0)?.point, q);
        let mut level = self.whole();
        while !level.is_empty() {
            let mut open = Vec::with_capacity(level.len());
            for (a, b) in level {
                let middle = f64::midpoint(a, b);
                let distance = apart(self.at(middle)?.point, q);
                best = best.min(distance);
                let least = distance - self.bounds(a, b)?.0 * 0.5 * (b - a);
                open.push((a, b, least));
            }
            level = open
                .into_iter()
                .filter(|(a, b, least)| *least < best - fine && *a < *b)
                .flat_map(|(a, b, _)| {
                    let middle = f64::midpoint(a, b);
                    [(a, middle), (middle, b)]
                })
                .collect();
        }
        Ok(best)
    }

    /// The stretches of the curve that may come within `reach` of `q`, in
    /// order, none longer than `fine`.
    fn within(&self, q: Point, reach: f64, fine: f64) -> Result<Vec<Bounds>, Refusal> {
        let mut pending = self.whole();
        let mut found = Vec::new();
        while let Some((a, b)) = pending.pop() {
            let middle = f64::midpoint(a, b);
            let distance = apart(self.at(middle)?.point, q);
            if distance - self.bounds(a, b)?.0 * 0.5 * (b - a) > reach {
                continue;
            }
            if b - a <= fine || middle <= a || middle >= b {
                found.push((a, b));
            } else {
                pending.push((middle, b));
                pending.push((a, middle));
            }
        }
        Ok(found)
    }
}

/// Where the points of a set stand: bounds of its least and its greatest
/// plan distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reach {
    pub(super) least: Bounds,
    pub(super) greatest: Bounds,
}

/// The reach of the triangles with these corners, a body within `deviation`
/// of them.
#[allow(clippy::too_many_lines)] // One window after another.
fn decided(plan: &Plan<'_>, corners: &[Point], deviation: f64) -> Result<Reach, Undecided> {
    let length = plan.centreline.length;
    let (low, high) = corners.iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(low, high), p| {
            (
                [low[0].min(p[0]), low[1].min(p[1])],
                [high[0].max(p[0]), high[1].max(p[1])],
            )
        },
    );
    let q = [
        f64::midpoint(low[0], high[0]),
        f64::midpoint(low[1], high[1]),
    ];
    let scale = low
        .iter()
        .chain(&high)
        .fold(length, |scale, value| scale.max(value.abs()));
    let allowed = slack(scale);
    let radius = corners.iter().map(|p| apart(*p, q)).fold(0.0, f64::max) + deviation + allowed;
    let fine = (0.25 * radius).max(1e-3);
    let off = plan.nearest(q, fine)? + allowed;
    let window = plan.within(q, off + 2.0 * radius, fine)?;
    let (Some(first), Some(last)) = (window.first(), window.last()) else {
        // The nearest point itself lies in it.
        return Err(Undecided::Split);
    };
    let (from, to) = (first.0, last.1);
    #[allow(clippy::float_cmp)] // Halves of one stretch share their end.
    if window.windows(2).any(|pair| pair[0].1 != pair[1].0) {
        return Err(Undecided::Split);
    }
    if plan.corners.iter().any(|at| *at >= from && *at <= to) {
        return Err(Refusal::Unavailable(message!(
            "the alignment turns a corner between {from} and {to} m along it, beside the body, where a point may have two stations or none",
            from,
            to
        ))
        .into());
    }
    let (mut fall, mut fastest) = (f64::INFINITY, 0.0_f64);
    for (a, b) in &window {
        let at = plan.at(f64::midpoint(*a, *b))?;
        let (first, second) = plan.bounds(*a, *b)?;
        let half = 0.5 * (b - a);
        let slowest = (at.speed() - second * half).max(0.0);
        let farthest = apart(at.point, q) + first * half + radius;
        fall = fall.min(slowest * slowest - farthest * second);
        fastest = fastest.max(first);
    }
    if fall < STEEP {
        return Err(Undecided::Split);
    }
    // The error `g` is read at, and what the body's deviation moves it by.
    let read = allowed * (1.0 + fastest) * (1.0 + fastest + off + 2.0 * radius);
    let farthest_g = |at: &At, greatest: bool| {
        let values = corners.iter().map(|p| at.g(*p));
        if greatest {
            values.fold(f64::NEG_INFINITY, f64::max)
        } else {
            values.fold(f64::INFINITY, f64::min)
        }
    };
    let before = farthest_g(&plan.at(0.0)?, false);
    if from <= 0.0 && before - deviation * fastest < -read {
        return Err(Refusal::OffRange(
            "the body reaches before the alignment's start, where nothing has a station".into(),
        )
        .into());
    }
    let beyond = farthest_g(&plan.at(length)?, true);
    if to >= length && beyond + deviation * fastest > read {
        return Err(Refusal::OffRange(message!(
            "the body reaches beyond the alignment's end at {length} m, where nothing has a station",
            length
        ))
        .into());
    }
    let root = |greatest: bool| -> Result<Bounds, Refusal> {
        let (mut a, mut b) = (from, to);
        while b - a > ROOT {
            let middle = f64::midpoint(a, b);
            if middle <= a || middle >= b {
                break;
            }
            if farthest_g(&plan.at(middle)?, greatest) > 0.0 {
                a = middle;
            } else {
                b = middle;
            }
        }
        let middle = f64::midpoint(a, b);
        let left = farthest_g(&plan.at(middle)?, greatest).abs();
        let spread = (left + read + deviation * fastest) / fall;
        Ok((
            (middle - spread).clamp(0.0, length),
            (middle + spread).clamp(0.0, length),
        ))
    };
    Ok(Reach {
        least: root(false)?,
        greatest: root(true)?,
    })
}

/// The reach along `centreline` of the triangles `soup`, in its frame.
pub(super) fn reach(
    centreline: &Centreline,
    soup: Vec<[Point; 3]>,
    deviation: f64,
) -> Result<Reach, Refusal> {
    let plan = Plan::of(centreline);
    let mut pending = vec![soup];
    let mut spent = 0_usize;
    let mut found: Option<Reach> = None;
    while let Some(mut soup) = pending.pop() {
        spent += 1;
        let mut corners: Vec<Point> = soup.iter().flatten().copied().collect();
        corners.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        corners.dedup();
        match decided(&plan, &corners, deviation) {
            Ok(part) => {
                found = Some(found.map_or(part, |held| Reach {
                    least: (
                        held.least.0.min(part.least.0),
                        held.least.1.min(part.least.1),
                    ),
                    greatest: (
                        held.greatest.0.max(part.greatest.0),
                        held.greatest.1.max(part.greatest.1),
                    ),
                }));
            }
            Err(Undecided::Refused(refusal)) => return Err(refusal),
            Err(Undecided::Split) if spent + pending.len() >= BUDGET => {
                return Err(Refusal::Ambiguous(message!(
                    "part of the body lies about as near to one place of the alignment as to another, or near a centre of its curvature (after {BUDGET} parts looked at)",
                    BUDGET
                )));
            }
            Err(Undecided::Split) => {
                if let [triangle] = soup.as_slice() {
                    pending.extend(halves(*triangle).map(|half| vec![half]));
                    continue;
                }
                let span = |axis: usize| {
                    let values = || corners.iter().map(|p| p[axis]);
                    values().fold(f64::NEG_INFINITY, f64::max)
                        - values().fold(f64::INFINITY, f64::min)
                };
                let axis = usize::from(span(1) > span(0));
                let along = |t: &[Point; 3]| t[0][axis] + t[1][axis] + t[2][axis];
                soup.sort_by(|a, b| along(a).total_cmp(&along(b)));
                let rest = soup.split_off(soup.len() / 2);
                pending.extend([soup, rest]);
            }
        }
    }
    found.ok_or_else(|| Refusal::Unavailable("the body has no triangle".into()))
}

/// A triangle cut in two across its longest side.
fn halves(triangle: [Point; 3]) -> [[Point; 3]; 2] {
    let side = |at: usize| apart(triangle[at], triangle[(at + 1) % 3]);
    let longest = (0..3)
        .max_by(|one, other| side(*one).total_cmp(&side(*other)))
        .unwrap_or(0);
    let [from, to, tip] = [0, 1, 2].map(|step| triangle[(longest + step) % 3]);
    let middle = [f64::midpoint(from[0], to[0]), f64::midpoint(from[1], to[1])];
    [[from, middle, tip], [middle, to, tip]]
}

/// `object`'s mesh and its deviation, or why there is none.
fn body<'g>(
    geometry: &'g AxiolidGeometry,
    object: &ObjectId,
) -> Result<(&'g TriMesh, f64), String> {
    if geometry.is_unmeasured(object) {
        let reason = geometry
            .unmeasured()
            .find(|(id, _)| *id == object)
            .map_or("unmeasured", |(_, reason)| reason);
        return Err(message!("{object} is unmeasured: {reason}", object, reason));
    }
    if geometry.has_no_body(object) {
        return Err(message!(
            "{object} has no body to reach along an alignment",
            object
        ));
    }
    let mesh = geometry
        .mesh(object)
        .ok_or_else(|| message!("{object} has no mesh registered", object))?;
    let deviation = geometry
        .fidelity(object)
        .map_err(|error| message!("{object} has no usable deviation ({error})", object, error))?
        .deviation_metres();
    Ok((mesh, deviation))
}

impl IfcAlignmentService {
    pub(super) fn span(&self, request: &AlignmentRequest) -> Result<AlignmentSpan, AlignmentError> {
        let (object, alignment) = (request.object(), request.alignment());
        let centreline = self.centreline(alignment)?;
        if object.source != alignment.source {
            return Err(AlignmentError::Unavailable(message!(
                "{object} and {alignment} are in different sources",
                object,
                alignment
            )));
        }
        let (mesh, deviation) =
            body(&self.geometry, object).map_err(AlignmentError::Unavailable)?;
        let mut soup = Vec::with_capacity(mesh.triangle_count());
        for triangle in mesh.triangles() {
            let mut corners = [[0.0; 2]; 3];
            for (corner, index) in corners.iter_mut().zip(triangle) {
                let point = mesh
                    .positions
                    .get(index as usize)
                    .filter(|point| point.is_finite())
                    .ok_or_else(|| {
                        AlignmentError::Unavailable(message!(
                            "{object}'s mesh addresses a vertex it does not hold",
                            object
                        ))
                    })?;
                let [x, y, _] = centreline.to_local([point.x, point.y, point.z]);
                *corner = [x, y];
            }
            soup.push(corners);
        }
        let found = reach(centreline, soup, deviation).map_err(|refusal| match refusal {
            Refusal::OffRange(reason) => {
                Refusal::OffRange(message!("{reason} ({alignment})", reason, alignment))
            }
            other => other,
        })?;
        let stationing = centreline
            .stationing
            .as_ref()
            .map_err(|reason| AlignmentError::Unavailable(reason.clone()))?
            .as_ref();
        let label = |bounds| stations(stationing, bounds).map_err(AlignmentError::Unavailable);
        // The labels at both ends, and those surely between them on both
        // sides of every station equation: a label may fall there.
        let mut labels = vec![label(found.least)?, label(found.greatest)?];
        for equation in stationing.map_or(&[][..], |stationing| stationing.equations()) {
            let at = equation.distance_along;
            if at > found.least.1 && at < found.greatest.0 {
                labels.push((equation.station, equation.station));
                labels.extend(equation.incoming_station.map(|station| (station, station)));
            }
        }
        let fold = |start: f64, pick: fn(f64, f64) -> f64| {
            labels.iter().fold((start, start), |held, label| {
                (pick(held.0, label.0), pick(held.1, label.1))
            })
        };
        let locator = axioval_ir::locator!(
            "body:{object}:{locator}:from={a}..{b}:to={c}..{d}",
            object = object.local_id,
            locator = centreline.locator,
            a = found.least.0,
            b = found.least.1,
            c = found.greatest.0,
            d = found.greatest.1
        );
        AlignmentSpan::try_new(
            request.clone(),
            [interval(found.least)?, interval(found.greatest)?],
            [
                interval(fold(f64::INFINITY, f64::min))?,
                interval(fold(f64::NEG_INFINITY, f64::max))?,
            ],
            evidence(&object.source, locator, false),
        )
    }
}

#[cfg(test)]
#[allow(clippy::many_single_char_names)] // Points and an arc's curvature.
mod tests {
    use super::*;
    use axiolid_curve::CurvatureLaw;

    use super::super::tests::centreline;

    fn straight() -> Centreline {
        centreline(CurvatureLaw::Constant { curvature: 0.0 }, 100.0, 0.02)
    }

    /// A left-turning arc of radius 50 m, its centre at `(0, 50)`.
    fn curved() -> Centreline {
        centreline(CurvatureLaw::Constant { curvature: 0.02 }, 120.0, 0.02)
    }

    /// A box `[from, to]` along and `[right, left]` across the tangent at
    /// distance `at` of an arc of curvature `k`, turned by `turn` about its
    /// own middle.
    fn placed(k: f64, at: f64, size: [f64; 2], left: f64, turn: f64) -> Vec<[Point; 3]> {
        let angle = k * at;
        let foot = if k == 0.0 {
            [at, 0.0]
        } else {
            [angle.sin() / k, (1.0 - angle.cos()) / k]
        };
        let middle = [foot[0] - left * angle.sin(), foot[1] + left * angle.cos()];
        let (sin, cos) = (angle + turn).sin_cos();
        let corner = |x: f64, y: f64| {
            let (x, y) = (0.5 * x * size[0], 0.5 * y * size[1]);
            [middle[0] + x * cos - y * sin, middle[1] + x * sin + y * cos]
        };
        let [a, b, c, d] = [
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ];
        vec![[a, b, c], [a, c, d]]
    }

    fn holds((low, high): Bounds, value: f64, width: f64) {
        assert!(
            low <= value && value <= high && high - low <= width,
            "[{low}, {high}] must hold {value} within {width}"
        );
    }

    /// The least and greatest distance of points spread over the triangles,
    /// each by the arc's own angle about its centre.
    fn sampled(k: f64, soup: &[[Point; 3]]) -> Bounds {
        let mut found = (f64::INFINITY, f64::NEG_INFINITY);
        for [a, b, c] in soup {
            for i in 0..=40 {
                for j in 0..=(40 - i) {
                    let (u, v) = (f64::from(i) / 40.0, f64::from(j) / 40.0);
                    let w = 1.0 - u - v;
                    let p = [0, 1].map(|axis| u * a[axis] + v * b[axis] + w * c[axis]);
                    let at = if k == 0.0 {
                        p[0]
                    } else {
                        p[0].atan2(1.0 / k - p[1]) / k
                    };
                    found = (found.0.min(at), found.1.max(at));
                }
            }
        }
        found
    }

    #[test]
    fn a_body_reaches_from_its_least_to_its_greatest_foot_however_it_is_turned() {
        for (k, line) in [(0.0, straight()), (0.02, curved())] {
            for turn in [0.0, 0.3, 0.8, 1.2, std::f64::consts::FRAC_PI_2, 2.9] {
                for left in [-12.0, 0.0, 4.0, 15.0] {
                    let soup = placed(k, 50.0, [12.0, 2.5], left, turn);
                    let expected = sampled(k, &soup);
                    let found = reach(&line, soup, 0.0).unwrap();
                    // The extremes are corners, which the samples hold.
                    holds(found.least, expected.0, 1e-4);
                    holds(found.greatest, expected.1, 1e-4);
                }
            }
        }
    }

    #[test]
    fn a_deviation_widens_both_ends() {
        let soup = placed(0.0, 50.0, [8.0, 2.0], 3.0, 0.0);
        let found = reach(&straight(), soup, 0.05).unwrap();
        assert!(found.least.0 <= 45.95 && found.least.1 >= 46.05);
        assert!(found.greatest.0 <= 53.95 && found.greatest.1 >= 54.05);
        assert!(found.greatest.1 - found.greatest.0 < 0.11);
    }

    #[test]
    fn a_body_over_an_end_has_no_reach() {
        for line in [straight(), curved()] {
            let k = if line.length > 110.0 { 0.02 } else { 0.0 };
            for (at, said) in [(3.0, "before"), (line.length - 3.0, "beyond")] {
                let Err(Refusal::OffRange(reason)) =
                    reach(&line, placed(k, at, [8.0, 2.0], 2.0, 0.2), 0.0)
                else {
                    panic!("a body over an end must be off the range");
                };
                assert!(reason.contains(said), "{reason}");
            }
            // Wholly off it, too, and one whose deviation may carry it over.
            assert!(matches!(
                reach(&line, placed(0.0, -20.0, [8.0, 2.0], 2.0, 0.2), 0.0),
                Err(Refusal::OffRange(_))
            ));
            let near = || placed(k, 4.02, [8.0, 0.1], 0.0, 0.0);
            assert!(reach(&line, near(), 0.0).is_ok());
            assert!(matches!(
                reach(&line, near(), 0.05),
                Err(Refusal::OffRange(_))
            ));
        }
    }

    #[test]
    fn a_body_about_the_centre_of_a_curve_is_ambiguous() {
        let refusal = reach(&curved(), placed(0.0, 0.0, [2.0, 2.0], 50.0, 0.1), 0.0);
        assert!(
            matches!(refusal, Err(Refusal::Ambiguous(_) | Refusal::OffRange(_))),
            "{refusal:?}"
        );
    }

    #[test]
    fn a_long_body_in_a_hairpin_is_decided_only_beside_one_leg() {
        let turn = 10.0 * std::f64::consts::PI;
        let hairpin = centreline(
            CurvatureLaw::Piecewise {
                breaks: vec![40.0, 40.0 + turn],
                laws: vec![
                    CurvatureLaw::Constant { curvature: 0.0 },
                    CurvatureLaw::Constant { curvature: 0.1 },
                    CurvatureLaw::Constant { curvature: 0.0 },
                ],
            },
            80.0 + turn,
            0.0,
        );
        let found = reach(&hairpin, placed(0.0, 20.0, [30.0, 2.0], 5.0, 0.0), 0.0).unwrap();
        holds(found.least, 5.0, 1e-4);
        holds(found.greatest, 35.0, 1e-4);
        // Midway between the legs, 10 m from each.
        assert!(matches!(
            reach(&hairpin, placed(0.0, 20.0, [30.0, 2.0], 10.0, 0.0), 0.0),
            Err(Refusal::Ambiguous(_))
        ));
    }
}
