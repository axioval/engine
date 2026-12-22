//! The kernel's certified line of sight, decided with less work.
//!
//! `axiolid_inspect::line_of_sight` states two arguments, and this module
//! makes exactly the same two (its tests hold what it sees to the
//! kernel's):
//!
//! - **Visible**: a ray from the eye through a point spread over a target
//!   triangle crosses it strictly inside before it meets any blocker.
//! - **Hidden**: the target's triangles are cut into quarters until one
//!   blocker piece covers each cell. A piece covers a cell when the cell's
//!   corners lie strictly inside the piece's cone from the eye and strictly
//!   behind the piece. A piece is a blocker triangle, two coplanar
//!   triangles forming a convex quadrilateral, or a whole closed convex
//!   blocker. More than [`CELLS`] cells leave the target undecided.
//!
//! It takes and answers what the kernel's function does, so once a release
//! has a search that ends (axiolid/kernel#516) and hides nothing falsely
//! (axiolid/kernel#518), `sight` can call that in its place: all it needs
//! besides is a count of the work, and a blocker read once for an eye is only
//! speed.
//!
//! In one thing it differs from axiolid-inspect 0.3.10, which takes a cell
//! as behind a convex blocker when it lies behind any one of its faces: a
//! ray enters the blocker only once it is behind every face turned to the
//! eye, so a target standing in front of a box but past the plane of one of
//! its ends would be hidden by the box behind it. Here a cell must lie
//! behind them all. The kernel asks for a visible ray first, so the two
//! differ only where it finds none.
//!
//! The kernel cuts depth first. Where a cell can never be covered (it holds
//! a point of the seam between two abutting walls, say) one quarter of it
//! cannot be either, so the search runs to its last cell, thousands of
//! cuts deep, over corners of thousands of bits (#515). What is done
//! differently, and why the answer is the same:
//!
//! - **A point no piece covers ends the search.** What a piece covers is
//!   open, so a cell is covered in finitely many cuts only if every point
//!   of it is covered by some piece: with one uncovered point the kernel
//!   runs out of cells, always. Every edge a cut draws is swept for such a
//!   point ([`Search::swept`]), exactly: from one end, step to where the
//!   piece covering the present point stops, until the other end is
//!   covered or no piece covers the point reached. Inside a cell whose
//!   edges are covered, the uncovered points, if any, have one where the
//!   borders of two pieces cross ([`Search::pinned`]): a wall's faces are
//!   seamed where their triangles meet, front and back alike, and only
//!   where a front seam crosses a back one does no piece cover the view.
//!   With none there either the cell is covered, and its quarters are cut
//!   without asking again.
//! - **Cells are visited breadth first.** The cells a covering takes are a
//!   tree that does not depend on the order it is walked in, so neither
//!   does whether it is within [`CELLS`], nor which blockers it uses. The
//!   corners stay few cuts deep.
//! - **Pieces within a larger piece of the same blocker are left out**
//!   (a triangle of a quadrilateral, any face of a convex blocker): what
//!   they cover the larger one covers, for the same blocker.
//! - **Hidden is asked first.** The two arguments exclude each other. A
//!   triangle found covered holds no witness, so the search for one starts
//!   at the first triangle that was not.
//! - **What cannot lie between is left out**: pieces and triangles whose
//!   cone from the eye misses the box around the target ([`Around`]), then
//!   pieces covering no point of a cell for its quarters. A blocker is read
//!   once for all targets seen from one eye ([`Blocker`]).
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
//!   `q'`, so in the piece: these eyes form a convex set. A cell one piece
//!   covers from each corner of the square is therefore hidden from every
//!   point of it. The planes of the piece from all four corners bound one
//!   region together, and the search covers the target with those.
//! - **Visible**: the segments from two eyes to one witness are nowhere
//!   farther apart than the eyes, so one in view from the measured eye is in
//!   view from every position within `r` where no blocker comes within `r` of
//!   the segment. The caller measures that (`steady`).

use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use axiolid_core::{Point3, Tolerance, Vec3};
use axiolid_exact::{Arith, Dyadic, Interval};
use axiolid_guarantees::Sign;
use axiolid_inspect::{MAX_SIGHT_CELLS, Sight};
use axiolid_mesh::{TriMesh, audit_mesh};

/// The cells the hidden argument examines at most: the kernel's own bound.
const CELLS: usize = MAX_SIGHT_CELLS;

/// Cuts after which a corner's weights no longer fit a double exactly.
const DOUBLE_DEPTH: u32 = 52;

/// How many regions a cell's crossings are looked at with, whatever its
/// depth, and the cuts after which they are with any number: the crossings
/// grow with the square of the regions, and a deep cell has few.
const FEW: usize = 8;
const DEEP: u32 = 4;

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

    /// Whether both planes are known to be one, through the eye and the
    /// same two points: the borders of pieces side by side.
    fn same(&self, other: &Self) -> bool {
        let same = |a: &Option<Rc<Ray>>, b: &Option<Rc<Ray>>| match (a, b) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let ([eye, a, b], [other_eye, c, d]) = (&self.through, &other.through);
        std::ptr::eq(self, other)
            || eye.is_none()
                && other_eye.is_none()
                && (same(a, c) && same(b, d) || same(a, d) && same(b, c))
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
            .map(|(_, [a, b, c])| {
                steps.count(4);
                Wall {
                    edges: [
                        Plane::of_eye(a, b),
                        Plane::of_eye(b, c),
                        Plane::of_eye(c, a),
                    ],
                    plane: Plane::of_face([a, b, c]),
                }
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

/// A corner of a cell by its weights at the target triangle's corners,
/// exactly: as doubles while they fit, as dyadics past
/// [`DOUBLE_DEPTH`] cuts.
#[derive(Clone)]
struct Corner {
    near: Vector<Interval>,
    exact: Weights,
}

#[derive(Clone)]
enum Weights {
    Doubles([f64; 3]),
    Dyadics(Rc<Vector<Dyadic>>),
}

impl Corner {
    fn of(weights: [f64; 3]) -> Self {
        Self {
            near: weights.map(Interval::point),
            exact: Weights::Doubles(weights),
        }
    }

    fn weights(&self) -> Vector<Dyadic> {
        match &self.exact {
            Weights::Doubles(weights) => weights.map(Dyadic::from_f64),
            Weights::Dyadics(weights) => weights.as_ref().clone(),
        }
    }

    /// The midpoint of two corners of a cell `depth` cuts deep.
    fn middle(&self, other: &Self, depth: u32) -> Self {
        if let (Weights::Doubles(a), Weights::Doubles(b)) = (&self.exact, &other.exact)
            && depth < DOUBLE_DEPTH
        {
            return Self::of([0, 1, 2].map(|k| f64::midpoint(a[k], b[k])));
        }
        let half = Dyadic::from_f64(0.5);
        let (a, b) = (self.weights(), other.weights());
        let weights = [0, 1, 2].map(|k| a[k].add(&b[k]).mul(&half));
        Self {
            near: [0, 1, 2].map(|k| Interval::from_dyadic(&weights[k])),
            exact: Weights::Dyadics(Rc::new(weights)),
        }
    }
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

    fn plane(&self) -> &'p Plane {
        self.sheet.plane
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

    fn near_at(&self, corner: &Corner) -> Interval {
        dot(&corner.near, &self.near)
    }

    fn exact_at(&self, corner: &Corner) -> Dyadic {
        let [a, b, c] = corner.weights();
        a.mul(self.exact(0))
            .add(&b.mul(self.exact(1)))
            .add(&c.mul(self.exact(2)))
    }

    /// Whether the row covers no point of the triangle.
    fn misses_all(&self, steps: &Steps) -> bool {
        (0..3).all(|k| self.corner_side(k, steps) != Sign::Positive)
    }

    /// Whether the row covers every point of the triangle.
    fn covers_all(&self, steps: &Steps) -> bool {
        (0..3).all(|k| self.corner_side(k, steps) == Sign::Positive)
    }

    fn side(&self, at: &Corner, steps: &Steps) -> Sign {
        sign(steps, || self.near_at(at), || self.exact_at(at))
    }

    /// Whether the row covers no point of the cell: what it covers is where
    /// it is positive, and nowhere in the cell is it above its corners.
    fn misses(&self, cell: &[Corner; 3], steps: &Steps) -> bool {
        cell.iter()
            .all(|corner| self.side(corner, steps) != Sign::Positive)
    }

    fn covers(&self, cell: &[Corner; 3], steps: &Steps) -> bool {
        cell.iter()
            .all(|corner| self.side(corner, steps) == Sign::Positive)
    }
}

/// What one piece covers of a target triangle: the points where every row is
/// positive.
struct Region<'p> {
    blocker: usize,
    rows: Vec<Row<'p>>,
}

/// Where a sweep along an edge from `from` to `to` stands: at `from`, or
/// where a row positive there comes to zero.
#[derive(Clone, Copy)]
enum Reached<'r> {
    Start,
    Zero(&'r Row<'r>),
}

/// A row's values at the corners of one cell.
struct Local<'r> {
    row: &'r Row<'r>,
    cell: [Corner; 3],
    near: Vector<Interval>,
    exact: OnceCell<Vector<Dyadic>>,
}

impl<'r> Local<'r> {
    fn new(row: &'r Row<'r>, cell: &[Corner; 3]) -> Self {
        Self {
            row,
            near: [0, 1, 2].map(|k| row.near_at(&cell[k])),
            cell: cell.clone(),
            exact: OnceCell::new(),
        }
    }

    fn exact(&self) -> &Vector<Dyadic> {
        self.exact
            .get_or_init(|| [0, 1, 2].map(|k| self.row.exact_at(&self.cell[k])))
    }
}

/// The point where two rows are zero, by its weights at the corners of the
/// cell, up to a common factor.
struct Crossing<'l, 'r> {
    of: [&'l Local<'r>; 2],
    near: Vector<Interval>,
    exact: OnceCell<Vector<Dyadic>>,
}

impl<'l, 'r> Crossing<'l, 'r> {
    fn of(u: &'l Local<'r>, v: &'l Local<'r>) -> Self {
        Self {
            of: [u, v],
            near: cross(&u.near, &v.near),
            exact: OnceCell::new(),
        }
    }

    fn exact(&self) -> &Vector<Dyadic> {
        self.exact
            .get_or_init(|| cross(self.of[0].exact(), self.of[1].exact()))
    }

    /// The weights' sign where the point lies in the cell, edges included;
    /// `None` where it does not or the rows are zero along one line.
    fn inside(&self, steps: &Steps) -> Option<Sign> {
        let mut found = Sign::Zero;
        for k in 0..3 {
            match sign(steps, || self.near[k], || self.exact()[k].clone()) {
                Sign::Zero => {}
                side if found == Sign::Zero => found = side,
                side if side != found => return None,
                _ => {}
            }
        }
        (found != Sign::Zero).then_some(found)
    }

    fn side(&self, row: &Local<'_>, steps: &Steps) -> Sign {
        sign(
            steps,
            || dot(&self.near, &row.near),
            || dot(self.exact(), row.exact()),
        )
    }
}

/// The search for a covering of one target triangle.
struct Search<'r> {
    regions: &'r [Region<'r>],
    steps: &'r Steps,
}

impl<'r> Search<'r> {
    /// The sign of `row` where the sweep stands.
    ///
    /// With values `p` at `from` and `q` at `to`, a row positive at `from`
    /// and not at `to` is zero at `p / (p − q)`; there another row of
    /// values `p'` and `q'` is `(p·q' − p'·q) / (p − q)`.
    fn at(&self, row: &Row<'_>, reached: Reached<'_>, (from, to): (&Corner, &Corner)) -> Sign {
        match reached {
            Reached::Start => row.side(from, self.steps),
            Reached::Zero(zero) if zero.plane().same(row.plane()) => Sign::Zero,
            Reached::Zero(zero) => sign(
                self.steps,
                || {
                    zero.near_at(from)
                        .mul(&row.near_at(to))
                        .sub(&row.near_at(from).mul(&zero.near_at(to)))
                },
                || {
                    zero.exact_at(from)
                        .mul(&row.exact_at(to))
                        .sub(&row.exact_at(from).mul(&zero.exact_at(to)))
                },
            ),
        }
    }

    /// Whether every point of the edge is covered by a region of `among`.
    fn swept(&self, among: &[u32], edge: (&Corner, &Corner)) -> bool {
        let mut reached = Reached::Start;
        // Every step moves strictly on, to the end of another region.
        loop {
            let next = among.iter().find_map(|index| {
                let region = &self.regions[*index as usize];
                let holds = |row: &Row<'_>| self.at(row, reached, edge) == Sign::Positive;
                if !region.rows.iter().all(holds) {
                    return None;
                }
                // Where the first of its rows comes to zero, going on.
                let mut end: Option<&Row<'_>> = None;
                for row in &region.rows {
                    if row.side(edge.1, self.steps) == Sign::Positive {
                        continue;
                    }
                    // A row may be zero where the sweep stands or before it
                    // only if it is not positive there; it is, so its zero
                    // lies ahead, whatever its sign at the edge's start.
                    let sooner = end.is_none_or(|end| self.sooner(row, end, edge));
                    if sooner {
                        end = Some(row);
                    }
                }
                Some(end)
            });
            match next {
                None => return false,
                Some(None) => return true,
                Some(Some(row)) => reached = Reached::Zero(row),
            }
        }
    }

    /// Whether `row` comes to zero before `other` does, both ahead.
    fn sooner(&self, row: &Row<'_>, other: &Row<'_>, (from, to): (&Corner, &Corner)) -> bool {
        // `row` is not positive where `other` is zero, or before.
        sign(
            self.steps,
            || {
                other
                    .near_at(from)
                    .mul(&row.near_at(to))
                    .sub(&row.near_at(from).mul(&other.near_at(to)))
            },
            || {
                other
                    .exact_at(from)
                    .mul(&row.exact_at(to))
                    .sub(&row.exact_at(from).mul(&other.exact_at(to)))
            },
        ) == Sign::Negative
    }

    /// Whether some point inside the cell, whose edges are covered, is
    /// covered by no region of `among`.
    ///
    /// The uncovered points of the cell are closed. An extreme one of them
    /// lies on no edge; on the borders of regions along one line only, that
    /// line would be uncovered to both sides of it; so it lies where two
    /// regions' borders cross. With the rows' values `u` and `v` at the
    /// cell's corners that is the point of weights `u × v`, inside the cell
    /// when they share a sign, and a row of values `w` has the sign of
    /// `(u × v)·w` against theirs there.
    fn pinned(&self, among: &[u32], cell: &[Corner; 3]) -> bool {
        let steps = self.steps;
        let local = |row: &'r Row<'r>| Local::new(row, cell);
        let regions: Vec<Vec<Local<'_>>> = among
            .iter()
            .map(|index| {
                self.regions[*index as usize]
                    .rows
                    .iter()
                    .map(local)
                    .collect()
            })
            .collect();
        let mut borders: Vec<&Local<'_>> = Vec::new();
        for row in regions.iter().flatten() {
            if !row.row.covers(cell, steps)
                && !borders
                    .iter()
                    .any(|border| border.row.plane().same(row.row.plane()))
            {
                borders.push(row);
            }
        }
        for (index, u) in borders.iter().enumerate() {
            for v in &borders[index + 1..] {
                if steps.exhausted() {
                    // The caller asks again and stops.
                    return true;
                }
                let crossing = Crossing::of(u, v);
                let Some(inside) = crossing.inside(steps) else {
                    continue;
                };
                let holds = |row: &Local<'_>| {
                    !row.row.plane().same(u.row.plane())
                        && !row.row.plane().same(v.row.plane())
                        && crossing.side(row, steps) == inside
                };
                if !regions.iter().any(|rows| rows.iter().all(holds)) {
                    return true;
                }
            }
        }
        false
    }

    /// Covers the triangle's cells, counting them in `cells` and naming the
    /// blockers used, or `None` when some point is covered by no region or
    /// the cells run out.
    fn cover(&self, cells: &mut usize, used: &mut Vec<usize>) -> Result<Option<()>, Refusal> {
        let root = [
            Corner::of([1.0, 0.0, 0.0]),
            Corner::of([0.0, 1.0, 0.0]),
            Corner::of([0.0, 0.0, 1.0]),
        ];
        #[allow(clippy::cast_possible_truncation)]
        let all: Rc<[u32]> = (0..self.regions.len() as u32).collect();
        let mut queue = VecDeque::from([(root, 0_u32, all, false)]);
        while let Some((cell, depth, among, mut covered)) = queue.pop_front() {
            *cells += 1;
            if *cells > CELLS {
                return Ok(None);
            }
            if self.steps.exhausted() {
                return Err(Refusal::Exhausted);
            }
            let covering = among
                .iter()
                .map(|index| &self.regions[*index as usize])
                .find(|region| region.rows.iter().all(|row| row.covers(&cell, self.steps)));
            if let Some(region) = covering {
                if !used.contains(&region.blocker) {
                    used.push(region.blocker);
                }
                continue;
            }
            let among: Rc<[u32]> = among
                .iter()
                .copied()
                .filter(|index| {
                    let region = &self.regions[*index as usize];
                    !region.rows.iter().any(|row| row.misses(&cell, self.steps))
                })
                .collect();
            let [a, b, c] = &cell;
            if depth == 0
                && [(a, b), (b, c), (c, a)]
                    .into_iter()
                    .any(|edge| !self.swept(&among, edge))
            {
                return Ok(None);
            }
            if !covered && (among.len() <= FEW || depth >= DEEP) {
                if self.pinned(&among, &cell) {
                    if self.steps.exhausted() {
                        return Err(Refusal::Exhausted);
                    }
                    return Ok(None);
                }
                covered = true;
            }
            let (ab, bc, ca) = (a.middle(b, depth), b.middle(c, depth), c.middle(a, depth));
            if !covered
                && [(&ab, &bc), (&bc, &ca), (&ca, &ab)]
                    .into_iter()
                    .any(|edge| !self.swept(&among, edge))
            {
                return Ok(None);
            }
            let [a, b, c] = cell;
            for quarter in [
                [a, ab.clone(), ca.clone()],
                [ab.clone(), b, bc.clone()],
                [ca.clone(), bc.clone(), c],
                [ab, bc, ca],
            ] {
                queue.push_back((quarter, depth + 1, Rc::clone(&among), covered));
            }
        }
        Ok(Some(()))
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
    let (mut cells, mut used) = (0, Vec::new());
    let mut open = None;
    for (index, at) in first.triangles.iter().enumerate() {
        let Some(regions) = regions(&pieces, *at, steps, &mut used)? else {
            // Covered whole, in one cell.
            cells += 1;
            if cells > CELLS {
                open = Some(index);
                break;
            }
            continue;
        };
        let search = Search {
            regions: &regions,
            steps,
        };
        if search.cover(&mut cells, &mut used)?.is_none() {
            open = Some(index);
            break;
        }
    }
    let Some(open) = open else {
        used.sort_unstable();
        return Ok(Sight::Hidden { occluders: used });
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
    witness(eyes[0], (targets, open), &walls, &holds, steps)
}

/// The pieces that may cover some of the target's triangle of corners `at`;
/// `None` where one covers it all, the first of which joins `used`.
fn regions<'p>(
    pieces: &'p [Sheets<'p>],
    at: [usize; 3],
    steps: &Steps,
    used: &mut Vec<usize>,
) -> Result<Option<Vec<Region<'p>>>, Refusal> {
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
            if !used.contains(&piece.blocker) {
                used.push(piece.blocker);
            }
            return Ok(None);
        }
        out.push(Region {
            blocker: piece.blocker,
            rows,
        });
    }
    Ok(Some(out))
}

/// The first ray, over the target's triangles from `open` on and the points
/// spread over each, that meets the triangle before every blocker and
/// `holds` from every position of the eye.
fn witness(
    eye: Point3,
    (targets, open): (&Triangles, usize),
    walls: &[&Wall],
    holds: &dyn Fn(Point3) -> bool,
    steps: &Steps,
) -> Result<Sight, Refusal> {
    // Barycentric weights: the centroid first, then a grid inside.
    let mut weights: Vec<[f64; 3]> = vec![[1.0 / 3.0; 3]];
    let n = 6_u32;
    for i in 1..n {
        for j in 1..n - i {
            let (u, v) = (f64::from(i) / f64::from(n), f64::from(j) / f64::from(n));
            weights.push([u, v, 1.0 - u - v]);
        }
    }
    // The wall that blocked the last ray, which often blocks the next.
    let mut last: Option<&Wall> = None;
    for (index, (t, rays)) in targets.iter().enumerate().skip(open) {
        let [a, b, c] = rays;
        let own = Wall {
            edges: [
                Plane::of_eye(a, b),
                Plane::of_eye(b, c),
                Plane::of_eye(c, a),
            ],
            plane: Plane::of_face([a, b, c]),
        };
        for w in &weights {
            if steps.exhausted() {
                return Err(Refusal::Exhausted);
            }
            let through = t[0] * w[0] + t[1] * w[1] + t[2] * w[2];
            if through == eye {
                continue;
            }
            let ray = Ray::new(eye, through);
            if !own.struck(&ray, steps) {
                continue;
            }
            if last.is_some_and(|wall| wall.blocks(&ray, &own, steps)) {
                continue;
            }
            match walls.iter().find(|wall| wall.blocks(&ray, &own, steps)) {
                Some(wall) => last = Some(wall),
                None if !holds(through) => {}
                None => {
                    return Ok(Sight::Visible {
                        through,
                        triangle: index,
                    });
                }
            }
        }
    }
    Ok(Sight::Undecided)
}

impl Wall {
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
