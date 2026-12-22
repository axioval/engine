//! Footprints of bodies whose corners rounded apart (#540).
//!
//! The corners of one vertical edge, written turned and rounded, no longer
//! lie over one another: the shadow of the face beside it is a sliver a few
//! nanometres wide, which the plan overlay may refuse with the whole
//! footprint, and the area and the perimeter of the coordinates as they are
//! differ from those meant by nanometres.
//!
//! Such a body is read as one whose corners each lie within `r`, the
//! rounding of coordinates to single precision
//! ([`coordinate_rounding`]), of where they were meant. Corners within `2r`
//! of one another in plan may be one corner, so they are moved onto one of
//! them ([`settle`]), each by at most `s`. A corner of the shape meant then
//! lies within `d = r + s` of the settled one, and since a triangle's shadow
//! follows its corners linearly, so does every point of every shadow, and
//! the boundary of the footprint: `d` counts as deviation, and every bound
//! taken from a deviation holds the footprint meant. A slit or a strip no
//! wider than `2r` may be rounding altogether, and is no part of the shape.

use std::collections::{BTreeMap, BTreeSet};

use axiolid_core::{Point2, Point3, Tolerance};
use axiolid_overlay::{Polygon, Ring};

use crate::geometry::Triangle;
use crate::planar::{PlanarRefusal, plan_footprint, polygon_area, ring_perimeter};
use crate::walking_surface::{LEVEL_TOLERANCE, coordinate_rounding};

/// Triangles whose corners a rounding apart in plan are one again.
#[derive(Debug)]
pub(crate) struct Settled {
    pub(crate) soup: Vec<Triangle>,
    /// How far any corner may lie from where it was meant: `d` in the
    /// module's documentation.
    pub(crate) deviation: f64,
    /// The farthest any corner was moved: `s` there.
    pub(crate) moved: f64,
    /// Whether corners lay farther apart than a placement's own rounding
    /// explains, so that the coordinates were rounded.
    pub(crate) rounded: bool,
}

/// The plan point of a corner, comparable.
type Key = (u64, u64);

/// Adding zero makes a negative zero positive, so that both are one point.
fn key(point: &Point3) -> Key {
    ((point.x + 0.0).to_bits(), (point.y + 0.0).to_bits())
}

/// `soup` with the corners within twice `rounding` of one another in plan
/// moved onto the first of them; `None` where a chain of such corners
/// reaches farther than two corners can lie apart twice over, so that they
/// are no one corner.
pub(crate) fn settle(soup: &[Triangle], rounding: f64) -> Option<Settled> {
    let mut points: Vec<(f64, f64)> = soup
        .iter()
        .flatten()
        .map(|point| (point.x + 0.0, point.y + 0.0))
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    points.dedup();
    let reach = 2.0 * rounding;
    let mut first: Vec<usize> = (0..points.len()).collect();
    let root = |first: &[usize], mut index: usize| {
        while first[index] != index {
            index = first[index];
        }
        index
    };
    for index in 0..points.len() {
        let (x, y) = points[index];
        let after = points.iter().enumerate().skip(index + 1);
        for (other, (ox, oy)) in after.take_while(|(_, (ox, _))| ox - x <= reach) {
            if (ox - x).hypot(oy - y) <= reach {
                let (a, b) = (root(&first, index), root(&first, other));
                first[a.max(b)] = a.min(b);
            }
        }
    }
    let mut moved = 0.0_f64;
    let mut size = 1.0_f64;
    let mut onto = BTreeMap::new();
    for (index, (x, y)) in points.iter().enumerate() {
        let (rx, ry) = points[root(&first, index)];
        moved = moved.max((rx - x).hypot(ry - y));
        size = size.max(x.abs()).max(y.abs());
        onto.insert((x.to_bits(), y.to_bits()), (rx, ry));
    }
    if moved > 2.0 * reach {
        return None;
    }
    let soup = soup
        .iter()
        .map(|triangle| {
            triangle.map(|point| {
                let (x, y) = onto[&key(&point)];
                Point3::new(x, y, point.z)
            })
        })
        .collect();
    Some(Settled {
        soup,
        deviation: rounding + moved,
        moved,
        rounded: moved > LEVEL_TOLERANCE * size,
    })
}

/// [`settle`] within the rounding of `soup`'s own coordinates.
pub(crate) fn settled(soup: &[Triangle]) -> Option<Settled> {
    settle(soup, coordinate_rounding(soup.iter().flatten()))
}

/// A footprint measured over triangles, settled where it had to be.
pub(crate) struct Measured {
    /// The triangles measured.
    pub(crate) soup: Vec<Triangle>,
    pub(crate) polygons: Vec<Polygon>,
    /// What settling adds to the triangles' deviation: zero for the
    /// triangles as they came.
    pub(crate) rounding: f64,
}

impl Measured {
    pub(crate) fn area(&self) -> f64 {
        self.polygons.iter().map(polygon_area).sum()
    }

    pub(crate) fn perimeter(&self) -> f64 {
        rings(&self.polygons).map(ring_perimeter).sum()
    }
}

fn rings(polygons: &[Polygon]) -> impl Iterator<Item = &Ring> {
    polygons
        .iter()
        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
}

/// The footprint of `soup` as it is, else, where the overlay refuses that,
/// of its settled corners. A budget's refusal stands: the settled corners
/// have as many edges.
pub(crate) fn footprint(
    soup: Vec<Triangle>,
    tolerance: Tolerance,
) -> Result<Measured, PlanarRefusal> {
    let refused = match plan_footprint(&soup, tolerance) {
        Ok(polygons) => {
            return Ok(Measured {
                soup,
                polygons,
                rounding: 0.0,
            });
        }
        Err(refused) if refused.is_budget() => return Err(refused),
        Err(refused) => refused,
    };
    let Some(settled) = settled(&soup) else {
        return Err(refused);
    };
    let polygons = plan_footprint(&settled.soup, tolerance).map_err(|_| refused)?;
    Ok(Measured {
        soup: settled.soup,
        polygons,
        rounding: settled.deviation,
    })
}

/// Pairs of an outline's edge and a triangle's edge compared at most.
const MAX_PAIRS: usize = 200_000_000;

/// The outlines of a footprint whose corners may lie `d` off, as strips
/// about their edges that keep apart: the outline meant runs in them, once
/// through each.
struct Strips {
    /// Each ring's corners, those within `4d` of the last kept left out.
    outlines: Vec<Vec<Point2>>,
    /// `(from, to, ring, position in it)`, by their least x.
    edges: Vec<(Point2, Point2, usize, usize)>,
    /// How far the outline meant may lie from these.
    d: f64,
}

/// Why the outline meant of a footprint known within `d` is not the one
/// measured but for `d`: parts of it that near may be joined or apart.
pub(crate) fn pinched(polygons: &[Polygon], d: f64) -> Option<&'static str> {
    strips(polygons, d).err()
}

/// The [`Strips`] of `polygons`, or why two that are no neighbours meet.
fn strips(polygons: &[Polygon], d: f64) -> Result<Strips, &'static str> {
    let mut left_out = false;
    let mut outlines: Vec<Vec<Point2>> = Vec::new();
    for ring in rings(polygons) {
        let mut kept: Vec<Point2> = Vec::new();
        for point in &ring.points {
            if kept
                .last()
                .is_some_and(|last| (*point - *last).length() <= 4.0 * d)
            {
                left_out = true;
            } else {
                kept.push(*point);
            }
        }
        while kept.len() > 1 && (kept[kept.len() - 1] - kept[0]).length() <= 4.0 * d {
            kept.pop();
            left_out = true;
        }
        if kept.len() < 3 {
            return Err("its outline has a part no wider than the rounding of its coordinates");
        }
        outlines.push(kept);
    }
    let d = if left_out { 5.0 * d } else { d };
    // (from, to, ring, position in it), by their least x.
    let mut edges: Vec<(Point2, Point2, usize, usize)> = outlines
        .iter()
        .enumerate()
        .flat_map(|(ring, points)| {
            (0..points.len()).map(move |at| (points[at], points[(at + 1) % points.len()], ring, at))
        })
        .collect();
    edges.sort_by(|a, b| a.0.x.min(a.1.x).total_cmp(&b.0.x.min(b.1.x)));
    let mut strips = edges.iter().enumerate();
    if strips.any(|(index, a)| {
        edges[index + 1..]
            .iter()
            .take_while(|b| b.0.x.min(b.1.x) <= a.0.x.max(a.1.x) + 2.0 * d)
            .any(|b| {
                let count = outlines[a.2].len();
                let next = a.2 == b.2
                    && ((a.3 + 1) % count == b.3 || (b.3 + 1) % count == a.3 || count < 4);
                !next && apart((a.0, a.1), (b.0, b.1)) <= 2.0 * d
            })
    }) {
        return Err("two parts of its outline lie within the rounding of its coordinates");
    }
    Ok(Strips { outlines, edges, d })
}

/// The `(least, greatest)` length of the outline of the footprint meant,
/// where every corner of `soup` lies within `d` of its own and `polygons` is
/// `soup`'s footprint; `Err` says why there is none.
///
/// Corners of the outline within `4d` of the last one kept are left out,
/// which moves the outline by at most that and `d` to `5d`. Around each of
/// its edges `e` lies a strip of half width `d`, and the outline meant runs
/// in the strips. The strips of two edges not next to one another must not
/// meet, or the outline may close there or open, and there is no bound.
///
/// - **Least.** The strips of two edges meeting at the angle `a` part at
///   `d cot(a / 2)` from their corner; their ends reach `d` past it. The
///   outline crosses the strip of `e` between two square cuts
///   `d (1 + cot(a / 2))` from its ends, so it is at least that much shorter
///   than `e` there, and no two such stretches share any of it.
/// - **Greatest.** Within a strip the outline runs along edges of the
///   triangles meant. A piece is no longer than its run along `e` and across
///   it together. The runs along add up to `|e| + 2d` at most, the outline
///   passing each place of the strip once (a fold in it would be a slit
///   within the strip, which is rounding); the runs across to `2d`
///   for each triangle edge in the strip, however many pieces of it the
///   outline takes.
pub(crate) fn outline_length(
    polygons: &[Polygon],
    soup: &[Triangle],
    d: f64,
) -> Result<(f64, f64), &'static str> {
    let Strips { outlines, edges, d } = strips(polygons, d)?;
    let least = outlines
        .iter()
        .flat_map(|points| {
            let count = points.len();
            let cut = move |at: usize| {
                let corner = points[at];
                let to = points[(at + 1) % count] - corner;
                let from = points[(at + count - 1) % count] - corner;
                // cot(a / 2) = (1 + cos a) / sin a.
                let (sin, cos) = (to.perp_dot(from).abs(), to.dot(from));
                d * (1.0 + (to.length() * from.length() + cos) / sin)
            };
            (0..count).map(move |at| {
                let length = (points[(at + 1) % count] - points[at]).length();
                (length - cut(at) - cut((at + 1) % count)).max(0.0)
            })
        })
        .sum::<f64>();
    let sides: BTreeSet<[(u64, u64); 2]> = soup
        .iter()
        .flat_map(|[a, b, c]| [[a, b], [b, c], [c, a]])
        .map(|ends| {
            let mut ends = ends.map(key);
            ends.sort_unstable();
            ends
        })
        .collect();
    if sides.len().saturating_mul(edges.len()) > MAX_PAIRS {
        return Err("its outline is too detailed to bound its length");
    }
    let point = |(x, y): Key| Point2::new(f64::from_bits(x), f64::from_bits(y));
    let mut greatest = 0.0;
    for (from, to, ..) in &edges {
        let (low, high) = (from.min(*to), from.max(*to));
        let within = sides
            .iter()
            .filter(|[a, b]| {
                let (a, b) = (point(*a), point(*b));
                a.x.min(b.x) <= high.x + 2.0 * d
                    && a.x.max(b.x) >= low.x - 2.0 * d
                    && a.y.min(b.y) <= high.y + 2.0 * d
                    && a.y.max(b.y) >= low.y - 2.0 * d
                    && apart((*from, *to), (a, b)) <= 2.0 * d
            })
            .count();
        #[allow(clippy::cast_precision_loss)]
        let across = 2.0 * d * (within + 1) as f64;
        greatest += (*to - *from).length() + across;
    }
    if !least.is_finite() || !greatest.is_finite() {
        return Err("its outline turns back on itself");
    }
    Ok((least, greatest))
}

/// The distance between two segments: zero where they cross, else that of
/// one's end from the other.
fn apart(first: (Point2, Point2), second: (Point2, Point2)) -> f64 {
    let side = |(a, b): (Point2, Point2), p: Point2| (b - a).perp_dot(p - a);
    let parted =
        |line: (Point2, Point2), (a, b): (Point2, Point2)| side(line, a) * side(line, b) < 0.0;
    if parted(first, second) && parted(second, first) {
        return 0.0;
    }
    let off = |p: Point2, (a, b): (Point2, Point2)| {
        let along = b - a;
        let length = along.length_squared();
        let at = if length > 0.0 {
            ((p - a).dot(along) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p - (a + along * at)).length()
    };
    off(first.0, second)
        .min(off(first.1, second))
        .min(off(second.0, first))
        .min(off(second.1, first))
}
