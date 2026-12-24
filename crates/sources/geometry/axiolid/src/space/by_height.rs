//! A space's floor area by the clear height above it (#590).
//!
//! **What is measured.** A vertical line through a plan point of the space
//! meets the space's body in one stretch or several. The floor there is the
//! lowest point of the body, the clear height the length of the lowest
//! stretch: a part of the body above a dropped ceiling is another stretch and
//! does not count. Every plan point of the body has one height, so the areas
//! of bands that share out all heights add up to the body's footprint. A floor
//! in several levels, an inclined one, and a part of the body that overhangs
//! are measured by the lowest point at each place.
//!
//! **How.** The plan is divided by the shadows of the body's faces, by
//! straight cuts, into convex cells over each of which the same faces lie in
//! the same order ([`Division`]). A face looking down begins a stretch, one
//! looking up ends one; the running count of the two (the winding number of
//! the closed surface) tells the inside from the outside, also where shells of
//! one body overlap or touch. Over a cell the height is linear, so a limit of
//! the band cuts it along a straight line and the areas are those of convex
//! polygons.
//!
//! **What bounds the answer.** Every cell is counted as certain, possible or
//! out of the band, and what the computation cannot place is possible only:
//!
//! - *Rounding.* A cut lies within [`Division::off`] of the line meant, so it
//!   puts no more than that times its length on the wrong side; every cut adds
//!   it. Cells narrower than the rounding, and faces that are upright but for
//!   it, are possible only. Along a limit crossing an inclined ceiling, the
//!   strip within the rounding of the heights is possible only.
//! - *Coordinates at a limit.* A level ceiling whose height is within the
//!   rounding of a measured length ([`LENGTH`]) of a limit is at the limit,
//!   as a comparison reads it: 2 m computed as 1.9999999999 m are 2 m. Both
//!   bands meeting at the limit read it alike.
//! - *Slits.* Two faces nearer than [`SURFACE_ROUNDING`] touch, as every
//!   measurement here reads them: two items of a body stacked face on face are
//!   one stretch.
//! - *Tessellation.* A true body lies within the chord deviation `d` of its
//!   mesh: a point farther than `d` from the mesh's surface is inside the one
//!   where it is inside the other. Each face is therefore a layer: over every
//!   plan point within `d` of its shadow, the heights within `d` of the face.
//!   Between the layers inside and outside are known. The floor lies in the
//!   first layer with the inside above it, the ceiling in the next one with
//!   the outside above it, so the height is bounded by the nearest and the
//!   farthest points of the two. A layer that may hold both an end and a
//!   beginning of the body (an upright face, two parts touching) may also end
//!   the stretch or hold one of its own; in any other, one gentle face looking
//!   one way, the body is taken to begin or end once. Near an upright face the height is
//!   thus anything from nothing to the whole, and near the outline the point
//!   may lie outside the space: the bounds differ by about the outline's
//!   length times `2·d`, and by the strip of the ceiling within about `2·d` of
//!   a limit.
//!
//!   A deviation no larger than rounding ([`ROUNDED_WITHIN`]) moves the
//!   corners of a shape and nothing else, and is counted as rounding.
//!
//! **What is refused.** A body whose faces do not close (it has no inside),
//! one whose shells are wound against one another, and one whose division
//! passes [`CELLS`].

use axiolid_mesh::TriMesh;
use axioval_engine::comparison::SURFACE_ROUNDING;
use axioval_engine::rounding::LENGTH;
use axioval_engine::{HeightBand, SpaceError};

use crate::geometry::{ROUNDED_WITHIN, triangles};
use crate::shell::{balanced, welded_corners};

/// How many cells a floor is divided into before it is refused.
const CELLS: usize = 1_000_000;

/// The share of the plan box over which the winding may contradict itself
/// by rounding alone before the body is refused for it. It is possible only
/// in either case.
const CONTRADICTED: f64 = 1e-6;

const OPEN: &str = "the space's body is not closed, so it has no inside to measure a clear \
 height in";
const WOUND_AGAINST: &str = "parts of the space's body are wound against one another, so its \
 inside cannot be told from its outside";
const TOO_MANY: &str = "the space's body has too many faces to divide its floor by clear height";
const NO_FLOOR: &str = "the space's body has no plan area to measure a clear height over";

/// The `(certain, possible)` area of the floor of `mesh` above which the
/// clear height lies in `band`, the true body lying within `deviation` of it.
pub(super) fn measure(
    mesh: &TriMesh,
    deviation: f64,
    band: &HeightBand,
) -> Result<(f64, f64), SpaceError> {
    let corners = welded_corners(mesh).ok_or(SpaceError::Unavailable)?;
    if !balanced(&corners, 0..corners.len()) {
        return Err(SpaceError::Refused(OPEN));
    }
    let soup: Vec<[[f64; 3]; 3]> = triangles(mesh)
        .iter()
        .map(|triangle| triangle.map(|p| [p.x, p.y, p.z]))
        .collect();
    Division::of(&soup, deviation)?.areas(band)
}

/// A plan point about the body's own origin.
type P2 = [f64; 2];

/// `at + x·gx + y·gy`: a height over the plan, a difference of two, or the
/// signed distance from a line.
#[derive(Clone, Copy, Debug)]
struct Linear {
    at: f64,
    gx: f64,
    gy: f64,
}

impl Linear {
    fn level(at: f64) -> Self {
        Self {
            at,
            gx: 0.0,
            gy: 0.0,
        }
    }

    fn of(&self, [x, y]: P2) -> f64 {
        self.at + self.gx * x + self.gy * y
    }

    /// The height over the plan of the plane through three points, `twice`
    /// the area of their shadow.
    fn through(a: [f64; 3], b: [f64; 3], c: [f64; 3], twice: f64) -> Self {
        let from_a = |p: [f64; 3]| [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
        let (to_b, to_c) = (from_a(b), from_a(c));
        let gx = (to_b[2] * to_c[1] - to_c[2] * to_b[1]) / twice;
        let gy = (to_b[0] * to_c[2] - to_c[0] * to_b[2]) / twice;
        Self {
            at: a[2] - gx * a[0] - gy * a[1],
            gx,
            gy,
        }
    }

    fn steepness(&self) -> f64 {
        self.gx.hypot(self.gy)
    }

    fn plus(&self, by: f64) -> Self {
        Self {
            at: self.at + by,
            ..*self
        }
    }

    fn minus(&self, other: &Self) -> Self {
        Self {
            at: self.at - other.at,
            gx: self.gx - other.gx,
            gy: self.gy - other.gy,
        }
    }

    fn reversed(&self) -> Self {
        Self::level(0.0).minus(self)
    }

    /// The signed distance from the line through `a` and `b`, positive on
    /// its left. The same line the other way round is exactly the negative,
    /// so faces sharing an edge are cut apart at one line.
    fn left_of(a: P2, b: P2) -> Self {
        if a > b {
            return Self::left_of(b, a).reversed();
        }
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = dx.hypot(dy);
        let (nx, ny) = (-dy / length, dx / length);
        Self {
            at: -(nx * a[0] + ny * a[1]),
            gx: nx,
            gy: ny,
        }
    }
}

/// What a face does to a line going up through it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    /// It enters the body: a face looking down.
    Begins,
    /// It leaves it: a face looking up.
    Ends,
    /// Either, where the deviation may turn an upright face.
    Either,
}

/// A face as a layer over the plan: the heights between `low` and `high`
/// over `shadow`. Of a mesh that is the shape, `low` and `high` are one plane
/// and the shadow is the triangle's.
#[derive(Debug)]
struct Face {
    /// Counter-clockwise, as signed distances inside its edges.
    edges: Vec<Linear>,
    shadow: Vec<P2>,
    low: Linear,
    high: Linear,
    side: Side,
    /// The triangle's own edges, and +1 where it begins the body, -1 where it
    /// ends it; none of an exactly upright one, which no upward line crosses.
    own: Option<([Linear; 3], i32)>,
}

/// A convex cell of the plan.
struct Cell {
    outline: Vec<P2>,
    /// Faces whose shadow holds the whole cell.
    over: Vec<u32>,
    /// Faces whose shadow may hold part of it.
    partly: Vec<u32>,
}

/// A layer of faces that overlap one another over a whole cell, and the
/// winding just above it.
struct Layer {
    faces: Vec<u32>,
    above: i32,
}

/// The pairs of a ceiling and a floor face whose nearest or farthest points
/// bound the height.
#[derive(Default)]
struct Heights {
    /// Lower bounds of the height; none is zero.
    least: Vec<Linear>,
    /// Upper bounds of the height.
    most: Vec<Linear>,
    /// Whether the plan point surely lies in the space.
    certain: bool,
}

/// How a cell is read.
enum Reading {
    /// The heights over it.
    Of(Heights),
    /// The faces change order within it, along the line where this is zero,
    /// to within a height of the second.
    Cut(Linear, f64),
    /// Nothing tells: possible only.
    Unknown,
    /// The winding contradicts itself.
    Contradicted,
}

struct Division {
    faces: Vec<Face>,
    /// The deviation of a tessellation; zero for a mesh that is the shape.
    deviation: f64,
    /// How far the computation may move a plan point or a height.
    off: f64,
    /// The gap two faces touch within.
    contact: f64,
    /// The rounding a level height is judged within.
    level: f64,
    /// The plan box, and its diagonal.
    whole: Vec<P2>,
    across: f64,
    /// Possible only: shadows of faces upright but for rounding.
    upright: f64,
}

fn cross(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn length(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The area of a convex counter-clockwise polygon, about its first corner.
fn area(outline: &[P2]) -> f64 {
    (1..outline.len().saturating_sub(1))
        .map(|k| cross(outline[0], outline[k], outline[k + 1]))
        .sum::<f64>()
        .max(0.0)
        / 2.0
}

fn diameter(outline: &[P2]) -> f64 {
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for point in outline {
        for axis in 0..2 {
            low[axis] = low[axis].min(point[axis]);
            high[axis] = high[axis].max(point[axis]);
        }
    }
    length(low, high)
}

#[allow(clippy::cast_precision_loss)]
fn centre(outline: &[P2]) -> P2 {
    let n = outline.len() as f64;
    [0, 1].map(|axis| outline.iter().map(|p| p[axis]).sum::<f64>() / n)
}

/// The parts of `outline` where `by` is negative and where it is positive,
/// and the length of the cut between. A corner within `near` of zero is on
/// the cut. Both parts share the computed ends of it, so none of the area is
/// lost or counted twice.
fn cut(outline: &[P2], by: &Linear, near: f64) -> (Vec<P2>, Vec<P2>, f64) {
    let (mut below, mut above, mut ends) = (Vec::new(), Vec::new(), Vec::new());
    for (k, &a) in outline.iter().enumerate() {
        let b = outline[(k + 1) % outline.len()];
        let (at, next) = (by.of(a), by.of(b));
        if at.abs() <= near {
            below.push(a);
            above.push(a);
            ends.push(a);
            continue;
        }
        if at < 0.0 {
            below.push(a);
        } else {
            above.push(a);
        }
        if next.abs() > near && (at < 0.0) != (next < 0.0) {
            let t = at / (at - next);
            let point = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
            below.push(point);
            above.push(point);
            ends.push(point);
        }
    }
    let run = ends
        .iter()
        .flat_map(|a| ends.iter().map(|b| length(*a, *b)))
        .fold(0.0, f64::max);
    (below, above, run)
}

impl Division {
    fn of(soup: &[[[f64; 3]; 3]], deviation: f64) -> Result<Self, SpaceError> {
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut largest = 0.0_f64;
        for point in soup.iter().flatten() {
            for axis in 0..3 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
                largest = largest.max(point[axis].abs());
            }
        }
        // Coordinates about a corner of the body: the differences are the
        // body's size, so what is computed of them does not depend on where it
        // stands but for the rounding of the coordinates themselves.
        let local: Vec<[[f64; 3]; 3]> = soup
            .iter()
            .map(|t| t.map(|p| [p[0] - low[0], p[1] - low[1], p[2] - low[2]]))
            .collect();
        let size = [0, 1, 2].map(|axis| high[axis] - low[axis]);
        let across = size[0].hypot(size[1]);
        let rounded = deviation <= ROUNDED_WITHIN;
        let moved = if rounded { deviation } else { 0.0 };
        let deviation = if rounded { 0.0 } else { deviation };
        let off = 16.0 * f64::EPSILON * (largest + across + size[2]) + moved;
        let grow = deviation + off;
        let whole = vec![
            [-grow, -grow],
            [size[0] + grow, -grow],
            [size[0] + grow, size[1] + grow],
            [-grow, size[1] + grow],
        ];
        // Six times the enclosed volume: a body wound inside out is turned.
        let volume: f64 = local
            .iter()
            .map(|[a, b, c]| {
                let plan = |p: &[f64; 3]| [p[0], p[1]];
                cross(plan(a), plan(b), plan(c)) * (a[2] + b[2] + c[2])
            })
            .sum();
        let mut division = Self {
            faces: Vec::with_capacity(local.len()),
            deviation,
            off,
            contact: SURFACE_ROUNDING + 2.0 * moved,
            level: LENGTH + 2.0 * moved,
            whole,
            across,
            upright: 0.0,
        };
        for triangle in &local {
            division.add(triangle, volume < 0.0);
        }
        if division.faces.is_empty() {
            return Err(SpaceError::Refused(NO_FLOOR));
        }
        Ok(division)
    }

    /// Adds a triangle's layer.
    fn add(&mut self, triangle: &[[f64; 3]; 3], turned: bool) {
        let [mut a, mut b, c] = *triangle;
        let plan = |p: [f64; 3]| [p[0], p[1]];
        let mut twice = cross(plan(a), plan(b), plan(c));
        // Looking up is counter-clockwise from above, and ends the body.
        let ends = (twice > 0.0) != turned;
        if twice < 0.0 {
            std::mem::swap(&mut a, &mut b);
            twice = -twice;
        }
        let corners = [plan(a), plan(b), plan(c)];
        let longest = (0..3)
            .max_by(|i, j| {
                let of = |k: usize| length(corners[k], corners[(k + 1) % 3]);
                of(*i).total_cmp(&of(*j))
            })
            .unwrap_or(0);
        let run = length(corners[longest], corners[(longest + 1) % 3]);
        let width = if run > 0.0 { twice / run } else { 0.0 };
        let upright = width <= SURFACE_ROUNDING.max(4.0 * self.off);
        if self.deviation == 0.0 && upright {
            // Its shadow is a strip no wider than rounding, over which the
            // faces beside it need not meet.
            self.upright += (run + 2.0 * self.off) * (width + 2.0 * self.off);
            return;
        }
        let edge = |k: usize| Linear::left_of(corners[k], corners[(k + 1) % 3]);
        let own = (width > 0.0).then(|| ([0, 1, 2].map(edge), if ends { -1 } else { 1 }));
        let plane = Linear::through(a, b, c, twice);
        let side = if ends { Side::Ends } else { Side::Begins };
        if self.deviation == 0.0 {
            self.faces.push(Face {
                edges: [0, 1, 2].map(edge).to_vec(),
                shadow: corners.to_vec(),
                low: plane,
                high: plane,
                side,
                own,
            });
            return;
        }
        // Within the deviation of the triangle: in plan, within it of the
        // shadow, a box along its longest side cut by its other sides moved
        // out; in height, at a plan offset `u` and a height `v` from a point
        // of the plane with `u² + v² <= d²`, no farther than
        // `d·sqrt(1 + g²)` from the plane of gradient `g`, nor than `d` from
        // the triangle's lowest and highest points.
        let d = self.deviation + self.off;
        let (lowest, highest) = (a[2].min(b[2]).min(c[2]), a[2].max(b[2]).max(c[2]));
        let slope = plane.steepness();
        let by = d * slope.hypot(1.0);
        // A face steeper than half a right angle may stand for one that turns
        // upright and back within the deviation.
        let side = if upright || slope > 1.0 {
            Side::Either
        } else {
            side
        };
        let (low, high) = if upright || !by.is_finite() || 2.0 * by >= highest - lowest + 2.0 * d {
            (Linear::level(lowest - d), Linear::level(highest + d))
        } else {
            (plane.plus(-by), plane.plus(by))
        };
        let (from, to) = (corners[longest], corners[(longest + 1) % 3]);
        let along = if run > 0.0 {
            [(to[0] - from[0]) / run, (to[1] - from[1]) / run]
        } else {
            [1.0, 0.0]
        };
        let at = |s: f64, t: f64| {
            [
                from[0] + s * along[0] - t * along[1],
                from[1] + s * along[1] + t * along[0],
            ]
        };
        let mut shadow = vec![
            at(-d, -d),
            at(run + d, -d),
            at(run + d, width + d),
            at(-d, width + d),
        ];
        if width > d {
            for k in [(longest + 1) % 3, (longest + 2) % 3] {
                let moved = edge(k).plus(d);
                if shadow.iter().any(|p| moved.of(*p) < -self.off) {
                    shadow = cut(&shadow, &moved, self.off).1;
                }
            }
        }
        let edges = (0..shadow.len())
            .filter(|k| length(shadow[*k], shadow[(k + 1) % shadow.len()]) > self.off)
            .map(|k| Linear::left_of(shadow[k], shadow[(k + 1) % shadow.len()]))
            .collect();
        self.faces.push(Face {
            edges,
            shadow,
            low,
            high,
            side,
            own,
        });
    }

    fn face(&self, index: u32) -> &Face {
        &self.faces[index as usize]
    }

    /// The certain and the possible area of the floor in `band`.
    #[allow(clippy::cast_possible_truncation)]
    fn areas(&self, band: &HeightBand) -> Result<(f64, f64), SpaceError> {
        let mut cells = vec![Cell {
            outline: self.whole.clone(),
            over: Vec::new(),
            partly: (0..self.faces.len() as u32).collect(),
        }];
        // Certain, possible, on the wrong side of a cut at most, and where
        // the winding contradicts itself.
        let (mut certain, mut possible) = (0.0, 0.0);
        let mut astray = self.upright;
        let mut contradicted = 0.0;
        let mut taken = 0;
        while let Some(mut cell) = cells.pop() {
            taken += 1;
            if taken > CELLS {
                return Err(SpaceError::Refused(TOO_MANY));
            }
            let size = area(&cell.outline);
            let long = diameter(&cell.outline);
            if size <= 0.0 {
                continue;
            }
            let split = self.settle(&mut cell);
            if cell.over.is_empty() && cell.partly.is_empty() {
                continue;
            }
            // Narrower than rounding, or, of a tessellation, smaller than
            // what may be anywhere within it.
            if size <= 8.0 * self.off * long || long <= self.deviation {
                possible += size;
                continue;
            }
            let (line, within) = if let Some(line) = split {
                (line, 0.0)
            } else {
                match self.read(&cell) {
                    Reading::Of(heights) => {
                        let (sure, open) = self.count(&cell.outline, &heights, band, &mut astray);
                        certain += sure;
                        possible += open;
                        continue;
                    }
                    Reading::Unknown => {
                        possible += size;
                        continue;
                    }
                    Reading::Contradicted => {
                        possible += size;
                        contradicted += size;
                        continue;
                    }
                    Reading::Cut(line, within) => (line, within),
                }
            };
            let (below, above, run) = cut(&cell.outline, &line, self.noise(&line));
            astray += (run * (self.astray(&line) + within / line.steepness())).min(size);
            for outline in [below, above] {
                if outline.len() > 2 {
                    cells.push(Cell {
                        outline,
                        over: cell.over.clone(),
                        partly: cell.partly.clone(),
                    });
                }
            }
        }
        if contradicted > CONTRADICTED * area(&self.whole) {
            return Err(SpaceError::Refused(WOUND_AGAINST));
        }
        // What the sums themselves round.
        astray += 1e-13 * area(&self.whole);
        Ok(((certain - astray).max(0.0), possible + astray))
    }

    /// How far the rounding of plan points and heights may move a value of
    /// `line`: nearer to zero than this, a corner is on it.
    fn noise(&self, line: &Linear) -> f64 {
        self.off * (1.0 + line.steepness())
    }

    /// How far off the line meant a cut along it may lie. Every edge of a
    /// cell is part of a cut, and a line running within the rounding of an
    /// edge is not cut again, so the strip counts on both sides and more.
    fn astray(&self, line: &Linear) -> f64 {
        8.0 * self.off * (1.0 + 1.0 / line.steepness())
    }

    /// Sorts the faces of `cell` whose shadows hold it whole from those apart
    /// from it, and the line to cut it at where a shadow's edge crosses it.
    fn settle(&self, cell: &mut Cell) -> Option<Linear> {
        let mut crossing: Vec<(u32, Linear)> = Vec::new();
        let outline = &cell.outline;
        let sides: Vec<Linear> = (0..outline.len())
            .filter(|k| length(outline[*k], outline[(k + 1) % outline.len()]) > self.off)
            .map(|k| Linear::left_of(outline[k], outline[(k + 1) % outline.len()]))
            .collect();
        let near = 2.0 * self.off;
        for index in std::mem::take(&mut cell.partly) {
            let face = self.face(index);
            let mut line = None;
            let mut apart = false;
            for edge in &face.edges {
                let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
                for point in outline {
                    let at = edge.of(*point);
                    low = low.min(at);
                    high = high.max(at);
                }
                if high <= near {
                    apart = true;
                    break;
                }
                if low < -near {
                    line = Some(*edge);
                }
            }
            let apart = apart
                || sides
                    .iter()
                    .any(|side| face.shadow.iter().all(|point| side.of(*point) <= near));
            match line {
                _ if apart => {}
                Some(line) => crossing.push((index, line)),
                None => cell.over.push(index),
            }
        }
        let line = crossing.get(crossing.len() / 2).map(|(_, line)| *line);
        cell.partly = crossing.into_iter().map(|(index, _)| index).collect();
        line
    }

    /// The heights over a cell every face over which holds it whole.
    fn read(&self, cell: &Cell) -> Reading {
        let middle = centre(&cell.outline);
        let mut faces = cell.over.clone();
        faces.sort_by(|a, b| {
            let of = |k: &u32| self.face(*k).low.of(middle);
            of(a).total_cmp(&of(b)).then(a.cmp(b))
        });
        // Faces whose layers overlap at the middle, or touch, are one layer.
        let mut layers: Vec<Vec<u32>> = Vec::new();
        let mut top = (f64::NEG_INFINITY, 0_u32);
        let crosses = |gap: &Linear| {
            let noise = self.noise(gap);
            let (mut under, mut over) = (false, false);
            for point in &cell.outline {
                let at = gap.of(*point);
                under |= at < -noise;
                over |= at > noise;
            }
            under && over
        };
        // The gap between the top of one face and the bottom of another,
        // less what still touches.
        let gap = |below: u32, above: u32| {
            self.face(above)
                .low
                .minus(&self.face(below).high)
                .plus(-self.contact)
        };
        for index in faces {
            let face = self.face(index);
            if let Some(layer) = layers.last_mut()
                && gap(top.1, index).of(middle) <= 0.0
            {
                // They have to overlap over the whole cell, whichever is
                // the upper one elsewhere.
                for between in [gap(top.1, index), gap(index, top.1)] {
                    if crosses(&between) {
                        return self.at(between);
                    }
                }
                layer.push(index);
            } else {
                layers.push(vec![index]);
            }
            let high = face.high.of(middle);
            if high > top.0 {
                top = (high, index);
            }
        }
        // And every layer has to stay below the next over the whole cell.
        for (k, layer) in layers.iter().enumerate() {
            for next in &layers[k + 1..] {
                for below in layer {
                    for above in next {
                        let between = gap(*below, *above);
                        if crosses(&between) {
                            return self.at(between);
                        }
                    }
                }
            }
        }
        match self.wound(&cell.outline, layers) {
            Ok(layers) => Reading::Of(self.heights(&layers)),
            Err(reading) => reading,
        }
    }

    /// A cut where two faces begin to touch. Of a mesh that is the shape the
    /// line of touching is known only to within the gap that still touches; a
    /// tessellation's layers bound the body on either side of it.
    fn at(&self, between: Linear) -> Reading {
        let within = if self.deviation > 0.0 {
            0.0
        } else {
            self.contact
        };
        Reading::Cut(between, within)
    }

    /// The winding above every layer, taken at a point of the cell clear of
    /// every edge: it is the same all over it.
    fn wound(&self, outline: &[P2], layers: Vec<Vec<u32>>) -> Result<Vec<Layer>, Reading> {
        let middle = centre(outline);
        let towards = |share: f64| {
            outline
                .iter()
                .map(move |p| [0, 1].map(|axis| middle[axis] + share * (p[axis] - middle[axis])))
        };
        let crossed = |face: &Face, point: P2| -> Option<i32> {
            let Some((edges, by)) = &face.own else {
                return Some(0);
            };
            if self.deviation == 0.0 {
                return Some(*by);
            }
            let least = edges
                .iter()
                .map(|edge| edge.of(point))
                .fold(f64::INFINITY, f64::min);
            (least.abs() > 4.0 * self.off).then_some(if least > 0.0 { *by } else { 0 })
        };
        for point in std::iter::once(middle)
            .chain(towards(0.5))
            .chain(towards(0.2))
        {
            let steps: Option<Vec<i32>> = layers
                .iter()
                .map(|layer| {
                    layer
                        .iter()
                        .map(|index| crossed(self.face(*index), point))
                        .sum()
                })
                .collect();
            let Some(steps) = steps else { continue };
            let mut winding = 0;
            let mut wound = Vec::with_capacity(layers.len());
            for (faces, step) in layers.into_iter().zip(steps) {
                winding += step;
                if winding < 0 {
                    return Err(Reading::Contradicted);
                }
                wound.push(Layer {
                    faces,
                    above: winding,
                });
            }
            return if winding == 0 {
                Ok(wound)
            } else {
                Err(Reading::Contradicted)
            };
        }
        Err(Reading::Unknown)
    }

    /// The bounds of the height over a cell with these `layers`.
    fn heights(&self, layers: &[Layer]) -> Heights {
        let shape = self.deviation == 0.0;
        let nearest = |ceiling: &Layer, floor: &Layer| self.spans(ceiling, floor, false);
        let farthest = |ceiling: &Layer, floor: &Layer| self.spans(ceiling, floor, true);
        let mut heights = Heights {
            certain: shape || layers.iter().any(|layer| layer.above > 0),
            ..Heights::default()
        };
        let mut floor: Option<&Layer> = None;
        // Whether the height may be nothing, and whether the least is found.
        let (mut nothing, mut ended) = (false, false);
        let mut thin = Vec::new();
        let mut below = 0;
        for layer in layers {
            let sides = |side: Side| {
                layer
                    .faces
                    .iter()
                    .any(|index| [side, Side::Either].contains(&self.face(*index).side))
            };
            let both = sides(Side::Begins) && sides(Side::Ends);
            match (below > 0, layer.above > 0) {
                (false, true) => {
                    floor = Some(layer);
                    nothing |= both && !shape;
                }
                (true, false) => {
                    if let Some(floor) = floor {
                        if !ended {
                            heights.least = nearest(layer, floor);
                        }
                        heights.most = farthest(layer, floor);
                    }
                    break;
                }
                (true, true) => {
                    // Parts of a shape that touch are one; of a tessellation
                    // they may part.
                    if let Some(floor) = floor
                        && both
                        && !shape
                        && !ended
                    {
                        heights.least = nearest(layer, floor);
                        ended = true;
                    }
                }
                (false, false) => {
                    // No more than the layer, if anything at all.
                    thin.extend(farthest(layer, layer));
                    nothing |= !shape;
                }
            }
            below = layer.above;
        }
        if floor.is_none() || !shape {
            heights.most.append(&mut thin);
        }
        if floor.is_none() || nothing {
            heights.least.clear();
        }
        heights
    }

    /// The heights between every face of `ceiling` and of `floor`: between
    /// their farthest points, or their nearest.
    fn spans(&self, ceiling: &Layer, floor: &Layer, farthest: bool) -> Vec<Linear> {
        let mut spans = Vec::with_capacity(ceiling.faces.len() * floor.faces.len());
        for up in &ceiling.faces {
            for down in &floor.faces {
                let (up, down) = (self.face(*up), self.face(*down));
                spans.push(if farthest {
                    up.high.minus(&down.low)
                } else {
                    up.low.minus(&down.high)
                });
            }
        }
        spans
    }

    /// The certain and the possible area of a cell with these heights.
    fn count(
        &self,
        outline: &[P2],
        heights: &Heights,
        band: &HeightBand,
        astray: &mut f64,
    ) -> (f64, f64) {
        let size = area(outline);
        let from = band.from_metres().filter(|from| *from > 0.0);
        let to = band.to_metres();
        // Surely at least a limit: every lower bound is; without one the
        // height may be nothing. Surely below it: every upper bound is.
        let mut reaching = |outline: &[P2], limit: f64| {
            if heights.least.is_empty() {
                return Vec::new();
            }
            self.kept(outline, &heights.least, limit, true, astray)
        };
        let from_up = from.map(|from| reaching(outline, from));
        let past = to.map_or(0.0, |to| area(&reaching(outline, to)));
        let short = from.map_or(0.0, |from| {
            area(&self.kept(outline, &heights.most, from, false, astray))
        });
        let possible = (size - past - short).max(0.0);
        if !heights.certain {
            return (0.0, possible);
        }
        let mut sure = from_up.unwrap_or_else(|| outline.to_vec());
        if let Some(to) = to {
            sure = self.kept(&sure, &heights.most, to, false, astray);
        }
        (area(&sure).min(possible), possible)
    }

    /// The part of `outline` over which every one of `spans` surely reaches
    /// `limit`, or surely stays below it.
    fn kept(
        &self,
        outline: &[P2],
        spans: &[Linear],
        limit: f64,
        reaches: bool,
        astray: &mut f64,
    ) -> Vec<P2> {
        let mut kept = outline.to_vec();
        for span in spans {
            if kept.len() < 3 {
                return Vec::new();
            }
            let beyond = span.plus(-limit);
            if self.deviation == 0.0 && span.steepness() * self.across <= self.level {
                // One height, at the limit where it is within rounding of it.
                if (beyond.of(centre(&kept)) >= -self.level) != reaches {
                    return Vec::new();
                }
                continue;
            }
            let strip = 16.0 * self.noise(span);
            let inside = if reaches {
                beyond.plus(-strip)
            } else {
                beyond.reversed().plus(-strip)
            };
            let of = kept.iter().map(|point| inside.of(*point));
            if of.clone().all(|at| at >= 0.0) {
                continue;
            }
            if of.fold(f64::NEG_INFINITY, f64::max) <= 0.0 {
                return Vec::new();
            }
            let (_, above, run) = cut(&kept, &inside, 0.0);
            // The strip holds the rounding of the heights.
            *astray += 8.0 * self.off * run;
            kept = above;
        }
        kept
    }
}
