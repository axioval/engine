//! The rungs of a ladder read from its body (#648).
//!
//! The plane down the middle between the stiles cuts nothing but rungs: every
//! closed outline in it is one. Which way the rungs run is one of the two sides
//! of the rectangle about the ladder's plan, the one whose middle plane cuts no
//! stile.

type P2 = [f64; 2];
type P3 = [f64; 3];
type Face = [P3; 3];

/// A cut taller than this is no rung's, in metres.
const TALLEST: f64 = 0.25;

/// Corners this near are one, in metres.
const SAME: f64 = 1.0e-6;

/// How far above a rung the way between the stiles is measured, in metres.
const ABOVE: f64 = 1.0e-3;

/// One rung, step or tread of a ladder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rung {
    /// The middle of its top.
    pub at: P3,
    /// Its extent along the way one climbs from, in plan, in metres.
    pub depth: f64,
    /// How far the stiles stand apart just above it; `None` where none stands
    /// to one side.
    pub clear_width: Option<f64>,
}

/// A ladder: its rungs from below, and the lowest and highest point of its
/// body.
#[derive(Clone, Debug, PartialEq)]
pub struct Ladder {
    pub rungs: Vec<Rung>,
    pub foot: f64,
    pub head: f64,
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

/// The longer side of the rectangle of least area about `points`.
pub(crate) fn long_side(points: &[P2]) -> f64 {
    let Some((axes, _)) = rectangle(points) else {
        return 0.0;
    };
    axes.iter()
        .map(|axis| {
            let (low, high) = points
                .iter()
                .map(|p| dot(*p, *axis))
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                    (low.min(at), high.max(at))
                });
            high - low
        })
        .fold(0.0, f64::max)
}

/// The two directions of the rectangle of least area about `points`, and its
/// middle.
fn rectangle(points: &[P2]) -> Option<([P2; 2], P2)> {
    let hull = crate::plan_figure::hull(points.to_vec());
    if hull.len() < 3 {
        return None;
    }
    let extent = |axis: P2| {
        hull.iter()
            .map(|p| dot(*p, axis))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                (low.min(at), high.max(at))
            })
    };
    (0..hull.len())
        .map(|index| {
            let (a, b) = (hull[index], hull[(index + 1) % hull.len()]);
            let way = [b[0] - a[0], b[1] - a[1]];
            let length = way[0].hypot(way[1]);
            let along = way.map(|part| part / length);
            let across = [-along[1], along[0]];
            let (first, second) = (extent(along), extent(across));
            let middle = (
                f64::midpoint(first.0, first.1),
                f64::midpoint(second.0, second.1),
            );
            let area = (first.1 - first.0) * (second.1 - second.0);
            let centre = [0, 1].map(|axis| middle.0.mul_add(along[axis], middle.1 * across[axis]));
            (area, [along, across], centre)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, axes, centre)| (axes, centre))
}

/// What the plane through `middle`, square to `across`, cuts of the faces: each
/// connected cut's extent along the plane's level direction and in height.
fn cuts(faces: &[Face], across: P2, middle: P2) -> Vec<[(f64, f64); 2]> {
    let level = [-across[1], across[0]];
    let side = |p: P3| dot([p[0] - middle[0], p[1] - middle[1]], across);
    let mut pieces: Vec<[P2; 2]> = Vec::new();
    for face in faces {
        let ends: Vec<P2> = (0..3)
            .filter_map(|index| {
                let (a, b) = (face[index], face[(index + 1) % 3]);
                let (from, to) = (side(a), side(b));
                ((from >= 0.0) != (to >= 0.0)).then(|| {
                    let share = from / (from - to);
                    let p = [0, 1, 2].map(|axis| (b[axis] - a[axis]).mul_add(share, a[axis]));
                    [dot([p[0] - middle[0], p[1] - middle[1]], level), p[2]]
                })
            })
            .collect();
        if let [a, b] = ends[..] {
            pieces.push([a, b]);
        }
    }
    let mut part: Vec<usize> = (0..pieces.len()).collect();
    let meets = |a: &[P2; 2], b: &[P2; 2]| {
        a.iter()
            .any(|p| b.iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) <= SAME))
    };
    for index in 0..pieces.len() {
        for other in index + 1..pieces.len() {
            if part[index] != part[other] && meets(&pieces[index], &pieces[other]) {
                let (kept, gone) = (part[index], part[other]);
                for owner in &mut part {
                    if *owner == gone {
                        *owner = kept;
                    }
                }
            }
        }
    }
    let mut owners = part.clone();
    owners.sort_unstable();
    owners.dedup();
    let empty = [(f64::INFINITY, f64::NEG_INFINITY); 2];
    owners
        .into_iter()
        .map(|owner| {
            pieces
                .iter()
                .zip(&part)
                .filter(|(_, its)| **its == owner)
                .flat_map(|(piece, _)| piece)
                .fold(empty, |found, p| {
                    [0, 1].map(|axis| (found[axis].0.min(p[axis]), found[axis].1.max(p[axis])))
                })
        })
        .collect()
}

/// How far the level way from `p` along `way` goes before it meets a face.
fn free_way(faces: &[Face], p: P3, way: P2) -> Option<f64> {
    let across = [-way[1], way[0]];
    faces
        .iter()
        .filter_map(|face| {
            // Seen along the way: where the line lies in the face's outline.
            let seen = face.map(|c| {
                let off = [c[0] - p[0], c[1] - p[1]];
                [dot(off, across), c[2] - p[2], dot(off, way)]
            });
            let area = |a: [f64; 3], b: [f64; 3]| a[0] * b[1] - a[1] * b[0];
            let [a, b, c] = seen;
            let parts = [area(b, c), area(c, a), area(a, b)];
            let whole: f64 = parts.iter().sum();
            let inside = whole != 0.0
                && (parts.iter().all(|part| *part >= 0.0) || parts.iter().all(|part| *part <= 0.0));
            inside.then(|| {
                parts
                    .iter()
                    .zip(seen)
                    .map(|(part, corner)| part * corner[2])
                    .sum::<f64>()
                    / whole
            })
        })
        .filter(|at| *at > 0.0)
        .min_by(f64::total_cmp)
}

impl Ladder {
    /// The ladder `faces` make; `None` where neither middle plane cuts them
    /// into rungs.
    #[must_use]
    pub fn of(faces: &[Face]) -> Option<Self> {
        let points: Vec<P2> = faces.iter().flatten().map(|p| [p[0], p[1]]).collect();
        let (axes, middle) = rectangle(&points)?;
        let (across, found) = axes
            .iter()
            .map(|&across| (across, cuts(faces, across, middle)))
            .filter(|(_, found)| {
                !found.is_empty() && found.iter().all(|[_, (low, high)]| high - low <= TALLEST)
            })
            .max_by_key(|(_, found)| found.len())?;
        let level = [-across[1], across[0]];
        let mut rungs: Vec<Rung> = found
            .iter()
            .map(|&[(near, far), (_, top)]| {
                let out = f64::midpoint(near, far);
                let at = [
                    out.mul_add(level[0], middle[0]),
                    out.mul_add(level[1], middle[1]),
                    top,
                ];
                let over = [at[0], at[1], top + ABOVE];
                let one = free_way(faces, over, across);
                let other = free_way(faces, over, across.map(|part| -part));
                Rung {
                    at,
                    depth: far - near,
                    clear_width: one.zip(other).map(|(one, other)| one + other),
                }
            })
            .collect();
        rungs.sort_by(|a, b| a.at[2].total_cmp(&b.at[2]));
        let heights = faces.iter().flatten().map(|p| p[2]);
        let (foot, head) = heights.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), z| {
            (low.min(z), high.max(z))
        });
        Some(Self { rungs, foot, head })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bar between two points, `wide` along `side` and `thick` square to
    /// both.
    fn bar(from: P3, to: P3, side: P3, [wide, thick]: P2) -> Vec<Face> {
        let way = [0, 1, 2].map(|axis| to[axis] - from[axis]);
        let long = way.iter().map(|part| part * part).sum::<f64>().sqrt();
        let up = [
            (way[1] * side[2] - way[2] * side[1]) / long,
            (way[2] * side[0] - way[0] * side[2]) / long,
            (way[0] * side[1] - way[1] * side[0]) / long,
        ];
        let corner = |end: P3, a: f64, b: f64| {
            [0, 1, 2]
                .map(|axis| end[axis] + a * wide / 2.0 * side[axis] + b * thick / 2.0 * up[axis])
        };
        let ring = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let ends = [from, to].map(|end| ring.map(|(a, b)| corner(end, a, b)));
        let mut faces = Vec::new();
        for index in 0..4 {
            let next = (index + 1) % 4;
            faces.push([ends[0][index], ends[0][next], ends[1][next]]);
            faces.push([ends[0][index], ends[1][next], ends[1][index]]);
        }
        for end in ends {
            faces.push([end[0], end[1], end[2]]);
            faces.push([end[0], end[2], end[3]]);
        }
        faces
    }

    /// A ladder turned in plan and leaning by `lean` metres on 4 m of height,
    /// its rungs 0.28 m apart but for the first at 0.35 m, 0.4 m between its
    /// stiles, which end a metre above the last rung.
    fn ladder(turned: f64, lean: f64) -> Vec<Face> {
        let (sin, cos) = turned.to_radians().sin_cos();
        let across = [cos, sin, 0.0];
        let place = |along: f64, z: f64| {
            let out = lean * z / 4.0;
            [
                along * cos - out * sin + 7.0,
                along * sin + out * cos - 3.0,
                z,
            ]
        };
        let last = 0.35 + 9.0 * 0.28;
        let mut faces = Vec::new();
        for side in [-0.21, 0.21] {
            let ends = [place(side, 0.0), place(side, last + 1.0)];
            faces.extend(bar(ends[0], ends[1], across, [0.02, 0.06]));
        }
        for index in 0..10 {
            let z = f64::from(index).mul_add(0.28, 0.35) - 0.015;
            let ends = [place(-0.2, z), place(0.2, z)];
            faces.extend(bar(ends[0], ends[1], [0.0, 0.0, 1.0], [0.03, 0.04]));
        }
        faces
    }

    #[test]
    fn rungs_are_found_however_the_ladder_stands() {
        for (turned, lean) in [(0.0, 0.0), (33.0, 0.0), (90.0, 0.8), (141.0, 1.0)] {
            let found = Ladder::of(&ladder(turned, lean)).unwrap();
            assert_eq!(found.rungs.len(), 10, "{turned} {lean}");
            for (rung, index) in found.rungs.iter().zip(0..) {
                let height = f64::from(index).mul_add(0.28, 0.35);
                assert!((rung.at[2] - height).abs() < 1e-9, "{rung:?}");
                assert!((rung.depth - 0.04).abs() < 1e-9, "{rung:?}");
                assert!((rung.clear_width.unwrap() - 0.4).abs() < 1e-9, "{rung:?}");
            }
            assert!(found.head - found.rungs[9].at[2] > 0.99);
        }
    }

    #[test]
    fn a_panel_is_no_ladder() {
        let panel = bar(
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 3.0],
            [1.0, 0.0, 0.0],
            [0.5, 0.05],
        );
        assert!(Ladder::of(&panel).is_none());
    }
}
