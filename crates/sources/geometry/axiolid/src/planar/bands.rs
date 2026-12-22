//! A region less, or with, a band along its outline (#541): what a footprint
//! known within a deviation surely holds and surely lies in.

use axiolid_core::{Point2, Tolerance};
use axiolid_overlay::{FillRule, OverlayInput, OverlayOperation, Polygon, Ring};

use super::{
    Disc, OVERLAY_SNAP, PlanarRefusal, grown_region, plan_frame, plan_overlay, ring_area,
    ring_segments, united,
};
use crate::plan_area::rounded::pinched;

/// How far [`bracket`] shrinks and grows a region known within `by`: that and
/// twice the overlay's own snapping of it ([`OVERLAY_SNAP`] of the largest
/// coordinate, at least a metre), so that neither the operands nor the results
/// moving by it undoes that.
pub(crate) fn bracket_width(region: &[Polygon], by: f64) -> f64 {
    let magnitude = region
        .iter()
        .flat_map(|polygon| &polygon.outer.points)
        .flat_map(|point| [point.x.abs(), point.y.abs()])
        .fold(1.0, f64::max);
    2.0f64.mul_add(OVERLAY_SNAP * magnitude, by)
}

/// The region inside and the region around every one whose outline lies
/// within `by` of that of `region`: `region` less every point within `by` of
/// its outline, and `region` with them ([`bracket_width`]).
///
/// Where its corners allow it, each edge is moved by the band's width and
/// joined with the next again ([`moved`]), which leaves as many corners as
/// there were; elsewhere the band is drawn as a polygon around the disc about
/// every point of the outline, a dozen more a corner.
pub(crate) fn bracket(
    region: &[Polygon],
    by: f64,
    tolerance: Tolerance,
) -> Result<[Vec<Polygon>; 2], PlanarRefusal> {
    if region.is_empty() {
        return Ok([Vec::new(), Vec::new()]);
    }
    let width = bracket_width(region, by);
    // Jogs a little longer than the band is wide, as two bands of different
    // widths leave where they meet, are straightened with it.
    if let Some(moved) = [1.0, 4.0, 16.0]
        .into_iter()
        .find_map(|jogs| mitred(region, width, jogs * width))
    {
        return Ok(moved);
    }
    let grown = grown_region(region, width, Disc::Circumscribed);
    let about = grown[region.len()..].to_vec();
    let inner = plan_overlay(
        &OverlayInput {
            frame: plan_frame(),
            polygons: region.to_vec(),
        },
        &OverlayInput {
            frame: plan_frame(),
            polygons: about,
        },
        OverlayOperation::Difference,
        FillRule::NonZero,
        tolerance,
    )?
    .polygons;
    Ok([inner, united(grown, tolerance)?])
}

/// [`bracket`] with every edge moved, corners within `jogs` of the line past
/// them left out and what that moves the outline by added to `width`; `None` where a corner is too sharp or
/// an edge too short, or two parts of the outline too near one another, for
/// the moved edges to be the outline still.
fn mitred(region: &[Polygon], width: f64, jogs: f64) -> Option<[Vec<Polygon>; 2]> {
    let straight: Vec<(Polygon, f64)> = region
        .iter()
        .map(|polygon| {
            let (outer, mut off) = straightened(&polygon.outer, jogs)?;
            let mut holes = Vec::with_capacity(polygon.holes.len());
            for hole in &polygon.holes {
                let (hole, by) = straightened(hole, jogs)?;
                off = off.max(by);
                holes.push(hole);
            }
            Some((Polygon { outer, holes }, off))
        })
        .collect::<Option<_>>()?;
    let width = straight
        .iter()
        .fold(0.0_f64, |most, (_, off)| most.max(*off))
        + width;
    let polygons: Vec<Polygon> = straight.into_iter().map(|(polygon, _)| polygon).collect();
    // A moved corner lies up to four widths off: twice that keeps any two
    // apart.
    if pinched(&polygons, 8.0 * width).is_some() {
        return None;
    }
    let side = |by: f64| -> Option<Vec<Polygon>> {
        polygons
            .iter()
            .map(|polygon| {
                Some(Polygon {
                    outer: moved(&polygon.outer, by)?,
                    holes: polygon
                        .holes
                        .iter()
                        .map(|hole| moved(hole, -by))
                        .collect::<Option<_>>()?,
                })
            })
            .collect()
    };
    Some([side(-width)?, side(width)?])
}

/// The ring without the corners within `width` of the line between their
/// neighbours, and how far any of them lies from it.
fn straightened(ring: &Ring, width: f64) -> Option<(Ring, f64)> {
    let mut kept = ring.points.clone();
    let off = |p: Point2, a: Point2, b: Point2| {
        let along = b - a;
        let length = along.length_squared();
        let at = if length > 0.0 {
            ((p - a).dot(along) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p - (a + along * at)).length()
    };
    let (mut index, mut settled) = (0, 0);
    while kept.len() > 3 && settled < kept.len() {
        let count = kept.len();
        let (before, after) = (kept[(index + count - 1) % count], kept[(index + 1) % count]);
        if off(kept[index], before, after) <= width {
            kept.remove(index);
            index = (index + count - 1) % count % (count - 1);
            settled = 0;
        } else {
            index = (index + 1) % count;
            settled += 1;
        }
    }
    if kept.len() == ring.points.len() {
        return Some((Ring { points: kept }, 0.0));
    }
    let kept = Ring { points: kept };
    let edges = ring_segments(&kept);
    let farthest = ring
        .points
        .iter()
        .map(|p| {
            edges
                .iter()
                .map(|(a, b)| off(*p, *a, *b))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max);
    (farthest <= 4.0 * width).then_some((kept, farthest))
}

/// The ring, counter-clockwise, with every edge moved by `by` away from what
/// it encloses, or into it where negative: each corner is where its two moved
/// edges meet. That is outside the disc of `by` about the corner on the far
/// side of the outline, so growing holds the grown region and shrinking lies
/// in the shrunk one. `None` where a corner so moves by more than four times
/// `by` or an edge is no longer than twice what both its corners may.
fn moved(ring: &Ring, by: f64) -> Option<Ring> {
    let mut points = ring.points.clone();
    if ring_area(ring) < 0.0 {
        points.reverse();
    }
    let count = points.len();
    let mut corners = Vec::with_capacity(count);
    for index in 0..count {
        let corner = points[index];
        let before = corner - points[(index + count - 1) % count];
        let after = points[(index + 1) % count] - corner;
        let (one, other) = (before.length(), after.length());
        if one <= 16.0 * by.abs() || other <= 16.0 * by.abs() {
            return None;
        }
        let (one, other) = (before / one, after / other);
        // The moved edges meet along the sum of their outward normals.
        let normals = Point2::new(one.y + other.y, -(one.x + other.x));
        let square = normals.length_squared();
        // |n1 + n2| = 2 cos(turn / 2), and the corner moves by / cos.
        if square < 0.25 {
            return None;
        }
        corners.push(corner + normals * (2.0 * by / square));
    }
    Some(Ring { points: corners })
}
