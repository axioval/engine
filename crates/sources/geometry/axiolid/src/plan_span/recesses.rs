//! Recesses of footprints known within a deviation (#541).
//!
//! The true outline lies within `d` of the measured one, point by point, and
//! so does the true convex hull of the measured hull. A point's distance
//! from its hull then changes by at most `2d`.
//!
//! A recess lies between two places where the outline comes to its hull. How
//! near counts as coming to it is the resolution recesses are told at: a
//! footprint as exact as its coordinates takes [`RECESS_RESOLUTION`], one
//! known within `d` takes `2d` more. Where the measured outline lies within
//! [`RECESS_RESOLUTION`] of its hull, the true one surely comes to it at that
//! resolution; where it lies more than `4d` farther off, it surely does not
//! ([`apart`]). A stretch of the outline off its hull by the first measure
//! holds one by the second, or whether it is one recess, several or none is
//! open:
//!
//! - none: a pocket that shallow may be the deviation. Where the deviation is
//!   only the coordinates' rounding it is none; a chord approximation's is
//!   reported with a depth from zero, a recess that may be none.
//! - several: the outline between them may or may not come to the hull, so it
//!   refuses.
//! - one: each end of the mouth lies on the outline between where the two
//!   measures begin, `m` and `n` metres of it, and up to `d` off it. So the
//!   width is the measured one within `m + n + 2d`. The mouth's line passes
//!   within `f + d` of the measured one at both its ends, `f` the farthest
//!   those stretches of the outline lie off it, and turns about what lies
//!   between them: at a point `t` times their distance past either it is off
//!   by at most `1 + 2t` times that. The depth, a distance from it, is by
//!   that and `d`.

use axiolid_core::Point2;
use axiolid_overlay::Polygon;

use super::{Point, RECESS_RESOLUTION, distance, hull_of, segment_distance};
use crate::plan_area::rounded::pinched;

/// A recess with bounds on what it measures.
#[derive(Debug)]
pub(super) struct Bounded {
    pub(super) mouth: [Point; 2],
    pub(super) width: (f64, f64),
    pub(super) depth: (f64, f64),
}

/// A ring's outline from one of its hull's corners on, by the distance
/// along it.
struct Outline {
    corners: Vec<Point>,
    /// The distance along it of every corner, and of its end.
    at: Vec<f64>,
    /// A point of every hull edge and the unit normal into the hull.
    lines: Vec<(Point, Point)>,
}

impl Outline {
    fn of(ring: &[Point2]) -> Option<Self> {
        let mut corners: Vec<Point> = ring.iter().map(|p| (p.x, p.y)).collect();
        let hull = hull_of(corners.clone());
        if hull.len() < 3 {
            return None;
        }
        let first = corners.iter().position(|corner| *corner == hull[0])?;
        corners.rotate_left(first);
        let mut at = vec![0.0];
        for index in 0..corners.len() {
            let next = corners[(index + 1) % corners.len()];
            at.push(at[index] + distance(corners[index], next));
        }
        let lines = (0..hull.len())
            .map(|index| {
                let (a, b) = (hull[index], hull[(index + 1) % hull.len()]);
                let length = distance(a, b);
                (a, (-(b.1 - a.1) / length, (b.0 - a.0) / length))
            })
            .collect();
        Some(Self { corners, at, lines })
    }

    /// The point `along` metres along the outline.
    fn point(&self, along: f64) -> Point {
        let count = self.corners.len();
        let index = self.at[1..count].partition_point(|at| *at <= along);
        let (a, b) = (self.corners[index], self.corners[(index + 1) % count]);
        let length = self.at[index + 1] - self.at[index];
        let share = if length > 0.0 {
            ((along - self.at[index]) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (
            (b.0 - a.0).mul_add(share, a.0),
            (b.1 - a.1).mul_add(share, a.1),
        )
    }

    /// The points between two places along the outline: both and every
    /// corner between them.
    fn between(&self, from: f64, to: f64) -> impl Iterator<Item = Point> {
        self.corners
            .iter()
            .zip(&self.at)
            .filter(move |(_, at)| **at > from && **at < to)
            .map(|(corner, _)| *corner)
            .chain([self.point(from), self.point(to)])
    }

    /// The stretches of the outline farther than `off` from its hull. The
    /// distance from the hull is the least of those from its edges' lines,
    /// each linear along an edge of the outline, so an edge is that far off
    /// it over one stretch.
    fn apart(&self, off: f64) -> Vec<(f64, f64)> {
        let mut stretches: Vec<(f64, f64)> = Vec::new();
        let count = self.corners.len();
        for index in 0..count {
            let (a, b) = (self.corners[index], self.corners[(index + 1) % count]);
            let (mut low, mut high) = (0.0_f64, 1.0_f64);
            for (origin, normal) in &self.lines {
                let from = |p: Point| {
                    (p.0 - origin.0).mul_add(normal.0, (p.1 - origin.1) * normal.1) - off
                };
                let (start, end) = (from(a), from(b));
                if start <= 0.0 && end <= 0.0 {
                    high = 0.0;
                } else if start <= 0.0 {
                    low = low.max(start / (start - end));
                } else if end <= 0.0 {
                    high = high.min(start / (start - end));
                }
            }
            if high <= low {
                continue;
            }
            let length = self.at[index + 1] - self.at[index];
            let stretch = (
                length.mul_add(low, self.at[index]),
                if high >= 1.0 {
                    self.at[index + 1]
                } else {
                    length.mul_add(high, self.at[index])
                },
            );
            match stretches.last_mut() {
                // Joined over the corner between them.
                #[allow(clippy::float_cmp)]
                Some(last) if low <= 0.0 && last.1 == self.at[index] => last.1 = stretch.1,
                _ => stretches.push(stretch),
            }
        }
        stretches
    }
}

/// The recesses of the outlines of `polygons`, known within `d`; `rounded`
/// where that is only the rounding of its corners. `Err` says what leaves
/// them open.
pub(super) fn recesses(
    polygons: &[Polygon],
    d: f64,
    rounded: bool,
) -> Result<Vec<Bounded>, String> {
    if let Some(why) = pinched(polygons, d) {
        return Err(why.to_owned());
    }
    let mut found = Vec::new();
    for outline in polygons.iter().filter_map(|p| Outline::of(&p.outer.points)) {
        let surely = outline.apart(4.0f64.mul_add(d, RECESS_RESOLUTION));
        for (start, end) in outline.apart(RECESS_RESOLUTION) {
            let within: Vec<_> = surely
                .iter()
                .filter(|(from, to)| *from >= start && *to <= end)
                .collect();
            let (a, b) = (outline.point(start), outline.point(end));
            let place = || {
                message!(
                    "between ({a:.6}, {a_2:.6}) and ({b:.6}, {b_2:.6})",
                    a = a.0,
                    a_2 = a.1,
                    b = b.0,
                    b_2 = b.1
                )
            };
            let (from, to) = match within.as_slice() {
                [] if rounded => continue,
                [] => {
                    let line = distance(a, b);
                    let deepest = outline
                        .between(start, end)
                        .map(|corner| segment_distance(corner, a, b))
                        .fold(0.0, f64::max);
                    found.push(Bounded {
                        mouth: [a, b],
                        width: (0.0, 2.0f64.mul_add(d, line)),
                        depth: (0.0, 2.0f64.mul_add(d, deepest)),
                    });
                    continue;
                }
                [one] => **one,
                _ => {
                    return Err(message!(
                        "whether its outline {place} is one recess or several is undecided: it comes nearer to its hull than it is known within",
                        place = place()
                    ));
                }
            };
            let (before, after) = (from - start, end - to);
            let width = distance(a, b);
            let slack = 2.0f64.mul_add(d, before + after);
            if width <= slack {
                return Err(message!(
                    "the mouth of its recess {place} is no wider than it is known within",
                    place = place()
                ));
            }
            // Every point by its place along the mouth's line and off it.
            let u = ((b.0 - a.0) / width, (b.1 - a.1) / width);
            let about = |p: Point| {
                let off = (p.0 - a.0, p.1 - a.1);
                (
                    u.0.mul_add(off.0, u.1 * off.1),
                    u.0.mul_add(off.1, -(u.1 * off.0)).abs(),
                )
            };
            // Where the mouth's ends may lie: how far off its line, and the
            // stretch between them they surely span.
            let ends = |from: f64, to: f64| {
                outline
                    .between(from, to)
                    .map(about)
                    .fold((f64::INFINITY, f64::NEG_INFINITY, 0.0_f64), |so_far, at| {
                        (so_far.0.min(at.0), so_far.1.max(at.0), so_far.2.max(at.1))
                    })
            };
            let (first, last) = (ends(start, from), ends(to, end));
            let (near, far) = (first.1 + d, last.0 - d);
            if far <= near {
                return Err(message!(
                    "the mouth of its recess {place} is no wider than it is known within",
                    place = place()
                ));
            }
            let line = first.2.max(last.2) + d;
            let mut depth = (0.0_f64, 0.0_f64);
            for (along, deep) in outline.between(from, to).map(about) {
                let past = (near - along).max(along - far).max(0.0) / (far - near);
                let moved = line.mul_add(2.0f64.mul_add(past, 1.0), d);
                depth = (depth.0.max(deep - moved), depth.1.max(deep + moved));
            }
            found.push(Bounded {
                mouth: [a, b],
                width: (width - slack, width + slack),
                depth,
            });
        }
    }
    Ok(found)
}
