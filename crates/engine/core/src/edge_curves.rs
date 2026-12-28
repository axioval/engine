//! How tightly the edges of a footprint curve (#597).
//!
//! A footprint known only within some distance does not say how its edge
//! curves at a point: a wave smaller than that distance may bend as tightly
//! as it likes. What it does bound is the *sagitta* over a chord, how far the
//! edge bulges off a straight line between two of its points a stated length
//! apart, which is how curves are surveyed. An arc of radius `r` bulges by
//! `s` over a chord `c` with `r = c² / 8s + s / 2`, so the radius over every
//! such chord is known within bounds, whatever the edge's shape.
//!
//! An edge ends at a corner, where the outline turns by more than a stated
//! angle at one point. An edge curving towards the footprint's own side, as
//! the outside of a bend does, is an outer curve; one curving away, the inside
//! of the bend, an inner one. An S-bend has both on either edge.

/// Points of an outline nearer to each other than this are one.
const MERGED: f64 = 1.0e-6;

/// Positions of the chord along one edge, per chord length.
const PER_CHORD: f64 = 2048.0;

/// The most positions tried along one edge.
const MOST_POSITIONS: f64 = 1.0e6;

/// Curves whose least possible radius is greater than this, in metres, and
/// that may as well be straight, are left out.
const STRAIGHT: f64 = 1.0e4;

/// Which way an edge curves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EdgeSide {
    /// Away from the footprint: the inside of a bend.
    Inner,
    /// Around the footprint: the outside of a bend.
    Outer,
}

/// One edge's tightest curve to one side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeCurve {
    pub side: EdgeSide,
    /// The bounds of the least radius over any chord of the edge, in metres.
    /// The upper one is infinite where the edge may as well be straight.
    pub radius: (f64, f64),
    /// The length of the edge, in metres, along its points as given.
    pub length: f64,
    /// The middle of the chord it curves most tightly over.
    pub at: [f64; 2],
    /// Where the edge starts and ends, the footprint on its left. An edge
    /// without a corner starts and ends at its [`outermost`] point.
    pub ends: [[f64; 2]; 2],
}

type Point = [f64; 2];

fn less(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn size(a: Point) -> f64 {
    a[0].hypot(a[1])
}

fn along(a: Point, b: Point, t: f64) -> Point {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// How far the outline turns from `a` to `b`, to the left positive.
fn turn(a: Point, b: Point) -> f64 {
    cross(a, b).atan2(dot(a, b))
}

/// The index of the westernmost point of `ring`, the southernmost of those as
/// far west: the point an outline without a corner starts at wherever its
/// first point is, since none of its points is told apart otherwise.
#[must_use]
pub fn outermost(ring: &[Point]) -> usize {
    let west = ring.iter().map(|point| point[0]).fold(f64::MAX, f64::min);
    (0..ring.len())
        .filter(|&index| ring[index][0] <= west + MERGED)
        .min_by(|&a, &b| ring[a][1].total_cmp(&ring[b][1]))
        .unwrap_or(0)
}

/// `ring` without points lying on the one before.
fn told_apart(ring: &[Point]) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::with_capacity(ring.len());
    for point in ring {
        if points
            .last()
            .is_none_or(|last| size(less(*point, *last)) > MERGED)
        {
            points.push(*point);
        }
    }
    while points.len() > 1 && size(less(points[0], points[points.len() - 1])) <= MERGED {
        points.pop();
    }
    points
}

/// The edges of `ring`, each from one corner to the next, where the outline
/// turns by more than `corner` radians at one point. Without a corner it is
/// one edge that ends at the point it starts from.
#[must_use]
pub fn outline_edges(ring: &[Point], corner: f64) -> Vec<Vec<Point>> {
    let points = told_apart(ring);
    let count = points.len();
    if count < 3 {
        return Vec::new();
    }
    let corners: Vec<usize> = (0..count)
        .filter(|&index| {
            let before = less(points[index], points[(index + count - 1) % count]);
            let after = less(points[(index + 1) % count], points[index]);
            turn(before, after).abs() > corner
        })
        .collect();
    if corners.is_empty() {
        return vec![points.iter().copied().chain([points[0]]).collect()];
    }
    (0..corners.len())
        .map(|index| {
            let from = corners[index];
            let to = corners[(index + 1) % corners.len()];
            let span = if to > from {
                to - from
            } else {
                to + count - from
            };
            (0..=span)
                .map(|step| points[(from + step) % count])
                .collect()
        })
        .collect()
}

/// The curves of the edges of `rings`, each running with the footprint on its
/// left (outer rings counter-clockwise, holes clockwise), known within
/// `within` metres, over chords of `chord` metres; an edge ends where the
/// outline turns by more than `corner` radians at one point.
///
/// The order follows the rings; an edge curving both ways is listed twice,
/// its inner curve first.
#[must_use]
pub fn edge_curves(rings: &[Vec<Point>], within: f64, chord: f64, corner: f64) -> Vec<EdgeCurve> {
    let mut found = Vec::new();
    for ring in rings {
        for mut edge in outline_edges(ring, corner) {
            let mut ends = [edge[0], edge[edge.len() - 1]];
            // Only an edge without a corner ends at the very point it starts
            // from, or one with a single corner: that one keeps it.
            let closed = (0..2).all(|axis| ends[0][axis].total_cmp(&ends[1][axis]).is_eq()) && {
                let count = edge.len();
                turn(less(edge[0], edge[count - 2]), less(edge[1], edge[0])).abs() <= corner
            };
            if closed {
                ends = [edge[outermost(&edge)]; 2];
                // Run on past the start by as much as a chord spans.
                edge.extend_from_within(1..);
            }
            found.extend(
                along_edge(&edge, closed, within, chord)
                    .into_iter()
                    .map(|curve| EdgeCurve { ends, ..curve }),
            );
        }
    }
    found
}

/// The tightest bulge to one side found so far.
#[derive(Clone, Copy, Default)]
struct Bulge {
    /// The greatest it may be anywhere, with the chord it is over.
    most: f64,
    /// The greatest it surely is somewhere.
    sure: f64,
    at: Point,
}

fn along_edge(edge: &[Point], closed: bool, within: f64, chord: f64) -> Vec<EdgeCurve> {
    // The length along the edge up to each point, and how far it has turned.
    let mut reached = vec![0.0];
    let mut turned = vec![0.0];
    for index in 1..edge.len() {
        let step = less(edge[index], edge[index - 1]);
        reached.push(reached[index - 1] + size(step));
        turned.push(
            turned[index - 1]
                + if index + 1 < edge.len() {
                    turn(step, less(edge[index + 1], edge[index])).abs()
                } else {
                    0.0
                },
        );
    }
    let whole = reached[reached.len() - 1];
    let length = if closed { whole / 2.0 } else { whole };
    let point = |segment: usize, s: f64| {
        let span = reached[segment + 1] - reached[segment];
        along(
            edge[segment],
            edge[segment + 1],
            ((s - reached[segment]) / span).clamp(0.0, 1.0),
        )
    };
    let last = edge.len() - 2;
    let mut bulges = [Bulge::default(); 2];
    let mut measured = chord;
    let step = (chord / PER_CHORD).max(length / MOST_POSITIONS);
    let mut start = 0;
    let mut position = 0.0;
    let mut any = false;
    while position <= length {
        while start < last && reached[start + 1] <= position {
            start += 1;
        }
        let a = point(start, position);
        // The first point of the edge a chord away.
        let Some((end, b)) = (start..=last).find_map(|segment| {
            let to = edge[segment + 1];
            if size(less(to, a)) < chord {
                return None;
            }
            let from = if segment == start { a } else { edge[segment] };
            let (f, d) = (less(from, a), less(to, from));
            let (qa, qb, qc) = (dot(d, d), 2.0 * dot(f, d), dot(f, f) - chord * chord);
            let t = (-qb + (qb * qb - 4.0 * qa * qc).max(0.0).sqrt()) / (2.0 * qa);
            Some((segment, along(from, to, t.clamp(0.0, 1.0))))
        }) else {
            break;
        };
        any = true;
        let slack = 1.5
            * step
            * (turned[end] - turned[start])
                .min(std::f64::consts::FRAC_PI_2)
                .sin();
        bulge(edge, (start, a), (end, b), slack, within, &mut bulges);
        position += step;
    }
    if !any {
        // Shorter than a chord: over its own ends.
        let (a, b) = (edge[0], edge[last + 1]);
        measured = size(less(b, a));
        if measured <= 4.0 * within + MERGED {
            return Vec::new();
        }
        bulge(edge, (0, a), (last, b), 0.0, within, &mut bulges);
    }
    [EdgeSide::Inner, EdgeSide::Outer]
        .into_iter()
        .zip(bulges)
        .filter(|(_, bulge)| bulge.most > MERGED)
        .filter_map(|(side, bulge)| {
            let (short, long) = ((measured - 2.0 * within).max(0.0), measured + 2.0 * within);
            // Past half a chord the edge turns back within it: it is tighter
            // than the chord tells.
            let tight = if bulge.most >= 0.5 * short {
                0.0
            } else {
                short * short / (8.0 * bulge.most) + bulge.most / 2.0
            };
            let wide = if bulge.sure <= 0.0 {
                f64::INFINITY
            } else {
                long * long / (8.0 * bulge.sure) + bulge.sure / 2.0
            };
            (wide.is_finite() || tight < STRAIGHT).then_some(EdgeCurve {
                side,
                radius: (tight, wide.max(tight)),
                length,
                at: bulge.at,
                ends: [edge[0], edge[edge.len() - 1]],
            })
        })
        .collect()
}

/// Counts how far the edge bulges off the chord from `a`, on the segment
/// `start`, to `b`, on `end`: off its middle, to either side.
fn bulge(
    edge: &[Point],
    (start, a): (usize, Point),
    (end, b): (usize, Point),
    slack: f64,
    within: f64,
    bulges: &mut [Bulge; 2],
) {
    let chord = less(b, a);
    let long = size(chord);
    let direction = [chord[0] / long, chord[1] / long];
    let middle = long / 2.0;
    let mut from = a;
    for segment in start..=end {
        let to = if segment == end { b } else { edge[segment + 1] };
        let (f, t) = (dot(less(from, a), direction), dot(less(to, a), direction));
        if (f <= middle) != (t <= middle) {
            let share = if (t - f).abs() > 0.0 {
                (middle - f) / (t - f)
            } else {
                0.0
            };
            let off = cross(direction, less(along(from, to, share), a));
            let at = [a[0] + direction[0] * middle, a[1] + direction[1] * middle];
            // Left of the chord it curves away from the footprint's side.
            for (index, off) in [off, -off].into_iter().enumerate() {
                let (sure, most) = (off - 2.0 * within, off + 2.0 * within + slack);
                let held = &mut bulges[index];
                if most > held.most {
                    (held.most, held.at) = (most, at);
                }
                held.sure = held.sure.max(sure);
            }
        }
        from = to;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    fn arc(centre: Point, r: f64, (from, to): (f64, f64), off: f64) -> Vec<Point> {
        // As many chords as keep within `off` of the arc.
        let step = 2.0 * (1.0 - off / r).acos();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = ((to - from).abs() / step).ceil().max(1.0) as u32;
        (0..=count)
            .map(|index| {
                let angle = from + (to - from) * f64::from(index) / f64::from(count);
                [centre[0] + r * angle.cos(), centre[1] + r * angle.sin()]
            })
            .collect()
    }

    /// The annular sector of a curved ramp, its inner edge last.
    fn ramp(
        centre: Point,
        (inner, outer): (f64, f64),
        (from, to): (f64, f64),
        off: f64,
    ) -> Vec<Point> {
        let mut ring = arc(centre, outer, (from, to), off);
        ring.extend(arc(centre, inner, (to, from), off));
        ring
    }

    /// An edge says where it starts and ends, wherever the outline is listed
    /// from; a round one at its westernmost point.
    #[test]
    fn an_edge_says_where_it_starts_and_ends() {
        let near = |a: Point, b: Point| size(less(a, b)) < 1e-9;
        for turned in [0.0, 0.3, 2.0] {
            let ring = ramp([4.0, -7.0], (5.0, 8.0), (turned, turned + 1.0), 1e-3);
            let at = |r: f64, angle: f64| [4.0 + r * angle.cos(), -7.0 + r * angle.sin()];
            for start in [0, 5, ring.len() - 2] {
                let mut ring = ring.clone();
                ring.rotate_left(start);
                let curves = edge_curves(&[ring], 1e-3, 2.0, FRAC_PI_4);
                let outer = curves
                    .iter()
                    .find(|curve| curve.side == EdgeSide::Outer && curve.radius.1.is_finite())
                    .unwrap();
                assert!(near(outer.ends[0], at(8.0, turned)), "{outer:?}");
                assert!(near(outer.ends[1], at(8.0, turned + 1.0)), "{outer:?}");
            }
        }
        let mut disc = arc([1.0, 2.0], 3.0, (0.0, 2.0 * PI), 1e-3);
        disc.pop();
        let west = disc[outermost(&disc)];
        for start in [0, 11, 40] {
            let mut disc = disc.clone();
            disc.rotate_left(start);
            for curve in edge_curves(&[disc], 1e-3, 2.0, FRAC_PI_4) {
                assert!(near(curve.ends[0], west) && near(curve.ends[1], west));
            }
        }
    }

    #[test]
    fn the_radii_of_curved_ramps_lie_within_their_bounds() {
        for centre in [[0.0, 0.0], [412_000.0, 5_653_000.0]] {
            for off in [1e-5, 1e-4, 1e-3] {
                for (inner, outer) in [(5.0, 8.0), (12.5, 18.0), (100.0, 107.0)] {
                    for turned in [0.0, 0.3, 2.0] {
                        for angle in [0.4, FRAC_PI_2, PI] {
                            let ring = ramp(centre, (inner, outer), (turned, turned + angle), off);
                            let within = off + 1e-8;
                            let curves = edge_curves(&[ring], within, 2.0, FRAC_PI_4);
                            let sides: Vec<_> = curves
                                .iter()
                                .filter(|curve| curve.radius.1.is_finite())
                                .map(|curve| curve.side)
                                .collect();
                            for (side, r) in [(EdgeSide::Inner, inner), (EdgeSide::Outer, outer)] {
                                let held = curves
                                    .iter()
                                    .find(|curve| {
                                        curve.side == side
                                            && (curve.length - r * angle).abs() < 0.01 * r
                                    })
                                    .unwrap_or_else(|| panic!("{side:?} {r} {angle}: {curves:?}"));
                                let (low, high) = held.radius;
                                assert!(low <= r && r <= high, "{r}: {held:?}");
                                // Narrow where the bulge is well above `off`.
                                if off <= 1e-4 && r <= 20.0 {
                                    assert!(high - low < 0.03 * r, "{r}: {held:?}");
                                }
                            }
                            if off <= 1e-4 {
                                assert_eq!(sides.len(), 2, "{curves:?}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn straight_edges_and_corners_are_no_curves() {
        let square = vec![[0.0, 0.0], [30.0, 0.0], [30.0, 4.0], [0.0, 4.0]];
        assert_eq!(
            edge_curves(std::slice::from_ref(&square), 0.0, 2.0, FRAC_PI_4),
            []
        );
        // Known within a millimetre only, a straight edge may curve a little.
        for curve in edge_curves(&[square], 1e-3, 2.0, FRAC_PI_4) {
            assert!(curve.radius.0 > 200.0 && curve.radius.1.is_infinite());
        }
    }

    #[test]
    fn a_whole_circle_and_a_round_hole_curve_all_round() {
        let disc = {
            let mut ring = arc([1.0, 2.0], 6.0, (0.0, 2.0 * PI), 1e-5);
            ring.pop();
            ring
        };
        let mut hole = disc.clone();
        hole.reverse();
        for (ring, side) in [(disc, EdgeSide::Outer), (hole, EdgeSide::Inner)] {
            let curves = edge_curves(&[ring], 1e-5, 2.0, FRAC_PI_4);
            assert_eq!(curves.len(), 1, "{curves:?}");
            assert_eq!(curves[0].side, side);
            assert!(curves[0].radius.0 <= 6.0 && 6.0 <= curves[0].radius.1);
            assert!((curves[0].length - 12.0 * PI).abs() < 0.01);
        }
    }

    /// A lane bending one way, then the other: either edge curves both ways,
    /// and the tightest curve of a composed edge is the one told.
    #[test]
    fn a_composed_edge_tells_its_tightest_curve_to_either_side() {
        // Left about (0, 0), then right about (0, 25), the lane 4 m wide.
        let lane = |offset: f64| {
            let mut line = arc([0.0, 0.0], 10.0 + offset, (-FRAC_PI_2, 0.0), 1e-6);
            // On at (10, 0) heading +y, then right about (25, 0).
            line.extend(arc([25.0, 0.0], 15.0 - offset, (PI, FRAC_PI_2), 1e-6));
            line
        };
        let mut ring = lane(2.0);
        ring.extend(lane(-2.0).into_iter().rev());
        let curves = edge_curves(&[ring], 1e-6, 2.0, FRAC_PI_4);
        let least = |side| {
            curves
                .iter()
                .filter(|curve| curve.side == side && curve.radius.1.is_finite())
                .map(|curve| curve.radius)
                .fold((f64::INFINITY, f64::INFINITY), |a, b| {
                    (a.0.min(b.0), a.1.min(b.1))
                })
        };
        let inner = least(EdgeSide::Inner);
        assert!(
            inner.0 <= 8.0 && 8.0 <= inner.1 && inner.1 - inner.0 < 0.05,
            "{curves:?}"
        );
        let outer = least(EdgeSide::Outer);
        assert!(
            outer.0 <= 12.0 && 12.0 <= outer.1 && outer.1 - outer.0 < 0.1,
            "{curves:?}"
        );
    }

    /// A curve tighter than the chord tells is not told as wide.
    #[test]
    fn a_bend_tighter_than_half_the_chord_has_no_lower_bound() {
        let ring = ramp([0.0, 0.0], (0.5, 3.5), (0.0, PI), 1e-6);
        let inner = edge_curves(&[ring], 1e-6, 2.0, FRAC_PI_4)
            .into_iter()
            .find(|curve| curve.side == EdgeSide::Inner)
            .unwrap();
        assert!(inner.radius.0 <= 0.5, "{inner:?}");
    }
}
