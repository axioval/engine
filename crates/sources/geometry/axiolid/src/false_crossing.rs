//! A guard over the kernel's triangle distance, until axiolid/kernel#517
//! ships.
//!
//! `axiolid_measure::closest_points_on_triangles` (0.3.15) takes an edge for
//! crossing the other triangle by a determinant whose rounding passes its
//! test for parallel, so nearly coplanar triangles that lie apart in their
//! plane measured zero: two turned walls in one line touched across the gap
//! between them. A zero counts here only where an edge surely pierces the
//! other triangle, by exact orientation signs; else the least of the kernel's
//! other candidates stands (every corner to the other triangle, every edge to
//! every edge), which find coplanar contact too.
//!
//! To remove it, import the kernel's function again where this one is, and
//! drop the `axiolid-predicates` dependency.

use axiolid_core::Point3;
use axiolid_measure::{
    ClosestPoints3, ProximityError, closest_point_on_triangle, closest_points_on_segments,
    closest_points_on_triangles as kernel_closest_points,
};
use axiolid_predicates::orient3d;

use crate::geometry::Triangle;

/// The kernel's `closest_points_on_triangles`, less its false crossings.
pub(crate) fn closest_points_on_triangles(
    first: Triangle,
    second: Triangle,
) -> Result<ClosestPoints3, ProximityError> {
    let found = kernel_closest_points(first, second)?;
    if found.distance_squared > 0.0 {
        return Ok(found);
    }
    // Triangles touching or overlapping in one plane are zero apart by the
    // other candidates already, which cost far less than exact signs of
    // points in one plane.
    let nearest = without_crossing(&first, &second)?;
    if nearest.distance_squared > 0.0 && !meet(&first, &second) {
        return Ok(nearest);
    }
    Ok(found)
}

/// The least of the kernel's candidates that are distances: every corner to
/// the other triangle and every edge to every edge, the first at zero ending
/// the search.
fn without_crossing(first: &Triangle, second: &Triangle) -> Result<ClosestPoints3, ProximityError> {
    let mut best = ClosestPoints3 {
        point_a: first[0],
        point_b: second[0],
        distance_squared: f64::INFINITY,
    };
    // Whether the pair ends the search.
    let mut offer = |point_a: Point3, point_b: Point3| {
        let distance_squared = (point_a - point_b).length_squared();
        if distance_squared < best.distance_squared {
            best = ClosestPoints3 {
                point_a,
                point_b,
                distance_squared,
            };
        }
        distance_squared <= 0.0
    };
    for point in first {
        if offer(*point, closest_point_on_triangle(*point, *second)?) {
            return Ok(best);
        }
    }
    for point in second {
        if offer(closest_point_on_triangle(*point, *first)?, *point) {
            return Ok(best);
        }
    }
    for own in edges(first) {
        for other in edges(second) {
            let pair = closest_points_on_segments(own, other)?;
            if offer(pair.point_a, pair.point_b) {
                return Ok(best);
            }
        }
    }
    Ok(best)
}

fn edges([a, b, c]: &Triangle) -> [[Point3; 2]; 3] {
    [[*a, *b], [*b, *c], [*c, *a]]
}

/// Whether an edge of either triangle pierces or touches the other, not
/// lying in its plane.
fn meet(first: &Triangle, second: &Triangle) -> bool {
    edges(first).iter().any(|edge| pierces(edge, second))
        || edges(second).iter().any(|edge| pierces(edge, first))
}

/// Whether the segment meets the triangle in a point of a plane it does not
/// lie in. A sign the predicate leaves open (a coordinate that is not finite,
/// which the kernel refuses first) leaves the kernel's word.
fn pierces([from, to]: &[Point3; 2], [a, b, c]: &Triangle) -> bool {
    let side = |p: &Point3, q: &Point3, r: &Point3, s: &Point3| orient3d(*p, *q, *r, *s).sign();
    let (Some(start), Some(end)) = (side(a, b, c, from), side(a, b, c, to)) else {
        return true;
    };
    // Both ends on one side, or both in the plane.
    if start == end {
        return false;
    }
    // The line passes every edge the same way round, or through it.
    let mut way = None;
    for (p, q) in [(a, b), (b, c), (c, a)] {
        let Some(turn) = side(from, to, p, q) else {
            return true;
        };
        // Only zero is its own opposite.
        if turn != turn.flip() && *way.get_or_insert(turn) != turn {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn distance(first: Triangle, second: Triangle) -> f64 {
        let found = closest_points_on_triangles(first, second).unwrap();
        let swapped = closest_points_on_triangles(second, first).unwrap();
        assert!((found.distance_squared - swapped.distance_squared).abs() < 1e-15);
        assert!(
            ((found.point_a - found.point_b).length_squared() - found.distance_squared).abs()
                < 1e-15
        );
        found.distance_squared.sqrt()
    }

    /// The pair of axiolid/kernel#517, 0.1 m apart. Once the kernel measures
    /// it so by itself, this module has served its purpose.
    #[test]
    fn nearly_coplanar_triangles_apart_do_not_touch() {
        let p = Point3::new;
        let first = [
            p(-1.0, -1.75, 0.0),
            p(1.4, 1.450_000_000_000_000_2, 0.0),
            p(1.4, 1.450_000_000_000_000_2, 3.0),
        ];
        let second = [
            p(1.492, 1.506_000_000_000_000_2, 1.0),
            p(1.46, 1.530_000_000_000_000_2, 1.0),
            p(1.819_999_999_999_999_8, 2.01, 1.0),
        ];
        let kernel = kernel_closest_points(first, second).unwrap();
        assert!(
            kernel.distance_squared <= 0.0,
            "axiolid/kernel#517 is fixed: remove this module"
        );
        assert!((distance(first, second) - 0.1).abs() < 1e-12);
    }

    /// Coplanar triangles at known gaps along and across their plane,
    /// turned and moved, against the construction; and pairs crossing or
    /// touching there, which stay at zero.
    #[test]
    fn turned_pairs_measure_as_they_were_placed() {
        let (mut false_crossings, mut crossings) = (0, 0);
        for step in 0..240 {
            let (sin, cos) = (f64::from(step) * 0.0261).sin_cos();
            let (tilt_sin, tilt_cos) = (f64::from(step % 7) * 0.31).sin_cos();
            let origin = f64::from(step % 5) * 173.21;
            let put = |[x, y, z]: [f64; 3]| {
                let (y, z) = (y * tilt_cos - z * tilt_sin, y * tilt_sin + z * tilt_cos);
                Point3::new(
                    x * cos - y * sin + origin,
                    x * sin + y * cos - origin,
                    z + origin,
                )
            };
            // Right angle at the near end, its height in the plane y = 0.
            let first = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 0.0, 3.0]].map(put);
            for gap in [0.003, 0.1, 1.7] {
                for beside in [
                    [[2.0, 0.0, 1.0], [2.0, 0.0, 1.2], [2.6, 0.0, 1.2]],
                    [[2.0, 0.0, 1.0], [2.0, -0.04, 1.0], [2.6, 0.0, 1.0]],
                ] {
                    let second = beside.map(|[x, y, z]| put([x + gap, y, z]));
                    let kernel = kernel_closest_points(first, second).unwrap();
                    false_crossings += usize::from(kernel.distance_squared <= 0.0);
                    let measured = distance(first, second);
                    assert!((measured - gap).abs() < 1e-9, "{step} {gap}: {measured}");
                }
            }
            for through in [
                // Across the plane, through the middle; touching with a
                // corner; overlapping in the plane.
                [[1.5, -1.0, 1.0], [1.5, 1.0, 1.0], [1.9, 1.0, 1.4]],
                [[1.5, 0.0, 1.0], [1.5, 1.0, 1.0], [1.9, 1.0, 1.4]],
                [[1.5, 0.0, 1.0], [2.5, 0.0, 1.0], [1.9, 0.0, 1.4]],
            ] {
                assert!(distance(first, through.map(put)) < 1e-12, "{step}");
                crossings += 1;
            }
        }
        assert!(false_crossings > 0 && crossings == 720, "{false_crossings}");
    }
}
