//! The axes `thickness` and `length` are measured along: the body's own,
//! across and along its footprint, and when an axis of its placement is not
//! one of them (#522).
//!
//! A body whose coordinates are written turned, under a placement that is
//! not, has an own `y` that runs across nothing: a wall's thickness along it
//! is `t / cos a`, a wrong number no rule could tell from a right one. The
//! body's own axes are those of its footprint's least-area rectangle, which
//! `rectangle_side` and `bearing;axis=long` read too. An own axis of the
//! placement stays what it says and is answered wherever nothing shows that
//! it is not the body's. It is refused, naming the angle, only where all of
//! this is proven:
//!
//! - the rectangle's orientation is unique, and the axis, horizontal, runs
//!   more than [`OFF_AXIS`] off both its axes, the rectangle's own
//!   uncertainty counted;
//! - more of the body's upright face area looks along the rectangle's axes
//!   than along the placement's. A tapered or an irregular body may have a
//!   least rectangle turned from the axes it was drawn in; its faces still
//!   show those.
//!
//! A round column, a square pier or an open surface proves nothing and
//! keeps its value.

use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use super::{Answer, Measures};
use crate::free_space::MetricDirection;
use crate::plan_span::{PlanRectangle, RectangleOrientation};
use crate::properties::PropertyResolutionError;
use crate::vertical_extent::{FaceNormal, FacePieceSet, FacePieces};

/// An axis this close to the body's own, in radians, is it: a twentieth of
/// a degree, past the rounding of a placement's stated direction. A
/// thickness along it is right to a millionth of itself, a length to a
/// thousandth of the body's thickness.
const OFF_AXIS: f64 = 0.05 * std::f64::consts::PI / 180.0;

/// An axis leaning more than this from the horizontal has no plan
/// direction to compare.
const LEVEL: f64 = 1e-6;

/// An axis of the body's own footprint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BodyAxis {
    Along,
    Across,
}

impl BodyAxis {
    /// The axis `choice` names, `None` for any other choice.
    pub(super) fn named(choice: &str) -> Option<Self> {
        match choice {
            "along" => Some(Self::Along),
            "across" => Some(Self::Across),
            _ => None,
        }
    }
}

/// How far, in radians, a plan direction turns from the nearer of
/// `axis` and its perpendicular.
fn off_axes([x, y]: [f64; 2], [ax, ay]: [f64; 2]) -> f64 {
    let (along, across) = (ax.mul_add(x, ay * y).abs(), ax.mul_add(y, -(ay * x)).abs());
    along.min(across).atan2(along.max(across))
}

/// The upright area, `(least, most)`, of `pieces` looking along `axis` or
/// square to it within [`OFF_AXIS`]. A piece whose normal is not known well
/// enough to tell counts for the most only.
fn upright_along(pieces: &FacePieces, axis: [f64; 2]) -> (f64, f64) {
    let mut sum = (0.0_f64, 0.0_f64);
    for piece in pieces.pieces() {
        let (mut surely, mut maybe) = (true, false);
        for normal in piece.normals() {
            let (centre, lean) = direction(normal);
            let plan = centre[0].hypot(centre[1]);
            // Leaning more than 30 degrees it is a slope or a ledge.
            if plan < 0.5 * 3.0_f64.sqrt() {
                surely = false;
                continue;
            }
            let off = off_axes([centre[0], centre[1]], axis);
            surely &= off + lean <= OFF_AXIS;
            maybe |= off - lean <= OFF_AXIS;
        }
        let (least, most) = piece.area_square_metres();
        if surely {
            sum.0 += least;
        }
        if maybe {
            sum.1 += most;
        }
    }
    sum
}

/// The unit normal at the middle of its box, and how far, in radians, the
/// plan direction of any normal in the box may lie from its, for an upright
/// one.
fn direction(normal: &FaceNormal) -> ([f64; 3], f64) {
    let (lower, upper) = (normal.lower(), normal.upper());
    let centre = [0, 1, 2].map(|axis| f64::midpoint(lower[axis], upper[axis]));
    let half = [0, 1, 2].map(|axis| 0.5 * (upper[axis] - lower[axis]));
    let length = |v: [f64; 3]| v.iter().map(|c| c * c).sum::<f64>().sqrt();
    let size = length(centre);
    if size <= 0.0 {
        return ([0.0; 3], std::f64::consts::PI);
    }
    // The sine of that angle is at most the box's half diagonal over the
    // plan part, which is at least 0.866 of an upright normal, and an angle
    // at most half pi times its sine: under 1.82 of the ratio.
    (centre.map(|c| c / size), 2.0 * length(half) / size)
}

/// One of a body's own axes, as its footprint's rectangle gives it.
pub(super) struct BodyDirection {
    pub(super) direction: MetricDirection,
    /// The locator of the rectangle.
    pub(super) cited: String,
    /// How far, in radians, the true axis may be turned from it.
    pub(super) turn: f64,
    /// The rectangle's diagonal, which holds the footprint, in metres.
    pub(super) reach: f64,
}

/// A value along the body's own axis: `measured` widened by `slack`, what
/// the axis's uncertainty may change of it, citing both measurements.
pub(super) fn along_body(
    (lower, upper): (f64, f64),
    slack: f64,
    evidence: &Evidence,
    rectangle: &str,
) -> Answer {
    let (lower, upper) = if slack > 0.0 {
        (
            (lower - slack).next_down().max(0.0),
            (upper + slack).next_up(),
        )
    } else {
        (lower, upper)
    };
    Answer::Value(
        lower,
        upper,
        Some(QuantityDimension::Length),
        message!(
            "{locator}; {rectangle}",
            locator = evidence.locator,
            rectangle
        ),
        evidence.exact && slack == 0.0,
    )
}

impl Measures {
    /// The body's own `axis`.
    pub(super) fn body_axis(
        &self,
        name: &str,
        axis: BodyAxis,
        object: &ObjectId,
    ) -> Result<BodyDirection, PropertyResolutionError> {
        let unavailable = |error: String| Self::unavailable(name, object, &error);
        let rectangle = self.rectangle(name, object)?;
        let long = rectangle.long_axis().map_err(unavailable)?;
        let index = match axis {
            BodyAxis::Along => long,
            BodyAxis::Across => 1 - long,
        };
        let [x, y] = rectangle.axes()[index];
        let direction = MetricDirection::try_new([x, y, 0.0])
            .map_err(|error| unavailable(error.to_string()))?;
        let [(_, a), (_, b)] = rectangle.half_extents_metres();
        Ok(BodyDirection {
            direction,
            cited: rectangle.evidence().locator.clone(),
            turn: rectangle.axis_error_radians(),
            reach: 2.0 * a.hypot(b),
        })
    }

    /// The most, in metres, a thickness along `own` changes when it is
    /// turned as far as is left open, by an angle `a`, for a body of plan
    /// diagonal `D`.
    ///
    /// A line turned about its middle meets a face leaning `t` off square to
    /// it within `D / 2 * (a * tan t + a^2)` of where it did, but for higher
    /// powers of `a`, at each of its two ends: taken twice for those. The
    /// lean is the greatest of any face a thickness counts (60 degrees at
    /// most), known from the boundary's normals.
    pub(super) fn turned_thickness(&self, object: &ObjectId, own: &BodyDirection) -> f64 {
        if own.turn <= 0.0 {
            return 0.0;
        }
        let steepest = 3.0_f64.sqrt();
        let along = own.direction.components();
        let lean = self
            .vertical
            .as_ref()
            .and_then(|service| {
                service
                    .measure_face_pieces(object, FacePieceSet::Boundary)
                    .ok()
            })
            .map_or(steepest, |pieces| {
                pieces
                    .pieces()
                    .iter()
                    .flat_map(crate::vertical_extent::FacePiece::normals)
                    .map(|normal| {
                        let (centre, open) = direction(normal);
                        let cos: f64 = (0..3).map(|axis| centre[axis] * along[axis]).sum();
                        (cos.abs().min(1.0).acos(), open)
                    })
                    .filter(|(lean, open)| lean - open <= std::f64::consts::FRAC_PI_3)
                    .map(|(lean, open)| (lean + open).min(std::f64::consts::FRAC_PI_3).tan())
                    .fold(0.0, f64::max)
            });
        2.0 * own.reach * own.turn * (lean + own.turn)
    }

    /// Refuses `direction`, the axis `argument` names, where it is a plan
    /// axis of `object`'s placement and proven to be none of its body's
    /// (see the module's documentation).
    pub(super) fn axis_of_the_body(
        &self,
        call: &MeasuredCall,
        argument: &MeasuredArgument,
        object: &ObjectId,
        direction: MetricDirection,
    ) -> Result<(), PropertyResolutionError> {
        let MeasuredArgument::Choice(axis @ ("own_x" | "own_y")) = argument else {
            return Ok(());
        };
        let [x, y, z] = direction.components();
        if z.abs() > LEVEL {
            return Ok(());
        }
        // Without the service, or a rectangle, nothing shows the body's.
        let Some(Ok(rectangle)) = self
            .rectangles
            .as_ref()
            .map(|service| service.measure_rectangle(object))
        else {
            return Ok(());
        };
        let Some(off) = self.proven_off([x, y], &rectangle, object) else {
            return Ok(());
        };
        let name = call.name();
        let (own, body) = match name {
            super::LENGTH => ("length", "axis=along"),
            _ => ("thickness", "direction=across"),
        };
        Err(Self::unavailable(
            name,
            object,
            &message!(
                "`{axis}` of its placement runs {off:.2}° off the axes of its body ({locator}), so the extent along it is not the body's {own}; `{body}` follows the body",
                axis,
                off = off.to_degrees(),
                locator = rectangle.evidence().locator,
                own,
                body
            ),
        ))
    }

    /// How far, in radians, `axis` runs off the body's own axes, where that
    /// it is none of them is proven.
    fn proven_off(
        &self,
        axis: [f64; 2],
        rectangle: &PlanRectangle,
        object: &ObjectId,
    ) -> Option<f64> {
        if rectangle.orientation() != RectangleOrientation::Unique {
            return None;
        }
        let own = rectangle.axes()[0];
        let off = off_axes(axis, own);
        if off - rectangle.axis_error_radians() <= OFF_AXIS {
            return None;
        }
        let pieces = self
            .vertical
            .as_ref()?
            .measure_face_pieces(object, FacePieceSet::Boundary)
            .ok()?;
        (upright_along(&pieces, axis).1 < upright_along(&pieces, own).0).then_some(off)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_is_compared_with_both_axes_either_way_round() {
        let (sin, cos) = 28.0_f64.to_radians().sin_cos();
        for axis in [[cos, sin], [-sin, cos], [-cos, -sin], [sin, -cos]] {
            let off = off_axes([1.0, 0.0], axis).to_degrees();
            assert!((off - 28.0).abs() < 1e-9, "{axis:?} {off}");
            assert!(off_axes(axis, [cos, sin]) < 1e-12);
        }
        let half = std::f64::consts::FRAC_1_SQRT_2;
        assert!((off_axes([0.0, 1.0], [half, half]).to_degrees() - 45.0).abs() < 1e-9);
    }
}
