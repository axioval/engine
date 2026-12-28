//! How much of the region two objects share a third set of objects covers
//! (#625): the part of a lower workplace a higher one stands over and a net
//! has to cover, the junction of two walls the cladding has to run on behind.
//!
//! ADR 0004: this seam measures. How much may stay uncovered is a rule's
//! judgement, and which objects cover is its selection: a request names them,
//! and one asked twice, with those that surely cover and with all that may,
//! bounds a cover the selection leaves open.

use axioval_ir::{Evidence, ObjectId};

use crate::plan_area::PlanAreaError;

/// How two objects share a region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RegionMeeting {
    /// Their footprints overlap: the region is that part of plan, whatever
    /// lies between them in height.
    Plan,
    /// Two of their faces lie parallel and look at each other no farther
    /// apart than `gap` metres: the region is what the two faces share, seen
    /// square to them.
    Face {
        /// The greatest distance between the two faces, in metres.
        gap: f64,
    },
}

/// The region `object` shares with `others`, and what covers it.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionCoverRequest {
    object: ObjectId,
    others: Vec<ObjectId>,
    meeting: RegionMeeting,
    cover: Vec<ObjectId>,
    growth: f64,
    between: bool,
}

impl RegionCoverRequest {
    /// The request, its others and its cover sorted and without repeats. The
    /// object and the others never cover their own region: they are left out
    /// of the cover, as the object is out of the others.
    ///
    /// `between` counts only the part of a cover lying between the object
    /// and the other it shares the region with.
    ///
    /// # Errors
    ///
    /// A growth or a gap that is no length.
    pub fn try_new(
        object: ObjectId,
        others: &[ObjectId],
        meeting: RegionMeeting,
        cover: &[ObjectId],
        growth_metres: f64,
        between: bool,
    ) -> Result<Self, PlanAreaError> {
        let gap = match meeting {
            RegionMeeting::Plan => 0.0,
            RegionMeeting::Face { gap } => gap,
        };
        for length in [growth_metres, gap] {
            if !length.is_finite() || length < 0.0 {
                return Err(PlanAreaError::Unavailable(message!(
                    "a growth of {growth} m is not a non-negative length",
                    growth = length
                )));
            }
        }
        let sorted = |objects: &[ObjectId], out: &[ObjectId]| {
            let mut objects: Vec<ObjectId> = objects
                .iter()
                .filter(|id| **id != object && !out.contains(id))
                .cloned()
                .collect();
            objects.sort();
            objects.dedup();
            objects
        };
        let others = sorted(others, &[]);
        let cover = sorted(cover, &others);
        Ok(Self {
            object,
            others,
            meeting,
            cover,
            growth: growth_metres,
            between,
        })
    }

    /// The object whose region it is.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// The objects it shares the region with, sorted.
    #[must_use]
    pub fn others(&self) -> &[ObjectId] {
        &self.others
    }

    /// How they share it.
    #[must_use]
    pub fn meeting(&self) -> RegionMeeting {
        self.meeting
    }

    /// The objects covering it, sorted.
    #[must_use]
    pub fn cover(&self) -> &[ObjectId] {
        &self.cover
    }

    /// How far each cover grows in the plane of the region, in metres.
    #[must_use]
    pub fn growth_metres(&self) -> f64 {
        self.growth
    }

    /// Whether a cover counts only where it lies between the two.
    #[must_use]
    pub fn between(&self) -> bool {
        self.between
    }
}

/// The region of a [`RegionCoverRequest`] measured: its area and the parts of
/// it covered and not, each bounds in square metres.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionCover {
    object: ObjectId,
    region: (f64, f64),
    uncovered: (f64, f64),
    covered: (f64, f64),
    evidence: Evidence,
}

impl RegionCover {
    /// The areas of the region `object` shares, of its uncovered and of its
    /// covered part. The evidence is exact where every body is its shape: the
    /// bounds then hold only rounding, and what faces leave open.
    ///
    /// # Errors
    ///
    /// Bounds that are no areas, or a part surely larger than the region.
    pub fn try_new(
        object: ObjectId,
        region: (f64, f64),
        uncovered: (f64, f64),
        covered: (f64, f64),
        evidence: Evidence,
    ) -> Result<Self, PlanAreaError> {
        let area = |(low, high): (f64, f64)| {
            low.is_finite() && high.is_finite() && 0.0 <= low && low <= high
        };
        if !(area(region) && area(uncovered) && area(covered))
            || uncovered.0 > region.1
            || covered.0 > region.1
        {
            return Err(PlanAreaError::InvalidMeasurement);
        }
        if evidence.locator.trim().is_empty() {
            return Err(PlanAreaError::InexactEvidence);
        }
        Ok(Self {
            object,
            region,
            uncovered,
            covered,
            evidence,
        })
    }

    /// The object whose region it is.
    #[must_use]
    pub fn object(&self) -> &ObjectId {
        &self.object
    }

    /// Bounds of the region's area, in square metres; zero where the objects
    /// share none.
    #[must_use]
    pub fn region_square_metres(&self) -> (f64, f64) {
        self.region
    }

    /// Bounds of the area the cover leaves, in square metres.
    #[must_use]
    pub fn uncovered_square_metres(&self) -> (f64, f64) {
        self.uncovered
    }

    /// Bounds of the area covered, in square metres.
    #[must_use]
    pub fn covered_square_metres(&self) -> (f64, f64) {
        self.covered
    }

    /// Reviewable provenance of the measurement.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

crate::renamed::named! {
    struct RegionCover { object, region, uncovered, covered, evidence }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::SourceId;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }

    #[test]
    fn neither_side_of_a_region_covers_it() {
        let request = RegionCoverRequest::try_new(
            id("low"),
            &[id("high"), id("low"), id("high")],
            RegionMeeting::Plan,
            &[id("net"), id("low"), id("high"), id("net")],
            0.0,
            true,
        )
        .unwrap();
        assert_eq!(request.others(), [id("high")]);
        assert_eq!(request.cover(), [id("net")]);
        for (growth, gap) in [(-0.1, 0.0), (0.0, -0.1), (f64::NAN, 0.0)] {
            assert!(
                RegionCoverRequest::try_new(
                    id("low"),
                    &[id("high")],
                    RegionMeeting::Face { gap },
                    &[],
                    growth,
                    false
                )
                .is_err()
            );
        }
    }

    #[test]
    fn a_part_larger_than_its_region_is_refused() {
        let evidence = || Evidence::exact(SourceId::new("cad", "m").unwrap(), "region");
        let of = |uncovered| {
            RegionCover::try_new(id("low"), (3.0, 3.0), uncovered, (0.0, 1.0), evidence())
        };
        assert!(of((2.0, 3.0)).is_ok());
        for wrong in [(3.5, 4.0), (2.0, 1.0), (-1.0, 0.0), (0.0, f64::INFINITY)] {
            assert_eq!(of(wrong), Err(PlanAreaError::InvalidMeasurement));
        }
    }
}
