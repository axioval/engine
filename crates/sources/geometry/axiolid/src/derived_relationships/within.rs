//! What lies in or near a space, and which spaces cover another, where either
//! is known only within a deviation (#541).
//!
//! **A point and a space.** The centre of a body's extent lies within `√3 o`
//! of the measured one for a body known within `o`, each end of the extent
//! moving by at most that along each axis. With the space's surface within `s`
//! of its mesh, the true point's distance from the true surface is the
//! measured one within `d = √3 o + s`. Farther than `d` from the mesh, the
//! point is inside the true space exactly where the measured one is inside the
//! mesh; nearer, that is undecided.
//!
//! How far off in plan and in height the nearest point of the true surface is
//! cannot be read from the nearest one of the mesh, which may be elsewhere. It
//! lies within `s` of a point of the mesh no farther than `r = D + 2d` from the
//! measured point, `D` the measured distance. A triangle is convex, so its
//! points that near lie within `√(r² - t²)` of its nearest one, `t` away. So
//! the true offsets lie within that and `d` of the offsets of the nearest
//! point of one of the triangles within `r` ([`near`]).
//!
//! **A footprint and another.** The area of a footprint known within `d` lies
//! within the band of that width along its outline, and so does what two
//! share, within both bands ([`Covering`]).

use axiolid_core::{Point3, Tolerance};
use axiolid_measure::closest_point_on_triangle;

use super::ON_SURFACE;
use crate::geometry::Triangle;
use crate::plan_area::{Footprint, band, settled_overlap};
use crate::planar::measured_overlap_area;

/// How near a point outside a space lies to it.
pub(super) struct Near {
    /// The measured distance and how far the true one may lie from it.
    pub(super) distance: f64,
    pub(super) within: f64,
    /// The measured offsets of the nearest point, in plan and in height.
    pub(super) plan: f64,
    pub(super) rise: f64,
    /// Whether the true ones surely lie within the tolerances.
    pub(super) sure: bool,
}

/// Whether the space with `triangles` lies within `horizontal` and `vertical`
/// of `point` outside it, whose nearest point of them is `nearest`, where
/// distances are known within `within`; `None` where it surely does not.
pub(super) fn near(
    point: Point3,
    triangles: &[Triangle],
    nearest: Point3,
    within: f64,
    (horizontal, vertical): (f64, f64),
) -> Result<Option<Near>, String> {
    let offsets = |to: Point3| {
        let offset = to - point;
        (offset.x.hypot(offset.y), offset.z.abs())
    };
    let distance = (nearest - point).length();
    let (plan, rise) = offsets(nearest);
    let found = |sure| Near {
        distance,
        within,
        plan,
        rise,
        sure,
    };
    if within <= 0.0 {
        return Ok(
            (plan <= horizontal + ON_SURFACE && rise <= vertical + ON_SURFACE).then(|| found(true)),
        );
    }
    let reach = 2.0f64.mul_add(within, distance);
    let (mut all, mut any) = (true, false);
    for triangle in triangles {
        let closest = closest_point_on_triangle(point, *triangle).map_err(|error| {
            message!(
                "closest point unavailable: {error}",
                error = axioval_ir::wording::debugged(&error)
            )
        })?;
        let off = (closest - point).length();
        if off > reach {
            continue;
        }
        let spread = (reach * reach - off * off).max(0.0).sqrt() + within;
        let (plan, rise) = offsets(closest);
        all &= plan + spread <= horizontal + ON_SURFACE && rise + spread <= vertical + ON_SURFACE;
        any |= plan - spread <= horizontal + ON_SURFACE && rise - spread <= vertical + ON_SURFACE;
    }
    Ok(any.then(|| found(all)))
}

/// How much of a space's footprint another one covers.
pub(super) struct Covering {
    /// The share of the first's area, from least to most.
    pub(super) share: (f64, f64),
    /// Whether the second is surely, or surely not, the larger.
    pub(super) larger: Option<bool>,
}

/// A footprint's area, from least to most.
pub(super) fn area(footprint: &Footprint) -> (f64, f64) {
    let slack = band(footprint.perimeter, footprint.deviation);
    ((footprint.area - slack).max(0.0), footprint.area + slack)
}

/// How `other` covers `own`; `None` where the overlay refuses their overlap.
///
/// Two footprints known but for rounding are equally large where their areas
/// lie within it: neither is then the larger.
pub(super) fn covering(
    own: &Footprint,
    other: &Footprint,
    tolerance: Tolerance,
) -> Option<Covering> {
    let (shared, settled) = match measured_overlap_area(&own.soup, &other.soup, tolerance) {
        Ok(shared) => (shared, 0.0),
        Err(refused) if refused.is_budget() => return None,
        // The corners of one may lie nanometres off the other's.
        Err(_) => settled_overlap(&own.soup, &other.soup).ok()??,
    };
    let slack = if own.deviation + other.deviation + settled > 0.0 {
        band(own.perimeter, own.deviation + settled)
            + band(other.perimeter, other.deviation + settled)
    } else {
        0.0
    };
    let (mine, theirs) = (area(own), area(other));
    let least = (shared - slack).max(0.0) / mine.1;
    let most = if mine.0 > 0.0 {
        (shared + slack) / mine.0
    } else {
        1.0
    };
    Some(Covering {
        share: (least.min(1.0), most.min(1.0)),
        larger: if theirs.0 > mine.1 {
            Some(true)
        } else if theirs.1 <= mine.0 || (own.is_rounded() && other.is_rounded()) {
            Some(false)
        } else {
            None
        },
    })
}
