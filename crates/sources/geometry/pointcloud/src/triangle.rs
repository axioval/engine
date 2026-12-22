//! Vectors, and the distance from a point to a triangle.

pub(crate) type Vector = [f64; 3];

pub(crate) fn sub(a: Vector, b: Vector) -> Vector {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn dot(a: Vector, b: Vector) -> f64 {
    a[0].mul_add(b[0], a[1].mul_add(b[1], a[2] * b[2]))
}

pub(crate) fn cross(a: Vector, b: Vector) -> Vector {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn length(a: Vector) -> f64 {
    dot(a, a).sqrt()
}

/// `a` at length 1; `None` for one without a direction.
pub(crate) fn unit(a: Vector) -> Option<Vector> {
    let length = length(a);
    (length > 0.0 && length.is_finite()).then(|| a.map(|part| part / length))
}

/// The distance from `point` to the nearest point of a triangle, which may
/// be a segment or a point.
pub(crate) fn distance(point: Vector, [a, b, c]: [Vector; 3]) -> f64 {
    let normal = cross(sub(b, a), sub(c, a));
    let area = dot(normal, normal);
    if area > 0.0 {
        let over = [(a, b), (b, c), (c, a)]
            .into_iter()
            .all(|(from, to)| dot(cross(sub(to, from), sub(point, from)), normal) >= 0.0);
        if over {
            return dot(sub(point, a), normal).abs() / area.sqrt();
        }
    }
    segment(point, a, b)
        .min(segment(point, b, c))
        .min(segment(point, c, a))
}

fn segment(point: Vector, a: Vector, b: Vector) -> f64 {
    let along = sub(b, a);
    let square = dot(along, along);
    let at = if square > 0.0 {
        (dot(sub(point, a), along) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    length(sub(point, [0, 1, 2].map(|i| at.mul_add(along[i], a[i]))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_measured_to_a_face_an_edge_a_corner_or_a_sliver() {
        let triangle = [[0.0; 3], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0]];
        for (point, expected) in [
            ([1.0, 1.0, 2.0], 2.0),
            ([1.0, 1.0, -2.0], 2.0),
            ([1.0, -3.0, 4.0], 5.0),
            ([-3.0, -4.0, 0.0], 5.0),
            ([4.0, 4.0, 0.0], 8.0_f64.sqrt()),
        ] {
            assert!(
                (distance(point, triangle) - expected).abs() < 1e-12,
                "{point:?}"
            );
        }
        let sliver = [[0.0; 3], [2.0, 0.0, 0.0], [4.0, 0.0, 0.0]];
        assert!((distance([3.0, 1.0, 0.0], sliver) - 1.0).abs() < 1e-12);
        assert!((distance([0.0, 1.0, 0.0], [[0.0; 3]; 3]) - 1.0).abs() < 1e-12);
    }
}
