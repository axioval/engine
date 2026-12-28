//! How far an object's body reaches along an alignment ([`AlignmentSpan`],
//! #624): the least and the greatest plan distance any point of it has its
//! foot at, and the least and the greatest station.
//!
//! ADR 0004: this seam measures. Whether a protecting vehicle stands far
//! enough ahead of a work area is a rule's judgement over two spans.
//!
//! A point's foot is that of a position ([`crate::alignment`]): the nearest
//! place of the plan curve, whose perpendicular meets the point. A body of
//! which a point lies before the start or beyond the end has no span, since
//! that point has no station; it is refused, never cut off at the end.
//!
//! The distance between two bodies is taken between plan distances, never
//! between stations: a station equation makes labels jump, not the road.

use axioval_ir::Evidence;

use crate::alignment::{AlignmentError, AlignmentInterval, AlignmentRequest};

/// An object's body along an alignment, with evidence.
#[derive(Clone, Debug, PartialEq)]
pub struct AlignmentSpan {
    request: AlignmentRequest,
    distances: [AlignmentInterval; 2],
    stations: [AlignmentInterval; 2],
    evidence: Evidence,
}

impl AlignmentSpan {
    /// The span answering `request`: the least and the greatest plan
    /// distance of the body, and the least and the greatest station.
    ///
    /// # Errors
    ///
    /// A negative distance, a least above its greatest, or evidence that is
    /// not exact exactly when every interval is a point.
    pub fn try_new(
        request: AlignmentRequest,
        distances: [AlignmentInterval; 2],
        stations: [AlignmentInterval; 2],
        evidence: Evidence,
    ) -> Result<Self, AlignmentError> {
        let reversed = |[least, greatest]: [AlignmentInterval; 2]| {
            least.lower() > greatest.lower() || least.upper() > greatest.upper()
        };
        if distances[0].lower() < 0.0 || reversed(distances) || reversed(stations) {
            return Err(AlignmentError::InvalidMeasurement);
        }
        let exact = distances
            .iter()
            .chain(&stations)
            .all(AlignmentInterval::is_exact);
        if evidence.exact != exact || evidence.locator.trim().is_empty() {
            return Err(AlignmentError::InexactEvidence);
        }
        Ok(Self {
            request,
            distances,
            stations,
            evidence,
        })
    }

    /// The request answered.
    #[must_use]
    pub fn request(&self) -> &AlignmentRequest {
        &self.request
    }

    /// The least and the greatest plan distance from the alignment's start,
    /// in metres.
    #[must_use]
    pub fn distances(&self) -> [AlignmentInterval; 2] {
        self.distances
    }

    /// The least and the greatest station, in metres.
    #[must_use]
    pub fn stations(&self) -> [AlignmentInterval; 2] {
        self.stations
    }

    /// Reviewable provenance of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }

    /// The clear distance along the alignment from this body to `other`:
    /// positive where the other lies ahead, in the direction of travel,
    /// negative where it lies behind, zero where they lie side by side over
    /// some stretch. Rounded outward.
    #[must_use]
    pub fn clear_to(&self, other: &Self) -> (f64, f64) {
        let [from, to] = self.distances;
        let [its_from, its_to] = other.distances;
        let gap = |near: AlignmentInterval, far: AlignmentInterval| {
            (
                (far.lower() - near.upper()).next_down().max(0.0),
                (far.upper() - near.lower()).next_up().max(0.0),
            )
        };
        // Ahead of this body's far end, or behind its near one; never both.
        let (ahead, behind) = (gap(to, its_from), gap(its_to, from));
        (ahead.0 - behind.1, ahead.1 - behind.0)
    }

    /// How long the stretch is that both bodies lie beside; zero where one
    /// lies wholly ahead of the other. Rounded outward.
    #[must_use]
    pub fn beside(&self, other: &Self) -> (f64, f64) {
        let [from, to] = self.distances;
        let [its_from, its_to] = other.distances;
        let least = to.lower().min(its_to.lower()) - from.upper().max(its_from.upper());
        let most = to.upper().min(its_to.upper()) - from.lower().max(its_from.lower());
        (least.next_down().max(0.0), most.next_up().max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::{ObjectId, SourceId};

    fn span(least: f64, greatest: f64, off: f64) -> AlignmentSpan {
        let source = SourceId::new("test", "model").unwrap();
        let id = |local: &str| ObjectId::new(source.clone(), local).unwrap();
        let around = |at: f64| AlignmentInterval::try_new(at - off, at + off).unwrap();
        let ends = [around(least), around(greatest)];
        let mut evidence = Evidence::exact(source.clone(), "span");
        evidence.exact = off == 0.0;
        AlignmentSpan::try_new(
            AlignmentRequest::try_new(id("body"), id("axis")).unwrap(),
            ends,
            ends,
            evidence,
        )
        .unwrap()
    }

    fn holds((low, high): (f64, f64), value: f64, width: f64) {
        assert!(
            low <= value && value <= high && high - low <= width,
            "[{low}, {high}] must hold {value} within {width}"
        );
    }

    #[test]
    fn the_clear_distance_is_signed_by_the_direction_of_travel() {
        let (area, vehicle) = (span(100.0, 130.0, 0.01), span(17.0, 25.0, 0.01));
        holds(vehicle.clear_to(&area), 75.0, 0.05);
        holds(area.clear_to(&vehicle), -75.0, 0.05);
        holds(vehicle.beside(&area), 0.0, 1e-9);
        // Side by side, whichever way it is asked.
        let long = span(20.0, 110.0, 0.01);
        for (one, other, beside) in [(&long, &area, 10.0), (&vehicle, &long, 5.0)] {
            holds(one.clear_to(other), 0.0, 1e-9);
            holds(other.clear_to(one), 0.0, 1e-9);
            holds(one.beside(other), beside, 0.05);
        }
        // End to end: neither ahead nor behind but for what is not known.
        let next = span(130.0, 140.0, 0.01);
        let (low, high) = area.clear_to(&next);
        assert!((0.0..=1e-12).contains(&low) && high > 0.0 && high < 0.05);
    }

    #[test]
    fn a_reversed_span_is_refused() {
        let one = span(1.0, 2.0, 0.0);
        let [least, greatest] = one.distances();
        assert_eq!(
            AlignmentSpan::try_new(
                one.request().clone(),
                [greatest, least],
                one.stations(),
                one.evidence().clone()
            ),
            Err(AlignmentError::InvalidMeasurement)
        );
        assert_eq!(
            AlignmentSpan::try_new(
                one.request().clone(),
                one.distances(),
                [greatest, least],
                one.evidence().clone()
            ),
            Err(AlignmentError::InvalidMeasurement)
        );
    }
}
