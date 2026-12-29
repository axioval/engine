//! The end of a long member and how far others lie from it (#655).
//!
//! The end is the last stretch of the member as deep as it is thick, so that a
//! mitre is all of it. Its faces looking along the axis are its cap, the others
//! its sides. Another body lies ahead by what of it lies beyond the cap, and
//! beside by what of it lies before: a wall running past an end flush with it is
//! beside it, one the end stands against is ahead.

type P3 = [f64; 3];
type Face = [P3; 3];

/// Nearer than this a point lies in a plane, in metres.
const IN_PLANE: f64 = 1.0e-4;

/// How much of its direction a cap's face looks along the axis at least.
const FACING: f64 = 0.2;

/// One end of a member.
#[derive(Clone, Debug, PartialEq)]
pub struct MemberEnd {
    /// Where the axis ends.
    pub at: P3,
    /// Which way it points there.
    pub out: P3,
    cap: Vec<Face>,
    sides: Vec<Face>,
    /// How far out the cap reaches from `at`.
    reach: f64,
}

/// How far a body lies ahead of an end and beside it, in metres; `None` where
/// no part of it does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EndGaps {
    pub ahead: Option<f64>,
    pub beside: Option<f64>,
}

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

fn towards(a: P3, b: P3, share: f64) -> P3 {
    [0, 1, 2].map(|axis| (b[axis] - a[axis]).mul_add(share, a[axis]))
}

/// The direction from one point to another, of length one.
#[must_use]
pub fn pointing(from: P3, to: P3) -> P3 {
    let way = less(to, from);
    let length = norm(way);
    way.map(|part| part / length)
}

/// The angle a direction of length one points up by, in radians.
#[must_use]
pub fn rise_angle(way: P3) -> f64 {
    way[2].atan2(way[0].hypot(way[1]))
}

/// The greatest distance of a corner of `faces` from the line through two
/// points.
#[must_use]
pub fn farthest_from_line(faces: &[Face], from: P3, to: P3) -> f64 {
    let way = pointing(from, to);
    faces
        .iter()
        .flatten()
        .map(|p| norm(cross(less(*p, from), way)))
        .fold(0.0, f64::max)
}

/// The part of `faces` where `height` is at least zero.
fn above(faces: &[Face], height: impl Fn(P3) -> f64) -> Vec<Face> {
    let mut kept = Vec::new();
    for face in faces {
        let mut corners: Vec<P3> = Vec::new();
        for index in 0..3 {
            let (a, b) = (face[index], face[(index + 1) % 3]);
            let (from, to) = (height(a), height(b));
            if from >= 0.0 {
                corners.push(a);
            }
            if (from > 0.0 && to < 0.0) || (from < 0.0 && to > 0.0) {
                corners.push(towards(a, b, from / (from - to)));
            }
        }
        for index in 1..corners.len().saturating_sub(1) {
            kept.push([corners[0], corners[index], corners[index + 1]]);
        }
    }
    kept
}

/// How near a point comes to a face.
fn to_face(p: P3, [a, b, c]: Face) -> f64 {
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
        .into_iter()
        .map(|edge| between_edges((p, p), edge))
        .fold(f64::INFINITY, f64::min)
}

/// How near two straight pieces come to one another.
#[allow(clippy::many_single_char_names)] // The usual names of its parts.
fn between_edges((p, q): (P3, P3), (r, s): (P3, P3)) -> f64 {
    let (u, v, w) = (less(q, p), less(s, r), less(p, r));
    let (a, b, c, d, e) = (dot(u, u), dot(u, v), dot(v, v), dot(u, w), dot(v, w));
    let share = |over: f64, under: f64| {
        if under > 0.0 {
            (over / under).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let slant = a * c - b * b;
    let own = if slant > 1.0e-12 * a * c {
        ((b * e - c * d) / slant).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let its = share(b.mul_add(own, e), c);
    let own = share(b * its - d, a);
    norm(less(towards(p, q, own), towards(r, s, its)))
}

/// Whether an edge passes through a face.
#[allow(clippy::many_single_char_names)] // The usual names of corners.
fn pierces((p, q): (P3, P3), [a, b, c]: Face) -> bool {
    let normal = cross(less(b, a), less(c, a));
    let (from, to) = (dot(less(p, a), normal), dot(less(q, a), normal));
    if (from > 0.0) == (to > 0.0) || norm(normal) <= 0.0 {
        return false;
    }
    let at = towards(p, q, from / (from - to));
    [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(r, s)| dot(cross(less(s, r), less(at, r)), normal) >= 0.0)
}

fn between_faces(one: &Face, other: &Face) -> f64 {
    let edges = |face: &Face| [0, 1, 2].map(|index| (face[index], face[(index + 1) % 3]));
    let (own, its) = (edges(one), edges(other));
    if own.iter().any(|edge| pierces(*edge, *other)) || its.iter().any(|edge| pierces(*edge, *one))
    {
        return 0.0;
    }
    let corners = one
        .iter()
        .map(|p| to_face(*p, *other))
        .chain(other.iter().map(|p| to_face(*p, *one)));
    let along = own
        .iter()
        .flat_map(|edge| its.iter().map(|other| between_edges(*edge, *other)));
    corners.chain(along).fold(f64::INFINITY, f64::min)
}

fn bounds(faces: &[Face]) -> [P3; 2] {
    faces.iter().flatten().fold(
        [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]],
        |[low, high], p| {
            [
                [0, 1, 2].map(|axis| low[axis].min(p[axis])),
                [0, 1, 2].map(|axis| high[axis].max(p[axis])),
            ]
        },
    )
}

/// How far two boxes lie apart at least.
fn between_boxes([low, high]: [P3; 2], [its_low, its_high]: [P3; 2]) -> f64 {
    norm([0, 1, 2].map(|axis| {
        (its_low[axis] - high[axis])
            .max(low[axis] - its_high[axis])
            .max(0.0)
    }))
}

/// How near two surfaces come, where nearer than `most`.
fn between(own: &[Face], other: &[Face], most: f64) -> Option<f64> {
    let whole = bounds(own);
    let mut near: Vec<(f64, &Face)> = other
        .iter()
        .map(|face| {
            (
                between_boxes(whole, bounds(std::slice::from_ref(face))),
                face,
            )
        })
        .filter(|(apart, _)| *apart <= most)
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut least = f64::INFINITY;
    for (apart, face) in near {
        if apart >= least {
            break;
        }
        for one in own {
            least = least.min(between_faces(one, face));
        }
    }
    (least <= most).then_some(least)
}

impl MemberEnd {
    /// The end of the body `faces` where its axis, `thickness` across, ends
    /// `at` a point pointing `out`; `None` where the body has no part there. Of
    /// a member that is `bent`, and so may come back beside its end, only what
    /// lies about it counts.
    #[must_use]
    pub fn of(faces: &[Face], (at, out): (P3, P3), thickness: f64, bent: bool) -> Option<Self> {
        let along = |p: P3| dot(less(p, at), out);
        let near = |p: P3| !bent || norm(less(p, at)) <= 3.0 * thickness;
        let last = above(faces, |p| along(p) + 2.0 * thickness);
        let reach = last
            .iter()
            .flatten()
            .filter(|p| near(**p))
            .map(|p| along(*p))
            .fold(f64::NEG_INFINITY, f64::max);
        if !reach.is_finite() {
            return None;
        }
        let zone: Vec<Face> = above(&last, |p| along(p) - (reach - thickness))
            .into_iter()
            .filter(|face| face.iter().any(|p| near(*p)))
            .collect();
        let (cap, sides): (Vec<Face>, Vec<Face>) = zone
            .into_iter()
            .filter(|[a, b, c]| norm(cross(less(*b, *a), less(*c, *a))) > 0.0)
            .partition(|[a, b, c]| {
                let normal = cross(less(*b, *a), less(*c, *a));
                dot(normal, out) > FACING * norm(normal)
            });
        (!cap.is_empty()).then_some(Self {
            at,
            out,
            cap,
            sides,
            reach,
        })
    }

    /// A point just within the member behind the middle of its cap.
    #[must_use]
    pub fn within(&self) -> P3 {
        let [low, high] = bounds(&self.cap);
        let middle = towards(low, high, 0.5);
        [0, 1, 2].map(|axis| IN_PLANE.mul_add(-self.out[axis], middle[axis]))
    }

    /// Where the cap ends on the axis.
    #[must_use]
    pub fn tip(&self) -> P3 {
        [0, 1, 2].map(|axis| self.reach.mul_add(self.out[axis], self.at[axis]))
    }

    /// How far the body `other` lies ahead and beside, where nearer than
    /// `most`.
    #[must_use]
    pub fn gaps(&self, other: &[Face], most: f64) -> EndGaps {
        // The cap's own plane: of a mitre a slanting one.
        let normal = self.cap.iter().fold([0.0; 3], |sum, [a, b, c]| {
            let normal = cross(less(*b, *a), less(*c, *a));
            [0, 1, 2].map(|axis| sum[axis] + normal[axis])
        });
        let size = norm(normal);
        let level = self
            .cap
            .iter()
            .flatten()
            .map(|p| dot(*p, normal) / size)
            .fold(f64::NEG_INFINITY, f64::max);
        let beyond = |p: P3| dot(p, normal) / size - level;
        let reaches = |side: f64| other.iter().flatten().any(|p| side * beyond(*p) > IN_PLANE);
        EndGaps {
            ahead: reaches(1.0)
                .then(|| above(other, |p| beyond(p) + IN_PLANE))
                .and_then(|part| between(&self.cap, &part, most)),
            beside: reaches(-1.0)
                .then(|| above(other, |p| IN_PLANE - beyond(p)))
                .and_then(|part| between(&self.sides, &part, most)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body over a convex plan, counter-clockwise, between two heights.
    fn body(outline: &[[f64; 2]], z: [f64; 2]) -> Vec<Face> {
        let at = |index: usize, z: f64| {
            let [x, y] = outline[index % outline.len()];
            [x, y, z]
        };
        let mut faces = Vec::new();
        for index in 1..outline.len() - 1 {
            faces.push([at(0, z[0]), at(index + 1, z[0]), at(index, z[0])]);
            faces.push([at(0, z[1]), at(index, z[1]), at(index + 1, z[1])]);
        }
        for index in 0..outline.len() {
            let [a, b] = [index, index + 1];
            faces.push([at(a, z[0]), at(b, z[0]), at(b, z[1])]);
            faces.push([at(a, z[0]), at(b, z[1]), at(a, z[1])]);
        }
        faces
    }

    fn block(x: [f64; 2], y: [f64; 2]) -> Vec<Face> {
        body(
            &[[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]],
            [0.0, 3.0],
        )
    }

    /// The end at (5, 0) of a wall 0.3 m thick.
    fn end() -> MemberEnd {
        let wall = block([0.0, 5.0], [-0.15, 0.15]);
        MemberEnd::of(&wall, ([5.0, 0.0, 1.5], [1.0, 0.0, 0.0]), 0.3, false).unwrap()
    }

    fn near(gap: Option<f64>, value: f64) -> bool {
        gap.is_some_and(|gap| (gap - value).abs() < 1.0e-9)
    }

    #[test]
    fn what_an_end_stands_against_is_ahead_and_what_runs_past_beside() {
        let across = block([5.0, 5.2], [-3.0, 3.0]);
        let gaps = end().gaps(&across, 0.5);
        assert!(near(gaps.ahead, 0.0) && gaps.beside.is_none(), "{gaps:?}");
        let apart = block([5.004, 5.2], [-3.0, 3.0]);
        assert!(near(end().gaps(&apart, 0.5).ahead, 0.004));
        // Another wall ending on its side, flush with its end.
        let flush = block([4.7, 5.0], [0.15, 4.0]);
        let gaps = end().gaps(&flush, 0.5);
        assert!(gaps.ahead.is_none() && near(gaps.beside, 0.0), "{gaps:?}");
        // One some way before the end is none of its.
        let before = block([1.0, 1.3], [0.15, 4.0]);
        assert_eq!(
            end().gaps(&before, 0.5),
            EndGaps {
                ahead: None,
                beside: None
            }
        );
    }

    #[test]
    fn a_mitre_is_met_all_along() {
        let own = body(
            &[[0.0, 0.0], [5.0, 0.0], [4.7, 0.3], [0.0, 0.3]],
            [0.0, 3.0],
        );
        let other = body(
            &[[5.0, 0.0], [5.0, 4.0], [4.7, 4.0], [4.7, 0.3]],
            [0.0, 3.0],
        );
        let end = MemberEnd::of(&own, ([5.0, 0.15, 1.5], [1.0, 0.0, 0.0]), 0.3, false).unwrap();
        assert!(near(end.gaps(&other, 0.5).ahead, 0.0));
        let moved: Vec<Face> = other
            .iter()
            .map(|face| face.map(|[x, y, z]| [x + 0.01, y + 0.01, z]))
            .collect();
        assert!(near(end.gaps(&moved, 0.5).ahead, 0.02 / 2.0_f64.sqrt()));
    }

    #[test]
    fn faces_that_cross_do_not_lie_apart() {
        let one = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        let through = [[0.5, 0.5, -1.0], [0.5, 0.5, 1.0], [0.6, 0.5, 1.0]];
        assert!(between_faces(&one, &through) <= 0.0);
        let over = [[0.5, 0.5, 0.25], [0.5, 0.5, 1.0], [0.6, 0.5, 1.0]];
        assert!((between_faces(&one, &over) - 0.25).abs() < 1.0e-12);
        let askew = [[3.0, -1.0, 1.0], [3.0, 3.0, 1.0], [4.0, 0.0, 1.0]];
        assert!((between_faces(&one, &askew) - 2.0_f64.sqrt()).abs() < 1.0e-12);
    }
}
