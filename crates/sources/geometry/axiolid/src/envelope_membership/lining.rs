//! Where the outline of a space is not the building's (#535).
//!
//! A space is drawn to the outer faces of the walls around it, or stops at
//! their inner faces. Around the second kind the region has no wall in it
//! and a gap along every one, so an object that covers none of the region
//! may still be the wall that closes the building. Its place alone does not
//! tell it from cladding before a space of the first kind; what stands
//! inside the outline does.
//!
//! A stretch of a space's outline is **lined** where separating elements
//! (walls, windows, doors, slabs: the host says which) that bound nothing
//! themselves lie just inside it and together fill the space's whole height
//! there. The building's outer layer is then inside the region, and what
//! stands before it is before the building. A slab alone, a parapet or a
//! low lining in front of the wall leaves a height open and lines nothing.
//! A stretch another bounding object continues past is no outline at all.
//! A stretch nothing lines is **loose**: how far outside it the building
//! ends is not known. So is a lined one that only faces the gap of a wall
//! between two rooms: one whose lining runs on outwards (a room drawn to the
//! wall's axis) towards another bounding object, or one that faces a loose
//! stretch, each within the reach below. An inner wall's end lines an edge
//! for its own thickness too, so all of a straight edge loose anywhere is
//! loose. Every other stretch is **firm**.
//!
//! A building element that bounds beside spaces, such as a floor slab, is
//! read in the same way, by the heights of the spaces within reach of its
//! edge: it may stop at the inner faces as a room does. A bounding wall
//! lines its own outline, but only to a face with no other bounding object
//! or separating element before it. Away from every space its outline is loose: elements alone do
//! not say on which side of them the building ends (#539). Such an
//! element may also overhang the walls, as a roof does at its eaves, so an
//! object inside the region beside a loose edge of one is undecided too; a
//! room never holds an outer wall clear of its own outline.
//!
//! An element that closes a space off stands no farther from it than
//! [`axioval_engine::BOUNDING_REACH_METRES`], the reach a missing space
//! boundary is given (#505), well beyond finishes and linings. So an object
//! covering none of the region is off the envelope where it stands farther
//! than that from every loose stretch, and undecided nearer. An object that
//! covers part of the region is on the envelope where it reaches a firm
//! stretch, and undecided where it reaches loose ones only: an inner door
//! crosses such a line as an outer one does. The reach assumes no wall
//! thickness: it only ever takes an answer back.

use std::collections::{BTreeMap, BTreeSet};

use axiolid_core::{Aabb, Point2, Point3, Vec2};
use axiolid_overlay::Ring;
use axiolid_spatial::{Bvh, SpatialItem};
use axioval_engine::BOUNDING_REACH_METRES;

use super::region::{Open, edges, grown, hits, plan_box, shape_distance};
use super::{Bounding, corners, shadow};
use crate::geometry::Triangle;
use crate::planar::{ring_area, ring_segments};

/// How far to either side of an outline what lies beside it is read, in
/// metres: above what models drawn face to face overlap by rounding, below
/// any wall.
pub(super) const BESIDE: f64 = 1.0e-3;

/// How much height a lining may miss by rounding, in metres.
const HEIGHT_SLACK: f64 = 1.0e-5;

/// A body read beside an outline: its triangles, each true within
/// `deviation`.
pub(super) struct Body {
    pub(super) triangles: Vec<Triangle>,
    pub(super) deviation: f64,
}

/// The triangles of some bodies that have plan area, by plan box.
struct Bodies<'b> {
    of: &'b [Body],
    index: Bvh<(usize, usize)>,
    deviation: f64,
}

/// A stretch of a line a triangle lies over or under, and its elevations at
/// both ends.
struct Over {
    body: usize,
    from: f64,
    to: f64,
    ends: (f64, f64),
}

impl Over {
    /// The triangle's elevation at `t` along the line.
    fn at(&self, t: f64) -> f64 {
        let share = (t - self.from) / (self.to - self.from);
        self.ends.0 + (self.ends.1 - self.ends.0) * share
    }
}

impl<'b> Bodies<'b> {
    fn new(bodies: &'b [Body]) -> Self {
        let boxes = bodies.iter().enumerate().flat_map(|(body, of)| {
            of.triangles
                .iter()
                .enumerate()
                .filter_map(move |(item, triangle)| {
                    let shape = shadow(triangle);
                    let area = (shape[1] - shape[0]).perp_dot(shape[2] - shape[0]);
                    (area > f64::EPSILON)
                        .then(|| plan_box(shape))
                        .flatten()
                        .map(|bounds| SpatialItem::new((body, item), bounds))
                })
        });
        Self {
            index: Bvh::build(boxes),
            deviation: bodies.iter().map(|body| body.deviation).fold(0.0, f64::max),
            of: bodies,
        }
    }

    /// The triangles over `line` moved inwards by `aside`, or outwards where
    /// it is negative, and as far again as each body is uncertain.
    fn over(&self, line: &Line, aside: f64) -> Vec<Over> {
        let Some(bounds) = plan_box([line.start, line.start + line.along * line.length]) else {
            return Vec::new();
        };
        hits(&self.index, bounds, aside.abs() + self.deviation)
            .filter_map(|(body, item)| {
                let of = &self.of[body];
                let moved = aside + of.deviation.copysign(aside);
                let start = line.start + line.inward * moved;
                line_over(start, line.along, line.length, &of.triangles[item]).map(
                    |(from, to, ends)| Over {
                        body,
                        from,
                        to,
                        ends,
                    },
                )
            })
            .collect()
    }

    /// Whether a body reaches the closed convex `shape` in plan, at one of
    /// `heights` where some are given.
    fn meets(&self, shape: &[Point2], heights: Option<&[(f64, f64)]>) -> bool {
        plan_box(shape.iter().copied()).is_some_and(|bounds| {
            hits(&self.index, bounds, 0.0).any(|(body, item)| {
                shape_distance(shape, &shadow(&self.of[body].triangles[item])) <= 0.0
                    && heights.is_none_or(|heights| self.of[body].stands_at(heights))
            })
        })
    }
}

impl Body {
    /// Whether its elevations overlap one of `heights` by more than rounding.
    fn stands_at(&self, heights: &[(f64, f64)]) -> bool {
        let levels = || self.triangles.iter().flatten().map(|point| point.z);
        let (low, high) = (
            levels().fold(f64::INFINITY, f64::min) - self.deviation,
            levels().fold(f64::NEG_INFINITY, f64::max) + self.deviation,
        );
        heights
            .iter()
            .any(|(from, to)| low + HEIGHT_SLACK < *to && *from + HEIGHT_SLACK < high)
    }
}

/// Where the line lies under or over `triangle`, and the triangle's
/// elevations there.
fn line_over(
    start: Point2,
    along: Vec2,
    length: f64,
    triangle: &Triangle,
) -> Option<(f64, f64, (f64, f64))> {
    let shape = shadow(triangle);
    let (mut from, mut to) = (0.0_f64, length);
    for (a, b) in edges(&shape) {
        let side = b - a;
        let (at, slope) = (side.perp_dot(start - a), side.perp_dot(along));
        if slope > 0.0 {
            from = from.max(-at / slope);
        } else if slope < 0.0 {
            to = to.min(-at / slope);
        } else if at < 0.0 {
            return None;
        }
    }
    if to - from <= f64::EPSILON * length.max(1.0) {
        return None;
    }
    let [corner, second, third] = triangle;
    let plan = |p: &Point3| Point2::new(p.x, p.y) - Point2::new(corner.x, corner.y);
    let (to_second, to_third) = (plan(second), plan(third));
    let whole = to_second.perp_dot(to_third);
    let height = |at: f64| {
        let point = start + along * at - Point2::new(corner.x, corner.y);
        let rise = point.perp_dot(to_third) * (second.z - corner.z)
            + to_second.perp_dot(point) * (third.z - corner.z);
        corner.z + rise / whole
    };
    Some((from, to, (height(from), height(to))))
}

/// A directed outline segment with the region's side of it.
struct Line {
    start: Point2,
    along: Vec2,
    inward: Vec2,
    length: f64,
}

impl Line {
    /// The heights of the spaces among `bounding` that come within reach of
    /// the line; every height for one that states none.
    fn beside(&self, bounding: &[Bounding], outlined: &[Outlined]) -> Vec<(f64, f64)> {
        let Some(bounds) = plan_box([self.start, self.start + self.along * self.length]) else {
            return Vec::new();
        };
        let mut heights: Vec<(f64, f64)> = bounding
            .iter()
            .zip(outlined)
            .filter(|(known, of)| of.space && known.near(&bounds, BOUNDING_REACH_METRES))
            .map(|(_, of)| of.height.unwrap_or((f64::NEG_INFINITY, f64::INFINITY)))
            .collect();
        // Each height is filled or not, however many spaces stand at it.
        heights.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        heights.dedup();
        heights
    }
}

/// The segments of `ring`, the region on `sign`'s side of a ring wound
/// counter-clockwise: 1 for an outer ring, -1 for a hole.
fn lines(ring: &Ring, sign: f64) -> impl Iterator<Item = Line> {
    let turn = sign * ring_area(ring).signum();
    ring_segments(ring).into_iter().filter_map(move |(a, b)| {
        let length = (b - a).length();
        (length > 0.0).then(|| {
            let along = (b - a) * (1.0 / length);
            Line {
                start: a,
                along,
                inward: Vec2::new(-along.y, along.x) * turn,
                length,
            }
        })
    })
}

/// Whether the elevations `bands` cover `low..high`, all but `slack` at
/// either end and between two of them.
fn fills(mut bands: Vec<(f64, f64)>, (low, high): (f64, f64), slack: f64) -> bool {
    bands.sort_by(|a, b| a.0.total_cmp(&b.0));
    let filled = bands.into_iter().fold(low, |filled, (from, to)| {
        if from <= filled + slack {
            filled.max(to)
        } else {
            filled
        }
    });
    filled + slack >= high
}

/// What a stretch of a space's outline says of the building's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lining {
    /// Nothing fills the height inside it.
    None,
    /// Something does, and runs on outwards.
    Through,
    /// Something does, and ends at it.
    Flush,
}

/// A stretch of an outline, as distances along its line.
type Stretch = (f64, f64, Lining);

/// The stretches of `line` that are outline, of a bounding object known
/// within `deviation`, lined where each of `heights` is filled, and nowhere
/// without a height to fill.
fn stretches_of(
    line: &Line,
    heights: &[(f64, f64)],
    deviation: f64,
    beyond: &Bodies<'_>,
    separating: &Bodies<'_>,
) -> Vec<Stretch> {
    let aside = BESIDE + deviation;
    let mut covered = beyond.over(line, -aside);
    covered.sort_by(|a, b| a.from.total_cmp(&b.from));
    let end = covered.iter().fold(0.0_f64, |end, over| {
        if over.from <= end {
            end.max(over.to)
        } else {
            end
        }
    });
    if end >= line.length {
        return Vec::new();
    }
    let (inside, outside) = if heights.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        (separating.over(line, aside), separating.over(line, -aside))
    };
    let mut cuts: Vec<f64> = covered
        .iter()
        .chain(&inside)
        .chain(&outside)
        .flat_map(|over| [over.from, over.to])
        .chain([0.0, line.length])
        .collect();
    cuts.sort_by(f64::total_cmp);
    let mut stretches: Vec<Stretch> = Vec::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if to <= from {
            continue;
        }
        let middle = f64::midpoint(from, to);
        let there = |over: &&Over| over.from <= middle && middle <= over.to;
        if covered.iter().any(|over| there(&over)) {
            continue;
        }
        let through: BTreeSet<usize> = outside.iter().filter(there).map(|over| over.body).collect();
        // Between two cuts every triangle runs straight, so a body fills at
        // least from the higher end of its underside to the lower end of
        // its top.
        let mut bands: BTreeMap<usize, [f64; 4]> = BTreeMap::new();
        for over in inside.iter().filter(there) {
            let (a, b) = (over.at(from), over.at(to));
            let band = bands.entry(over.body).or_insert([a, b, a, b]);
            *band = [
                band[0].min(a),
                band[1].min(b),
                band[2].max(a),
                band[3].max(b),
            ];
        }
        let filled = |flush: bool| {
            let kept = || {
                bands
                    .iter()
                    .filter(|(body, _)| !flush || !through.contains(body))
            };
            let known = kept()
                .map(|(&body, _)| separating.of[body].deviation)
                .fold(deviation, f64::max);
            let filling: Vec<(f64, f64)> = kept()
                .map(|(_, [low_a, low_b, high_a, high_b])| (low_a.max(*low_b), high_a.min(*high_b)))
                .filter(|(low, high)| low < high)
                .collect();
            heights
                .iter()
                .all(|height| fills(filling.clone(), *height, HEIGHT_SLACK + 2.0 * known))
        };
        let lining = if heights.is_empty() {
            Lining::None
        } else if filled(true) {
            Lining::Flush
        } else if filled(false) {
            Lining::Through
        } else {
            Lining::None
        };
        match stretches.last_mut() {
            Some(last) if last.1 >= from && last.2 == lining => last.1 = to,
            _ => stretches.push((from, to, lining)),
        }
    }
    // Reading beside the outline misses a corner by as much: a short rest
    // of a longer segment is that, not a stretch of its own.
    stretches.retain(|(from, to, _)| to - from > 4.0 * aside || 2.0 * (to - from) > line.length);
    stretches
}

/// The strip outside a stretch, out to `reach`, clear of what stands beside
/// its ends.
fn before(line: &Line, (from, to, _): Stretch, aside: f64, reach: f64) -> Vec<Point2> {
    let (from, to) = if to - from > 4.0 * aside {
        (from + aside, to - aside)
    } else {
        (from, to)
    };
    let at = |along: f64, out: f64| line.start + line.along * along - line.inward * out;
    vec![
        at(from, aside),
        at(to, aside),
        at(to, reach),
        at(from, reach),
    ]
}

/// Closed convex shapes by plan box, each within `radius` of the line it
/// stands for and of the bounding object `by`.
struct Stretches {
    shapes: Vec<Open>,
    index: Bvh<usize>,
}

impl Stretches {
    fn new(shapes: Vec<Open>) -> Self {
        let index = Bvh::build(shapes.iter().enumerate().filter_map(|(key, stretch)| {
            let bounds = plan_box(stretch.shape.iter().copied())?;
            Some(SpatialItem::new(key, grown(bounds, stretch.radius)))
        }));
        Self { shapes, index }
    }

    /// The first bounding object with a stretch within `reach` of one of
    /// the closed convex `shapes`.
    fn beside(&self, shapes: &[Vec<Point2>], reach: f64) -> Option<usize> {
        let whole: Aabb = plan_box(shapes.iter().flatten().copied())?;
        let mut near: Vec<&Open> = hits(&self.index, whole, reach)
            .map(|key| &self.shapes[key])
            .collect();
        near.sort_by_key(|stretch| stretch.by);
        near.iter()
            .find(|stretch| {
                shapes
                    .iter()
                    .any(|shape| shape_distance(shape, &stretch.shape) <= reach + stretch.radius)
            })
            .map(|stretch| stretch.by)
    }
}

/// The triangles of `bodies` in the strip outside `line`, out to the reach,
/// as the stretches of the line they stand before.
fn faced(line: &Line, bodies: &Bodies<'_>) -> Vec<(f64, f64)> {
    let strip = before(
        line,
        (0.0, line.length, Lining::None),
        BESIDE,
        BOUNDING_REACH_METRES,
    );
    let Some(bounds) = plan_box(strip) else {
        return Vec::new();
    };
    let mut stretches: Vec<(f64, f64)> = hits(&bodies.index, bounds, 0.0)
        .filter_map(|(body, item)| {
            // In the line's own frame: along it, and outwards.
            let mut kept: Vec<(f64, f64)> = shadow(&bodies.of[body].triangles[item])
                .map(|p| {
                    let p = p - line.start;
                    (p.dot(line.along), -p.dot(line.inward))
                })
                .to_vec();
            for (limit, sign) in [(BESIDE, 1.0), (BOUNDING_REACH_METRES, -1.0)] {
                let side = |(_, out): (f64, f64)| sign * (out - limit);
                kept = (0..kept.len())
                    .flat_map(|i| {
                        let (p, q) = (kept[i], kept[(i + 1) % kept.len()]);
                        let (at_p, at_q) = (side(p), side(q));
                        let crossing = (at_p * at_q < 0.0).then(|| {
                            let share = at_p / (at_p - at_q);
                            (p.0 + (q.0 - p.0) * share, p.1 + (q.1 - p.1) * share)
                        });
                        (at_p >= 0.0).then_some(p).into_iter().chain(crossing)
                    })
                    .collect();
            }
            let from = kept.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
            let to = kept.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
            (from.max(0.0) < to.min(line.length)).then_some((from.max(0.0), to.min(line.length)))
        })
        .collect();
    stretches.sort_by(|a, b| a.0.total_cmp(&b.0));
    stretches
}

/// What stands before the outlines of some bounding spaces, read without
/// the building elements that bound beside them: another space within reach,
/// or none.
pub(super) struct Before {
    facing: Stretches,
    open: Stretches,
}

impl Before {
    /// The strips before the outlines of `spaces`, whose exactly measured
    /// bodies are `bodies`, each by its place.
    pub(super) fn of(spaces: &[Bounding], bodies: &[Body]) -> Self {
        let read = Bodies::new(bodies);
        let (mut facing, mut open) = (Vec::new(), Vec::new());
        for (by, known) in spaces.iter().enumerate() {
            if known.shown.is_empty() {
                open.extend(known.within.iter().map(|held| Open {
                    shape: corners(held),
                    radius: BOUNDING_REACH_METRES,
                    by,
                }));
            }
            for polygon in &known.shown {
                let holes = polygon.holes.iter().flat_map(|hole| lines(hole, -1.0));
                for line in lines(&polygon.outer, 1.0).chain(holes) {
                    let push = |into: &mut Vec<Open>, from: f64, to: f64| {
                        if to - from > 4.0 * BESIDE || 2.0 * (to - from) > line.length {
                            let stretch = (from, to, Lining::None);
                            into.push(Open {
                                shape: before(&line, stretch, BESIDE, BOUNDING_REACH_METRES),
                                radius: 0.0,
                                by,
                            });
                        }
                    };
                    let mut end = 0.0_f64;
                    for (from, to) in faced(&line, &read) {
                        push(&mut open, end, from);
                        push(&mut facing, from, to);
                        end = end.max(to);
                    }
                    push(&mut open, end, line.length);
                }
            }
        }
        Self {
            facing: Stretches::new(facing),
            open: Stretches::new(open),
        }
    }

    /// Whether a body of `shapes` stands between spaces only: before some
    /// outline stretch that faces another space, and before none that does
    /// not.
    pub(super) fn between_spaces(&self, shapes: &[Vec<Point2>]) -> bool {
        self.facing.beside(shapes, 0.0).is_some() && self.open.beside(shapes, 0.0).is_none()
    }
}

/// What is known of a bounding object's outline: its elevations, where it
/// is a space standing at known ones; whether it is a space; and the
/// deviation of its mesh.
pub(super) struct Outlined {
    pub(super) space: bool,
    pub(super) height: Option<(f64, f64)>,
    pub(super) deviation: f64,
}

/// The outlines of some bounding objects, told apart by whether the
/// building's outline runs there.
pub(super) struct Outlines {
    loose: Stretches,
    /// The loose ones of building elements.
    overhanging: Stretches,
    firm: Stretches,
    /// The firm ones of building elements.
    drawn: Stretches,
}

impl Outlines {
    /// The outlines of `bounding`, each `outlined`. `bodies` holds every
    /// exactly measured one, by its place in `bounding`, the others empty.
    pub(super) fn of(
        bounding: &[Bounding],
        outlined: &[Outlined],
        bodies: &[Body],
        separating: &[Body],
    ) -> Self {
        let (beyond, separating) = (Bodies::new(bodies), Bodies::new(separating));
        let (mut loose, mut lined) = (Vec::new(), Vec::new());
        // The lines a loose stretch lies on, each numbered as it comes.
        let (mut line_count, mut gaps) = (0_usize, BTreeSet::new());
        for (by, (known, of)) in bounding.iter().zip(outlined).enumerate() {
            let deviation = of.deviation;
            if of.space && (of.height.is_none() || known.shown.is_empty()) {
                loose.extend(known.within.iter().map(|held| Open {
                    shape: corners(held),
                    radius: 0.0,
                    by,
                }));
                continue;
            }
            for polygon in &known.shown {
                let holes = polygon.holes.iter().flat_map(|hole| lines(hole, -1.0));
                for line in lines(&polygon.outer, 1.0).chain(holes) {
                    line_count += 1;
                    let own = of.height.filter(|_| of.space);
                    let heights: Vec<(f64, f64)> = match own {
                        Some(height) => vec![height],
                        None => line.beside(bounding, outlined),
                    };
                    for stretch in stretches_of(&line, &heights, deviation, &beyond, &separating) {
                        let (from, to, lining) = stretch;
                        let open = Open {
                            shape: vec![
                                line.start + line.along * from,
                                line.start + line.along * to,
                            ],
                            radius: deviation,
                            by,
                        };
                        if lining == Lining::None {
                            gaps.insert(line_count);
                            loose.push(open);
                        } else {
                            let strip =
                                before(&line, stretch, BESIDE + deviation, BOUNDING_REACH_METRES);
                            let heights = (!of.space).then_some(heights.clone());
                            lined.push((open, lining, strip, heights, line_count));
                        }
                    }
                }
            }
        }
        let unlined = Stretches::new(loose.clone());
        let mut kept = Vec::new();
        for (open, lining, strip, heights, line) in lined {
            // An element ends at joints and at walls that do not bound too,
            // so before its outline nothing at all may stand.
            let faces_a_gap = match &heights {
                None => lining == Lining::Through && beyond.meets(&strip, None),
                Some(heights) => {
                    beyond.meets(&strip, None) || separating.meets(&strip, Some(heights))
                }
            } || unlined.beside(std::slice::from_ref(&strip), 0.0).is_some();
            if faces_a_gap {
                gaps.insert(line);
                loose.push(open);
            } else {
                kept.push((open, line));
            }
        }
        // A stub or the end of an inner wall lines a net room's edge for its
        // own thickness, and the gap within a wall between two rooms runs on
        // into the walls at its ends: an edge loose anywhere is firm
        // nowhere.
        let mut firm = Vec::new();
        for (open, line) in kept {
            if gaps.contains(&line) {
                loose.push(open);
            } else {
                firm.push(open);
            }
        }
        let of_elements = |stretches: &[Open]| {
            Stretches::new(
                stretches
                    .iter()
                    .filter(|stretch| !outlined[stretch.by].space)
                    .cloned()
                    .collect(),
            )
        };
        Self {
            overhanging: of_elements(&loose),
            drawn: of_elements(&firm),
            loose: Stretches::new(loose),
            firm: Stretches::new(firm),
        }
    }

    /// The first bounding object a loose stretch of which comes within
    /// `reach` of one of the closed convex `shapes`.
    pub(super) fn loose_beside(&self, shapes: &[Vec<Point2>], reach: f64) -> Option<usize> {
        self.loose.beside(shapes, reach)
    }

    /// As [`Self::loose_beside`], the first building element: a wall beside
    /// its edge may close the building off from inside it, as below eaves.
    pub(super) fn overhang_beside(&self, shapes: &[Vec<Point2>], reach: f64) -> Option<usize> {
        self.overhanging.beside(shapes, reach)
    }

    /// Whether one of the closed convex `shapes` comes within `reach` of a
    /// firm stretch.
    pub(super) fn firm_beside(&self, shapes: &[Vec<Point2>], reach: f64) -> bool {
        self.firm.beside(shapes, reach).is_some()
    }
    /// As [`Self::firm_beside`], a stretch of a building element.
    pub(super) fn drawn_beside(&self, shapes: &[Vec<Point2>], reach: f64) -> bool {
        self.drawn.beside(shapes, reach).is_some()
    }
}
