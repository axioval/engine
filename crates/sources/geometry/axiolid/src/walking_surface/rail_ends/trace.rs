//! Finds where a rail's body ends, whatever solids it is made of.
//!
//! The body's surface is sampled so densely that points nearer one another
//! than the joint are linked, and parts that close are one rail.
//!
//! A flat end is found by its end face: a small plane face past which nothing
//! of the rail lies, with a straight part of the same section behind it. What
//! branches off nearby hides no such end. A small ball finds the others: one
//! about a point on a thin rail is left by the rail once where the rail ends
//! there, twice along it and three times at a post. Where something branches
//! off beside such an end, the ball is left by both: there an end is looked
//! for along the straight parts nearby, as a cap no wider than the rail behind
//! it, and is only possible. The samples lie on each triangle in its own
//! directions, so nothing depends on how the model is turned.
//!
//! How samples happen to fall must decide nothing: the ends are looked for
//! with parts linked up to the joint and again a sample's spacing farther,
//! and one found once only may be none.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};

use axiolid_core::{Point3, Vec3};

use crate::geometry::Triangle;

/// The most samples one rail is traced with.
const MOST_SAMPLES: f64 = 200_000.0;

/// How steep a direction is that leads straight up or down: its vertical
/// share.
const UPRIGHT: f64 = 0.9;

/// How far, relative to a plane, a point may lie off it by rounding, in
/// metres.
const FLAT: f64 = 1e-6;

/// The greatest slant, in radians, the sides of a straight rail may have
/// against its axis.
const STRAIGHT: f64 = 0.0175;

/// The most planes of faces about a point its straight parts are found by.
const MOST_FACES: usize = 24;

/// The most directions straight parts about a point are looked for in, those
/// of the most faces.
const MOST_AXES: usize = 12;

/// How far beyond the ball a branch is followed to the junction it leaves.
const BRANCH: f64 = 0.4;

/// The surface an end is measured from.
#[derive(Clone)]
pub(super) enum Face {
    /// The flat end of the rail.
    Flat(Vec<Triangle>),
    /// Samples of a rounded end, each point of which lies within a spacing
    /// of one.
    Round(Vec<Point3>),
}

/// An end found.
#[derive(Clone)]
pub(super) struct Tip {
    pub(super) at: Point3,
    pub(super) within: f64,
    /// Where it points and how far off that may be, in radians.
    pub(super) direction: Option<(Vec3, f64)>,
    pub(super) face: Face,
    pub(super) lower: Option<bool>,
    /// Wider than a rail: a corner of a panel, say.
    pub(super) wide: bool,
    /// Beside something that branches off, so near that it may be none.
    pub(super) crowded: bool,
    /// Whether it is found however the samples link.
    pub(super) sure: bool,
}

/// A post of the rail's own body.
pub(super) struct Post {
    pub(super) faces: Vec<Triangle>,
}

/// What a rail's body shows.
pub(super) struct Trace {
    pub(super) tips: Vec<Tip>,
    pub(super) posts: Vec<Post>,
    /// How far any point of the body may lie from a sample.
    pub(super) spacing: f64,
}

/// Traces the rail made of `own` and the other pieces `others`, at most
/// `thickness` across, parts up to `joint` apart being one. `None` where it
/// is too large to sample so finely.
pub(super) fn trace(
    own: &[Triangle],
    others: &[Triangle],
    thickness: f64,
    joint: f64,
) -> Option<Trace> {
    let step = joint / 2.0;
    let cloud = Cloud::of(own, others, step)?;
    let mut posts: Vec<([f64; 2], f64)> = Vec::new();
    let mut near = Tracer::new(&cloud, (thickness, joint), joint).tips(&mut posts);
    let far = Tracer::new(&cloud, (thickness, joint), joint + 1.5 * step).tips(&mut posts);
    let same = |a: &Tip, b: &Tip| a.wide == b.wide && (a.at - b.at).length() <= thickness;
    for tip in &mut near {
        tip.sure =
            !tip.wide && !tip.crowded && far.iter().any(|other| !other.crowded && same(tip, other));
    }
    for tip in far {
        if !near.iter().any(|other| same(&tip, other)) {
            near.push(tip);
        }
    }
    let order = |point: &Point3| point.to_array();
    near.sort_by(|a, b| {
        let (a, b) = (order(&a.at), order(&b.at));
        (0..3).fold(std::cmp::Ordering::Equal, |held, axis| {
            held.then(a[axis].total_cmp(&b[axis]))
        })
    });
    let mut kept: Vec<([f64; 2], f64)> = Vec::new();
    for post in posts {
        if !kept
            .iter()
            .any(|(at, _)| plan_distance(*at, post.0) <= thickness)
        {
            kept.push(post);
        }
    }
    let posts = kept
        .into_iter()
        .map(|(at, top)| Post {
            faces: own
                .iter()
                .chain(others)
                .filter(|triangle| {
                    triangle.iter().all(|corner| {
                        plan_distance([corner.x, corner.y], at) <= thickness
                            && corner.z <= top + thickness
                    })
                })
                .copied()
                .collect(),
        })
        .filter(|post| !post.faces.is_empty())
        .collect();
    Some(Trace {
        tips: near,
        posts,
        spacing: 1.5 * step,
    })
}

fn plan_distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Samples of a rail's surface.
struct Cloud<'t> {
    points: Vec<Point3>,
    /// The triangle each lies on.
    on: Vec<u32>,
    triangles: Vec<&'t Triangle>,
    normals: Vec<Vec3>,
    /// How many triangles, the first, are the rail's own.
    own: usize,
}

impl<'t> Cloud<'t> {
    fn of(own: &'t [Triangle], others: &'t [Triangle], step: f64) -> Option<Self> {
        let mut cloud = Self {
            points: Vec::new(),
            on: Vec::new(),
            triangles: own.iter().chain(others).collect(),
            normals: Vec::new(),
            own: own.len(),
        };
        let mut expected = 0.0;
        for triangle in &cloud.triangles {
            let [a, b, c] = **triangle;
            let area = (b - a).cross(c - a).length() / 2.0;
            let around = (b - a).length() + (c - b).length() + (a - c).length();
            expected += area / (step * step) + around / step + 3.0;
        }
        if !expected.is_finite() || expected > MOST_SAMPLES {
            return None;
        }
        for index in 0..cloud.triangles.len() {
            let [a, b, c] = *cloud.triangles[index];
            let normal = (b - a).cross(c - a);
            let long = normal.length();
            cloud.normals.push(if long > 0.0 {
                normal / long
            } else {
                Vec3::new(0.0, 0.0, 0.0)
            });
            cloud.sample(index, step);
        }
        Some(cloud)
    }

    /// Samples one triangle in rows along its longest side.
    fn sample(&mut self, index: usize, step: f64) {
        let corners = *self.triangles[index];
        let long = |at: usize| (corners[(at + 1) % 3] - corners[at]).length();
        let base = (0..3)
            .max_by(|&a, &b| long(a).total_cmp(&long(b)))
            .unwrap_or(0);
        let (a, b, c) = (
            corners[base],
            corners[(base + 1) % 3],
            corners[(base + 2) % 3],
        );
        let length = long(base);
        if length <= 0.0 {
            self.push(a, index);
            return;
        }
        let height = (b - a).cross(c - a).length() / length;
        let rows = (height / step).ceil().max(1.0);
        let mut row = 0.0;
        while row <= rows {
            let share = row / rows;
            let (from, to) = (a + (c - a) * share, b + (c - b) * share);
            let steps = ((to - from).length() / step).ceil();
            let mut at = 0.0;
            while at <= steps {
                self.push(from + (to - from) * (at / steps.max(1.0)), index);
                at += 1.0;
            }
            row += 1.0;
        }
    }

    fn push(&mut self, point: Point3, triangle: usize) {
        self.points.push(point);
        self.on.push(u32::try_from(triangle).unwrap_or(u32::MAX));
    }

    fn is_own(&self, point: u32) -> bool {
        (self.on[point as usize] as usize) < self.own
    }
}

/// The samples by the cell of a grid they lie in.
struct Grid {
    cell: f64,
    held: HashMap<[i64; 3], Vec<u32>>,
}

impl Grid {
    fn new(cell: f64) -> Self {
        Self {
            cell,
            held: HashMap::new(),
        }
    }

    #[allow(clippy::cast_possible_truncation)]
    fn cell_of(&self, point: Point3) -> [i64; 3] {
        point
            .to_array()
            .map(|value| (value / self.cell).floor() as i64)
    }

    fn insert(&mut self, index: u32, point: Point3) {
        self.held
            .entry(self.cell_of(point))
            .or_default()
            .push(index);
    }

    /// The samples within `reach`, at most a cell, of `point`.
    fn near<'a>(
        &'a self,
        points: &'a [Point3],
        point: Point3,
        reach: f64,
    ) -> impl Iterator<Item = u32> + 'a {
        let [x, y, z] = self.cell_of(point);
        (-1..=1)
            .flat_map(move |a| (-1..=1).flat_map(move |b| (-1..=1).map(move |c| [a, b, c])))
            .filter_map(move |[a, b, c]| self.held.get(&[x + a, y + b, z + c]))
            .flatten()
            .copied()
            .filter(move |&index| {
                (points[index as usize] - point).length_squared() <= reach * reach
            })
    }
}

/// Which samples each is linked with, found once: every ball asks again.
struct Links {
    starts: Vec<usize>,
    linked: Vec<u32>,
}

impl Links {
    fn of(points: &[Point3], reach: f64) -> Self {
        let mut grid = Grid::new(reach);
        for (index, point) in (0_u32..).zip(points) {
            grid.insert(index, *point);
        }
        let (mut starts, mut linked) = (vec![0], Vec::new());
        for (index, point) in (0_u32..).zip(points) {
            linked.extend(
                grid.near(points, *point, reach)
                    .filter(|other| *other != index),
            );
            starts.push(linked.len());
        }
        Self { starts, linked }
    }

    fn about(&self, index: u32) -> &[u32] {
        let index = index as usize;
        &self.linked[self.starts[index]..self.starts[index + 1]]
    }
}

/// A length as a heap orders it.
#[derive(Clone, Copy, PartialEq)]
struct Length(f64);
impl Eq for Length {}
impl PartialOrd for Length {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Length {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// A query that sees the rail leave its ball once.
struct Seen {
    at: u32,
    /// The samples about it, as far as an end reaches.
    about: BTreeSet<u32>,
    /// The middle of where the rail leaves.
    leaves: Point3,
    wide: bool,
}

struct Tracer<'c, 't> {
    cloud: &'c Cloud<'t>,
    thickness: f64,
    joint: f64,
    link: f64,
    /// How far from an end the rail must go on, and how far it is looked at.
    inner: f64,
    outer: f64,
    links: Links,
    balls: Grid,
    /// The set each sample was last looked for in.
    marks: Vec<u32>,
    mark: u32,
}

impl<'c, 't> Tracer<'c, 't> {
    fn new(cloud: &'c Cloud<'t>, (thickness, joint): (f64, f64), link: f64) -> Self {
        let inner = 2.0 * thickness;
        let outer = inner + 2.0 * link;
        let mut balls = Grid::new(outer);
        for (index, point) in (0_u32..).zip(&cloud.points) {
            balls.insert(index, *point);
        }
        let links = Links::of(&cloud.points, link);
        Self {
            cloud,
            thickness,
            joint,
            link,
            inner,
            outer,
            links,
            balls,
            marks: vec![0; cloud.points.len()],
            mark: 0,
        }
    }

    fn point(&self, index: u32) -> Point3 {
        self.cloud.points[index as usize]
    }

    fn middle(&self, of: &[u32]) -> Point3 {
        let sum = of.iter().fold(Vec3::new(0.0, 0.0, 0.0), |sum, &index| {
            sum + (self.point(index) - Point3::new(0.0, 0.0, 0.0))
        });
        #[allow(clippy::cast_precision_loss)]
        let count = of.len().max(1) as f64;
        Point3::new(0.0, 0.0, 0.0) + sum / count
    }

    /// The parts `of` the samples fall into, linked among themselves; those
    /// holding `from` only, where stated.
    fn parts(&mut self, of: &[u32], from: Option<u32>) -> Vec<Vec<u32>> {
        self.mark += 1;
        for &index in of {
            self.marks[index as usize] = self.mark;
        }
        let mut parts = Vec::new();
        let single;
        let starts: &[u32] = if let Some(from) = from {
            single = [from];
            &single
        } else {
            of
        };
        for &start in starts {
            if self.marks[start as usize] != self.mark {
                continue;
            }
            self.marks[start as usize] = 0;
            let mut part = vec![start];
            let mut next = 0;
            while next < part.len() {
                let at = part[next];
                next += 1;
                for &index in self.links.about(at) {
                    if self.marks[index as usize] == self.mark {
                        self.marks[index as usize] = 0;
                        part.push(index);
                    }
                }
            }
            parts.push(part);
        }
        parts
    }

    /// The samples linked with `at` within the ball about it.
    fn ball(&mut self, at: u32) -> Vec<u32> {
        let centre = self.point(at);
        let about: Vec<u32> = self
            .balls
            .near(&self.cloud.points, centre, self.outer)
            .collect();
        self.parts(&about, Some(at)).pop().unwrap_or_default()
    }

    /// The way along the surface from the sample `from` to every one no
    /// farther than `limit`.
    fn ways(&self, from: u32, limit: f64) -> BTreeMap<u32, f64> {
        let mut settled = BTreeMap::new();
        let mut held: HashMap<u32, f64> = HashMap::from([(from, 0.0)]);
        let mut heap = BinaryHeap::from([Reverse((Length(0.0), from))]);
        while let Some(Reverse((Length(way), index))) = heap.pop() {
            if settled.contains_key(&index) {
                continue;
            }
            settled.insert(index, way);
            let at = self.point(index);
            for &other in self.links.about(index) {
                let farther = way + (self.point(other) - at).length();
                if farther <= limit && held.get(&other).is_none_or(|held| farther < *held) {
                    held.insert(other, farther);
                    heap.push(Reverse((Length(farther), other)));
                }
            }
        }
        settled
    }

    /// The ends of the rail, and the posts it stands on.
    fn tips(mut self, posts: &mut Vec<([f64; 2], f64)>) -> Vec<Tip> {
        let mut queries = Grid::new(self.inner / 4.0);
        let mut seen: Vec<Seen> = Vec::new();
        let mut unseen: Vec<u32> = Vec::new();
        for index in (0_u32..).take(self.cloud.points.len()) {
            if !self.cloud.is_own(index) {
                continue;
            }
            let at = self.point(index);
            let asked = queries
                .near(&self.cloud.points, at, self.inner / 4.0)
                .next()
                .is_some();
            if !asked {
                queries.insert(index, at);
                match self.look(index) {
                    Some(once) => seen.push(once),
                    None => unseen.push(index),
                }
            }
        }
        // The queries about one end see one another.
        let mut group: Vec<usize> = (0..seen.len()).collect();
        for a in 0..seen.len() {
            for b in 0..a {
                if seen[a].about.contains(&seen[b].at) || seen[b].about.contains(&seen[a].at) {
                    let (from, to) = (group[a].max(group[b]), group[a].min(group[b]));
                    for held in &mut group {
                        if *held == from {
                            *held = to;
                        }
                    }
                }
            }
        }
        let mut none: Vec<Point3> = Vec::new();
        let mut tips = self.flat_ends(posts, &mut none);
        for held in group.iter().copied().collect::<BTreeSet<usize>>() {
            let away = |seen: &Seen| Length((self.point(seen.at) - seen.leaves).length());
            let Some(farthest) = seen
                .iter()
                .zip(&group)
                .filter(|(_, group)| **group == held)
                .map(|(seen, _)| seen)
                // What is wide farther in may be thin at its end.
                .max_by_key(|seen| (!seen.wide, away(seen)))
            else {
                continue;
            };
            let (at, leaves, wide) = (farthest.at, farthest.leaves, farthest.wide);
            let Some(tip) = self.tip(at, leaves, wide, posts) else {
                none.push(self.point(at));
                continue;
            };
            if !tips
                .iter()
                .any(|other: &Tip| (other.at - tip.at).length() <= self.thickness)
            {
                tips.push(tip);
            }
        }
        for at in unseen {
            self.crowded(at, &mut tips, &mut none, posts);
        }
        tips
    }

    /// The ends about the sample `at` that what branches off beside them
    /// hides, unless known as `tips` or as `none` already.
    fn crowded(
        &mut self,
        at: u32,
        tips: &mut Vec<Tip>,
        none: &mut Vec<Point3>,
        posts: &mut Vec<([f64; 2], f64)>,
    ) {
        let from = self.point(at);
        let ball = self.ball(at);
        let close: Vec<u32> = ball
            .iter()
            .copied()
            .filter(|&index| (self.point(index) - from).length() <= self.thickness)
            .collect();
        // Along a rail as much of it lies one way as the other.
        if (from - self.middle(&close)).length() < 0.3 * self.thickness {
            return;
        }
        for axis in self.straight(&ball) {
            for axis in [axis, -axis] {
                let Some(&first) = close
                    .iter()
                    .max_by_key(|&&index| Length((self.point(index) - from).dot(axis)))
                else {
                    continue;
                };
                let end = self.point(first);
                let known = |other: Point3| (other - end).length() <= self.thickness;
                if none.iter().any(|other| known(*other)) || tips.iter().any(|tip| known(tip.at)) {
                    continue;
                }
                let Some((middle, cap)) = self.cap(first, axis, &ball) else {
                    continue;
                };
                let tip = Tip {
                    at: middle,
                    within: self.thickness / 2.0,
                    direction: Some((axis, STRAIGHT)),
                    face: Face::Round(cap),
                    lower: None,
                    wide: false,
                    crowded: true,
                    sure: false,
                };
                match self.settled(first, tip, middle - axis, posts) {
                    Some(tip) => tips.push(tip),
                    None => none.push(end),
                }
            }
        }
    }

    /// The directions the straight parts in a ball run in: each lies in the
    /// plane of many of its faces.
    fn straight(&self, ball: &[u32]) -> Vec<Vec3> {
        let mut faces: Vec<(Vec3, usize)> = Vec::new();
        for &index in ball {
            let normal = self.cloud.normals[self.cloud.on[index as usize] as usize];
            if normal.length_squared() < 0.5 {
                continue;
            }
            match faces
                .iter_mut()
                .find(|(held, _)| held.dot(normal).abs() > 1.0 - 1e-4)
            {
                Some((_, count)) => *count += 1,
                None => faces.push((normal, 1)),
            }
        }
        let all: usize = faces.iter().map(|(_, count)| count).sum();
        // Stable, so that equal ones stay in the order of the samples.
        faces.sort_by_key(|(_, count)| Reverse(*count));
        faces.truncate(MOST_FACES);
        let mut found: Vec<(Vec3, usize)> = Vec::new();
        for (index, (a, _)) in faces.iter().enumerate() {
            for (b, _) in &faces[..index] {
                let axis = a.cross(*b);
                if axis.length() < 0.3 {
                    continue;
                }
                let axis = axis.normalize();
                let along: usize = faces
                    .iter()
                    .filter(|(normal, _)| normal.dot(axis).abs() <= STRAIGHT)
                    .map(|(_, count)| count)
                    .sum();
                let known = |held: &(Vec3, usize)| held.0.dot(axis).abs() > 1.0 - 1e-5;
                if 6 * along >= all && !found.iter().any(known) {
                    found.push((axis, along));
                }
            }
        }
        found.sort_by_key(|(_, along)| Reverse(*along));
        found.truncate(MOST_AXES);
        found.into_iter().map(|(axis, _)| axis).collect()
    }

    /// The end of a rail along `axis` whose foremost sample is `first`: its
    /// middle and the samples as far as `joint` behind it, where nothing goes
    /// on past it and it is nowhere wider than the rail farther behind.
    fn cap(&mut self, first: u32, axis: Vec3, seen: &[u32]) -> Option<(Point3, Vec<Point3>)> {
        let end = self.point(first);
        let behind = |tracer: &Self, index: u32| (end - tracer.point(index)).dot(axis);
        // Most are told by the samples `seen` already: a side runs on.
        let ahead: Vec<u32> = seen
            .iter()
            .copied()
            .filter(|&index| {
                behind(self, index) <= self.joint
                    && (self.point(index) - end).length() <= self.outer
            })
            .collect();
        let part = self.parts(&ahead, Some(first)).pop()?;
        if part.iter().any(|&index| {
            behind(self, index) < -FLAT
                || (self.point(index) - end).length() > self.thickness + 2.0 * self.joint
        }) {
            return None;
        }
        let ball = self.ball(first);
        let ahead: Vec<u32> = ball
            .iter()
            .copied()
            .filter(|&index| behind(self, index) <= self.joint)
            .collect();
        let cap = self.parts(&ahead, Some(first)).pop()?;
        if cap.iter().any(|&index| behind(self, index) < -FLAT) {
            return None;
        }
        let aside = |index: u32| {
            let to = self.point(index) - end;
            to - axis * to.dot(axis)
        };
        let side = if axis.z.abs() < UPRIGHT {
            Vec3::new(0.0, 0.0, 1.0)
        } else {
            Vec3::new(1.0, 0.0, 0.0)
        };
        let across = axis.cross(side).normalize();
        let up = axis.cross(across);
        let reach = |of: &[Vec3], angle: f64| {
            let toward = across * angle.cos() + up * angle.sin();
            of.iter()
                .map(|point| point.dot(toward))
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let caps: Vec<Vec3> = cap.iter().map(|&index| aside(index)).collect();
        // Past what branches off the rail is seen alone somewhere.
        let middle = (0..=8).map(f64::from).find_map(|step| {
            let depth = self.thickness * (1.0 + step / 8.0);
            let section: Vec<Vec3> = ball
                .iter()
                .filter(|&&index| (behind(self, index) - depth).abs() <= 0.4 * self.joint)
                .map(|&index| aside(index))
                .filter(|aside| aside.length() <= 2.0 * self.thickness)
                .collect();
            let alone = !section.is_empty() && widest(&section) <= self.thickness;
            let covers = || {
                (0..16).all(|turn| {
                    let angle = f64::from(turn) * std::f64::consts::TAU / 16.0;
                    reach(&caps, angle) <= reach(&section, angle) + 0.4 * self.joint
                })
            };
            (alone && covers()).then(|| {
                let half = |angle: f64| {
                    let back = reach(&section, angle + std::f64::consts::PI);
                    f64::midpoint(reach(&section, angle), -back)
                };
                end + across * half(0.0) + up * half(std::f64::consts::FRAC_PI_2)
            })
        })?;
        Some((middle, cap.iter().map(|&index| self.point(index)).collect()))
    }

    /// The flat ends, each by its own end face; `none` are those of a post or
    /// a bracket.
    fn flat_ends(&mut self, posts: &mut Vec<([f64; 2], f64)>, none: &mut Vec<Point3>) -> Vec<Tip> {
        let mut tips = Vec::new();
        for (normal, triangles) in self.small_faces() {
            let Some((middle, long)) = centre(&triangles) else {
                continue;
            };
            if long > 1.5 * self.thickness {
                continue;
            }
            let nearest = self
                .balls
                .near(&self.cloud.points, middle, self.thickness)
                .filter(|&index| self.cloud.is_own(index))
                .min_by_key(|&index| Length((self.point(index) - middle).length()));
            let Some(at) = nearest else {
                continue;
            };
            let ball = self.ball(at);
            // Whichever way the face was written, the rail lies behind it.
            let past = |index: u32, normal: Vec3| (self.point(index) - middle).dot(normal);
            let normal = if ball
                .iter()
                .filter(|&&index| (self.point(index) - middle).length() <= self.thickness)
                .any(|&index| past(index, normal) > FLAT)
            {
                -normal
            } else {
                normal
            };
            if !self.is_end_face(&ball, middle, normal, long) {
                continue;
            }
            let Some((axis, slant)) = self.behind(&ball, middle, normal, long) else {
                continue;
            };
            let section: Vec<Vec3> = ball
                .iter()
                .filter(|&&index| {
                    let behind = -past(index, axis);
                    (0.4 * long..=0.9 * long).contains(&behind)
                })
                .map(|&index| {
                    let to = self.point(index) - middle;
                    to - axis * to.dot(axis)
                })
                .collect();
            let across = widest(&section);
            // The side of a return at a corner is wider than the rail
            // behind it.
            if across < 0.75 * long * axis.dot(normal) {
                continue;
            }
            let tip = Tip {
                at: middle,
                within: FLAT,
                direction: Some((axis, slant)),
                face: Face::Flat(triangles),
                lower: None,
                wide: false,
                crowded: false,
                sure: false,
            };
            let Some(tip) = self.settled(at, tip, middle - axis, posts) else {
                none.push(middle);
                continue;
            };
            if !tips
                .iter()
                .any(|other: &Tip| (other.at - tip.at).length() <= FLAT)
            {
                tips.push(tip);
            }
        }
        tips
    }

    /// The plane faces of the rail's own body made of small triangles only.
    fn small_faces(&self) -> Vec<(Vec3, Vec<Triangle>)> {
        let small = |index: usize| {
            let triangle = self.cloud.triangles[index];
            (0..3)
                .all(|at| (triangle[(at + 1) % 3] - triangle[at]).length() <= 1.5 * self.thickness)
                && self.cloud.normals[index].length_squared() > 0.5
        };
        let chosen: Vec<usize> = (0..self.cloud.own).filter(|&index| small(index)).collect();
        let corners: Vec<Point3> = chosen
            .iter()
            .flat_map(|&index| *self.cloud.triangles[index])
            .collect();
        let mut grid = Grid::new(1e-3);
        for (index, corner) in (0_u32..).zip(&corners) {
            grid.insert(index, *corner);
        }
        let mut taken = vec![false; chosen.len()];
        let mut faces = Vec::new();
        for start in 0..chosen.len() {
            if taken[start] {
                continue;
            }
            taken[start] = true;
            let normal = self.cloud.normals[chosen[start]];
            let on = corners[3 * start];
            let mut face = vec![start];
            let mut next = 0;
            while next < face.len() {
                let first = 3 * face[next];
                next += 1;
                for corner in &corners[first..first + 3] {
                    for touching in grid.near(&corners, *corner, 1e-5) {
                        let other = touching as usize / 3;
                        let flat = !taken[other]
                            && self.cloud.normals[chosen[other]].dot(normal).abs() > 1.0 - 1e-9
                            && corners[3 * other..3 * other + 3]
                                .iter()
                                .all(|corner| (*corner - on).dot(normal).abs() <= FLAT);
                        if flat {
                            taken[other] = true;
                            face.push(other);
                        }
                    }
                }
            }
            let triangles = face
                .iter()
                .map(|&index| *self.cloud.triangles[chosen[index]])
                .collect();
            faces.push((normal, triangles));
        }
        faces
    }

    /// Whether nothing of the rail about the face lies past it, and the rail
    /// just behind it is no wider than it.
    fn is_end_face(&self, ball: &[u32], middle: Point3, normal: Vec3, long: f64) -> bool {
        ball.iter().all(|&index| {
            let to = self.point(index) - middle;
            let past = to.dot(normal);
            let aside = (to - normal * past).length();
            let past_it = past > FLAT && to.length() <= self.thickness.max(2.0 * long);
            let wider = -past <= long / 2.0 && aside > 1.05 * long && aside <= 2.0 * long;
            !past_it && !wider
        })
    }

    /// The axis of the straight part behind an end face; what lies beside it
    /// farther off, as a rail sloping past a post's foot, says nothing of it.
    fn behind(&self, ball: &[u32], middle: Point3, normal: Vec3, long: f64) -> Option<(Vec3, f64)> {
        let close: Vec<u32> = ball
            .iter()
            .copied()
            .filter(|&index| {
                let to = self.point(index) - middle;
                (to - normal * to.dot(normal)).length() <= 1.5 * long
            })
            .collect();
        [(0.0, 0.75), (0.3, 1.2), (0.0, 0.3)]
            .into_iter()
            .find_map(|(from, to)| self.axis(&close, middle, normal, (from * long, to * long)))
    }

    /// Whether the rail leaves the ball about a sample once.
    fn look(&mut self, at: u32) -> Option<Seen> {
        let centre = self.point(at);
        let ball = self.ball(at);
        let away = |index: u32| (self.point(index) - centre).length();
        let leaving: Vec<u32> = ball
            .iter()
            .copied()
            .filter(|&index| away(index) >= self.inner)
            .collect();
        let about: BTreeSet<u32> = ball
            .iter()
            .copied()
            .filter(|&index| away(index) < self.inner)
            .collect();
        let parts = self.parts(&leaving, None);
        let [part] = parts.as_slice() else {
            return None;
        };
        let leaves = self.middle(part);
        let widest = part
            .iter()
            .map(|&index| (self.point(index) - leaves).length())
            .fold(0.0, f64::max);
        let most = (self.thickness * std::f64::consts::FRAC_1_SQRT_2).hypot(self.link)
            + self.thickness / 5.0;
        let wide = widest > most;
        if wide {
            // A corner of a wide part is seen under at most a right angle,
            // its edge under two.
            let mean = leaves - centre;
            let toward = |index: u32| {
                let to = self.point(index) - centre;
                to.dot(mean) / (to.length() * mean.length()).max(f64::MIN_POSITIVE)
            };
            if part.iter().any(|&index| toward(index) < 0.4) {
                return None;
            }
        }
        Some(Seen {
            at,
            about,
            leaves,
            wide,
        })
    }

    /// The end about the sample `at`, `None` where it is a post's foot or
    /// head or a bracket's.
    fn tip(
        &mut self,
        at: u32,
        leaves: Point3,
        wide: bool,
        posts: &mut Vec<([f64; 2], f64)>,
    ) -> Option<Tip> {
        if wide {
            let end = self.point(at);
            // Only an upper corner may be where a handrail ends.
            let lower = self.lower(end, None);
            return (lower == Some(false) && !self.is_bracket(at)).then(|| Tip {
                at: end,
                within: self.inner,
                direction: None,
                face: Face::Round(Vec::new()),
                lower: None,
                wide,
                crowded: false,
                sure: false,
            });
        }
        let ball = self.ball(at);
        let tip = self.round_end(at, &ball, leaves);
        self.settled(at, tip, leaves, posts)
    }

    /// `tip` about the sample `at` unless it is a post's or a bracket's.
    fn settled(
        &mut self,
        at: u32,
        mut tip: Tip,
        leaves: Point3,
        posts: &mut Vec<([f64; 2], f64)>,
    ) -> Option<Tip> {
        let pointing = tip
            .direction
            .map_or_else(|| (tip.at - leaves).normalize(), |(axis, _)| axis);
        if pointing.z > UPRIGHT {
            return None;
        }
        if pointing.z < -UPRIGHT {
            let (ways, top) = self.column(at, tip.at);
            if ways != 1 {
                // A stub under the rail is no post.
                if top - tip.at.z >= self.inner {
                    posts.push(([tip.at.x, tip.at.y], top));
                }
                return None;
            }
        } else if self.is_bracket(at) {
            return None;
        }
        tip.lower = self.lower(tip.at, Some(pointing));
        Some(tip)
    }

    /// Whether the rail's own body runs on above an end.
    fn lower(&self, end: Point3, pointing: Option<Vec3>) -> Option<bool> {
        if pointing.is_some_and(|pointing| pointing.z < -UPRIGHT) {
            return Some(false);
        }
        let (mut above, mut beside) = (false, false);
        for (index, point) in (0_u32..).zip(&self.cloud.points) {
            if self.cloud.is_own(index) && point.z > end.z + 2.0 * self.thickness {
                let off = plan_distance([point.x, point.y], [end.x, end.y]);
                above |= off <= self.thickness / 2.0;
                beside |= off <= 1.5 * self.thickness;
            }
        }
        match (above, beside) {
            (true, _) => Some(true),
            (false, true) => None,
            (false, false) => Some(false),
        }
    }

    /// In how many directions in plan the rail leaves the upright standing on
    /// the foot `at`, and its top.
    fn column(&mut self, at: u32, foot: Point3) -> (usize, f64) {
        let off = |point: Point3| plan_distance([point.x, point.y], [foot.x, foot.y]);
        let near: Vec<u32> = (0_u32..)
            .take(self.cloud.points.len())
            .filter(|&index| off(self.point(index)) <= self.outer)
            .collect();
        let held = self.parts(&near, Some(at)).pop().unwrap_or_default();
        let top = held
            .iter()
            .filter(|&&index| off(self.point(index)) <= self.thickness)
            .map(|&index| self.point(index).z)
            .fold(foot.z, f64::max);
        let mut angles: Vec<f64> = held
            .iter()
            .map(|&index| self.point(index))
            // Above a plate it may stand on.
            .filter(|point| off(*point) >= self.thickness && point.z > foot.z + self.thickness)
            .map(|point| (point.y - foot.y).atan2(point.x - foot.x))
            .collect();
        angles.sort_by(f64::total_cmp);
        let Some(&first) = angles.first() else {
            return (0, top);
        };
        let turn = std::f64::consts::TAU;
        let apart = |(a, b): (f64, f64)| b - a > std::f64::consts::FRAC_PI_4;
        let gaps = angles
            .iter()
            .copied()
            .zip(angles.iter().copied().skip(1).chain([first + turn]))
            .filter(|&pair| apart(pair))
            .count();
        // Without a gap the body is all round.
        (gaps.max(if gaps == 0 { 4 } else { 1 }), top)
    }

    /// Whether the part ending at `at` leaves the side of a rail running
    /// past, as a bracket does.
    fn is_bracket(&mut self, at: u32) -> bool {
        let ways = self.ways(at, self.inner + BRANCH + self.inner);
        let link = self.link;
        let band = |from: f64| -> Vec<u32> {
            ways.iter()
                .filter(|(_, way)| (from..from + 2.0 * link).contains(*way))
                .map(|(index, _)| *index)
                .collect()
        };
        let mut from = self.inner;
        let mut before = band(from);
        while from <= self.inner + BRANCH {
            let now = band(from);
            if self.parts(&now, None).len() > 1 {
                let junction = self.middle(&before);
                let back = (junction - self.point(at)).normalize();
                let on = band(from + self.thickness);
                let mut parts = self.parts(&on, None);
                if parts.len() < 2 {
                    parts = self.parts(&now, None);
                }
                let leads: Vec<Vec3> = parts
                    .iter()
                    .map(|part| (self.middle(part) - junction).normalize())
                    .collect();
                let past = leads
                    .iter()
                    .enumerate()
                    .any(|(index, a)| leads[..index].iter().any(|b| a.dot(*b) < -0.8));
                return past && leads.iter().all(|lead| lead.dot(back) < 0.8);
            }
            before = now;
            from += self.link;
        }
        false
    }

    /// An end that is not flat: the middle of its section and the samples of
    /// its cap.
    fn round_end(&self, at: u32, ball: &[u32], leaves: Point3) -> Tip {
        let tip = self.point(at);
        let guess = (tip - leaves).normalize();
        let farthest = |axis: Vec3| {
            ball.iter()
                .map(|&index| (self.point(index) - tip).dot(axis))
                .fold(0.0, f64::max)
        };
        let half = self.thickness;
        let direction = self
            .axis(
                ball,
                tip + guess * farthest(guess),
                guess,
                (half, 2.0 * half),
            )
            .or_else(|| {
                self.axis(
                    ball,
                    tip + guess * farthest(guess),
                    guess,
                    (half / 2.0, half),
                )
            });
        let axis = direction.map_or(guess, |(axis, _)| axis);
        let end = farthest(axis);
        let behind = |index: u32| end - (self.point(index) - tip).dot(axis);
        let section: Vec<u32> = ball
            .iter()
            .copied()
            .filter(|&index| (0.0..=self.thickness).contains(&behind(index)))
            .collect();
        let middle = self.middle(&section);
        let middle = middle + axis * (end - (middle - tip).dot(axis));
        let cap = ball
            .iter()
            .copied()
            .filter(|&index| behind(index) <= self.thickness / 2.0)
            .map(|index| self.point(index))
            .collect();
        Tip {
            at: middle,
            within: self.thickness / 2.0,
            direction,
            face: Face::Round(cap),
            lower: None,
            wide: false,
            crowded: false,
            sure: false,
        }
    }

    /// The axis of the straight rail between two depths behind the plane
    /// through `middle` facing `normal`, and the most its sides slant
    /// against it; `None` where it is not straight there.
    fn axis(
        &self,
        ball: &[u32],
        middle: Point3,
        normal: Vec3,
        (from, to): (f64, f64),
    ) -> Option<(Vec3, f64)> {
        let sides: Vec<Vec3> = ball
            .iter()
            .filter(|&&index| {
                let behind = (middle - self.point(index)).dot(normal);
                behind > from + FLAT && behind <= to
            })
            .map(|&index| self.cloud.normals[self.cloud.on[index as usize] as usize])
            .filter(|side| side.length_squared() > 0.5 && side.dot(normal).abs() < 0.95)
            .collect();
        let mut sum = [[0.0; 3]; 3];
        for side in &sides {
            let side = side.to_array();
            for (row, a) in sum.iter_mut().zip(side) {
                for (held, b) in row.iter_mut().zip(side) {
                    *held += a * b;
                }
            }
        }
        let (values, vectors) = own_directions(sum);
        let least = (0..3).min_by(|&a, &b| values[a].total_cmp(&values[b]))?;
        let whole: f64 = values.iter().sum();
        // Sides facing one way only leave the axis open.
        let second = whole - values[least] - values.iter().copied().fold(0.0, f64::max);
        if whole <= 0.0 || second < 0.02 * whole {
            return None;
        }
        let [x, y, z] = vectors[least];
        let axis = Vec3::new(x, y, z).normalize();
        let axis = if axis.dot(normal) < 0.0 { -axis } else { axis };
        let slant = sides
            .iter()
            .map(|side| side.dot(axis).abs())
            .fold(0.0, f64::max);
        (slant <= STRAIGHT && axis.dot(normal) > 0.1).then_some((axis, slant))
    }
}

/// The centroid of a plane face and its greatest width; `None` for one
/// without area.
fn centre(triangles: &[Triangle]) -> Option<(Point3, f64)> {
    let origin = triangles.first()?[0];
    let (mut area, mut moment) = (0.0, Vec3::new(0.0, 0.0, 0.0));
    for [a, b, c] in triangles {
        let one = (*b - *a).cross(*c - *a).length() / 2.0;
        area += one;
        moment += ((*a - origin) + (*b - origin) + (*c - origin)) * (one / 3.0);
    }
    let corners: Vec<Vec3> = triangles
        .iter()
        .flatten()
        .map(|corner| *corner - origin)
        .collect();
    (area > 0.0).then(|| (origin + moment / area, widest(&corners)))
}

/// The greatest distance between two of `points`.
fn widest(points: &[Vec3]) -> f64 {
    points
        .iter()
        .enumerate()
        .flat_map(|(index, a)| points[..index].iter().map(move |b| (*a - *b).length()))
        .fold(0.0, f64::max)
}

/// The eigenvalues and unit eigenvectors of a symmetric matrix, by Jacobi
/// rotations.
#[allow(clippy::needless_range_loop)]
fn own_directions(mut matrix: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut vectors = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..32 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if matrix[p][q].abs() <= f64::MIN_POSITIVE {
                continue;
            }
            let angle = 0.5 * (2.0 * matrix[p][q]).atan2(matrix[q][q] - matrix[p][p]);
            let (sin, cos) = angle.sin_cos();
            for row in &mut matrix {
                let (a, b) = (row[p], row[q]);
                (row[p], row[q]) = (cos * a - sin * b, sin * a + cos * b);
            }
            for column in 0..3 {
                let (a, b) = (matrix[p][column], matrix[q][column]);
                (matrix[p][column], matrix[q][column]) = (cos * a - sin * b, sin * a + cos * b);
            }
            for axis in 0..3 {
                let (a, b) = (vectors[p][axis], vectors[q][axis]);
                (vectors[p][axis], vectors[q][axis]) = (cos * a - sin * b, sin * a + cos * b);
            }
        }
    }
    ([matrix[0][0], matrix[1][1], matrix[2][2]], vectors)
}
