//! The faces of a body that cover its footprint on their own (#573).
//!
//! The plan overlay unites a body's shadows, and its work grows with how often
//! their edges cross. A closed piece of a surface casts every shadow at least
//! twice, once from below and once from above, so one of the two is enough.
//!
//! **Why.** Let a piece be closed: every edge is used as often one way as the
//! other. In plan its edges then cancel too, so the triangles' shadows, each
//! counted `+1` where it runs counter-clockwise and `-1` where it runs
//! clockwise, add up to a count that no edge changes: zero everywhere, as it
//! is far off. A point under any triangle therefore lies under as many of the
//! one sense as of the other, at least one each, and the triangles of either
//! sense alone cover all that the piece covers. Nothing is asked of the
//! piece's shape: an undercut, a cavity, a piece turned inside out or one
//! passing through itself has the same balance, and which sense looks up does
//! not matter.
//!
//! A triangle whose sense its rounding leaves open, one within rounding of
//! upright, counts for both. A piece with an open edge keeps every triangle,
//! as does whatever has a corner that is no number.

use crate::geometry::Triangle;
use crate::shell::{balanced, root};

/// The sense a triangle's shadow runs in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sense {
    Counter,
    Clockwise,
    /// Upright within rounding.
    Open,
}

/// The sense of a triangle's shadow by the sign of twice its area, taken
/// about its first corner, where the bound of its rounding decides it: each
/// difference, product and the last difference round by half an epsilon of
/// themselves at most, together less than four of the products.
fn sense([a, b, c]: &Triangle) -> Sense {
    let left = (b.x - a.x) * (c.y - a.y);
    let right = (b.y - a.y) * (c.x - a.x);
    let area = left - right;
    if area.abs() <= 4.0 * f64::EPSILON * (left.abs() + right.abs()) {
        Sense::Open
    } else if area > 0.0 {
        Sense::Counter
    } else {
        Sense::Clockwise
    }
}

/// The triangles' corners as numbers, equal positions sharing one; `None`
/// where one is no number.
fn welded(triangles: &[Triangle]) -> Option<Vec<[u32; 3]>> {
    let mut corners: Vec<([u64; 3], u32)> = Vec::with_capacity(3 * triangles.len());
    for point in triangles.iter().flatten() {
        if !point.is_finite() {
            return None;
        }
        // Adding zero makes a negative zero positive: both are one place.
        let key = point.to_array().map(|value| (value + 0.0).to_bits());
        corners.push((key, u32::try_from(corners.len()).ok()?));
    }
    corners.sort_unstable();
    let mut welded = vec![[0; 3]; triangles.len()];
    let mut number = 0;
    let mut last = None;
    for (key, corner) in corners {
        if last.is_some_and(|last| last != key) {
            number += 1;
        }
        last = Some(key);
        let corner = corner as usize;
        welded[corner / 3][corner % 3] = number;
    }
    Some(welded)
}

/// Triangles whose plan union is that of `triangles`: of each closed piece
/// those of the sense with fewer, of any other all, in their order.
pub(crate) fn covering(triangles: &[Triangle]) -> Vec<Triangle> {
    // A closed piece has four triangles at the least.
    if triangles.len() < 4 {
        return triangles.to_vec();
    }
    let Some(corners) = welded(triangles) else {
        return triangles.to_vec();
    };
    let count = corners.iter().flatten().max().map_or(0, |last| *last + 1);
    let mut parent: Vec<usize> = (0..count as usize).collect();
    for [a, b, c] in &corners {
        let first = root(&mut parent, *a as usize);
        for other in [*b, *c] {
            let other = root(&mut parent, other as usize);
            parent[other] = first;
        }
    }
    // The triangles of each piece side by side, in their order.
    let mut by_piece: Vec<(usize, usize)> = corners
        .iter()
        .enumerate()
        .map(|(triangle, corner)| (root(&mut parent, corner[0] as usize), triangle))
        .collect();
    by_piece.sort_unstable();
    let mut keep = vec![true; triangles.len()];
    for piece in by_piece.chunk_by(|a, b| a.0 == b.0) {
        let members = || piece.iter().map(|(_, triangle)| *triangle);
        if !balanced(&corners, members()) {
            continue;
        }
        let many = |sense| {
            members()
                .filter(|triangle| self::sense(&triangles[*triangle]) == sense)
                .count()
        };
        let left_out = if many(Sense::Counter) <= many(Sense::Clockwise) {
            Sense::Clockwise
        } else {
            Sense::Counter
        };
        for triangle in members() {
            keep[triangle] = sense(&triangles[triangle]) != left_out;
        }
    }
    triangles
        .iter()
        .zip(keep)
        .filter_map(|(triangle, keep)| keep.then_some(*triangle))
        .collect()
}

#[cfg(test)]
mod tests {
    use axiolid_core::Point3;

    use super::covering;
    use crate::geometry::Triangle;
    use crate::planar::{polygon_area, projected_polygons, united};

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

    /// A closed tube of `rings` rings of `sides` corners, its ends closed
    /// where they do not join: about a ring in space (a torus, its hole kept
    /// open) or along a line. The radius of every ring is its own, so sides
    /// bulge over one another; `wide` says how much.
    fn tube(state: &mut u64, joined: bool, rings: usize, sides: usize, wide: f64) -> Vec<Triangle> {
        let turn = std::f64::consts::TAU;
        #[allow(clippy::cast_precision_loss)]
        let part = |i: usize, of: usize| i as f64 / of as f64;
        let tilt = random(state);
        let radii: Vec<f64> = (0..rings).map(|_| 0.3 + wide * random(state)).collect();
        let at = |ring: usize, side: usize| {
            let (along, about) = (
                turn * part(ring % rings, rings),
                turn * part(side % sides, sides),
            );
            let radius = radii[ring % rings];
            if joined {
                let out = 1.5 + radius * about.cos();
                Point3::new(
                    out * along.cos(),
                    out * along.sin(),
                    radius * about.sin() + tilt * along.cos(),
                )
            } else {
                Point3::new(
                    radius * about.cos(),
                    radius * about.sin(),
                    part(ring, rings) * 2.0,
                )
            }
        };
        let mut faces = Vec::new();
        for ring in 0..if joined { rings } else { rings - 1 } {
            for side in 0..sides {
                let (a, b) = (at(ring, side), at(ring, side + 1));
                let (c, d) = (at(ring + 1, side + 1), at(ring + 1, side));
                faces.extend([[a, b, c], [a, c, d]]);
            }
        }
        if !joined {
            for side in 1..sides - 1 {
                faces.push([at(0, 0), at(0, side + 1), at(0, side)]);
                faces.push([
                    at(rings - 1, 0),
                    at(rings - 1, side),
                    at(rings - 1, side + 1),
                ]);
            }
        }
        faces
    }

    fn placed(
        state: &mut u64,
        body: &[Triangle],
        scale: f64,
        about: [f64; 3],
        turned: bool,
    ) -> Vec<Triangle> {
        let (sin, cos) = (random(state) * 6.0).sin_cos();
        let (lean_sin, lean_cos) = if turned {
            (random(state) * 6.0).sin_cos()
        } else {
            (0.0, 1.0)
        };
        body.iter()
            .map(|triangle| {
                triangle.map(|p| {
                    let (y, z) = (
                        lean_cos * p.y - lean_sin * p.z,
                        lean_sin * p.y + lean_cos * p.z,
                    );
                    Point3::new(
                        about[0] + scale * (cos * p.x - sin * y),
                        about[1] + scale * (sin * p.x + cos * y),
                        about[2] + scale * z,
                    )
                })
            })
            .collect()
    }

    fn area(triangles: &[Triangle]) -> f64 {
        let tolerance = crate::plan_area::tolerance().unwrap();
        let shadows = projected_polygons(triangles)
            .into_iter()
            .filter(|polygon| !crate::planar::refused_ring(&polygon.outer, tolerance))
            .collect();
        united(shadows, tolerance)
            .unwrap()
            .iter()
            .map(polygon_area)
            .sum()
    }

    /// Bodies of one to three pieces with undercuts, upright sides, holes and
    /// cavities, some pieces wound inwards and some open, near and at site
    /// coordinates.
    #[test]
    fn half_the_faces_cover_what_all_do() {
        let (mut halved, mut open) = (0, 0);
        for case in 0..60_u64 {
            let state = &mut case.wrapping_mul(0x2545_f491_4f6c_dd1d);
            let site = if case % 4 == 3 { 3000.0 } else { 0.0 };
            let mut body = Vec::new();
            let mut whole = Vec::new();
            for _ in 0..=case % 3 {
                let joined = random(state) < 0.5;
                // A straight tube of one radius has sides standing upright.
                let wide = if random(state) < 0.3 { 0.0 } else { 0.6 };
                let shape = tube(state, joined, 5, 7, wide);
                let about = [
                    site + random(state),
                    2.0 * random(state) - site,
                    random(state),
                ];
                let turned = random(state) < 0.6;
                let scale = 0.5 + random(state);
                let mut faces = placed(state, &shape, scale, about, turned);
                if random(state) < 0.3 {
                    for face in &mut faces {
                        face.reverse();
                    }
                }
                if random(state) < 0.2 {
                    // Open: every face stays.
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    faces.remove((random(state) * 60.0) as usize);
                    whole.extend(faces.iter().copied());
                    open += 1;
                }
                body.extend(faces);
            }
            let kept = covering(&body);
            assert!(whole.iter().all(|face| kept.contains(face)), "{case}");
            if whole.is_empty() {
                assert!(kept.len() < body.len(), "{case}");
                halved += 1;
            }
            let (some, all) = (area(&kept), area(&body));
            assert!(
                (some - all).abs() < 2e-6 * all.max(1.0),
                "{case}: {some} {all}"
            );
        }
        assert!(halved > 15 && open > 7, "{halved} {open}");
    }

    /// A cavity's faces cover nothing a body around it does not, and a body
    /// inside a hole of another adds its own.
    #[test]
    fn a_cavity_and_an_undercut_change_nothing() {
        let state = &mut 7;
        let outer = tube(state, false, 2, 4, 0.0);
        let mut hollow = outer.clone();
        hollow.extend(
            placed(&mut 7, &outer, 0.5, [0.0, 0.0, 0.5], false)
                .into_iter()
                .map(|mut face| {
                    face.reverse();
                    face
                }),
        );
        assert!((area(&covering(&hollow)) - area(&outer)).abs() < 1e-9);
        // Every upright side is open to either sense and one end left out.
        assert_eq!(covering(&outer).len(), 2 + 8);
    }

    /// The edges of a finely faceted body meet in a quarter of the pairs or so
    /// where half its faces are handed over, which is what the overlay's
    /// memory grows with.
    #[test]
    fn half_the_faces_meet_in_far_fewer_pairs() {
        let body = placed(
            &mut 3,
            &tube(&mut 3, true, 40, 40, 0.3),
            1.0,
            [0.0; 3],
            true,
        );
        let pairs = |faces: &[Triangle]| {
            crate::planar::budget::count(&[&projected_polygons(faces)])
                .unwrap()
                .pairs
        };
        let (some, all) = (pairs(&covering(&body)), pairs(&body));
        assert!(3 * some < all, "{some} {all}");
    }

    #[test]
    fn a_corner_that_is_no_number_keeps_every_face() {
        let mut body = tube(&mut 1, false, 2, 4, 0.0);
        body[3][1].x = f64::NAN;
        assert_eq!(covering(&body).len(), body.len());
    }
}
