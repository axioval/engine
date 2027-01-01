//! The farthest place of a plan from the nearest of several others
//! ([`axioval_engine::FarthestPlace`], #639).
//!
//! Straight on, the distance to one convex piece of a source is a convex
//! function of the place, so over a triangle it is greatest at a corner. The
//! distance to the nearest source is no greater than that to any one piece:
//! the least over the pieces of the greatest at the corners bounds a triangle
//! from above, and any place from below. Triangles are halved, the one with the
//! greatest bound first, until the two meet within [`CLOSE`] or [`MOST`] are
//! halved. From one window
//! the first triangles settle it, exactly.
//!
//! Round blockers, distances are those of a map over the free plan
//! (`axiolid-route`), started from places along the front of each source: where
//! the free plan comes nearest to it. They stand [`APART`] apart at most, so
//! what the map finds is too great by no more than half of that.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use axiolid_core::Point2;
use axiolid_overlay::{Polygon, Ring};
use axioval_engine::{FarthestPlace, FarthestPlaceRequest, PlanSpanError};
use axioval_ir::wording::Listed as _;
use axioval_ir::{Evidence, ObjectId};

use super::AxiolidPlanSpanService;
use crate::metric_routing::farthest_from_points;
use crate::planar::ring_segments;
use crate::walkable::{Plan, contains, point_segment_distance, subtract, trapezoids, union};

/// How close the bounds are brought to each other, in metres.
const CLOSE: f64 = 1.0e-7;

/// The same round what stands in the way, where each distance costs a search.
const MAPPED: f64 = 1.0e-4;

/// The most triangles halved.
const MOST: usize = 50_000;

/// How far apart places on a front stand at most, in metres, and the most of
/// them, beyond which they stand farther apart.
const APART: f64 = 0.02;
const MOST_FRONT: f64 = 400.0;

/// How much farther than the nearest place of a front another may lie and still
/// be on it, in metres.
const FRONT: f64 = 1.0e-4;

fn distance_to_piece(piece: &[Point2], p: Point2) -> f64 {
    let count = piece.len();
    let inside = (0..count).all(|index| {
        let (a, b) = (piece[index], piece[(index + 1) % count]);
        (b - a).perp_dot(p - a) >= 0.0
    });
    if inside {
        return 0.0;
    }
    (0..count)
        .map(|index| point_segment_distance(p, (piece[index], piece[(index + 1) % count])))
        .fold(f64::INFINITY, f64::min)
}

/// A triangle of the plan, its greatest bound and the distances at its corners.
struct Cell {
    corners: [Point2; 3],
    at: [Vec<f64>; 3],
    bound: f64,
}

impl Cell {
    fn new(corners: [Point2; 3], at: [Vec<f64>; 3]) -> Self {
        let pieces = at[0].len();
        let bound = (0..pieces)
            .map(|piece| at[0][piece].max(at[1][piece]).max(at[2][piece]))
            .fold(f64::INFINITY, f64::min);
        Self { corners, at, bound }
    }
}

impl PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Cell {}

impl PartialOrd for Cell {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Cell {
    fn cmp(&self, other: &Self) -> Ordering {
        self.bound.total_cmp(&other.bound)
    }
}

/// The greatest distance from a place of `plan` to the nearest of `sources`,
/// straight on: bounds, and the place the lower one is found at.
fn straight(plan: &Plan, sources: &[Plan]) -> Result<((f64, f64), Point2), String> {
    let pieces: Vec<Vec<Point2>> = sources.iter().flat_map(convex_pieces).collect();
    let away = |p: Point2| -> Vec<f64> {
        pieces
            .iter()
            .map(|piece| distance_to_piece(piece, p))
            .collect()
    };
    let nearest = |distances: &[f64]| distances.iter().copied().fold(f64::INFINITY, f64::min);
    let mut heap = BinaryHeap::new();
    let mut best: Option<(f64, Point2)> = None;
    let mut meet = |distances: &[f64], p: Point2| {
        let found = nearest(distances);
        if best.is_none_or(|(least, _)| found > least) {
            best = Some((found, p));
        }
        best.map_or(0.0, |(least, _)| least)
    };
    let mut least = 0.0;
    for piece in trapezoids(plan) {
        let corners = counter_clockwise(&piece.outer);
        for index in 1..corners.len().saturating_sub(1) {
            let corners = [corners[0], corners[index], corners[index + 1]];
            let at = corners.map(away);
            for (distances, &corner) in at.iter().zip(&corners) {
                least = meet(distances, corner);
            }
            heap.push(Cell::new(corners, at));
        }
    }
    let mut halved = 0;
    let greatest = loop {
        let Some(cell) = heap.pop() else {
            break least;
        };
        if cell.bound <= least + CLOSE {
            break cell.bound.max(least);
        }
        halved += 1;
        // Midway between two walls all along them, every place is as far: the
        // bounds then stay as wide as the triangles left are.
        if halved > MOST {
            break cell.bound;
        }
        // Across the longest side.
        let side = |index: usize| (cell.corners[(index + 1) % 3] - cell.corners[index]).length();
        let longest = (0..3)
            .max_by(|&a, &b| side(a).total_cmp(&side(b)))
            .unwrap_or(0);
        let next = (longest + 1) % 3;
        let other = (longest + 2) % 3;
        let middle = cell.corners[longest].midpoint(cell.corners[next]);
        let there = away(middle);
        least = meet(&there, middle);
        for end in [longest, next] {
            heap.push(Cell::new(
                [cell.corners[end], middle, cell.corners[other]],
                [cell.at[end].clone(), there.clone(), cell.at[other].clone()],
            ));
        }
    };
    let (least, at) = best.ok_or_else(|| message!("the plan has no area"))?;
    Ok(((least, greatest.max(least)), at))
}

/// A plan as convex pieces: a convex one as it is, any other in trapezoids.
fn convex_pieces(plan: &Plan) -> Vec<Vec<Point2>> {
    let convex = |points: &[Point2]| {
        let count = points.len();
        (0..count).all(|index| {
            let (a, b) = (points[index], points[(index + 1) % count]);
            let c = points[(index + 2) % count];
            (b - a).perp_dot(c - b) >= 0.0
        })
    };
    let mut pieces = Vec::new();
    for polygon in plan.polygons() {
        let whole = counter_clockwise(&polygon.outer);
        if polygon.holes.is_empty() && convex(&whole) {
            pieces.push(whole);
        } else {
            let cut = trapezoids(&Plan::piece(polygon.clone()));
            pieces.extend(cut.iter().map(|piece| counter_clockwise(&piece.outer)));
        }
    }
    pieces.retain(|piece| piece.len() > 2);
    pieces
}

fn counter_clockwise(ring: &Ring) -> Vec<Point2> {
    let mut points = ring.points.clone();
    if crate::planar::ring_area(ring) < 0.0 {
        points.reverse();
    }
    points
}

fn segments(plan: &Plan) -> Vec<(Point2, Point2)> {
    plan.polygons()
        .iter()
        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
        .flat_map(ring_segments)
        .collect()
}

/// The places a way to `source` ends at in the `free` plan, and how far it is
/// from there: along the source's own outline where it stands in the plan, else
/// where the plan comes nearest to it.
fn front(free: &Plan, source: &Plan, apart: f64) -> Vec<(Point2, f64)> {
    let along = |(a, b): (Point2, Point2)| {
        let count = ((b - a).length() / apart).ceil().max(1.0);
        let mut places = Vec::new();
        let mut part = 0.0;
        while part <= count {
            places.push(a.lerp(b, part / count));
            part += 1.0;
        }
        places
    };
    let own: Vec<(Point2, f64)> = segments(source)
        .into_iter()
        .flat_map(along)
        .filter(|&place| contains(free, place))
        .map(|place| (place, 0.0))
        .collect();
    if !own.is_empty() {
        return own;
    }
    let pieces = convex_pieces(source);
    let away = |place: Point2| {
        pieces
            .iter()
            .map(|piece| distance_to_piece(piece, place))
            .fold(f64::INFINITY, f64::min)
    };
    // The nearest place of each edge to each corner and edge of the source lies
    // at an end of either: feet of the source's corners count beside them.
    let corners: Vec<Point2> = pieces.iter().flatten().copied().collect();
    let places: Vec<(Point2, f64)> = segments(free)
        .into_iter()
        .flat_map(|(a, b)| {
            let span = b - a;
            let square = span.length_squared();
            let feet = corners
                .iter()
                .map(move |&corner| a + span * ((corner - a).dot(span) / square).clamp(0.0, 1.0));
            feet.chain(along((a, b))).collect::<Vec<_>>()
        })
        .map(|place| (place, away(place)))
        .collect();
    let nearest = places
        .iter()
        .map(|(_, away)| *away)
        .fold(f64::INFINITY, f64::min);
    places
        .into_iter()
        .filter(|(_, away)| *away <= nearest + FRONT)
        .collect()
}

impl AxiolidPlanSpanService {
    pub(super) fn farthest_place(
        &self,
        request: &FarthestPlaceRequest,
    ) -> Result<FarthestPlace, PlanSpanError> {
        let about = self.footprints.origin_of(&request.object);
        let mut deviation = 0.0_f64;
        let mut read = |object: &ObjectId| -> Result<Plan, PlanSpanError> {
            let footprint = self.known(object, about)?;
            deviation = deviation.max(footprint.deviation);
            let polygons = Self::polygons(object, &footprint.soup)?;
            if polygons.is_empty() {
                return Err(PlanSpanError::Unavailable(message!(
                    "{object} has no footprint (no body)",
                    object
                )));
            }
            Ok(Plan::of(&polygons))
        };
        let plan = read(&request.object)?;
        let sure = request
            .sources
            .iter()
            .map(&mut read)
            .collect::<Result<Vec<_>, _>>()?;
        let mut all = sure.clone();
        for object in &request.possible_sources {
            all.push(read(object)?);
        }
        let blockers = request
            .blockers
            .iter()
            .map(&mut read)
            .collect::<Result<Vec<_>, _>>()?;
        let unavailable = |why: String| {
            PlanSpanError::Unavailable(message!(
                "the farthest place of {object}: {why}",
                object = request.object,
                why
            ))
        };
        let measured = |sources: &[Plan]| -> Result<((f64, f64), Point2), String> {
            if blockers.is_empty() {
                return straight(&plan, sources);
            }
            let taken: Vec<Polygon> = blockers
                .iter()
                .flat_map(|blocker| blocker.polygons().to_vec())
                .collect();
            let free = subtract(&plan, &union(taken)?)?;
            let whole: f64 = sources
                .iter()
                .flat_map(segments)
                .map(|(a, b)| (b - a).length())
                .sum();
            let apart = APART.max(whole / MOST_FRONT);
            let seeds: Vec<(Point2, f64)> = sources
                .iter()
                .flat_map(|source| front(&free, source, apart))
                .collect();
            let ((low, high), at) = farthest_from_points(&free, &seeds, MAPPED)?;
            // A place between two of a front may be nearer by half a gap.
            Ok((((low - apart / 2.0 - FRONT).max(0.0), high), at))
        };
        let (known, at) = measured(&all).map_err(unavailable)?;
        let (low, high) = if request.possible_sources.is_empty() {
            known
        } else {
            (known.0, measured(&sure).map_err(unavailable)?.0.1)
        };
        // The plan and a source each lie off by their deviation at most.
        let off = 2.0 * deviation;
        let exact = deviation <= 0.0;
        Ok(FarthestPlace {
            request: request.clone(),
            distance: ((low - off).max(0.0), high + off),
            at: [at.x + about[0], at.y + about[1]],
            evidence: Evidence {
                source: request.object.source.clone(),
                locator: axioval_ir::locator!(
                    "axiolid:plan-span:farthest:{object}:from=[{sources}]:round={round}:\
                     at=({x:.6},{y:.6})",
                    object = request.object,
                    sources = request
                        .sources
                        .iter()
                        .chain(&request.possible_sources)
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .listed(","),
                    round = request.blockers.len(),
                    x = at.x + about[0],
                    y = at.y + about[1]
                ),
                exact,
                witness: None,
                place: None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(corners: &[[f64; 2]]) -> Plan {
        // Turned and moved, as a building may stand.
        let (sin, cos) = 0.6_f64.sin_cos();
        let points = corners
            .iter()
            .map(|[x, y]| Point2::new(cos * x - sin * y + 30.0, sin * x + cos * y - 70.0))
            .collect();
        Plan::piece(Polygon {
            outer: Ring { points },
            holes: Vec::new(),
        })
    }

    fn block(x: [f64; 2], y: [f64; 2]) -> Plan {
        plan(&[[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]])
    }

    fn near((low, high): (f64, f64), value: f64, within: f64) {
        assert!(
            low <= value + 1.0e-9 && value <= high + 1.0e-9 && high - low <= within,
            "[{low}, {high}] is not {value}"
        );
    }

    #[test]
    fn a_room_is_as_deep_as_its_farthest_corner_lies_from_a_window() {
        // 5 m wide, 6 m deep, the window 2 m wide in the middle of a side.
        let room = block([0.0, 5.0], [0.0, 6.0]);
        let window = block([1.5, 3.5], [-0.3, -0.2]);
        let (found, _) = straight(&room, std::slice::from_ref(&window)).unwrap();
        near(found, 1.5_f64.hypot(6.2), 1.0e-9);
        // As deep only as to the nearer of two, in the middle between them.
        let opposite = block([1.5, 3.5], [6.2, 6.3]);
        let (found, _) = straight(&room, &[window, opposite]).unwrap();
        near(found, 1.5_f64.hypot(3.2), 2.0 * CLOSE);
    }

    #[test]
    fn a_way_leads_round_the_corner_of_a_blocker() {
        // An L-shaped room, and the way round its inner corner.
        let room = plan(&[
            [0.0, 0.0],
            [8.0, 0.0],
            [8.0, 3.0],
            [3.0, 3.0],
            [3.0, 9.0],
            [0.0, 9.0],
        ]);
        let window = block([0.0, 3.0], [9.1, 9.2]);
        let (line, _) = straight(&room, std::slice::from_ref(&window)).unwrap();
        near(line, 5.0_f64.hypot(9.1), 1.0e-9);
        let seeds = front(&room, &window, 0.02);
        assert!(seeds.iter().all(|(_, away)| (away - 0.1).abs() < 1.0e-3));
        let (round, _) = farthest_from_points(&room, &seeds, 1.0e-5).unwrap();
        // Down to the corner at (3, 3), and on to (8, 0).
        near(round, 6.1 + 5.0_f64.hypot(3.0), 0.001);
    }
}
