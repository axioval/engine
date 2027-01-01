//! How far one surface lies above another at every place (#623).
//!
//! Answers [`axioval_engine::ProximityService::measure_local_heights`]. Each
//! face of the upper surface is cut in plan until only the part that is
//! uppermost (or lowest, for an underside) is left, and what lies beneath it
//! is cut until over every point only the nearest surface is. Over such a
//! piece both are planar, so the distance is linear: its least and greatest
//! are at corners, and the part within a band is the piece cut twice more.
//!
//! Unlike [`crate::height_above`], a part with nothing beneath it is left out
//! and its area told: the ground runs on past a pit. Every face that is not
//! upright counts, a pit's slopes too. An open surface, such as a terrain's,
//! is read as lying either way up.

use std::cell::Cell;

use axiolid_core::Point3;
use axioval_engine::{LocalHeightRequest, LocalHeights, ProximityError, SubjectSurface};
use axioval_ir::Evidence;
use axioval_ir::wording::Listed as _;

use crate::geometry::Triangle;
use crate::height_above::plan_of;
use crate::proximity::{AxiolidProximityService, Body, LINEAR_TOLERANCE};
use crate::vertical_surface::{Plan, apart, clip, plan_area, triangle_box};

/// Plan area below which a piece only touches.
const TOUCH_AREA: f64 = 1.0e-12;

/// Heights closer than this are one, in metres.
const LEVEL: f64 = 1.0e-9;

/// The least a face rises, for its normal's length one: anything less is
/// upright.
const LEAST_RISE: f64 = 1.0e-6;

/// The most pairs of faces lying over one another looked at.
const MOST_PAIRS: usize = 4_000_000;

/// A face with its plan, the box of it, and its plane `z = a + b x + c y`.
struct Face {
    plan: Plan,
    bounds: [f64; 4],
    plane: (f64, f64, f64),
}

impl Face {
    fn new(triangle: &Triangle) -> Option<Self> {
        let [first, second, third] = triangle;
        let normal = (*second - *first).cross(*third - *first);
        let (b, c) = (-normal.x / normal.z, -normal.y / normal.z);
        (b.is_finite() && c.is_finite()).then(|| Self {
            plan: plan_of(triangle),
            bounds: triangle_box(triangle),
            plane: (first.z - b * first.x - c * first.y, b, c),
        })
    }

    fn at(&self, point: &Point3) -> f64 {
        let (a, b, c) = self.plane;
        b.mul_add(point.x, c.mul_add(point.y, a))
    }
}

/// Faces kept by where they lie in plan.
struct Faces {
    every: Vec<Face>,
    low: [f64; 2],
    side: f64,
    count: [usize; 2],
    cells: Vec<Vec<usize>>,
}

impl Faces {
    fn new(triangles: &[Triangle]) -> Self {
        let faces: Vec<Face> = triangles.iter().filter_map(Face::new).collect();
        let bounds = faces.iter().fold(
            [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ],
            |[x0, y0, x1, y1], face| {
                let [a, b, c, d] = face.bounds;
                [x0.min(a), y0.min(b), x1.max(c), y1.max(d)]
            },
        );
        let spans = if faces.is_empty() {
            [0.0; 2]
        } else {
            [bounds[2] - bounds[0], bounds[3] - bounds[1]]
        };
        #[allow(clippy::cast_precision_loss)]
        let side = (spans[0] * spans[1] / (faces.len().max(1) as f64))
            .sqrt()
            .max(spans[0].max(spans[1]) / 512.0)
            .max(1.0e-3);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = spans.map(|span| (span / side).floor() as usize + 1);
        let mut found = Self {
            cells: vec![Vec::new(); count[0] * count[1]],
            low: [bounds[0], bounds[1]],
            side,
            count,
            every: faces,
        };
        for index in 0..found.every.len() {
            for cell in found.covered(found.every[index].bounds) {
                found.cells[cell].push(index);
            }
        }
        found
    }

    fn covered(&self, bounds: [f64; 4]) -> Vec<usize> {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cell = |value: f64, axis: usize| {
            (((value - self.low[axis]) / self.side).max(0.0) as usize).min(self.count[axis] - 1)
        };
        let (x0, x1) = (cell(bounds[0], 0), cell(bounds[2], 0));
        (cell(bounds[1], 1)..=cell(bounds[3], 1))
            .flat_map(|y| (x0..=x1).map(move |x| y * self.count[0] + x))
            .collect()
    }

    /// The faces whose boxes meet `bounds`, each once.
    fn near(&self, bounds: [f64; 4], pairs: &Cell<usize>) -> Vec<usize> {
        let mut found: Vec<usize> = self
            .covered(bounds)
            .into_iter()
            .flat_map(|cell| &self.cells[cell])
            .copied()
            .filter(|index| !apart(self.every[*index].bounds, bounds))
            .collect();
        found.sort_unstable();
        found.dedup();
        pairs.set(pairs.get() + found.len());
        found
    }
}

/// Which side of the line from `p` to `q` a point lies on, in metres to its
/// left.
fn left_of(p: (f64, f64), q: (f64, f64)) -> impl Fn(&Point3) -> f64 {
    let along = (q.0 - p.0, q.1 - p.1);
    let long = along.0.hypot(along.1).max(f64::MIN_POSITIVE);
    move |point| (along.0 * (point.y - p.1) - along.1 * (point.x - p.0)) / long
}

fn some(piece: &[Point3]) -> bool {
    piece.len() >= 3 && plan_area(piece) > TOUCH_AREA
}

/// The part of `piece` over `plan`.
fn within(piece: &[Point3], plan: &Plan) -> Vec<Point3> {
    let mut held = piece.to_vec();
    for index in 0..plan.len() {
        if held.is_empty() {
            break;
        }
        held = clip(&held, left_of(plan[index], plan[(index + 1) % plan.len()]));
    }
    held
}

/// `pieces` without what lies over the convex region `taken`.
fn without(pieces: Vec<Vec<Point3>>, taken: &[Point3]) -> Vec<Vec<Point3>> {
    let mut plan: Plan = taken.iter().map(|point| (point.x, point.y)).collect();
    let signed: f64 = (1..plan.len().saturating_sub(1))
        .map(|index| {
            let (o, a, b) = (plan[0], plan[index], plan[index + 1]);
            (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
        })
        .sum();
    if signed < 0.0 {
        plan.reverse();
    }
    let mut kept = Vec::new();
    for piece in pieces {
        let mut rest = piece;
        for index in 0..plan.len() {
            let (p, q) = (plan[index], plan[(index + 1) % plan.len()]);
            if (q.0 - p.0).hypot(q.1 - p.1) <= LEVEL {
                continue;
            }
            let left = left_of(p, q);
            let outside = clip(&rest, |point| -left(point));
            if some(&outside) {
                kept.push(outside);
            }
            rest = clip(&rest, left);
            if !some(&rest) {
                break;
            }
        }
    }
    kept
}

/// The body's faces by whether they look up, those of an open one both ways.
fn looking(body: &Body<'_>, up: bool, about: Point3) -> Result<Vec<Triangle>, ProximityError> {
    let soup = &body.soup.items;
    let volume = crate::face_normals::signed_volume(soup);
    if body.solid && (!volume.is_finite() || volume == 0.0) {
        return Err(ProximityError::Refused(
            "the body encloses nothing, so which way its faces look is unknown",
        ));
    }
    Ok(soup
        .iter()
        .filter(|[a, b, c]| {
            let normal = (*b - *a).cross(*c - *a);
            let rise = normal.z / normal.length();
            if !rise.is_finite() || rise.abs() <= LEAST_RISE {
                return false;
            }
            !body.solid || (rise * volume.signum() > 0.0) == up
        })
        .map(|triangle| triangle.map(|point| point - about))
        .collect())
}

/// What the pieces measured add up to.
struct Sum {
    least: (f64, Point3),
    greatest: (f64, Point3),
    area: f64,
    band_area: f64,
}

impl Sum {
    fn add(&mut self, piece: &[Point3], (upper, lower): (&Face, &Face), band: (f64, f64)) {
        let gap = |point: &Point3| upper.at(point) - lower.at(point);
        for point in piece {
            let value = gap(point).max(0.0);
            let place = Point3::new(point.x, point.y, upper.at(point));
            if value < self.least.0 {
                self.least = (value, place);
            }
            if value > self.greatest.0 {
                self.greatest = (value, place);
            }
        }
        self.area += plan_area(piece);
        let mut held = clip(piece, |point| gap(point) - band.0 + LEVEL);
        if band.1.is_finite() && !held.is_empty() {
            held = clip(&held, |point| band.1 - gap(point) + LEVEL);
        }
        if held.len() >= 3 {
            self.band_area += plan_area(&held);
        }
    }
}

/// Measures the request.
pub(crate) fn measure(
    service: &AxiolidProximityService,
    request: &LocalHeightRequest,
) -> Result<LocalHeights, ProximityError> {
    for object in std::iter::once(&request.subject).chain(&request.surfaces) {
        if !service.fidelity(object)?.is_exact() {
            return Err(ProximityError::Refused(
                "a tessellated body's faces are not its true faces, so no height above a \
                 surface is measured on it",
            ));
        }
    }
    let subject = service.body(&request.subject)?;
    // Measured about a corner, so that places far from the origin round no
    // more than near it.
    let about = subject.soup.items.first().map_or(Point3::ZERO, |triangle| {
        Point3::new(triangle[0].x, triangle[0].y, 0.0)
    });
    let own = request.surfaces.is_empty();
    let up = own || request.edge == SubjectSurface::Top;
    let edge = Faces::new(&looking(&subject, up, about)?);
    let mut beneath = Vec::new();
    if own {
        if !subject.solid {
            return Err(ProximityError::Refused(
                "the body is not a closed solid, so it has no underside of its own",
            ));
        }
        beneath = looking(&subject, false, about)?;
    }
    for object in &request.surfaces {
        beneath.extend(looking(&service.body(object)?, true, about)?);
    }
    let beneath = Faces::new(&beneath);
    let pairs = Cell::new(0_usize);
    let mut sum = Sum {
        least: (f64::INFINITY, Point3::ZERO),
        greatest: (f64::NEG_INFINITY, Point3::ZERO),
        area: 0.0,
        band_area: 0.0,
    };
    let mut whole = 0.0;
    for (index, face) in edge.every.iter().enumerate() {
        for piece in outermost(&edge, index, up, &pairs) {
            whole += plan_area(&piece);
            nearest(&piece, face, &beneath, (request.band, &pairs), &mut sum);
        }
        if pairs.get() > MOST_PAIRS {
            return Err(ProximityError::Refused(
                "the surfaces have more faces over one another than are looked at",
            ));
        }
    }
    if sum.area <= TOUCH_AREA {
        return Err(ProximityError::Refused(
            "no selected surface lies beneath any part of it",
        ));
    }
    answer(request, &sum, whole, about, scale(&edge, &beneath))
}

/// The greatest coordinate the faces are at, at least one metre.
fn scale(edge: &Faces, beneath: &Faces) -> f64 {
    edge.every
        .iter()
        .chain(&beneath.every)
        .flat_map(|face| face.bounds)
        .fold(1.0, |most, value| most.max(value.abs()))
}

fn answer(
    request: &LocalHeightRequest,
    sum: &Sum,
    whole: f64,
    about: Point3,
    scale: f64,
) -> Result<LocalHeights, ProximityError> {
    let length = |value: f64| {
        let margin = 64.0 * f64::EPSILON * scale;
        ((value - margin).max(0.0), value + margin)
    };
    // Cutting moves each side by a rounding of its coordinates.
    let area = |value: f64| {
        let margin = 1.0e-9 * (1.0 + whole);
        if value <= margin {
            (0.0, margin)
        } else {
            (value - margin, value + margin)
        }
    };
    let uncovered = whole - sum.area;
    let place = |point: Point3| (point + about).to_array();
    let surfaces: Vec<String> = request.surfaces.iter().map(ToString::to_string).collect();
    if !sum.least.0.is_finite() || !sum.greatest.0.is_finite() {
        return Err(ProximityError::InvalidMeasurement);
    }
    Ok(LocalHeights {
        request: request.clone(),
        least: length(sum.least.0),
        greatest: length(sum.greatest.0),
        area: area(sum.area),
        band_area: area(sum.band_area.min(sum.area)),
        // Nothing but the overlay's own slivers is nothing.
        uncovered_area: if uncovered <= 1.0e-9 + whole * 1.0e-9 {
            (0.0, 0.0)
        } else {
            area(uncovered)
        },
        least_at: place(sum.least.1),
        greatest_at: place(sum.greatest.1),
        within: 64.0 * f64::EPSILON * scale,
        evidence: Evidence {
            source: request.subject.source.clone(),
            locator: locator!(
                "axiolid:local-heights:{edge}:{subject}:{surfaces}",
                edge = request.edge.name(),
                subject = request.subject,
                surfaces = surfaces.listed("+")
            ),
            exact: true,
            witness: None,
            place: None,
        },
    })
}

/// The parts of the face `index` no other of its body lies outside of.
fn outermost(edge: &Faces, index: usize, up: bool, pairs: &Cell<usize>) -> Vec<Vec<Point3>> {
    let face = &edge.every[index];
    let sign = if up { 1.0 } else { -1.0 };
    let own: Vec<Point3> = face
        .plan
        .iter()
        .map(|(x, y)| Point3::new(*x, *y, 0.0))
        .collect();
    let mut kept = vec![own.clone()];
    for other in edge.near(face.bounds, pairs) {
        let held = &edge.every[other];
        if other == index {
            continue;
        }
        let shared = within(&own, &held.plan);
        if !some(&shared) {
            continue;
        }
        // Of two at one height the first stays.
        let tie = if other < index { LEVEL } else { -LEVEL };
        let outside = clip(&shared, |point| {
            sign * (held.at(point) - face.at(point)) + tie
        });
        if some(&outside) {
            kept = without(kept, &outside);
        }
        if kept.is_empty() {
            break;
        }
    }
    kept
}

/// Adds what lies nearest beneath `piece` of `face` everywhere to `sum`.
fn nearest(
    piece: &[Point3],
    face: &Face,
    beneath: &Faces,
    (band, pairs): ((f64, f64), &Cell<usize>),
    sum: &mut Sum,
) {
    let bounds = piece.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |[x0, y0, x1, y1], p| [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)],
    );
    let gap = |other: &Face, point: &Point3| face.at(point) - other.at(point);
    let candidates: Vec<(usize, Vec<Point3>)> = beneath
        .near(bounds, pairs)
        .into_iter()
        .filter_map(|index| {
            let other = &beneath.every[index];
            let shared = within(piece, &other.plan);
            let below = clip(&shared, |point| gap(other, point) + LINEAR_TOLERANCE);
            some(&below).then_some((index, below))
        })
        .collect();
    for (index, region) in &candidates {
        let other = &beneath.every[*index];
        let mut kept = vec![region.clone()];
        for (rival, taken) in &candidates {
            if rival == index {
                continue;
            }
            let held = &beneath.every[*rival];
            let shared = within(region, &taken.iter().map(|p| (p.x, p.y)).collect());
            if !some(&shared) {
                continue;
            }
            let tie = if rival < index { LEVEL } else { -LEVEL };
            let nearer = clip(&shared, |point| gap(other, point) - gap(held, point) + tie);
            if some(&nearer) {
                kept = without(kept, &nearer);
            }
        }
        for part in kept {
            sum.add(&part, (face, other), band);
        }
    }
}
