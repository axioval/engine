//! The least distance between a body and the scanned surface.
//!
//! **Above.** Within its error of every point lies a scanned surface, so
//! the distance is at most the nearest point's plus the error. A point in
//! the body puts something scanned in it, or within the error of it.
//!
//! **Below.** Points prove nothing of what was not seen, so without a claim
//! the lower bound is 0. With the claim that everything within the reach was
//! scanned with no gap wider than a spacing, any scanned place has a point
//! within the spacing of it and the error, and then the distance is at least
//! the nearest point's less both. The claim is the rule's; what is checked
//! is that the point nearest the body does not contradict it: a surface
//! reaching farther than two spacings from it has, at the claimed spacing,
//! a second point within three. A stray point does not.

use axioval_engine::{PointCloudError, ScanDistanceEvidence, ScanDistanceRequest};

use crate::index::ScanIndex;
use crate::solid::Solid;
use crate::triangle::{Vector, distance, length, sub};

/// The most pairs of a point and a triangle compared to find a point inside
/// a body; past it none is looked for, and the lower bound is 0.
const MOST_INSIDE: usize = 1 << 31;

pub(crate) fn measure(
    index: &ScanIndex,
    request: &ScanDistanceRequest,
) -> Result<ScanDistanceEvidence, PointCloudError> {
    let reach = request.reach_metres();
    index.within(reach)?;
    let solid = Solid::of(request.surface());
    if solid.triangles.is_empty() {
        return Err(PointCloudError::Unavailable(
            "its body has no surface with an area".into(),
        ));
    }
    let nearest = nearest(index, &solid, reach);
    let inside = inside(index, &solid);
    let error = index.error() + solid.deviation;
    let locator = |what: &str| format!("{};reach={reach};{what}", index.locator());
    if inside == Some(true) {
        return ScanDistanceEvidence::try_new((0.0, error), locator("points=inside"));
    }
    let Some((away, at)) = nearest else {
        return Err(PointCloudError::NoPoints {
            reach_metres: reach,
        });
    };
    let lower = match (request.spacing_metres(), inside) {
        (Some(spacing), Some(_)) => {
            not_alone(index, at, spacing)?;
            (away - spacing - error).max(0.0)
        }
        // No claim; or a body nothing is known to lie outside of.
        _ => 0.0,
    };
    ScanDistanceEvidence::try_new((lower, away + error), locator("points=near"))
}

/// The point nearest the body's surface, within `reach`, and its distance;
/// of several, the first by its coordinates, so their order in the file does
/// not matter.
fn nearest(index: &ScanIndex, solid: &Solid, reach: f64) -> Option<(f64, Vector)> {
    let mut nearest: Option<(f64, Vector)> = None;
    for triangle in &solid.triangles {
        let best = nearest.map_or(reach, |(best, _)| best);
        let end = |axis: usize, pick: fn(f64, f64) -> f64, grow: f64| {
            let [a, b, c] = triangle.map(|corner| corner[axis]);
            pick(pick(a, b), c) + solid.origin[axis] + grow
        };
        index.visit(
            (
                [0, 1, 2].map(|axis| end(axis, f64::min, -best)),
                [0, 1, 2].map(|axis| end(axis, f64::max, best)),
            ),
            |middle, corner| distance(sub(middle, solid.origin), *triangle) <= best + corner,
            |points| {
                for point in points {
                    let away = distance(sub(point, solid.origin), *triangle);
                    let nearer = nearest.is_none_or(|(best, at)| {
                        away < best || (away <= best && before(point, at))
                    });
                    if away <= reach && nearer {
                        nearest = Some((away, point));
                    }
                }
            },
        );
    }
    nearest
}

/// Whether a point lies in the body: something scanned then does, or lies
/// within the error of it. `None` where it is not known: for a body that
/// does not close, or past [`MOST_INSIDE`].
fn inside(index: &ScanIndex, solid: &Solid) -> Option<bool> {
    if !solid.closed {
        return None;
    }
    let (low, high) = solid.bounds();
    let in_box = |point: Vector| (0..3).all(|axis| (low[axis]..=high[axis]).contains(&point[axis]));
    let around = [low, high].map(|end| [0, 1, 2].map(|axis| end[axis] + solid.origin[axis]));
    let around = (around[0], around[1]);
    // Counted first, so whether any is looked for does not depend on which
    // is found.
    let mut boxed = 0_usize;
    index.visit(
        around,
        |_, _| true,
        |points| {
            boxed += points
                .filter(|point| in_box(sub(*point, solid.origin)))
                .count();
        },
    );
    if boxed.saturating_mul(solid.triangles.len()) > MOST_INSIDE {
        return None;
    }
    let mut inside = false;
    index.visit(
        around,
        |_, _| boxed > 0,
        |points| {
            for point in points {
                let point = sub(point, solid.origin);
                inside = inside || (in_box(point) && solid.holds(point));
            }
        },
    );
    Some(inside)
}

/// Refuses the claim that everything was scanned at `spacing` where the
/// nearest point stands alone.
fn not_alone(index: &ScanIndex, at: Vector, spacing: f64) -> Result<(), PointCloudError> {
    let near = 3.0_f64.mul_add(spacing, 2.0 * index.error());
    let mut count = 0_usize;
    index.visit(
        (at.map(|part| part - near), at.map(|part| part + near)),
        |_, _| true,
        |points| {
            count += points
                .filter(|point| length(sub(*point, at)) <= near)
                .count();
        },
    );
    if count < 2 {
        return Err(PointCloudError::Sparse(message!(
            "the point nearest the body stands alone within {near} m, so nothing was scanned there at a spacing of {spacing} m",
            near,
            spacing
        )));
    }
    Ok(())
}

fn before(first: Vector, second: Vector) -> bool {
    first
        .iter()
        .zip(&second)
        .map(|(a, b)| a.total_cmp(b))
        .find(|order| order.is_ne())
        .is_some_and(std::cmp::Ordering::is_lt)
}
