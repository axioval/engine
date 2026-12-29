//! How far one surface lies above another at every place (#623).
//!
//! Where both fall, neither the difference of their heights nor the least
//! distance says how deep a pit is: it is deeper at one end than the other.
//! Over every point of plan both surfaces lie at, the distance is the vertical
//! one from the upper surface down to the nearest one beneath it.

use axioval_ir::{Evidence, ObjectId};

use crate::{ProximityError, SubjectSurface};

/// The vertical distances asked about.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalHeightRequest {
    pub subject: ObjectId,
    /// Which side of it: its uppermost faces, or its lowest.
    pub edge: SubjectSurface,
    /// The objects whose upward faces lie beneath it. With none, its own
    /// underside is measured to, from its top.
    pub surfaces: Vec<ObjectId>,
    /// The band the distance is held against, in metres; the upper bound may
    /// be infinite.
    pub band: (f64, f64),
}

/// The vertical distances over a plan area. Lengths and areas are bounds, in
/// metres and square metres.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalHeights {
    pub request: LocalHeightRequest,
    pub least: (f64, f64),
    pub greatest: (f64, f64),
    /// The plan area both surfaces lie at, and the part of it where the
    /// distance is within the band.
    pub area: (f64, f64),
    pub band_area: (f64, f64),
    /// The plan area of the subject nothing asked about lies beneath.
    pub uncovered_area: (f64, f64),
    pub least_at: [f64; 3],
    pub greatest_at: [f64; 3],
    /// How far either place may lie from the true one, in metres.
    pub within: f64,
    pub evidence: Evidence,
}

impl LocalHeights {
    /// Whether it answers `request` with bounds that are some.
    pub(crate) fn answers(&self, request: &LocalHeightRequest) -> Result<(), ProximityError> {
        let ordered = [
            self.least,
            self.greatest,
            self.area,
            self.band_area,
            self.uncovered_area,
        ]
        .into_iter()
        .all(|(low, high)| low.is_finite() && high.is_finite() && 0.0 <= low && low <= high);
        if self.request != *request || !ordered {
            return Err(ProximityError::InvalidMeasurement);
        }
        if self.evidence.locator.trim().is_empty() {
            return Err(ProximityError::EvidenceFidelityMismatch);
        }
        Ok(())
    }
}

crate::renamed::named! {
    struct LocalHeightRequest { subject, edge, surfaces, band }
    struct LocalHeights { request, least, greatest, area, band_area, uncovered_area, least_at, greatest_at, within, evidence }
}
