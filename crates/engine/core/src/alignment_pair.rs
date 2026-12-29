//! Where two alignments cross, and how far apart they run (#653).

use axioval_ir::{Evidence, ObjectId};

use crate::AlignmentError;

/// The crossings and the spacing of `alignment` and `other`, seen from
/// `alignment` over the stations `from` to `to` (its start and end where not
/// stated).
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentPairRequest {
    pub alignment: ObjectId,
    pub other: ObjectId,
    pub from: Option<f64>,
    pub to: Option<f64>,
}

impl AlignmentPairRequest {
    /// # Errors
    ///
    /// [`AlignmentError::InvalidMeasurement`] for an alignment beside itself
    /// and stations not finite or out of order.
    pub(crate) fn sound(&self) -> Result<(), AlignmentError> {
        let finite = [self.from, self.to]
            .into_iter()
            .flatten()
            .all(f64::is_finite);
        let ordered = self.from.zip(self.to).is_none_or(|(from, to)| from <= to);
        if finite && ordered && self.alignment != self.other {
            Ok(())
        } else {
            Err(AlignmentError::InvalidMeasurement)
        }
    }
}

/// A place where one alignment crosses another in plan. Every pair is
/// `(least, greatest)`, in metres and radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlignmentCrossing {
    /// Whether the two surely cross there, not only come within rounding of
    /// it, or run along one another.
    pub certain: bool,
    /// The station of the alignment asked about.
    pub station: (f64, f64),
    /// The station of the other.
    pub other_station: (f64, f64),
    /// The acute angle between them.
    pub angle: (f64, f64),
    /// How much higher the other lies.
    pub height: (f64, f64),
    /// Where they cross, and how far from there the true place may lie.
    pub at: [f64; 2],
    pub within: f64,
}

/// A distance between the two and the station it is reached at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlignmentGap {
    /// From a place of the alignment to the nearest of the other in plan.
    pub distance: (f64, f64),
    /// One station of the alignment where it is so.
    pub station: (f64, f64),
}

/// How two alignments lie to one another in plan.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentPair {
    pub request: AlignmentPairRequest,
    /// In the order they are met along the alignment.
    pub crossings: Vec<AlignmentCrossing>,
    pub least: AlignmentGap,
    pub greatest: AlignmentGap,
    pub evidence: Evidence,
}

impl AlignmentPair {
    /// Whether it answers `request` and is what it says.
    pub(crate) fn answers(&self, request: &AlignmentPairRequest) -> bool {
        let ordered = |(low, high): (f64, f64)| low.is_finite() && high.is_finite() && low <= high;
        self.request == *request
            && !self.evidence.locator.trim().is_empty()
            && [self.least, self.greatest]
                .iter()
                .all(|gap| ordered(gap.distance) && gap.distance.0 >= 0.0 && ordered(gap.station))
            && self.least.distance.0 <= self.greatest.distance.1
            && self.crossings.iter().all(|crossing| {
                [
                    crossing.station,
                    crossing.other_station,
                    crossing.angle,
                    crossing.height,
                ]
                .into_iter()
                .all(ordered)
                    && crossing.at.iter().all(|at| at.is_finite())
                    && crossing.within >= 0.0
            })
    }
}
