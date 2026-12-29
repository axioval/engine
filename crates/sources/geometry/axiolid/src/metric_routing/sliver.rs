//! The farthest point of a plan whose walls lie all but on one line.
//!
//! `axiolid-route` 0.4.0 takes a level's free region apart into triangles and
//! tells those within it by their centroid. In a building turned against the
//! axes, corners meant to lie on one line lie a rounding beside it: the
//! triangle between three of them has no width, spans the wall between two
//! rooms, and its rounded centroid may lie on the region's edge all the same.
//! The search then calls a part of the region out of reach that is no part of
//! it (axiolid/kernel#588).
//!
//! Such an answer is asked again over the region turned along its longest wall
//! and brought to a grid far finer than any model, where those corners do lie
//! on one line. What that moves is told in the bounds.

use axiolid_core::{Point2, Vec2};
use axiolid_overlay::{Polygon, Ring};
use axiolid_route::{Farthest, FarthestError};

use super::weighted::Map;
use crate::planar::ring_segments;
use crate::walkable::{Plan, ROUTE_BUDGET, contains};

/// A triangle no wider than this holds no part of a level, in metres.
const NO_WIDTH: f64 = 1.0e-6;

/// The grid the turned region is brought to, in metres.
const GRID: f64 = 1.0e-9;

/// How far inwards a point rounded off its region is looked for, in metres.
const INWARD: f64 = 1.0e-6;

/// What a map was built over: the region, the barriers and the weighted
/// starts.
type Over<'a> = (&'a Plan, &'a [Vec<Point2>], &'a [(Point2, f64)]);

/// The greatest distance found in a part of a level.
pub(super) struct Found {
    pub(super) lower: f64,
    pub(super) upper: f64,
    pub(super) witness: Option<Point2>,
    pub(super) cells: usize,
}

fn has_width([a, b, c]: &[Point2; 3]) -> bool {
    let longest = [*b - *a, *c - *b, *a - *c]
        .into_iter()
        .map(Vec2::length)
        .fold(0.0, f64::max);
    (*b - *a).perp_dot(*c - *a).abs() > NO_WIDTH * longest
}

/// `polygon` along `axis`, on the grid.
fn turned(polygon: &Polygon, axis: Vec2) -> Polygon {
    let ring = |ring: &Ring| {
        let mut points: Vec<Point2> = ring.points.iter().map(|&p| onto(p, axis)).collect();
        points.dedup();
        if points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        Ring { points }
    };
    Polygon {
        outer: ring(&polygon.outer),
        holes: polygon.holes.iter().map(ring).collect(),
    }
}

fn onto(p: Point2, axis: Vec2) -> Point2 {
    let snapped = |value: f64| (value / GRID).round() * GRID;
    let off = Vec2::new(p.x, p.y);
    Point2::new(snapped(off.dot(axis)), snapped(axis.perp_dot(off)))
}

/// The greatest distance `map` finds over `piece`, the map being one over
/// `domain` with `barriers` from `seeded`, which a weighted one is not.
pub(super) fn farthest(
    map: &Map,
    (domain, barriers, seeded): Over<'_>,
    piece: &Polygon,
    tolerance: f64,
) -> Result<Found, FarthestError> {
    let told = |found: Farthest, looser: f64| Found {
        lower: (found.distance.lower - looser).max(0.0),
        upper: found.distance.upper + looser,
        witness: found.witness,
        cells: found.cells,
    };
    let refused = match map.farthest(piece, tolerance) {
        Ok(found) => return Ok(told(found, 0.0)),
        Err(FarthestError::Unreachable { triangle })
            if map.spacing().is_none() && !has_width(&triangle) =>
        {
            FarthestError::Unreachable { triangle }
        }
        Err(error) => return Err(error),
    };
    let longest = domain
        .polygons()
        .iter()
        .flat_map(|polygon| ring_segments(&polygon.outer))
        .map(|(a, b)| b - a)
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
    let Some(axis) = longest.map(|wall| wall / wall.length()) else {
        return Err(refused);
    };
    let region: Vec<Polygon> = domain
        .polygons()
        .iter()
        .map(|polygon| turned(polygon, axis))
        .collect();
    let barriers: Vec<Vec<Point2>> = barriers
        .iter()
        .map(|barrier| barrier.iter().map(|&p| onto(p, axis)).collect())
        .collect();
    let seeds: Vec<(Point2, f64)> = seeded.iter().map(|&(p, w)| (onto(p, axis), w)).collect();
    let Ok(again) =
        axiolid_route::distance_map_within_weighted(&region, &barriers, &seeds, ROUTE_BUDGET)
    else {
        return Err(refused);
    };
    // Every corner, end and point moved by a grid's width at most, and no
    // shortest way has more corners than the region.
    #[allow(clippy::cast_precision_loss)]
    let looser = 4.0 * GRID * (domain.edges() + 4) as f64;
    match axiolid_route::farthest_point(&again, &turned(piece, axis), tolerance) {
        Ok(mut found) => {
            found.witness = found.witness.map(|p| {
                Point2::new(
                    p.x.mul_add(axis.x, -(p.y * axis.y)),
                    p.x.mul_add(axis.y, p.y * axis.x),
                )
            });
            Ok(told(found, looser))
        }
        Err(_) => Err(refused),
    }
}

/// `point`, or where rounding left it off one of `regions` the nearest point
/// tried that all of them hold, and how far that is.
pub(super) fn inward(regions: [&Plan; 2], point: Point2) -> (Point2, f64) {
    let held = |p: Point2| regions.iter().all(|region| contains(region, p));
    if held(point) {
        return (point, 0.0);
    }
    (0..32)
        .map(|step| {
            let angle = std::f64::consts::TAU * f64::from(step) / 32.0;
            point + Vec2::new(angle.cos(), angle.sin()) * INWARD
        })
        .find(|&p| held(p))
        .map_or((point, 0.0), |p| (p, INWARD))
}
