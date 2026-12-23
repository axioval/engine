//! How far a boolean's result may move when a face of an operand is warped
//! (#526).
//!
//! # The question
//!
//! A face given only by its corners, warped off its plane by a slab width
//! `w`, has no single surface: either diagonal of a quad, a bilinear patch
//! and any other surface spanning the face's outline within its corners'
//! hull are readings of it. The mesh compiler cuts one of them, the face
//! flattened to its triangles, and certifies how far its mesh lies from the
//! exact boolean of the operands so flattened, both ways where the result
//! is planar (`deviation::MESH_TO_EXACT`, axiolid/kernel#329). That says
//! nothing yet of the boolean of any other reading: an opening whose side
//! lies in the warped face, or grazes it, leaves a skin across the whole
//! opening in one reading and none in another, half an opening's width from
//! the nearest surface of the first. Its own documentation leaves those out
//! ("near tangency the guarantee is relative to the flattened operands").
//!
//! # The bound
//!
//! Each reading of a warped face lies in the face's *slab*: over the
//! polygon its corners span, seen along the face's normal, between its
//! lowest and its highest corner. Two readings of an operand hold the same
//! points outside its slabs, so two readings of the boolean hold the same
//! points wherever the operands agreeing there settle the result, whatever
//! the operands in whose slabs the point lies: a corner of the wall's slab
//! inside the opening is void in every reading. Call the rest, the points
//! the readings may dispute, `E`.
//!
//! Say every point of `E` has, within a distance `D`, one point solid in
//! every reading and one void in every reading. Then the surface of every
//! reading, the flattened one included, passes within `D` of every point of
//! `E`: it separates the two, and the segment between them stays in the
//! ball. Outside `E` the readings are one solid. So the surfaces of any two
//! readings lie within `D` of each other, both ways, and the points held by
//! one and not by the other lie within `D` of either surface. That is what
//! a body's deviation stands for everywhere it is read, and [`reach`]
//! returns such a `D`; with the compiler's two-sided distance from the mesh
//! to the flattened boolean added, it bounds the mesh against every
//! reading.
//!
//! # Finding it
//!
//! The slabs are cut into convex cells: over each triangle of a warped
//! face, clipped by the planes of the plane faces beside it, and by the
//! planes of the operands' plane faces that cross it. Each operand is
//! solid, void or open over a whole cell, and the boolean's operators give
//! the result in Kleene's logic. A cell whose result is settled holds
//! nothing of `E`. For any other a shift is sought that moves the whole
//! cell into surely solid space, and one into surely void space: through
//! the face's slab, along the plane faces it meets, and through the slabs
//! beside it. The longest shift needed is `D`: the slab's width where the
//! cut stands across the face, and `1 / sin` of the angle between them
//! times it elsewhere. A cell with no such shift within [`MOST_WIDTHS`]
//! widths is halved, until its middle has none either: a skin, a graze or a
//! piece no thicker than the warp. The body is then refused by name.
//!
//! Faces meeting within [`GRAZE`] are read as touching, as rounding is
//! everywhere else in the bridge.

use std::cell::Cell;

use axiolid_core::{BooleanOperator, Point3, Transform3, Vec3};
use axiolid_mesh::PolygonMesh;
use axiolid_mesh_compile_contract::MeshCompiler;
use axiolid_model::{GeometryGraph, GeometryNode, NodeId, SolidOperation};
use axioval_axiolid::walking_surface::coordinate_rounding;

use super::{
    Compiler, EXACT_REACH, ExecutionOptions, ON_SURFACE, Polytope, compilation_refused, cross, dot,
    mean, sub, winding,
};

type Point = [f64; 3];
type Triangle = [Point; 3];
type Extent = (Point, Point);

/// Overlaps no deeper than this, in metres, are touch: ten times below
/// [`ON_SURFACE`], the width from which a face counts as warped, and above
/// the rounding of coordinates within [`EXACT_REACH`].
const GRAZE: f64 = 1e-10;

/// How much a slab is grown on each side, so that a point beyond it is
/// beyond the face however its corners rounded.
const PAD: f64 = 2.0 * GRAZE;

/// The longest shift sought, in slab widths: a cut meeting the warped face
/// at less than about four degrees is refused.
const MOST_WIDTHS: f64 = 16.0;

/// Cells looked at before giving up.
const MOST_CELLS: usize = 4_000;

/// Triangles compared with cells before giving up, which bounds the time a
/// body of many warped faces may take.
const MOST_WORK: usize = 100_000_000;

/// Planes beside a cell that shifts are sought along.
const MOST_PLANES: usize = 8;

/// A plane that a shift is kept along, or moved through by a distance.
struct Guide {
    normal: Point,
    /// Zero for a plane face, the slab's grown width otherwise.
    width: f64,
}

/// The slab of a warped face over one of its triangles.
struct Slab {
    normal: Point,
    /// Its grown width.
    width: f64,
    cell: Convex,
}

/// An operand no boolean of which matters here: a closed mesh, with the
/// slabs of its warped faces.
struct Leaf {
    triangles: Vec<Triangle>,
    /// The triangles in no warped face.
    plane: Vec<(Triangle, Extent)>,
    slabs: Vec<Slab>,
}

/// What a boolean is made of.
enum Solid {
    Leaf(usize),
    Boolean(BooleanOperator, Box<Solid>, Box<Solid>),
    Union(Vec<Solid>),
}

/// A convex piece of space with the directions that may separate it from
/// another.
#[derive(Clone)]
pub(super) struct Convex {
    shape: Polytope,
    corners: Vec<Point>,
    extent: Extent,
    normals: Vec<Point>,
    edges: Vec<Point>,
}

pub(super) fn unit(vector: Point) -> Option<Point> {
    let length = dot(vector, vector).sqrt();
    (length.is_finite() && length > 0.0).then(|| vector.map(|value| value / length))
}

pub(super) fn add(a: Point, b: Point, times: f64) -> Point {
    std::array::from_fn(|axis| a[axis] + times * b[axis])
}

pub(super) fn extent(points: &[Point]) -> Extent {
    points.iter().fold(
        ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]),
        |(low, high), point| {
            (
                std::array::from_fn(|axis| low[axis].min(point[axis])),
                std::array::from_fn(|axis| high[axis].max(point[axis])),
            )
        },
    )
}

/// Whether two boxes lie further than `gap` apart along some axis.
pub(super) fn apart(a: &Extent, b: &Extent, gap: f64) -> bool {
    (0..3).any(|axis| a.1[axis] + gap < b.0[axis] || b.1[axis] + gap < a.0[axis])
}

/// Adds `direction` unless one along it is there already.
fn direction(directions: &mut Vec<Point>, vector: Point) {
    let Some(vector) = unit(vector) else {
        return;
    };
    let known = |other: &Point| {
        let across = cross(*other, vector);
        dot(across, across) < 1e-24
    };
    if !directions.iter().any(known) {
        directions.push(vector);
    }
}

fn span(points: &[Point], axis: Point) -> (f64, f64) {
    points
        .iter()
        .map(|point| dot(*point, axis))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
            (low.min(value), high.max(value))
        })
}

impl Convex {
    pub(super) fn new(shape: Polytope) -> Self {
        let corners = shape.corners();
        let (mut normals, mut edges) = (Vec::new(), Vec::new());
        for ((normal, _), ring) in &shape.faces {
            direction(&mut normals, *normal);
            for (index, from) in ring.iter().enumerate() {
                direction(&mut edges, sub(ring[(index + 1) % ring.len()], *from));
            }
        }
        Self {
            extent: extent(&corners),
            shape,
            corners,
            normals,
            edges,
        }
    }

    pub(super) fn shape(&self) -> &Polytope {
        &self.shape
    }

    pub(super) fn corners(&self) -> &[Point] {
        &self.corners
    }

    pub(super) fn extent(&self) -> &Extent {
        &self.extent
    }

    /// Whether, shifted by `shift`, it overlaps the convex hull of `points`
    /// by more than `touch` along every direction that may part them, or
    /// lies less than `-touch` from it where that is negative: `faces` and
    /// `edges` are the hull's own. Any direction that parts them proves they
    /// are apart, so leaving one out errs to overlap.
    fn meets(
        &self,
        shift: Point,
        (points, faces, edges): (&[Point], &[Point], &[Point]),
        touch: f64,
    ) -> bool {
        let parted = |axis: Point| {
            let (low, high) = span(&self.corners, axis);
            let by = dot(shift, axis);
            let (other_low, other_high) = span(points, axis);
            (high + by - other_low).min(other_high - low - by) <= touch
        };
        if self.normals.iter().chain(faces).any(|axis| parted(*axis)) {
            return false;
        }
        !self.edges.iter().any(|own| {
            edges
                .iter()
                .any(|other| unit(cross(*own, *other)).is_some_and(parted))
        })
    }

    fn meets_triangle(&self, shift: Point, triangle: &Triangle) -> bool {
        self.reaches_triangle(shift, triangle, GRAZE)
    }

    /// Whether, shifted, it may lie within `gap` of the triangle.
    pub(super) fn near_triangle(&self, shift: Point, triangle: &Triangle, gap: f64) -> bool {
        self.reaches_triangle(shift, triangle, -gap)
    }

    fn reaches_triangle(&self, shift: Point, triangle: &Triangle, touch: f64) -> bool {
        let [a, b, c] = *triangle;
        let sides = [sub(b, a), sub(c, b), sub(a, c)];
        let Some(normal) = unit(cross(sides[0], sides[1])) else {
            // A triangle without area bounds nothing.
            return false;
        };
        let mut faces = vec![normal];
        faces.extend(sides.iter().filter_map(|side| unit(cross(*side, normal))));
        self.meets(shift, (triangle, &faces, &sides), touch)
    }

    pub(super) fn meets_convex(&self, shift: Point, other: &Self) -> bool {
        self.meets(shift, (&other.corners, &other.normals, &other.edges), GRAZE)
    }

    pub(super) fn middle(&self) -> Point {
        mean(&self.corners)
    }
}

/// The prism over `triangle` along the unit `normal`, from `low` to `high`
/// above the plane through the origin.
fn prism(triangle: &Triangle, normal: Point, low: f64, high: f64) -> Option<Polytope> {
    let onto = |point: Point, level: f64| add(point, normal, level - dot(point, normal));
    let mut base = *triangle;
    if dot(cross(sub(base[1], base[0]), sub(base[2], base[0])), normal) < 0.0 {
        base.swap(1, 2);
    }
    let bottom = base.map(|point| onto(point, low));
    let top = base.map(|point| onto(point, high));
    let mut faces = vec![
        (
            (normal.map(|value| -value), -low),
            vec![bottom[2], bottom[1], bottom[0]],
        ),
        ((normal, high), top.to_vec()),
    ];
    for index in 0..3 {
        let next = (index + 1) % 3;
        let side = unit(cross(sub(bottom[next], bottom[index]), normal))?;
        faces.push((
            (side, dot(side, bottom[index])),
            vec![bottom[index], bottom[next], top[next], top[index]],
        ));
    }
    Some(Polytope { faces })
}

/// The largest warp of a polygon mesh's faces, placed by `transform`, in
/// metres: the width of the slab a face's corners, holes included, span
/// along the normal of its outer ring (#537). The compiler triangulates the
/// face from its corners and reports the same width, but only beyond its
/// linear tolerance (axiolid/kernel#254). Every reading of the face lies in
/// the slab with the mesh, so the two are at most the width apart, both
/// ways.
///
/// Zero where it is rounding: no more than [`ON_SURFACE`], or than
/// `coordinate_rounding` of the mesh, what is left of a plane face whose
/// corners were rounded to single precision about the body (#516). The
/// corners of a triangulated face set written the same way are as far from
/// the shape they stand for, with nothing to show it: such a mesh is read
/// as its stated corners, and so is this one. A warp the source's own
/// coordinates cannot explain is declared, however small.
///
/// Corners are taken from the face's first, before they are placed: neither
/// coordinates far from the origin nor a placement there add their rounding
/// to it. The time is linear in the corners.
pub(super) fn polygon_warp(mesh: &PolygonMesh, transform: &Transform3) -> f64 {
    let mut widest = 0.0_f64;
    for face in &mesh.faces {
        if face.outer.len() <= 3 && face.holes.is_empty() {
            continue;
        }
        // A corner that does not exist or a face without area is left to
        // the compiler, which refuses it.
        let at = |index: &u32| mesh.positions.get(*index as usize).copied();
        let Some(first) = face.outer.first().and_then(at) else {
            continue;
        };
        let corner = |index: &u32| {
            at(index).map_or([0.0; 3], |point| {
                transform.transform_vector3(point - first).to_array()
            })
        };
        let mut area = [0.0; 3];
        let mut last = [0.0; 3];
        for next in face.outer[1..].iter().map(corner) {
            area = add(area, cross(last, next), 0.5);
            last = next;
        }
        let Some(normal) = unit(area) else {
            continue;
        };
        let (low, high, size) = face
            .outer
            .iter()
            .chain(face.holes.iter().flatten())
            .map(corner)
            .fold((0.0_f64, 0.0_f64, 0.0_f64), |(low, high, size), corner| {
                let level = dot(corner, normal);
                let longest = corner.iter().fold(size, |size, v| size.max(v.abs()));
                (low.min(level), high.max(level), longest)
            });
        // The rounding of these few operations.
        widest = widest.max(high - low + 16.0 * f64::EPSILON * size);
    }
    if widest <= ON_SURFACE {
        return 0.0;
    }
    // The body's own box, sized by the placement but not turned by it.
    let scale = [Vec3::X, Vec3::Y, Vec3::Z]
        .map(|axis| transform.transform_vector3(axis).length())
        .into_iter()
        .fold(0.0, f64::max);
    let sized: Vec<Point3> = mesh.positions.iter().map(|point| *point * scale).collect();
    if widest <= coordinate_rounding(sized.iter()) {
        0.0
    } else {
        widest
    }
}

/// The rings a face is given by, its outer one first.
type Rings = Vec<Vec<Point>>;

/// The faces of an authored node that state no surface but their outline,
/// placed by `transform`.
fn outlines(node: &GeometryNode, transform: &Transform3) -> Option<Vec<Rings>> {
    let placed = |point: Point3| transform.transform_point3(point).to_array();
    match node {
        GeometryNode::PolygonMesh(mesh) => mesh
            .faces
            .iter()
            .map(|face| {
                std::iter::once(&face.outer)
                    .chain(&face.holes)
                    .map(|ring| {
                        ring.iter()
                            .map(|index| Some(placed(*mesh.positions.get(*index as usize)?)))
                            .collect()
                    })
                    .collect()
            })
            .collect(),
        GeometryNode::BRep(brep) => brep
            .faces()
            .iter()
            .filter(|face| face.surface.is_none())
            .map(|face| {
                let mut bounds: Vec<_> = face.bounds.iter().collect();
                bounds.sort_by_key(|bound| !bound.outer);
                bounds
                    .into_iter()
                    .map(|bound| {
                        let wire = brep.loops().get(bound.loop_id.index())?;
                        wire.edges
                            .iter()
                            .map(|step| {
                                let edge = brep.edges().get(step.edge.index())?;
                                let from = match step.orientation {
                                    axiolid_topology::Orientation::Forward => edge.start,
                                    axiolid_topology::Orientation::Reversed => edge.end,
                                };
                                Some(placed(brep.vertices().get(from.index())?.position))
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect(),
        _ => None,
    }
}

/// The vector area of a ring: along its normal, as long as it is large.
fn vector_area(ring: &[Point]) -> Point {
    let Some(first) = ring.first() else {
        return [0.0; 3];
    };
    ring.iter()
        .enumerate()
        .map(|(index, from)| {
            cross(
                sub(*from, *first),
                sub(ring[(index + 1) % ring.len()], *first),
            )
        })
        .fold([0.0; 3], |sum, twice| add(sum, twice, 0.5))
}

fn same(a: Point, b: Point) -> bool {
    // Equal to the bit but for the sign of zero: one corner written once.
    (0..3).all(|axis| (a[axis] + 0.0).to_bits() == (b[axis] + 0.0).to_bits())
}

const UNMATCHED: &str =
    "the triangles the mesh compiler makes of a warped face are not its corners'";

impl Leaf {
    fn plain(triangles: Vec<Triangle>) -> Self {
        Self {
            plane: triangles
                .iter()
                .map(|triangle| (*triangle, extent(triangle)))
                .collect(),
            triangles,
            slabs: Vec::new(),
        }
    }

    /// The operand of `triangles`, some of whose `faces` may be warped by
    /// more than [`ON_SURFACE`].
    fn warped(triangles: Vec<Triangle>, faces: &[Rings]) -> Result<Self, String> {
        let mut owned = vec![false; triangles.len()];
        let mut bent = Vec::new();
        for rings in faces {
            let corners: Vec<Point> = rings.iter().flatten().copied().collect();
            let Some(area) = rings.first().map(|ring| vector_area(ring)) else {
                continue;
            };
            let Some(normal) = unit(area) else {
                continue;
            };
            let (low, high) = span(&corners, normal);
            if high - low <= ON_SURFACE {
                continue;
            }
            let of_face = |triangle: &Triangle| {
                triangle
                    .iter()
                    .all(|corner| corners.iter().any(|other| same(*corner, *other)))
            };
            let own: Vec<usize> = (0..triangles.len())
                .filter(|index| !owned[*index] && of_face(&triangles[*index]))
                .collect();
            // They cover the face once, seen along its normal.
            let covered: f64 = own
                .iter()
                .map(|index| dot(vector_area(&triangles[*index]), normal).abs())
                .sum();
            let stated = dot(area, normal)
                - rings[1..]
                    .iter()
                    .map(|hole| dot(vector_area(hole), normal).abs())
                    .sum::<f64>();
            if (covered - stated).abs() > 1e-9 * stated.abs() {
                return Err(UNMATCHED.into());
            }
            for index in &own {
                owned[*index] = true;
            }
            bent.push((rings, corners, normal, low, high, own));
        }
        let plane: Vec<(Triangle, Extent)> = triangles
            .iter()
            .zip(&owned)
            .filter(|(_, owned)| !**owned)
            .map(|(triangle, _)| (*triangle, extent(triangle)))
            .collect();
        let mut slabs = Vec::new();
        for (rings, corners, normal, low, high, own) in bent {
            // The plane faces beside it: its outline lies in them, and a
            // reading within the hull of its corners never crosses one
            // that all of them lie on one side of.
            let mut beside: Vec<(Point, f64)> = Vec::new();
            for ring in rings {
                for (index, from) in ring.iter().enumerate() {
                    let to = ring[(index + 1) % ring.len()];
                    let shared = plane.iter().find(|(triangle, _)| {
                        triangle.iter().any(|corner| same(*corner, *from))
                            && triangle.iter().any(|corner| same(*corner, to))
                    });
                    let Some(across) =
                        shared.and_then(|([a, b, c], _)| unit(cross(sub(*b, *a), sub(*c, *a))))
                    else {
                        continue;
                    };
                    let level = dot(across, *from);
                    let (under, over) = span(&corners, across);
                    let rounding = super::rounding(&corners);
                    if level - under <= rounding {
                        beside.push((across.map(|value| -value), -level));
                    } else if over - level <= rounding {
                        beside.push((across, level));
                    }
                }
            }
            for index in own {
                let mut shape = prism(&triangles[index], normal, low - PAD, high + PAD)
                    .ok_or_else(|| UNMATCHED.to_owned())?;
                for (across, level) in &beside {
                    if let Some((inside, _)) = shape.split(*across, *level, GRAZE / 10.0) {
                        shape = inside;
                    }
                }
                slabs.push(Slab {
                    normal,
                    width: high - low + 2.0 * PAD,
                    cell: Convex::new(shape),
                });
            }
        }
        Ok(Self {
            triangles,
            plane,
            slabs,
        })
    }
}

/// What of one operand may lie near a cell, by index.
#[derive(Clone, Default)]
struct Near {
    plane: Vec<usize>,
    slabs: Vec<usize>,
}

/// The operands of one body and what was spent on it.
struct Search {
    leaves: Vec<Leaf>,
    solid: Solid,
    work: Cell<usize>,
}

const TOO_MANY: &str = "too many faces lie beside its warped ones to follow them";

impl Search {
    /// Whether `leaf` holds all of `cell` shifted by `shift`, or none of
    /// it, in every reading.
    fn held(&self, leaf: usize, cell: &Convex, shift: Point, near: &Near) -> Option<bool> {
        let own = &self.leaves[leaf];
        let moved = (
            add(cell.extent.0, shift, 1.0),
            add(cell.extent.1, shift, 1.0),
        );
        self.work
            .set(self.work.get() + near.plane.len() + near.slabs.len());
        let slab = near
            .slabs
            .iter()
            .map(|index| &own.slabs[*index])
            .any(|slab| {
                !apart(&moved, &slab.cell.extent, 0.0) && cell.meets_convex(shift, &slab.cell)
            });
        if slab
            || near
                .plane
                .iter()
                .map(|index| &own.plane[*index])
                .any(|(triangle, extent)| {
                    !apart(&moved, extent, 0.0) && cell.meets_triangle(shift, triangle)
                })
        {
            return None;
        }
        self.work.set(self.work.get() + own.triangles.len());
        let turns = winding(
            own.triangles.iter().copied(),
            add(cell.middle(), shift, 1.0),
        );
        // A closed mesh winds round a point a whole number of times.
        let whole = turns.round();
        ((turns - whole).abs() < 1e-3).then_some(whole != 0.0)
    }

    /// Whether the body holds all of the shifted `cell`, or none of it, in
    /// every reading.
    fn settled(&self, solid: &Solid, cell: &Convex, shift: Point, near: &[Near]) -> Option<bool> {
        match solid {
            Solid::Leaf(leaf) => self.held(*leaf, cell, shift, &near[*leaf]),
            Solid::Boolean(operator, left, right) => {
                let left = self.settled(left, cell, shift, near);
                let right = || self.settled(right, cell, shift, near);
                match operator {
                    BooleanOperator::Union => either(left, right),
                    BooleanOperator::Intersection => {
                        either(left.map(|held| !held), || right().map(|held| !held))
                            .map(|held| !held)
                    }
                    BooleanOperator::Difference => {
                        either(left.map(|held| !held), right).map(|held| !held)
                    }
                    BooleanOperator::SymmetricDifference => Some(left? != right()?),
                    // An operator this does not know settles nothing.
                    _ => None,
                }
            }
            Solid::Union(members) => {
                // An open member leaves the union open only while no later
                // one holds the cell.
                let mut held = Some(false);
                for member in members {
                    held = either(held, || self.settled(member, cell, shift, near));
                }
                held
            }
        }
    }

    /// What of `near` lies within `gap` of `cell`.
    fn near(&self, cell: &Convex, gap: f64, near: &[Near]) -> Vec<Near> {
        self.leaves
            .iter()
            .zip(near)
            .map(|(leaf, near)| {
                self.work
                    .set(self.work.get() + near.plane.len() + near.slabs.len());
                Near {
                    plane: near
                        .plane
                        .iter()
                        .copied()
                        .filter(|index| !apart(&cell.extent, &leaf.plane[*index].1, gap))
                        .collect(),
                    slabs: near
                        .slabs
                        .iter()
                        .copied()
                        .filter(|index| !apart(&cell.extent, &leaf.slabs[*index].cell.extent, gap))
                        .collect(),
                }
            })
            .collect()
    }

    /// The planes near `cell` a shift may be sought along, and those that
    /// cross it.
    fn planes(&self, cell: &Convex, near: &[Near]) -> (Vec<Guide>, Option<(Point, f64)>) {
        let mut guides: Vec<Guide> = Vec::new();
        let mut guide = |normal: Point, width: f64| {
            let known = guides.iter_mut().find(|guide| {
                let across = cross(guide.normal, normal);
                dot(across, across) < 1e-18 && (guide.width == 0.0) == (width == 0.0)
            });
            match known {
                Some(known) => known.width = known.width.max(width),
                None => guides.push(Guide { normal, width }),
            }
        };
        let mut crossing = None;
        for (leaf, near) in self.leaves.iter().zip(near) {
            for index in &near.slabs {
                let slab = &leaf.slabs[*index];
                guide(slab.normal, slab.width);
            }
            for index in &near.plane {
                let (triangle, _) = &leaf.plane[*index];
                let [a, b, c] = *triangle;
                let Some(normal) = unit(cross(sub(b, a), sub(c, a))) else {
                    continue;
                };
                guide(normal, 0.0);
                if crossing.is_none() && cell.meets_triangle([0.0; 3], triangle) {
                    crossing = Some((normal, dot(normal, a)));
                }
            }
        }
        (guides, crossing)
    }

    /// The longer of the least shifts found that move `cell` into surely
    /// solid and into surely void space.
    fn shifts(&self, cell: &Convex, shifts: &[(f64, Point)], near: &[Near]) -> Option<f64> {
        let (mut solid, mut void) = (None, None);
        for (length, shift) in shifts {
            match self.settled(&self.solid, cell, *shift, near) {
                Some(true) => solid = solid.or(Some(*length)),
                Some(false) => void = void.or(Some(*length)),
                None => {}
            }
            if let (Some(solid), Some(void)) = (solid, void) {
                return Some(f64::max(solid, void));
            }
        }
        None
    }

    /// The least `D` over the points of `slab` (module documentation).
    fn slab(&self, slab: &Slab, all: &[Near], cells: &mut usize) -> Result<f64, String> {
        let most = MOST_WIDTHS * slab.width;
        let mut reach = 0.0_f64;
        let mut open = vec![(Convex::new(slab.cell.shape.clone()), all.to_vec())];
        while let Some((cell, near)) = open.pop() {
            *cells += 1;
            if *cells > MOST_CELLS || self.work.get() > MOST_WORK {
                return Err(TOO_MANY.into());
            }
            let near = self.near(&cell, most, &near);
            if self.settled(&self.solid, &cell, [0.0; 3], &near).is_some() {
                continue;
            }
            let (guides, crossing) = self.planes(&cell, &near);
            let halves =
                crossing.and_then(|(normal, level)| cell.shape.split(normal, level, GRAZE / 10.0));
            let halves = if halves.is_some() {
                halves
            } else {
                let shifts = shifts(slab, &guides, most);
                if let Some(length) = self.shifts(&cell, &shifts, &near) {
                    reach = reach.max(length);
                    continue;
                }
                let middle = Convex::point(cell.middle());
                if self
                    .settled(&self.solid, &middle, [0.0; 3], &near)
                    .is_none()
                    && self.shifts(&middle, &shifts, &near).is_none()
                {
                    let [x, y, z] = middle.corners[0];
                    return Err(message!(
                        "near ({x:.3}, {y:.3}, {z:.3}) another operand's face lies along the warped one, or less than the warp is left beside it, so whether material stands there is open",
                        x,
                        y,
                        z
                    ));
                }
                cell.halved()
            };
            let Some((one, other)) = halves else {
                return Err(TOO_MANY.into());
            };
            open.push((Convex::new(one), near.clone()));
            open.push((Convex::new(other), near));
        }
        Ok(reach)
    }
}

/// Kleene's "or".
fn either(one: Option<bool>, other: impl FnOnce() -> Option<bool>) -> Option<bool> {
    if one == Some(true) {
        return one;
    }
    match other() {
        Some(true) => Some(true),
        Some(false) => one,
        None => None,
    }
}

impl Convex {
    pub(super) fn point(at: Point) -> Self {
        Self {
            shape: Polytope { faces: Vec::new() },
            corners: vec![at],
            extent: (at, at),
            normals: Vec::new(),
            edges: Vec::new(),
        }
    }

    /// Its halves across its longest side.
    pub(super) fn halved(&self) -> Option<(Polytope, Polytope)> {
        let longest = self
            .shape
            .faces
            .iter()
            .flat_map(|(_, ring)| {
                ring.iter()
                    .enumerate()
                    .map(|(index, from)| sub(ring[(index + 1) % ring.len()], *from))
            })
            .max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b)))?;
        let across = unit(longest)?;
        let (low, high) = span(&self.corners, across);
        self.shape
            .split(across, f64::midpoint(low, high), GRAZE / 10.0)
    }
}

/// The shifts through `slab` that keep to up to two of `guides`, or pass
/// through them where they are slabs, no longer than `most`, shortest
/// first.
fn shifts(slab: &Slab, guides: &[Guide], most: f64) -> Vec<(f64, Point)> {
    let own = slab.width * (1.0 + 1e-9);
    let guides: Vec<&Guide> = guides
        .iter()
        .filter(|guide| {
            let across = cross(guide.normal, slab.normal);
            dot(across, across) > 1.0 / (MOST_WIDTHS * MOST_WIDTHS)
        })
        .take(MOST_PLANES)
        .collect();
    let mut found = Vec::new();
    let mut push = |rows: &[(Point, f64)]| {
        if let Some(shift) = least(rows) {
            let length = (dot(shift, shift).sqrt() * (1.0 + 1e-9)).next_up();
            if length <= most {
                found.push((length, shift));
            }
        }
    };
    let steps = |guide: &Guide| {
        let step = guide.width * (1.0 + 1e-9);
        if step == 0.0 {
            vec![0.0]
        } else {
            vec![-step, step]
        }
    };
    for through in [-own, own] {
        push(&[(slab.normal, through)]);
        for (index, first) in guides.iter().enumerate() {
            for one in steps(first) {
                push(&[(slab.normal, through), (first.normal, one)]);
                for second in &guides[index + 1..] {
                    for two in steps(second) {
                        push(&[
                            (slab.normal, through),
                            (first.normal, one),
                            (second.normal, two),
                        ]);
                    }
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found
}

/// The shortest vector whose product with each normal is the number beside
/// it; `None` where the normals are close to dependent.
pub(super) fn least(rows: &[(Point, f64)]) -> Option<Point> {
    // Gram-Schmidt: the part of each normal across those before it, and
    // what of its number they do not give yet.
    let mut shift = [0.0; 3];
    let mut across: Vec<Point> = Vec::new();
    for (normal, value) in rows {
        let mut rest = *normal;
        for other in &across {
            rest = add(rest, *other, -dot(rest, *other));
        }
        let length = dot(rest, rest).sqrt();
        if length < 1.0 / MOST_WIDTHS {
            return None;
        }
        let rest = rest.map(|value| value / length);
        shift = add(shift, rest, (value - dot(shift, *normal)) / length);
        across.push(rest);
    }
    Some(shift)
}

/// How far apart the surfaces of any two readings of `root` lie, both ways,
/// `warped` being the authored nodes under a boolean with a warped face
/// (module documentation).
///
/// # Errors
///
/// Why no such distance is shown.
pub(super) fn reach(
    backend: &Compiler,
    graph: &GeometryGraph,
    root: NodeId,
    warped: &[NodeId],
    options: &ExecutionOptions,
) -> Result<f64, String> {
    let mut leaves = Vec::new();
    let solid = solid(
        &Source {
            backend,
            graph,
            warped,
            options,
        },
        root,
        &Transform3::IDENTITY,
        &mut leaves,
    )?;
    let search = Search {
        leaves,
        solid,
        work: Cell::new(0),
    };
    let all: Vec<Near> = search
        .leaves
        .iter()
        .map(|leaf| Near {
            plane: (0..leaf.plane.len()).collect(),
            slabs: (0..leaf.slabs.len()).collect(),
        })
        .collect();
    let mut cells = 0;
    let mut reach = 0.0_f64;
    for slab in search.leaves.iter().flat_map(|leaf| &leaf.slabs) {
        reach = reach.max(search.slab(slab, &all, &mut cells)?);
    }
    Ok(reach)
}

struct Source<'a> {
    backend: &'a Compiler,
    graph: &'a GeometryGraph,
    warped: &'a [NodeId],
    options: &'a ExecutionOptions,
}

impl Source<'_> {
    /// Whether a warped node lies at or under `id`.
    fn holds_warped(&self, id: NodeId) -> bool {
        self.warped.contains(&id)
            || match self.graph.get(id) {
                Some(GeometryNode::Instance(instance)) => self.holds_warped(instance.source),
                Some(GeometryNode::Collection(children)) => {
                    children.iter().any(|child| self.holds_warped(*child))
                }
                Some(GeometryNode::SolidOperation(SolidOperation::Boolean {
                    left, right, ..
                })) => self.holds_warped(*left) || self.holds_warped(*right),
                _ => false,
            }
    }

    fn triangles(&self, id: NodeId, transform: &Transform3) -> Result<Vec<Triangle>, String> {
        let mesh = self
            .backend
            .compile_mesh(self.graph, id, self.options)
            .map_err(|error| compilation_refused(&error))?;
        let points: Vec<Point> = mesh
            .positions
            .iter()
            .map(|point| transform.transform_point3(*point).to_array())
            .collect();
        if points
            .iter()
            .flatten()
            .any(|value| !value.is_finite() || value.abs() > EXACT_REACH)
        {
            return Err("an operand's coordinates are too large to follow the warp in".into());
        }
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.map(|index| points.get(index as usize).copied());
                Some([a?, b?, c?])
            })
            .collect::<Option<_>>()
            .ok_or_else(|| "an operand's mesh is not readable".into())
    }
}

/// The body under `id`, placed by `transform`, down to its warped nodes;
/// a part without any is one mesh.
fn solid(
    source: &Source<'_>,
    id: NodeId,
    transform: &Transform3,
    leaves: &mut Vec<Leaf>,
) -> Result<Solid, String> {
    if source.warped.contains(&id) {
        let faces = source
            .graph
            .get(id)
            .and_then(|node| outlines(node, transform))
            .ok_or("the outlines of a warped operand's faces are not readable")?;
        leaves.push(Leaf::warped(source.triangles(id, transform)?, &faces)?);
        return Ok(Solid::Leaf(leaves.len() - 1));
    }
    if !source.holds_warped(id) {
        leaves.push(Leaf::plain(source.triangles(id, transform)?));
        return Ok(Solid::Leaf(leaves.len() - 1));
    }
    match source.graph.get(id) {
        Some(GeometryNode::Instance(instance)) => solid(
            source,
            instance.source,
            &(*transform * instance.transform),
            leaves,
        ),
        Some(GeometryNode::Collection(children)) => Ok(Solid::Union(
            children
                .iter()
                .map(|child| solid(source, *child, transform, leaves))
                .collect::<Result<_, _>>()?,
        )),
        Some(GeometryNode::SolidOperation(SolidOperation::Boolean {
            left,
            right,
            operator,
        })) => Ok(Solid::Boolean(
            *operator,
            Box::new(solid(source, *left, transform, leaves)?),
            Box::new(solid(source, *right, transform, leaves)?),
        )),
        _ => Err("a warped operand is used other than in booleans".into()),
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use axiolid_mesh::TriMesh;
    use axioval_axiolid::{AxiolidGeometry, AxiolidProximityService};
    use axioval_engine::{ProximityRequest, ProximityService};

    use super::*;
    use crate::Fit;

    fn faceted(first: u32, corners: &[[f64; 3]; 8]) -> String {
        let mut data = String::new();
        for (index, [x, y, z]) in corners.iter().enumerate() {
            writeln!(
                data,
                "#{}=IFCCARTESIANPOINT(({x:?},{y:?},{z:?}));",
                first as usize + index
            )
            .unwrap();
        }
        let faces: [[usize; 4]; 6] = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let mut ids = Vec::new();
        for (index, face) in faces.iter().enumerate() {
            let [poly, bound, id] = [0, 1, 2].map(|o| first as usize + 8 + 3 * index + o);
            let points: Vec<String> = face
                .iter()
                .map(|c| format!("#{}", first as usize + c))
                .collect();
            writeln!(data, "#{poly}=IFCPOLYLOOP(({}));\n#{bound}=IFCFACEOUTERBOUND(#{poly},.T.);\n#{id}=IFCFACE((#{bound}));", points.join(",")).unwrap();
            ids.push(format!("#{id}"));
        }
        writeln!(
            data,
            "#{}=IFCCLOSEDSHELL(({}));\n#{}=IFCFACETEDBREP(#{});",
            first + 26,
            ids.join(","),
            first + 27,
            first + 26
        )
        .unwrap();
        data
    }

    /// The same body as an `IfcPolygonalFaceSet`, under the same number.
    fn face_set(first: u32, corners: &[[f64; 3]; 8]) -> String {
        let points: Vec<String> = corners
            .iter()
            .map(|[x, y, z]| format!("({x:?},{y:?},{z:?})"))
            .collect();
        let mut data = format!(
            "#{first}=IFCCARTESIANPOINTLIST3D(({}),$);\n",
            points.join(",")
        );
        for (index, face) in QUADS.iter().enumerate() {
            let [a, b, c, d] = face.map(|corner| corner + 1);
            writeln!(
                data,
                "#{}=IFCINDEXEDPOLYGONALFACE(({a},{b},{c},{d}));",
                first as usize + 1 + index
            )
            .unwrap();
        }
        let ids: Vec<String> = (first + 1..first + 7).map(|id| format!("#{id}")).collect();
        writeln!(
            data,
            "#{}=IFCPOLYGONALFACESET(#{first},.T.,({}),$);",
            first + 27,
            ids.join(",")
        )
        .unwrap();
        data
    }

    /// Whether bodies are written as faceted B-reps or as face sets.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Written {
        Breps,
        FaceSets,
    }

    fn boxed(lo: [f64; 3], hi: [f64; 3]) -> [[f64; 3]; 8] {
        [
            [lo[0], lo[1], lo[2]],
            [hi[0], lo[1], lo[2]],
            [hi[0], hi[1], lo[2]],
            [lo[0], hi[1], lo[2]],
            [lo[0], lo[1], hi[2]],
            [hi[0], lo[1], hi[2]],
            [hi[0], hi[1], hi[2]],
            [lo[0], hi[1], hi[2]],
        ]
    }

    fn model(written: Written, wall: &[[f64; 3]; 8], openings: &[[[f64; 3]; 8]]) -> String {
        let body = match written {
            Written::Breps => faceted,
            Written::FaceSets => face_set,
        };
        let mut data = body(100, wall);
        for (index, opening) in openings.iter().enumerate() {
            let at = 1000 + 100 * u32::try_from(index).unwrap();
            data += &body(at, opening);
            writeln!(data, "#{}=IFCSHAPEREPRESENTATION(#5,'Body','Brep',(#{}));\n#{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
               #{}=IFCOPENINGELEMENT('000000000000000000{}',$,$,$,$,#3,#{},$,$);\n#{}=IFCRELVOIDSELEMENT('000000000000000000{}',$,$,$,#90,#{});",
               at+30, at+27, at+31, at+30, at+32, at+32, at+31, at+33, at+33, at+32).unwrap();
        }
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n#2=IFCAXIS2PLACEMENT3D(#1,$,$);\n#3=IFCLOCALPLACEMENT($,#2);\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n#6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #7=IFCUNITASSIGNMENT((#6));\n#8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
             {data}#62=IFCSHAPEREPRESENTATION(#5,'Body','Brep',(#127));\n#63=IFCPRODUCTDEFINITIONSHAPE($,$,(#62));\n\
             #90=IFCWALL('0000000000000000000090',$,$,$,$,#3,#63,$,$);\nENDSEC;\nEND-ISO-10303-21;\n"
        )
    }

    const QUADS: [[usize; 4]; 6] = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];

    fn meshed(
        written: Written,
        wall: &[Point; 8],
        openings: &[[Point; 8]],
    ) -> Result<(TriMesh, Fit), String> {
        let model = axioval_ifc::read_ifc_step(model(written, wall, openings).as_bytes()).unwrap();
        let units = ifc_geometry::units::resolve(&model).unwrap();
        let backend = ifc_geometry::compile::default_backend();
        crate::mesh(
            &backend,
            &model,
            &units,
            &crate::Linear::default(),
            ifc_model::EntityId(90),
            false,
            crate::NetOptions::default(),
        )
        .map(|body| {
            let body = body.unwrap();
            (body.mesh, body.fit)
        })
    }

    /// The box's triangles, the diagonal of each face as its bit says.
    fn reading(corners: &[Point; 8], diagonals: usize) -> Vec<Triangle> {
        QUADS
            .iter()
            .enumerate()
            .flat_map(|(face, quad)| {
                let [a, b, c, d] = quad.map(|index| corners[index]);
                if diagonals >> face & 1 == 0 {
                    [[a, b, c], [a, c, d]]
                } else {
                    [[a, b, d], [b, c, d]]
                }
            })
            .collect()
    }

    fn mesh_of(triangles: &[Triangle]) -> TriMesh {
        let mut positions: Vec<Point3> = Vec::new();
        let mut indices = Vec::new();
        for corner in triangles.iter().flatten() {
            let point = Point3::from_array(*corner);
            let index = positions.iter().position(|known| *known == point);
            indices.push(
                u32::try_from(index.unwrap_or_else(|| {
                    positions.push(point);
                    positions.len() - 1
                }))
                .unwrap(),
            );
        }
        TriMesh::new(positions, indices)
    }

    fn id(name: &str) -> axioval_ir::ObjectId {
        axioval_ir::ObjectId::new(axioval_ir::SourceId::new("t", "m").unwrap(), name).unwrap()
    }

    /// The certified volume of the wall's reading less what it shares with
    /// each opening, which do not meet one another.
    fn cut_volume(wall: &[Triangle], openings: &[[Point; 8]]) -> (f64, f64) {
        let mut geometry = AxiolidGeometry::new().with_mesh(id("wall"), mesh_of(wall));
        for (index, opening) in openings.iter().enumerate() {
            geometry = geometry.with_mesh(id(&format!("o{index}")), mesh_of(&reading(opening, 0)));
        }
        let service = AxiolidProximityService::new(geometry);
        let own = service.measure_body_volume(&id("wall")).unwrap().volume();
        let mut volume = (own.lower_cubic_metres(), own.upper_cubic_metres());
        for index in 0..openings.len() {
            let request = ProximityRequest::try_new(id("wall"), id(&format!("o{index}"))).unwrap();
            let measured = service.measure_proximity(&request).unwrap();
            let shared = measured.intersection_volume().unwrap().shared();
            volume.0 -= shared.upper_cubic_metres();
            volume.1 -= shared.lower_cubic_metres();
        }
        volume
    }

    fn near(point: Point, triangles: &[Triangle]) -> f64 {
        triangles
            .iter()
            .map(|triangle| {
                let at = axiolid_measure::closest_point_on_triangle(
                    Point3::from_array(point),
                    triangle.map(Point3::from_array),
                )
                .unwrap();
                (at - Point3::from_array(point)).length()
            })
            .fold(f64::INFINITY, f64::min)
    }

    fn triangles(mesh: &TriMesh) -> Vec<Triangle> {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|corners| corners.map(|index| mesh.positions[index as usize].to_array()))
            .collect()
    }

    /// Points spread over a triangle, its corners and edges included.
    fn spread([a, b, c]: &Triangle) -> Vec<Point> {
        const STEPS: u32 = 7;
        (0..=STEPS)
            .flat_map(|i| (0..=STEPS - i).map(move |j| (f64::from(i), f64::from(j))))
            .map(|(i, j)| {
                add(
                    add(*a, sub(*b, *a), i / f64::from(STEPS)),
                    sub(*c, *a),
                    j / f64::from(STEPS),
                )
            })
            .collect()
    }

    struct Random(u64);

    impl Random {
        fn below(&mut self, below: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) % below
        }

        #[allow(clippy::cast_precision_loss)]
        fn between(&mut self, low: f64, high: f64) -> f64 {
            low + (high - low) * self.below(1 << 40) as f64 / (1_u64 << 40) as f64
        }
    }

    /// One wall of the sweep, held against every reading it is tried with:
    /// whether it was measured.
    #[allow(clippy::too_many_lines)] // One configuration, tried every way.
    fn holds(written: Written, round: usize, random: &mut Random) -> bool {
        let size = [
            random.between(1.5, 6.0),
            random.between(0.1, 0.5),
            random.between(2.2, 3.2),
        ];
        let warp = [1e-8, 1e-7, 1e-6, 1e-5, 1e-4][round % 5];
        let mut wall = boxed([0.0; 3], size);
        // One corner along the thickness, or several any way.
        if round.is_multiple_of(2) {
            wall[6][1] += warp;
        } else {
            for corner in &mut wall {
                for value in corner {
                    *value += random.between(-warp, warp);
                }
            }
        }
        // An opening ending near the wall's far face: past it, on it, or
        // short of it by about the warp.
        let end = size[1]
            + match random.below(6) {
                0 => 0.0,
                1 => 0.4 * warp,
                2 => 3.0 * warp,
                3 => -3.0 * warp,
                _ => 0.1,
            };
        let sill = [0.0, 0.9][usize::try_from(random.below(2)).unwrap()];
        let mut openings = vec![boxed([0.3, -0.1, sill], [0.8, end, 2.0])];
        if random.below(2) == 0 {
            openings.push(boxed([0.95, -0.1, 0.4], [1.3, size[1] + 0.05, 1.9]));
        }
        let (sin, cos) = [(0.0, 1.0), (0.5, 0.75_f64.sqrt()), (0.8, 0.6)][round / 2 % 3];
        let away = [[0.0; 3], [-31.7, 412.9, 3.3], [2911.0, -1873.0, 7.0]][round / 6 % 3];
        for corner in wall.iter_mut().chain(openings.iter_mut().flatten()) {
            let [x, y, z] = *corner;
            *corner = [
                x * cos - y * sin + away[0],
                x * sin + y * cos + away[1],
                z + away[2],
            ];
        }
        let started = std::time::Instant::now();
        let r = meshed(written, &wall, &openings);
        println!("T {round} {:?}", started.elapsed());
        if std::env::var("FAST").is_ok() && r.is_ok() {
            return true;
        }
        let (mesh, fit) = match r /*meshed(&wall, &openings)*/ {
            Ok((mesh, Fit::Within(bound))) => (mesh, bound),
            // A warp the rounding of the placement hides.
            Ok((_, Fit::Exact)) => return true,
            Err(why) => {
                // A face set within rounding is cut as a plane one, which the
                // compiler may refuse.
                let refused = why.contains("operand of a boolean")
                    || written == Written::FaceSets && why.contains("mesh compilation refused");
                assert!(refused, "{round}: {why}");
                return false;
            }
        };
        // The compiler reads far coordinates to within its tolerance.
        assert!(fit <= 20.0 * warp + 1.1e-3, "{round}: {fit} for {warp}");
        let geometry = AxiolidGeometry::new().with_tessellated_mesh(id("cut"), mesh.clone(), fit);
        let measured = AxiolidProximityService::new(geometry)
            .measure_body_volume(&id("cut"))
            .unwrap()
            .volume();
        let own = triangles(&mesh);
        let tools: Vec<Vec<Triangle>> =
            openings.iter().map(|opening| reading(opening, 0)).collect();
        for diagonals in [0, 63, usize::try_from(random.below(64)).unwrap()] {
            let label = format!("{round}, diagonals {diagonals}, within {fit}");
            let host = reading(&wall, diagonals);
            let (lower, upper) = cut_volume(&host, &openings);
            assert!(
                measured.lower_cubic_metres() <= upper && lower <= measured.upper_cubic_metres(),
                "{label}: [{lower}, {upper}] outside {measured:?}"
            );
            let inside = |of: &[Triangle], point: Point| winding(of.iter().copied(), point) > 0.5;
            let solid = |point: Point| {
                inside(&host, point) && !tools.iter().any(|tool| inside(tool, point))
            };
            // Whether some of what lies about `point` is solid, some not:
            // then the reading's surface passes that near.
            let meets = |point: Point, about: f64| {
                // Towards the corners of a box along the wall, off its
                // faces' planes, and nearly straight across each pair of
                // them, the warps' directions, and nearer by halves: a skin between
                // two of the farthest may be thin.
                let held: Vec<bool> = std::iter::successors(Some(about), |about| Some(about / 2.0))
                    .take_while(|about| *about >= 1e-9)
                    .flat_map(|about| (0..32).map(move |step| (about, step)))
                    .map(|(about, step)| {
                        let sides = [step & 1, step >> 1 & 1, step >> 2 & 1]
                            .map(|side| f64::from(side) - 0.5);
                        let toward: Point = std::array::from_fn(|axis| {
                            let across = step < 8 || usize::try_from(step / 8) == Ok(axis + 1);
                            sides[axis] * if across { 1.0 } else { 0.1 }
                        });
                        let toward = unit(toward).unwrap();
                        let toward = [
                            toward[0] * cos - toward[1] * sin,
                            toward[0] * sin + toward[1] * cos,
                            toward[2],
                        ];
                        solid(add(point, toward, about))
                    })
                    .collect();
                held.contains(&true) && held.contains(&false)
            };
            let slack = fit + 1e-12;
            for point in host.iter().chain(tools.iter().flatten()).flat_map(spread) {
                assert!(
                    near(point, &own) <= slack || !meets(point, 1e-9),
                    "{label}: the reading at {point:?}"
                );
            }
            for point in own.iter().flat_map(spread) {
                assert!(
                    meets(point, slack.max(1e-9)),
                    "{label}: the mesh at {point:?}"
                );
            }
        }
        true
    }

    /// Walls with openings and warped faces, turned and moved, the openings
    /// past the far face, short of it and on it: each that is measured holds
    /// the volume of any reading of its faces, and its surfaces lie as near
    /// as declared, both ways. `AXIOVAL_SWEEP` names more rounds, from
    /// `AXIOVAL_SWEEP_FROM` on.
    #[test]
    fn a_cut_wall_with_warped_faces_holds_every_reading_of_them() {
        let stated = |name: &str| std::env::var(name).ok()?.parse::<usize>().ok();
        let first = stated("AXIOVAL_SWEEP_FROM").unwrap_or(0);
        let rounds: Vec<usize> = match stated("AXIOVAL_SWEEP") {
            Some(rounds) => (first..first + rounds).collect(),
            None => vec![4, 7, 14, 23, 28],
        };
        let measured: Vec<usize> = rounds
            .iter()
            .copied()
            .filter(|round| {
                let seed = 0x9e37_79b9_7f4a_7c15 ^ (*round as u64 + 1) << 20;
                let breps = holds(Written::Breps, *round, &mut Random(seed));
                // A face set is measured where a B-rep is, and where its
                // warp is its coordinates' rounding (#537).
                let sets = holds(Written::FaceSets, *round, &mut Random(seed));
                assert!(sets || !breps, "{round}");
                breps
            })
            .collect();
        println!("{} of {} measured", measured.len(), rounds.len());
        if rounds.len() == 5 {
            assert_eq!(measured, [14, 23, 28]);
        }
    }

    /// The wall of #526: 2 m by 0.2 m by 2.5 m with one corner moved by
    /// `moved` along its thickness.
    fn moved(moved: f64) -> [Point; 8] {
        let mut wall = boxed([0.0; 3], [2.0, 0.2, 2.5]);
        wall[6][1] += moved;
        wall
    }

    #[test]
    fn an_opening_across_a_warped_face_is_cut_and_one_along_it_is_refused() {
        let across = boxed([0.8, -0.1, 0.0], [1.6, 0.3, 2.0]);
        assert_eq!(
            meshed(Written::Breps, &moved(0.0), &[across]).map(|(_, fit)| fit),
            Ok(Fit::Exact)
        );
        for moving in [1e-8, 1e-6, 1e-5, 1e-4] {
            let (_, fit) = meshed(Written::Breps, &moved(moving), &[across]).unwrap();
            let Fit::Within(bound) = fit else {
                panic!("{moving}: {fit:?}");
            };
            // The face's readings lie up to half the move apart.
            assert!(
                moving / 2.0 <= bound && bound <= 3.0 * moving + 1.1e-6,
                "{moving}: {bound}"
            );
            // An opening that ends in the face as stated leaves a skin over
            // all of it in one reading and none in another. The compiler
            // measures its mesh of either within a millimetre.
            let along = boxed([0.8, -0.1, 1.0], [1.6, 0.2, 2.0]);
            let refused = meshed(Written::Breps, &moved(moving), &[along]).unwrap_err();
            assert!(
                refused.contains("another operand's face lies along the warped one"),
                "{refused}"
            );
        }
        // Ended past the warp, a skin stands in every reading.
        let short = boxed([0.8, -0.1, 1.0], [1.6, 0.199, 2.0]);
        assert!(matches!(
            meshed(Written::Breps, &moved(1e-5), &[short]),
            Ok((_, Fit::Within(bound))) if bound < 5e-5
        ));
    }

    /// Uncut face sets with warped faces, turned and moved: each is declared
    /// within a bound that holds the surface and the volume of every reading
    /// of its faces, and is exact only where they are its coordinates'
    /// rounding apart (#537). `AXIOVAL_SWEEP` names more rounds.
    #[test]
    fn an_uncut_face_set_with_warped_faces_holds_every_reading_of_them() {
        let rounds = std::env::var("AXIOVAL_SWEEP")
            .ok()
            .and_then(|rounds| rounds.parse().ok())
            .unwrap_or(48);
        let (mut exact, mut within) = (0, 0);
        for round in 0..rounds {
            let mut random = Random(0x9e37_79b9_7f4a_7c15 ^ (round as u64 + 1) << 20);
            let size = [
                random.between(0.5, 9.0),
                random.between(0.1, 0.5),
                random.between(0.3, 3.2),
            ];
            let warp = [0.0, 1e-9, 1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 6e-4][round % 8];
            let (sin, cos) = [(0.0, 1.0), (0.5, 0.75_f64.sqrt()), (0.8, 0.6)][round / 8 % 3];
            let away = [[0.0; 3], [2911.0, -1873.0, 7.0]][round / 24 % 2];
            let mut wall = boxed([0.0; 3], size);
            for corner in &mut wall {
                let [x, y, z] = corner.map(|value| value + random.between(-warp, warp));
                *corner = [
                    x * cos - y * sin + away[0],
                    x * sin + y * cos + away[1],
                    z + away[2],
                ];
            }
            // The least distance between the two diagonals of a face, which
            // its two triangulations lie apart where they cross.
            let apart = QUADS
                .iter()
                .map(|quad| {
                    let [a, b, c, d] = quad.map(|index| wall[index]);
                    unit(cross(sub(c, a), sub(d, b))).map_or(0.0, |n| dot(sub(b, a), n).abs())
                })
                .fold(0.0, f64::max);
            let (mesh, fit) = meshed(Written::FaceSets, &wall, &[]).unwrap();
            let diagonal = dot(size, size).sqrt();
            let bound = match fit {
                Fit::Exact => {
                    assert!(
                        apart <= 1.5 * diagonal / 8_388_608.0 + 1e-9,
                        "{round}: {apart}"
                    );
                    exact += 1;
                    continue;
                }
                Fit::Within(bound) => bound,
            };
            within += 1;
            assert!(
                warp > 0.0 && apart <= bound && bound <= 4.0 * warp,
                "{round}: {bound}"
            );
            let geometry =
                AxiolidGeometry::new().with_tessellated_mesh(id("set"), mesh.clone(), bound);
            let measured = AxiolidProximityService::new(geometry)
                .measure_body_volume(&id("set"))
                .unwrap()
                .volume();
            let own = triangles(&mesh);
            for diagonals in [0, 63, usize::try_from(random.below(64)).unwrap()] {
                let other = reading(&wall, diagonals);
                let (lower, upper) = cut_volume(&other, &[]);
                assert!(
                    measured.lower_cubic_metres() <= upper
                        && lower <= measured.upper_cubic_metres(),
                    "{round}, {diagonals}: [{lower}, {upper}] outside {measured:?}"
                );
                for (one, two) in [(&own, &other), (&other, &own)] {
                    for point in one.iter().flat_map(spread) {
                        let off = near(point, two);
                        assert!(
                            off <= bound + 1e-12,
                            "{round}, {diagonals}: {off} of {bound}"
                        );
                    }
                }
            }
        }
        println!("{exact} exact, {within} within");
        assert!(exact > 0 && within > rounds / 3);
    }

    /// The warp is the width of the slab a face's corners span, holes and
    /// placement included, wherever the mesh lies.
    #[test]
    fn a_polygons_warp_is_the_width_its_placed_corners_span() {
        use axiolid_mesh::PolygonFace;
        let lifted = |lift: f64, away: f64, hole: f64| {
            let positions = [
                [0.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [2.0, 2.0, lift],
                [0.0, 2.0, 0.0],
                [0.5, 0.5, 0.0],
                [0.5, 1.0, hole],
                [1.0, 0.5, 0.0],
            ]
            .map(|[x, y, z]| Point3::new(x + away, y - away, z));
            PolygonMesh {
                positions: positions.to_vec(),
                faces: vec![PolygonFace {
                    outer: vec![0, 1, 2, 3],
                    holes: vec![vec![4, 5, 6]],
                }],
            }
        };
        let flat = Transform3::IDENTITY;
        let turned = Transform3::from_rotation_z(0.5)
            * Transform3::from_rotation_x(1.1)
            * Transform3::from_translation(Vec3::new(5.6e6, -4e5, 12.0));
        for transform in [flat, turned] {
            for away in [0.0, 1024.0] {
                assert!(polygon_warp(&lifted(0.0, away, 0.0), &transform).abs() <= 0.0);
                // 0.2 µm is less than the 0.34 µm a body 2.8 m across rounds.
                assert!(polygon_warp(&lifted(4e-7, away, 0.0), &transform).abs() <= 0.0);
                let half = polygon_warp(&lifted(1e-3, away, 0.0), &transform);
                assert!((half - 5e-4).abs() < 1e-9, "{half}");
                let hole = polygon_warp(&lifted(0.0, away, 1e-3), &transform);
                assert!((hole - 1e-3).abs() < 1e-9, "{hole}");
            }
        }
        let doubled = Transform3::from_scale(Vec3::splat(2.0));
        let warp = polygon_warp(&lifted(1e-3, 0.0, 0.0), &doubled);
        assert!((warp - 1e-3).abs() < 1e-9, "{warp}");
    }
}
