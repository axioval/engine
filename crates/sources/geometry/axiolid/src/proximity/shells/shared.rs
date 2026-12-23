//! The volume two unions of closed solids share (#536).
//!
//! What a body of items `A_i` shares with one of items `B_j` is the union of
//! the pieces `A_i & B_j`, so it is bounded as any union is
//! ([`union_bounds`]): from the pieces' volumes and what every two of them
//! share. The kernel measures a piece. What two pieces share is the common
//! part of three solids, where they have one in common, `X & Y & Z` with `Y`
//! and `Z` two items of one body, and that the kernel does not measure. It is
//! bounded two ways:
//!
//! - It is no more than any two of the three share, and no less than two of
//!   those volumes together less the solid they are both in:
//!   `|X & Y & Z| >= |X & Y| + |Y & Z| - |Y|`, for each of the three. Where
//!   `Z` lies in `Y`, or `Y` in `X`, both are the same number: an item
//!   inside another adds nothing, and a room holding a table counts what its
//!   leg shares with its top once.
//! - Where `Y` and `Z` are convex, their common part `P` is built and
//!   measured against `X`. `P` is computed in rounded arithmetic, so it is
//!   not taken for `Y & Z`: the volume it has outside either, and the volume
//!   of `Y & Z` it leaves out, are certified by the kernel and widen the
//!   result.
//!
//! Two pieces with no solid in common share at most what any two of their
//! four solids do, and at least nothing.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use axiolid_core::Point3;
use axiolid_inspect::enclosed_volume;
use axiolid_mesh::TriMesh;

use super::{SUM_MARGIN, Solid, WIDE_VOLUME, shared_volume, union_bounds};

type Bounds = (f64, f64);

/// More pairs of pieces than this are not compared: their volumes alone
/// then bound the union, from the largest to the sum.
const MOST_PAIRS: usize = 2048;

/// Faces of a convex solid cut from another at most.
const MOST_FACES: usize = 64;

/// How far a corner may lie from a plane and be on it, in metres.
const ON_PLANE: f64 = 1e-10;

/// The closed solids one body is the union of, with what they share with one
/// another.
pub(crate) struct Union<'a> {
    pub(crate) solids: Vec<Solid<'a>>,
    pub(crate) among: Arc<Among>,
}

/// What two items of one body share, each pair measured once, when first
/// asked, for every body its body is paired with. An index names an item of
/// the body the value is kept for.
#[derive(Debug, Default)]
pub(crate) struct Among(Mutex<BTreeMap<(usize, usize), Arc<Pair>>>);

#[derive(Debug, Default)]
struct Pair {
    overlap: OnceLock<Option<Bounds>>,
    built: OnceLock<Option<Built>>,
}

impl Among {
    fn pair(&self, one: usize, other: usize) -> Arc<Pair> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry((one.min(other), one.max(other)))
            .or_default()
            .clone()
    }

    /// The volume two of the body's `solids` share; `None` where the kernel
    /// refuses them.
    pub(super) fn overlap(&self, solids: &[Solid<'_>], one: usize, other: usize) -> Option<Bounds> {
        let (first, second) = (&solids[one.min(other)], &solids[one.max(other)]);
        if first.apart(second) {
            return Some((0.0, 0.0));
        }
        *self
            .pair(one, other)
            .overlap
            .get_or_init(|| shared_volume(first.mesh, second.mesh).ok())
    }
}

/// What an item of one body, by its index, shares with one of another.
pub(crate) type Piece = (usize, usize, Bounds);

/// What every item of `one` shares with every item of `other` whose box it
/// meets. `None` where the kernel refuses a pair.
pub(crate) fn pieces(one: &Union<'_>, other: &Union<'_>) -> Option<Vec<Piece>> {
    let mut pieces = Vec::new();
    for (i, one) in one.solids.iter().enumerate() {
        for (j, other) in other.solids.iter().enumerate() {
            if !one.apart(other) {
                let volume = shared_volume(one.mesh, other.mesh).ok()?;
                pieces.push((i, j, volume));
            }
        }
    }
    Some(pieces)
}

/// The volume the unions of `first` and of `second` share, certified, from
/// the `pieces` their items share. `None` where the kernel refuses two items
/// of one body.
pub(crate) fn shared_union(one: &Union<'_>, other: &Union<'_>, pieces: &[Piece]) -> Option<Bounds> {
    let (first, second) = (one.solids.as_slice(), other.solids.as_slice());
    let volumes: Vec<Bounds> = pieces.iter().map(|piece| piece.2).collect();
    if pieces.len() * pieces.len().saturating_sub(1) / 2 > MOST_PAIRS {
        let largest = volumes.iter().map(|volume| volume.0).fold(0.0, f64::max);
        let sum: f64 = volumes.iter().map(|volume| volume.1).sum();
        return Some((largest, sum * (1.0 + SUM_MARGIN)));
    }
    let sides = [Side(one), Side(other)];
    let mut shared = Vec::new();
    for (n, &(i, j, one)) in pieces.iter().enumerate() {
        for (m, &(k, l, other)) in pieces.iter().enumerate().skip(n + 1) {
            let common = if i == k {
                sides[1].with(&first[i], (j, one), (l, other))?
            } else if j == l {
                sides[0].with(&second[j], (i, one), (k, other))?
            } else {
                let upper = [sides[0].overlap(i, k)?, sides[1].overlap(j, l)?, one, other]
                    .iter()
                    .map(|volume| volume.1)
                    .fold(f64::INFINITY, f64::min);
                (0.0, upper)
            };
            if common.1 > 0.0 {
                shared.push((n, m, common));
            }
        }
    }
    Some(union_bounds(&volumes, &shared))
}

/// The items of one of the two bodies.
struct Side<'a>(&'a Union<'a>);

/// The common part of two items as built, and how far it is off: the volume
/// it has beyond them and the volume of theirs it leaves out, at most.
#[derive(Debug)]
struct Built {
    mesh: TriMesh,
    beyond: f64,
    missing: f64,
}

impl Side<'_> {
    /// The volume two of the items share.
    fn overlap(&self, one: usize, other: usize) -> Option<Bounds> {
        self.0.among.overlap(&self.0.solids, one, other)
    }

    /// The volume two items share with `solid` in common, each given with
    /// what it shares with `solid` alone.
    fn with(
        &self,
        solid: &Solid<'_>,
        (one, first): (usize, Bounds),
        (other, second): (usize, Bounds),
    ) -> Option<Bounds> {
        let both = self.overlap(one, other)?;
        let solids = &self.0.solids;
        let (y, z) = (solids[one].volume, solids[other].volume);
        let upper = first.1.min(second.1).min(both.1);
        let lower = [
            first.0 + both.0 - y.1,
            second.0 + both.0 - z.1,
            first.0 + second.0 - solid.volume.1,
        ]
        .into_iter()
        .fold(0.0, f64::max);
        // The differences round by less than this of what they are taken of.
        let margin = SUM_MARGIN * (y.1 + z.1 + solid.volume.1);
        let lower = (lower - margin).max(0.0);
        if upper - lower <= WIDE_VOLUME {
            return Some((lower.min(upper), upper));
        }
        let pair = self.0.among.pair(one, other);
        let built = pair
            .built
            .get_or_init(|| Built::new(&solids[one.min(other)], &solids[one.max(other)], both));
        let Some(measured) = built
            .as_ref()
            .and_then(|built| Some((built, shared_volume(&built.mesh, solid.mesh).ok()?)))
        else {
            return Some((lower, upper));
        };
        let (built, volume) = measured;
        let narrowed = (
            lower.max(volume.0 - built.beyond),
            upper.min(volume.1 + built.missing),
        );
        Some(if narrowed.0 <= narrowed.1 {
            narrowed
        } else {
            (lower, upper)
        })
    }
}

impl Built {
    fn new(one: &Solid<'_>, other: &Solid<'_>, both: Bounds) -> Option<Self> {
        let mesh = common(one.mesh, other.mesh)?;
        let volume = enclosed_volume(&mesh).ok()?;
        let in_one = shared_volume(&mesh, one.mesh).ok()?;
        let in_other = shared_volume(&mesh, other.mesh).ok()?;
        let beyond = (volume.upper - in_one.0).max(0.0) + (volume.upper - in_other.0).max(0.0);
        // What it holds of the common part is all but what it has beyond.
        let missing = (both.1 - (volume.lower - beyond)).max(0.0);
        let margin = SUM_MARGIN * volume.upper;
        Some(Self {
            mesh,
            beyond: beyond + margin,
            missing: missing + margin,
        })
    }
}

type Point = [f64; 3];

/// Planes with their outward unit normal, `n . x <= d` inside.
type Plane = (Point, f64);

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The triangles of a mesh and its faces' planes, wound outward; `None`
/// unless it is convex, to within [`ON_PLANE`], with few faces.
fn convex(mesh: &TriMesh) -> Option<(Vec<Vec<Point>>, Vec<Plane>)> {
    let triangles = crate::geometry::triangles(mesh);
    let outward = crate::face_normals::signed_volume(&triangles) > 0.0;
    let mut faces = Vec::with_capacity(triangles.len());
    let mut planes: Vec<Plane> = Vec::new();
    for triangle in triangles {
        let [a, mut b, mut c] = triangle.map(|corner| corner.to_array());
        if !outward {
            std::mem::swap(&mut b, &mut c);
        }
        let normal = cross(sub(b, a), sub(c, a));
        let length = dot(normal, normal).sqrt();
        if length <= 0.0 {
            return None;
        }
        let normal = normal.map(|value| value / length);
        let level = dot(normal, a);
        let known = planes
            .iter()
            .any(|(other, at)| dot(*other, normal) > 1.0 - 1e-12 && (at - level).abs() <= ON_PLANE);
        if !known {
            if planes.len() == MOST_FACES
                || mesh
                    .positions
                    .iter()
                    .any(|point| dot(normal, point.to_array()) > level + ON_PLANE)
            {
                return None;
            }
            planes.push((normal, level));
        }
        faces.push(vec![a, b, c]);
    }
    Some((faces, planes))
}

/// The common part of two convex solids as a closed mesh, near enough: what
/// it is off by is measured, not assumed ([`Built`]). `None` where one is
/// not convex or nothing is left.
fn common(one: &TriMesh, other: &TriMesh) -> Option<TriMesh> {
    let (mut faces, _) = convex(one)?;
    let (_, planes) = convex(other)?;
    for plane in planes {
        faces = clipped(&faces, plane)?;
    }
    // Every face as a fan about its middle, corners shared bit for bit.
    let mut positions: Vec<Point3> = Vec::new();
    let mut known: BTreeMap<[u64; 3], u32> = BTreeMap::new();
    let mut indices = Vec::new();
    let mut place = |point: Point| {
        *known
            .entry(point.map(|value| (value + 0.0).to_bits()))
            .or_insert_with(|| {
                positions.push(Point3::from_array(point));
                u32::try_from(positions.len() - 1).unwrap_or(u32::MAX)
            })
    };
    for face in &faces {
        let ring: Vec<u32> = face.iter().map(|point| place(*point)).collect();
        if let [a, b, c] = ring[..] {
            indices.extend([a, b, c]);
            continue;
        }
        let middle = place(middle(face));
        for (index, from) in ring.iter().enumerate() {
            indices.extend([middle, *from, ring[(index + 1) % ring.len()]]);
        }
    }
    Some(TriMesh::new(positions, indices))
}

#[allow(clippy::cast_precision_loss)] // a face's few corners
fn middle(points: &[Point]) -> Point {
    std::array::from_fn(|axis| {
        points.iter().map(|point| point[axis]).sum::<f64>() / points.len() as f64
    })
}

/// The part of a convex solid under a plane, given and returned as faces;
/// `None` where nothing is left.
fn clipped(faces: &[Vec<Point>], (normal, level): Plane) -> Option<Vec<Vec<Point>>> {
    let height = |point: &Point| {
        let height = dot(normal, *point) - level;
        if height.abs() <= ON_PLANE {
            0.0
        } else {
            height
        }
    };
    let corners = || faces.iter().flatten();
    if !corners().any(|corner| height(corner) > 0.0) {
        return Some(faces.to_vec());
    }
    if !corners().any(|corner| height(corner) < 0.0) {
        return None;
    }
    let mut kept = Vec::new();
    let mut cap: Vec<Point> = Vec::new();
    let mut on = |point: Point| {
        if !cap.contains(&point) {
            cap.push(point);
        }
    };
    for face in faces {
        let mut ring: Vec<Point> = Vec::with_capacity(face.len() + 1);
        for (index, from) in face.iter().enumerate() {
            let to = &face[(index + 1) % face.len()];
            let (here, there) = (height(from), height(to));
            if here <= 0.0 {
                ring.push(*from);
                if here == 0.0 {
                    on(*from);
                }
            }
            if here * there < 0.0 {
                // From the lower end, so both faces at the edge meet in one
                // point.
                let (low, high, under, over) = if here < 0.0 {
                    (from, to, here, there)
                } else {
                    (to, from, there, here)
                };
                let t = under / (under - over);
                let point = std::array::from_fn(|axis| low[axis] + t * (high[axis] - low[axis]));
                ring.push(point);
                on(point);
            }
        }
        // A face left with an edge or a corner alone bounds nothing.
        if ring.len() >= 3 && ring.iter().any(|point| height(point) < 0.0) {
            kept.push(ring);
        }
    }
    if cap.len() < 3 {
        return None;
    }
    let centre = middle(&cap);
    let helper = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = cross(normal, helper);
    let v = cross(normal, u);
    let angle = |point: &Point| {
        let from = sub(*point, centre);
        dot(from, v).atan2(dot(from, u))
    };
    cap.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
    kept.push(cap);
    Some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proximity::shells::shells;

    /// Closed boxes side by side in one mesh.
    fn boxes(all: &[([f64; 3], [f64; 3])]) -> TriMesh {
        let (mut positions, mut indices) = (Vec::new(), Vec::new());
        for ([x0, y0, z0], [x1, y1, z1]) in all {
            let first = u32::try_from(positions.len()).unwrap();
            for z in [z0, z1] {
                positions.extend(
                    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|[x, y]| Point3::new(*x, *y, *z)),
                );
            }
            indices.extend(
                [
                    0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3,
                    7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
                ]
                .map(|index: u32| index + first),
            );
        }
        TriMesh::new(positions, indices)
    }

    /// What a body's items share is measured for the first body it is paired
    /// with and read for every other, with the bounds each pair has alone.
    #[test]
    fn a_body_s_items_are_compared_once_for_all_its_pairs() {
        // Three items running into one another, a fourth apart.
        let body = boxes(&[
            ([0.0, 0.0, 0.0], [2.0, 1.0, 1.0]),
            ([1.5, 0.25, 0.25], [4.0, 0.75, 1.5]),
            ([1.0, 0.5, 0.5], [3.0, 2.0, 1.25]),
            ([9.0, 9.0, 0.0], [10.0, 10.0, 1.0]),
        ]);
        let kept = shells(&body).unwrap();
        let measured = || {
            let pairs = kept.union().among.0.lock().unwrap().clone();
            pairs
                .into_iter()
                .filter(|(_, pair)| pair.overlap.get().is_some())
                .map(|(key, _)| key)
                .collect::<Vec<_>>()
        };
        let mut counts = Vec::new();
        for step in 0..6_u32 {
            let x = 0.5 * f64::from(step);
            let other = boxes(&[
                ([x, 0.125, 0.125], [x + 1.75, 0.875, 0.875]),
                ([x + 0.5, 0.375, 0.0], [x + 1.0, 1.5, 2.0]),
            ]);
            let other = shells(&other).unwrap();
            let pieces = pieces(&kept.union(), &other.union()).unwrap();
            let bounds = shared_union(&kept.union(), &other.union(), &pieces).unwrap();
            let alone = shells(&body).unwrap();
            assert_eq!(
                bounds,
                shared_union(&alone.union(), &other.union(), &pieces).unwrap()
            );
            assert!(bounds.0 > 0.0 && bounds.0 <= bounds.1);
            counts.push(measured());
        }
        assert_eq!(counts.last().unwrap(), &[(0, 1), (0, 2), (1, 2)]);
        // The body's own volume reads the same.
        kept.enclosed().unwrap();
        assert_eq!(&measured(), counts.last().unwrap());
    }
}
