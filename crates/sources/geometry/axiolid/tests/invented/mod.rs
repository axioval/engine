//! Invented prisms for tests over real Axiolid geometry: any plan, turned,
//! moved far out and rounded.
#![allow(dead_code, missing_docs)]

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::AxiolidGeometry;
use axioval_ir::ObjectId;

/// Plan rings with their elevations, lowest first.
pub type Rings = Vec<(Vec<[f64; 2]>, f64)>;

/// The closed solid through `rings`: the same number of plan corners at
/// each elevation, counter-clockwise, neighbouring rings joined by quads
/// and the first and last capped by ear clipping.
pub fn loft(rings: &[(Vec<[f64; 2]>, f64)]) -> (Vec<Point3>, Vec<u32>) {
    let count = rings[0].0.len();
    let points = rings
        .iter()
        .flat_map(|(ring, z)| ring.iter().map(|[x, y]| Point3::new(*x, *y, *z)))
        .collect();
    let at = |ring: usize, corner: usize| u32::try_from(ring * count + corner % count).unwrap();
    let mut indices = Vec::new();
    for [a, b, c] in ears(&rings[0].0) {
        indices.extend([at(0, a), at(0, c), at(0, b)]);
    }
    for ring in 0..rings.len() - 1 {
        for i in 0..count {
            let (a, b) = (at(ring, i), at(ring, i + 1));
            let (c, d) = (at(ring + 1, i + 1), at(ring + 1, i));
            indices.extend([a, b, c, a, c, d]);
        }
    }
    for [a, b, c] in ears(&rings[rings.len() - 1].0) {
        indices.extend([
            at(rings.len() - 1, a),
            at(rings.len() - 1, b),
            at(rings.len() - 1, c),
        ]);
    }
    (points, indices)
}

/// The triangles of a counter-clockwise simple polygon.
pub fn ears(ring: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let cross = |a: usize, b: usize, c: usize| {
        let (a, b, c) = (ring[a], ring[b], ring[c]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut found = Vec::new();
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n)
            .find(|&i| {
                let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
                cross(a, b, c) > 1e-12
                    && !left.iter().any(|&p| {
                        p != a
                            && p != b
                            && p != c
                            && cross(a, b, p) >= 0.0
                            && cross(b, c, p) >= 0.0
                            && cross(c, a, p) >= 0.0
                    })
            })
            .expect("a simple polygon has an ear");
        found.push([left[(ear + n - 1) % n], left[ear], left[(ear + 1) % n]]);
        left.remove(ear);
    }
    found.push([left[0], left[1], left[2]]);
    found
}

pub fn rectangle([x0, x1]: [f64; 2], [y0, y1]: [f64; 2]) -> Vec<[f64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// A prism over `plan`, with a point at mid height on every vertical edge
/// where `pierced`.
pub fn prism(plan: Vec<[f64; 2]>, [z0, z1]: [f64; 2], pierced: bool) -> (Vec<Point3>, Vec<u32>) {
    let mut rings = vec![(plan.clone(), z0)];
    if pierced {
        rings.push((plan.clone(), f64::midpoint(z0, z1)));
    }
    rings.push((plan, z1));
    loft(&rings)
}

/// Where the coordinates of a model lie: turned by a unit direction, moved
/// to a place, and each then moved by up to `noise` metres.
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub turn: (f64, f64),
    pub at: [f64; 3],
    pub noise: f64,
    pub seed: u64,
}

pub const AS_WRITTEN: Placed = Placed {
    turn: (1.0, 0.0),
    at: [0.0; 3],
    noise: 0.0,
    seed: 0,
};

/// The offset of a model stated in map coordinates.
pub const FAR: [f64; 3] = [412_000.0, 5_653_000.0, 240.0];

/// A number in `[-1, 1)` from a running state (splitmix64).
pub fn random(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    #[allow(clippy::cast_precision_loss)]
    let unit = ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64;
    2.0 * unit - 1.0
}

impl Placed {
    pub fn place(mut self, (points, indices): (Vec<Point3>, Vec<u32>)) -> TriMesh {
        let (c, s) = self.turn;
        // Each body draws noise of its own.
        self.seed ^= points.iter().fold(0, |seed: u64, p| {
            seed.rotate_left(7) ^ (p.x + 3.0 * p.y + 7.0 * p.z).to_bits()
        });
        let points = points
            .into_iter()
            .map(|p| {
                let mut moved = |value: f64| value + self.noise * random(&mut self.seed);
                Point3::new(
                    moved(self.at[0] + c * p.x - s * p.y),
                    moved(self.at[1] + s * p.x + c * p.y),
                    moved(self.at[2] + p.z),
                )
            })
            .collect();
        TriMesh::new(points, indices)
    }
}

/// Sixteen machine epsilons of the largest coordinate at [`FAR`]: what a
/// host declares of a body placed there.
pub const FAR_ROUNDING: f64 = 16.0 * f64::EPSILON * 5_653_010.0;

/// How the bodies of a case are known.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    /// Where its coordinates lie and how far each was moved.
    pub placed: Placed,
    /// The declared deviation of a tessellation, zero for a planar body.
    pub chords: f64,
}

/// One of the ways bodies are known, by `case`.
pub fn known(case: u64, state: &mut u64) -> Known {
    let (sin, cos) = [28.0, 30.0, 0.0, 180.0 * random(state)][usize::try_from(case % 4).unwrap()]
        .to_radians()
        .sin_cos();
    let (at, noise, chords) = [
        ([0.0; 3], 5e-9, 0.0),
        ([37.0, -12.0, 3.1], 5e-8, 0.0),
        (FAR, 5e-9, 0.0),
        ([37.0, -12.0, 3.1], 5e-4, 1e-3),
        ([0.0; 3], 0.0, 0.0),
    ][usize::try_from(case / 4 % 5).unwrap()];
    Known {
        placed: Placed {
            turn: (cos, sin),
            at,
            noise,
            seed: case,
        },
        chords,
    }
}

impl Known {
    /// `geometry` with `body` placed and declared so.
    pub fn register(
        self,
        geometry: AxiolidGeometry,
        id: ObjectId,
        body: (Vec<Point3>, Vec<u32>),
    ) -> AxiolidGeometry {
        let mesh = self.placed.place(body);
        if self.chords > 0.0 {
            geometry.with_tessellated_mesh(id, mesh, self.chords)
        } else if self.placed.at == FAR {
            geometry.with_tessellated_mesh(id, mesh, FAR_ROUNDING)
        } else {
            geometry.with_mesh(id, mesh)
        }
    }

    /// Where a plan point of the model lies.
    pub fn plan([x, y]: [f64; 2], placed: Placed) -> [f64; 2] {
        let (c, s) = placed.turn;
        [placed.at[0] + c * x - s * y, placed.at[1] + s * x + c * y]
    }
}
