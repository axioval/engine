//! An upper end of how deep two bodies reach into one another (#572).
//!
//! The depth of a pair is the greatest distance of a point both bodies share
//! from the surface of the body it reaches into. The points tried witness it
//! from below ([`super::deepest_inside`]); nothing deeper than a limit is
//! proven here, in two steps:
//!
//! - **Ranges** ([`range_bound`]). A shared point lies, along any direction,
//!   where the ranges of both whole bodies overlap, `from..to`. Walking from it
//!   along the direction leaves a body no later than at the body's own end, so
//!   its surface is no farther than `to - low` one way and `high - from` the
//!   other. The overlap's own thickness bounds nothing: a plate standing
//!   through a wall shares a region as thin as itself, deep in the wall.
//! - **Faces** ([`prove`]). Everything within the limit of one face, straight
//!   above or below it, is within the limit of the surface. Those prisms, cut
//!   to the faces themselves, are taken out of the region the ranges leave. A
//!   piece left over that holds nothing of the first body shares nothing; a
//!   point of it that is in both and farther than the limit from every face is
//!   a depth the points tried missed. A piece that is neither is halved, up to
//!   a budget, past which the pair stays open.
//!
//! A face that may lie inside another item of its own body is no surface of
//! the body: it takes nothing out. Nor is one a micrometre or less from the
//! next item: such a gap is how items are placed, not a way out of the body.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use axiolid_core::Point3;
use axioval_engine::{Bounds3, ProximityError};

use super::zero_area::Winding;
use super::{Body, along, surface_distance, vertices};
use crate::geometry::Triangle;

/// How far beyond the limit a prism reaches, and how thin a piece is left:
/// within the rounding the depth is judged by.
const SLACK: f64 = 1e-9;

/// Corners nearer a cutting plane lie on it.
const ON_PLANE: f64 = 1e-12;

/// How far from its rim, and how high above it, a face is shown to be free
/// of its body's other items. A point over the rim is no farther than this
/// aside from the part shown, which moves a distance of 10 mm by 0.05 nm.
const RIM: f64 = 1e-6;

/// The most cells tried against a face, for one pair and one body reached
/// into.
const STEPS: usize = 60_000;

/// The most parts a face is cut into where other items cover it.
const PARTS: usize = 256;

/// The most directions the ranges are read along, per body.
const DIRECTIONS: usize = 12;

/// A direction, and from where to where along it both bodies may lie.
pub(super) type Range = ([f64; 3], f64, f64);

/// What the faces show of a limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Proof {
    /// No shared point lies deeper.
    Within,
    /// This point of both lies as deep as `leaving`, the nearest point of the
    /// surface, is from it.
    Deeper { point: Point3, leaving: Point3 },
    /// Neither was shown.
    Open,
}

/// The directions a pair's ranges are read along: the axes, and the normals
/// of each body's greatest faces.
fn directions(subject: &Body<'_>, counterpart: &Body<'_>) -> Vec<[f64; 3]> {
    let mut directions = super::AXES.to_vec();
    for body in [subject, counterpart] {
        for normal in body.normals(DIRECTIONS) {
            if directions.iter().all(|known| !parallel(known, normal)) {
                directions.push(*normal);
            }
        }
    }
    directions
}

fn parallel(a: &[f64; 3], b: &[f64; 3]) -> bool {
    (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).abs() > 1.0 - 1e-12
}

/// The normals of a body's faces, those with the greatest area first, no more
/// than `most`.
pub(super) fn face_normals(triangles: &[Triangle], most: usize) -> Vec<[f64; 3]> {
    let mut found: Vec<(f64, [f64; 3])> = Vec::new();
    for [a, b, c] in triangles {
        let across = (*b - *a).cross(*c - *a);
        let twice = across.length();
        if twice <= 0.0 {
            continue;
        }
        let normal = (across / twice).to_array();
        // A curved body has a normal per facet; its first ones do.
        let room = found.len() < 4 * most;
        match found.iter_mut().find(|(_, known)| parallel(known, &normal)) {
            Some((area, _)) => *area += twice,
            None if room => found.push((twice, normal)),
            None => {}
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(most);
    found.into_iter().map(|(_, normal)| normal).collect()
}

/// The upper ends of how deep a shared point lies in the subject and in the
/// counterpart, from the bodies' ranges, each widened by its deviation, and
/// the region they leave. Reads the directions one after the other, and stops
/// where both ends that matter are within `limit`.
pub(super) fn range_bound(
    (subject, counterpart): (&Body<'_>, &Body<'_>),
    deviations: (f64, f64),
    limit: f64,
) -> ([f64; 2], Vec<Range>) {
    // Only a closed body has an inside to reach into.
    let end = |solid: bool| if solid { f64::INFINITY } else { 0.0 };
    let mut into = [end(subject.solid), end(counterpart.solid)];
    let directions = directions(subject, counterpart);
    let mut region = Vec::with_capacity(directions.len());
    for direction in directions {
        let ranges = [
            range(subject, direction, deviations.0),
            range(counterpart, direction, deviations.1),
        ];
        let from = ranges[0].0.max(ranges[1].0);
        let to = ranges[0].1.min(ranges[1].1);
        for (into, (low, high)) in into.iter_mut().zip(ranges) {
            *into = into.min((to - low).min(high - from).max(0.0));
        }
        region.push((direction, from, to));
        // The region needs the three axes.
        if region.len() >= 3 && into[0].max(into[1]) <= limit {
            break;
        }
    }
    (into, region)
}

/// [`super::body_range`] over the body's distinct corners.
fn range(body: &Body<'_>, direction: [f64; 3], deviation: f64) -> (f64, f64) {
    let (mut least, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
    for corner in vertices(body) {
        let (position, rounding) = along(*corner, direction);
        least = least.min(position - rounding);
        most = most.max(position + rounding);
    }
    (least - deviation, most + deviation)
}

/// A convex cell: its faces' outlines, each with the half-space behind it.
#[derive(Clone)]
struct Cell {
    faces: Vec<(Vec<Point3>, Point3, f64)>,
}

impl Cell {
    fn of_box(min: [f64; 3], max: [f64; 3]) -> Self {
        let p = |x: usize, y: usize, z: usize| {
            let at = |axis: usize, high: usize| if high == 1 { max[axis] } else { min[axis] };
            Point3::new(at(0, x), at(1, y), at(2, z))
        };
        let face = |ring: [Point3; 4], normal: Point3| {
            let offset = normal.dot(ring[0]);
            (ring.to_vec(), normal, offset)
        };
        Self {
            faces: vec![
                face([p(0, 0, 0), p(0, 1, 0), p(0, 1, 1), p(0, 0, 1)], -Point3::X),
                face([p(1, 0, 0), p(1, 0, 1), p(1, 1, 1), p(1, 1, 0)], Point3::X),
                face([p(0, 0, 0), p(0, 0, 1), p(1, 0, 1), p(1, 0, 0)], -Point3::Y),
                face([p(0, 1, 0), p(1, 1, 0), p(1, 1, 1), p(0, 1, 1)], Point3::Y),
                face([p(0, 0, 0), p(1, 0, 0), p(1, 1, 0), p(0, 1, 0)], -Point3::Z),
                face([p(0, 0, 1), p(0, 1, 1), p(1, 1, 1), p(1, 0, 1)], Point3::Z),
            ],
        }
    }

    fn corners(&self) -> impl Iterator<Item = Point3> + '_ {
        self.faces
            .iter()
            .flat_map(|(ring, ..)| ring.iter().copied())
    }

    fn bounds(&self) -> (Point3, Point3) {
        extent(self.corners())
    }

    fn middle(&self) -> Point3 {
        let (sum, count) = self
            .corners()
            .fold((Point3::ZERO, 0.0), |(sum, count), corner| {
                (sum + corner, count + 1.0)
            });
        sum / count
    }

    /// The parts of the cell behind and before `normal · x = offset`.
    fn split(self, normal: Point3, offset: f64) -> (Option<Self>, Option<Self>) {
        let side = |point: Point3| normal.dot(point) - offset;
        let (mut behind, mut before) = (false, false);
        for corner in self.corners() {
            let at = side(corner);
            behind |= at < -ON_PLANE;
            before |= at > ON_PLANE;
        }
        match (behind, before) {
            (_, false) => return (Some(self), None),
            (false, true) => return (None, Some(self)),
            (true, true) => {}
        }
        let mut parts = [Vec::new(), Vec::new()];
        let mut cut: Vec<Point3> = Vec::new();
        for (ring, face_normal, face_offset) in self.faces {
            let mut rings = [Vec::new(), Vec::new()];
            for (index, &here) in ring.iter().enumerate() {
                let next = ring[(index + 1) % ring.len()];
                let (a, b) = (side(here), side(next));
                if a <= ON_PLANE {
                    rings[0].push(here);
                }
                if a >= -ON_PLANE {
                    rings[1].push(here);
                }
                if a.abs() <= ON_PLANE {
                    cut.push(here);
                } else if (a < -ON_PLANE && b > ON_PLANE) || (a > ON_PLANE && b < -ON_PLANE) {
                    let point = here + (next - here) * (a / (a - b));
                    rings[0].push(point);
                    rings[1].push(point);
                    cut.push(point);
                }
            }
            for (part, ring) in parts.iter_mut().zip(rings) {
                if ring.len() >= 3 {
                    part.push((ring, face_normal, face_offset));
                }
            }
        }
        let [mut behind, mut before] = parts;
        if let Some(ring) = around(&cut, normal) {
            before.push((ring.iter().rev().copied().collect(), -normal, -offset));
            behind.push((ring, normal, offset));
        }
        let cell = |faces: Vec<_>| (faces.len() >= 4).then_some(Self { faces });
        (cell(behind), cell(before))
    }

    /// Whether `point` lies within the cell, off its faces.
    fn holds(&self, point: Point3) -> bool {
        self.faces
            .iter()
            .all(|(_, normal, offset)| normal.dot(point) < offset - ON_PLANE)
    }

    /// The part of a flat convex ring within the cell.
    fn clip(&self, ring: &[Point3]) -> Vec<Point3> {
        let mut ring = ring.to_vec();
        for (_, normal, offset) in &self.faces {
            ring = kept(&ring, *normal, *offset);
            if ring.is_empty() {
                break;
            }
        }
        ring
    }
}

/// The part of a flat convex ring where `normal · x <= offset`.
fn kept(ring: &[Point3], normal: Point3, offset: f64) -> Vec<Point3> {
    let side = |point: Point3| normal.dot(point) - offset;
    let mut kept = Vec::with_capacity(ring.len() + 1);
    for (index, &here) in ring.iter().enumerate() {
        let next = ring[(index + 1) % ring.len()];
        let (a, b) = (side(here), side(next));
        if a <= 0.0 {
            kept.push(here);
        }
        if (a < 0.0 && b > 0.0) || (a > 0.0 && b < 0.0) {
            kept.push(here + (next - here) * (a / (a - b)));
        }
    }
    kept
}

/// The middle of a ring's corners; `None` for none.
fn middle_of(ring: &[Point3]) -> Option<Point3> {
    #[allow(clippy::cast_precision_loss)]
    (!ring.is_empty()).then(|| ring.iter().copied().sum::<Point3>() / ring.len() as f64)
}

/// Points of one plane in order about their middle; `None` where they span no
/// area.
fn around(points: &[Point3], normal: Point3) -> Option<Vec<Point3>> {
    let mut distinct: Vec<Point3> = Vec::new();
    for point in points {
        if distinct
            .iter()
            .all(|known| known.distance(*point) > ON_PLANE)
        {
            distinct.push(*point);
        }
    }
    if distinct.len() < 3 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let middle = distinct.iter().copied().sum::<Point3>() / distinct.len() as f64;
    let along = distinct
        .iter()
        .map(|point| *point - middle)
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?
        .normalize();
    let across = normal.cross(along);
    distinct.sort_by(|a, b| {
        let angle = |point: &Point3| {
            let from = *point - middle;
            from.dot(across).atan2(from.dot(along))
        };
        angle(a).total_cmp(&angle(b))
    });
    Some(distinct)
}

/// One face of the body reached into, or a convex part of it: its outline, its
/// unit normal and its edges' normals within its plane, pointing out.
struct Face {
    ring: Vec<Point3>,
    normal: Point3,
    edges: Vec<Point3>,
    area: f64,
    extent: (Point3, Point3),
    shown: Shown,
}

/// What a face is shown to be of a body of several items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    /// All of it is surface of the body: one side of it is free.
    Outer,
    /// The body lies on both sides of all of it.
    Inner,
    /// Neither, or some of each.
    Unknown,
}

impl Face {
    /// The face of outline `ring`, about `normal`; `None` without area.
    fn of(ring: Vec<Point3>, normal: Point3) -> Option<Self> {
        let first = *ring.first()?;
        let area = ring
            .windows(2)
            .map(|pair| (pair[0] - first).cross(pair[1] - first).dot(normal))
            .sum::<f64>()
            .abs();
        if area <= 0.0 {
            return None;
        }
        let edges = (0..ring.len())
            .map(|at| {
                (ring[(at + 1) % ring.len()] - ring[at])
                    .cross(normal)
                    .normalize_or_zero()
            })
            .collect();
        Some(Self {
            extent: extent(ring.iter().copied()),
            ring,
            normal,
            edges,
            area,
            shown: Shown::Unknown,
        })
    }

    fn triangle([a, b, c]: Triangle) -> Option<Self> {
        let normal = (b - a).cross(c - a).try_normalize()?;
        Self::of(vec![a, b, c], normal)
    }

    /// The planes of the prism over the face from `from` below it to `to`
    /// above, `inset` within its rim.
    fn prism(&self, from: f64, to: f64, inset: f64) -> impl Iterator<Item = (Point3, f64)> + '_ {
        let at = self.normal.dot(self.ring[0]);
        [(self.normal, at + to), (-self.normal, from - at)]
            .into_iter()
            .chain(
                self.edges
                    .iter()
                    .zip(&self.ring)
                    .map(move |(edge, at)| (*edge, edge.dot(*at) - inset)),
            )
    }

    /// The part of a flat convex ring straight above or below the face, off its
    /// rim and no farther than [`RIM`] from it.
    fn above(&self, ring: &[Point3]) -> Vec<Point3> {
        let mut part = ring.to_vec();
        for (normal, offset) in self.prism(RIM, RIM, RIM) {
            part = kept(&part, normal, offset);
            if part.is_empty() {
                break;
            }
        }
        part
    }

    /// Whether the box `min..max` comes within `limit` of the face's.
    fn may_reach(&self, (min, max): (Point3, Point3), limit: f64) -> bool {
        let reach = Point3::splat(limit);
        self.extent.0.cmple(max + reach).all() && self.extent.1.cmpge(min - reach).all()
    }

    /// The distance of `point` from the face.
    fn distance(&self, point: Point3) -> f64 {
        point.distance(self.nearest(point))
    }

    /// The point of the face nearest to `point`.
    fn nearest(&self, point: Point3) -> Point3 {
        let height = (point - self.ring[0]).dot(self.normal);
        let over = self
            .edges
            .iter()
            .zip(&self.ring)
            .all(|(edge, at)| edge.dot(point - *at) <= 0.0);
        if over {
            return point - self.normal * height;
        }
        (0..self.ring.len())
            .map(|at| {
                let (start, end) = (self.ring[at], self.ring[(at + 1) % self.ring.len()]);
                let along = end - start;
                let share = (point - start).dot(along) / along.length_squared();
                start
                    + along
                        * if share.is_finite() {
                            share.clamp(0.0, 1.0)
                        } else {
                            0.0
                        }
            })
            .min_by(|a, b| a.distance(point).total_cmp(&b.distance(point)))
            .unwrap_or(self.ring[0])
    }

    /// Whether all of `cell` lies within `limit` of the face: a distance to a
    /// convex set is greatest at a corner.
    fn reaches(&self, cell: &Cell, limit: f64) -> bool {
        cell.corners().all(|corner| {
            (corner - self.ring[0]).dot(self.normal).abs() <= limit
                && self.distance(corner) <= limit
        })
    }

    /// Takes everything straight above or below the face within `limit` out
    /// of `cell`: what is left, `None` where the prism does not meet it.
    fn taken(&self, cell: &Cell, limit: f64) -> Option<Vec<Cell>> {
        // Mostly the prism misses the cell on one side.
        if self.prism(limit, limit, 0.0).any(|(normal, offset)| {
            cell.corners()
                .all(|corner| normal.dot(corner) >= offset - ON_PLANE)
        }) {
            return None;
        }
        let mut left = Vec::new();
        let mut rest = cell.clone();
        for (normal, offset) in self.prism(limit, limit, 0.0) {
            let (behind, before) = rest.split(normal, offset);
            left.extend(before);
            rest = behind?;
        }
        Some(left)
    }
}

/// The box around points, as its least and greatest corner.
fn extent(points: impl Iterator<Item = Point3>) -> (Point3, Point3) {
    points.fold(
        (
            Point3::splat(f64::INFINITY),
            Point3::splat(f64::NEG_INFINITY),
        ),
        |(min, max), point| (min.min(point), max.max(point)),
    )
}

/// Which of a body's faces are its surface, read when a pair first asks and
/// kept for the next ones: it depends on nothing but the body.
#[derive(Default)]
pub(super) struct Surfaces {
    items: OnceLock<Vec<Item>>,
    /// The parts of each triangle.
    faces: OnceLock<Vec<OnceLock<Vec<Face>>>>,
}

/// Triangles joined over edges two of them share.
struct Item {
    triangles: Vec<Triangle>,
    bounds: Bounds3,
    closed: bool,
}

/// The items of `body`. Welding corners would join items that merely touch at
/// one; an edge four triangles meet in joins none of them.
fn items(body: &Body<'_>) -> Vec<Item> {
    // A mesh that cannot be welded is read as so many triangles.
    let corners = crate::shell::welded_corners(body.mesh).unwrap_or_default();
    let mut edges: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (at, [a, b, c]) in corners.iter().enumerate() {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let edge = (*from.min(to), *from.max(to));
            edges.entry(edge).or_default().push(at);
        }
    }
    let mut of: Vec<usize> = (0..body.soup.items.len()).collect();
    for pair in edges.values().filter(|sharing| sharing.len() == 2) {
        let (a, b) = (root(&mut of, pair[0]), root(&mut of, pair[1]));
        of[a] = b;
    }
    let mut open = BTreeSet::new();
    for sharing in edges.values().filter(|sharing| sharing.len() != 2) {
        open.extend(sharing.iter().map(|at| root(&mut of, *at)));
    }
    let mut found: BTreeMap<usize, Item> = BTreeMap::new();
    for (at, triangle) in body.soup.items.iter().enumerate() {
        let number = root(&mut of, at);
        let bounds = body.soup.boxes[at];
        let item = found.entry(number).or_insert_with(|| Item {
            triangles: Vec::new(),
            bounds,
            closed: !corners.is_empty() && !open.contains(&number),
        });
        item.triangles.push(*triangle);
        let (held, bounds) = (item.bounds, bounds);
        let ends = |axis: usize| {
            let least = held.min()[axis].min(bounds.min()[axis]);
            (least, held.max()[axis].max(bounds.max()[axis]))
        };
        let [x, y, z] = [ends(0), ends(1), ends(2)];
        item.bounds = Bounds3::try_new([x.0, y.0, z.0], [x.1, y.1, z.1]).unwrap_or(held);
    }
    found.into_values().collect()
}

/// The first of those joined with `at`.
fn root(of: &mut [usize], mut at: usize) -> usize {
    while of[at] != at {
        of[at] = of[of[at]];
        at = of[at];
    }
    at
}

/// Whether `point`, off every triangle, lies within any of `items`: their
/// winding number, of which a closed item has none out of its box.
fn within(items: &[Item], point: Point3) -> bool {
    let angle: f64 = items
        .iter()
        .filter(|item| {
            !item.closed
                || (0..3).all(|axis| {
                    (item.bounds.min()[axis]..=item.bounds.max()[axis]).contains(&point[axis])
                })
        })
        .flat_map(|item| &item.triangles)
        .map(|corners| {
            let [a, b, c] = corners.map(|corner| corner - point);
            let far = [a, b, c].map(Point3::length);
            let over = a.dot(b.cross(c));
            let under = far[0] * far[1] * far[2]
                + a.dot(b) * far[2]
                + b.dot(c) * far[0]
                + c.dot(a) * far[1];
            2.0 * over.atan2(under)
        })
        .sum();
    (angle / (4.0 * std::f64::consts::PI)).abs() >= super::INSIDE_WINDING
}

/// A body asked for its surface.
struct Items<'a> {
    body: &'a Body<'a>,
    of: &'a [Item],
    /// Whether it is one closed surface that crosses nothing: just off any of
    /// its triangles, one side is within it and the other is not.
    simple: bool,
}

impl<'a> Items<'a> {
    fn of(body: &'a Body<'_>) -> Self {
        let items = body.indexed.surfaces.items.get_or_init(|| items(body));
        Self {
            body,
            of: items,
            simple: items.len() == 1 && items[0].closed && body.enclosed().is_ok(),
        }
    }

    /// The parts of triangle `index`, none for one without area.
    fn faces(&self, index: usize) -> Result<&'a [Face], ProximityError> {
        let body = self.body;
        let kept = body
            .indexed
            .surfaces
            .faces
            .get_or_init(|| body.soup.items.iter().map(|_| OnceLock::new()).collect());
        if let Some(parts) = kept[index].get() {
            return Ok(parts);
        }
        let parts = match Face::triangle(body.soup.items[index]) {
            Some(face) => self.parts(index, face)?,
            None => Vec::new(),
        };
        Ok(kept[index].get_or_init(|| parts))
    }

    /// `face`, the triangle `index` of `body`, cut where another item begins to
    /// cover it, each part with what it is shown to be.
    fn parts(&self, index: usize, mut face: Face) -> Result<Vec<Face>, ProximityError> {
        let body = self.body;
        face.shown = self.show(index, &face)?;
        if face.shown != Shown::Unknown {
            return Ok(vec![face]);
        }
        let (normal, at) = (face.normal, face.normal.dot(face.ring[0]));
        let probe = Bounds3::try_new(face.extent.0.to_array(), face.extent.1.to_array())?;
        let mut rings = vec![face.ring.clone()];
        for other in body.soup.near(&probe.expanded(2.0 * RIM)) {
            if other == index || rings.len() > PARTS {
                continue;
            }
            // What of the other face lies beside this one.
            let beside = kept(&body.soup.items[other], normal, at + RIM);
            let beside = kept(&beside, -normal, RIM - at);
            let Some(beside) = Face::triangle(body.soup.items[other])
                .and_then(|other| Face::of(beside, other.normal))
            else {
                continue;
            };
            let cuts: Vec<(Point3, f64)> = if beside.normal.dot(normal).abs() > 0.5 {
                let edges = beside.edges.iter().zip(&beside.ring);
                edges.map(|(edge, at)| (*edge, edge.dot(*at))).collect()
            } else {
                vec![(beside.normal, beside.normal.dot(beside.ring[0]))]
            };
            let mut next = Vec::with_capacity(rings.len() + cuts.len());
            for ring in rings {
                // Parts beside its box stay as they are.
                let (min, max) = extent(ring.iter().copied());
                let reach = Point3::splat(2.0 * RIM);
                if min.cmpgt(beside.extent.1 + reach).any()
                    || max.cmplt(beside.extent.0 - reach).any()
                {
                    next.push(ring);
                    continue;
                }
                // The other face covers the part within all its cuts; one that
                // only shares a rim with it cuts nothing off.
                let within = cuts.iter().all(|(across, offset)| {
                    let least = ring.iter().map(|corner| across.dot(*corner));
                    least.fold(f64::INFINITY, f64::min) < offset - RIM
                });
                if !within {
                    next.push(ring);
                    continue;
                }
                let mut rest = ring;
                for (across, offset) in &cuts {
                    let most = rest.iter().map(|corner| across.dot(*corner));
                    if most.fold(f64::NEG_INFINITY, f64::max) <= offset + RIM {
                        continue;
                    }
                    next.push(kept(&rest, -*across, -*offset));
                    rest = kept(&rest, *across, *offset);
                    let least = rest.iter().map(|corner| across.dot(*corner));
                    if least.fold(f64::INFINITY, f64::min) >= offset - RIM {
                        break;
                    }
                }
                next.push(rest);
            }
            rings = next;
        }
        rings
            .into_iter()
            .filter_map(|ring| Face::of(ring, normal))
            .map(|mut part| {
                part.shown = self.show(index, &part)?;
                Ok(part)
            })
            .collect()
    }

    /// What all of `face`, a part of triangle `index` of `body`, is shown to
    /// be: surface, where on one side of it lies nothing of the body, though
    /// another item may touch it along its rim or lie beside it in one plane.
    fn show(&self, index: usize, face: &Face) -> Result<Shown, ProximityError> {
        // Off the rim the face's neighbours leave it; a narrower one shows
        // nothing.
        let own = face.above(&face.ring);
        let Some(middle) = middle_of(&own).filter(|_| own.len() >= 3) else {
            return Ok(Shown::Unknown);
        };
        let soup = &self.body.soup;
        let probe = Bounds3::try_new(face.extent.0.to_array(), face.extent.1.to_array())?;
        // From where to where above it each other triangle lies beside it.
        let beside: Vec<(f64, f64)> = soup
            .near(&probe.expanded(RIM))
            .into_iter()
            .filter(|other| *other != index)
            .map(|other| face.above(&soup.items[other]))
            .filter(|part| !part.is_empty())
            .map(|part| {
                let heights = part
                    .iter()
                    .map(|corner| (*corner - face.ring[0]).dot(face.normal));
                heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(least, most), at| {
                    (least.min(at), most.max(at))
                })
            })
            .collect();
        if self.simple && beside.is_empty() {
            return Ok(Shown::Outer);
        }
        let entered = |side: f64, near: f64| {
            beside.iter().any(|(least, most)| {
                let (from, to) = if side > 0.0 {
                    (*least, *most)
                } else {
                    (-most, -least)
                };
                to >= near && from <= RIM
            })
        };
        let mut covered = 0;
        for side in [1.0, -1.0] {
            // What lies a micrometre off the face tells on which side of it the
            // body goes on, over any narrower gap to its next item.
            if entered(side, 0.9 * RIM) {
                continue;
            }
            if within(self.of, middle + face.normal * (side * 0.95 * RIM)) {
                covered += 1;
            } else if !entered(side, RIM / 100.0) {
                return Ok(Shown::Outer);
            }
        }
        Ok(if covered == 2 {
            Shown::Inner
        } else {
            Shown::Unknown
        })
    }
}

/// Whether no point both bodies share lies deeper than `limit` in `into`,
/// `body` the other: `region` is where both ranges allow one.
#[allow(clippy::too_many_lines)] // One loop over the cells.
pub(super) fn prove(
    body: &Body<'_>,
    into: &Body<'_>,
    region: &[Range],
    limit: f64,
) -> Result<Proof, ProximityError> {
    // The three axes come first; the box they leave, a little wider.
    let [x, y, z] = [0, 1, 2].map(|axis| (region[axis].1 - SLACK, region[axis].2 + SLACK));
    if [x, y, z].iter().any(|(from, to)| from >= to) {
        return Ok(Proof::Within);
    }
    let mut whole = Cell::of_box([x.0, y.0, z.0], [x.1, y.1, z.1]);
    for (direction, from, to) in &region[3..] {
        let normal = Point3::from(*direction);
        for (normal, offset) in [(normal, to + SLACK), (-normal, -(from - SLACK))] {
            match whole.split(normal, offset).0 {
                Some(kept) => whole = kept,
                None => return Ok(Proof::Within),
            }
        }
    }
    let limit = limit + SLACK;
    let probe = |cell: &Cell, by: f64| -> Result<Bounds3, ProximityError> {
        let (min, max) = cell.bounds();
        Ok(Bounds3::try_new(min.to_array(), max.to_array())?.expanded(by))
    };
    let items = Items::of(into);
    let mut faces: Vec<(usize, &Face)> = Vec::new();
    for index in into.soup.near(&probe(&whole, limit)?) {
        faces.extend(items.faces(index)?.iter().map(|part| (index, part)));
    }
    // The greatest faces first: they take the most out at once.
    faces.sort_by(|a, b| b.1.area.total_cmp(&a.1.area));
    let (numbers, faces): (Vec<usize>, Vec<&Face>) = faces.into_iter().unzip();
    let mut windings: [Option<Winding<'_>>; 2] = [None, None];
    let mut inside = |which: usize, point: Point3| -> Result<Option<bool>, ProximityError> {
        let of = [body, into][which];
        let winding = match &mut windings[which] {
            Some(winding) => winding,
            None => windings[which].insert(of.winding()?),
        };
        winding.inside(point, || surface_distance(point, of))
    };
    let mut steps = 0;
    // A cell, and the faces already taken out of it.
    let mut open = vec![(whole, 0)];
    'cells: while let Some((cell, tried)) = open.pop() {
        let (min, max) = cell.bounds();
        // What holds nothing of the body shares nothing.
        let near = body.soup.near(&probe(&cell, 0.0)?);
        steps += 1 + near.len();
        if steps > STEPS {
            return Ok(Proof::Open);
        }
        // A closed body whose face only touches the cell from outside is not in
        // it: a shared point there is the limit of others, in the next cell.
        let shared = near.into_iter().find_map(|index| {
            let middle = middle_of(&cell.clip(&body.soup.items[index]))?;
            (!body.solid || cell.holds(middle)).then_some(middle)
        });
        let point = match shared {
            Some(point) => point,
            None if !body.solid => continue,
            None => {
                let middle = cell.middle();
                match inside(0, middle)? {
                    Some(false) => continue,
                    Some(true) => middle,
                    None => return Ok(Proof::Open),
                }
            }
        };
        for (next, face) in faces.iter().enumerate().skip(tried) {
            if face.shown != Shown::Outer || !face.may_reach((min, max), limit) {
                continue;
            }
            steps += 1;
            if face.reaches(&cell, limit) {
                continue 'cells;
            }
            if let Some(left) = face.taken(&cell, limit) {
                open.extend(left.into_iter().map(|cell| (cell, next + 1)));
                continue 'cells;
            }
        }
        // Slivers between two faces' prisms lie within the rounding of both.
        for face in faces.iter().take(tried) {
            if face.shown == Shown::Outer && face.may_reach((min, max), limit) {
                steps += 1;
                if face.reaches(&cell, limit) {
                    continue 'cells;
                }
            }
        }
        // Every face shown to be surface was taken out of the cell. Without
        // another one in it, it lies in the body, or out of it, as one.
        let crossed = faces.iter().any(|face| {
            face.shown != Shown::Outer
                && middle_of(&cell.clip(&face.ring)).is_some_and(|middle| cell.holds(middle))
        });
        // Asked within the cell: `point` may lie on the surface itself.
        if !crossed {
            match inside(1, cell.middle())? {
                Some(false) => continue,
                Some(true) => {}
                None => return Ok(Proof::Open),
            }
        }
        // Joints within the body are no surface of it. A face farther than the
        // limit is counted as one, so the depth is no greater.
        let nearest = |least: Option<Point3>, at: Point3| match least {
            Some(known) if known.distance(point) <= at.distance(point) => Some(known),
            _ => Some(at),
        };
        let surface = faces
            .iter()
            .filter(|face| face.shown != Shown::Inner)
            .map(|face| face.nearest(point))
            .fold(None, nearest);
        if surface.is_none_or(|at| at.distance(point) > limit) && inside(1, point)? == Some(true) {
            steps += into.soup.items.len();
            let leaving = into
                .soup
                .items
                .iter()
                .enumerate()
                .filter(|(at, _)| !numbers.contains(at))
                .filter_map(|(_, triangle)| Face::triangle(*triangle))
                .map(|face| face.nearest(point))
                .fold(surface, nearest);
            if let Some(leaving) = leaving.filter(|at| at.distance(point) > limit) {
                return Ok(Proof::Deeper { point, leaving });
            }
        }
        let size = max - min;
        if size.max_element() <= RIM {
            return Ok(Proof::Open);
        }
        let axis = if size.x >= size.y && size.x >= size.z {
            Point3::X
        } else if size.y >= size.z {
            Point3::Y
        } else {
            Point3::Z
        };
        let (behind, before) = cell.split(axis, axis.dot((min + max) / 2.0));
        // Every face was tried; a half may lie within the limit of one now.
        open.extend(
            behind
                .into_iter()
                .chain(before)
                .map(|cell| (cell, faces.len())),
        );
    }
    Ok(Proof::Within)
}
