//! Where a straight piece runs through a body given by its triangles (#638).
//!
//! The places the piece meets a triangle's plane inside it cut it into parts;
//! whether a part lies in the body follows from how often the surface winds
//! round its middle, which holds however the piece passes an edge or a corner
//! of the mesh. A part whose middle lies on the surface is neither inside nor
//! outside.

type P3 = [f64; 3];

fn less(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

/// Parts shorter than this are none, in metres.
const NOTHING: f64 = 1.0e-7;

/// How near half a winding counts as lying on the surface.
const ON_SURFACE: f64 = 1.0e-3;

/// A part of the piece: from where to where, and whether it lies in the body,
/// `None` where that is not told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Part {
    pub(crate) from: Cut,
    pub(crate) to: Cut,
    pub(crate) inside: Option<bool>,
}

/// A place along the piece, and how far the true one may lie from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cut {
    pub(crate) at: f64,
    pub(crate) off: f64,
}

/// A closed surface of triangles.
pub(crate) struct Mesh {
    triangles: Vec<[P3; 3]>,
    /// How far the true surface may lie from them.
    deviation: f64,
}

impl Mesh {
    pub(crate) fn new(triangles: Vec<[P3; 3]>, deviation: f64) -> Self {
        Self {
            triangles,
            deviation,
        }
    }

    /// How often the surface winds round `p`, by the solid angles of its
    /// triangles: one inside, none outside, a half on it.
    fn winding(&self, p: P3) -> f64 {
        let whole: f64 = self
            .triangles
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.map(|corner| less(corner, p));
                let (la, lb, lc) = (norm(a), norm(b), norm(c));
                let over = dot(a, cross(b, c));
                let under = la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb;
                2.0 * over.atan2(under)
            })
            .sum();
        whole / (4.0 * std::f64::consts::PI)
    }

    /// Whether `p` lies in the body; `None` where that is not told. On a face
    /// the winding is whichever side rounding puts it on, and a body curved off
    /// its triangles may still hold a point near them.
    pub(crate) fn holds(&self, p: P3) -> Option<bool> {
        let winding = self.winding(p).abs();
        ((winding - 0.5).abs() > ON_SURFACE && self.distance(p) > self.deviation.max(NOTHING))
            .then_some(winding > 0.5)
    }

    /// The parts of the piece from `from` to `to`, in order.
    pub(crate) fn parts(&self, from: P3, to: P3) -> Vec<Part> {
        let along = less(to, from);
        let length = norm(along);
        let direction = along.map(|part| part / length);
        let mut cuts: Vec<Cut> = self
            .triangles
            .iter()
            .filter_map(|&[a, b, c]| {
                let normal = cross(less(b, a), less(c, a));
                let size = norm(normal);
                let facing = dot(normal, direction) / size;
                // A plane the piece runs along is met at others' edges.
                if !facing.is_finite() || facing.abs() < 1.0e-9 {
                    return None;
                }
                let at = dot(less(a, from), normal) / size / facing;
                if at < -NOTHING || at > length + NOTHING {
                    return None;
                }
                let p: P3 = [0, 1, 2].map(|axis| at.mul_add(direction[axis], from[axis]));
                let slack = -1.0e-9 * size;
                [(a, b), (b, c), (c, a)]
                    .iter()
                    .all(|&(q, r)| dot(cross(less(r, q), less(p, q)), normal) / size >= slack)
                    .then_some(Cut {
                        at: at.clamp(0.0, length),
                        off: self.deviation / facing.abs(),
                    })
            })
            .collect();
        cuts.sort_by(|a, b| a.at.total_cmp(&b.at));
        cuts.dedup_by(|later, earlier| {
            let one = later.at - earlier.at <= NOTHING;
            if one {
                earlier.off = earlier.off.max(later.off);
            }
            one
        });
        let end = |at: f64| Cut { at, off: 0.0 };
        if cuts.first().is_none_or(|cut| cut.at > NOTHING) {
            cuts.insert(0, end(0.0));
        }
        if cuts.last().is_none_or(|cut| cut.at < length - NOTHING) {
            cuts.push(end(length));
        }
        let mut parts: Vec<Part> = Vec::new();
        for pair in cuts.windows(2) {
            let middle = f64::midpoint(pair[0].at, pair[1].at);
            let p = [0, 1, 2].map(|axis| middle.mul_add(direction[axis], from[axis]));
            let inside = self.holds(p);
            match parts.last_mut() {
                Some(last) if last.inside == inside => last.to = pair[1],
                _ => parts.push(Part {
                    from: pair[0],
                    to: pair[1],
                    inside,
                }),
            }
        }
        parts
    }

    /// How far `p` lies from the surface.
    pub(crate) fn distance(&self, p: P3) -> f64 {
        self.triangles
            .iter()
            .map(|triangle| apart(p, *triangle))
            .fold(f64::INFINITY, f64::min)
    }
}

/// The distance from a point to a triangle.
#[allow(clippy::many_single_char_names)] // The usual names of its parts.
fn apart(p: P3, [a, b, c]: [P3; 3]) -> f64 {
    let normal = cross(less(b, a), less(c, a));
    let size = norm(normal);
    let within = size > 0.0
        && [(a, b), (b, c), (c, a)]
            .iter()
            .all(|&(q, r)| dot(cross(less(r, q), less(p, q)), normal) >= 0.0);
    if within {
        return (dot(less(p, a), normal) / size).abs();
    }
    [(a, b), (b, c), (c, a)]
        .iter()
        .map(|&(q, r)| {
            let along = less(r, q);
            let square = dot(along, along);
            let share = if square > 0.0 {
                (dot(less(p, q), along) / square).clamp(0.0, 1.0)
            } else {
                0.0
            };
            norm(less(
                p,
                [0, 1, 2].map(|axis| share.mul_add(along[axis], q[axis])),
            ))
        })
        .fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block, its faces wound outwards.
    fn block([x0, y0, z0]: P3, [x1, y1, z1]: P3) -> Vec<[P3; 3]> {
        let c = |i: usize| {
            [
                if i & 1 == 0 { x0 } else { x1 },
                if i & 2 == 0 { y0 } else { y1 },
                if i & 4 == 0 { z0 } else { z1 },
            ]
        };
        [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ]
        .iter()
        .flat_map(|&[a, b, d, e]| [[c(a), c(b), c(d)], [c(a), c(d), c(e)]])
        .collect()
    }

    fn told(parts: &[Part]) -> Vec<(f64, f64, Option<bool>)> {
        let round = |value: f64| (value * 1.0e6).round() / 1.0e6;
        parts
            .iter()
            .map(|part| (round(part.from.at), round(part.to.at), part.inside))
            .collect()
    }

    #[test]
    fn a_line_is_cut_where_it_enters_and_leaves() {
        let wall = Mesh::new(block([2.0, -5.0, -5.0], [2.3, 5.0, 5.0]), 0.0);
        // Through the diagonal two triangles of either face share.
        assert_eq!(
            told(&wall.parts([0.0; 3], [5.0, 0.0, 0.0])),
            [
                (0.0, 2.0, Some(false)),
                (2.0, 2.3, Some(true)),
                (2.3, 5.0, Some(false))
            ]
        );
        // At 60 degrees to it, twice as long.
        let (sin, cos) = 60.0_f64.to_radians().sin_cos();
        let oblique = wall.parts([0.0; 3], [6.0 * cos, 6.0 * sin, 0.0]);
        assert_eq!(told(&oblique)[1], (4.0, 4.6, Some(true)));
        // Ending in it, and beginning in it.
        assert_eq!(
            told(&wall.parts([0.0; 3], [2.2, 0.0, 0.0])),
            [(0.0, 2.0, Some(false)), (2.0, 2.2, Some(true))]
        );
        // Along its face it is neither in nor out.
        assert_eq!(
            told(&wall.parts([2.0, 0.3, 0.1], [2.0, 1.3, 0.2])),
            [(0.0, 1.004_988, None)]
        );
        // Past its corner it is out.
        assert_eq!(
            told(&wall.parts([0.0, 6.0, 0.0], [5.0, 6.0, 0.0])),
            [(0.0, 5.0, Some(false))]
        );
    }

    #[test]
    fn a_surface_known_less_well_moves_where_it_is_met() {
        let wall = Mesh::new(block([2.0, -5.0, -5.0], [2.3, 5.0, 5.0]), 0.01);
        let (sin, cos) = 60.0_f64.to_radians().sin_cos();
        let parts = wall.parts([0.0; 3], [6.0 * cos, 6.0 * sin, 0.0]);
        assert!((parts[1].from.off - 0.02).abs() < 1.0e-9);
        assert!((wall.distance([0.0, 0.0, 0.0]) - 2.0).abs() < 1.0e-12);
        assert!((wall.distance([5.3, 9.0, 5.0]) - 5.0).abs() < 1.0e-12);
    }
}
