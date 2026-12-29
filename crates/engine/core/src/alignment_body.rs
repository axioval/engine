//! A body's sections all along an alignment: its least and greatest width,
//! height, area and underside between two stations (#642).

use axioval_ir::{Evidence, ObjectId};

use crate::AlignmentError;

/// The sections of `object` across `alignment` over the stations `from` to
/// `to` (its start and end where not stated).
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentBodyRequest {
    pub alignment: ObjectId,
    pub object: ObjectId,
    pub from: Option<f64>,
    pub to: Option<f64>,
    /// How much of each end of a stretch is left out: a skew end narrows to
    /// nothing.
    pub inset: f64,
}

impl AlignmentBodyRequest {
    /// # Errors
    ///
    /// [`AlignmentError::InvalidMeasurement`] for stations not finite or out
    /// of order, and an inset below zero.
    pub(crate) fn sound(&self) -> Result<(), AlignmentError> {
        let finite = [self.from, self.to]
            .into_iter()
            .flatten()
            .all(f64::is_finite);
        let ordered = self.from.zip(self.to).is_none_or(|(from, to)| from <= to);
        if finite && ordered && self.inset.is_finite() && self.inset >= 0.0 {
            Ok(())
        } else {
            Err(AlignmentError::InvalidMeasurement)
        }
    }
}

/// A value that varies along the alignment, at its least and its greatest.
/// Every pair is `(least, greatest)`, in metres and square metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlongExtremes {
    pub least: (f64, f64),
    /// One station where it is the least.
    pub least_station: (f64, f64),
    pub greatest: (f64, f64),
    pub greatest_station: (f64, f64),
}

/// A stretch of the alignment every section of which meets the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyStretch {
    /// The stations it starts and ends at.
    pub start: (f64, f64),
    pub end: (f64, f64),
    /// From the body's one side to the other, level and square to the
    /// alignment.
    pub width: AlongExtremes,
    /// From its underside to its top.
    pub height: AlongExtremes,
    pub area: AlongExtremes,
    /// How high its underside lies above the alignment.
    pub underside: AlongExtremes,
}

/// A body along an alignment.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentBody {
    pub request: AlignmentBodyRequest,
    /// In the order they are met along the alignment; none where the body lies
    /// beside no part of it.
    pub stretches: Vec<BodyStretch>,
    pub evidence: Evidence,
}

impl AlignmentBody {
    /// Whether it answers `request` and is what it says.
    pub(crate) fn answers(&self, request: &AlignmentBodyRequest) -> bool {
        let ordered = |(low, high): (f64, f64)| low.is_finite() && high.is_finite() && low <= high;
        self.request == *request
            && !self.evidence.locator.trim().is_empty()
            && self.stretches.iter().all(|stretch| {
                ordered(stretch.start)
                    && ordered(stretch.end)
                    && [
                        stretch.width,
                        stretch.height,
                        stretch.area,
                        stretch.underside,
                    ]
                    .iter()
                    .all(|value| {
                        ordered(value.least)
                            && ordered(value.greatest)
                            && ordered(value.least_station)
                            && ordered(value.greatest_station)
                            && value.least.0 <= value.greatest.1
                    })
                    && [stretch.width, stretch.height, stretch.area]
                        .iter()
                        .all(|value| value.least.0 >= 0.0)
            })
    }
}
