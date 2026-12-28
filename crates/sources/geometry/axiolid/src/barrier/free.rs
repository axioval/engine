//! The largest ball free of a barrier, its middle in a plane along a run.
//!
//! What is in the way is a set of convex shapes, and the distance to a convex
//! shape is a convex function of the place. The free radius at a place is the
//! least of those distances, so over a square of places it is nowhere greater
//! than any weighted mean of some of them is at the square's corners. With
//! the two bars to either side, weighted alike, that mean is half the clear
//! width everywhere between them: the bound is the width itself, not an
//! approximation of it. Squares are halved, the most promising first, until
//! the best place found and the bound on all others meet.

use std::cell::RefCell;
use std::collections::BinaryHeap;

use super::profile::{Line, Profile, range};

/// A place in the plane: along the run and up.
pub(super) type Place = [f64; 2];

/// A convex shape in the way.
#[derive(Clone, Debug)]
pub(super) enum Shape {
    /// A convex polygon in the plane.
    Flat(Vec<Place>),
    /// A triangle in space, `y` counted from the plane.
    Solid([[f64; 3]; 3]),
}

/// Radii closer than this are one, in metres.
const TIGHT: f64 = 2.0e-10;

/// Places whose radii lie within this of the greatest are as large.
const TIED: f64 = 1.0e-6;

/// How far a ball must reach into the band to count, in metres.
const REACHED: f64 = 1.0e-4;

/// The side of the grid shapes are kept in, and of the first squares.
const GRID: f64 = 0.1;
const FIRST: f64 = 0.2;

/// The most squares looked at; past them the bounds stay as wide as they are.
const MOST_SQUARES: usize = 150_000;

/// How many squares are looked at for the last nanometre, and how close is
/// close enough after them, in metres.
const PATIENT: usize = 2_000;
const LOOSE: f64 = 5.0e-5;

/// The most places kept for one radius.
const MOST_PLACES: usize = 4096;

fn cross(a: Place, b: Place) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// The nearest point to the origin on the segment `p` to `q`.
fn on_segment<const N: usize>(p: [f64; N], q: [f64; N]) -> [f64; N] {
    let mut along = [0.0; N];
    let (mut squared, mut toward) = (0.0, 0.0);
    for axis in 0..N {
        along[axis] = q[axis] - p[axis];
        squared += along[axis] * along[axis];
        toward -= p[axis] * along[axis];
    }
    let share = if squared > 0.0 {
        (toward / squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    std::array::from_fn(|axis| p[axis] + along[axis] * share)
}

fn size<const N: usize>(v: [f64; N]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

fn nearer<const N: usize>(points: impl Iterator<Item = [f64; N]>) -> [f64; N] {
    points
        .min_by(|p, q| size(*p).total_cmp(&size(*q)))
        .unwrap_or([f64::INFINITY; N])
}

impl Shape {
    /// The distance from `at`, and how it grows with the place.
    fn distance(&self, at: Place) -> (f64, Place) {
        let nearest = match self {
            Self::Flat(points) => {
                let off = |index: usize| {
                    let point = points[index % points.len()];
                    [point[0] - at[0], point[1] - at[1]]
                };
                let mut sides = (false, false);
                let mut area = 0.0;
                for index in 0..points.len() {
                    let (p, q) = (off(index), off(index + 1));
                    let side = cross(p, q);
                    area += side;
                    sides = (sides.0 || side < 0.0, sides.1 || side > 0.0);
                }
                if area.abs() > 1.0e-14 && !(sides.0 && sides.1) {
                    return (0.0, [0.0; 2]);
                }
                let [s, z] =
                    nearer((0..points.len()).map(|index| on_segment(off(index), off(index + 1))));
                [s, 0.0, z]
            }
            Self::Solid(corners) => {
                in_triangle(corners.map(|corner| [corner[0] - at[0], corner[1], corner[2] - at[1]]))
            }
        };
        let distance = size(nearest);
        if distance <= 0.0 {
            return (0.0, [0.0; 2]);
        }
        (distance, [-nearest[0] / distance, -nearest[2] / distance])
    }

    /// Whether the shape may meet the plane within a square.
    fn enters(&self, at: Place, half: f64) -> bool {
        let near = 1.0e-9;
        let Self::Solid(corners) = self else {
            let [s0, z0, s1, z1] = self.bounds();
            return s0 <= at[0] + half + near
                && at[0] - half - near <= s1
                && z0 <= at[1] + half + near
                && at[1] - half - near <= z1;
        };
        // Its corners in the plane, and where its edges pass it.
        let mut found = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for index in 0..3 {
            let (p, q) = (corners[index], corners[(index + 1) % 3]);
            let mut add = |s: f64, z: f64| {
                found = [
                    found[0].min(s),
                    found[1].min(z),
                    found[2].max(s),
                    found[3].max(z),
                ];
            };
            if p[1].abs() <= near {
                add(p[0], p[2]);
            }
            if (p[1] < 0.0) != (q[1] < 0.0) {
                let share = p[1] / (p[1] - q[1]);
                add(p[0] + (q[0] - p[0]) * share, p[2] + (q[2] - p[2]) * share);
            }
        }
        found[0] <= at[0] + half + near
            && at[0] - half - near <= found[2]
            && found[1] <= at[1] + half + near
            && at[1] - half - near <= found[3]
    }

    fn bounds(&self) -> [f64; 4] {
        let points: Vec<Place> = match self {
            Self::Flat(points) => points.clone(),
            Self::Solid(corners) => corners
                .iter()
                .map(|corner| [corner[0], corner[2]])
                .collect(),
        };
        points.iter().fold(
            [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ],
            |[s0, z0, s1, z1], [s, z]| [s0.min(*s), z0.min(*z), s1.max(*s), z1.max(*z)],
        )
    }

    /// Where the line through `at` along `axis` (0 the run, 1 up) meets it.
    fn met(&self, at: Place, axis: usize) -> Option<(f64, f64)> {
        let across = 1 - axis;
        let mut found: Option<(f64, f64)> = None;
        let mut add = |value: f64| {
            found = Some(found.map_or((value, value), |(low, high)| {
                (low.min(value), high.max(value))
            }));
        };
        let level = 1.0e-9;
        match self {
            Self::Flat(points) => {
                for (index, p) in points.iter().enumerate() {
                    let q = points[(index + 1) % points.len()];
                    let (from, to) = (p[across] - at[across], q[across] - at[across]);
                    if from.abs() <= level {
                        add(p[axis]);
                    }
                    if (from < 0.0) != (to < 0.0) {
                        add(p[axis] + (q[axis] - p[axis]) * from / (from - to));
                    }
                }
            }
            Self::Solid(corners) => {
                // The triangle as seen along the line: where it covers the
                // line's own point.
                let seen = corners.map(|corner| {
                    [
                        corner[1],
                        corner[if across == 0 { 0 } else { 2 }] - at[across],
                    ]
                });
                let height = corners.map(|corner| corner[if axis == 0 { 0 } else { 2 }]);
                let whole = cross(
                    [seen[1][0] - seen[0][0], seen[1][1] - seen[0][1]],
                    [seen[2][0] - seen[0][0], seen[2][1] - seen[0][1]],
                );
                if whole.abs() <= 1.0e-14 {
                    // Edge on: where its edges cross the line.
                    for index in 0..3 {
                        let (p, q) = (seen[index], seen[(index + 1) % 3]);
                        if p[0].abs() > level || q[0].abs() > level {
                            continue;
                        }
                        if p[1].abs() <= level {
                            add(height[index]);
                        }
                        if (p[1] < 0.0) != (q[1] < 0.0) {
                            let share = p[1] / (p[1] - q[1]);
                            add(height[index] + (height[(index + 1) % 3] - height[index]) * share);
                        }
                    }
                } else {
                    let shares = [0, 1, 2]
                        .map(|index| cross(seen[(index + 1) % 3], seen[(index + 2) % 3]) / whole);
                    if shares.iter().all(|share| *share >= -1.0e-7) {
                        add(shares.iter().zip(height).map(|(share, z)| share * z).sum());
                    }
                }
            }
        }
        found
    }
}

/// The point of a triangle nearest the origin.
#[allow(clippy::many_single_char_names)]
fn in_triangle([a, b, c]: [[f64; 3]; 3]) -> [f64; 3] {
    let less = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let times = |p: [f64; 3], q: [f64; 3]| {
        [
            p[1] * q[2] - p[2] * q[1],
            p[2] * q[0] - p[0] * q[2],
            p[0] * q[1] - p[1] * q[0],
        ]
    };
    let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let normal = times(less(b, a), less(c, a));
    let squared = dot(normal, normal);
    if squared > 1.0e-24 {
        let inside = [(a, b), (b, c), (c, a)]
            .into_iter()
            .all(|(p, q)| dot(times(less(q, p), normal), p) >= 0.0);
        if inside {
            let share = dot(a, normal) / squared;
            return normal.map(|x| x * share);
        }
    }
    nearer([on_segment(a, b), on_segment(b, c), on_segment(c, a)].into_iter())
}

/// A closed part of the barrier: its triangles and the box around them.
pub(super) struct Closed {
    pub(super) triangles: Vec<[[f64; 3]; 3]>,
    pub(super) low: [f64; 3],
    pub(super) high: [f64; 3],
}

impl Closed {
    /// Whether `point` lies inside: the triangles wind about it.
    pub(super) fn holds(&self, point: [f64; 3]) -> bool {
        if (0..3).any(|axis| point[axis] < self.low[axis] || point[axis] > self.high[axis]) {
            return false;
        }
        let turned: f64 = self
            .triangles
            .iter()
            .map(|corners| {
                let [a, b, c] = corners.map(|corner| {
                    [
                        corner[0] - point[0],
                        corner[1] - point[1],
                        corner[2] - point[2],
                    ]
                });
                let dot = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
                let (la, lb, lc) = (size(a), size(b), size(c));
                let volume = a[0] * (b[1] * c[2] - b[2] * c[1])
                    - a[1] * (b[0] * c[2] - b[2] * c[0])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]);
                volume.atan2(la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb)
            })
            .sum();
        turned.abs() > std::f64::consts::PI
    }
}

/// The plane a ball's middle lies in, and what is in the way.
pub(super) struct Plane<'a> {
    shapes: Vec<Shape>,
    grid: Vec<Vec<u32>>,
    /// In which walk of the grid each shape was last met, and the walks.
    met: RefCell<(Vec<u32>, u32)>,
    low: Place,
    size: [usize; 2],
    /// Where along the run the middle may lie, and how high.
    along: (f64, f64),
    up: (f64, f64),
    floor: &'a Profile,
    band: (f64, f64),
    /// The closed parts, and where across the run the plane lies.
    closed: &'a [Closed],
    across: f64,
}

/// The greatest radius: one surely free, and one no ball exceeds.
#[derive(Clone, Debug, Default)]
pub(super) struct Largest {
    pub(super) least: f64,
    pub(super) most: f64,
    /// The middles of the balls about as large as `least`.
    pub(super) places: Vec<Place>,
}

struct Square {
    most: f64,
    at: Place,
    half: f64,
}

impl PartialEq for Square {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Square {}
impl PartialOrd for Square {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Square {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.most
            .total_cmp(&other.most)
            .then(self.half.total_cmp(&other.half))
            .then(other.at[0].total_cmp(&self.at[0]))
            .then(other.at[1].total_cmp(&self.at[1]))
    }
}

/// A shape near a square's middle: its distance and slope there, and its
/// distances at the corners.
struct Near {
    shape: u32,
    slope: Place,
    corners: [f64; 4],
}

impl<'a> Plane<'a> {
    pub(super) fn new(
        shapes: Vec<Shape>,
        (along, up): ((f64, f64), (f64, f64)),
        (floor, band): (&'a Profile, (f64, f64)),
        (closed, across): (&'a [Closed], f64),
    ) -> Self {
        let low = [along.0 - 1.0, up.0 - 1.0];
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = |span: f64| ((span + 2.0) / GRID).ceil().clamp(1.0, 4096.0) as usize;
        let size = [count(along.1 - along.0), count(up.1 - up.0)];
        let mut plane = Self {
            met: RefCell::new((vec![0; shapes.len()], 0)),
            shapes,
            grid: vec![Vec::new(); size[0] * size[1]],
            low,
            size,
            along,
            up,
            floor,
            band,
            closed,
            across,
        };
        for (index, shape) in plane.shapes.iter().enumerate() {
            let [s0, z0, s1, z1] = shape.bounds();
            let (from, to) = (plane.cell([s0, z0]), plane.cell([s1, z1]));
            for row in from[1]..=to[1] {
                for column in from[0]..=to[0] {
                    plane.grid[row * size[0] + column]
                        .push(u32::try_from(index).unwrap_or(u32::MAX));
                }
            }
        }
        plane
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn cell(&self, at: Place) -> [usize; 2] {
        [0, 1].map(|axis| {
            (((at[axis] - self.low[axis]) / GRID).max(0.0) as usize).min(self.size[axis] - 1)
        })
    }

    /// Calls `each` with the shapes of ever wider rings of the grid about
    /// `at`, until `each` says how far suffices. Each comes once.
    fn around(&self, at: Place, mut each: impl FnMut(u32) -> f64) {
        let [column, row] = self.cell(at);
        let mut enough = f64::INFINITY;
        let mut met = self.met.borrow_mut();
        let (met, walks) = &mut *met;
        *walks = walks.wrapping_add(1);
        for ring in 0..self.size[0].max(self.size[1]) {
            #[allow(clippy::cast_precision_loss)]
            if (ring as f64 - 1.0) * GRID > enough {
                return;
            }
            let rows = row.saturating_sub(ring)..=(row + ring).min(self.size[1] - 1);
            for r in rows {
                let edge = r + ring == row || r == row + ring;
                let mut look = |c: usize| {
                    for shape in &self.grid[r * self.size[0] + c] {
                        let last = &mut met[*shape as usize];
                        if std::mem::replace(last, *walks) != *walks {
                            enough = each(*shape);
                        }
                    }
                };
                if edge {
                    for c in column.saturating_sub(ring)..=(column + ring).min(self.size[0] - 1) {
                        look(c);
                    }
                } else {
                    if let Some(c) = column.checked_sub(ring) {
                        look(c);
                    }
                    if ring > 0 && column + ring < self.size[0] {
                        look(column + ring);
                    }
                }
            }
        }
    }

    /// The free radius about `at`.
    fn free(&self, at: Place) -> f64 {
        let mut least = f64::INFINITY;
        self.around(at, |shape| {
            least = least.min(self.shapes[shape as usize].distance(at).0);
            least
        });
        least
    }

    /// Whether a ball about `at` reaches into the band.
    fn reaches(&self, (z0, z1): (f64, f64), (s0, s1): (f64, f64), radius: f64) -> bool {
        let (low, high) = range(self.floor, s0, s1);
        low <= high
            && z0 - high - radius < self.band.1 - REACHED
            && z1 - low + radius > self.band.0 + REACHED
    }

    fn admits(&self, at: Place, radius: f64) -> bool {
        self.along.0 <= at[0]
            && at[0] <= self.along.1
            && self.reaches((at[1], at[1]), (at[0], at[0]), radius)
            && !self.inside(at)
    }

    fn inside(&self, at: Place) -> bool {
        self.closed
            .iter()
            .any(|part| part.holds([at[0], self.across, at[1]]))
    }

    /// Whether a whole square lies inside a closed part: its middle does, and
    /// no face passes the plane within it.
    fn buried(&self, at: Place, half: f64) -> bool {
        if !self.inside(at) {
            return false;
        }
        let mut meets = false;
        self.around(at, |shape| {
            meets |= self.shapes[shape as usize].enters(at, half);
            if meets { 0.0 } else { half }
        });
        !meets
    }

    /// The bound on the free radius over a square, a radius surely free
    /// near it and where; `None` where no more than `least` is.
    fn look(&self, at: Place, half: f64, least: f64) -> Option<(f64, Option<(f64, Place)>)> {
        let far = half * std::f64::consts::SQRT_2;
        let mut found: Vec<(f64, Place, u32)> = Vec::new();
        let mut nearest = f64::INFINITY;
        self.around(at, |shape| {
            let (distance, slope) = self.shapes[shape as usize].distance(at);
            nearest = nearest.min(distance);
            if distance <= nearest + 3.0 * far {
                found.push((distance, slope, shape));
            }
            nearest + 3.0 * far
        });
        let mut most = nearest + far;
        if most <= least || (nearest < far && self.buried(at, half)) {
            return None;
        }
        // The nearest in each of twelve directions: bars to either side, not
        // twelve faces of one.
        let mut sectors: [Option<(f64, Place, u32)>; 12] = [None; 12];
        for held in found {
            let angle = held.1[1].atan2(held.1[0]) / std::f64::consts::TAU + 0.5;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let sector = ((angle * 12.0) as usize).min(11);
            if sectors[sector].is_none_or(|best| held.0 < best.0) {
                sectors[sector] = Some(held);
            }
        }
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(s, z)| [at[0] + half * s, at[1] + half * z]);
        let near: Vec<Near> = sectors
            .into_iter()
            .flatten()
            .map(|(_, slope, shape)| Near {
                shape,
                slope,
                corners: corners.map(|corner| self.shapes[shape as usize].distance(corner).0),
            })
            .collect();
        let mut by: Vec<u32> = Vec::new();
        let mut tried = |parts: &[(f64, &Near)]| {
            let bound = (0..4)
                .map(|corner| {
                    parts
                        .iter()
                        .map(|(share, near)| share * near.corners[corner])
                        .sum::<f64>()
                })
                .fold(0.0, f64::max);
            if bound < most {
                most = bound;
                by = parts.iter().map(|(_, near)| near.shape).collect();
            }
        };
        for (first, a) in near.iter().enumerate() {
            tried(&[(1.0, a)]);
            for (second, b) in near.iter().enumerate().skip(first + 1) {
                let (la, lb) = (size(a.slope), size(b.slope));
                if la + lb > 0.0 {
                    tried(&[(lb / (la + lb), a), (la / (la + lb), b)]);
                }
                for c in &near[second + 1..] {
                    let shares = [
                        cross(b.slope, c.slope),
                        cross(c.slope, a.slope),
                        cross(a.slope, b.slope),
                    ];
                    let whole: f64 = shares.iter().sum();
                    let shares = shares.map(|share| share / whole);
                    if shares.iter().all(|share| *share > 0.0) {
                        tried(&[(shares[0], a), (shares[1], b), (shares[2], c)]);
                    }
                }
            }
        }
        if most <= least {
            return None;
        }
        // A ball at the middle, and one moved to where the shapes that bound
        // the square are equally far.
        let mut best: Option<(f64, Place)> = None;
        let balanced = self.balanced(at, &by, 2.0 * far);
        for (radius, place) in [(nearest, at)]
            .into_iter()
            .chain(balanced.map(|place| (self.free(place), place)))
        {
            if best.is_none_or(|(held, _)| radius > held) && self.admits(place, radius) {
                best = Some((radius, place));
            }
        }
        if best.is_none() && nearest >= far && self.inside(at) {
            return None;
        }
        Some((most, best))
    }

    /// The place near `at` equally far from two or three shapes.
    fn balanced(&self, at: Place, by: &[u32], reach: f64) -> Option<Place> {
        let mut place = at;
        for _ in 0..8 {
            let held: Vec<(f64, Place)> = by
                .iter()
                .map(|shape| self.shapes[*shape as usize].distance(place))
                .collect();
            let step = match held[..] {
                [(a, ga), (b, gb)] => {
                    let toward = [ga[0] - gb[0], ga[1] - gb[1]];
                    let squared = toward[0] * toward[0] + toward[1] * toward[1];
                    if squared <= 0.0 {
                        return None;
                    }
                    toward.map(|x| x * (b - a) / squared)
                }
                [(a, ga), (b, gb), (c, gc)] => {
                    let first = (b - a, [ga[0] - gb[0], ga[1] - gb[1]]);
                    let second = (c - a, [ga[0] - gc[0], ga[1] - gc[1]]);
                    let whole = cross(first.1, second.1);
                    if whole.abs() <= 1.0e-12 {
                        return None;
                    }
                    [
                        (first.0 * second.1[1] - second.0 * first.1[1]) / whole,
                        (first.1[0] * second.0 - second.1[0] * first.0) / whole,
                    ]
                }
                _ => return None,
            };
            place = [place[0] + step[0], place[1] + step[1]];
            if size([place[0] - at[0], place[1] - at[1]]) > reach {
                return None;
            }
            if size(step) <= 1.0e-13 {
                break;
            }
        }
        Some(place)
    }

    /// The greatest radius above `closed`, and where; none above it is zero.
    /// Given up once one of `enough` or more is found.
    pub(super) fn largest(&self, closed: f64, enough: f64) -> Largest {
        let mut waiting = BinaryHeap::new();
        let mut best = Largest {
            least: closed,
            most: closed,
            places: Vec::new(),
        };
        let mut found: Vec<(f64, Place)> = Vec::new();
        let mut unsettled = closed;
        let mut looked = 0_usize;
        let add = |at: Place,
                   half: f64,
                   best: &mut Largest,
                   found: &mut Vec<(f64, Place)>,
                   waiting: &mut BinaryHeap<Square>| {
            let (s, z) = (
                (
                    (at[0] - half).max(self.along.0),
                    (at[0] + half).min(self.along.1),
                ),
                (at[1] - half, at[1] + half),
            );
            if s.0 > s.1 {
                return;
            }
            let Some((most, held)) = self.look(at, half, (best.least - TIED).max(closed)) else {
                return;
            };
            if !self.reaches(z, s, most) {
                return;
            }
            if let Some((radius, place)) = held {
                best.least = best.least.max(radius);
                if radius >= best.least - TIED && radius > closed && found.len() < MOST_PLACES {
                    found.push((radius, place));
                }
            }
            waiting.push(Square { most, at, half });
        };
        let mut z = self.up.0 + FIRST / 2.0;
        while z - FIRST / 2.0 < self.up.1 {
            let mut s = self.along.0 + FIRST / 2.0;
            while s - FIRST / 2.0 < self.along.1 {
                add([s, z], FIRST / 2.0, &mut best, &mut found, &mut waiting);
                s += FIRST;
            }
            z += FIRST;
        }
        while let Some(square) = waiting.pop() {
            if square.most <= best.least - TIED {
                break;
            }
            // Only looked at further for the other places as large.
            let settled = square.most <= best.least + TIGHT;
            if settled && square.half < 0.02 {
                continue;
            }
            looked += 1;
            let done = looked > MOST_SQUARES
                || best.least >= enough
                || (looked > PATIENT && square.most <= best.least + LOOSE);
            if square.half < 1.0e-6 || done {
                unsettled = unsettled.max(square.most);
                if done {
                    break;
                }
                continue;
            }
            let half = square.half / 2.0;
            for (ds, dz) in [(-half, -half), (half, -half), (half, half), (-half, half)] {
                add(
                    [square.at[0] + ds, square.at[1] + dz],
                    half,
                    &mut best,
                    &mut found,
                    &mut waiting,
                );
            }
        }
        best.most = best.least.max(unsettled);
        found.retain(|(radius, _)| *radius >= best.least - TIED);
        found.sort_by(|(_, p), (_, q)| p[0].total_cmp(&q[0]).then(p[1].total_cmp(&q[1])));
        best.places = found.into_iter().map(|(_, place)| place).collect();
        best
    }

    /// How high the plane is.
    pub(super) fn height(&self) -> f64 {
        self.up.1 - self.up.0
    }

    /// The clear length through `at` along the run, and upwards.
    pub(super) fn clear(&self, at: Place, axis: usize) -> f64 {
        let ends = if axis == 0 { self.along } else { self.up };
        let (mut low, mut high) = ends;
        for shape in &self.shapes {
            if let Some((from, to)) = shape.met(at, axis) {
                if from <= at[axis] && to >= at[axis] {
                    return 0.0;
                }
                if to < at[axis] {
                    low = low.max(to);
                } else {
                    high = high.min(from);
                }
            }
        }
        (high - low).max(0.0)
    }
}

/// What lies under a line, or over it, as a shape.
pub(super) fn beyond(line: &Line, up: bool) -> Shape {
    let far = if up {
        line.za.max(line.zb) + 5.0
    } else {
        line.za.min(line.zb) - 5.0
    };
    Shape::Flat(vec![
        [line.a, line.za],
        [line.b, line.zb],
        [line.b, far],
        [line.a, far],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(s: (f64, f64), z: (f64, f64)) -> Shape {
        Shape::Flat(vec![[s.0, z.0], [s.1, z.0], [s.1, z.1], [s.0, z.1]])
    }

    fn largest(shapes: Vec<Shape>, band: (f64, f64)) -> Largest {
        let floor = vec![Line {
            a: -1.0,
            b: 4.0,
            za: 0.0,
            zb: 0.0,
        }];
        Plane::new(shapes, ((0.0, 3.0), (0.0, 1.0)), (&floor, band), (&[], 0.0))
            .largest(0.001, f64::INFINITY)
    }

    /// Two rails with bars between them, a wider gap somewhere.
    fn fence(wide: f64) -> Vec<Shape> {
        let mut shapes = vec![
            block((-1.0, 4.0), (-1.0, 0.1)),
            block((-1.0, 4.0), (0.95, 2.0)),
        ];
        let mut s = 0.0;
        while s < 3.0 {
            shapes.push(block((s, s + 0.02), (0.1, 0.95)));
            s += if (1.0..1.1).contains(&s) {
                0.02 + wide
            } else {
                0.12
            };
        }
        shapes.push(block((s, s + 1.0), (0.1, 0.95)));
        shapes
    }

    #[test]
    fn the_widest_gap_between_bars_is_found_exactly() {
        for wide in [0.11, 0.137, 0.3] {
            let found = largest(fence(wide), (0.0, 1.0));
            assert!((2.0 * found.least - wide).abs() < 1.0e-9, "{found:?}");
            assert!(found.most - found.least < 1.0e-9, "{found:?}");
        }
    }

    #[test]
    fn a_ball_in_a_corner_of_three_is_settled() {
        // The triangle under a rail between a tread and its riser.
        let shapes = vec![
            block((-1.0, 4.0), (-1.0, 0.0)),
            block((1.0, 5.0), (-1.0, 3.0)),
            Shape::Flat(vec![[-2.0, -1.0], [4.0, 2.0], [-2.0, 6.0]]),
        ];
        let found = largest(shapes, (0.0, 1.0));
        // Right-angled, its sides one half and one metre.
        let radius = (0.5 + 1.0 - 1.25_f64.sqrt()) / 2.0;
        assert!((found.least - radius).abs() < 1.0e-9, "{found:?} {radius}");
        assert!(found.most - found.least < 1.0e-9, "{found:?}");
    }

    #[test]
    fn what_only_lies_above_the_band_is_left_out() {
        let shapes = || {
            vec![
                block((-1.0, 4.0), (-1.0, 0.06)),
                block((-1.0, 4.0), (0.1, 0.6)),
                block((-1.0, 4.0), (0.9, 2.0)),
                block((-1.0, 0.0), (-1.0, 2.0)),
                block((3.0, 4.0), (-1.0, 2.0)),
            ]
        };
        let low = largest(shapes(), (0.0, 0.5));
        assert!((low.least - 0.02).abs() < 1.0e-9, "{low:?}");
        let all = largest(shapes(), (0.0, 0.7));
        assert!((all.least - 0.15).abs() < 1.0e-9, "{all:?}");
        assert!(largest(shapes(), (0.61, 0.9)).least > 0.14);
    }
}
