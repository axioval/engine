//! A body's surface as measured: its triangles about an origin of its own,
//! turned outward.

use std::collections::HashMap;

use axioval_engine::BodySurface;

use crate::triangle::{Vector, cross, dot, length, sub};

/// A body, its corners less [`Self::origin`].
pub(crate) struct Solid {
    pub(crate) origin: Vector,
    /// Every triangle with an area, its corners anticlockwise seen from
    /// outside where the body closes.
    pub(crate) triangles: Vec<[Vector; 3]>,
    /// Whether every edge is run once each way, so the surface has an
    /// inside.
    pub(crate) closed: bool,
    /// How far the body's true surface may lie from the triangles.
    pub(crate) deviation: f64,
}

impl Solid {
    pub(crate) fn of(surface: &BodySurface) -> Self {
        let positions = surface.positions();
        let corners = |triangle: &[u32; 3]| triangle.map(|index| positions[index as usize]);
        // `BodySurface` holds at least one triangle.
        let origin = corners(&surface.triangles()[0])[0];
        // Corners are one where their coordinates are, whatever their index.
        let mut names: HashMap<[u64; 3], u32> = HashMap::new();
        let mut edges: HashMap<(u32, u32), i64> = HashMap::new();
        let mut volume = 0.0;
        let mut triangles = Vec::with_capacity(surface.triangles().len());
        for triangle in surface.triangles() {
            let at = corners(triangle);
            let ends = at.map(|corner| {
                let next = u32::try_from(names.len()).unwrap_or(u32::MAX);
                // `+ 0.0` makes one zero of the two.
                *names
                    .entry(corner.map(|part| (part + 0.0).to_bits()))
                    .or_insert(next)
            });
            for (from, to) in [(0, 1), (1, 2), (2, 0)] {
                let (from, to) = (ends[from], ends[to]);
                if from < to {
                    *edges.entry((from, to)).or_default() += 1;
                } else if to < from {
                    *edges.entry((to, from)).or_default() -= 1;
                }
            }
            let [a, b, c] = at.map(|corner| sub(corner, origin));
            volume += dot(a, cross(b, c));
            if length(cross(sub(b, a), sub(c, a))) > 0.0 {
                triangles.push([a, b, c]);
            }
        }
        if volume < 0.0 {
            for triangle in &mut triangles {
                triangle.swap(1, 2);
            }
        }
        Self {
            origin,
            triangles,
            closed: volume != 0.0 && edges.values().all(|turns| *turns == 0),
            deviation: surface.fidelity().deviation_metres(),
        }
    }

    /// Whether `point`, less the origin, lies in the body: by the solid
    /// angle its surface takes, seen from there.
    pub(crate) fn holds(&self, point: Vector) -> bool {
        let angle: f64 = self
            .triangles
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.map(|corner| sub(corner, point));
                let (la, lb, lc) = (length(a), length(b), length(c));
                let down = dot(a, b).mul_add(lc, dot(b, c).mul_add(la, dot(c, a) * lb));
                2.0 * dot(a, cross(b, c)).atan2((la * lb).mul_add(lc, down))
            })
            .sum();
        // One turn round the point is 4 pi.
        angle.abs() > std::f64::consts::TAU
    }

    /// The box round the body, less the origin.
    pub(crate) fn bounds(&self) -> (Vector, Vector) {
        let mut bounds = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for corner in self.triangles.iter().flatten() {
            for (axis, part) in corner.iter().enumerate() {
                bounds.0[axis] = bounds.0[axis].min(*part);
                bounds.1[axis] = bounds.1[axis].max(*part);
            }
        }
        bounds
    }
}
