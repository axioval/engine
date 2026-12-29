//! Whether two layers run on where the elements they belong to meet (#640).
//!
//! A layer is what of an element's body lies between two planes square to the
//! direction its layers stack in, closed again where it is cut. Two bodies meet
//! along a line: of the directions of their edges the one along which they lie
//! side by side the longest.
//!
//! For a direction, two faces and a place along it, the distance between what
//! of either lies at that place is a convex function of the place. So the
//! places where the two lie within a joint of one another are one stretch, and
//! both its ends are found by halving. Between the stretches of all pairs of
//! faces no two faces come near, so there one body either holds the other or
//! stays clear of it, and one place tells which.

use std::collections::HashMap;

use crate::facing::{P3, clip};

type Face = [P3; 3];

/// Lengths below this are rounding, in metres.
const NOTHING: f64 = 1.0e-9;

/// The most directions tried for the line two bodies meet along.
const DIRECTIONS: usize = 8;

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

fn along(a: P3, b: P3, share: f64) -> P3 {
    std::array::from_fn(|axis| (b[axis] - a[axis]).mul_add(share, a[axis]))
}

/// How far a body reaches in a direction of unit length.
#[must_use]
pub fn reach_along(faces: &[Face], direction: P3) -> Option<(f64, f64)> {
    faces.iter().flatten().fold(None, |reach, corner| {
        let at = dot(*corner, direction);
        Some(reach.map_or((at, at), |(low, high): (f64, f64)| {
            (low.min(at), high.max(at))
        }))
    })
}

/// What of a closed body lies between two places in a direction of unit
/// length, closed where it is cut. Empty where nothing does.
#[must_use]
pub fn body_between(faces: &[Face], direction: P3, (from, to): (f64, f64)) -> Vec<Face> {
    let mut kept = Vec::new();
    // Where a face crosses either plane, so that the body lies to its left as
    // seen against the direction.
    let mut rims: [Vec<[P3; 2]>; 2] = [Vec::new(), Vec::new()];
    for face in faces {
        let mut ring = face.to_vec();
        for (plane, rim) in rims.iter_mut().enumerate() {
            let inward = |corner: &P3| {
                if plane == 0 {
                    dot(*corner, direction) - from
                } else {
                    to - dot(*corner, direction)
                }
            };
            // A corner on the plane counts as within, for every face it is of.
            let within = |corner: &P3| {
                let off = inward(corner);
                if off.abs() <= NOTHING { 0.0 } else { off }
            };
            if ring.iter().all(|corner| within(corner) >= 0.0) {
                continue;
            }
            ring = clip(&ring, within);
            for index in 0..ring.len() {
                let (a, b) = (ring[index], ring[(index + 1) % ring.len()]);
                if inward(&a).abs() <= 2.0 * NOTHING && inward(&b).abs() <= 2.0 * NOTHING {
                    rim.push([a, b]);
                }
            }
        }
        kept.extend((2..ring.len()).map(|index| [ring[0], ring[index - 1], ring[index]]));
    }
    for (rim, outward) in rims.iter().zip([-1.0, 1.0]) {
        kept.extend(lids(rim, direction.map(|part| part * outward)));
    }
    kept.retain(|[a, b, c]| {
        let across = cross(less(*b, *a), less(*c, *a));
        dot(across, across) > 1.0e-24
    });
    kept
}

/// The faces closing a plane cut, its rim given as stretches in any order:
/// strips between neighbouring corners, each a region the rim goes round.
fn lids(rim: &[[P3; 2]], outward: P3) -> Vec<Face> {
    // Two directions in the plane.
    let least = (0..3)
        .min_by(|&a, &b| outward[a].abs().total_cmp(&outward[b].abs()))
        .unwrap_or(0);
    let mut start = [0.0; 3];
    start[least] = 1.0;
    let across = cross(start, outward);
    let size = dot(across, across).sqrt();
    let across = across.map(|part| part / size);
    let up = cross(outward, across);
    let mut cuts: Vec<f64> = rim
        .iter()
        .flatten()
        .map(|corner| dot(*corner, across))
        .collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| *a - *b <= NOTHING);
    let mut found = Vec::new();
    for strip in cuts.windows(2) {
        let (low, high) = (strip[0], strip[1]);
        let middle = f64::midpoint(low, high);
        let mut crossed: Vec<[P3; 2]> = rim
            .iter()
            .filter_map(|&[a, b]| {
                let (s, t) = (dot(a, across), dot(b, across));
                if (s < middle) == (t < middle) {
                    return None;
                }
                let at = |place: f64| along(a, b, ((place - s) / (t - s)).clamp(0.0, 1.0));
                Some([at(low), at(high)])
            })
            .collect();
        let height = |[a, b]: &[P3; 2]| dot(*a, up) + dot(*b, up);
        crossed.sort_by(|a, b| height(a).total_cmp(&height(b)));
        for pair in crossed.as_chunks::<2>().0 {
            let [below, above] = *pair;
            found.push([below[0], below[1], above[1]]);
            found.push([below[0], above[1], above[0]]);
        }
    }
    found
}

/// What of a face lies at a place: a stretch, or one corner twice.
fn cut(face: &Face, direction: P3, place: f64) -> Option<[P3; 2]> {
    let at = face.map(|corner| dot(corner, direction) - place);
    let mut met: Option<[P3; 2]> = None;
    for index in 0..3 {
        let next = (index + 1) % 3;
        let point = if at[index].abs() <= NOTHING {
            face[index]
        } else if (at[index] < 0.0) == (at[next] < 0.0) || at[next].abs() <= NOTHING {
            continue;
        } else {
            along(face[index], face[next], at[index] / (at[index] - at[next]))
        };
        met = Some(match met {
            None => [point, point],
            Some([first, second]) => {
                let far = |a: P3, b: P3| dot(less(a, b), less(a, b));
                if far(first, point) >= far(first, second) {
                    [first, point]
                } else {
                    [first, second]
                }
            }
        });
    }
    met
}

/// The distance between two stretches.
pub(crate) fn between(first: [P3; 2], second: [P3; 2]) -> f64 {
    let (one, other) = (less(first[1], first[0]), less(second[1], second[0]));
    let off = less(first[0], second[0]);
    let (long, its, slant) = (dot(one, one), dot(other, other), dot(one, other));
    let (near, far) = (dot(one, off), dot(other, off));
    let tiny = NOTHING * NOTHING;
    let to_other = |s: f64| {
        if its > tiny {
            ((slant * s + far) / its).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let to_one = |t: f64| {
        if long > tiny {
            ((slant * t - near) / long).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let whole = long * its - slant * slant;
    let start = if whole > 1.0e-14 * long * its {
        ((slant * far - its * near) / whole).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let gap = |s: f64, t: f64| {
        let by = less(along(first[0], first[1], s), along(second[0], second[1], t));
        dot(by, by).sqrt()
    };
    // From the nearest places of the two lines, and from every end.
    let end = to_other(start);
    [
        (to_one(end), end),
        (start, end),
        (0.0, to_other(0.0)),
        (1.0, to_other(1.0)),
        (to_one(0.0), 0.0),
        (to_one(1.0), 1.0),
    ]
    .into_iter()
    .map(|(s, t)| gap(s, t))
    .fold(f64::INFINITY, f64::min)
}

pub(crate) fn to_face(point: P3, [a, b, c]: &Face) -> f64 {
    let normal = cross(less(*b, *a), less(*c, *a));
    let size = dot(normal, normal).sqrt();
    let over = [(*a, *b), (*b, *c), (*c, *a)]
        .iter()
        .all(|(from, to)| dot(cross(less(*to, *from), less(point, *from)), normal) >= 0.0);
    if over && size > 0.0 {
        return (dot(less(point, *a), normal) / size).abs();
    }
    f64::INFINITY
}

/// The distance between two faces that do not cross.
fn apart(one: &Face, other: &Face) -> f64 {
    let sides = |face: &Face| [0, 1, 2].map(|index| [face[index], face[(index + 1) % 3]]);
    let mut least = f64::INFINITY;
    for a in sides(one) {
        for b in sides(other) {
            least = least.min(between(a, b));
        }
    }
    for index in 0..3 {
        least = least
            .min(to_face(one[index], other))
            .min(to_face(other[index], one));
    }
    least
}

fn bounds(face: &Face) -> [P3; 2] {
    [
        std::array::from_fn(|axis| face.iter().map(|c| c[axis]).fold(f64::INFINITY, f64::min)),
        std::array::from_fn(|axis| {
            face.iter()
                .map(|c| c[axis])
                .fold(f64::NEG_INFINITY, f64::max)
        }),
    ]
}

fn boxes_apart(a: &[P3; 2], b: &[P3; 2]) -> f64 {
    (0..3)
        .map(|axis| {
            (b[0][axis] - a[1][axis])
                .max(a[0][axis] - b[1][axis])
                .max(0.0)
        })
        .map(|by| by * by)
        .sum::<f64>()
        .sqrt()
}

/// Whether a closed body holds a point: how often its faces go round it.
fn holds(faces: &[Face], point: P3) -> bool {
    let round: f64 = faces
        .iter()
        .map(|face| {
            let [a, b, c] = face.map(|corner| less(corner, point));
            let far = [a, b, c].map(|v| dot(v, v).sqrt());
            2.0 * dot(a, cross(b, c)).atan2(
                far[0] * far[1] * far[2]
                    + dot(a, b) * far[2]
                    + dot(b, c) * far[0]
                    + dot(c, a) * far[1],
            )
        })
        .sum();
    round.abs() > 2.0 * std::f64::consts::PI
}

/// The stretch of places along a direction at which two faces lie within
/// `joint` of one another.
fn stretch(one: &Face, other: &Face, direction: P3, joint: f64) -> Option<(f64, f64)> {
    let (a, b) = (
        reach_along(std::slice::from_ref(one), direction)?,
        reach_along(std::slice::from_ref(other), direction)?,
    );
    let (low, high) = (a.0.max(b.0), a.1.min(b.1));
    if high < low {
        return None;
    }
    let gap = |place: f64| match (cut(one, direction, place), cut(other, direction, place)) {
        (Some(one), Some(other)) => between(one, other),
        _ => f64::INFINITY,
    };
    let (mut from, mut to) = (low, high);
    for _ in 0..80 {
        if to - from <= NOTHING {
            break;
        }
        let third = (to - from) / 3.0;
        if gap(from + third) <= gap(to - third) {
            to -= third;
        } else {
            from += third;
        }
    }
    let nearest = [low, high, f64::midpoint(from, to)]
        .into_iter()
        .min_by(|a, b| gap(*a).total_cmp(&gap(*b)))?;
    if gap(nearest) > joint {
        return None;
    }
    let end = |mut far: f64| {
        if gap(far) <= joint {
            return far;
        }
        let mut near = nearest;
        for _ in 0..60 {
            let middle = f64::midpoint(near, far);
            if gap(middle) <= joint {
                near = middle;
            } else {
                far = middle;
            }
        }
        near
    };
    Some((end(low), end(high)))
}

/// Over what length in a direction of unit length two closed bodies lie within
/// `joint` of one another, one within the other included.
#[must_use]
pub fn length_beside(one: &[Face], other: &[Face], direction: P3, joint: f64) -> f64 {
    let (Some(a), Some(b)) = (reach_along(one, direction), reach_along(other, direction)) else {
        return 0.0;
    };
    let (low, high) = (a.0.max(b.0), a.1.min(b.1));
    if high <= low {
        return 0.0;
    }
    let boxes: Vec<[P3; 2]> = other.iter().map(bounds).collect();
    let mut beside: Vec<(f64, f64)> = Vec::new();
    for face in one {
        let its = bounds(face);
        for (against, bounds) in other.iter().zip(&boxes) {
            if boxes_apart(&its, bounds) <= joint {
                beside.extend(stretch(face, against, direction, joint));
            }
        }
    }
    beside.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut length = 0.0;
    let mut reached = low;
    let held = |from: f64, to: f64| {
        let place = f64::midpoint(from, to);
        let somewhere = |faces: &[Face]| {
            faces
                .iter()
                .find_map(|face| cut(face, direction, place))
                .map(|[a, b]| along(a, b, 0.5))
        };
        somewhere(one).is_some_and(|point| holds(other, point))
            || somewhere(other).is_some_and(|point| holds(one, point))
    };
    for (from, to) in beside.into_iter().chain([(high, high)]) {
        if from > reached + NOTHING && held(reached, from) {
            length += from - reached;
        }
        length += (to - from.max(reached)).max(0.0);
        reached = reached.max(to);
    }
    length
}

/// How far apart two closed bodies lie; nothing where they touch or one is in
/// the other.
#[must_use]
pub fn bodies_apart(one: &[Face], other: &[Face]) -> f64 {
    let boxes: Vec<[P3; 2]> = other.iter().map(bounds).collect();
    let mut least = f64::INFINITY;
    for face in one {
        let its = bounds(face);
        for (against, bounds) in other.iter().zip(&boxes) {
            if boxes_apart(&its, bounds) >= least {
                continue;
            }
            // Faces that cross share a place along any direction.
            let direction = [
                0.267_261_241_912_424_4,
                0.534_522_483_824_848_8,
                0.801_783_725_737_273_2,
            ];
            if stretch(face, against, direction, NOTHING).is_some() {
                return 0.0;
            }
            least = least.min(apart(face, against));
        }
    }
    let within =
        |inner: &[Face], outer: &[Face]| inner.first().is_some_and(|face| holds(outer, face[0]));
    if within(one, other) || within(other, one) {
        0.0
    } else {
        least
    }
}

/// The edges of a body where its surface bends: not those that only divide a
/// plane face.
fn ridges(faces: &[Face]) -> Vec<P3> {
    let mut edges: HashMap<[[u64; 3]; 2], (P3, P3, bool)> = HashMap::new();
    for face in faces {
        let across = cross(less(face[1], face[0]), less(face[2], face[0]));
        let size = dot(across, across).sqrt();
        if size <= 0.0 {
            continue;
        }
        let normal = across.map(|part| part / size);
        for index in 0..3 {
            let (a, b) = (face[index], face[(index + 1) % 3]);
            let mut key = [a, b].map(|corner| corner.map(f64::to_bits));
            key.sort_unstable();
            edges
                .entry(key)
                .and_modify(|(_, known, bends)| *bends = dot(*known, normal) < 1.0 - 1.0e-9)
                .or_insert((less(b, a), normal, true));
        }
    }
    let mut found: Vec<P3> = edges
        .into_values()
        .filter(|(_, _, bends)| *bends)
        .map(|(edge, _, _)| edge)
        .collect();
    found.sort_by(|a, b| {
        (0..3)
            .map(|axis| a[axis].total_cmp(&b[axis]))
            .find(|order| order.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    found
}

/// The line two closed bodies meet along, of unit length, and over what length
/// they lie within `joint` of one another along it; `None` where they do not.
#[must_use]
pub fn junction_line(one: &[Face], other: &[Face], joint: f64) -> Option<(P3, f64)> {
    let mut ways: Vec<(P3, f64)> = Vec::new();
    for edge in ridges(one).into_iter().chain(ridges(other)) {
        let size = dot(edge, edge).sqrt();
        if size <= NOTHING {
            continue;
        }
        let way = edge.map(|part| part / size);
        match ways
            .iter_mut()
            .find(|(known, _)| dot(*known, way).abs() > 1.0 - 1.0e-9)
        {
            Some((_, whole)) => *whole += size,
            None => ways.push((way, size)),
        }
    }
    ways.sort_by(|a, b| b.1.total_cmp(&a.1));
    ways.truncate(DIRECTIONS);
    ways.into_iter()
        .map(|(way, _)| (way, length_beside(one, other, way, joint)))
        .filter(|(_, length)| *length > NOTHING)
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Vec<Face> {
        let c = |index: usize| {
            let at = |bit: usize, [low, high]: [f64; 2]| if index & bit == 0 { low } else { high };
            [at(1, x), at(2, y), at(4, z)]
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

    fn turned(faces: Vec<Face>) -> Vec<Face> {
        let (sin, cos) = 0.7_f64.sin_cos();
        faces
            .into_iter()
            .map(|face| face.map(|[x, y, z]| [x * cos - y * sin + 412.0, x * sin + y * cos, z]))
            .collect()
    }

    fn volume(faces: &[Face]) -> f64 {
        let from = faces[0][0];
        faces
            .iter()
            .map(|face| {
                let [a, b, c] = face.map(|corner| less(corner, from));
                dot(a, cross(b, c)) / 6.0
            })
            .sum()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1.0e-6
    }

    const Y: P3 = [0.0, 1.0, 0.0];

    #[test]
    fn a_layer_is_a_closed_part_of_the_body() {
        let wall = block([0.0, 5.0], [0.0, 0.4], [0.0, 3.0]);
        let layer = body_between(&wall, Y, (0.0, 0.14));
        assert!(
            close(volume(&layer), 5.0 * 0.14 * 3.0),
            "{}",
            volume(&layer)
        );
        let core = body_between(&wall, Y, (0.14, 0.3));
        assert!(close(volume(&core), 5.0 * 0.16 * 3.0));
        assert!(body_between(&wall, Y, (0.5, 0.6)).is_empty());
        // Cut along the wall instead: with a hole through it.
        let direction = [0.7_f64.cos(), 0.7_f64.sin(), 0.0];
        let wall = turned(wall);
        let (low, _) = reach_along(&wall, direction).unwrap();
        let part = body_between(&wall, direction, (low + 1.0, low + 3.0));
        assert!(close(volume(&part), 2.0 * 0.4 * 3.0), "{}", volume(&part));
    }

    #[test]
    fn insulation_running_on_past_a_slab_edge_is_told_from_one_that_stops() {
        for place in [|faces| faces, turned] {
            let lower = place(block([0.0, 5.0], [0.0, 0.14], [0.0, 3.0]));
            let upper = place(block([0.0, 5.0], [0.0, 0.14], [3.2, 6.0]));
            let edge = place(block([0.0, 5.0], [0.0, 0.14], [3.0, 3.2]));
            let (line, whole) = junction_line(&lower, &edge, 0.001).unwrap();
            assert!(close(whole, 5.0), "{whole}");
            assert!(close(bodies_apart(&lower, &edge), 0.0));
            assert!(close(length_beside(&lower, &edge, line, 0.001), 5.0));
            assert!(close(bodies_apart(&lower, &upper), 0.2));
            assert!(junction_line(&lower, &upper, 0.001).is_none());
            // An edge insulated over 3 m of the 5.
            let part = place(block([1.0, 4.0], [0.0, 0.14], [3.0, 3.2]));
            assert!(close(length_beside(&lower, &part, line, 0.001), 3.0));
        }
    }

    #[test]
    fn insulation_ending_at_a_window_touches_it_as_high_as_it_is() {
        let far = |faces: Vec<Face>| -> Vec<Face> {
            faces
                .into_iter()
                .map(|face| {
                    face.map(|[x, y, z]| {
                        [
                            0.8f64.mul_add(x, -0.6 * y) + 412_000.0,
                            0.6f64.mul_add(x, 0.8 * y) + 5_653_000.0,
                            z + 240.0,
                        ]
                    })
                })
                .collect()
        };
        for place in [|faces| faces, far] {
            let wall = place(block([0.0, 5.0], [0.0, 0.3], [0.0, 3.0]));
            let window = place(block([5.0, 6.0], [0.05, 0.15], [1.0, 2.0]));
            let across = less(
                place(vec![[[0.0, 1.0, 0.0]; 3]])[0][0],
                place(vec![[[0.0; 3]; 3]])[0][0],
            );
            let (low, _) = reach_along(&wall, across).unwrap();
            let wool = body_between(&wall, across, (low, low + 0.12));
            let (line, whole) = junction_line(&wall, &window, 0.02).unwrap();
            assert!(
                close(line[2].abs(), 1.0) && close(whole, 1.0),
                "{line:?} {whole}"
            );
            assert!(
                bodies_apart(&wool, &window) < 1.0e-6,
                "{}",
                bodies_apart(&wool, &window)
            );
            assert!(
                close(length_beside(&wool, &window, line, 0.001), 1.0),
                "{}",
                length_beside(&wool, &window, line, 0.001)
            );
        }
    }

    #[test]
    fn bodies_far_apart_meet_nowhere() {
        for place in [|faces| faces, turned] {
            let wall = place(block([0.0, 0.3], [0.3, 4.0], [0.0, 3.0]));
            let window = place(block([5.0, 6.0], [0.05, 0.15], [1.0, 2.0]));
            let met = junction_line(&wall, &window, 0.02);
            assert!(met.is_none(), "{met:?} {}", bodies_apart(&wall, &window));
        }
    }

    #[test]
    fn a_layer_reaching_into_another_or_lying_within_it_meets_it() {
        let one = block([0.0, 5.0], [0.0, 0.14], [0.0, 3.0]);
        let crossing = block([4.9, 5.1], [0.05, 3.0], [0.5, 2.0]);
        let up = [0.0, 0.0, 1.0];
        assert!(close(bodies_apart(&one, &crossing), 0.0));
        assert!(close(length_beside(&one, &crossing, up, 0.001), 1.5));
        let within = block([1.0, 2.0], [0.05, 0.1], [1.0, 2.0]);
        assert!(close(bodies_apart(&one, &within), 0.0));
        assert!(close(length_beside(&one, &within, up, 0.001), 1.0));
    }
}
