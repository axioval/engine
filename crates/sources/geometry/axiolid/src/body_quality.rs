//! Whether an object's body is closed and in one piece (#660).
//!
//! Corners with equal coordinates are one, as `shell.rs` takes them, so a body
//! written face by face is not open for it. Two faces cross where an edge of
//! one passes through the other by more than a rounding; faces that only touch,
//! as those of two items standing on each other do, do not.

use std::collections::BTreeMap;

use axiolid_core::{Aabb, Point3, Tolerance};
use axiolid_measure::closest_points_on_triangles;
use axiolid_mesh::{TriMesh, audit_mesh};
use axiolid_spatial::{Bvh, SpatialItem};
use axioval_engine::{BodyQuality, TriangleCountError};
use axioval_ir::{Evidence, ObjectId};

use crate::derived_relationships::inside;
use crate::geometry::AxiolidGeometry;
use crate::shell::{Piece, pieces, root, welded_corners};

/// Nearer than this two faces touch.
const TOUCHING: f64 = 1.0e-6;

/// The most pairs of faces compared.
const MOST: usize = 5_000_000;

type Corners = [Point3; 3];

/// The body as one mesh, its pieces' joined.
fn whole(geometry: &AxiolidGeometry, object: &ObjectId) -> Result<TriMesh, TriangleCountError> {
    let (mut positions, mut indices) = (Vec::new(), Vec::new());
    for piece in geometry.pieces(object) {
        if let Some((_, reason)) = geometry.unmeasured_of(piece) {
            return Err(TriangleCountError::Unavailable(message!(
                "{object} has a body that was not meshed: {reason}",
                object,
                reason
            )));
        }
        let mesh = geometry
            .mesh(piece)
            .ok_or_else(|| TriangleCountError::UnknownObject(object.clone()))?;
        let from = u32::try_from(positions.len()).map_err(|_| too_large(object))?;
        positions.extend_from_slice(&mesh.positions);
        indices.extend(mesh.indices.iter().map(|index| index + from));
    }
    Ok(TriMesh::new(positions, indices))
}

fn too_large(object: &ObjectId) -> TriangleCountError {
    TriangleCountError::Unavailable(message!(
        "the mesh of {object} has too many faces to compare",
        object
    ))
}

/// The edges used more often one way than the other, faces repeating a corner
/// left out.
fn open_edges(corners: &[[u32; 3]]) -> usize {
    let mut uses: BTreeMap<(u32, u32), i64> = BTreeMap::new();
    for &[a, b, c] in corners {
        if a == b || b == c || c == a {
            continue;
        }
        for (from, to) in [(a, b), (b, c), (c, a)] {
            let (key, way) = if from < to {
                ((from, to), 1)
            } else {
                ((to, from), -1)
            };
            *uses.entry(key).or_default() += way;
        }
    }
    uses.values().filter(|uses| **uses != 0).count()
}

/// Whether an edge of `one` passes through `other`, clear of its rim, or runs
/// through a rim that `level` says the surface carries on flat from.
#[allow(clippy::many_single_char_names)] // The usual names of corners.
fn pierces(one: Corners, other: Corners, level: &impl Fn(usize) -> bool) -> bool {
    let [a, b, c] = other;
    let normal = (b - a).cross(c - a);
    let size = normal.length();
    if size <= 0.0 {
        return false;
    }
    let height = |p: Point3| (p - a).dot(normal) / size;
    (0..3).any(|index| {
        let (p, q) = (one[index], one[(index + 1) % 3]);
        let (from, to) = (height(p), height(q));
        if from.abs() <= TOUCHING || to.abs() <= TOUCHING || (from > 0.0) == (to > 0.0) {
            return false;
        }
        let at = p + (q - p) * (from / (from - to));
        [(a, b), (b, c), (c, a)]
            .iter()
            .enumerate()
            .all(|(edge, &(r, s))| {
                let within = (s - r).cross(at - r).dot(normal) / size / (s - r).length();
                within > TOUCHING || (within >= -TOUCHING && level(edge))
            })
    })
}

/// Whether two faces lie in one plane, facing the same way, and share area.
fn doubled(one: Corners, other: Corners) -> bool {
    let normal = |[a, b, c]: Corners| (b - a).cross(c - a);
    let (n, m) = (normal(one), normal(other));
    let (size, its) = (n.length(), m.length());
    if size <= 0.0 || its <= 0.0 || n.dot(m) <= 0.0 {
        return false;
    }
    let off = |p: Point3| ((p - one[0]).dot(n) / size).abs();
    if other.iter().any(|corner| off(*corner) > TOUCHING) {
        return false;
    }
    // No edge of either has the other all on its outer side.
    let apart = |ring: Corners, points: Corners, up: axiolid_core::Vec3, length: f64| {
        (0..3).any(|index| {
            let (r, s) = (ring[index], ring[(index + 1) % 3]);
            let edge = (s - r).length();
            points
                .iter()
                .all(|p| (s - r).cross(*p - r).dot(up) / length / edge <= TOUCHING)
        })
    };
    !apart(one, other, n, size) && !apart(other, one, m, its)
}

/// Which edges of each face the surface carries on flat from.
fn level_edges(corners: &[[u32; 3]], faces: &[Corners]) -> Vec<[bool; 3]> {
    let mut around: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (face, &[a, b, c]) in corners.iter().enumerate() {
        for (from, to) in [(a, b), (b, c), (c, a)] {
            around
                .entry((from.min(to), from.max(to)))
                .or_default()
                .push(face);
        }
    }
    let normal = |face: usize| {
        let [a, b, c] = faces[face];
        let normal = (b - a).cross(c - a);
        normal * (1.0 / normal.length().max(f64::MIN_POSITIVE))
    };
    corners
        .iter()
        .enumerate()
        .map(|(face, &[a, b, c])| {
            [(a, b), (b, c), (c, a)].map(|(from, to)| {
                around[&(from.min(to), from.max(to))]
                    .iter()
                    .any(|&other| other != face && normal(other).dot(normal(face)) > 1.0 - 1.0e-12)
            })
        })
        .collect()
}

/// Joins two pieces.
fn join(parent: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(parent, a), root(parent, b));
    parent[b.max(a)] = a.min(b);
}

/// What lies within a closed piece is a hollow of it, or in its material:
/// either way none of its own.
fn join_hollows(
    mesh: &TriMesh,
    (surfaces, faces): (&[Piece], &[Corners]),
    touch: &mut [Vec<usize>; 2],
) -> Result<(), TriangleCountError> {
    for (index, piece) in surfaces.iter().enumerate() {
        let point = faces[piece.triangles[0]][0];
        for (other, around) in surfaces.iter().enumerate() {
            if other == index
                || !around.closed
                || root(&mut touch[1], index) == root(&mut touch[1], other)
                || !(around.z.0 < point.z && point.z < around.z.1)
            {
                continue;
            }
            let shell = TriMesh::new(
                mesh.positions.clone(),
                around
                    .triangles
                    .iter()
                    .flat_map(|face| mesh.indices[3 * face..3 * face + 3].iter().copied())
                    .collect(),
            );
            if inside(&shell, point).map_err(TriangleCountError::Unavailable)? {
                for parent in touch.iter_mut() {
                    join(parent, index, other);
                }
            }
        }
    }
    Ok(())
}

/// The body's defects.
pub(crate) fn measure(
    geometry: &AxiolidGeometry,
    object: &ObjectId,
    evidence: Evidence,
    deviation: f64,
) -> Result<BodyQuality, TriangleCountError> {
    let mesh = whole(geometry, object)?;
    let unread =
        || TriangleCountError::Unavailable(message!("the mesh of {object} cannot be read", object));
    let tolerance = Tolerance::new(1.0e-9, 1.0e-9).map_err(|_| unread())?;
    let health = audit_mesh(&mesh, tolerance);
    if !health.is_surface_usable() {
        return Err(unread());
    }
    let corners = welded_corners(&mesh).ok_or_else(unread)?;
    let surfaces = pieces(&mesh).ok_or_else(unread)?;
    let faces: Vec<Corners> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|face| face.map(|at| mesh.positions[at as usize]))
        .collect();
    let mut piece_of = vec![0; faces.len()];
    for (index, piece) in surfaces.iter().enumerate() {
        for &face in &piece.triangles {
            piece_of[face] = index;
        }
    }
    let boxes = faces.iter().enumerate().map(|(face, [a, b, c])| {
        let mut bounds = Aabb::from_point(*a);
        bounds.extend(*b);
        bounds.extend(*c);
        SpatialItem { key: face, bounds }
    });
    let near = TOUCHING + 2.0 * deviation;
    let pairs = Bvh::build(boxes.collect::<Vec<_>>())
        .pairs_within_distance(near)
        .pairs;
    if pairs.len() > MOST {
        return Err(too_large(object));
    }
    let level = level_edges(&corners, &faces);
    let mut crossings = 0;
    // Pieces that touch, and those that may within the deviation.
    let mut touch = [(); 2].map(|()| (0..surfaces.len()).collect::<Vec<usize>>());
    for pair in pairs {
        let (one, other) = (pair.a, pair.b);
        let (own, its) = (faces[one], faces[other]);
        if !corners[one]
            .iter()
            .any(|corner| corners[other].contains(corner))
            && (pierces(own, its, &|edge| level[other][edge])
                || pierces(its, own, &|edge| level[one][edge]))
            || doubled(own, its)
        {
            crossings += 1;
        }
        let (a, b) = (piece_of[one], piece_of[other]);
        if root(&mut touch[0], a) != root(&mut touch[0], b)
            || root(&mut touch[1], a) != root(&mut touch[1], b)
        {
            // A face without area has none nearer than its neighbours'.
            let Ok(closest) = closest_points_on_triangles(own, its) else {
                continue;
            };
            let apart = closest.distance_squared.sqrt();
            for (parent, within) in touch.iter_mut().zip([near, TOUCHING]) {
                if apart <= within {
                    join(parent, a, b);
                }
            }
        }
    }
    join_hollows(&mesh, (&surfaces, &faces), &mut touch)?;
    let count = |number: usize| u64::try_from(number).map_err(|_| too_large(object));
    let [least, most] = touch.map(|mut parent| {
        (0..surfaces.len())
            .filter(|&index| root(&mut parent, index) == index)
            .count()
    });
    Ok(BodyQuality {
        object: object.clone(),
        closed: surfaces.iter().all(|piece| piece.closed),
        open_edges: count(open_edges(&corners))?,
        pieces: (count(least)?, count(most)?),
        crossings: (
            // Chords cross where the curves they stand for need not.
            if deviation > 0.0 { 0 } else { crossings },
            crossings,
        ),
        flat_faces: count(health.degenerate_triangles)?,
        evidence,
    })
}
