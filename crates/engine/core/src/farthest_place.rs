//! How far the farthest point of an object's plan lies from the nearest of
//! several others (#639): how deep a room is from its windows, from how far
//! away a sign has to be read.
//!
//! ADR 0004: this seam measures. How deep a room may be is a rule's judgement.
//!
//! Distances run in plan, straight, or round what blocks the way where blockers
//! are named; the way then ends at the place of the free plan nearest to the
//! source, and what is left to it counts straight on.

use axioval_ir::{Evidence, ObjectId};

use crate::plan_span::PlanSpanError;

/// The plan of one object, and what the distance from each of its points is
/// taken to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FarthestPlaceRequest {
    pub object: ObjectId,
    /// The nearest of these counts.
    pub sources: Vec<ObjectId>,
    /// Objects that may be such: the answer holds with and without them.
    pub possible_sources: Vec<ObjectId>,
    /// What the way leads round, at whatever height; straight on without any.
    pub blockers: Vec<ObjectId>,
}

impl FarthestPlaceRequest {
    /// The request with every list sorted and each object once.
    ///
    /// # Errors
    ///
    /// [`PlanSpanError::Unavailable`] without a source that surely is one.
    pub fn tidied(mut self) -> Result<Self, PlanSpanError> {
        for list in [
            &mut self.sources,
            &mut self.possible_sources,
            &mut self.blockers,
        ] {
            list.retain(|object| *object != self.object);
            list.sort();
            list.dedup();
        }
        if self.sources.is_empty() {
            return Err(PlanSpanError::Unavailable(message!(
                "nothing is surely selected to measure from"
            )));
        }
        let (sources, blockers) = (&self.sources, &self.blockers);
        self.possible_sources
            .retain(|object| !sources.contains(object));
        if let Some(both) = blockers.iter().find(|object| sources.contains(object)) {
            return Err(PlanSpanError::Unavailable(message!(
                "{both} is both measured from and in the way",
                both
            )));
        }
        Ok(self)
    }
}

/// The farthest place of a plan.
#[derive(Clone, Debug, PartialEq)]
pub struct FarthestPlace {
    pub request: FarthestPlaceRequest,
    /// Bounds on how far it lies from the nearest source, in metres.
    pub distance: (f64, f64),
    /// A place at least the lower bound away, in the frame the source is
    /// measured in.
    pub at: [f64; 2],
    pub evidence: Evidence,
}

impl FarthestPlace {
    /// Whether it answers `request`, with bounds that are some.
    pub(crate) fn answers(&self, request: &FarthestPlaceRequest) -> Result<(), PlanSpanError> {
        let (low, high) = self.distance;
        if self.request != *request
            || !(low >= 0.0 && low <= high && high.is_finite())
            || !self.at.iter().all(|value| value.is_finite())
        {
            return Err(PlanSpanError::InvalidMeasurement);
        }
        if self.evidence.locator.trim().is_empty() {
            return Err(PlanSpanError::InexactEvidence);
        }
        Ok(())
    }
}

crate::renamed::named! {
    struct FarthestPlaceRequest { object, sources, possible_sources, blockers }
    struct FarthestPlace { request, distance, at, evidence }
}
