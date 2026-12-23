//! A certified line of sight, in counted work.
//!
//! Two arguments decide a view, both exact:
//!
//! - **Visible**: a ray from the eye through a point of a target triangle
//!   crosses it strictly inside before it meets any blocker, touching one
//!   included.
//! - **Hidden**: a blocker piece hides the points of a target triangle that
//!   lie in its cone from the eye and behind it, borders included: its shadow.
//!   The shadows of all pieces are cut from the triangle, and nothing with
//!   area is left ([`cut`]), so blockers hide a target together (#555). A piece
//!   is a blocker triangle, two coplanar triangles forming a convex
//!   quadrilateral, or a whole closed convex blocker.
//!
//! A point is behind a convex blocker when it lies behind every face turned
//! to the eye: a target standing in front of a box but past the plane of one
//! of its ends is not hidden by the box behind it.
//!
//! `axiolid_inspect::line_of_sight` makes the same two since 0.3.11
//! (axiolid/kernel#516, #518), of triangles alone, and this module's tests hold
//! it to that function. It has three things besides: work counted against a
//! budget that many targets share, an eye known only within a bound, and less
//! of it to do:
//!
//! - **Pieces within a larger piece of the same blocker are left out**
//!   (a triangle of a quadrilateral, any face of a convex blocker): what
//!   they hide the larger one hides, for the same blocker.
//! - **A corner in no shadow ends the search** for a covering before anything
//!   is cut: most targets not hidden show one.
//! - **Hidden is asked first.** The two arguments exclude each other. A
//!   triangle found hidden holds no witness, so the search for one starts
//!   at the first triangle that was not: at points spread over each, then,
//!   where none of those is in view, at the middles of what the shadows
//!   leave.
//! - **What cannot lie between is left out**: pieces and triangles whose
//!   cone from the eye misses the box around the target ([`Around`]), then
//!   pieces that hide no point of a triangle. A blocker is read once for all
//!   targets seen from one eye ([`Blocker`]).
//!
//! Undecided is what is left: a triangle seen edge-on, a part in view too thin
//! for its middle to round into it, or a target cut into more parts than
//! [`cut`] allows.
//!
//! The work is counted in [`Steps`], a function of the shapes alone.
//!
//! An eye known only within a bound (#544) is looked from at all its
//! positions, by the corners of a square holding them ([`eyes_within`]):
//!
//! - **Hidden**: a point `p` is hidden by a convex piece from exactly the
//!   eyes `p + t·(q − p)` with `q` in the piece and `t ≥ 1`. For two such
//!   eyes with `q`, `t` and `q'`, `t'`, a mean of weights `λ` and `λ'` is
//!   `p + T·(q″ − p)` with `T = λt + λ't' ≥ 1` and `q″` a mean of `q` and
//!   `q'`, so in the piece: these eyes form a convex set. What one piece
//!   hides from each corner of the square is therefore hidden from every
//!   point of it. The planes of the piece from all four corners bound one
//!   shadow together, and those are cut from the target. Two blockers do not
//!   hide what lies behind their seam then: from one eye it lies behind the
//!   one, from another behind the other, so a strip of the bound's width is
//!   left, and the target undecided.
//! - **Visible**: the segments from two eyes to one witness are nowhere
//!   farther apart than the eyes, so one in view from the measured eye is in
//!   view from every position within `r` where no blocker comes within `r` of
//!   the segment. The caller measures that (`steady`).

mod cut;

use std::cell::{Cell, OnceCell};
use std::collections::HashMap;
use std::rc::Rc;

use axiolid_core::{Point3, Tolerance, Vec3};
use axiolid_exact::{Arith, Dyadic, Interval};
use axiolid_guarantees::Sign;
use axiolid_inspect::Sight;
use axiolid_mesh::{TriMesh, audit_mesh};

use cut::Cut;

/// What one evaluation in exact arithmetic counts as, against one in
/// interval arithmetic.
const EXACT_STEPS: u64 = 16;

/// Work counted against a limit. One step is one plane read at one point.
#[derive(Debug)]
pub(crate) struct Steps {
    taken: Cell<u64>,
    limit: u64,
}

impl Steps {
    pub(crate) fn new(limit: u64) -> Self {
        Self {
            taken: Cell::new(0),
            limit,
        }
    }

    /// The steps counted so far.
    #[cfg(test)]
    pub(crate) fn taken(&self) -> u64 {
        self.taken.get()
    }

    pub(crate) fn count(&self, steps: u64) {
        self.taken.set(self.taken.get().saturating_add(steps));
    }

    /// Whether the limit is passed. Nothing is counted past it: a search
    /// asks between pieces of work of bounded size.
    pub(crate) fn exhausted(&self) -> bool {
        self.taken.get() > self.limit
    }
}

/// Why a view was not decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The eye or a vertex is not finite.
    NonFinite,
    /// The target has no triangles with area.
    EmptyTarget,
    /// The steps ran out.
    Exhausted,
}

type Vector<T> = [T; 3];

/// A point relative to the eye, exactly.
struct Ray {
    near: Vector<Interval>,
    exact: Vector<Dyadic>,
}

impl Ray {
    fn new(eye: Point3, p: Point3) -> Rc<Self> {
        let pairs = [(p.x, eye.x), (p.y, eye.y), (p.z, eye.z)];
        Rc::new(Self {
            near: pairs.map(|(p, e)| Interval::from_f64(p).sub(&Interval::from_f64(e))),
            exact: pairs.map(|(p, e)| Dyadic::from_f64(p).sub(&Dyadic::from_f64(e))),
        })
    }
}

fn minus<T: Arith>(a: &Vector<T>, b: &Vector<T>) -> Vector<T> {
    [a[0].sub(&b[0]), a[1].sub(&b[1]), a[2].sub(&b[2])]
}

fn cross<T: Arith>(u: &Vector<T>, v: &Vector<T>) -> Vector<T> {
    [
        u[1].mul(&v[2]).sub(&u[2].mul(&v[1])),
        u[2].mul(&v[0]).sub(&u[0].mul(&v[2])),
        u[0].mul(&v[1]).sub(&u[1].mul(&v[0])),
    ]
}

fn dot<T: Arith>(u: &Vector<T>, v: &Vector<T>) -> T {
    u[0].mul(&v[0]).add(&u[1].mul(&v[1])).add(&u[2].mul(&v[2]))
}

/// The sign of `f`, read in intervals and, where they leave it open,
/// exactly.
fn sign(steps: &Steps, near: impl FnOnce() -> Interval, exact: impl FnOnce() -> Dyadic) -> Sign {
    steps.count(1);
    near().sign().unwrap_or_else(|| {
        steps.count(EXACT_STEPS);
        exact().sign().unwrap_or(Sign::Zero)
    })
}

/// A plane: through the eye and two points, or through three points. Its
/// value at a point is positive on the side its normal points to.
struct Plane {
    through: [Option<Rc<Ray>>; 3],
    flipped: bool,
    near: Vector<Interval>,
    /// The normal against the plane's first point; zero through the eye.
    offset: Interval,
    exact: OnceCell<(Vector<Dyadic>, Dyadic)>,
}

impl Plane {
    /// Through the eye, `a` and `b`.
    fn of_eye(a: &Rc<Ray>, b: &Rc<Ray>) -> Self {
        Self {
            through: [None, Some(Rc::clone(a)), Some(Rc::clone(b))],
            flipped: false,
            near: cross(&a.near, &b.near),
            offset: Interval::point(0.0),
            exact: OnceCell::new(),
        }
    }

    fn of_face([a, b, c]: [&Rc<Ray>; 3]) -> Self {
        let near = cross(&minus(&b.near, &a.near), &minus(&c.near, &a.near));
        Self {
            through: [Some(Rc::clone(a)), Some(Rc::clone(b)), Some(Rc::clone(c))],
            flipped: false,
            offset: dot(&near, &a.near),
            near,
            exact: OnceCell::new(),
        }
    }

    /// The same plane, its sides swapped.
    fn flipped(mut self, flip: bool) -> Self {
        self.flipped ^= flip;
        self
    }

    /// The unflipped normal, and its product with the plane's first point.
    fn exact(&self) -> &(Vector<Dyadic>, Dyadic) {
        self.exact.get_or_init(|| match &self.through {
            [Some(a), Some(b), Some(c)] => {
                let normal = cross(&minus(&b.exact, &a.exact), &minus(&c.exact, &a.exact));
                let offset = dot(&normal, &a.exact);
                (normal, offset)
            }
            [_, Some(a), Some(b)] => (cross(&a.exact, &b.exact), Dyadic::zero()),
            _ => unreachable!("a plane holds two points besides the eye or three"),
        })
    }

    fn near_at(&self, at: &Vector<Interval>) -> Interval {
        let value = dot(&self.near, at).sub(&self.offset);
        if self.flipped { value.neg() } else { value }
    }

    fn exact_at(&self, at: &Vector<Dyadic>) -> Dyadic {
        let (normal, offset) = self.exact();
        let value = dot(normal, at).sub(offset);
        if self.flipped { value.neg() } else { value }
    }

    fn side(&self, at: &Ray, steps: &Steps) -> Sign {
        sign(
            steps,
            || self.near_at(&at.near),
            || self.exact_at(&at.exact),
        )
    }

    /// The side the eye lies on.
    fn eye_side(&self, steps: &Steps) -> Sign {
        sign(
            steps,
            || {
                if self.flipped {
                    self.offset
                } else {
                    self.offset.neg()
                }
            },
            || {
                let offset = &self.exact().1;
                if self.flipped {
                    offset.clone()
                } else {
                    offset.neg()
                }
            },
        )
    }
}

/// A convex polygon or solid that may cover cells.
struct Piece {
    /// Which of its blocker's pieces it is, from every eye alike.
    of: [usize; 2],
    /// What it covers lies strictly on the positive side of each: the planes
    /// through the eye bounding its cone, and those of its faces turned to
    /// the eye, which lies on their other side. A ray into the cone meets
    /// the piece once it has crossed them all.
    planes: Vec<Plane>,
}

/// A blocker's triangle, for the ray test: the planes through the eye and
/// its edges, and its own.
struct Wall {
    edges: [Plane; 3],
    plane: Plane,
}

/// A blocker as seen from one eye.
pub(crate) struct Blocker {
    walls: Vec<Wall>,
    pieces: Vec<Piece>,
}

/// A blocker as seen from each eye asked about, the measured one first.
pub(crate) type Seen = Rc<Vec<Blocker>>;

/// The triangles of `mesh` with area, relative to the eye.
fn triangles(eye: Point3, mesh: &TriMesh, steps: &Steps) -> Result<Vec<Triangle>, Refusal> {
    let rays: Vec<Option<Rc<Ray>>> = mesh
        .positions
        .iter()
        .map(|p| p.is_finite().then(|| Ray::new(eye, *p)))
        .collect();
    let mut out = Vec::with_capacity(mesh.indices.len() / 3);
    for corner in mesh.indices.as_chunks::<3>().0 {
        let at = |i: usize| -> Result<(Point3, Rc<Ray>), Refusal> {
            let index = corner[i] as usize;
            let ray = rays
                .get(index)
                .and_then(Option::as_ref)
                .ok_or(Refusal::NonFinite)?;
            Ok((mesh.positions[index], Rc::clone(ray)))
        };
        let [(a, ra), (b, rb), (c, rc)] = [at(0)?, at(1)?, at(2)?];
        let plane = Plane::of_face([&ra, &rb, &rc]);
        let has_area = plane.near.iter().enumerate().any(|(axis, near)| {
            sign(steps, || *near, || plane.exact().0[axis].clone()) != Sign::Zero
        });
        if has_area {
            out.push(([a, b, c], [ra, rb, rc]));
        }
        if steps.exhausted() {
            return Err(Refusal::Exhausted);
        }
    }
    Ok(out)
}

/// A point's coordinates as bits, `-0.0` as `0.0`.
fn bits(p: Point3) -> [u64; 3] {
    [p.x + 0.0, p.y + 0.0, p.z + 0.0].map(f64::to_bits)
}

impl Blocker {
    pub(crate) fn new(eye: Point3, mesh: &TriMesh, steps: &Steps) -> Result<Self, Refusal> {
        let own = triangles(eye, mesh, steps)?;
        let walls = own
            .iter()
            .map(|(_, corners)| {
                steps.count(4);
                Wall::new(corners)
            })
            .collect();
        let pieces = match solid(mesh, &own, steps)? {
            Some(solid) => vec![solid],
            None => polygons(&own, steps)?,
        };
        Ok(Self { walls, pieces })
    }

    fn piece(&self, of: [usize; 2]) -> Option<&Piece> {
        self.pieces.iter().find(|piece| piece.of == of)
    }
}

/// A triangle's corners, as stated and relative to the eye.
type Triangle = ([Point3; 3], [Rc<Ray>; 3]);

type Triangles = [Triangle];

/// The convex quadrilaterals two coplanar triangles form, and the
/// triangles in none, off whose planes the eye lies.
fn polygons(own: &Triangles, steps: &Steps) -> Result<Vec<Piece>, Refusal> {
    let mut edges: HashMap<[[u64; 3]; 2], Vec<usize>> = HashMap::new();
    for (index, (corners, _)) in own.iter().enumerate() {
        let corners = corners.map(bits);
        for i in 0..3 {
            let mut edge = [corners[i], corners[(i + 1) % 3]];
            edge.sort_unstable();
            edges.entry(edge).or_default().push(index);
        }
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for sharing in edges.values() {
        for (at, first) in sharing.iter().enumerate() {
            pairs.extend(sharing[at + 1..].iter().map(|second| (*first, *second)));
            steps.count(sharing.len() as u64);
        }
        if steps.exhausted() {
            return Err(Refusal::Exhausted);
        }
    }
    // The map's order is no function of the mesh.
    pairs.sort_unstable();
    let mut in_quad = vec![false; own.len()];
    let mut out = Vec::new();
    for (first, second) in pairs {
        if let Some(ring) = convex_quad(&own[first], &own[second], steps) {
            in_quad[first] = true;
            in_quad[second] = true;
            out.extend(polygon(&ring, [first, second], steps));
        }
        if steps.exhausted() {
            return Err(Refusal::Exhausted);
        }
    }
    for (index, (_, corners)) in own.iter().enumerate().filter(|(index, _)| !in_quad[*index]) {
        out.extend(polygon(corners, [index; 2], steps));
    }
    Ok(out)
}

/// The piece of a convex ring, unless the eye lies on its plane.
fn polygon(ring: &[Rc<Ray>], of: [usize; 2], steps: &Steps) -> Option<Piece> {
    let face = Plane::of_face([&ring[0], &ring[1], &ring[2]]);
    let side = face.eye_side(steps);
    if side == Sign::Zero {
        return None;
    }
    let n = ring.len();
    let edge = |i: usize| Plane::of_eye(&ring[i], &ring[(i + 1) % n]);
    let inward = edge(0).side(&ring[2 % n], steps) == Sign::Positive;
    Some(Piece {
        of,
        planes: (0..n)
            .map(|i| edge(i).flipped(!inward))
            .chain([face.flipped(side == Sign::Positive)])
            .collect(),
    })
}

/// The ring of two triangles sharing one edge, coplanar, whose union is a
/// convex quadrilateral.
fn convex_quad(
    (a, rays_a): &Triangle,
    (b, rays_b): &Triangle,
    steps: &Steps,
) -> Option<[Rc<Ray>; 4]> {
    let shared: Vec<usize> = (0..3).filter(|&i| b.contains(&a[i])).collect();
    if shared.len() != 2 {
        return None;
    }
    let apex_a = (0..3).find(|i| !shared.contains(i))?;
    let apex_b = (0..3).find(|&i| !a.contains(&b[i]))?;
    // Ring: a's apex, then round a to the shared edge, b's apex between.
    let ring = [
        &rays_a[apex_a],
        &rays_a[(apex_a + 1) % 3],
        &rays_b[apex_b],
        &rays_a[(apex_a + 2) % 3],
    ];
    let plane = Plane::of_face([ring[0], ring[1], ring[2]]);
    if plane.side(ring[3], steps) != Sign::Zero {
        return None;
    }
    // Convex: each corner turns the same way within the plane, judged by
    // the cross products against the plane's normal.
    steps.count(4 * EXACT_STEPS);
    let along = |i: usize| minus(&ring[(i + 1) % 4].exact, &ring[i % 4].exact);
    let normal = cross(&along(0), &minus(&ring[3].exact, &ring[0].exact));
    let turn = |i: usize| dot(&cross(&along(i), &along(i + 1)), &normal).sign();
    let first = turn(0)?;
    (first != Sign::Zero && (1..4).all(|i| turn(i) == Some(first))).then(|| ring.map(Rc::clone))
}

/// The piece that is its whole blocker ([`Piece::of`]).
const WHOLE: [usize; 2] = [usize::MAX; 2];

/// A closed convex blocker the eye is strictly outside of, as one piece:
/// its cone is bounded by the planes through the eye and two of its
/// vertices with every vertex on one side.
fn solid(mesh: &TriMesh, own: &Triangles, steps: &Steps) -> Result<Option<Piece>, Refusal> {
    steps.count(own.len() as u64);
    if own.is_empty() || !audit_mesh(mesh, Tolerance::ZERO).is_closed_two_manifold() {
        return Ok(None);
    }
    let mut vertices: Vec<([u64; 3], &Rc<Ray>)> = own
        .iter()
        .flat_map(|(corners, rays)| corners.iter().copied().map(bits).zip(rays))
        .collect();
    vertices.sort_by_key(|(bits, _)| *bits);
    vertices.dedup_by_key(|(bits, _)| *bits);
    // The side of a plane every vertex off it lies on; `Err` with two.
    let one_side = |plane: &Plane| -> Result<Sign, ()> {
        let mut side = Sign::Zero;
        for (_, vertex) in &vertices {
            match plane.side(vertex, steps) {
                Sign::Zero => {}
                found if side == Sign::Zero => side = found,
                found if found != side => return Err(()),
                _ => {}
            }
        }
        Ok(side)
    };
    // Whether the eye lies on the plane of a face, so not inside either.
    let mut on_a_face = false;
    // The planes of the faces turned to the eye, each once.
    let mut planes: Vec<Plane> = Vec::new();
    for (_, [a, b, c]) in own {
        let plane = Plane::of_face([a, b, c]);
        let Ok(side) = one_side(&plane) else {
            return Ok(None);
        };
        let eye_side = plane.eye_side(steps);
        let known = |other: &Plane| {
            [a, b, c]
                .iter()
                .all(|corner| other.side(corner, steps) == Sign::Zero)
        };
        if eye_side == Sign::Zero {
            on_a_face |= side != Sign::Zero;
        } else if eye_side != side && !planes.iter().any(known) {
            planes.push(plane.flipped(eye_side == Sign::Positive));
        }
        if steps.exhausted() {
            return Err(Refusal::Exhausted);
        }
    }
    if planes.is_empty() && !on_a_face {
        return Ok(None);
    }
    for (i, (_, a)) in vertices.iter().enumerate() {
        for (_, b) in &vertices[i + 1..] {
            let plane = Plane::of_eye(a, b);
            match one_side(&plane) {
                Ok(side) if side != Sign::Zero => {
                    planes.push(plane.flipped(side == Sign::Negative));
                }
                _ => {}
            }
        }
        if steps.exhausted() {
            return Err(Refusal::Exhausted);
        }
    }
    Ok(Some(Piece { of: WHOLE, planes }))
}

/// A target's points, each once, and its triangles as indices of them.
struct Target {
    points: Vec<Rc<Ray>>,
    triangles: Vec<[usize; 3]>,
}

impl Target {
    fn new(targets: &Triangles) -> Self {
        let mut points = Vec::new();
        let mut known: HashMap<[u64; 3], usize> = HashMap::new();
        let triangles = targets
            .iter()
            .map(|(corners, rays)| {
                [0, 1, 2].map(|k| {
                    *known.entry(bits(corners[k])).or_insert_with(|| {
                        points.push(Rc::clone(&rays[k]));
                        points.len() - 1
                    })
                })
            })
            .collect();
        Self { points, triangles }
    }
}

/// A piece's plane and its values at a target's points, read when first
/// needed: a point is a corner of several triangles.
struct Sheet<'p> {
    plane: &'p Plane,
    /// The target as seen from the plane's eye.
    target: &'p Target,
    values: OnceCell<Vec<Value>>,
}

struct Value {
    near: Interval,
    exact: OnceCell<Dyadic>,
    side: OnceCell<Sign>,
}

impl<'p> Sheet<'p> {
    fn new(plane: &'p Plane, target: &'p Target) -> Self {
        Self {
            plane,
            target,
            values: OnceCell::new(),
        }
    }

    /// The values at the target's points, one step each, counted once.
    fn values(&self, steps: &Steps) -> &[Value] {
        self.values.get_or_init(|| {
            steps.count(self.target.points.len() as u64);
            self.target
                .points
                .iter()
                .map(|ray| Value {
                    near: self.plane.near_at(&ray.near),
                    exact: OnceCell::new(),
                    side: OnceCell::new(),
                })
                .collect()
        })
    }

    fn exact<'v>(&self, value: &'v Value, ray: &Ray) -> &'v Dyadic {
        value.exact.get_or_init(|| self.plane.exact_at(&ray.exact))
    }
}

/// A piece in a target's view, and its blocker's index.
struct Sheets<'p> {
    blocker: usize,
    planes: Vec<Sheet<'p>>,
}

/// A plane's values at a target triangle's corners: its value at any point
/// of the triangle is their mean at the point's weights.
struct Row<'p> {
    sheet: &'p Sheet<'p>,
    values: [&'p Value; 3],
    rays: [&'p Ray; 3],
    near: Vector<Interval>,
}

impl<'p> Row<'p> {
    fn new(sheet: &'p Sheet<'p>, at: [usize; 3], steps: &Steps) -> Self {
        let values = sheet.values(steps);
        let values = at.map(|point| &values[point]);
        Self {
            sheet,
            near: values.map(|value| value.near),
            values,
            rays: at.map(|point| sheet.target.points[point].as_ref()),
        }
    }

    /// The value at one of the triangle's corners.
    fn exact(&self, corner: usize) -> &'p Dyadic {
        self.sheet.exact(self.values[corner], self.rays[corner])
    }

    /// The side of one of the triangle's corners.
    fn corner_side(&self, corner: usize, steps: &Steps) -> Sign {
        *self.values[corner]
            .side
            .get_or_init(|| sign(steps, || self.near[corner], || self.exact(corner).clone()))
    }

    /// Whether the row covers no point of the triangle.
    fn misses_all(&self, steps: &Steps) -> bool {
        (0..3).all(|k| self.corner_side(k, steps) != Sign::Positive)
    }

    /// Whether the row covers every point of the triangle.
    fn covers_all(&self, steps: &Steps) -> bool {
        (0..3).all(|k| self.corner_side(k, steps) == Sign::Positive)
    }
}

/// What one piece covers of a target triangle: the points where every row is
/// positive.
struct Region<'p> {
    blocker: usize,
    rows: Vec<Row<'p>>,
}

impl Region<'_> {
    /// Whether a corner of the triangle lies in the region's shadow, its
    /// border included.
    fn holds_corner(&self, corner: usize, steps: &Steps) -> bool {
        self.rows
            .iter()
            .all(|row| row.corner_side(corner, steps) != Sign::Negative)
    }
}

/// The corners of the box around a target, grown by more than the rounding
/// of a point between its corners: what a plane has wholly on one side it
/// has the target on, and every ray the search tries.
struct Around([Rc<Ray>; 8]);

impl Around {
    fn new(eye: Point3, targets: &Triangles) -> Self {
        let first = targets[0].0[0];
        let (min, max) = targets
            .iter()
            .flat_map(|(corners, _)| corners)
            .fold((first, first), |(min, max), p| (min.min(*p), max.max(*p)));
        let scale = min.abs().max(max.abs()).max_element();
        let grown = 1e-9 * (1.0 + scale);
        let (min, max) = (min - Vec3::splat(grown), max + Vec3::splat(grown));
        Self(std::array::from_fn(|corner| {
            let pick = |axis: usize, low: f64, high: f64| {
                if corner >> axis & 1 == 0 { low } else { high }
            };
            Ray::new(
                eye,
                Point3::new(
                    pick(0, min.x, max.x),
                    pick(1, min.y, max.y),
                    pick(2, min.z, max.z),
                ),
            )
        }))
    }

    fn all(&self, plane: &Plane, steps: &Steps, side: impl Fn(Sign) -> bool) -> bool {
        self.0.iter().all(|corner| side(plane.side(corner, steps)))
    }

    /// Whether the piece covers no point of the box: one of its planes has
    /// none on its positive side.
    fn missed_by(&self, piece: &Piece, steps: &Steps) -> bool {
        piece
            .planes
            .iter()
            .any(|plane| self.all(plane, steps, |side| side != Sign::Positive))
    }

    /// Whether no ray to a point of the box meets the wall: one of the
    /// planes through the eye and its edges has the whole box on the side
    /// the wall is not. A ray meeting the wall lies on the wall's side of
    /// each, or on it; a line on the other side of all three meets the
    /// wall behind the eye.
    fn clear_of(&self, wall: &Wall, steps: &Steps) -> bool {
        let inside = wall.turn(steps);
        inside != Sign::Zero
            && wall
                .edges
                .iter()
                .any(|plane| self.all(plane, steps, |side| side == inside.flip()))
    }
}

/// The eye at the measured position and, where it is known only within
/// `within` in plan, the corners of a square around it holding every position
/// it may have.
pub(crate) fn eyes_within(eye: Point3, within: f64) -> Vec<Point3> {
    let mut eyes = vec![eye];
    if within > 0.0 {
        // One step past the rounded bound, so past the bound itself.
        let [[west, east], [south, north]] =
            [eye.x, eye.y].map(|at| [(at - within).next_down(), (at + within).next_up()]);
        eyes.extend(
            [(west, south), (east, south), (east, north), (west, north)]
                .map(|(x, y)| Point3::new(x, y, eye.z)),
        );
    }
    eyes
}

/// Whether any part of `target` is in view, past `blockers`: what
/// `axiolid_inspect::line_of_sight` answers from one eye. Each blocker is
/// given as seen from each of `eyes`, the measured one first
/// ([`eyes_within`]); an answer holds from every position between the others.
/// `steady` tells whether the segment from the measured eye to a point stays
/// clear of every blocker from all of them, and is asked only then.
pub(crate) fn line_of_sight(
    eyes: &[Point3],
    target: &TriMesh,
    blockers: &[Seen],
    steady: &dyn Fn(Point3) -> bool,
    steps: &Steps,
) -> Result<Sight, Refusal> {
    if !eyes.iter().all(|eye| eye.is_finite()) {
        return Err(Refusal::NonFinite);
    }
    let views = eyes
        .iter()
        .map(|eye| {
            let targets = triangles(*eye, target, steps)?;
            if targets.is_empty() {
                return Err(Refusal::EmptyTarget);
            }
            Ok((Around::new(*eye, &targets), Target::new(&targets), targets))
        })
        .collect::<Result<Vec<_>, Refusal>>()?;
    let Some((around, first, targets)) = views.first() else {
        return Err(Refusal::NonFinite);
    };
    // Hidden from the corners is hidden from between them.
    let corners = usize::from(views.len() > 1);
    let mut pieces: Vec<Sheets<'_>> = Vec::new();
    for (index, blocker) in blockers.iter().enumerate() {
        for piece in &blocker[corners].pieces {
            let mut planes = Vec::new();
            let seen = views[corners..].iter().zip(&blocker[corners..]).all(
                |((around, target, _), blocker)| {
                    let Some(piece) = blocker.piece(piece.of) else {
                        return false;
                    };
                    planes.extend(piece.planes.iter().map(|plane| Sheet::new(plane, target)));
                    !around.missed_by(piece, steps)
                },
            );
            if seen {
                pieces.push(Sheets {
                    blocker: index,
                    planes,
                });
            }
        }
        if steps.exhausted() {
            return Err(Refusal::Exhausted);
        }
    }
    let mut parts = 0;
    let open = match hidden(&pieces, &first.triangles, &mut parts, steps)? {
        Ok(occluders) => return Ok(Sight::Hidden { occluders }),
        Err(open) => open,
    };
    let mut walls: Vec<&Wall> = Vec::new();
    for blocker in blockers {
        walls.extend(
            blocker[0]
                .walls
                .iter()
                .filter(|wall| !around.clear_of(wall, steps)),
        );
        if steps.exhausted() {
            return Err(Refusal::Exhausted);
        }
    }
    let holds = |through: Point3| corners == 0 || steady(through);
    let mut looking = Looking {
        eye: eyes[0],
        walls: &walls,
        last: None,
        holds: &holds,
        steps,
    };
    let seen = looking.witness((targets, open))?;
    if seen != Sight::Undecided {
        return Ok(seen);
    }
    // What the shadows leave is in view, though no point spread hit it.
    for (index, at) in first.triangles.iter().enumerate().skip(open) {
        let Ok(regions) = regions(&pieces, *at, steps)? else {
            continue;
        };
        let Some(cut) = cut::cut(regions.iter(), &mut parts, steps)? else {
            break;
        };
        let (t, rays) = &targets[index];
        let own = Wall::new(rays);
        for through in cut.middles(*t) {
            if looking.sees(&own, through)? {
                return Ok(Sight::Visible {
                    through,
                    triangle: index,
                });
            }
        }
    }
    Ok(Sight::Undecided)
}

/// The blockers hiding all of the target's `triangles`, sorted, or the first
/// triangle not found hidden.
fn hidden(
    pieces: &[Sheets<'_>],
    triangles: &[[usize; 3]],
    parts: &mut usize,
    steps: &Steps,
) -> Result<Result<Vec<usize>, usize>, Refusal> {
    let mut used = Vec::new();
    for (index, at) in triangles.iter().enumerate() {
        let by = match regions(pieces, *at, steps)? {
            Err(whole) => vec![whole],
            Ok(regions) => {
                // A corner out of every shadow is out of all of them together.
                let bare = (0..3).any(|corner| {
                    !regions
                        .iter()
                        .any(|region| region.holds_corner(corner, steps))
                });
                if bare {
                    return Ok(Err(index));
                }
                match hiding(&regions, parts, steps)? {
                    Some(by) => by,
                    None => return Ok(Err(index)),
                }
            }
        };
        used.extend(by);
    }
    used.sort_unstable();
    used.dedup();
    Ok(Ok(used))
}

/// The blockers whose shadows leave nothing of a triangle, one alone where
/// one does; `None` where something is left or the parts run out.
fn hiding(
    regions: &[Region<'_>],
    parts: &mut usize,
    steps: &Steps,
) -> Result<Option<Vec<usize>>, Refusal> {
    let Some(together) = cut::cut(regions.iter(), parts, steps)?.filter(Cut::hides) else {
        return Ok(None);
    };
    if together.used.len() > 1 {
        for one in &together.used {
            let own = regions.iter().filter(|region| region.blocker == *one);
            if cut::cut(own, parts, steps)?.is_some_and(|cut| cut.hides()) {
                return Ok(Some(vec![*one]));
            }
        }
    }
    Ok(Some(together.used))
}

/// The pieces that may hide some of the target's triangle of corners `at`, or
/// the blocker of the first that hides it all.
fn regions<'p>(
    pieces: &'p [Sheets<'p>],
    at: [usize; 3],
    steps: &Steps,
) -> Result<Result<Vec<Region<'p>>, usize>, Refusal> {
    let mut out = Vec::new();
    'pieces: for piece in pieces {
        steps.count(1);
        if steps.exhausted() {
            return Err(Refusal::Exhausted);
        }
        let mut rows = Vec::with_capacity(piece.planes.len());
        for sheet in &piece.planes {
            let row = Row::new(sheet, at, steps);
            if row.misses_all(steps) {
                continue 'pieces;
            }
            rows.push(row);
        }
        if rows.iter().all(|row| row.covers_all(steps)) {
            return Ok(Err(piece.blocker));
        }
        out.push(Region {
            blocker: piece.blocker,
            rows,
        });
    }
    Ok(Ok(out))
}

/// What a ray from the measured eye is held to.
struct Looking<'w> {
    eye: Point3,
    walls: &'w [&'w Wall],
    /// The wall that blocked the last ray, which often blocks the next.
    last: Option<&'w Wall>,
    /// Whether a ray in view is so from every position of the eye.
    holds: &'w dyn Fn(Point3) -> bool,
    steps: &'w Steps,
}

impl Looking<'_> {
    /// Whether the ray to `through` meets the target's triangle `own` before
    /// every blocker, from every position of the eye.
    fn sees(&mut self, own: &Wall, through: Point3) -> Result<bool, Refusal> {
        let steps = self.steps;
        if steps.exhausted() {
            return Err(Refusal::Exhausted);
        }
        if through == self.eye {
            return Ok(false);
        }
        let ray = Ray::new(self.eye, through);
        if !own.struck(&ray, steps) || self.last.is_some_and(|wall| wall.blocks(&ray, own, steps)) {
            return Ok(false);
        }
        match self.walls.iter().find(|wall| wall.blocks(&ray, own, steps)) {
            Some(wall) => {
                self.last = Some(wall);
                Ok(false)
            }
            None => Ok((self.holds)(through)),
        }
    }

    /// The first ray, over the target's triangles from `open` on and the
    /// points spread over each, that is in view.
    fn witness(&mut self, (targets, open): (&Triangles, usize)) -> Result<Sight, Refusal> {
        // Barycentric weights: the centroid first, then a grid inside.
        let mut weights: Vec<[f64; 3]> = vec![[1.0 / 3.0; 3]];
        let n = 6_u32;
        for i in 1..n {
            for j in 1..n - i {
                let (u, v) = (f64::from(i) / f64::from(n), f64::from(j) / f64::from(n));
                weights.push([u, v, 1.0 - u - v]);
            }
        }
        for (index, (t, rays)) in targets.iter().enumerate().skip(open) {
            let own = Wall::new(rays);
            for w in &weights {
                let through = t[0] * w[0] + t[1] * w[1] + t[2] * w[2];
                if self.sees(&own, through)? {
                    return Ok(Sight::Visible {
                        through,
                        triangle: index,
                    });
                }
            }
        }
        Ok(Sight::Undecided)
    }
}

impl Wall {
    fn new([a, b, c]: &[Rc<Ray>; 3]) -> Self {
        Self {
            edges: [
                Plane::of_eye(a, b),
                Plane::of_eye(b, c),
                Plane::of_eye(c, a),
            ],
            plane: Plane::of_face([a, b, c]),
        }
    }

    /// The side of its edges' planes the wall lies on: zero where the eye
    /// lies on the wall's own plane.
    fn turn(&self, steps: &Steps) -> Sign {
        // `(a × b)·c` is the normal `(b − a) × (c − a)` against `a`.
        self.offset(steps)
    }

    fn signs(&self, ray: &Ray, steps: &Steps) -> (bool, bool, bool) {
        let mut found = (false, false, false);
        for edge in &self.edges {
            match edge.side(ray, steps) {
                Sign::Positive => found.0 = true,
                Sign::Negative => found.1 = true,
                _ => found.2 = true,
            }
            if found.0 && found.1 {
                break;
            }
        }
        found
    }

    /// Whether the line through the eye and the ray's point passes strictly
    /// inside the triangle, ahead of the eye.
    ///
    /// Along `eye + t·ray` the plane is met at `t = c / d`, with `c` the
    /// normal against a point of the plane and `d` against the ray.
    fn struck(&self, ray: &Ray, steps: &Steps) -> bool {
        matches!(
            self.signs(ray, steps),
            (true, false, false) | (false, true, false)
        ) && {
            let (c, d) = (self.offset(steps), self.along(ray, steps));
            d != Sign::Zero && c == d
        }
    }

    fn offset(&self, steps: &Steps) -> Sign {
        sign(steps, || self.plane.offset, || self.plane.exact().1.clone())
    }

    fn along(&self, ray: &Ray, steps: &Steps) -> Sign {
        sign(
            steps,
            || dot(&self.plane.near, &ray.near),
            || dot(&self.plane.exact().0, &ray.exact),
        )
    }

    /// Whether the triangle meets the ray (edges included) no farther than
    /// the ray meets `target`.
    fn blocks(&self, ray: &Ray, target: &Self, steps: &Steps) -> bool {
        if matches!(self.signs(ray, steps), (true, true, _)) {
            return false;
        }
        let offset = self.offset(steps);
        let along = self.along(ray, steps);
        if along == Sign::Zero {
            // Parallel to the wall's plane: off it, the ray never meets the
            // wall; in it, count the wall as blocking, conservatively.
            return offset == Sign::Zero;
        }
        if offset != Sign::Zero && offset != along {
            return false;
        }
        // `c / d ≤ c' / d'`: the sign of `c·d' − c'·d` against `d·d'`.
        let gap = sign(
            steps,
            || {
                let (d, other) = (&self.plane, &target.plane);
                d.offset
                    .mul(&dot(&other.near, &ray.near))
                    .sub(&other.offset.mul(&dot(&d.near, &ray.near)))
            },
            || {
                let ((n, c), (other_n, other_c)) = (self.plane.exact(), target.plane.exact());
                c.mul(&dot(other_n, &ray.exact))
                    .sub(&other_c.mul(&dot(n, &ray.exact)))
            },
        );
        let farther = if along == target.along(ray, steps) {
            Sign::Positive
        } else {
            Sign::Negative
        };
        gap != farther
    }
}

#[cfg(test)]
mod tests;
