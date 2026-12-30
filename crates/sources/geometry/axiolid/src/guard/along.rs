//! What a body does along one straight segment of a surface's outline.
//!
//! In the segment's own frame `x` runs along it, `y` away from the surface
//! and `z` up from the walking level. The points of the segment within a
//! reach of a triangle are one interval, since both are convex, and the
//! highest point of the triangle within that reach is a concave function of
//! where on the segment one stands, so over any part of it it is lowest at an
//! end. That makes the height a triangle keeps along a part exact without
//! sampling in between; the body's is the upper envelope of its triangles'.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use axiolid_core::{Point2, Vec2};

use crate::geometry::Triangle;

/// The greatest drop or rise, in metres, one walks on over: where a body's
/// top changes by more, what one stands on ends. A stair's riser is less.
pub(super) const STEP: f64 = 0.25;

/// How finely the height of a sloping triangle is told apart, in metres: a
/// part keeps the least height it has, at most about this much too low.
const SLOPE: f64 = 0.01;

/// The most parts a sloping triangle is split into along one segment.
const PARTS: f64 = 512.0;

/// Lengths a rounded coordinate may be off by, in metres.
const ROUNDING: f64 = 1.0e-9;

/// The most places along a landing at which its width is measured.
const WIDTHS: f64 = 32.0;

type Local3 = [f64; 3];

/// The frame of one segment, sheared upright where its ends differ in
/// height: `z` is the height above the segment's own line, extended level
/// across it.
pub(super) struct Local {
    origin: Point2,
    along: Vec2,
    out: Vec2,
    level: f64,
    /// How much the line rises over a metre along it.
    slope: f64,
    pub(super) length: f64,
}

/// A part of the segment along which a body keeps `top` within `gap`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Span {
    pub(super) from: f64,
    pub(super) to: f64,
    /// The farthest the body is along it.
    pub(super) gap: f64,
    /// The least height it keeps along it, above the walking level.
    pub(super) top: f64,
}

impl Local {
    /// The frame of the segment from `a` to `b`, the surface to its left,
    /// at the first of `levels` where it starts and the second where it ends.
    pub(super) fn along(a: Point2, b: Point2, levels: [f64; 2]) -> Option<Self> {
        let length = (b - a).length();
        if length <= ROUNDING {
            return None;
        }
        let along = Vec2::new((b.x - a.x) / length, (b.y - a.y) / length);
        Some(Self {
            origin: a,
            along,
            out: Vec2::new(along.y, -along.x),
            level: levels[0],
            slope: (levels[1] - levels[0]) / length,
            length,
        })
    }

    /// Whether its line rises or falls.
    pub(super) fn slopes(&self) -> bool {
        self.slope.abs() > ROUNDING
    }

    /// The greatest height of the segment's line.
    pub(super) fn highest(&self) -> f64 {
        self.level + (self.slope * self.length).max(0.0)
    }

    fn plan(&self, point: Point2) -> [f64; 2] {
        let from = point - self.origin;
        [from.dot(self.along), from.dot(self.out)]
    }

    /// The faces of `triangles` that may come within `reach` of the segment,
    /// in this frame: one wholly beyond it to a side is nowhere within reach.
    pub(super) fn near(&self, triangles: &[Triangle], reach: f64) -> Vec<[Local3; 3]> {
        let reach = reach + 2.0 * ROUNDING;
        let beyond = |values: [f64; 3], from: f64, to: f64| {
            values.iter().all(|value| *value < from) || values.iter().all(|value| *value > to)
        };
        triangles
            .iter()
            .filter(|triangle| {
                let [a, b, c] = triangle.map(|point| self.plan(Point2::new(point.x, point.y)));
                !beyond([a[1], b[1], c[1]], -reach, reach)
                    && !beyond([a[0], b[0], c[0]], -reach, self.length + reach)
            })
            .map(|triangle| self.face(triangle))
            .collect()
    }

    /// `triangles` in this frame.
    pub(super) fn faces(&self, triangles: &[Triangle]) -> Vec<[Local3; 3]> {
        triangles
            .iter()
            .map(|triangle| self.face(triangle))
            .collect()
    }

    fn face(&self, triangle: &Triangle) -> [Local3; 3] {
        triangle.map(|point| {
            let [x, y] = self.plan(Point2::new(point.x, point.y));
            [x, y, point.z - self.level - self.slope * x]
        })
    }

    /// Whether a box in plan, `(min_x, max_x, min_y, max_y)`, lies farther
    /// than `reach` from the segment's own box.
    pub(super) fn apart(&self, plan: &[f64; 4], reach: f64) -> bool {
        let reach = reach + 2.0 * ROUNDING;
        let end = self.origin + self.along * self.length;
        self.origin.x.min(end.x) - reach > plan[1]
            || self.origin.x.max(end.x) + reach < plan[0]
            || self.origin.y.min(end.y) - reach > plan[3]
            || self.origin.y.max(end.y) + reach < plan[2]
    }

    /// Where the surface goes on straight across, within `reach`: the
    /// opposite rim of an opening or a notch, among the segments `rims`,
    /// each with the surface to its left.
    pub(super) fn across(&self, rims: &[(Point2, Point2)], reach: f64) -> Vec<Span> {
        let mut found = Vec::new();
        for (a, b) in rims {
            let ([ax, ay], [bx, by]) = (self.plan(*a), self.plan(*b));
            // An opposite rim runs the other way.
            if bx - ax >= -ROUNDING {
                continue;
            }
            let at = |x: f64| ay + (by - ay) * (x - ax) / (bx - ax);
            let (mut from, mut to) = (bx.max(0.0), ax.min(self.length));
            if to - from <= ROUNDING {
                continue;
            }
            // In front of the segment and within reach of it.
            for (limit, above) in [(ROUNDING, true), (reach + ROUNDING, false)] {
                let (first, last) = (at(from), at(to));
                let holds = |y: f64| if above { y > limit } else { y <= limit };
                match (holds(first), holds(last)) {
                    (true, true) => {}
                    (false, false) => {
                        to = from;
                        break;
                    }
                    (kept, _) => {
                        let cut = from + (to - from) * (limit - first) / (last - first);
                        if kept {
                            to = cut;
                        } else {
                            from = cut;
                        }
                    }
                }
            }
            if to - from > ROUNDING {
                found.push(Span {
                    from,
                    to,
                    gap: at(from).max(at(to)).clamp(0.0, reach),
                    top: 0.0,
                });
            }
        }
        found
    }
}

/// The distance in plan from `(x, 0)` to the segment `p`-`q`.
fn edge_distance(x: f64, p: Local3, q: Local3) -> f64 {
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let squared = dx * dx + dy * dy;
    let t = if squared > 0.0 {
        (((x - p[0]) * dx - p[1] * dy) / squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] + t * dx - x).hypot(p[1] + t * dy)
}

/// Twice the signed plan area of a triangle.
fn doubled_area([a, b, c]: &[Local3; 3]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// The triangle's height at the plan point `(x, y)`, where that lies in it.
#[allow(clippy::many_single_char_names)]
fn height_at(face: &[Local3; 3], x: f64, y: f64) -> Option<f64> {
    let area = doubled_area(face);
    if area.abs() <= ROUNDING * ROUNDING {
        return None;
    }
    let [a, b, c] = face;
    let point = [x, y, 0.0];
    let (u, v, w) = (
        doubled_area(&[point, *b, *c]) / area,
        doubled_area(&[*a, point, *c]) / area,
        doubled_area(&[*a, *b, point]) / area,
    );
    (u >= -ROUNDING && v >= -ROUNDING && w >= -ROUNDING).then_some(u * a[2] + v * b[2] + w * c[2])
}

/// The distance in plan from `(x, 0)` to the triangle.
fn distance(face: &[Local3; 3], x: f64) -> f64 {
    if height_at(face, x, 0.0).is_some() {
        return 0.0;
    }
    let [a, b, c] = *face;
    edge_distance(x, a, b)
        .min(edge_distance(x, b, c))
        .min(edge_distance(x, c, a))
}

/// Where on the segment's line the triangle is within `reach`.
fn within(face: &[Local3; 3], reach: f64) -> Option<(f64, f64)> {
    let mut ends: Option<(f64, f64)> = None;
    let mut add = |x: f64| {
        ends = Some(ends.map_or((x, x), |(low, high): (f64, f64)| (low.min(x), high.max(x))));
    };
    for index in 0..3 {
        let (p, q) = (face[index], face[(index + 1) % 3]);
        // The disc about each corner.
        if p[1].abs() <= reach {
            let half = (reach * reach - p[1] * p[1]).max(0.0).sqrt();
            add(p[0] - half);
            add(p[0] + half);
        }
        // The two lines `reach` beside each side.
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let length = dx.hypot(dy);
        if length <= 0.0 || dy == 0.0 {
            continue;
        }
        for side in [-reach, reach] {
            let (ox, oy) = (p[0] - side * dy / length, p[1] + side * dx / length);
            let t = -oy / dy;
            if (0.0..=1.0).contains(&t) {
                add(ox + t * dx);
            }
        }
    }
    ends
}

/// The triangle's highest point within `reach` of `(x, 0)` in plan.
#[allow(clippy::many_single_char_names)]
fn highest(face: &[Local3; 3], x: f64, reach: f64) -> Option<f64> {
    let reach = reach + ROUNDING;
    let mut top: Option<f64> = None;
    let mut add = |z: f64| top = Some(top.map_or(z, |top: f64| top.max(z)));
    for index in 0..3 {
        let (p, q) = (face[index], face[(index + 1) % 3]);
        let (px, py) = (p[0] - x, p[1]);
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        // Where the side enters and leaves the disc.
        let (a, b, c) = (
            dx * dx + dy * dy,
            px * dx + py * dy,
            px * px + py * py - reach * reach,
        );
        if a <= ROUNDING * ROUNDING {
            if c <= 0.0 {
                add(p[2]);
                add(q[2]);
            }
            continue;
        }
        let root = b * b - a * c;
        if root < 0.0 {
            continue;
        }
        let (enter, leave) = (
            ((-b - root.sqrt()) / a).max(0.0),
            ((-b + root.sqrt()) / a).min(1.0),
        );
        if enter <= leave {
            add(p[2] + enter * (q[2] - p[2]));
            add(p[2] + leave * (q[2] - p[2]));
        }
    }
    // The disc's own highest point, where the triangle reaches it.
    let area = doubled_area(face);
    if area.abs() > ROUNDING * ROUNDING {
        let [a, b, c] = face;
        let (u, v) = (b[2] - a[2], c[2] - a[2]);
        let slope = [
            (u * (c[1] - a[1]) - v * (b[1] - a[1])) / area,
            (v * (b[0] - a[0]) - u * (c[0] - a[0])) / area,
        ];
        let steep = slope[0].hypot(slope[1]);
        if steep > 0.0
            && let Some(z) = height_at(face, x + reach * slope[0] / steep, reach * slope[1] / steep)
        {
            add(z);
        }
    }
    top
}

/// By height, then by nearness, then by where it ends: the envelope's order.
#[derive(PartialEq)]
struct Standing(Span);

impl Eq for Standing {}
impl PartialOrd for Standing {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Standing {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0
            .top
            .total_cmp(&other.0.top)
            .then(other.0.gap.total_cmp(&self.0.gap))
            .then(self.0.to.total_cmp(&other.0.to))
            .then(self.0.from.total_cmp(&other.0.from))
    }
}

/// Where on the segment's line the triangle has a point straight beside it,
/// no farther than `reach`.
fn beside(face: &[Local3; 3], reach: f64) -> Option<(f64, f64)> {
    let mut ends: Option<(f64, f64)> = None;
    let mut add = |x: f64| {
        ends = Some(ends.map_or((x, x), |(low, high): (f64, f64)| (low.min(x), high.max(x))));
    };
    for index in 0..3 {
        let (p, q) = (face[index], face[(index + 1) % 3]);
        if p[1].abs() <= reach {
            add(p[0]);
        }
        for side in [-reach, reach] {
            if (p[1] - side) * (q[1] - side) < 0.0 {
                let t = (side - p[1]) / (q[1] - p[1]);
                add(p[0] + t * (q[0] - p[0]));
            }
        }
    }
    ends
}

/// The triangle's highest point straight beside `(x, 0)`, no farther than
/// `reach`.
fn highest_beside(face: &[Local3; 3], x: f64, reach: f64) -> Option<f64> {
    // The section across: between its ends the triangle's top is straight.
    let mut ends: Option<([f64; 2], [f64; 2])> = None;
    let mut add = |at: [f64; 2]| {
        ends = Some(ends.map_or((at, at), |(low, high)| {
            // Two points above one another are an upright face's: the higher.
            let first = at[0] < low[0] || (at[0] <= low[0] && at[1] > low[1]);
            let last = at[0] > high[0] || (at[0] >= high[0] && at[1] > high[1]);
            (if first { at } else { low }, if last { at } else { high })
        }));
    };
    for index in 0..3 {
        let (p, q) = (face[index], face[(index + 1) % 3]);
        if (p[0] - x).abs() <= ROUNDING {
            add([p[1], p[2]]);
        }
        if (p[0] - x) * (q[0] - x) < 0.0 {
            let t = (x - p[0]) / (q[0] - p[0]);
            add([p[1] + t * (q[1] - p[1]), p[2] + t * (q[2] - p[2])]);
        }
    }
    let ([y0, z0], [y1, z1]) = ends?;
    let (from, to) = (y0.max(-reach), y1.min(reach));
    if from > to + ROUNDING {
        return None;
    }
    let at = |y: f64| {
        if y1 - y0 <= ROUNDING {
            z0.max(z1)
        } else {
            z0 + (z1 - z0) * ((y - y0) / (y1 - y0)).clamp(0.0, 1.0)
        }
    };
    Some(at(from).max(at(to)))
}

/// How a triangle is found at a segment: where it is within reach, and its
/// highest point there. Both are of what is within reach of a place, which
/// is convex, so the height is concave along the segment.
struct Look {
    within: Within,
    highest: Highest,
}

type Within = fn(&[Local3; 3], f64) -> Option<(f64, f64)>;
type Highest = fn(&[Local3; 3], f64, f64) -> Option<f64>;

/// A triangle whose height changes along the segment.
struct Sloping<'f> {
    face: &'f [Local3; 3],
    from: f64,
    to: f64,
    /// Its lowest and highest points anywhere.
    low: f64,
    high: f64,
    /// By how much its height may change from `from` to `to`.
    varies: f64,
}

/// Whatever is within reach of a place, whichever way.
const AROUND: Look = Look { within, highest };
/// What is straight beside a place.
const BESIDE: Look = Look {
    within: beside,
    highest: highest_beside,
};

/// The parts of a segment `length` long along which the body of `faces` is
/// within `reach`, each with the height it keeps there.
#[cfg(test)]
fn spans(faces: &[[Local3; 3]], length: f64, reach: f64) -> Vec<Span> {
    spans_by(&AROUND, faces, length, reach, false)
}

/// [`spans`] as `look` finds the triangles. With `near`, a triangle is split
/// by how much its height changes along the segment and not by how high it
/// is: along the short pieces of a flight's side a storey-high wall varies by
/// a riser.
fn spans_by(look: &Look, faces: &[[Local3; 3]], length: f64, reach: f64, near: bool) -> Vec<Span> {
    let Look { within, highest } = look;
    // A body exactly at the reach is within it.
    let widened = reach + ROUNDING;
    let mut parts: Vec<Span> = Vec::new();
    let mut sloping: Vec<Sloping<'_>> = Vec::new();
    for face in faces {
        let Some((from, to)) = within(face, widened) else {
            continue;
        };
        let (from, to) = (from.max(0.0), to.min(length));
        if to - from <= ROUNDING {
            continue;
        }
        let [a, b, c] = face;
        let (low, high) = (a[2].min(b[2]).min(c[2]), a[2].max(b[2]).max(c[2]));
        let heights =
            [from, f64::midpoint(from, to), to].map(|x| highest(face, x, widened).unwrap_or(low));
        // Concave, so equal at three places is equal throughout.
        if heights.iter().all(|z| (z - heights[0]).abs() <= ROUNDING) {
            parts.push(Span {
                from,
                to,
                gap: distance(face, from).max(distance(face, to)).min(reach),
                top: heights[0].min(heights[1]).min(heights[2]),
            });
        } else {
            let varies = if near {
                // Concave, so it rises above its middle by no more than the
                // middle above the lower end.
                let least = heights[0].min(heights[2]);
                (2.0 * (heights[1].max(heights[0]).max(heights[2]) - least)).min(high - low)
            } else {
                high - low
            };
            sloping.push(Sloping {
                face,
                from,
                to,
                low,
                high,
                varies,
            });
        }
    }
    let level = parts.len();
    for Sloping {
        face,
        from,
        to,
        low,
        high,
        varies,
    } in sloping
    {
        // Nowhere above a part that spans it anyway.
        if parts[..level]
            .iter()
            .any(|part| part.from <= from && part.to >= to && part.top >= high - ROUNDING)
        {
            continue;
        }
        let count = (varies / SLOPE).ceil().clamp(1.0, PARTS);
        let at = |index: f64| from + (to - from) * index / count;
        let mut start = (from, highest(face, from, widened).unwrap_or(low));
        let mut index = 1.0;
        while index <= count {
            let end = at(index);
            let next = (end, highest(face, end, widened).unwrap_or(low));
            parts.push(Span {
                from: start.0,
                to: next.0,
                gap: distance(face, start.0)
                    .max(distance(face, next.0))
                    .min(reach),
                top: start.1.min(next.1),
            });
            start = next;
            index += 1.0;
        }
    }
    envelope(parts)
}

/// [`spans`] of a body that may differ from its triangles by `grown`, each
/// gap and height as that leaves it.
///
/// Beside a sloping line (`sloping`) the height is that straight beside each
/// place, since the highest point within reach would be one uphill or
/// downhill; past the end of a body, where nothing is straight beside, it is
/// that of the point within reach.
pub(super) fn spans_grown(
    faces: &[[Local3; 3]],
    length: f64,
    reach: f64,
    grown: Grown,
    sloping: bool,
) -> Vec<Span> {
    let within = reach + grown.plan;
    if within < 0.0 {
        return Vec::new();
    }
    let mut found = spans_by(&AROUND, faces, length, within, sloping);
    if sloping {
        found = instead(found, spans_by(&BESIDE, faces, length, within, true));
    }
    for span in &mut found {
        span.gap = (span.gap - grown.plan).clamp(0.0, reach);
        span.top += grown.up;
    }
    found
}

/// `spans` where there are none of `first`, and those; each list in order
/// and none of a list overlapping another of it.
fn instead(spans: Vec<Span>, first: Vec<Span>) -> Vec<Span> {
    let mut found = first;
    let known: Vec<(f64, f64)> = found.iter().map(|span| (span.from, span.to)).collect();
    for span in spans {
        let mut from = span.from;
        for &(start, end) in known
            .iter()
            .filter(|(start, end)| *end > span.from && *start < span.to)
        {
            if start - from > ROUNDING {
                found.push(Span {
                    from,
                    to: start,
                    ..span
                });
            }
            from = from.max(end);
        }
        if span.to - from > ROUNDING {
            found.push(Span { from, ..span });
        }
    }
    found.sort_by(|a, b| a.from.total_cmp(&b.from));
    found
}

/// The highest of `parts` everywhere, equal neighbours joined.
fn envelope(mut parts: Vec<Span>) -> Vec<Span> {
    // In the order of the triangles, whose parts run on from one another: a
    // stable sort merges such runs instead of comparing everything.
    let mut cuts: Vec<f64> = parts.iter().flat_map(|part| [part.from, part.to]).collect();
    cuts.sort_by(f64::total_cmp);
    parts.sort_by(|a, b| a.from.total_cmp(&b.from));
    cuts.dedup();
    let mut waiting = parts.into_iter().peekable();
    let mut standing: BinaryHeap<Standing> = BinaryHeap::new();
    let mut found: Vec<Span> = Vec::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        while let Some(part) = waiting.next_if(|part| part.from <= from) {
            standing.push(Standing(part));
        }
        while standing.peek().is_some_and(|top| top.0.to <= from) {
            standing.pop();
        }
        let Some(Standing(top)) = standing.peek() else {
            continue;
        };
        match found.last_mut() {
            Some(last) if from - last.to <= ROUNDING && (last.top - top.top).abs() <= ROUNDING => {
                last.to = to;
                last.gap = last.gap.max(top.gap);
                last.top = last.top.min(top.top);
            }
            _ => found.push(Span { from, to, ..*top }),
        }
    }
    found
}

/// How high a barrier stands in a part of the segment, counting upwards
/// from the walking level across no opening wider than allowed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Closed {
    /// To its top.
    Whole,
    /// To this height, a wider opening above it.
    To(f64),
}

/// By how much a body may differ from its triangles: positive to find where
/// it may be, negative where it surely is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Grown {
    /// In plan.
    pub(super) plan: f64,
    /// In height.
    pub(super) up: f64,
}

/// The heights a triangle spans within `reach` everywhere from `from` to
/// `to`; `None` where it is not all along.
struct Band {
    from: f64,
    to: f64,
    body: usize,
    low: f64,
    high: f64,
}

/// The heights every triangle of `bodies` spans along a segment `length`
/// long, in parts along each of which it spans them throughout.
fn bands(bodies: &[(&[[Local3; 3]], Grown)], length: f64, reach: f64, spacing: f64) -> Vec<Band> {
    // Two halves of one upright face overlap within the reach in a part no
    // longer than it, so its diagonal leaves no opening.
    let step = spacing.min(reach.max(SLOPE));
    let mut bands: Vec<Band> = Vec::new();
    for (body, (faces, grown)) in bodies.iter().enumerate() {
        let widened = reach + grown.plan + ROUNDING;
        if widened < 0.0 {
            continue;
        }
        for face in *faces {
            let Some((from, to)) = within(face, widened) else {
                continue;
            };
            let (from, to) = (from.max(0.0), to.min(length));
            let top = face[0][2].max(face[1][2]).max(face[2][2]);
            if to - from <= ROUNDING || top + grown.up <= 0.0 {
                continue;
            }
            let flipped = face.map(|[x, y, z]| [x, y, -z]);
            let range = |x: f64| {
                let high = highest(face, x, widened);
                let low = highest(&flipped, x, widened);
                (low.map_or(top, |z| -z), high.unwrap_or(-top))
            };
            let level = (face[1][2] - face[0][2]).abs() <= ROUNDING
                && (face[2][2] - face[0][2]).abs() <= ROUNDING;
            let count = if level {
                1.0
            } else {
                ((to - from) / step).ceil().max(1.0)
            };
            let mut start = (from, range(from));
            let mut index = 1.0;
            while index <= count {
                let x = from + (to - from) * index / count;
                let end = (x, range(x));
                // Convex, so all along it spans at least what both ends do.
                let (low, high) = (start.1.0.max(end.1.0), start.1.1.min(end.1.1));
                let (low, high) = (low - grown.up, high + grown.up);
                if low <= high {
                    match bands.last_mut() {
                        Some(last)
                            if last.body == body
                                && start.0 > from
                                && (last.low - low).abs() <= ROUNDING
                                && (last.high - high).abs() <= ROUNDING =>
                        {
                            last.to = x;
                        }
                        _ => bands.push(Band {
                            from: start.0,
                            to: x,
                            body,
                            low,
                            high,
                        }),
                    }
                }
                start = end;
                index += 1.0;
            }
        }
    }
    bands
}

/// For each of `bodies`, the parts of a segment `length` long at which it
/// stands within `reach`, with how far it is closed from the walking level
/// up: across openings no wider than `opening`, the bodies closing them
/// together. A part a body is left out of is one it only stands above.
pub(super) fn closed(
    bodies: &[(&[[Local3; 3]], Grown)],
    length: f64,
    (reach, opening): (f64, f64),
    spacing: f64,
) -> Vec<Vec<(f64, f64, Closed)>> {
    let mut bands = bands(bodies, length, reach, spacing);
    let mut cuts: Vec<f64> = bands.iter().flat_map(|band| [band.from, band.to]).collect();
    cuts.sort_by(f64::total_cmp);
    bands.sort_by(|a, b| a.from.total_cmp(&b.from));
    cuts.dedup_by(|b, a| *b - *a <= ROUNDING);
    let mut found: Vec<Vec<(f64, f64, Closed)>> = vec![Vec::new(); bodies.len()];
    let mut waiting = bands.into_iter().peekable();
    let mut open: Vec<Band> = Vec::new();
    let mut tops: BTreeMap<usize, [f64; 2]> = BTreeMap::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        while let Some(band) = waiting.next_if(|band| band.from <= from + ROUNDING) {
            let at = open.partition_point(|other| other.low <= band.low);
            open.insert(at, band);
        }
        open.retain(|band| band.to >= to - ROUNDING);
        let mut height = 0.0_f64;
        // By their lower ends, so the first out of reach ends it.
        let reached = open
            .iter()
            .take_while(|band| {
                let near = band.low <= height + opening + ROUNDING;
                if near {
                    height = height.max(band.high);
                }
                near
            })
            .count();
        // The top of each body here within reach and above it.
        tops.clear();
        for (index, band) in open.iter().enumerate() {
            let [within, above] = tops.entry(band.body).or_insert([f64::NEG_INFINITY; 2]);
            let top = if index < reached { within } else { above };
            *top = top.max(band.high);
        }
        for (&body, &[closed, above]) in &tops {
            if closed == f64::NEG_INFINITY {
                continue;
            }
            let parts = &mut found[body];
            let how = if above <= closed {
                Closed::Whole
            } else {
                Closed::To(closed)
            };
            match parts.last_mut() {
                Some((_, end, last)) if from - *end <= ROUNDING && *last == how => *end = to,
                _ => parts.push((from, to, how)),
            }
        }
    }
    found
}

/// `spans` as far as a body is `closed` there.
pub(super) fn cut(spans: &[Span], closed: &[(f64, f64, Closed)]) -> Vec<Span> {
    let mut found = Vec::new();
    for span in spans {
        for (from, to, how) in closed {
            let (from, to) = (span.from.max(*from), span.to.min(*to));
            if to - from > ROUNDING {
                found.push(Span {
                    from,
                    to,
                    gap: span.gap,
                    top: match how {
                        Closed::Whole => span.top,
                        Closed::To(height) => span.top.min(*height),
                    },
                });
            }
        }
    }
    found
}

/// The places along `span` at which a landing's width is measured.
fn places(span: &Span, spacing: f64) -> impl Iterator<Item = f64> {
    let count = ((span.to - span.from) / spacing).ceil().clamp(1.0, WIDTHS);
    let (from, step) = (span.from, (span.to - span.from) / count);
    std::iter::successors(Some(0.5), |index| Some(index + 1.0))
        .take_while(move |index| *index < count)
        .map(move |index| from + step * index)
}

/// How wide the body is to stand on along `span`: the least, at places
/// `spacing` apart, by which its top runs on straight out from the edge,
/// from its point nearest the place.
pub(super) fn width(faces: &[[Local3; 3]], span: &Span, reach: f64, spacing: f64) -> f64 {
    places(span, spacing)
        .map(|x| {
            let nearest = if faces.iter().any(|face| height_at(face, x, 0.0).is_some()) {
                Some([x, 0.0])
            } else {
                nearest(faces, x, reach)
            };
            nearest.map_or(0.0, |[x, y]| run(faces, x, y))
        })
        .fold(f64::INFINITY, f64::min)
}

/// How wide the surface itself is beyond an opening, as [`width`].
pub(super) fn width_across(faces: &[[Local3; 3]], span: &Span, spacing: f64) -> f64 {
    places(span, spacing)
        .map(|x| {
            // From the far rim: the first the surface has beyond the edge.
            let rim = crossings(faces, x)
                .into_iter()
                .filter(|crossing| crossing.from > ROUNDING)
                .map(|crossing| crossing.from)
                .fold(f64::INFINITY, f64::min);
            if rim.is_finite() {
                run(faces, x, rim)
            } else {
                0.0
            }
        })
        .fold(f64::INFINITY, f64::min)
}

/// The plan point of the body nearest `(x, 0)`, moved just inside it.
fn nearest(faces: &[[Local3; 3]], x: f64, reach: f64) -> Option<[f64; 2]> {
    const INSIDE: f64 = 1.0e-4;
    let mut best: Option<(f64, [f64; 2])> = None;
    for face in faces {
        if doubled_area(face).abs() <= ROUNDING {
            continue;
        }
        for index in 0..3 {
            let (p, q) = (face[index], face[(index + 1) % 3]);
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            let squared = dx * dx + dy * dy;
            if squared <= 0.0 {
                continue;
            }
            let t = (((x - p[0]) * dx - p[1] * dy) / squared).clamp(0.0, 1.0);
            let at = [p[0] + t * dx, p[1] + t * dy];
            let gap = (at[0] - x).hypot(at[1]);
            if gap <= reach + ROUNDING && best.is_none_or(|(least, _)| gap < least) {
                let middle =
                    [0, 1].map(|axis| (face[0][axis] + face[1][axis] + face[2][axis]) / 3.0);
                let (mx, my) = (middle[0] - at[0], middle[1] - at[1]);
                let share = (INSIDE / mx.hypot(my)).min(1.0);
                best = Some((gap, [at[0] + mx * share, at[1] + my * share]));
            }
        }
    }
    best.map(|(_, at)| at)
}

/// A triangle on the line straight out from the edge at one place.
struct Crossing {
    from: f64,
    to: f64,
    /// Its heights at both ends.
    heights: [f64; 2],
}

impl Crossing {
    fn height(&self, y: f64) -> f64 {
        let [first, last] = self.heights;
        first + (last - first) * (y - self.from) / (self.to - self.from)
    }
}

fn crossings(faces: &[[Local3; 3]], x: f64) -> Vec<Crossing> {
    let mut found = Vec::new();
    for face in faces {
        let mut ends: Option<([f64; 2], [f64; 2])> = None;
        for index in 0..3 {
            let (p, q) = (face[index], face[(index + 1) % 3]);
            if (p[0] - x) * (q[0] - x) > 0.0 || (q[0] - p[0]).abs() <= 0.0 {
                continue;
            }
            let t = (x - p[0]) / (q[0] - p[0]);
            let at = [p[1] + t * (q[1] - p[1]), p[2] + t * (q[2] - p[2])];
            ends = Some(ends.map_or((at, at), |(low, high)| {
                (
                    if at[0] < low[0] { at } else { low },
                    if at[0] > high[0] { at } else { high },
                )
            }));
        }
        if let Some((low, high)) = ends
            && high[0] - low[0] > ROUNDING
        {
            found.push(Crossing {
                from: low[0],
                to: high[0],
                heights: [low[1], high[1]],
            });
        }
    }
    found
}

/// How far, beyond the edge, the body's top runs on straight out from
/// `(x, y)` before it ends or drops or rises by more than a [`STEP`].
fn run(faces: &[[Local3; 3]], x: f64, y: f64) -> f64 {
    let crossings = crossings(faces, x);
    let mut cuts: Vec<f64> = crossings
        .iter()
        .flat_map(|crossing| [crossing.from, crossing.to])
        .filter(|cut| *cut > y)
        .collect();
    cuts.sort_by(f64::total_cmp);
    let start = y.max(0.0);
    let (mut from, mut end) = (y, y);
    let mut before: Option<f64> = None;
    for to in cuts {
        if to - from <= ROUNDING {
            continue;
        }
        let top = |at: f64| {
            crossings
                .iter()
                .filter(|crossing| crossing.from <= from + ROUNDING && crossing.to >= to - ROUNDING)
                .map(|crossing| crossing.height(at))
                .reduce(f64::max)
        };
        let (Some(first), Some(last)) = (top(from), top(to)) else {
            break;
        };
        if before.is_some_and(|before| (first - before).abs() > STEP) {
            break;
        }
        before = Some(last);
        (from, end) = (to, to);
    }
    (end - start).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// The highest point of the triangle within `reach` of `(x, 0)`, by
    /// brute force over a fine grid of its points.
    fn sampled(face: &[Local3; 3], x: f64, reach: f64) -> Option<f64> {
        const FINE: u32 = 120;
        let mut top: Option<f64> = None;
        for i in 0..=FINE {
            for j in 0..=FINE - i {
                let (u, v) = (
                    f64::from(i) / f64::from(FINE),
                    f64::from(j) / f64::from(FINE),
                );
                let point = [0, 1, 2].map(|axis| {
                    face[0][axis] * (1.0 - u - v) + face[1][axis] * u + face[2][axis] * v
                });
                if (point[0] - x).hypot(point[1]) <= reach {
                    top = Some(top.map_or(point[2], |top: f64| top.max(point[2])));
                }
            }
        }
        top
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]

        /// A body is told exactly where a brute-force search finds it, never
        /// higher than it is, and at most a slope's step lower.
        #[test]
        fn spans_agree_with_brute_force(
            faces in proptest::collection::vec(
                [[-1.0..3.0, -1.0..1.0, -1.0..1.0], [-1.0..3.0, -1.0..1.0, -1.0..1.0],
                 [-1.0..3.0, -1.0..1.0, -1.0..1.0]].prop_map(|face: [[f64; 3]; 3]| face),
                1..4,
            ),
            reach in 0.05..0.5f64,
        ) {
            let found = spans(&faces, 2.0, reach);
            for index in 1..20 {
                let x = f64::from(index) / 10.0 + 0.003;
                let told = found.iter().find(|span| span.from <= x && x <= span.to);
                let near = faces.iter().map(|face| distance(face, x)).fold(f64::INFINITY, f64::min);
                // Grazing the reach is either.
                if (near - reach).abs() > 1.0e-6 {
                    prop_assert_eq!(told.is_some(), near < reach);
                }
                let exact = faces
                    .iter()
                    .filter_map(|face| highest(face, x, reach))
                    .reduce(f64::max);
                let grid = faces
                    .iter()
                    .filter_map(|face| sampled(face, x, reach))
                    .reduce(f64::max);
                if let (Some(exact), Some(grid)) = (exact, grid) {
                    prop_assert!(exact >= grid - 1.0e-9, "{} below {}", exact, grid);
                }
                if let (Some(told), Some(exact)) = (told, exact) {
                    prop_assert!(told.top <= exact + 1.0e-6, "{} above {}", told.top, exact);
                    prop_assert!(told.gap <= reach);
                }
            }
        }
    }
}
