//! Sections through footprints known within deviations (#541).
//!
//! Each true footprint holds the measured one less every point within its
//! deviation of the outline, and lies in the measured one grown by it. So the
//! true section holds the intersection of the shrunk footprints and lies in
//! that of the grown ones ([`bracket`]), and its area lies between theirs.
//!
//! Its enclosing rectangle is that of its convex hull, which lies between the
//! hulls of the two intersections: with every point of the outer hull within
//! `e` of the inner one, the true hull lies within `e` of the inner one, and
//! [`rounded_rectangle`] holds the rectangle of every shape that near.
//!
//! Where the inner one is empty the footprints may share nothing. Two that
//! overlap by a strip no wider than their deviations only touch where those
//! are their coordinates' rounding, and share no section; anything else
//! refuses.

use axiolid_core::{Point2, Tolerance};
use axiolid_overlay::{Polygon, minimum_area_rectangle};

use super::{Chosen, Point, RectangleOrientation, hull_of, intersect, rounded_rectangle};
use super::{segment_distance, two_sided};
use crate::planar::{PlanarRefusal, bracket, bracket_width, polygon_area};

/// The most, in radians, a section's rectangle may be turned from the one
/// measured: its sides are bounded whatever the turn, and past this none of
/// them is still the width or the length.
const MOST_TURN: f64 = 0.1;

/// A footprint and how far the true one may lie from it.
pub(super) struct Known {
    pub(super) polygons: Vec<Polygon>,
    pub(super) deviation: f64,
}

/// What several footprints known within deviations share.
#[derive(Debug, PartialEq)]
pub(super) enum Shared {
    /// Nothing, or no more than their rounding.
    Nothing,
    /// An area and the short and the long side of its rectangle.
    Section {
        area: (f64, f64),
        sides: [(f64, f64); 2],
    },
}

/// The section `footprints` share; `rounded` where all their deviations are
/// only the rounding of their corners.
pub(super) fn section(
    footprints: &[Known],
    rounded: bool,
    tolerance: Tolerance,
) -> Result<Shared, String> {
    let refused = |error: PlanarRefusal| {
        let note = error.note();
        format!("the section cannot be computed{note}")
    };
    // About a point of their own, so that the overlay's grid is as fine as
    // the footprints are small; the deviations hold what moving them there
    // rounds.
    let origin = footprints
        .first()
        .and_then(|known| known.polygons.first()?.outer.points.first())
        .map_or(Point2::ZERO, |p| Point2::new(p.x.floor(), p.y.floor()));
    let mut grown = 0.0;
    let mut shared: Option<[Vec<Polygon>; 2]> = None;
    for known in footprints {
        let mut own = known.polygons.clone();
        for ring in own
            .iter_mut()
            .flat_map(|polygon| std::iter::once(&mut polygon.outer).chain(&mut polygon.holes))
        {
            for point in &mut ring.points {
                *point = Point2::new(point.x - origin.x, point.y - origin.y);
            }
        }
        grown += bracket_width(&own, known.deviation);
        let own = bracket(&own, known.deviation, tolerance).map_err(refused)?;
        shared = Some(match shared {
            None => own,
            Some(so_far) => {
                let [inner, outer] = so_far;
                let [own_inner, own_outer] = own;
                let both = |a: Vec<Polygon>, b: Vec<Polygon>| {
                    if a.is_empty() || b.is_empty() {
                        Ok(Vec::new())
                    } else {
                        intersect(a, b, tolerance).map_err(refused)
                    }
                };
                [both(inner, own_inner)?, both(outer, own_outer)?]
            }
        });
    }
    let [inner, outer] = shared.unwrap_or_default();
    let area = |polygons: &[Polygon]| polygons.iter().map(polygon_area).sum::<f64>();
    let hull = |polygons: &[Polygon]| -> Vec<Point> {
        hull_of(
            polygons
                .iter()
                .flat_map(|polygon| &polygon.outer.points)
                .map(|p| (p.x, p.y))
                .collect(),
        )
    };
    let (held, holding) = (hull(&inner), hull(&outer));
    if holding.len() < 3 {
        return Ok(Shared::Nothing);
    }
    if held.len() < 3 {
        // Two edges meant to coincide each lie their deviation off, and are
        // grown by as much again.
        if rounded && least_width(&holding) <= 2.0 * grown {
            return Ok(Shared::Nothing);
        }
        return Err(format!(
            "whether they share a section is undecided: at most {:.6} m², within what they are \
             known by",
            area(&outer)
        ));
    }
    let e = holding
        .iter()
        .map(|point| off_hull(*point, &held))
        .fold(0.0, f64::max);
    let points: Vec<Point2> = held.iter().map(|(x, y)| Point2::new(*x, *y)).collect();
    let kernel = minimum_area_rectangle(&points)
        .map_err(|_| "the section has no rectangle".to_owned())?
        .rectangle;
    let chosen = Chosen {
        axes: kernel.axes.map(|axis| [axis.x, axis.y]),
        centre: [kernel.centre.x, kernel.centre.y],
        halves: kernel.half_extents,
    };
    let sides = rounded_rectangle(&points, &chosen, e, MOST_TURN)
        .filter(|rectangle| rectangle.orientation == RectangleOrientation::Unique)
        .and_then(|rectangle| rectangle.sides())
        .ok_or_else(|| {
            format!(
                "the section is known within {e:.6} m, and several orientations may enclose it \
                 with the least area, so its width is not known"
            )
        })?;
    Ok(Shared::Section {
        area: two_sided(area(&inner), area(&outer)),
        sides,
    })
}

/// How far `point` lies outside the counter-clockwise convex `hull`.
fn off_hull(point: Point, hull: &[Point]) -> f64 {
    let edges = || (0..hull.len()).map(|index| (hull[index], hull[(index + 1) % hull.len()]));
    let inside =
        edges().all(|(a, b)| (b.0 - a.0) * (point.1 - a.1) - (b.1 - a.1) * (point.0 - a.0) >= 0.0);
    if inside {
        return 0.0;
    }
    edges()
        .map(|(a, b)| segment_distance(point, a, b))
        .fold(f64::INFINITY, f64::min)
}

/// The least width of a convex hull: square to one of its edges.
fn least_width(hull: &[Point]) -> f64 {
    (0..hull.len())
        .map(|index| {
            let (a, b) = (hull[index], hull[(index + 1) % hull.len()]);
            let length = super::distance(a, b);
            hull.iter()
                .map(|p| ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)).abs() / length)
                .fold(0.0, f64::max)
        })
        .fold(f64::INFINITY, f64::min)
}
