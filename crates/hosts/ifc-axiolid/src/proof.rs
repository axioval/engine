//! Proof that the mesh of a planar boolean is the boolean (#548).
//!
//! # The question
//!
//! A boolean of planar operands (a wall less its rectangular openings, clipped
//! by its roof) is declared exact, and asking the compiler to measure its
//! mesh against the exact compiler's result takes several times as long as
//! meshing it (#306). So nothing told a wrong mesh: a clip that stopped
//! halfway up a tall wall (#412) left metres of material in an exact body.
//!
//! # The proof
//!
//! Let `T` be the boundary of the exact boolean of the operands, oriented
//! outward, and `R` the mesh. `T` consists of pieces of the operands' faces:
//! those with the boolean's inside on one side and its outside on the other.
//! `R` is `T` if
//!
//! 1. `R` is closed: every edge is used as often one way as the other;
//! 2. every triangle of `R` lies on `T` with `T`'s orientation: just inside
//!    it is inside the boolean, just outside it is outside;
//! 3. one point inside every piece of `T` is covered by `R` exactly once.
//!
//! By 2, `R` is `T`'s pieces, each counted some number of times. That number
//! is the same all over a piece: where it changed, `R` would have an edge
//! within the piece, and by 1 it has none. By 3 it is one everywhere. No
//! volume or area is compared, so no error is too small or too well balanced
//! to show: a missing face leaves `R` open; an extra sheet has the same on
//! both sides, a moved vertex takes its triangles off `T`, and a second
//! shell covers a piece twice.
//!
//! # Deciding it
//!
//! The operands are compiled alone, which is closed form for all but
//! half-spaces; those are built here to reach well past everything, however
//! deep the compiler cut. A triangle (of `R` for 2, of an operand for 3) is
//! cut along every segment in which an operand's face crosses its plane. On
//! a piece no such segment crosses, each operand is the same all over, on
//! either side, so its winding number about one point decides the piece; the
//! boolean's operators combine them. Faces in the piece's own plane count
//! for the two sides with opposite signs.
//!
//! # What it cannot see
//!
//! - Anything within [`super::ON_SURFACE`] (1 nm), plus the rounding of the
//!   coordinates: points that near are one, triangles no higher than that are
//!   skipped, and so is a part of the body no thicker. Exact evidence allows
//!   for as much.
//! - An error of the operands' own meshes. They are extrusions, blocks,
//!   authored meshes and planar B-reps, compiled without a boolean.
//! - Whether the graph is what the file states.
//!
//! The other way round, material no thicker than that is no part of the
//! boolean here, though exact arithmetic on the coordinates may keep it: a
//! skin of a picometre that an opening leaves across a doorway, starting that
//! much inside the wall's face, is a face the boolean lacks.
//!
//! A mesh that is not proven is not thereby wrong: an operand that is no
//! closed solid, or pieces past the budget, are not decided. The caller then
//! compiles the boolean again without such skins and proves that, or asks for
//! the compiler's report.

use std::collections::HashMap;

use axiolid_construct::half_space::{
    BoundaryPrism, SlabDepth, bounded_half_space_prism, for_subject,
};
use axiolid_construct::profile::{Rings, profile_rings};
use axiolid_core::{BooleanOperator, Point3, Transform3};
use axiolid_curve::Curve2;
use axiolid_mesh::TriMesh;
use axiolid_mesh_compile_contract::MeshCompiler;
use axiolid_model::{GeometryGraph, GeometryNode, NodeId, SolidOperation};

use super::{
    Compiler, ExecutionOptions, ON_SURFACE, TOLERANCE, cross, dot, placement_rounding, sub,
};

type Point = [f64; 3];

/// Solid angles summed before giving up, which bounds the time one body may
/// take (about 20 ns each).
const MOST_WORK: usize = 50_000_000;

/// Why a mesh is not proven to be its boolean.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unproven {
    /// An edge is not used as often one way as the other.
    Open,
    /// A triangle is no part of the boolean's surface, or faces the wrong
    /// way: material the boolean lacks, or a sheet within or outside it.
    Extra,
    /// A part of the boolean's surface is not covered exactly once.
    Missing,
    /// An operand is none this reads: no closed solid, or of another kind.
    Operand,
    /// A winding number is no whole number.
    Unclear,
    /// More work than one body may take.
    Budget,
}

/// A triangle with what it is tested by.
#[derive(Clone, Copy, Debug)]
struct Face {
    corners: [Point; 3],
    normal: Point,
    low: Point,
    high: Point,
}

impl Unproven {
    /// What is not shown, as a reason names it.
    pub(super) fn words(self) -> &'static str {
        match self {
            Self::Open => "it is not closed",
            Self::Extra => "it has a face the boolean lacks",
            Self::Missing => "a face of the boolean is missing or doubled",
            Self::Operand => "an operand is no closed solid",
            Self::Unclear => "whether a face belongs to it is not clear",
            Self::Budget => "it has too many faces to follow",
        }
    }
}

impl Face {
    /// `None` for a triangle no higher than `slack`.
    fn new(corners: [Point; 3], slack: f64) -> Option<Self> {
        let [a, b, c] = corners;
        let across = cross(sub(b, a), sub(c, a));
        let twice = dot(across, across).sqrt();
        let longest = [sub(b, a), sub(c, b), sub(a, c)]
            .into_iter()
            .map(|side| dot(side, side))
            .fold(0.0, f64::max)
            .sqrt();
        // Not `<=`, so that a corner that is no number is refused later.
        if twice <= slack * longest {
            return None;
        }
        Some(Self {
            corners,
            normal: across.map(|value| value / twice),
            low: std::array::from_fn(|axis| a[axis].min(b[axis]).min(c[axis])),
            high: std::array::from_fn(|axis| a[axis].max(b[axis]).max(c[axis])),
        })
    }

    fn level(&self, point: Point) -> f64 {
        dot(self.normal, sub(point, self.corners[0]))
    }

    /// Whether one of the two lies in the other's plane. The one that tells
    /// is the larger: the normal of a triangle a fraction of a micrometre
    /// high is only known to a few billionths.
    fn flush(&self, other: &Self, slack: f64) -> bool {
        self.corners
            .iter()
            .all(|corner| other.level(*corner).abs() <= slack)
            || other
                .corners
                .iter()
                .all(|corner| self.level(*corner).abs() <= slack)
    }

    fn apart(&self, other: &Self, slack: f64) -> bool {
        (0..3).any(|axis| {
            self.low[axis] > other.high[axis] + slack || other.low[axis] > self.high[axis] + slack
        })
    }
}

/// What the boolean is made of, its operands by their place.
#[derive(Debug)]
enum Solid {
    Operand(usize),
    Boolean(BooleanOperator, Box<Solid>, Box<Solid>),
    Union(Vec<Solid>),
}

impl Solid {
    fn holds(&self, inside: &[bool]) -> Option<bool> {
        Some(match self {
            Self::Operand(operand) => inside[*operand],
            Self::Boolean(operator, left, right) => {
                let (left, right) = (left.holds(inside)?, right.holds(inside)?);
                match operator {
                    BooleanOperator::Union => left || right,
                    BooleanOperator::Intersection => left && right,
                    BooleanOperator::Difference => left && !right,
                    BooleanOperator::SymmetricDifference => left != right,
                    _ => return None,
                }
            }
            Self::Union(members) => {
                let mut held = false;
                for member in members {
                    held |= member.holds(inside)?;
                }
                held
            }
        })
    }
}

/// The solid angle of a triangle about the origin, signed.
fn solid_angle([a, b, c]: [Point; 3]) -> f64 {
    let [la, lb, lc] = [a, b, c].map(|corner| dot(corner, corner).sqrt());
    let numerator = dot(a, cross(b, c));
    let denominator = la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb;
    2.0 * numerator.atan2(denominator)
}

/// The angle a triangle in the plane of `normal` turns about the origin in
/// it: a full turn where it holds the origin, none where it does not.
///
/// A side two triangles share is read from the same end for both and counts
/// with opposite signs, so a sheet of them turns as its outline does although
/// the origin lies on a side within it.
fn angle_within(normal: Point, corners: [Point; 3]) -> f64 {
    (0..3)
        .map(|index| {
            let (from, to) = (corners[index], corners[(index + 1) % 3]);
            let along = from.partial_cmp(&to) != Some(std::cmp::Ordering::Greater);
            let (from, to) = if along { (from, to) } else { (to, from) };
            let across = [
                from[1] * to[2] - from[2] * to[1],
                from[2] * to[0] - from[0] * to[2],
                from[0] * to[1] - from[1] * to[0],
            ];
            let angle = dot(normal, across).atan2(dot(from, to));
            if along { angle } else { -angle }
        })
        .sum()
}

struct Proof {
    operands: Vec<Vec<Face>>,
    solid: Solid,
    /// Points this near are one.
    slack: f64,
    work: std::cell::Cell<usize>,
}

/// One convex piece of a triangle, the corners in order.
type Piece = Vec<Point>;

impl Proof {
    fn spend(&self, work: usize) -> Result<(), Unproven> {
        self.work.set(self.work.get() + work);
        if self.work.get() > MOST_WORK {
            Err(Unproven::Budget)
        } else {
            Ok(())
        }
    }

    /// `face` cut along every segment in which an operand's face crosses
    /// its plane within it.
    fn pieces(&self, face: &Face) -> Result<Vec<Piece>, Unproven> {
        let mut pieces = vec![face.corners.to_vec()];
        for operand in &self.operands {
            self.spend(operand.len() / 8)?;
            for other in operand {
                if face.apart(other, self.slack) {
                    continue;
                }
                let Some((from, to)) = self.crossing(face, other) else {
                    continue;
                };
                let along = sub(to, from);
                let length = dot(along, along).sqrt();
                if length <= self.slack {
                    continue;
                }
                let along = along.map(|value| value / length);
                let across = cross(face.normal, along);
                let mut next = Vec::with_capacity(pieces.len() + 1);
                for piece in pieces {
                    self.spend(1)?;
                    match self.split(&piece, (from, along, across), length) {
                        Some((one, two)) => next.extend([one, two]),
                        None => next.push(piece),
                    }
                }
                pieces = next;
            }
        }
        Ok(pieces)
    }

    /// The segment in which `other` meets the plane of `face`; `None` where
    /// it lies in the plane, off it, or touches it in a point.
    fn crossing(&self, face: &Face, other: &Face) -> Option<(Point, Point)> {
        if face.flush(other, self.slack) {
            return None;
        }
        let levels = other.corners.map(|corner| face.level(corner));
        let sides = levels.map(|level| {
            if level > self.slack {
                1
            } else if level < -self.slack {
                -1
            } else {
                0
            }
        });
        let mut ends = [[0.0; 3]; 2];
        let mut count = 0;
        for index in 0..3 {
            let next = (index + 1) % 3;
            let end = if sides[index] == 0 {
                Some(other.corners[index])
            } else if sides[index] * sides[next] < 0 {
                let share = levels[index] / (levels[index] - levels[next]);
                Some(std::array::from_fn(|axis| {
                    other.corners[index][axis]
                        + share * (other.corners[next][axis] - other.corners[index][axis])
                }))
            } else {
                None
            };
            if let Some(end) = end {
                if count == 2 {
                    // All three corners lie in the plane.
                    return None;
                }
                ends[count] = end;
                count += 1;
            }
        }
        (count == 2).then_some((ends[0], ends[1]))
    }

    /// `piece` cut along the line `from`, `along`, with `across` beside it,
    /// where the first `length` of the line passes through its inside.
    fn split(
        &self,
        piece: &Piece,
        (from, along, across): (Point, Point, Point),
        length: f64,
    ) -> Option<(Piece, Piece)> {
        let beside: Vec<f64> = piece
            .iter()
            .map(|corner| dot(across, sub(*corner, from)))
            .collect();
        if beside.iter().all(|side| *side <= self.slack)
            || beside.iter().all(|side| *side >= -self.slack)
        {
            return None;
        }
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let (mut first, mut last) = (f64::INFINITY, f64::NEG_INFINITY);
        for (index, corner) in piece.iter().enumerate() {
            let next = (index + 1) % piece.len();
            let (here, there) = (beside[index], beside[next]);
            if here >= -self.slack {
                left.push(*corner);
            }
            if here <= self.slack {
                right.push(*corner);
            }
            let mut on = None;
            if here.abs() <= self.slack {
                on = Some(*corner);
            } else if here * there < 0.0 && there.abs() > self.slack {
                let share = here / (here - there);
                let point: Point = std::array::from_fn(|axis| {
                    corner[axis] + share * (piece[next][axis] - corner[axis])
                });
                left.push(point);
                right.push(point);
                on = Some(point);
            }
            if let Some(point) = on {
                let at = dot(along, sub(point, from));
                first = first.min(at);
                last = last.max(at);
            }
        }
        // Only where the segment itself runs inside the piece.
        (last.min(length) - first.max(0.0) > self.slack).then_some((left, right))
    }

    /// Whether the boolean holds what lies just beyond `piece` along
    /// `face`'s normal, and just before it.
    fn sides(&self, face: &Face, at: Point) -> Result<(bool, bool), Unproven> {
        let mut beyond = Vec::with_capacity(self.operands.len());
        let mut before = Vec::with_capacity(self.operands.len());
        for operand in &self.operands {
            self.spend(operand.len())?;
            let (off, on) = self.turns(face, operand, at);
            for (sides, turns) in [(&mut beyond, off + on), (&mut before, off - on)] {
                let whole = turns.round();
                if (turns - whole).abs() > 0.1 || whole < 0.0 {
                    return Err(Unproven::Unclear);
                }
                sides.push(whole > 0.0);
            }
        }
        let held = |sides: &[bool]| self.solid.holds(sides).ok_or(Unproven::Operand);
        Ok((held(&beyond)?, held(&before)?))
    }

    /// The turns of `faces` about `at`, a point of `face`: of those off its
    /// plane, and of those in it as seen from just beyond along its normal
    /// (from the other side they turn the other way).
    fn turns(&self, face: &Face, faces: &[Face], at: Point) -> (f64, f64) {
        let (mut off, mut on) = (0.0, 0.0);
        for other in faces {
            let corners = other.corners.map(|corner| sub(corner, at));
            if face.flush(other, self.slack) {
                on += angle_within(face.normal, corners);
            } else {
                off += solid_angle(corners);
            }
        }
        // A sheet facing the viewer turns half about it, backwards.
        (
            off / (4.0 * std::f64::consts::PI),
            -on / (4.0 * std::f64::consts::PI),
        )
    }

    /// A point inside a convex piece; `None` for one no wider than the slack.
    fn middle(&self, face: &Face, piece: &Piece) -> Option<Point> {
        #[allow(clippy::cast_precision_loss)]
        let count = piece.len() as f64;
        let at: Point = std::array::from_fn(|axis| {
            piece.iter().map(|corner| corner[axis]).sum::<f64>() / count
        });
        let mut nearest = f64::INFINITY;
        for (index, corner) in piece.iter().enumerate() {
            let side = sub(piece[(index + 1) % piece.len()], *corner);
            let length = dot(side, side).sqrt();
            if length <= self.slack {
                continue;
            }
            let inward = cross(face.normal, side);
            nearest = nearest.min(dot(inward, sub(at, *corner)) / length);
        }
        (nearest.is_finite() && nearest > self.slack).then_some(at)
    }

    fn check(&self, mesh: &[Face]) -> Result<(), Unproven> {
        for face in mesh {
            for piece in self.pieces(face)? {
                let Some(at) = self.middle(face, &piece) else {
                    continue;
                };
                if self.sides(face, at)? != (false, true) {
                    return Err(Unproven::Extra);
                }
            }
        }
        for operand in &self.operands {
            for face in operand {
                for piece in self.pieces(face)? {
                    let Some(at) = self.middle(face, &piece) else {
                        continue;
                    };
                    let (beyond, before) = self.sides(face, at)?;
                    if beyond == before {
                        continue;
                    }
                    self.spend(mesh.len())?;
                    let mut covered = 0.0;
                    for other in mesh {
                        if (0..3).any(|axis| {
                            other.low[axis] > at[axis] + self.slack
                                || other.high[axis] < at[axis] - self.slack
                        }) {
                            continue;
                        }
                        covered += self.turns(face, std::slice::from_ref(other), at).1;
                    }
                    // Seen from beyond, a sheet facing there turns half
                    // about the point, backwards.
                    if (covered.abs() - 0.5).abs() > 0.05 {
                        return Err(Unproven::Missing);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Whether every edge is used as often one way as the other.
fn closed(mesh: &TriMesh) -> bool {
    let mut balance: HashMap<(u32, u32), i32> = HashMap::with_capacity(mesh.indices.len());
    for corners in mesh.indices.as_chunks::<3>().0 {
        for index in 0..3 {
            let (from, to) = (corners[index], corners[(index + 1) % 3]);
            if from < to {
                *balance.entry((from, to)).or_default() += 1;
            } else if to < from {
                *balance.entry((to, from)).or_default() -= 1;
            }
        }
    }
    balance.values().all(|count| *count == 0)
}

fn faces(mesh: &TriMesh, origin: Point, slack: f64) -> Option<Vec<Face>> {
    let mut found = Vec::with_capacity(mesh.triangle_count());
    for corners in mesh.indices.as_chunks::<3>().0 {
        let mut points = [[0.0; 3]; 3];
        for (point, index) in points.iter_mut().zip(corners) {
            *point = sub(mesh.positions.get(*index as usize)?.to_array(), origin);
            if !point.iter().all(|value| value.is_finite()) {
                return None;
            }
        }
        found.extend(Face::new(points, slack));
    }
    Some(found)
}

/// An operand as a mesh of its own, or as a half-space to be cut off past
/// everything else.
enum Operand {
    Mesh(TriMesh),
    HalfSpace(NodeId, Transform3),
}

struct Reader<'a> {
    backend: &'a Compiler,
    graph: &'a GeometryGraph,
    options: &'a ExecutionOptions,
    operands: Vec<Operand>,
}

impl Reader<'_> {
    fn solid(&mut self, id: NodeId, transform: &Transform3) -> Result<Solid, Unproven> {
        match self.graph.get(id).ok_or(Unproven::Operand)? {
            GeometryNode::Instance(instance) => {
                self.solid(instance.source, &(*transform * instance.transform))
            }
            GeometryNode::Collection(children) => Ok(Solid::Union(
                children
                    .iter()
                    .map(|child| self.solid(*child, transform))
                    .collect::<Result<_, _>>()?,
            )),
            GeometryNode::SolidOperation(SolidOperation::Boolean {
                left,
                right,
                operator,
            }) => Ok(Solid::Boolean(
                *operator,
                Box::new(self.solid(*left, transform)?),
                Box::new(self.solid(*right, transform)?),
            )),
            GeometryNode::HalfSpace(_)
            | GeometryNode::SolidOperation(
                SolidOperation::BoundedHalfSpace { .. }
                | SolidOperation::BoundedHalfSpaceAlongZ { .. },
            ) => {
                self.operands.push(Operand::HalfSpace(id, *transform));
                Ok(Solid::Operand(self.operands.len() - 1))
            }
            _ => {
                let mesh = self
                    .backend
                    .compile_mesh(self.graph, id, self.options)
                    .map_err(|_| Unproven::Operand)?;
                self.operands.push(Operand::Mesh(moved(mesh, transform)));
                Ok(Solid::Operand(self.operands.len() - 1))
            }
        }
    }

    /// The half-space `id` as a solid reaching past the box from `low` to
    /// `high`, which it is brought into the half-space's own frame for.
    fn half_space(
        &self,
        id: NodeId,
        transform: &Transform3,
        (low, high): (Point3, Point3),
    ) -> Result<TriMesh, Unproven> {
        let refused = |_| Unproven::Operand;
        let inverse = transform.inverse();
        if !inverse.is_finite() {
            return Err(Unproven::Operand);
        }
        let corners: Vec<Point3> = (0..8)
            .map(|corner| {
                inverse.transform_point3(Point3::new(
                    if corner & 1 == 0 { low.x } else { high.x },
                    if corner & 2 == 0 { low.y } else { high.y },
                    if corner & 4 == 0 { low.z } else { high.z },
                ))
            })
            .collect();
        let plane = |id| match self.graph.get(id) {
            Some(GeometryNode::HalfSpace(half_space)) => Ok(*half_space),
            _ => Err(Unproven::Operand),
        };
        let mesh = match self.graph.get(id).ok_or(Unproven::Operand)? {
            GeometryNode::HalfSpace(half_space) => for_subject(
                &TriMesh::new(corners, vec![0, 1, 2]),
                *half_space,
                TOLERANCE,
            )
            .map_err(refused)?,
            GeometryNode::SolidOperation(
                operation @ (SolidOperation::BoundedHalfSpace {
                    half_space,
                    boundary,
                    placement,
                }
                | SolidOperation::BoundedHalfSpaceAlongZ {
                    half_space,
                    boundary,
                    placement,
                }),
            ) => {
                let half_space = plane(*half_space)?;
                let prism = if matches!(operation, SolidOperation::BoundedHalfSpace { .. }) {
                    BoundaryPrism::along_plane_normal(*placement, half_space.boundary, TOLERANCE)
                } else {
                    BoundaryPrism::along_placement_z(*placement, TOLERANCE)
                }
                .map_err(refused)?;
                let rings = match self.graph.get(*boundary) {
                    Some(GeometryNode::Curve2(Curve2::Polyline(line))) => {
                        let mut outer = line.points.clone();
                        if outer.len() > 1 && outer.first() == outer.last() {
                            outer.pop();
                        }
                        Rings {
                            outer,
                            holes: Vec::new(),
                        }
                    }
                    Some(GeometryNode::Profile(profile)) => {
                        profile_rings(profile, TOLERANCE.linear(), TOLERANCE).map_err(refused)?
                    }
                    _ => return Err(Unproven::Operand),
                };
                let reach = corners
                    .iter()
                    .map(|corner| (*corner - half_space.boundary.origin).length())
                    .fold(1.0, f64::max);
                bounded_half_space_prism(
                    &rings,
                    half_space.boundary,
                    prism,
                    half_space.agreement,
                    SlabDepth::Reach(2.0 * reach),
                    TOLERANCE,
                )
                .map_err(refused)?
            }
            _ => return Err(Unproven::Operand),
        };
        Ok(moved(mesh, transform))
    }
}

/// `mesh` placed by `transform`, still facing outward under a mirroring one.
fn moved(mut mesh: TriMesh, transform: &Transform3) -> TriMesh {
    if *transform == Transform3::IDENTITY {
        return mesh;
    }
    for point in &mut mesh.positions {
        *point = transform.transform_point3(*point);
    }
    if transform.matrix3.determinant() < 0.0 {
        for corners in mesh.indices.as_chunks_mut::<3>().0 {
            corners.swap(1, 2);
        }
    }
    mesh
}

/// The box around the points of `meshes`.
fn around<'m>(meshes: impl Iterator<Item = &'m TriMesh>) -> Option<(Point3, Point3)> {
    meshes
        .flat_map(|mesh| &mesh.positions)
        .fold(None, |found, point| {
            Some(match found {
                None => (*point, *point),
                Some((low, high)) => (low.min(*point), high.max(*point)),
            })
        })
}

/// Shows that `mesh` is the boolean node `id` of planar operands, placed as
/// the graph places it.
///
/// # Errors
///
/// What is not shown; the mesh may still be the boolean.
pub(super) fn is_boolean(
    backend: &Compiler,
    graph: &GeometryGraph,
    id: NodeId,
    options: &ExecutionOptions,
    mesh: &TriMesh,
) -> Result<(), Unproven> {
    if !closed(mesh) {
        return Err(Unproven::Open);
    }
    let mut reader = Reader {
        backend,
        graph,
        options,
        operands: Vec::new(),
    };
    let solid = reader.solid(id, &Transform3::IDENTITY)?;
    let bounds = around(
        reader
            .operands
            .iter()
            .filter_map(|operand| match operand {
                Operand::Mesh(mesh) => Some(mesh),
                Operand::HalfSpace(..) => None,
            })
            .chain(std::iter::once(mesh)),
    )
    .ok_or(Unproven::Operand)?;
    let (low, high) = bounds;
    // A half-space ends a whole box past everything else.
    let past = (high - low).max(Point3::splat(1.0));
    let bounds = (low - past, high + past);
    let largest = low.abs().max(high.abs()).max_element();
    let slack = ON_SURFACE + placement_rounding(largest);
    let origin = low.to_array();
    let mut operands = Vec::with_capacity(reader.operands.len());
    for operand in &reader.operands {
        let built;
        let mesh = match operand {
            Operand::Mesh(mesh) => mesh,
            Operand::HalfSpace(id, transform) => {
                built = reader.half_space(*id, transform, bounds)?;
                &built
            }
        };
        if !closed(mesh) {
            return Err(Unproven::Operand);
        }
        operands.push(faces(mesh, origin, slack).ok_or(Unproven::Operand)?);
    }
    let mesh = faces(mesh, origin, slack).ok_or(Unproven::Open)?;
    Proof {
        operands,
        solid,
        slack,
        work: std::cell::Cell::new(0),
    }
    .check(&mesh)
}

#[cfg(test)]
mod tests {
    use axiolid_core::{Plane3, Vec3};
    use axiolid_curve::Polyline2;
    use axiolid_model::{GeometryGraphBuilder, Instance};
    use axiolid_primitive::HalfSpace;
    use axiolid_profile::{Profile, RectangleProfile};

    use super::*;

    /// A graph under construction and the root of its boolean so far.
    struct Scene {
        builder: GeometryGraphBuilder,
        root: Option<NodeId>,
    }

    impl Scene {
        fn new() -> Self {
            Self {
                builder: GeometryGraphBuilder::new(),
                root: None,
            }
        }

        fn push(&mut self, node: GeometryNode) -> NodeId {
            self.builder.push(node).unwrap()
        }

        /// An upright box of `size` with its lowest corner at `low`.
        fn block(&mut self, low: Point, size: Point) -> NodeId {
            let profile = self.push(GeometryNode::Profile(Profile::Rectangle(
                RectangleProfile {
                    x: size[0],
                    y: size[1],
                    thickness: None,
                    outer_radius: None,
                    inner_radius: None,
                },
            )));
            let source = self.push(GeometryNode::SolidOperation(SolidOperation::Extrusion {
                profile,
                direction: Vec3::Z,
                depth: size[2],
            }));
            let middle = Vec3::new(low[0] + 0.5 * size[0], low[1] + 0.5 * size[1], low[2]);
            self.placed(source, Transform3::from_translation(middle))
        }

        fn placed(&mut self, source: NodeId, transform: Transform3) -> NodeId {
            self.push(GeometryNode::Instance(Instance { source, transform }))
        }

        fn apply(&mut self, operator: BooleanOperator, right: NodeId) {
            self.root = Some(match self.root {
                None => right,
                Some(left) => self.push(GeometryNode::SolidOperation(SolidOperation::Boolean {
                    left,
                    right,
                    operator,
                })),
            });
        }

        /// What lies above the plane through `at` with `normal`, within the
        /// upright prism of the square of side `side` about `at`.
        fn bounded_above(&mut self, at: Point, normal: Vec3, side: f64) -> NodeId {
            let half_space = self.push(GeometryNode::HalfSpace(HalfSpace {
                boundary: Plane3 {
                    origin: Point3::from_array(at),
                    normal,
                },
                agreement: true,
            }));
            let half = 0.5 * side;
            let points = [(-half, -half), (half, -half), (half, half), (-half, half)]
                .map(|(x, y)| axiolid_core::Point2::new(x, y));
            let boundary = self.push(GeometryNode::Curve2(Curve2::Polyline(Polyline2 {
                points: points.to_vec(),
                closed: true,
            })));
            self.push(GeometryNode::SolidOperation(
                SolidOperation::BoundedHalfSpaceAlongZ {
                    half_space,
                    boundary,
                    placement: Transform3::from_translation(Vec3::from_array(at)),
                },
            ))
        }

        fn finish(mut self, transform: Transform3) -> (GeometryGraph, NodeId) {
            let root = self.root.unwrap();
            let root = self.placed(root, transform);
            (self.builder.finish(vec![root]).unwrap(), root)
        }
    }

    fn compiled(graph: &GeometryGraph, root: NodeId) -> TriMesh {
        ifc_geometry::compile::default_backend()
            .compile_mesh(graph, root, &ExecutionOptions::new(TOLERANCE))
            .unwrap()
    }

    fn proof(graph: &GeometryGraph, root: NodeId, mesh: &TriMesh) -> Result<(), Unproven> {
        let backend = ifc_geometry::compile::default_backend();
        is_boolean(
            &backend,
            graph,
            root,
            &ExecutionOptions::new(TOLERANCE),
            mesh,
        )
    }

    fn turned(turn: usize, away: usize) -> Transform3 {
        let direction = [(1.0, 0.0), (0.75_f64.sqrt(), 0.5), (0.6, 0.8)][turn % 3];
        let away = [[0.0; 3], [-31.7, 412.9, 3.3], [2911.0, -1873.0, 207.0]][away % 3];
        Transform3::from_translation(Vec3::from_array(away))
            * Transform3::from_rotation_z(f64::atan2(direction.1, direction.0))
    }

    const WALL: Point = [5.0, 0.3, 3.0];

    /// A wall with a window, a door flush with its foot and a gable cut.
    fn gable_wall(window: Point, turn: usize, away: usize) -> (GeometryGraph, NodeId) {
        let mut scene = Scene::new();
        let wall = scene.block([0.0; 3], WALL);
        scene.apply(BooleanOperator::Difference, wall);
        for (low, size) in [
            ([1.0, -0.1, 0.9], window),
            ([3.0, -0.1, 0.0], [0.9, 0.5, 2.1]),
        ] {
            let opening = scene.block(low, size);
            scene.apply(BooleanOperator::Difference, opening);
        }
        let above = scene.bounded_above([4.0, 0.15, 2.7], Vec3::new(0.3, 0.0, 1.0), 6.0);
        scene.apply(BooleanOperator::Difference, above);
        scene.finish(turned(turn, away))
    }

    const WINDOW: Point = [1.2, 0.5, 1.2];

    /// The mesh with its triangles put through `change`.
    fn changed(mesh: &TriMesh, change: impl FnOnce(&mut Vec<u32>, &mut Vec<Point3>)) -> TriMesh {
        let (mut indices, mut positions) = (mesh.indices.clone(), mesh.positions.clone());
        change(&mut indices, &mut positions);
        TriMesh::new(positions, indices)
    }

    /// #548: a wrong mesh of a planar boolean is told, whatever is wrong with
    /// it, turned and far from the origin; the right one is proven.
    #[test]
    fn only_the_boolean_itself_is_proven() {
        for (turn, away) in [(0, 0), (1, 1), (2, 2)] {
            let (graph, root) = gable_wall(WINDOW, turn, away);
            let mesh = compiled(&graph, root);
            assert_eq!(proof(&graph, root, &mesh), Ok(()), "{turn}, {away}");

            let missing = changed(&mesh, |indices, _| indices.truncate(indices.len() - 3));
            assert_eq!(proof(&graph, root, &missing), Err(Unproven::Open));

            // A sheet of two faces back to back across the window.
            let sheet = changed(&mesh, |indices, positions| {
                let first = u32::try_from(positions.len()).unwrap();
                let place = turned(turn, away);
                positions.extend(
                    [[1.0, 0.1, 0.9], [2.2, 0.1, 0.9], [2.2, 0.1, 2.1]]
                        .map(|corner| place.transform_point3(Point3::from_array(corner))),
                );
                indices.extend([0, 1, 2, 0, 2, 1].map(|corner| first + corner));
            });
            assert_eq!(proof(&graph, root, &sheet), Err(Unproven::Extra));

            for vertex in 0..mesh.positions.len() {
                let by = |far: f64| {
                    changed(&mesh, |_, positions| {
                        positions[vertex] += Vec3::new(0.6, 0.48, 0.64) * far;
                    })
                };
                assert_ne!(proof(&graph, root, &by(1e-7)), Ok(()), "{vertex}");
                // Within what exact evidence allows for.
                assert_eq!(proof(&graph, root, &by(1e-10)), Ok(()), "{vertex}");
            }

            let doubled = changed(&mesh, |indices, _| indices.extend_from_within(..));
            assert_eq!(proof(&graph, root, &doubled), Err(Unproven::Missing));

            let inside_out = changed(&mesh, |indices, _| {
                for corners in indices.as_chunks_mut::<3>().0 {
                    corners.swap(1, 2);
                }
            });
            assert_eq!(proof(&graph, root, &inside_out), Err(Unproven::Extra));

            // Another opening's wall, larger or smaller by a micrometre, and
            // the wall uncut.
            for by in [1e-6, -1e-6] {
                let other = [WINDOW[0] + by, WINDOW[1], WINDOW[2]];
                let (graph_of_other, root_of_other) = gable_wall(other, turn, away);
                let other = compiled(&graph_of_other, root_of_other);
                assert_ne!(proof(&graph, root, &other), Ok(()), "{by}");
            }
            let mut uncut = Scene::new();
            let wall = uncut.block([0.0; 3], WALL);
            uncut.apply(BooleanOperator::Difference, wall);
            let (graph_of_uncut, root_of_uncut) = uncut.finish(turned(turn, away));
            let uncut = compiled(&graph_of_uncut, root_of_uncut);
            assert_ne!(proof(&graph, root, &uncut), Ok(()));
            assert_eq!(
                proof(&graph, root, &TriMesh::new(Vec::new(), Vec::new())),
                Err(Unproven::Missing)
            );
        }
    }

    /// The mesh of #412: a tall wall clipped within a small boundary down its
    /// whole height, cut only 4 m deep, as the compiler sized the clip.
    #[test]
    fn a_clip_that_stops_halfway_is_not_proven() {
        let clipped = |deep: Option<f64>| {
            let mut scene = Scene::new();
            let wall = scene.block([0.0; 3], [4.0, 0.35, 16.0]);
            scene.apply(BooleanOperator::Difference, wall);
            let tool = match deep {
                None => scene.bounded_above([4.0, 0.175, 0.0], Vec3::Z, 1.0),
                Some(deep) => scene.block([3.5, -0.325, 0.0], [1.0, 1.0, deep]),
            };
            scene.apply(BooleanOperator::Difference, tool);
            scene.finish(turned(1, 1))
        };
        let (graph, root) = clipped(None);
        assert_eq!(proof(&graph, root, &compiled(&graph, root)), Ok(()));
        let (graph_of_short, root_of_short) = clipped(Some(4.0));
        let short = compiled(&graph_of_short, root_of_short);
        assert_eq!(
            proof(&graph_of_short, root_of_short, &short),
            Ok(()),
            "a right mesh of another body"
        );
        assert_eq!(proof(&graph, root, &short), Err(Unproven::Extra));
    }

    /// A whole piece left out leaves a closed mesh all of whose faces belong
    /// to the boolean, and so does a filled cavity.
    #[test]
    fn a_missing_piece_and_a_filled_cavity_are_told() {
        // A wall cut in two by a gap, with a cavity in one half.
        let parts = |gap: bool, halves: &[usize], cavity: bool| {
            let mut scene = Scene::new();
            if gap {
                let wall = scene.block([0.0; 3], WALL);
                scene.apply(BooleanOperator::Difference, wall);
                let gap = scene.block([2.0, -0.1, -0.1], [1.0, 0.5, 3.2]);
                scene.apply(BooleanOperator::Difference, gap);
            } else {
                for half in halves {
                    let low = [3.0 * f64::from(u8::try_from(*half).unwrap()), 0.0, 0.0];
                    let block = scene.block(low, [2.0, 0.3, 3.0]);
                    scene.apply(BooleanOperator::Union, block);
                }
            }
            if cavity {
                let cavity = scene.block([0.5, 0.1, 1.0], [0.5, 0.1, 0.5]);
                scene.apply(BooleanOperator::Difference, cavity);
            }
            scene.finish(turned(2, 0))
        };
        let (graph, root) = parts(true, &[], true);
        assert_eq!(proof(&graph, root, &compiled(&graph, root)), Ok(()));
        for (halves, cavity) in [(&[0][..], true), (&[0, 1], false)] {
            let (other, root_of_other) = parts(false, halves, cavity);
            let mesh = compiled(&other, root_of_other);
            assert!(closed(&mesh));
            assert_eq!(
                proof(&graph, root, &mesh),
                Err(Unproven::Missing),
                "{halves:?}, {cavity}"
            );
        }
    }

    /// An opening that starts a picometre inside the wall's face leaves a
    /// skin that thin across it in exact arithmetic, and in the mesh once the
    /// gap is past what the compiler takes for rounding. That mesh has a face
    /// where the wall has a doorway, and is not proven.
    #[test]
    fn a_skin_thinner_than_rounding_is_no_part_of_the_boolean() {
        for gap in [0.0, 1.07e-12, 1e-11] {
            let mut scene = Scene::new();
            let wall = scene.block([0.0; 3], WALL);
            scene.apply(BooleanOperator::Difference, wall);
            let door = scene.block([1.0, gap, 0.0], [0.9, 0.5, 2.1]);
            scene.apply(BooleanOperator::Difference, door);
            let (graph, root) = scene.finish(turned(1, 0));
            let mesh = compiled(&graph, root);
            // Whether the doorway is closed by a face.
            let place = turned(1, 0).inverse();
            let skinned = mesh.triangles().any(|corners| {
                let middle = corners
                    .map(|index| place.transform_point3(mesh.positions[index as usize]))
                    .into_iter()
                    .sum::<Point3>()
                    / 3.0;
                middle.y.abs() < 1e-6 && (1.1..1.8).contains(&middle.x) && middle.z < 2.0
            });
            assert_eq!(proof(&graph, root, &mesh).is_err(), skinned, "{gap}");
            assert!(gap > 0.0 || !skinned);
        }
    }

    /// A skin left by an opening a picometre short of the wall's face is
    /// taken out of the body, which is then exact: the doorway is open. One
    /// past rounding is geometry (#306), and exact as such. Where the opening
    /// leaves nothing but a skin there is no body.
    #[test]
    fn a_planar_body_is_exact_without_skins_thinner_than_rounding() {
        use crate::{Certified, Fit, NO_TRIANGLES};
        let declared = |low: Point, size: Point, turn: usize| {
            let mut scene = Scene::new();
            let wall = scene.block([0.0; 3], WALL);
            scene.apply(BooleanOperator::Difference, wall);
            let opening = scene.block(low, size);
            scene.apply(BooleanOperator::Difference, opening);
            let (graph, root) = scene.finish(turned(turn, 0));
            let backend = ifc_geometry::compile::default_backend();
            crate::compile_unplaced(&backend, &graph, root).map(|(mesh, fit)| {
                let area: f64 = mesh
                    .triangles()
                    .map(|corners| {
                        let [a, b, c] = corners.map(|index| mesh.positions[index as usize]);
                        0.5 * (b - a).cross(c - a).length()
                    })
                    .sum();
                (volume(&mesh), area, fit)
            })
        };
        let whole = WALL[0] * WALL[1] * WALL[2];
        for turn in [0, 1] {
            for gap in [0.0, 1e-13, 1.07e-12, 1e-11, 1e-10, 1e-7, 1e-6] {
                let (held, area, fit) = declared([1.0, gap, 0.0], [0.9, 0.5, 2.1], turn).unwrap();
                assert_eq!(fit, Certified::Fit(Fit::Exact), "{turn}, {gap}");
                assert!(
                    (held - whole + 0.9 * 2.1 * (WALL[1] - gap)).abs() < 1e-8,
                    "{turn}, {gap}: {held}"
                );
                // Both sides of the skin, where there is one.
                let open = 2.0 * (WALL[0] * WALL[2] + (WALL[0] + WALL[2]) * WALL[1])
                    - 2.0 * 0.9 * 2.1
                    + 2.0 * 2.1 * WALL[1];
                let skin = if gap > 1e-9 { 2.0 * 0.9 * 2.1 } else { 0.0 };
                assert!((area - open - skin).abs() < 1e-5, "{turn}, {gap}: {area}");
            }
            let all = [WALL[0] - 5e-12, WALL[1] + 0.2, WALL[2] + 0.2];
            assert_eq!(
                declared([5e-12, -0.1, -0.1], all, turn),
                Err(NO_TRIANGLES.to_owned()),
                "{turn}"
            );
        }
    }

    struct Random(u64);

    impl Random {
        fn below(&mut self, below: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) % below
        }

        /// A multiple of `step` below `count` of them, where faces meet and
        /// overlap often.
        fn on_grid(&mut self, count: u64, step: f64) -> f64 {
            f64::from(u32::try_from(self.below(count)).unwrap()) * step
        }
    }

    /// A tool as the points it holds, read without a mesh.
    enum Tool {
        Block(Point, Point),
        Above(Point, Vec3, f64),
    }

    impl Tool {
        fn holds(&self, at: Point) -> bool {
            match self {
                Self::Block(low, size) => {
                    (0..3).all(|axis| at[axis] > low[axis] && at[axis] < low[axis] + size[axis])
                }
                Self::Above(foot, normal, side) => {
                    let from = sub(at, *foot);
                    from[0].abs() < 0.5 * side
                        && from[1].abs() < 0.5 * side
                        && Vec3::from_array(from).dot(*normal) > 0.0
                }
            }
        }
    }

    /// Bodies of up to six blocks and clips on a coarse grid, so that faces
    /// lie on one another, openings overlap and end in each other, and pieces
    /// come apart: the compiler's mesh of each is proven, but for those it
    /// refuses, and the mesh of one is never proven to be another's. A proven
    /// mesh holds the points its tools say it holds.
    /// `AXIOVAL_SWEEP` names more rounds.
    #[test]
    fn the_meshes_of_many_booleans_are_proven_and_told_apart() {
        let rounds = std::env::var("AXIOVAL_SWEEP")
            .ok()
            .and_then(|rounds| rounds.parse().ok())
            .unwrap_or(60_u64);
        let (mut proven, mut open) = (0, Vec::new());
        let mut last: Option<(u64, TriMesh)> = None;
        for round in 0..rounds {
            let mut random = Random(0x9e37_79b9_7f4a_7c15 ^ (round + 1) << 20);
            let mut scene = Scene::new();
            let body = scene.block([0.0; 3], [4.0, 0.4, 3.0]);
            scene.apply(BooleanOperator::Difference, body);
            let mut tools = vec![(true, Tool::Block([0.0; 3], [4.0, 0.4, 3.0]))];
            for _ in 0..=random.below(5) {
                let low = [
                    random.on_grid(9, 0.5) - 0.5,
                    random.on_grid(5, 0.1) - 0.1,
                    random.on_grid(7, 0.5) - 0.5,
                ];
                let size = [
                    random.on_grid(4, 0.5) + 0.5,
                    random.on_grid(6, 0.1) + 0.1,
                    random.on_grid(4, 0.5) + 0.5,
                ];
                match random.below(8) {
                    0 => {
                        let block = scene.block(low, size);
                        scene.apply(BooleanOperator::Union, block);
                        tools.push((true, Tool::Block(low, size)));
                    }
                    1 => {
                        let normal = Vec3::new(random.on_grid(5, 0.25) - 0.5, 0.0, 1.0);
                        let above = scene.bounded_above(low, normal, 2.0 * size[0]);
                        scene.apply(BooleanOperator::Difference, above);
                        tools.push((false, Tool::Above(low, normal, 2.0 * size[0])));
                    }
                    _ => {
                        let block = scene.block(low, size);
                        scene.apply(BooleanOperator::Difference, block);
                        tools.push((false, Tool::Block(low, size)));
                    }
                }
            }
            let (turn, away) = (random.below(3), random.below(3));
            let place = turned(
                usize::try_from(turn).unwrap(),
                usize::try_from(away).unwrap(),
            );
            let (graph, root) = scene.finish(place);
            let Ok(mesh) = ifc_geometry::compile::default_backend().compile_mesh(
                &graph,
                root,
                &ExecutionOptions::new(TOLERANCE),
            ) else {
                continue;
            };
            match proof(&graph, root, &mesh) {
                Ok(()) => {
                    proven += 1;
                    for _ in 0..100 {
                        // Off every plane of the grid.
                        let at = [(47, 0.1), (10, 0.1), (43, 0.1)]
                            .map(|(count, step)| random.on_grid(count, step) - 0.0637);
                        let held = tools.iter().fold(false, |held, (adds, tool)| {
                            match (adds, tool.holds(at)) {
                                (adds, true) => *adds,
                                (_, false) => held,
                            }
                        });
                        let turns = crate::winding_number(
                            &mesh,
                            place.transform_point3(Point3::from_array(at)).to_array(),
                        );
                        assert_eq!(turns.round() > 0.0, held, "{round}: {at:?}");
                    }
                }
                Err(why) => open.push((round, why)),
            }
            // The body before, moved to where this one stands.
            if let Some((other, mut before)) = last.take() {
                for point in &mut before.positions {
                    *point = place.transform_point3(*point);
                }
                let same = volume(&before) - volume(&mesh);
                if same.abs() > 1e-6 {
                    assert!(
                        proof(&graph, root, &before).is_err(),
                        "{round}: the mesh of {other}"
                    );
                }
            }
            let inverse = place.inverse();
            let mut own = mesh;
            for point in &mut own.positions {
                *point = inverse.transform_point3(*point);
            }
            last = Some((round, own));
        }
        println!("{proven} of {rounds} proven, not {open:?}");
        if rounds == 60 {
            assert_eq!(open, []);
            assert!(proven > 50, "{proven}");
        }
    }

    fn volume(mesh: &TriMesh) -> f64 {
        mesh.triangles()
            .map(|corners| {
                let [a, b, c] = corners.map(|index| mesh.positions[index as usize]);
                a.dot(b.cross(c)) / 6.0
            })
            .sum()
    }
}
