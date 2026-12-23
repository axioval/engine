//! How far a part lies from itself less an opening that cuts it in slivers
//! only (#575).
//!
//! # The question
//!
//! The layers of a wall may carry an opening's outline already, written a
//! fraction of a millimetre off the opening the wall states. The opening then
//! takes slivers off them, and where the subtraction itself is refused, as with
//! a warped face for an operand ([`warped`](super::warped)), the part before it
//! is all there is. It stands for the part cut as far as the two lie apart.
//!
//! A small shared volume does not say how far: a thin sheet of overlap inside
//! the part leaves a slit there, metres from its surface, and a needle reaching
//! in a hole. Nor does a thin overlap at the surface where it takes all the
//! material there is, as from a fin.
//!
//! # The bound
//!
//! Let the part's surface lie within `a` of its mesh and the opening's within
//! `b` of its own. The two bodies, the part's mesh and the true part less the
//! true opening, differ beyond `a` only by points that may lie in both, `E`: in
//! the opening's cells grown by `b`, and not farther than `a` outside the part's
//! mesh. Say each point of `E` has within `D`
//!
//! - one surely void: farther than `a` outside the part's mesh, and
//! - one surely solid: farther than `a` inside it and in no grown cell of the
//!   opening.
//!
//! Both bodies are void at the first and solid at the second, so the surface of
//! each passes between them, within `D` of the point of `E`. A point of either
//! surface lies in `E` or is one of the part's, within `a` of the other's or of
//! one in `E`. So the surfaces lie within `D + a` of each other, both ways,
//! which is what a body's deviation states.
//!
//! A point of a sheet inside the part has no void near and is refused by that,
//! as a needle's tip is; a fin the opening swallows has no solid near.
//!
//! # Finding it
//!
//! The grown cells are cut along the part's faces that cross them. A cell apart
//! from the part holds nothing of `E`. For any other a shift is sought that
//! moves the whole cell beyond a face of the part, and one that moves it beyond
//! a face of the opening and within the part's faces beside it: every point of
//! the cell then has its two within the longer. That a shifted cell is clear is
//! decided against every triangle and cell there, never by the faces it was
//! found with. A cell with no such shift within [`MOST`] is halved, until its
//! middle has none either.

use super::warped::{Convex, add, apart, extent, least, unit};
use super::{
    Fit, OpeningCell, Plane, Polytope, TOLERANCE, VerticalExtentBounds, cross, dot, sub, winding,
};

type Point = [f64; 3];
type Triangle = [Point; 3];

/// The farthest a part may be declared from itself less the opening, in
/// metres: the chord error a curved body may be meshed with ([`TOLERANCE`]).
const MOST: f64 = TOLERANCE.linear();

/// How much farther than known a point must be to be surely there: above the
/// rounding of coordinates and of the planes the opening's cells are read
/// from ([`super::CONVEX_SLACK`]).
const PAD: f64 = 4e-9;

/// Cells looked at before giving up, and triangles compared with them.
const MOST_CELLS: usize = 20_000;
const MOST_WORK: usize = 100_000_000;

/// The cosine of the angle within which two faces are passed by one shift.
const ALL_BUT_PARALLEL: f64 = 0.9;

/// Faces beside a cell that a shift is kept within.
const MOST_FACES: usize = 8;

/// A closed mesh's triangles with their outward planes.
struct Part {
    triangles: Vec<(Triangle, Point, (Point, Point))>,
    off: f64,
}

/// The plane of a face of the part beside a cell, outward, with how far along
/// it the cell must move to lie beyond it, and against it to lie within.
struct Face {
    normal: Point,
    beyond: f64,
    inside: f64,
}

/// `own`, or as much more as lets one shift along `direction` do what is
/// `needed` along each normal all but parallel to it too.
fn along(direction: Point, own: f64, needed: impl Iterator<Item = (Point, f64)>) -> f64 {
    needed.fold(own, |most, (normal, by)| {
        let turned = dot(normal, direction);
        if turned > ALL_BUT_PARALLEL && by / turned <= MOST {
            most.max(by / turned)
        } else {
            most
        }
    })
}

struct Search {
    part: Part,
    /// The opening's cells, grown, with the planes bounding them.
    opening: Vec<(Convex, Vec<Plane>)>,
    work: std::cell::Cell<usize>,
}

fn deviation(fit: Fit) -> f64 {
    match fit {
        Fit::Exact => 0.0,
        Fit::Within(deviation) => deviation,
    }
}

/// How far the mesh of a part, known within `fit`, lies at the most from the
/// true part less the openings `voids`, both ways; `None` where that is not
/// shown to be within [`MOST`].
pub(super) fn within(
    part: &axiolid_mesh::TriMesh,
    fit: Fit,
    voids: &[(&axiolid_mesh::TriMesh, Fit)],
) -> Option<f64> {
    let off = deviation(fit);
    let search = Search {
        part: Part::of(part, off)?,
        opening: voids
            .iter()
            .flat_map(|(void, fit)| {
                let grown = deviation(*fit) + PAD;
                OpeningCell::pieces(void)
                    .into_iter()
                    .flat_map(|(cells, _)| cells)
                    .map(move |cell| grow(&cell, grown))
            })
            .collect::<Option<_>>()?,
        work: std::cell::Cell::new(0),
    };
    if off >= MOST {
        return None;
    }
    let (mut most, mut looked) = (0.0_f64, 0);
    for (cell, _) in &search.opening {
        most = most.max(search.cell(cell, &mut looked)?);
    }
    Some((most + off) * (1.0 + 4.0 * f64::EPSILON))
}

/// What elevations a part, known within `fit` and `stated` to lie so high,
/// still lies between with something taken off it. How far down and up it
/// reaches is then known by its deviation alone.
pub(super) fn height(
    part: &axiolid_mesh::TriMesh,
    fit: Fit,
    stated: Option<VerticalExtentBounds>,
) -> Option<VerticalExtentBounds> {
    let off = deviation(fit);
    let (low, high) = super::mesh_box(part).map(|(min, max)| (min[2] - off, max[2] + off))?;
    let outer = stated.map_or((low, high), |stated| {
        (low.max(stated.outer.0), high.min(stated.outer.1))
    });
    Some(VerticalExtentBounds { outer, inner: None })
}

/// The cell with its planes moved out by `by`, as far as its corners' box
/// grown as much reaches: it holds every point within `by` of the cell. `None`
/// for one without extent.
fn grow(cell: &OpeningCell, by: f64) -> Option<(Convex, Vec<Plane>)> {
    let (low, high) = extent(&cell.corners);
    let mut shape = Polytope::cuboid(low.map(|value| value - by), high.map(|value| value + by));
    let planes: Vec<Plane> = cell
        .planes
        .iter()
        .map(|(normal, offset)| (*normal, offset + by))
        .collect();
    for (normal, offset) in &planes {
        if let Some((inside, _)) = shape.split(*normal, *offset, PAD / 10.0) {
            shape = inside;
        }
    }
    let shape = Convex::new(shape);
    (shape.corners().len() > 3).then_some((shape, planes))
}

impl Part {
    fn of(mesh: &axiolid_mesh::TriMesh, off: f64) -> Option<Self> {
        let corners: Vec<Triangle> = mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.map(|index| {
                    mesh.positions
                        .get(index as usize)
                        .map(axiolid_core::Point3::to_array)
                });
                Some([a?, b?, c?])
            })
            .collect::<Option<_>>()?;
        // About a corner of the part, so site coordinates do not flip the
        // sign that orients its faces (#452).
        let origin = corners.first()?[0];
        let volume: f64 = corners
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.map(|corner| sub(corner, origin));
                dot(a, cross(b, c))
            })
            .sum();
        if !volume.is_finite() || volume == 0.0 {
            return None;
        }
        let triangles = corners
            .into_iter()
            .filter_map(|triangle| {
                let [a, b, c] = triangle;
                let normal = unit(cross(sub(b, a), sub(c, a)))?;
                let outward = normal.map(|value| volume.signum() * value);
                Some((triangle, outward, extent(&triangle)))
            })
            .collect();
        Some(Self { triangles, off })
    }
}

impl Search {
    /// The faces of the part within [`MOST`] of `cell`, by index.
    fn near(&self, cell: &Convex, among: &[usize]) -> Vec<usize> {
        self.work.set(self.work.get() + among.len());
        let gap = 2.0 * MOST + self.part.off + PAD;
        among
            .iter()
            .copied()
            .filter(|index| !apart(cell.extent(), &self.part.triangles[*index].2, gap))
            .collect()
    }

    /// Whether the shifted `cell` lies farther than the part is known within
    /// from every face of it, and then whether inside it. The faces `near`
    /// are all that lie as near.
    fn held(&self, cell: &Convex, shift: Point, near: &[usize]) -> Option<bool> {
        let off = self.part.off + PAD;
        self.work.set(self.work.get() + near.len());
        if near
            .iter()
            .any(|index| cell.near_triangle(shift, &self.part.triangles[*index].0, off))
        {
            return None;
        }
        self.work.set(self.work.get() + self.part.triangles.len());
        let turns = winding(
            self.part.triangles.iter().map(|(triangle, ..)| *triangle),
            add(cell.middle(), shift, 1.0),
        );
        // A closed mesh winds round a point a whole number of times.
        let whole = turns.round();
        ((turns - whole).abs() < 1e-3).then_some(whole != 0.0)
    }

    fn void(&self, cell: &Convex, shift: Point, near: &[usize]) -> bool {
        self.held(cell, shift, near) == Some(false)
    }

    fn solid(&self, cell: &Convex, shift: Point, near: &[usize]) -> bool {
        !self
            .opening
            .iter()
            .any(|(other, _)| cell.meets_convex(shift, other))
            && self.held(cell, shift, near) == Some(true)
    }

    /// The planes of the part's faces `near` a cell whose least corner along a
    /// direction is `low`, the nearest first.
    fn faces(&self, near: &[usize], low: &dyn Fn(Point) -> f64) -> Vec<Face> {
        let off = self.part.off + 2.0 * PAD;
        let mut faces: Vec<Face> = Vec::new();
        for index in near {
            let ([corner, ..], normal, _) = &self.part.triangles[*index];
            let level = dot(*corner, *normal);
            let face = Face {
                normal: *normal,
                beyond: level + off - low(*normal),
                inside: off - level - low(normal.map(|value| -value)),
            };
            let known = faces.iter().any(|other| {
                let across = cross(other.normal, face.normal);
                dot(across, across) < 1e-18
                    && dot(other.normal, face.normal) > 0.0
                    && (other.beyond - face.beyond).abs() < PAD
            });
            if !known && (face.beyond.abs() <= MOST || face.inside.abs() <= MOST) {
                faces.push(face);
            }
        }
        faces.sort_by(|a, b| a.beyond.abs().total_cmp(&b.beyond.abs()));
        faces.truncate(MOST_FACES);
        faces
    }

    /// The planes of the opening's cells beside a cell whose least corner
    /// along a direction is `low`, each with how far the cell must move along
    /// it to lie beyond, the nearest first. Not the planes of its own cell
    /// alone: the wedge between the two readings of a warped face ends at a
    /// jamb without a face there.
    fn leaving(&self, cell: &Convex, low: &dyn Fn(Point) -> f64) -> Vec<Plane> {
        let mut found: Vec<Plane> = Vec::new();
        for (_, planes) in self
            .opening
            .iter()
            .filter(|(other, _)| !apart(cell.extent(), other.extent(), 2.0 * MOST))
        {
            for (normal, offset) in planes {
                let by = offset + PAD - low(*normal);
                let known = found.iter().any(|(other, far)| {
                    let across = cross(*other, *normal);
                    dot(across, across) < 1e-18
                        && dot(*other, *normal) > 0.0
                        && (far - by).abs() < PAD
                });
                if !known && by.abs() <= MOST {
                    found.push((*normal, by));
                }
            }
        }
        found.sort_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
        found.truncate(MOST_FACES);
        found
    }

    /// The least length found of a shift of `cell` into void, and into solid
    /// beyond a face of the opening; the longer of the two.
    fn shifts(&self, cell: &Convex, near: &[usize]) -> Option<f64> {
        let low = |normal: Point| {
            cell.corners()
                .iter()
                .map(|corner| dot(*corner, normal))
                .fold(f64::INFINITY, f64::min)
        };
        let faces = self.faces(near, &low);
        let least_of = |rows: Vec<Vec<(Point, f64)>>, holds: &dyn Fn(Point) -> bool| {
            let mut found: Vec<(f64, Point)> = rows
                .iter()
                .filter_map(|rows| least(rows))
                .map(|shift| ((dot(shift, shift).sqrt() * (1.0 + 1e-9)).next_up(), shift))
                .filter(|(length, _)| *length <= MOST)
                .collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            found
                .into_iter()
                .find(|(_, shift)| holds(*shift))
                .map(|(length, _)| length)
        };
        let mut out = vec![Vec::new()];
        for (index, face) in faces.iter().enumerate() {
            let needed = faces.iter().map(|face| (face.normal, face.beyond));
            let one = (face.normal, along(face.normal, face.beyond, needed));
            out.push(vec![one]);
            for other in &faces[index + 1..] {
                out.push(vec![one, (other.normal, 0.0)]);
                out.push(vec![(face.normal, 0.0), (other.normal, other.beyond)]);
                out.push(vec![one, (other.normal, other.beyond)]);
            }
        }
        let void = least_of(out, &|shift| self.void(cell, shift, near))?;
        let mut away = Vec::new();
        let inward = |face: &Face| (face.normal.map(|value| -value), face.inside.max(0.0));
        for (normal, offset) in self.leaving(cell, &low) {
            let leave = along(normal, offset, faces.iter().map(inward));
            let leave = (normal, leave);
            away.push(vec![leave]);
            for (index, first) in faces.iter().enumerate() {
                away.push(vec![leave, inward(first)]);
                for second in &faces[index + 1..] {
                    away.push(vec![leave, inward(first), inward(second)]);
                }
            }
        }
        let solid = least_of(away, &|shift| self.solid(cell, shift, near))?;
        Some(void.max(solid))
    }

    /// The least `D` found over the points of `E` in one grown cell.
    fn cell(&self, cell: &Convex, looked: &mut usize) -> Option<f64> {
        let all: Vec<usize> = (0..self.part.triangles.len()).collect();
        let mut most = 0.0_f64;
        let mut open = vec![(cell.clone(), all)];
        while let Some((cell, near)) = open.pop() {
            *looked += 1;
            if *looked > MOST_CELLS || self.work.get() > MOST_WORK {
                return None;
            }
            let near = self.near(&cell, &near);
            if self.void(&cell, [0.0; 3], &near) {
                continue;
            }
            // What lies beyond a face of the part beside it, clear of it, is
            // cut off first: an opening beside a jamb leaves the layer there
            // that may lie in both.
            let beyond = self.part.off + 2.0 * PAD;
            let crossed = near.iter().find_map(|index| {
                let (triangle, normal, _) = &self.part.triangles[*index];
                cell.near_triangle([0.0; 3], triangle, beyond)
                    .then(|| {
                        let level = dot(*normal, triangle[0]) + beyond;
                        cell.shape().split(*normal, level, PAD / 2.0)
                    })
                    .flatten()
            });
            let halves = if crossed.is_some() {
                crossed
            } else if let Some(length) = self.shifts(&cell, &near) {
                most = most.max(length);
                continue;
            } else {
                let middle = Convex::point(cell.middle());
                if !self.void(&middle, [0.0; 3], &near) && self.shifts(&middle, &near).is_none() {
                    return None;
                }
                cell.halved()
            };
            let (one, other) = halves?;
            open.push((Convex::new(one), near.clone()));
            open.push((Convex::new(other), near));
        }
        Some(most)
    }
}

#[cfg(test)]
mod tests {
    use axiolid_core::Point3;
    use axiolid_mesh::TriMesh;

    use super::{Fit, MOST, within};

    /// Boxes as one mesh, unjoined, turned by `angle` about the vertical and
    /// moved by `offset`.
    fn boxes(boxes: &[[[f64; 2]; 3]], (angle, offset): (f64, [f64; 3])) -> TriMesh {
        let (sin, cos) = angle.sin_cos();
        let (mut positions, mut indices) = (Vec::new(), Vec::new());
        for [x, y, z] in boxes {
            let base = u32::try_from(positions.len()).unwrap();
            for corner in 0..8_usize {
                let at = [x[corner & 1], y[corner >> 1 & 1], z[corner >> 2]];
                positions.push(Point3::new(
                    offset[0] + cos * at[0] - sin * at[1],
                    offset[1] + sin * at[0] + cos * at[1],
                    offset[2] + at[2],
                ));
            }
            for [a, b, c, d] in [
                [0, 2, 3, 1],
                [4, 5, 7, 6],
                [0, 1, 5, 4],
                [2, 6, 7, 3],
                [0, 4, 6, 2],
                [1, 3, 7, 5],
            ] {
                indices.extend([a, b, c, a, c, d].map(|corner| base + corner));
            }
        }
        TriMesh::new(positions, indices)
    }

    const PLACES: [(f64, [f64; 3]); 3] = [
        (0.0, [0.0; 3]),
        (0.101_06, [88.9, -16.9, -1.67]),
        (0.7, [2911.0, -1873.0, 207.0]),
    ];

    /// A layer from x 0 to 1.5, 0.1 thick and 3 high, beside a door from
    /// x 1.5 on.
    const LAYER: [[f64; 2]; 3] = [[0.0, 1.5], [-0.1, 0.0], [0.0, 3.0]];

    fn door(from: f64) -> [[f64; 2]; 3] {
        [[from, 2.5], [-0.2, 0.2], [0.0, 2.1]]
    }

    #[test]
    fn a_layer_cut_by_a_sliver_is_declared_within_its_thickness() {
        for place in PLACES {
            for off in [0.0, 1.5e-9, 1e-6, 2e-5] {
                for depth in [0.0, 1e-6, 5e-5, 2e-4, 7e-4] {
                    let fit = if off == 0.0 {
                        Fit::Exact
                    } else {
                        Fit::Within(off)
                    };
                    let found = within(
                        &boxes(&[LAYER], place),
                        fit,
                        &[(&boxes(&[door(1.5 - depth)], place), Fit::Exact)],
                    )
                    .unwrap_or_else(|| panic!("{place:?} {off} {depth}"));
                    assert!(
                        found >= depth + off && found <= depth + 4.0 * off + 1e-7,
                        "{place:?} {off} {depth}: {found}"
                    );
                }
            }
        }
    }

    #[test]
    fn what_reaches_deep_or_takes_all_is_not_declared() {
        for place in PLACES {
            let layer = boxes(&[LAYER], place);
            // The door a millimetre and a half in.
            let deep = [door(1.4985)];
            // Beside a sliver of a tenth of a millimetre: a sheet of overlap
            // inside the layer, one open to its end, a needle from its end,
            // and one through its thickness.
            let sheet = [door(1.4999), [[0.4, 1.2], [-0.2, 0.2], [1.0, 1.000_05]]];
            let open = [door(1.4999), [[0.9, 1.6], [-0.2, 0.2], [1.0, 1.000_05]]];
            let hidden = [door(1.4999), [[0.4, 1.2], [-0.08, -0.02], [1.0, 1.000_05]]];
            let needle = [
                door(1.4999),
                [[1.2, 1.6], [-0.050_05, -0.05], [1.0, 1.000_05]],
            ];
            let hole = [
                door(1.4999),
                [[0.7, 0.700_05], [-0.2, 0.2], [1.0, 1.000_05]],
            ];
            for (name, opening) in [
                ("deep", &deep[..]),
                ("sheet", &sheet),
                ("open", &open),
                ("hidden", &hidden),
                ("needle", &needle),
                ("hole", &hole),
            ] {
                for off in [0.0, 1e-6] {
                    let found = within(
                        &layer,
                        Fit::Within(off),
                        &[(&boxes(opening, place), Fit::Exact)],
                    );
                    assert_eq!(found, None, "{name} {off} {place:?}");
                }
            }
            // A fin of the layer half a millimetre thick, taken whole by an
            // opening that only grazes it: nothing solid is left near.
            let finned = boxes(&[LAYER, [[1.5, 1.9], [-0.0505, -0.05], [1.0, 2.0]]], place);
            let opening = boxes(&[door(1.5)], place);
            assert_eq!(within(&finned, Fit::Exact, &[(&opening, Fit::Exact)]), None);
        }
    }

    #[test]
    fn a_part_cut_reaches_no_higher_than_it_did() {
        use super::{VerticalExtentBounds, height};
        let layer = boxes(&[LAYER], PLACES[0]);
        let outer = |fit, stated: Option<(f64, f64)>| {
            let stated = stated.map(|outer| VerticalExtentBounds {
                outer,
                inner: Some(outer),
            });
            let found = height(&layer, fit, stated).unwrap();
            assert_eq!(found.inner, None);
            found.outer
        };
        assert_eq!(outer(Fit::Exact, None), (0.0, 3.0));
        assert_eq!(outer(Fit::Within(0.5), None), (-0.5, 3.5));
        assert_eq!(outer(Fit::Within(0.5), Some((0.0, 3.25))), (0.0, 3.25));
    }

    #[test]
    fn a_part_known_as_loosely_as_the_most_is_not_declared() {
        let place = PLACES[0];
        let opening = boxes(&[door(1.4999)], place);
        let found = within(
            &boxes(&[LAYER], place),
            Fit::Within(MOST),
            &[(&opening, Fit::Exact)],
        );
        assert_eq!(found, None);
    }

    type Box3 = [[f64; 2]; 3];

    /// A solid of the cells of a grid, and the rectangles of its surface.
    struct Grid {
        lines: [Vec<f64>; 3],
        filled: Vec<bool>,
    }

    impl Grid {
        /// The union of `solid` less that of `less`.
        fn of(solid: &[Box3], less: &[Box3]) -> Self {
            let lines = [0, 1, 2].map(|axis| {
                let mut line: Vec<f64> = solid
                    .iter()
                    .chain(less)
                    .flat_map(|bounds| bounds[axis])
                    .collect();
                line.sort_by(f64::total_cmp);
                line.dedup();
                line
            });
            let holds = |boxes: &[Box3], at: [f64; 3]| {
                boxes
                    .iter()
                    .any(|b| (0..3).all(|axis| b[axis][0] < at[axis] && at[axis] < b[axis][1]))
            };
            let mut filled = Vec::new();
            let middle = |axis: usize, k: usize| f64::midpoint(lines[axis][k], lines[axis][k + 1]);
            for i in 0..lines[0].len() - 1 {
                for j in 0..lines[1].len() - 1 {
                    for k in 0..lines[2].len() - 1 {
                        let at = [middle(0, i), middle(1, j), middle(2, k)];
                        filled.push(holds(solid, at) && !holds(less, at));
                    }
                }
            }
            Self { lines, filled }
        }

        fn at(&self, cell: [usize; 3]) -> bool {
            let count = [0, 1, 2].map(|axis: usize| self.lines[axis].len() - 1);
            (0..3).all(|axis| cell[axis] < count[axis])
                && self.filled[(cell[0] * count[1] + cell[1]) * count[2] + cell[2]]
        }

        /// Its surface: each face of a filled cell to one that is not, with
        /// the axis across it and whether it looks up along it.
        fn surface(&self) -> Vec<(Box3, usize, bool)> {
            let mut found = Vec::new();
            let count = [0, 1, 2].map(|axis: usize| self.lines[axis].len() - 1);
            for i in 0..count[0] {
                for j in 0..count[1] {
                    for k in 0..count[2] {
                        let cell = [i, j, k];
                        if !self.at(cell) {
                            continue;
                        }
                        for axis in 0..3 {
                            for up in [false, true] {
                                let mut next = cell;
                                next[axis] = if up {
                                    cell[axis] + 1
                                } else {
                                    cell[axis].wrapping_sub(1)
                                };
                                if self.at(next) {
                                    continue;
                                }
                                let mut face = [0, 1, 2].map(|a: usize| {
                                    [self.lines[a][cell[a]], self.lines[a][cell[a] + 1]]
                                });
                                let level = face[axis][usize::from(up)];
                                face[axis] = [level, level];
                                found.push((face, axis, up));
                            }
                        }
                    }
                }
            }
            found
        }

        fn mesh(&self) -> TriMesh {
            let (mut positions, mut indices) = (Vec::new(), Vec::new());
            for (face, axis, up) in self.surface() {
                let base = u32::try_from(positions.len()).unwrap();
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                for (a, b) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                    let mut point = [0.0; 3];
                    point[axis] = face[axis][0];
                    point[u] = face[u][a];
                    point[v] = face[v][b];
                    positions.push(Point3::from_array(point));
                }
                let order = if up {
                    [0, 1, 2, 0, 2, 3]
                } else {
                    [0, 2, 1, 0, 3, 2]
                };
                indices.extend(order.map(|corner: u32| base + corner));
            }
            TriMesh::new(positions, indices)
        }
    }

    /// The farthest a point of one surface, on a raster over each face, lies
    /// from the other: no more than the true distance, both ways.
    fn distance(one: &Grid, other: &Grid) -> f64 {
        let far = |from: &Grid, to: &Grid| {
            let to = to.surface();
            from.surface()
                .iter()
                .flat_map(|(face, axis, _)| {
                    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                    (0..25_u32).map(move |step| {
                        let part = |k: u32| f64::from(k) / 4.0;
                        let mut point = face.map(|side| side[0]);
                        point[u] += part(step / 5) * (face[u][1] - face[u][0]);
                        point[v] += part(step % 5) * (face[v][1] - face[v][0]);
                        point
                    })
                })
                .map(|point| {
                    to.iter()
                        .map(|(face, ..)| {
                            (0..3)
                                .map(|axis| {
                                    let [low, high] = face[axis];
                                    (low - point[axis]).max(point[axis] - high).max(0.0).powi(2)
                                })
                                .sum::<f64>()
                        })
                        .fold(f64::INFINITY, f64::min)
                        .sqrt()
                })
                .fold(0.0, f64::max)
        };
        far(one, other).max(far(other, one))
    }

    /// A number in `[0, 1)` from a running state (splitmix64).
    fn random(state: &mut u64) -> f64 {
        *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        #[allow(clippy::cast_precision_loss)]
        let unit = ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64;
        unit
    }

    const SWEEP: u64 = 45;

    /// Layers with a doorway, the opening a little wider or narrower than it,
    /// and with it, in most, one more box of overlap of any size: a sheet, a
    /// needle, a slit. The true part's faces lie off its mesh as far as it is
    /// known within. What is declared is never less than the true distance,
    /// and most of the slivers alone are declared.
    #[test]
    fn no_deviation_is_understated() {
        let (mut declared, mut deep) = (0_u64, 0_u64);
        let mut plain = 0_u64;
        for case in 0..SWEEP {
            let state = &mut case.wrapping_mul(0x2545_f491_4f6c_dd1d);
            let off = [0.0, 1e-7, 5e-5][usize::try_from(case % 3).unwrap()];
            let layer = |state: &mut u64, off: f64| {
                let mut near = |at: f64| at + off * (2.0 * random(state) - 1.0) * 0.999;
                let (x, y) = (
                    [near(0.0), near(1.5), near(2.5), near(4.0)],
                    [near(-0.1), near(0.0)],
                );
                let z = [near(0.0), near(2.1), near(3.0)];
                [
                    [[x[0], x[1]], y, [z[0], z[2]]],
                    [[x[1], x[2]], y, [z[1], z[2]]],
                    [[x[2], x[3]], y, [z[0], z[2]]],
                ]
            };
            let slip = |state: &mut u64| 0.9e-3 * random(state) - 1e-4;
            let mut opening = vec![[
                [1.5 - slip(state), 2.5 + slip(state)],
                [-0.2, 0.2],
                [-0.1, 2.1 + slip(state)],
            ]];
            let more = random(state) < 0.7;
            if more {
                let mut side = |low: f64, high: f64| {
                    let thin = random(state) < 0.6;
                    let from = low + (high - low) * random(state);
                    let long = if thin {
                        2e-3 * random(state).powi(3)
                    } else {
                        (high - low) * random(state)
                    };
                    [from, from + long + 1e-6]
                };
                opening.push([side(-0.2, 4.0), side(-0.15, 0.02), side(-0.1, 3.0)]);
            }
            let mesh = Grid::of(&layer(state, 0.0), &[]);
            let fit = if off == 0.0 {
                Fit::Exact
            } else {
                Fit::Within(off)
            };
            let voids: Vec<TriMesh> = opening.iter().map(|b| boxes(&[*b], PLACES[0])).collect();
            // Each true face of the opening as far off its mesh as leaves
            // every corner within what it is known by.
            let loose = [0.0, 2e-5][usize::try_from(case / 3 % 2).unwrap()];
            let known = if loose == 0.0 {
                Fit::Exact
            } else {
                Fit::Within(loose)
            };
            let voids: Vec<(&TriMesh, Fit)> = voids.iter().map(|v| (v, known)).collect();
            for side in opening.iter_mut().flatten() {
                side[0] -= loose * 0.57 * random(state);
                side[1] += loose * 0.57 * random(state);
            }
            let found = within(&mesh.mesh(), fit, &voids);
            let truth = distance(&mesh, &Grid::of(&layer(state, off), &opening));
            if let Some(found) = found {
                assert!(found >= truth - 1e-9, "{case}: {found} {truth} {opening:?}");
                declared += 1;
            } else {
                deep += u64::from(truth > MOST);
            }
            plain += u64::from(!more && found.is_some());
        }
        assert!(
            declared > SWEEP / 4 && deep > SWEEP / 10 && plain > SWEEP / 5,
            "{declared} {deep} {plain}"
        );
    }
}
