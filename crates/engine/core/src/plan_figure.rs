//! What an outline measures as one figure: its enclosing rectangle, its
//! longest diagonal, its length all round and the areas it and its convex hull
//! enclose (#647, #652).
//!
//! The true outline lies within the outline's deviation `d` of the rings, so
//! every measure is an interval. The rectangle is the one of least area: of
//! the true outline it may stand at any angle where the measured one's area is
//! no more than `d` can explain, and its sides hold what they are at each of
//! those. Between two edges of the hull the area as a function of the angle
//! has no low point (it is a product of two cosines), so those angles run from
//! the edges inwards and are found by halving.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::FootprintOutline;

type P2 = [f64; 2];

/// An outline's measures as one figure, each `(lower, upper)` in metres or
/// square metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanFigure {
    /// The longer side of the enclosing rectangle of least area.
    pub length: (f64, f64),
    /// Its shorter side.
    pub width: (f64, f64),
    /// The longest distance between two of its points.
    pub diagonal: (f64, f64),
    /// The length of its outer rings.
    pub perimeter: (f64, f64),
    /// The area within them, holes filled.
    pub outer_area: (f64, f64),
    /// The area of its convex hull.
    pub convex_area: (f64, f64),
    /// How many parts it has that do not touch.
    pub pieces: (usize, usize),
}

fn less(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn apart(a: P2, b: P2) -> f64 {
    let [x, y] = less(a, b);
    x.hypot(y)
}

fn edges(ring: &[P2]) -> impl Iterator<Item = (P2, P2)> + '_ {
    (0..ring.len()).map(|index| (ring[index], ring[(index + 1) % ring.len()]))
}

fn length_of(ring: &[P2]) -> f64 {
    edges(ring).map(|(a, b)| apart(a, b)).sum()
}

fn area_of(ring: &[P2]) -> f64 {
    0.5 * edges(ring).map(|(a, b)| cross(a, b)).sum::<f64>().abs()
}

/// The convex hull, anticlockwise.
pub(crate) fn hull(mut points: Vec<P2>) -> Vec<P2> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let chain = |points: &mut dyn Iterator<Item = P2>| {
        let mut chain: Vec<P2> = Vec::new();
        for point in points {
            while let [.., a, b] = chain[..]
                && cross(less(b, a), less(point, a)) <= 0.0
            {
                chain.pop();
            }
            chain.push(point);
        }
        chain.pop();
        chain
    };
    let mut lower = chain(&mut points.iter().copied());
    lower.extend(chain(&mut points.iter().rev().copied()));
    lower
}

/// How far a point lies from a segment.
fn from_edge(p: P2, (a, b): (P2, P2)) -> f64 {
    let along = less(b, a);
    let square = along[0] * along[0] + along[1] * along[1];
    let off = less(p, a);
    let share = if square > 0.0 {
        ((off[0] * along[0] + off[1] * along[1]) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    apart(off, [share * along[0], share * along[1]])
}

/// Whether some corner of `ring` lies within `other`, off its edge: pieces of
/// one union never cross, so all of it then does.
fn lies_within(ring: &[P2], other: &[P2]) -> bool {
    ring.iter().any(|&p| {
        let inside = edges(other)
            .filter(|&(a, b)| {
                (a[1] > p[1]) != (b[1] > p[1])
                    && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
            })
            .count()
            % 2
            == 1;
        inside && edges(other).all(|edge| from_edge(p, edge) > TOUCHING)
    })
}

/// Parts nearer than this may touch.
const TOUCHING: f64 = 1.0e-6;

/// Areas this near one another, in parts, are one: which edge the least one
/// stands on is then rounding.
const ONE_AREA: f64 = 1.0e-9;

/// The hull's extents along and across the direction at `angle`.
fn extents(hull: &[P2], angle: f64) -> [f64; 2] {
    let (sin, cos) = angle.sin_cos();
    [[cos, sin], [-sin, cos]].map(|axis| {
        let (low, high) = hull
            .iter()
            .map(|p| p[0] * axis[0] + p[1] * axis[1])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                (low.min(at), high.max(at))
            });
        high - low
    })
}

/// The shorter and the longer side of the enclosing rectangle of least area.
fn sides(hull: &[P2], diagonal: f64, deviation: f64) -> [(f64, f64); 2] {
    let area = |angle: f64| extents(hull, angle).iter().product::<f64>();
    let mut angles: Vec<f64> = edges(hull)
        .map(|(a, b)| {
            let [x, y] = less(b, a);
            y.atan2(x).rem_euclid(FRAC_PI_2)
        })
        .collect();
    angles.sort_by(f64::total_cmp);
    let least = angles
        .iter()
        .map(|angle| area(*angle))
        .fold(f64::INFINITY, f64::min);
    let reach = diagonal + 2.0 * deviation;
    let most = least * (1.0 + ONE_AREA) + 8.0 * deviation * (reach + deviation);
    let mut found = [(f64::INFINITY, f64::NEG_INFINITY); 2];
    let mut hold = |angle: f64, over: f64| {
        let mut sides = extents(hull, angle);
        sides.sort_by(f64::total_cmp);
        // Between two angles a side may bulge over both ends' by this.
        let bulge = 0.5 * reach * over * over;
        for (range, side) in found.iter_mut().zip(sides) {
            range.0 = range.0.min(side);
            range.1 = range.1.max(side + bulge);
        }
    };
    for (index, &from) in angles.iter().enumerate() {
        let to = angles
            .get(index + 1)
            .copied()
            .unwrap_or(angles[0] + FRAC_PI_2);
        let ends = [from, to].map(|angle| area(angle) <= most);
        for (angle, near) in [from, to].into_iter().zip(ends) {
            if near {
                hold(angle, 0.0);
            }
        }
        if deviation <= 0.0 || ends == [false, false] {
            continue;
        }
        // The angle of greatest area between them, by thirds.
        let (mut low, mut high) = (from, to);
        for _ in 0..80 {
            let third = (high - low) / 3.0;
            if area(low + third) < area(high - third) {
                low += third;
            } else {
                high -= third;
            }
        }
        let top = f64::midpoint(low, high);
        for (end, near) in [from, to].into_iter().zip(ends) {
            if !near {
                continue;
            }
            let (mut within, mut beyond) = (end, top);
            if area(top) <= most {
                within = top;
            }
            for _ in 0..60 {
                let middle = f64::midpoint(within, beyond);
                if area(middle) <= most {
                    within = middle;
                } else {
                    beyond = middle;
                }
            }
            hold(beyond, (beyond - end).abs());
        }
    }
    let margin = 2.0 * deviation;
    found.map(|(low, high)| ((low - margin).max(0.0), high + margin))
}

impl PlanFigure {
    /// The figure `outline` traces.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn of(outline: &FootprintOutline) -> Self {
        let deviation = outline.deviation_metres();
        // About a point of its own, so that far coordinates lose nothing.
        let origin = outline.rings()[0][0];
        let rings: Vec<Vec<P2>> = outline
            .rings()
            .iter()
            .map(|ring| ring.iter().map(|&point| less(point, origin)).collect())
            .collect();
        // What stands in another's courtyard adds nothing to it.
        let outer: Vec<&Vec<P2>> = rings
            .iter()
            .enumerate()
            .filter(|&(index, ring)| {
                !rings
                    .iter()
                    .enumerate()
                    .any(|(other, around)| other != index && lies_within(ring, around))
            })
            .map(|(_, ring)| ring)
            .collect();
        let hull = hull(rings.iter().flatten().copied().collect());
        let diagonal = hull
            .iter()
            .enumerate()
            .flat_map(|(index, a)| hull[index + 1..].iter().map(|b| apart(*a, *b)))
            .fold(0.0, f64::max);
        let [width, length] = sides(&hull, diagonal, deviation);
        let round: f64 = outer.iter().map(|ring| length_of(ring)).sum();
        let corners: usize = outer.iter().map(|ring| ring.len()).sum();
        let within: f64 = outer.iter().map(|ring| area_of(ring)).sum();
        let give = |value: f64, off: f64| ((value - off).max(0.0), value + off);
        let disc = PI * deviation * deviation;
        // Rounded corners each move on their own; a curve drawn in chords is
        // longer by what a circle that much wider is.
        let round_off = if deviation <= TOUCHING {
            2.0 * deviation * corners as f64
        } else {
            2.0 * PI * deviation * outer.len() as f64
        };
        Self {
            length,
            width,
            diagonal: give(diagonal, 2.0 * deviation),
            perimeter: give(round, round_off),
            outer_area: give(within, 2.0 * round * deviation + disc),
            convex_area: give(area_of(&hull), length_of(&hull) * deviation + 3.0 * disc),
            pieces: (together(&rings, 2.0 * deviation + TOUCHING), rings.len()),
        }
    }
}

/// How many parts are left once those within `near` of one another are joined.
fn together(rings: &[Vec<P2>], near: f64) -> usize {
    let mut part: Vec<usize> = (0..rings.len()).collect();
    let touching = |one: &[P2], other: &[P2]| {
        let to = |points: &[P2], ring: &[P2]| {
            points
                .iter()
                .any(|&p| edges(ring).any(|edge| from_edge(p, edge) <= near))
        };
        to(one, other) || to(other, one)
    };
    for index in 0..rings.len() {
        for other in index + 1..rings.len() {
            if part[index] != part[other] && touching(&rings[index], &rings[other]) {
                let (kept, gone) = (part[index], part[other]);
                for owner in &mut part {
                    if *owner == gone {
                        *owner = kept;
                    }
                }
            }
        }
    }
    part.sort_unstable();
    part.dedup();
    part.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::{Evidence, ObjectId, SourceId};

    fn figure(rings: &[&[P2]], turned: f64, deviation: f64) -> PlanFigure {
        let source = SourceId::new("test", "a").unwrap();
        let (sin, cos) = turned.to_radians().sin_cos();
        let rings = rings
            .iter()
            .map(|ring| {
                ring.iter()
                    .map(|[x, y]| [x * cos - y * sin + 4.0e5, x * sin + y * cos + 5.0e6])
                    .collect()
            })
            .collect();
        let mut evidence = Evidence::exact(source.clone(), "outline");
        evidence.exact = deviation <= 0.0;
        let objects = vec![ObjectId::new(source, "1").unwrap()];
        PlanFigure::of(&FootprintOutline::try_new(objects, rings, deviation, evidence).unwrap())
    }

    fn near((low, high): (f64, f64), value: f64, off: f64) -> bool {
        low <= value + 1.0e-7 && value - 1.0e-7 <= high && high - low <= off + 1.0e-7
    }

    const L: [P2; 6] = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 4.0],
        [4.0, 4.0],
        [4.0, 8.0],
        [0.0, 8.0],
    ];

    #[test]
    fn an_l_is_measured_alike_however_it_stands() {
        for turned in [0.0, 17.0, 45.0, 301.0] {
            let l = figure(&[&L], turned, 0.0);
            assert!(near(l.length, 10.0, 0.0), "{l:?}");
            assert!(near(l.width, 8.0, 0.0), "{l:?}");
            assert!(near(l.diagonal, 164.0_f64.sqrt(), 0.0), "{l:?}");
            assert!(near(l.perimeter, 36.0, 0.0), "{l:?}");
            assert!(near(l.outer_area, 56.0, 0.0), "{l:?}");
            assert!(near(l.convex_area, 68.0, 0.0), "{l:?}");
            assert_eq!(l.pieces, (1, 1));
        }
    }

    #[test]
    fn a_house_apart_counts_and_one_in_a_courtyard_adds_no_area() {
        let block = |x: f64, y: f64, side: f64| {
            [[x, y], [x + side, y], [x + side, y + side], [x, y + side]]
        };
        let two = figure(
            &[&block(0.0, 0.0, 10.0), &block(20.0, 0.0, 10.0)],
            30.0,
            0.0,
        );
        assert!(near(two.length, 30.0, 0.0) && near(two.width, 10.0, 0.0));
        assert!(near(two.outer_area, 200.0, 0.0) && near(two.convex_area, 300.0, 0.0));
        assert_eq!(two.pieces, (2, 2));
        let inner = figure(&[&block(0.0, 0.0, 10.0), &block(4.0, 4.0, 2.0)], 30.0, 0.0);
        assert!(near(inner.outer_area, 100.0, 0.0) && near(inner.perimeter, 40.0, 0.0));
        assert_eq!(inner.pieces, (2, 2));
        // Corner to corner they may be one or two.
        let corner = figure(&[&block(0.0, 0.0, 10.0), &block(10.0, 10.0, 5.0)], 0.0, 0.0);
        assert_eq!(corner.pieces, (1, 2));
    }

    /// The bounds hold every figure whose corners moved by the deviation.
    #[test]
    fn what_is_not_known_widens_every_measure() {
        let off = 0.02;
        let told = figure(&[&L], 17.0, off);
        assert!(told.length.1 - told.length.0 < 0.3, "{told:?}");
        for step in 0..200_u32 {
            let moved: Vec<P2> = L
                .iter()
                .zip(1_u32..)
                .map(|([x, y], corner)| {
                    let angle = f64::from(step * corner * 7919 % 360).to_radians();
                    [x + off * angle.cos(), y + off * angle.sin()]
                })
                .collect();
            let true_one = figure(&[&moved], 17.0, 0.0);
            let holds = |(low, high): (f64, f64), (at, _): (f64, f64)| {
                assert!(
                    low - 1.0e-9 <= at && at <= high + 1.0e-9,
                    "{told:?} {true_one:?}"
                );
            };
            holds(told.length, true_one.length);
            holds(told.width, true_one.width);
            holds(told.diagonal, true_one.diagonal);
            holds(told.outer_area, true_one.outer_area);
            holds(told.convex_area, true_one.convex_area);
        }
    }

    /// Every edge of a triangle carries a rectangle of twice its area, so its
    /// sides are not one.
    #[test]
    fn sides_that_are_not_one_stay_open() {
        let triangle = figure(&[&[[0.0, 0.0], [4.0, 0.0], [0.0, 3.0]]], 0.0, 0.0);
        assert!(near(triangle.length, 4.0, 1.0) && triangle.length.1 >= 5.0 - 1.0e-9);
        assert!(triangle.width.0 <= 2.4 + 1.0e-9 && triangle.width.1 >= 3.0 - 1.0e-9);
    }
}
