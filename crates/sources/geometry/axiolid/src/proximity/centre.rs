//! The centre of the volume a body encloses (#652).

use super::{Body, vertices};

/// The centre of the volume `bodies` enclose together, and how far the true
/// one may lie from it, their union's volume known within `volume` and their
/// surfaces within `deviation`; `None` where nothing is surely enclosed.
pub(super) fn of(
    bodies: &[Body<'_>],
    volume: (f64, f64),
    deviation: f64,
) -> Option<([f64; 3], f64)> {
    let origin = bodies
        .iter()
        .find_map(|body| vertices(body).first())
        .map(|point| [point.x, point.y, point.z])?;
    // Six times the signed volume, and four times its first moment.
    let (mut six, mut moment) = (0.0_f64, [0.0_f64; 3]);
    for body in bodies {
        let positions = &body.mesh.positions;
        for corners in body.mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = corners.map(|index| {
                let point = positions[index as usize];
                [
                    point.x - origin[0],
                    point.y - origin[1],
                    point.z - origin[2],
                ]
            });
            let spanned = a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
            six += spanned;
            for axis in 0..3 {
                moment[axis] += spanned * (a[axis] + b[axis] + c[axis]);
            }
        }
    }
    if volume.0 <= 0.0 || six == 0.0 {
        return None;
    }
    let centre = moment.map(|sum| sum / (4.0 * six));
    let reach = bodies
        .iter()
        .flat_map(|body| vertices(body))
        .map(|point| {
            let off = [point.x, point.y, point.z];
            (0..3)
                .map(|axis| (off[axis] - origin[axis] - centre[axis]).powi(2))
                .sum::<f64>()
                .sqrt()
        })
        .fold(0.0, f64::max);
    let measured = six.abs() / 6.0;
    let wrong = (volume.1 - volume.0) + (measured - volume.0).abs();
    let radius = wrong * (reach + deviation) / volume.0;
    Some(([0, 1, 2].map(|axis| centre[axis] + origin[axis]), radius))
}
