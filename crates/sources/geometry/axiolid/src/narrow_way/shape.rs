//! The narrow places of a plan region: where a way through it is narrower
//! than on both sides, or stays as narrow as it is.
//!
//! The width of a way at a place is the diameter of the circle that touches
//! both its sides there and holds nothing else. Such circles stand
//!
//! - between two facing edges, parallel or running towards each other by no
//!   more than [`WALLS_CLOSE`]: a whole stretch of them along the edges;
//! - between a corner reaching into the region and the edge or the corner
//!   opposite, each touching where the line between the two crosses it: the
//!   narrowest one there.
//!
//! The line between the two points a circle touches (a **cut**) divides the
//! region. Cuts of such circles never cross (circles holding nothing cross
//! only where their touching points lie on one circle), so all of them
//! together divide the region into pieces, each joined to the next through a
//! cut. Taking the cuts from the widest down, one that joins two pieces not
//! yet joined is the widest way there is between them; one whose pieces are
//! joined already is **bypassed** by a way at least as wide.
//!
//! A cut across a recess, a corner or a slit behind something is no place on a
//! way: it counts only where the region goes on beyond it, on both sides, at
//! least as far as the way is wide there (or as far as the caller says a
//! recess is deep), to where whoever uses the way fits. Without
//! any such place the region is one room, as wide as the largest circle in it.
//!
//! Everything here is computed in double precision from the corners given;
//! nothing is sampled but the largest circle, which is bracketed
//! ([`WIDEST_WITHIN`]).

use std::collections::BTreeSet;

pub(crate) type Point = [f64; 2];

/// Features closer than this are one, in metres: far below any model's
/// detail, above the rounding of the plan regions given.
const SAME: f64 = 1.0e-6;

/// Widths closer than this are one: the rounding of coordinates of up to a
/// few kilometres.
const ROUNDING: f64 = 2.0e-9;

/// The sine of the most two facing walls may run towards each other, 15
/// degrees, and still be the walls of a way rather than a corner.
const WALLS_CLOSE: f64 = 0.258_819_045_102_520_74;

/// How closely the radius of the largest circle is bracketed, in metres.
const WIDEST_WITHIN: f64 = 2.5e-4;

/// In how many steps a stretch as wide throughout is looked along for a part
/// of it over the surface asked about.
const WITHIN_STEPS: u32 = 64;

/// The most edges a region may have to be taken apart: a hall of 900 round
/// columns has 10,804 and takes a second.
pub(crate) const MOST_EDGES: usize = 20_000;

/// The most squares the largest circle is looked for in.
const MOST_SQUARES: usize = 2_000_000;

fn minus(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn plus(a: Point, b: Point, by: f64) -> Point {
    [b[0].mul_add(by, a[0]), b[1].mul_add(by, a[1])]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0].mul_add(b[0], a[1] * b[1])
}

fn cross(a: Point, b: Point) -> f64 {
    a[0].mul_add(b[1], -(a[1] * b[0]))
}

fn distance(a: Point, b: Point) -> f64 {
    let [x, y] = minus(a, b);
    x.hypot(y)
}

/// The distance from `p` to the segment from `a` to `b`.
pub(crate) fn segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let along = minus(b, a);
    let whole = dot(along, along);
    let share = if whole > 0.0 {
        (dot(minus(p, a), along) / whole).clamp(0.0, 1.0)
    } else {
        0.0
    };
    distance(p, plus(a, along, share))
}

/// One edge of the boundary, the region on its left.
#[derive(Clone, Copy, Debug)]
struct Edge {
    from: Point,
    to: Point,
    /// Its direction, of length one.
    along: Point,
    length: f64,
    /// The edge before it on its ring.
    before: usize,
    /// Whether its start is a corner reaching into the region.
    reflex: bool,
}

impl Edge {
    fn at(&self, along: f64) -> Point {
        if along <= 0.0 {
            self.from
        } else if along >= self.length {
            self.to
        } else {
            plus(self.from, self.along, along)
        }
    }

    /// How far `p` lies along the edge, and to its left.
    fn seen(&self, p: Point) -> (f64, f64) {
        let off = minus(p, self.from);
        (dot(off, self.along), cross(self.along, off))
    }
}

/// A circle touching the boundary at two points: how wide the way is there.
#[derive(Clone, Copy, Debug)]
struct Cut {
    /// Where it touches: an edge and how far along it.
    ends: [(usize, f64); 2],
    width: f64,
}

/// The circles along one pair of features, from one end of where they hold
/// nothing else to the other.
struct Family {
    /// The two cuts it ends in; the same twice where it is one circle.
    cuts: [usize; 2],
    /// The circle's middle `t` metres along `axis` from `start`, its radius
    /// growing by `opens` per metre.
    start: Point,
    axis: Point,
    radius: f64,
    opens: f64,
    length: f64,
    /// Where the circle touches, by `t`.
    touches: [(Point, Point); 2],
}

impl Family {
    fn middle(&self, t: f64) -> Point {
        plus(self.start, self.axis, t)
    }

    fn width(&self, t: f64) -> f64 {
        2.0 * self.opens.mul_add(t, self.radius)
    }

    /// Where between `from` and `to` it is narrowest with its middle where
    /// `within` accepts it: the middle one where it is as wide throughout.
    fn narrowest_within(
        &self,
        (from, to): (f64, f64),
        within: &dyn Fn(Point) -> bool,
    ) -> Option<f64> {
        let first = if self.opens > 1.0e-9 {
            from
        } else if self.opens < -1.0e-9 {
            to
        } else {
            f64::midpoint(from, to)
        };
        let farthest = (first - from).max(to - first);
        (0..=WITHIN_STEPS)
            .flat_map(|step| {
                let off = farthest * f64::from(step) / f64::from(WITHIN_STEPS);
                [first - off, first + off]
            })
            .find(|&t| t >= from - SAME && t <= to + SAME && within(self.middle(t)))
    }

    fn cut(&self, t: f64) -> (Point, Point) {
        let at = |(from, along): (Point, Point)| plus(from, along, t);
        (at(self.touches[0]), at(self.touches[1]))
    }
}

impl Family {
    /// Where the straight piece between `ends` crosses the narrowest of the
    /// cuts between `from` and `to` that it crosses: how far along the family,
    /// and how far along the piece as a share.
    fn met(&self, (from, to): (f64, f64), ends: [Point; 2]) -> Option<(f64, f64)> {
        // How far `p` lies beyond the cut at `t`, times the cut's length.
        let beyond = |p: Point, t: f64| {
            let (a, b) = self.cut(t);
            let along = minus(b, a);
            let across = [-along[1], along[0]];
            let sign = if dot(across, self.axis) < 0.0 {
                -1.0
            } else {
                1.0
            };
            sign * dot(minus(p, a), across)
        };
        // The cut an end lies on, or the last one on its side.
        let lies = |p: Point| {
            if beyond(p, from) <= 0.0 {
                return from;
            }
            if beyond(p, to) >= 0.0 {
                return to;
            }
            let (mut before, mut after) = (from, to);
            for _ in 0..60 {
                let half = f64::midpoint(before, after);
                if beyond(p, half) > 0.0 {
                    before = half;
                } else {
                    after = half;
                }
            }
            f64::midpoint(before, after)
        };
        let at = ends.map(lies);
        // As wide throughout, the middle one stands for the stretch.
        let wider = self.width(at[1]) - self.width(at[0]);
        let t = if wider.abs() <= ROUNDING {
            f64::midpoint(at[0], at[1])
        } else if wider < 0.0 {
            at[1]
        } else {
            at[0]
        };
        let off = ends.map(|p| beyond(p, t));
        let (a, b) = self.cut(t);
        let within = SAME * distance(a, b).max(SAME);
        if off[0].min(off[1]) > within || off[0].max(off[1]) < -within {
            return None;
        }
        let share = if (off[0] - off[1]).abs() > 0.0 {
            (off[0] / (off[0] - off[1])).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p = plus(ends[0], minus(ends[1], ends[0]), share);
        (segment_distance(p, a, b) <= 10.0 * SAME).then_some((t, share))
    }
}

/// A narrow place of a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    /// The middle of the way where it is narrowest.
    pub(crate) middle: Point,
    pub(crate) width: f64,
    /// How far it stays narrower than asked, straight on.
    pub(crate) length: f64,
    /// Whether another way at least as wide leads around it.
    pub(crate) bypassed: bool,
}

/// What is asked of a region's ways, in metres.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Asked {
    /// Places narrower than this are listed.
    pub(crate) below: f64,
    /// How deep a part leading nowhere may be and still be no way, as deep
    /// as it is wide where it is `None`.
    pub(crate) recess: Option<f64>,
    /// How wide whoever uses the way is: a part they do not fit in is no
    /// place to get to.
    pub(crate) user: f64,
}

/// The corners and the pieces of all that lies on one side of a way.
type Beyond = (Vec<Point>, Vec<usize>);

/// The ways of one region.
#[derive(Clone, Debug)]
pub(crate) struct Ways {
    /// The least width of a place no other way bypasses, infinite where
    /// there is none.
    pub(crate) narrowest: f64,
    /// Its places narrower than asked, the narrowest first.
    pub(crate) places: Vec<Place>,
}

/// One connected region, its boundary taken apart into edges.
pub(crate) struct Shape {
    edges: Vec<Edge>,
    near: Near,
}

/// The edges by where they lie: the cells of a grid their boxes meet, and
/// the rows of it they cross.
struct Near {
    low: Point,
    side: f64,
    count: [usize; 2],
    cells: Vec<Vec<usize>>,
    rows: Vec<Vec<usize>>,
}

impl Near {
    fn new(edges: &[Edge]) -> Self {
        let (low, high) = edges.iter().fold(
            ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
            |(low, high), edge| {
                (
                    [low[0].min(edge.from[0]), low[1].min(edge.from[1])],
                    [high[0].max(edge.from[0]), high[1].max(edge.from[1])],
                )
            },
        );
        let spans = [high[0] - low[0], high[1] - low[1]];
        #[allow(clippy::cast_precision_loss)]
        let side = (spans[0] * spans[1] / edges.len() as f64)
            .sqrt()
            .max(spans[0].max(spans[1]) / 256.0)
            .max(1.0e-3);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = spans.map(|span| (span / side).floor() as usize + 1);
        let mut near = Self {
            low,
            side,
            count,
            cells: vec![Vec::new(); count[0] * count[1]],
            rows: vec![Vec::new(); count[1]],
        };
        for (index, edge) in edges.iter().enumerate() {
            let (x, y) = near.covered(edge.from, edge.to, 0.0);
            for row in y.clone() {
                near.rows[row].push(index);
                for column in x.clone() {
                    near.cells[row * count[0] + column].push(index);
                }
            }
        }
        near
    }

    /// The columns and rows the box about two points, `by` wider, meets.
    fn covered(
        &self,
        a: Point,
        b: Point,
        by: f64,
    ) -> (
        std::ops::RangeInclusive<usize>,
        std::ops::RangeInclusive<usize>,
    ) {
        let along = |axis: usize| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let cell = |value: f64| {
                (((value - self.low[axis]) / self.side).max(0.0) as usize).min(self.count[axis] - 1)
            };
            cell(a[axis].min(b[axis]) - by)..=cell(a[axis].max(b[axis]) + by)
        };
        (along(0), along(1))
    }

    /// The edges whose boxes may meet the box about two points, `by` wider,
    /// each once and in order.
    fn within(&self, a: Point, b: Point, by: f64) -> Vec<usize> {
        let (x, y) = self.covered(a, b, by);
        let mut found: Vec<usize> = y
            .flat_map(|row| x.clone().map(move |column| row * self.count[0] + column))
            .flat_map(|cell| &self.cells[cell])
            .copied()
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }
}

impl Shape {
    /// The region bounded by `rings`, the outer one anticlockwise and the
    /// holes clockwise; `None` where nothing is left of it.
    pub(crate) fn new(rings: &[Vec<Point>]) -> Option<Self> {
        let mut edges: Vec<Edge> = Vec::new();
        for (index, ring) in rings.iter().enumerate() {
            let ring = tidied(ring);
            if ring.len() < 3 {
                if index == 0 {
                    return None;
                }
                continue;
            }
            let first = edges.len();
            let count = ring.len();
            for (place, &from) in ring.iter().enumerate() {
                let to = ring[(place + 1) % count];
                let off = minus(to, from);
                let length = off[0].hypot(off[1]);
                edges.push(Edge {
                    from,
                    to,
                    along: [off[0] / length, off[1] / length],
                    length,
                    before: first + (place + count - 1) % count,
                    reflex: false,
                });
            }
            for place in first..edges.len() {
                let before = edges[edges[place].before].along;
                edges[place].reflex = cross(before, edges[place].along) < -1.0e-9;
            }
        }
        (!edges.is_empty()).then(|| Self {
            near: Near::new(&edges),
            edges,
        })
    }

    /// The region without the corners that lie no farther than `by` off what
    /// is left, so its boundary moves by no more.
    pub(crate) fn simplified(&self, by: f64) -> Option<Self> {
        let mut after = vec![0; self.edges.len()];
        for (index, edge) in self.edges.iter().enumerate() {
            after[edge.before] = index;
        }
        let mut seen = vec![false; self.edges.len()];
        let mut rings = Vec::new();
        for first in 0..self.edges.len() {
            let mut ring = Vec::new();
            let mut at = first;
            while !seen[at] {
                seen[at] = true;
                ring.push(self.edges[at].from);
                at = after[at];
            }
            if !ring.is_empty() {
                rings.push(thinned(&ring, by));
            }
        }
        Self::new(&rings)
    }

    pub(crate) fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// The boundary's corners.
    pub(crate) fn corners(&self) -> impl Iterator<Item = Point> + '_ {
        self.edges.iter().map(|edge| edge.from)
    }

    /// The distance from `p` to the boundary, negative outside the region.
    pub(crate) fn depth(&self, p: Point) -> f64 {
        let nearest = self
            .edges
            .iter()
            .map(|edge| segment_distance(p, edge.from, edge.to))
            .fold(f64::INFINITY, f64::min);
        if self.holds(p) { nearest } else { -nearest }
    }

    /// Whether `p` lies in the region.
    fn holds(&self, p: Point) -> bool {
        let (_, rows) = self.near.covered(p, p, 0.0);
        self.near.rows[*rows.start()]
            .iter()
            .map(|&index| &self.edges[index])
            .filter(|edge| (edge.from[1] > p[1]) != (edge.to[1] > p[1]))
            .filter(|edge| {
                let share = (p[1] - edge.from[1]) / (edge.to[1] - edge.from[1]);
                p[0] < (edge.to[0] - edge.from[0]).mul_add(share, edge.from[0])
            })
            .count()
            % 2
            == 1
    }

    /// Whether the open circle about `middle` holds nothing of the boundary.
    fn is_free(&self, middle: Point, radius: f64) -> bool {
        self.near
            .within(middle, middle, radius)
            .into_iter()
            .map(|index| &self.edges[index])
            .all(|edge| segment_distance(middle, edge.from, edge.to) >= radius - SAME)
    }

    /// Whether the region lies from the corner at the start of `edge`
    /// towards `to`.
    fn opens_towards(&self, edge: usize, to: Point) -> bool {
        let after = &self.edges[edge];
        let before = &self.edges[after.before];
        let off = minus(to, after.from);
        cross(after.along, off) > 0.0 || cross(before.along, off) > 0.0
    }

    /// The stretches of `t` in `[low, high]` where the circle about
    /// `start + t axis` of radius `radius + t opens` holds none of the edges
    /// but the two it touches.
    fn free_stretches(
        &self,
        touched: [usize; 2],
        (start, axis): (Point, Point),
        (radius, opens): (f64, f64),
        (low, high): (f64, f64),
    ) -> Vec<(f64, f64)> {
        let mut taken: Vec<(f64, f64)> = Vec::new();
        let most = opens.mul_add(low, radius).max(opens.mul_add(high, radius));
        let near = self
            .near
            .within(plus(start, axis, low), plus(start, axis, high), most);
        for index in near {
            if touched.contains(&index) {
                continue;
            }
            let edge = &self.edges[index];
            let mut held = (f64::INFINITY, f64::NEG_INFINITY);
            let mut take = |(from, to): (f64, f64)| {
                if from < to {
                    held = (held.0.min(from), held.1.max(to));
                }
            };
            let radius = radius - SAME;
            for corner in [edge.from, edge.to] {
                // |start + t axis − corner|² < (radius + t opens)²
                let off = minus(start, corner);
                let square = 1.0 - opens * opens;
                let half = radius.mul_add(-opens, dot(off, axis));
                let rest = radius.mul_add(-radius, dot(off, off));
                let under = half.mul_add(half, -(square * rest));
                if under > 0.0 {
                    let root = under.sqrt();
                    take(((-half - root) / square, (-half + root) / square));
                }
            }
            // The foot on the edge, and nearer than the radius on either side.
            let (along, aside) = edge.seen(start);
            let (by_along, by_aside) = (dot(edge.along, axis), cross(edge.along, axis));
            let mut stretch = (f64::NEG_INFINITY, f64::INFINITY);
            for (value, by) in [
                (along, by_along),
                (edge.length - along, -by_along),
                (radius - aside, opens - by_aside),
                (radius + aside, opens + by_aside),
            ] {
                // value + by t > 0
                if by.abs() < 1.0e-15 {
                    if value <= 0.0 {
                        stretch = (0.0, 0.0);
                    }
                } else if by > 0.0 {
                    stretch.0 = stretch.0.max(-value / by);
                } else {
                    stretch.1 = stretch.1.min(-value / by);
                }
            }
            take(stretch);
            if held.0 < held.1 {
                taken.push(held);
            }
        }
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut free = Vec::new();
        let mut from = low;
        for (start, end) in taken {
            if start >= high {
                break;
            }
            if start >= from {
                free.push((from, start));
            }
            from = from.max(end);
        }
        if from <= high {
            free.push((from, high));
        }
        free
    }

    /// The circles between facing edges, none wider than `widest`.
    fn between_edges(&self, widest: f64, cuts: &mut Cuts, families: &mut Vec<Family>) {
        for (first, one) in self.edges.iter().enumerate() {
            for second in self.near.within(one.from, one.to, widest) {
                if second <= first {
                    continue;
                }
                let other = &self.edges[second];
                // Facing: they run against each other, the region between.
                if dot(one.along, other.along) >= 0.0
                    || cross(one.along, other.along).abs() > WALLS_CLOSE
                {
                    continue;
                }
                let axis = {
                    let sum = minus(one.along, other.along);
                    let length = sum[0].hypot(sum[1]);
                    [sum[0] / length, sum[1] / length]
                };
                // A point as far from both lines: on the perpendicular of
                // the axis through the middle of one edge.
                let across = [-axis[1], axis[0]];
                let base = one.at(one.length / 2.0);
                let (own, own_by) = (one.seen(base).1, cross(one.along, across));
                let (far, far_by) = (other.seen(base).1, cross(other.along, across));
                let up = (far - own) / (own_by - far_by);
                let start = plus(base, across, up);
                let radius = own_by.mul_add(up, own);
                let opens = cross(one.along, axis);
                // Both feet on their edges, the circle a circle.
                let mut stretch = (f64::NEG_INFINITY, f64::INFINITY);
                for (value, by) in [
                    (one.seen(start).0, dot(one.along, axis)),
                    (one.length - one.seen(start).0, -dot(one.along, axis)),
                    (other.seen(start).0, dot(other.along, axis)),
                    (other.length - other.seen(start).0, -dot(other.along, axis)),
                    (radius - SAME, opens),
                    // No circle holding nothing is wider than the widest.
                    (widest / 2.0 - radius, -opens),
                ] {
                    if by.abs() < 1.0e-15 {
                        if value < 0.0 {
                            stretch = (0.0, -1.0);
                        }
                    } else if by > 0.0 {
                        stretch.0 = stretch.0.max(-value / by);
                    } else {
                        stretch.1 = stretch.1.min(-value / by);
                    }
                }
                if stretch.0 > stretch.1 || radius <= 0.0 && opens.abs() < 1.0e-15 {
                    continue;
                }
                for (from, to) in
                    self.free_stretches([first, second], (start, axis), (radius, opens), stretch)
                {
                    let origin = plus(start, axis, from);
                    let radius = opens.mul_add(from, radius);
                    let touch = |edge: &Edge| {
                        let along = edge.seen(origin).0;
                        let by = dot(edge.along, axis);
                        (
                            (
                                plus(edge.from, edge.along, along),
                                edge.along.map(|c| c * by),
                            ),
                            along,
                            by,
                        )
                    };
                    let (one_touch, one_along, one_by) = touch(one);
                    let (other_touch, other_along, other_by) = touch(other);
                    let length = to - from;
                    let mut add = |t: f64| {
                        cuts.add(
                            self,
                            [
                                (first, one_by.mul_add(t, one_along)),
                                (second, other_by.mul_add(t, other_along)),
                            ],
                            2.0 * opens.mul_add(t, radius),
                        )
                    };
                    let (Some(start_cut), Some(end_cut)) =
                        (add(0.0), if length > SAME { add(length) } else { add(0.0) })
                    else {
                        continue;
                    };
                    families.push(Family {
                        cuts: [start_cut, end_cut],
                        start: origin,
                        axis,
                        radius,
                        opens,
                        length: if length > SAME { length } else { 0.0 },
                        touches: [one_touch, other_touch],
                    });
                }
            }
        }
    }

    /// The circles between a corner reaching into the region and what lies
    /// opposite: an edge, or another such corner.
    fn between_corners(&self, widest: f64, cuts: &mut Cuts, families: &mut Vec<Family>) {
        for corner in (0..self.edges.len()).filter(|&index| self.edges[index].reflex) {
            let from = self.edges[corner].from;
            let own = [corner, self.edges[corner].before];
            let near = self.near.within(from, from, widest);
            let to_edges = near.iter().filter_map(|&index| {
                let edge = &self.edges[index];
                let (along, aside) = edge.seen(from);
                (!own.contains(&index)
                    && along > SAME
                    && along < edge.length - SAME
                    && aside > SAME)
                    .then_some((index, along))
            });
            let to_corners = near
                .iter()
                .filter(|&&other| {
                    other > corner
                        && self.edges[other].reflex
                        && self.opens_towards(corner, self.edges[other].from)
                        && self.opens_towards(other, from)
                })
                .map(|&other| (other, 0.0));
            for (index, along) in to_edges.chain(to_corners) {
                let to = self.edges[index].at(along);
                let width = distance(from, to);
                let middle = [f64::midpoint(from[0], to[0]), f64::midpoint(from[1], to[1])];
                if width <= SAME || width > widest || !self.is_free(middle, width / 2.0) {
                    continue;
                }
                let known = cuts.list.len();
                let Some(cut) = cuts.add(self, [(corner, 0.0), (index, along)], width) else {
                    continue;
                };
                if cut < known {
                    // The end of a stretch between two edges.
                    continue;
                }
                let off = minus(to, from);
                families.push(Family {
                    cuts: [cut, cut],
                    start: middle,
                    axis: [-off[1] / width, off[0] / width],
                    radius: width / 2.0,
                    opens: 0.0,
                    length: 0.0,
                    touches: [(from, [0.0; 2]), (to, [0.0; 2])],
                });
            }
        }
    }

    /// The region divided at every circle touching both sides of a way, and
    /// which of the cuts are the widest ways between the pieces.
    fn taken_apart(&self) -> Result<Apart, String> {
        let mut cuts = Cuts::default();
        let mut families = Vec::new();
        let (_, widest) = self.largest(0.05, 0.0, &|_| true).ok_or_else(unsettled)?;
        let widest = widest + SAME;
        self.between_edges(widest, &mut cuts, &mut families);
        self.between_corners(widest, &mut cuts, &mut families);
        let pieces = Pieces::new(self, &cuts.list)
            .ok_or_else(|| message!("the plan cannot be divided where its corners all but meet"))?;

        // The widest ways first; of two as wide, the one found first.
        let mut order: Vec<usize> = (0..cuts.list.len()).collect();
        order.sort_by(|&a, &b| cuts.list[b].width.total_cmp(&cuts.list[a].width));
        let mut joined = Joined::new(pieces.corners.len());
        let mut links = vec![false; cuts.list.len()];
        for index in order {
            let [left, right] = pieces.beside[index];
            links[index] = joined.join(left, right);
        }
        let mut reached: Vec<Vec<(usize, usize)>> = vec![Vec::new(); pieces.corners.len()];
        for (index, &[left, right]) in pieces.beside.iter().enumerate() {
            if links[index] {
                reached[left].push((right, index));
                reached[right].push((left, index));
            }
        }
        Ok(Apart {
            families,
            pieces,
            links,
            reached,
            #[cfg(test)]
            widths: cuts.list.iter().map(|cut| cut.width).collect(),
        })
    }

    /// The narrow places of the region whose middle `within` accepts.
    ///
    /// # Errors
    ///
    /// When the cuts do not divide the region cleanly, which coordinates too
    /// close to tell apart may bring about.
    #[allow(clippy::too_many_lines)] // One pass over the families.
    pub(crate) fn ways(
        &self,
        &Asked {
            below,
            recess,
            user,
        }: &Asked,
        within: &dyn Fn(Point) -> bool,
    ) -> Result<Ways, String> {
        let Apart {
            families,
            pieces,
            links,
            reached,
            ..
        } = self.taken_apart()?;
        let mut found: Vec<(f64, Point, Point, bool)> = Vec::new();
        let mut narrowest = f64::INFINITY;
        // Whether whoever uses the way fits in each piece, once asked.
        let mut rooms: Vec<Option<bool>> = vec![None; pieces.corners.len()];
        let beyond = &pieces.corners;
        // The narrowest first: what is wider than one that counts and than
        // asked decides nothing.
        let mut families: Vec<&Family> = families.iter().collect();
        let least = |family: &Family| family.width(0.0).min(family.width(family.length));
        families.sort_by(|a, b| least(a).total_cmp(&least(b)));
        for family in families {
            if least(family) >= below.max(narrowest) {
                break;
            }
            let ends = family.cuts;
            if ends.iter().any(|&cut| !links[cut]) {
                if let Some(t) = family.narrowest_within((0.0, family.length), within)
                    && family.width(t) < below - ROUNDING
                {
                    found.push((family.width(t), family.middle(t), family.axis, true));
                }
                continue;
            }
            let sides = pieces.sides(&reached, ends, family);
            let Some((from, to)) =
                self.goes_on_beyond(family, &sides, (recess, user), beyond, &mut rooms)
            else {
                continue;
            };
            let Some(t) = family.narrowest_within((from, to), within) else {
                continue;
            };
            narrowest = narrowest.min(family.width(t));
            if family.width(t) < below - ROUNDING {
                found.push((family.width(t), family.middle(t), family.axis, false));
            }
        }

        // One place for every stretch: its narrowest.
        let rounded = |width: f64| (width / ROUNDING).round();
        found.sort_by(|a, b| {
            (a.3.cmp(&b.3))
                .then(rounded(a.0).total_cmp(&rounded(b.0)))
                .then(a.1[0].total_cmp(&b.1[0]))
                .then(a.1[1].total_cmp(&b.1[1]))
        });
        let mut places: Vec<Place> = Vec::new();
        let mut stretches: Vec<Stretch> = Vec::new();
        for (width, middle, axis, bypassed) in found {
            if stretches.iter().any(|stretch| stretch.holds(middle)) {
                continue;
            }
            let stretch = self.stretch(middle, axis, below);
            places.push(Place {
                middle,
                width,
                length: stretch.reach[0] + stretch.reach[1],
                bypassed,
            });
            stretches.push(stretch);
        }
        places.sort_by(|a, b| a.width.total_cmp(&b.width));
        Ok(Ways { narrowest, places })
    }

    /// From where to where along `family` the way goes on beyond its cuts, on
    /// both `sides`, far enough to where whoever is `user` wide fits.
    fn goes_on_beyond(
        &self,
        family: &Family,
        [(before, room_before), (after, room_after)]: &[Beyond; 2],
        (recess, user): (Option<f64>, f64),
        beyond: &[Vec<Point>],
        rooms: &mut [Option<bool>],
    ) -> Option<(f64, f64)> {
        let mut fits = |pieces: &[usize]| {
            pieces.iter().any(|&piece| {
                *rooms[piece].get_or_insert_with(|| self.holds_in(&beyond[piece], user / 2.0))
            })
        };
        if !fits(room_before) || !fits(room_after) {
            return None;
        }
        let deep = |side: &[Point], t: f64| {
            let (a, b) = family.cut(t);
            let need = recess.unwrap_or_else(|| family.width(t));
            side.iter()
                .any(|&corner| segment_distance(corner, a, b) >= need - SAME)
        };
        // Beyond the start it is the deeper the farther along the cut
        // lies, and beyond the end the other way round.
        let turning = |holds_late: bool, holds: &dyn Fn(f64) -> bool| -> Option<f64> {
            let (mut without, mut with) = if holds_late {
                (0.0, family.length)
            } else {
                (family.length, 0.0)
            };
            if !holds(with) {
                return None;
            }
            if holds(without) {
                return Some(without);
            }
            for _ in 0..60 {
                let half = f64::midpoint(without, with);
                if holds(half) {
                    with = half;
                } else {
                    without = half;
                }
            }
            Some(with)
        };
        let from = turning(true, &|t| deep(before, t))?;
        let to = turning(false, &|t| deep(after, t))?;
        (from <= to + SAME).then_some((from, to))
    }

    /// The narrow places each piece of `walk`, a polyline through the region,
    /// passes: the piece, how far along it as a share, and the width there.
    ///
    /// # Errors
    ///
    /// As [`Self::ways`].
    pub(crate) fn passed(&self, walk: &[Point]) -> Result<Vec<(usize, f64, f64)>, String> {
        let Apart {
            families,
            pieces,
            links,
            reached,
            ..
        } = self.taken_apart()?;
        let mut rooms: Vec<Option<bool>> = vec![None; pieces.corners.len()];
        let mut passed = Vec::new();
        for family in &families {
            let met: Vec<(usize, f64, f64)> = walk
                .windows(2)
                .enumerate()
                .filter_map(|(piece, ends)| {
                    let (t, share) = family.met((0.0, family.length), [ends[0], ends[1]])?;
                    Some((piece, share, family.width(t)))
                })
                .collect();
            if met.is_empty() {
                continue;
            }
            // A way beside another as wide is one the walk took all the same.
            if family.cuts.iter().any(|&cut| !links[cut]) {
                passed.extend(met);
                continue;
            }
            let sides = pieces.sides(&reached, family.cuts, family);
            let Some(range) =
                self.goes_on_beyond(family, &sides, (None, 0.0), &pieces.corners, &mut rooms)
            else {
                continue;
            };
            passed.extend(walk.windows(2).enumerate().filter_map(|(piece, ends)| {
                let (t, share) = family.met(range, [ends[0], ends[1]])?;
                Some((piece, share, family.width(t)))
            }));
        }
        Ok(passed)
    }

    /// Whether a circle of radius `radius` that fits the region has its middle
    /// in the piece bounded by `ring`, or on its edge.
    fn holds_in(&self, ring: &[Point], radius: f64) -> bool {
        let least = radius - SAME;
        let (low, high) = ring.iter().fold(
            ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
            |(low, high), p| {
                (
                    [low[0].min(p[0]), low[1].min(p[1])],
                    [high[0].max(p[0]), high[1].max(p[1])],
                )
            },
        );
        // The middle of each edge first: a cut's is the middle of a circle.
        let count = ring.len();
        if (0..count).any(|at| {
            let (a, b) = (ring[at], ring[(at + 1) % count]);
            let middle = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])];
            self.holds(middle) && self.is_free(middle, least)
        }) {
            return true;
        }
        let half = (high[0] - low[0]).max(high[1] - low[1]) / 2.0;
        let mut squares = vec![(
            [
                f64::midpoint(low[0], high[0]),
                f64::midpoint(low[1], high[1]),
            ],
            half,
        )];
        while let Some((middle, half)) = squares.pop() {
            let off = ring_distance(ring, middle);
            let depth = self.near_depth(middle, least + half * std::f64::consts::SQRT_2);
            if off <= 0.0 && depth >= least {
                return true;
            }
            let reach = half * std::f64::consts::SQRT_2;
            // No middle of such a circle lies in the square, or it is too
            // small to matter.
            if off > reach || depth + reach < least || half < WIDEST_WITHIN {
                continue;
            }
            for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
                squares.push((
                    [half.mul_add(x, middle[0]), half.mul_add(y, middle[1])],
                    half / 2.0,
                ));
            }
        }
        false
    }

    /// As [`Self::depth`], but no more than `most`: only the edges nearer than
    /// that are looked at.
    fn near_depth(&self, p: Point, most: f64) -> f64 {
        let nearest = self
            .near
            .within(p, p, most)
            .into_iter()
            .map(|index| &self.edges[index])
            .map(|edge| segment_distance(p, edge.from, edge.to))
            .fold(most, f64::min);
        if self.holds(p) { nearest } else { -nearest }
    }

    /// How far, straight on from `middle` along `axis` and against it, the
    /// region is narrower than `below` square to it.
    fn stretch(&self, middle: Point, axis: Point, below: f64) -> Stretch {
        let mut stretch = Stretch {
            middle,
            axis,
            reach: [0.0; 2],
            sections: Vec::new(),
        };
        for (side, sign) in [1.0, -1.0].into_iter().enumerate() {
            let axis = axis.map(|c| c * sign);
            let across = [-axis[1], axis[0]];
            let seen: Vec<[(f64, f64); 2]> = self
                .edges
                .iter()
                .map(|edge| {
                    [edge.from, edge.to].map(|p| {
                        let off = minus(p, middle);
                        (dot(off, axis), dot(off, across))
                    })
                })
                .filter(|[a, b]| a.0.max(b.0) > 0.0)
                .collect();
            let mut stops: Vec<f64> = seen
                .iter()
                .flat_map(|[a, b]| {
                    // Where an edge meets the way's middle line, it ends.
                    let meets =
                        (a.1 * b.1 < 0.0).then(|| (b.0 - a.0).mul_add(a.1 / (a.1 - b.1), a.0));
                    [Some(a.0), Some(b.0), meets]
                })
                .flatten()
                .filter(|&v| v > SAME)
                .collect();
            stops.sort_by(f64::total_cmp);
            let mut from = 0.0;
            for stop in stops {
                if stop - from <= SAME {
                    continue;
                }
                // The nearest edge on either side does not change between
                // two stops.
                let half = f64::midpoint(from, stop);
                let height = |[a, b]: &[(f64, f64); 2], v: f64| {
                    (b.1 - a.1).mul_add((v - a.0) / (b.0 - a.0), a.1)
                };
                let (mut up, mut down) = (None::<&[(f64, f64); 2]>, None::<&[(f64, f64); 2]>);
                for edge in &seen {
                    let (low, high) = (edge[0].0.min(edge[1].0), edge[0].0.max(edge[1].0));
                    if low >= half || high <= half {
                        continue;
                    }
                    let at = height(edge, half);
                    if at > 0.0 && up.is_none_or(|other| at < height(other, half)) {
                        up = Some(edge);
                    } else if at <= 0.0 && down.is_none_or(|other| at > height(other, half)) {
                        down = Some(edge);
                    }
                }
                let (Some(up), Some(down)) = (up, down) else {
                    break;
                };
                let gap = |v: f64| height(up, v) - height(down, v);
                let (first, last) = (gap(from), gap(stop));
                // Past the end of the region both sides are walls seen from
                // behind; the middle line met one first.
                if self.depth(plus(middle, axis, half)) <= 0.0
                    || first >= below - SAME && last >= below - SAME
                {
                    break;
                }
                let end = if first >= below {
                    break;
                } else if last > below {
                    (stop - from).mul_add((below - first) / (last - first), from)
                } else {
                    stop
                };
                stretch.sections.push([
                    (
                        sign * from,
                        height(up, from) * sign,
                        height(down, from) * sign,
                    ),
                    (sign * end, height(up, end) * sign, height(down, end) * sign),
                ]);
                stretch.reach[side] = end;
                if end < stop {
                    break;
                }
                from = stop;
            }
        }
        stretch
    }

    /// The least and the greatest diameter the largest circle in the region
    /// may have, about a point `within` accepts.
    ///
    /// # Errors
    ///
    /// Where the search does not settle it.
    pub(crate) fn widest(&self, within: &dyn Fn(Point) -> bool) -> Result<(f64, f64), String> {
        let (_, most) = self.largest(0.05, 0.0, &|_| true).ok_or_else(unsettled)?;
        // Circles that touch two sides are known exactly.
        let mut cuts = Cuts::default();
        let mut families = Vec::new();
        self.between_edges(most + SAME, &mut cuts, &mut families);
        let known = families
            .iter()
            .flat_map(|family| [0.0, family.length / 2.0, family.length].map(|t| (family, t)))
            .filter(|(family, t)| within(family.middle(*t)))
            .map(|(family, t)| family.width(t) / 2.0)
            .fold(0.0, f64::max);
        self.largest(0.0, known, within).ok_or_else(unsettled)
    }

    /// The bounds of the largest circle's diameter, its radius bracketed
    /// within [`WIDEST_WITHIN`] and `share` of itself, from one of radius
    /// `known` on; `None` where they are not found in [`MOST_SQUARES`].
    fn largest(
        &self,
        share: f64,
        known: f64,
        within: &dyn Fn(Point) -> bool,
    ) -> Option<(f64, f64)> {
        let (low, side) = (self.near.low, self.near.side);
        #[allow(clippy::cast_precision_loss)]
        let half = (self.near.count[0].max(self.near.count[1]) as f64) * side / 2.0;
        let mut best = known;
        let mut most = best;
        // A square, and the edges that may be the nearest to a point of it.
        let all: std::rc::Rc<Vec<usize>> = std::rc::Rc::new((0..self.edges.len()).collect());
        let mut squares = vec![([low[0] + half, low[1] + half], half, all)];
        let mut looked = 0;
        while let Some((middle, half, edges)) = squares.pop() {
            looked += 1;
            if looked > MOST_SQUARES {
                return None;
            }
            let reach = half * std::f64::consts::SQRT_2;
            let off: Vec<f64> = edges
                .iter()
                .map(|&index| {
                    let edge = &self.edges[index];
                    segment_distance(middle, edge.from, edge.to)
                })
                .collect();
            let nearest = off.iter().copied().fold(f64::INFINITY, f64::min);
            let depth = if self.holds(middle) {
                nearest
            } else {
                -nearest
            };
            if depth > best && within(middle) {
                best = depth;
            }
            let bound = depth + reach;
            if bound <= best + (share * best).max(WIDEST_WITHIN) {
                most = most.max(bound);
                continue;
            }
            let kept: std::rc::Rc<Vec<usize>> = std::rc::Rc::new(
                edges
                    .iter()
                    .zip(&off)
                    .filter(|&(_, &off)| off <= 2.0f64.mul_add(reach, nearest) + SAME)
                    .map(|(&index, _)| index)
                    .collect(),
            );
            for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
                squares.push((
                    [half.mul_add(x, middle[0]), half.mul_add(y, middle[1])],
                    half / 2.0,
                    kept.clone(),
                ));
            }
        }
        Some((2.0 * best, 2.0 * most.max(best)))
    }
}

fn unsettled() -> String {
    message!("the largest circle in the free plan was not settled within its search")
}

/// Where the parts of a region that no way joins come nearest one another,
/// each part joined to the rest once: the middle between them, and how far
/// apart they lie.
pub(crate) fn gaps(parts: &[&Shape]) -> Vec<(Point, f64)> {
    let mut near: Vec<(f64, usize, usize, Point)> = Vec::new();
    for (one, first) in parts.iter().enumerate() {
        for (other, second) in parts.iter().enumerate().skip(one + 1) {
            let mut least = (f64::INFINITY, [0.0; 2]);
            for (corners, edges) in [(first, second), (second, first)] {
                for corner in corners.corners() {
                    for edge in &edges.edges {
                        let foot = edge.at(edge.seen(corner).0);
                        let off = distance(corner, foot);
                        if off < least.0 {
                            let middle = [
                                f64::midpoint(corner[0], foot[0]),
                                f64::midpoint(corner[1], foot[1]),
                            ];
                            least = (off, middle);
                        }
                    }
                }
            }
            near.push((least.0, one, other, least.1));
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut joined = Joined::new(parts.len());
    near.into_iter()
        .filter(|&(_, one, other, _)| joined.join(one, other))
        .map(|(gap, _, _, middle)| (middle, gap))
        .collect()
}

/// Where a way stays narrow about one of its places.
struct Stretch {
    middle: Point,
    axis: Point,
    reach: [f64; 2],
    /// Quadrilaterals: at two distances along the axis, how far the sides
    /// lie across it.
    sections: Vec<[(f64, f64, f64); 2]>,
}

impl Stretch {
    fn holds(&self, p: Point) -> bool {
        let off = minus(p, self.middle);
        let (v, u) = (dot(off, self.axis), cross(self.axis, off));
        self.sections.iter().any(|[from, to]| {
            let (low, high) = (from.0.min(to.0), from.0.max(to.0));
            if v < low - SAME || v > high + SAME {
                return false;
            }
            let share = if high > low {
                (v - from.0) / (to.0 - from.0)
            } else {
                0.0
            };
            let one = (to.1 - from.1).mul_add(share, from.1);
            let other = (to.2 - from.2).mul_add(share, from.2);
            one.min(other) - SAME <= u && u <= one.max(other) + SAME
        })
    }
}

/// A region divided by its cuts.
struct Apart {
    families: Vec<Family>,
    pieces: Pieces,
    /// Whether each cut is the widest way between the pieces beside it.
    links: Vec<bool>,
    /// The pieces reached from each through such a cut, with the cut.
    reached: Vec<Vec<(usize, usize)>>,
    /// The width of every cut.
    #[cfg(test)]
    widths: Vec<f64>,
}

/// The cuts found, each once.
#[derive(Default)]
struct Cuts {
    list: Vec<Cut>,
}

impl Cuts {
    /// The index of the cut between `ends`, `None` where it crosses another
    /// or joins one point to itself.
    fn add(&mut self, shape: &Shape, ends: [(usize, f64); 2], width: f64) -> Option<usize> {
        let at = |(edge, along): (usize, f64)| shape.edges[edge].at(along);
        let [a, b] = ends.map(at);
        if distance(a, b) <= SAME {
            return None;
        }
        for (index, cut) in self.list.iter().enumerate() {
            let [c, d] = cut.ends.map(at);
            if distance(a, c) <= SAME && distance(b, d) <= SAME
                || distance(a, d) <= SAME && distance(b, c) <= SAME
            {
                return Some(index);
            }
            let side = |p: Point, q: Point, r: Point| {
                let along = minus(q, p);
                cross(along, minus(r, p)) / along[0].hypot(along[1])
            };
            let apart =
                |one: f64, other: f64| one > SAME && other < -SAME || one < -SAME && other > SAME;
            if apart(side(a, b, c), side(a, b, d)) && apart(side(c, d, a), side(c, d, b)) {
                return None;
            }
        }
        self.list.push(Cut { ends, width });
        Some(self.list.len() - 1)
    }
}

/// The pieces the cuts divide a region into.
struct Pieces {
    /// The corners of each piece.
    corners: Vec<Vec<Point>>,
    /// The pieces on the two sides of each cut.
    beside: Vec<[usize; 2]>,
}

impl Pieces {
    /// `None` where the cuts do not divide the region into simple pieces.
    #[allow(clippy::too_many_lines)] // One division, step by step.
    fn new(shape: &Shape, cuts: &[Cut]) -> Option<Self> {
        // The points on every edge: its start, then where cuts end.
        let mut on: Vec<Vec<f64>> = vec![vec![0.0]; shape.edges.len()];
        let mut after: Vec<usize> = vec![0; shape.edges.len()];
        for (index, edge) in shape.edges.iter().enumerate() {
            after[edge.before] = index;
        }
        for cut in cuts {
            for (edge, along) in cut.ends {
                let length = shape.edges[edge].length;
                if along > SAME && along < length - SAME {
                    on[edge].push(along);
                }
            }
        }
        let mut first = Vec::with_capacity(on.len());
        let mut nodes: Vec<Point> = Vec::new();
        for (index, along) in on.iter_mut().enumerate() {
            along.sort_by(f64::total_cmp);
            along.dedup_by(|b, a| *b - *a <= SAME);
            first.push(nodes.len());
            nodes.extend(along.iter().map(|&t| shape.edges[index].at(t)));
        }
        let node = |(edge, along): (usize, f64)| {
            if along >= shape.edges[edge].length - SAME {
                return first[after[edge]];
            }
            let place = on[edge]
                .iter()
                .enumerate()
                .min_by(|a, b| (a.1 - along).abs().total_cmp(&(b.1 - along).abs()))
                .map_or(0, |(place, _)| place);
            first[edge] + place
        };

        // Half edges: `2k` and its twin `2k + 1`. The boundary comes first.
        let mut ends: Vec<[usize; 2]> = Vec::new();
        for (edge, along) in on.iter().enumerate() {
            for place in 0..along.len() {
                let from = first[edge] + place;
                let to = if place + 1 < along.len() {
                    from + 1
                } else {
                    first[after[edge]]
                };
                ends.push([from, to]);
            }
        }
        let boundary = ends.len();
        ends.extend(cuts.iter().map(|cut| cut.ends.map(node)));
        if ends.iter().any(|[from, to]| from == to) {
            return None;
        }
        let from_to = |half: usize| {
            let [from, to] = ends[half / 2];
            if half.is_multiple_of(2) {
                (from, to)
            } else {
                (to, from)
            }
        };
        let mut around: Vec<Vec<(f64, usize)>> = vec![Vec::new(); nodes.len()];
        for half in 0..2 * ends.len() {
            let (from, to) = from_to(half);
            let off = minus(nodes[to], nodes[from]);
            around[from].push((off[1].atan2(off[0]), half));
        }
        let mut place = vec![0; 2 * ends.len()];
        for list in &mut around {
            list.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (index, &(_, half)) in list.iter().enumerate() {
                place[half] = index;
            }
        }
        let next = |half: usize| {
            let twin = half ^ 1;
            let list = &around[from_to(twin).0];
            list[(place[twin] + list.len() - 1) % list.len()].1
        };
        let mut piece_of = vec![usize::MAX; 2 * ends.len()];
        let mut corners: Vec<Vec<Point>> = Vec::new();
        let mut outside: Vec<bool> = Vec::new();
        for start in 0..2 * ends.len() {
            if piece_of[start] != usize::MAX {
                continue;
            }
            let index = corners.len();
            let mut own = Vec::new();
            let mut out = false;
            let mut half = start;
            loop {
                piece_of[half] = index;
                own.push(nodes[from_to(half).0]);
                out |= half / 2 < boundary && half % 2 == 1;
                half = next(half);
                if half == start {
                    break;
                }
                if piece_of[half] != usize::MAX {
                    return None;
                }
            }
            corners.push(own);
            outside.push(out);
        }
        // Every ring is joined to the others by cuts, so every piece has one
        // boundary (Euler: nodes − edges + faces = 2 for a joined plan).
        let faces = corners.len();
        let mut joined = Joined::new(nodes.len());
        for [from, to] in &ends {
            joined.join(*from, *to);
        }
        let whole = (1..nodes.len()).all(|node| joined.root(node) == joined.root(0));
        if !whole || nodes.len() + faces != ends.len() + 2 {
            return None;
        }
        let beside: Vec<[usize; 2]> = (0..cuts.len())
            .map(|cut| {
                let half = 2 * (boundary + cut);
                [piece_of[half], piece_of[half + 1]]
            })
            .collect();
        if beside.iter().flatten().any(|&piece| outside[piece]) {
            return None;
        }
        Some(Self { corners, beside })
    }

    /// The corners and the pieces of all that lies beyond the start of
    /// `family`, and beyond its end, along the `links` of the widest ways.
    fn sides(
        &self,
        links: &[Vec<(usize, usize)>],
        cuts: [usize; 2],
        family: &Family,
    ) -> [Beyond; 2] {
        let beyond = |start: usize| {
            let mut seen = vec![false; self.corners.len()];
            let mut pending = vec![start];
            let mut corners = Vec::new();
            let mut pieces = Vec::new();
            seen[start] = true;
            while let Some(piece) = pending.pop() {
                pieces.push(piece);
                corners.extend(&self.corners[piece]);
                for &(next, cut) in &links[piece] {
                    if !cuts.contains(&cut) && !seen[next] {
                        seen[next] = true;
                        pending.push(next);
                    }
                }
            }
            (corners, pieces)
        };
        // Which piece beside a cut lies on which side of it: the one whose
        // corners lie farther against the axis than along it.
        let behind = |cut: usize, t: f64| {
            let middle = family.middle(t);
            let lean = |piece: usize| {
                self.corners[piece]
                    .iter()
                    .map(|&corner| dot(minus(corner, middle), family.axis))
                    .fold((0.0_f64, 0.0_f64), |(low, high), v| {
                        (low.min(v), high.max(v))
                    })
            };
            let [one, other] = self.beside[cut];
            let (a, b) = (lean(one), lean(other));
            if a.0 + a.1 <= b.0 + b.1 {
                [one, other]
            } else {
                [other, one]
            }
        };
        let [start, _] = behind(cuts[0], 0.0);
        let [_, end] = behind(cuts[1], family.length);
        [beyond(start), beyond(end)]
    }
}

/// The distance from `p` to the plain region bounded by `ring`, zero or less
/// inside it.
fn ring_distance(ring: &[Point], p: Point) -> f64 {
    let mut inside = false;
    let mut nearest = f64::INFINITY;
    for (at, a) in ring.iter().enumerate() {
        let b = ring[(at + 1) % ring.len()];
        nearest = nearest.min(segment_distance(p, *a, b));
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let share = (p[1] - a[1]) / (b[1] - a[1]);
            if p[0] < (b[0] - a[0]).mul_add(share, a[0]) {
                inside = !inside;
            }
        }
    }
    if inside || nearest <= SAME {
        0.0
    } else {
        nearest
    }
}

/// Which of several things are joined to one another.
struct Joined(Vec<usize>);

impl Joined {
    fn new(count: usize) -> Self {
        Self((0..count).collect())
    }

    fn root(&mut self, mut at: usize) -> usize {
        while self.0[at] != at {
            self.0[at] = self.0[self.0[at]];
            at = self.0[at];
        }
        at
    }

    /// Whether the two were not joined before.
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a] = b;
        a != b
    }
}

/// `ring` with every corner left out that lies no farther than `by` off the
/// line between two that are kept.
fn thinned(ring: &[Point], by: f64) -> Vec<Point> {
    let farthest = |from: Point| {
        (0..ring.len())
            .max_by(|&a, &b| distance(ring[a], from).total_cmp(&distance(ring[b], from)))
            .unwrap_or(0)
    };
    // Two corners surely kept: the ends of about the longest way across.
    let one = farthest(ring[0]);
    let other = farthest(ring[one]);
    let count = ring.len();
    let mut kept = vec![false; count];
    kept[one] = true;
    kept[other] = true;
    let mut pending = vec![(one, other), (other, one)];
    while let Some((from, to)) = pending.pop() {
        let between = (to + count - from) % count;
        let far = (1..between)
            .map(|step| (from + step) % count)
            .map(|at| (segment_distance(ring[at], ring[from], ring[to]), at))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((off, at)) = far
            && off > by
        {
            kept[at] = true;
            pending.extend([(from, at), (at, to)]);
        }
    }
    (0..count)
        .filter(|&at| kept[at])
        .map(|at| ring[at])
        .collect()
}

/// `ring` without corners that are none: repeated points, and points on the
/// straight line between their neighbours.
fn tidied(ring: &[Point]) -> Vec<Point> {
    let mut kept: Vec<Point> = ring.to_vec();
    loop {
        let count = kept.len();
        if count < 3 {
            return kept;
        }
        let drop: BTreeSet<usize> = (0..count)
            .filter(|&at| {
                let (a, b, c) = (
                    kept[(at + count - 1) % count],
                    kept[at],
                    kept[(at + 1) % count],
                );
                distance(a, b) <= SAME || segment_distance(b, a, c) <= SAME / 10.0
            })
            .collect();
        // Neighbours are never dropped together: one may hold the other.
        let mut dropped = false;
        let mut last_dropped = false;
        kept = kept
            .iter()
            .enumerate()
            .filter(|(at, _)| {
                let out = drop.contains(at) && !last_dropped;
                last_dropped = out;
                dropped |= out;
                !out
            })
            .map(|(_, &p)| p)
            .collect();
        if !dropped {
            return kept;
        }
    }
}

#[cfg(test)]
mod tests;
