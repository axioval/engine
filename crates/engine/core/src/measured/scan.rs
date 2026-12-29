//! A body compared with a scan as values: `scan_deviation` (how far, at the
//! most, a side of it lies from the scanned surface), `scan_coverage` (how
//! much of the side the scan samples) and `scan_distance` (how near anything
//! scanned comes to it), each measured against the point clouds the run was
//! given ([`crate::point_cloud`]).
//!
//! A scan is no object, so nothing is selected as a counterpart: the values
//! are the modelled object's own, and the rule states what of the scan is
//! its (`reach`) and how densely it must have been scanned (`spacing`).
//!
//! The upper bound of a deviation is proven by points alone; the lower one
//! rests on the density around the place measured. A side less sampled than
//! `coverage` asks leaves the deviation not evaluated: a place without
//! points shows nothing.

use std::sync::Arc;

use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{ObjectId, QuantityDimension};

use super::own_axes::BodyAxis;
use super::{Answer, Measures};
use crate::point_cloud::{
    PointCloudError, PointCloudServiceHandle, ScanDistanceRequest, ScanShapeEvidence,
    ScanSideEvidence, ScanSideRequest,
};
use crate::properties::PropertyResolutionError;
use crate::proximity::BodySurface;

/// The sampled share of a side.
const COVERAGE: &str = "scan_coverage";
/// The greatest distance of a side to the scanned surface.
const DEVIATION: &str = "scan_deviation";
/// The least distance of the body to the scanned surface.
const DISTANCE: &str = "scan_distance";

/// The greatest gap beneath a straight edge laid on what was scanned.
const FLATNESS: &str = "scan_flatness";
/// How far what was scanned leans over the height of the side.
const LEAN: &str = "scan_lean";

/// The names measured here.
pub(super) const NAMES: &[&str] = &[COVERAGE, DEVIATION, DISTANCE, FLATNESS, LEAN];

/// A side compared with the scan, and which.
type Side = (ScanSideRequest, ScanSideEvidence);

/// Refuses parameters that do not go together: a share above the whole.
pub(super) fn validate(call: &MeasuredCall) -> Result<(), String> {
    match call.argument("coverage") {
        Some(MeasuredArgument::Number(share)) if !(0.0..=1.0).contains(share) => Err(message!(
            "`{name}` parameter `coverage`: {share} is no share between 0 and 1",
            name = call.name(),
            share
        )),
        _ => Ok(()),
    }
}

fn length(call: &MeasuredCall, key: &str) -> Result<f64, PropertyResolutionError> {
    match call.argument(key) {
        Some(MeasuredArgument::Length(length)) => Ok(*length),
        _ => Err(PropertyResolutionError::InvalidRequest),
    }
}

/// Refuses a side less sampled than `asked`.
fn enough(
    name: &str,
    object: &ObjectId,
    (_, side): &Side,
    asked: f64,
    spacing: f64,
) -> Result<(), PropertyResolutionError> {
    let (surely, possibly) = side.share();
    if side.deviation_metres().is_some() && surely >= asked {
        return Ok(());
    }
    Err(Measures::unavailable(
        name,
        object,
        &message!(
            "the point clouds sample between {surely:.1} % and {possibly:.1} % of a side of it at a spacing of {spacing} m, and {asked} % is asked: a place without points shows nothing ({locator})",
            surely = percent_down(surely),
            possibly = percent_down(possibly),
            spacing,
            asked = asked * 100.0,
            locator = side.locator()
        ),
    ))
}

impl Measures {
    /// A value of `object` against the scan, by `call`'s name.
    pub(super) fn scan_measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = call.name();
        let service = self
            .clouds
            .as_ref()
            .ok_or_else(|| Self::missing(name, "point-cloud"))?;
        let surface = self
            .proximity
            .as_ref()
            .ok_or_else(|| Self::missing(name, "proximity"))?
            .body_surface(object)
            .map(Arc::new)
            .map_err(|error| Self::unavailable(name, object, &error.to_string()))?;
        if name == DISTANCE {
            return Self::scan_distance(call, object, service, surface);
        }
        let sides = self.scanned_sides(call, object, service, &surface)?;
        let cited = |sides: &[Side]| {
            sides
                .iter()
                .map(|(_, side)| side.locator())
                .collect::<Vec<_>>()
                .join(";")
        };
        if name == COVERAGE {
            // The least sampled side, so a side without points is not
            // hidden behind one with them.
            let least = |of: fn(&ScanSideEvidence) -> f64| {
                sides
                    .iter()
                    .map(|(_, side)| of(side))
                    .fold(f64::INFINITY, f64::min)
            };
            return Ok(Answer::Value(
                least(|side| side.share().0),
                least(|side| side.share().1),
                None,
                format!("{name}:{object};{}", cited(&sides)),
                false,
            ));
        }
        let Some(MeasuredArgument::Number(asked)) = call.argument("coverage") else {
            return Err(PropertyResolutionError::InvalidRequest);
        };
        for side in &sides {
            enough(name, object, side, *asked, length(call, "spacing")?)?;
        }
        if name != DEVIATION {
            let service = |side: &Side| {
                let edge = match call.argument("edge") {
                    Some(_) => length(call, "edge")?,
                    None => 1.0,
                };
                service
                    .measure_scanned_shape(&side.0, edge)
                    .map_err(|error| Self::scan_refused(name, object, &error))
            };
            return Self::scanned_shape(name, object, &sides, service);
        }
        let mut bounds = (0.0_f64, 0.0_f64);
        for (_, side) in &sides {
            if let Some((lower, upper)) = side.deviation_metres() {
                bounds = (bounds.0.max(lower), bounds.1.max(upper));
            }
        }
        Ok(Answer::Value(
            bounds.0,
            bounds.1,
            Some(QuantityDimension::Length),
            format!("{name}:{object};{}", cited(&sides)),
            false,
        ))
    }

    /// The worst gap or lean of the sides: of a lean the one farther from
    /// upright, whichever way.
    fn scanned_shape(
        name: &str,
        object: &ObjectId,
        sides: &[Side],
        shape: impl Fn(&Side) -> Result<ScanShapeEvidence, PropertyResolutionError>,
    ) -> Result<Answer, PropertyResolutionError> {
        let mut worst: Option<(f64, f64)> = None;
        let mut locators = Vec::new();
        for side in sides {
            let found = shape(side)?;
            let told = if name == LEAN { found.lean } else { found.gap };
            let (low, high) = told.ok_or_else(|| {
                Self::unavailable(
                    name,
                    object,
                    &if name == LEAN {
                        message!(
                            "a side of it does not stand upright, or too little of it is scanned"
                        )
                    } else {
                        message!("too little of a side of it is scanned to lay an edge on")
                    },
                )
            })?;
            let size = if low > 0.0 || high < 0.0 {
                (low.abs().min(high.abs()), low.abs().max(high.abs()))
            } else {
                (0.0, high.max(-low))
            };
            worst = Some(worst.map_or(size, |worst| (worst.0.max(size.0), worst.1.max(size.1))));
            locators.push(found.locator);
        }
        let (low, high) = worst.ok_or(PropertyResolutionError::InvalidRequest)?;
        Ok(Answer::Value(
            low,
            high,
            Some(QuantityDimension::Length),
            format!("{name}:{object};{}", locators.join(";")),
            false,
        ))
    }

    /// The sides of `object` that `side` names, each compared with the scan;
    /// `seen` the ones the scan samples somewhere, both where it samples
    /// neither.
    fn scanned_sides(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        service: &PointCloudServiceHandle,
        surface: &Arc<BodySurface>,
    ) -> Result<Vec<Side>, PropertyResolutionError> {
        let name = call.name();
        let argument = call
            .argument("direction")
            .ok_or(PropertyResolutionError::InvalidRequest)?;
        let front = match call.choice("direction").and_then(BodyAxis::named) {
            Some(axis) => self.body_axis(name, axis, object)?.direction,
            None => self.direction(name, argument, object)?,
        }
        .components();
        let back = front.map(|part| -part);
        let (reach, spacing) = (length(call, "reach")?, length(call, "spacing")?);
        let measure = |direction: [f64; 3]| {
            ScanSideRequest::try_new(Arc::clone(surface), direction, reach, spacing)
                .and_then(|request| {
                    let side = service.measure_scanned_side(&request)?;
                    Ok((request, side))
                })
                .map_err(|error| Self::scan_refused(name, object, &error))
        };
        let choice = call.choice("side");
        let mut sides = match choice {
            Some("front") => vec![measure(front)?],
            Some("back") => vec![measure(back)?],
            Some("both" | "seen") => vec![measure(front)?, measure(back)?],
            _ => return Err(PropertyResolutionError::InvalidRequest),
        };
        if choice == Some("seen") && sides.iter().any(|(_, side)| side.share().0 > 0.0) {
            sides.retain(|(_, side)| side.share().0 > 0.0);
        }
        Ok(sides)
    }

    /// The least distance of `object`'s body to the scanned surface.
    fn scan_distance(
        call: &MeasuredCall,
        object: &ObjectId,
        service: &PointCloudServiceHandle,
        surface: Arc<BodySurface>,
    ) -> Result<Answer, PropertyResolutionError> {
        // Stated, it is the rule's claim about the surroundings; without it
        // nothing bounds the distance from below.
        let claim = "surroundings_spacing";
        let spacing = match call.argument(claim) {
            Some(_) => Some(length(call, claim)?),
            None => None,
        };
        let distance = ScanDistanceRequest::try_new(surface, length(call, "reach")?, spacing)
            .and_then(|request| service.measure_scanned_distance(&request))
            .map_err(|error| Self::scan_refused(DISTANCE, object, &error))?;
        Ok(Answer::Value(
            distance.lower_metres(),
            distance.upper_metres(),
            Some(QuantityDimension::Length),
            format!("{DISTANCE}:{object};{}", distance.locator()),
            false,
        ))
    }

    /// The refusal of a measurement against the scan.
    fn scan_refused(
        name: &str,
        object: &ObjectId,
        error: &PointCloudError,
    ) -> PropertyResolutionError {
        match error {
            PointCloudError::InvalidMeasurement => PropertyResolutionError::InvalidValue,
            other => Self::unavailable(name, object, &other.to_string()),
        }
    }
}

/// `share` in percent, to a tenth and rounded down, so less than the whole
/// never reads as it.
fn percent_down(share: f64) -> f64 {
    (share * 1000.0).floor() / 10.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_share_is_no_more_than_the_whole_and_no_claim_is_assumed() {
        let parse = super::super::parse;
        let side = "scan_deviation;direction=own_y;side=seen;reach=0.05;spacing=0.02";
        assert!(parse(side).is_ok());
        assert!(parse(&format!("{side};coverage=0.9")).is_ok());
        assert!(
            parse(&format!("{side};coverage=1.5"))
                .unwrap_err()
                .contains("no share")
        );
        for missing in [
            "scan_deviation;direction=own_y;side=seen;reach=0.05",
            "scan_deviation;direction=own_y;side=seen;spacing=0.02",
            "scan_deviation;direction=own_y;reach=0.05;spacing=0.02",
            "scan_deviation;side=seen;reach=0.05;spacing=0.02",
            "scan_distance",
            "scan_distance;reach=0.5;spacing=0.02",
        ] {
            assert!(parse(missing).is_err(), "{missing}");
        }
        assert!(parse("scan_distance;reach=0.5").is_ok());
        assert!(parse("scan_distance;reach=0.5;surroundings_spacing=0.02").is_ok());
    }
}
