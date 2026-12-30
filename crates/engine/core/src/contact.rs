//! Source-neutral surface-contact evidence.
//!
//! ADR 0004: a service returns what was *measured*; a capability decides what
//! it means. This is the measurement half of the slab-contact decomposition.
//!
//! Two things deliberately do **not** cross this seam:
//!
//! - **No verdict state.** The source provider returned a four-state enum in
//!   which `IgnoredSmall` was a threshold decision and `Skipped` a scope
//!   decision. Both are policy. Scope belongs to the selector, and a small
//!   contact area is just a small measured number.
//! - **No rounding.** The source rounded the contact ratio to two decimals
//!   before the rule compared it, so a value could round *up* across the
//!   declared minimum and pass. Rounding is a presentation choice and cannot
//!   be allowed to change a verdict, so the measurement stays exact.
//!
//! A body whose coordinates themselves rounded, one placed far out, has no
//! exact contact. Its evidence is bounded instead (#523): every number an
//! interval sure to hold the true one, never a point presented as fact.

use std::sync::Arc;

use axioval_ir::{Evidence, ObjectId};

use crate::services::reviewable_exact_evidence;

/// Why a contact measurement could not be produced.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ContactError {
    /// Areas are negative, non-finite, or the contact exceeds the whole.
    #[error("contact areas must be finite, non-negative and contained")]
    InvalidAreas,
    /// The evidence backing the measurement was not exact and reviewable.
    #[error("contact evidence must be exact and reviewable")]
    InexactEvidence,
    /// The adapter cannot measure contact for this object.
    #[error("contact measurement is unavailable for the requested scope")]
    Unavailable,
    /// As [`Self::Unavailable`], with the cause: the object that has no
    /// measured body, or what refused the measurement.
    #[error("{}", message!("contact measurement is unavailable: {value}", value = _0))]
    Unmeasured(String),
    /// As [`Self::InexactEvidence`], with the cause: the object whose shape
    /// is known too loosely for its contact.
    #[error("{}", message!("contact evidence must be exact and reviewable: {value}", value = _0))]
    Approximate(String),
    /// The object's body has no direction the adapter can orient against.
    #[error("object body has no checkable orientation")]
    UncheckableOrientation,
    /// The measurement names an object the request did not offer as a
    /// candidate, so it answers a different question.
    #[error("contact evidence names an object that is not a requested candidate")]
    UnrequestedCandidate,
}

/// Which side of the subject the contacting surface must lie on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactSide {
    Above,
    Below,
}

/// Tolerances describing what counts as touching.
///
/// These are measurement inputs, not thresholds: they define contact, rather
/// than judging whether enough of it exists.
#[derive(Clone, Copy, Debug, PartialEq)]
// The shared unit suffix is the point: these are lengths and an area in fixed
// units, and naming the unit on each field is what stops a millimetre or a
// square metre being passed where metres are meant.
#[allow(clippy::struct_field_names)]
pub struct ContactTolerance {
    maximum_gap_metres: f64,
    maximum_intersection_metres: f64,
    minimum_polygon_area_square_metres: f64,
}

impl ContactTolerance {
    pub fn try_new(
        maximum_gap_metres: f64,
        maximum_intersection_metres: f64,
        minimum_polygon_area_square_metres: f64,
    ) -> Result<Self, ContactError> {
        let ok = |v: f64| v.is_finite() && v >= 0.0;
        if !ok(maximum_gap_metres)
            || !ok(maximum_intersection_metres)
            || !ok(minimum_polygon_area_square_metres)
        {
            return Err(ContactError::InvalidAreas);
        }
        Ok(Self {
            maximum_gap_metres,
            maximum_intersection_metres,
            minimum_polygon_area_square_metres,
        })
    }
    pub fn maximum_gap_metres(&self) -> f64 {
        self.maximum_gap_metres
    }
    pub fn maximum_intersection_metres(&self) -> f64 {
        self.maximum_intersection_metres
    }
    pub fn minimum_polygon_area_square_metres(&self) -> f64 {
        self.minimum_polygon_area_square_metres
    }
}

/// A request for the contact measurement of one object.
///
/// The request names the candidates the face may rest on. Which objects count
/// is the rule's scope decision, so an adapter measures exactly these and no
/// others: an object outside the list neither supports the face nor blocks
/// the measurement.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactRequest {
    subject: ObjectId,
    candidates: Vec<ObjectId>,
    side: ContactSide,
    tolerance: ContactTolerance,
}

impl ContactRequest {
    /// Candidates are sorted and deduplicated, and the subject is removed:
    /// a face never rests on itself.
    pub fn new(
        subject: ObjectId,
        mut candidates: Vec<ObjectId>,
        side: ContactSide,
        tolerance: ContactTolerance,
    ) -> Self {
        candidates.sort();
        candidates.dedup();
        candidates.retain(|candidate| *candidate != subject);
        Self {
            subject,
            candidates,
            side,
            tolerance,
        }
    }
    pub fn subject(&self) -> &ObjectId {
        &self.subject
    }
    /// The objects the face may rest on: sorted, deduplicated, subject excluded.
    pub fn candidates(&self) -> &[ObjectId] {
        &self.candidates
    }
    /// Whether `object` is one of the requested candidates.
    pub fn is_candidate(&self, object: &ObjectId) -> bool {
        self.candidates.binary_search(object).is_ok()
    }
    pub fn side(&self) -> ContactSide {
        self.side
    }
    pub fn tolerance(&self) -> ContactTolerance {
        self.tolerance
    }
}

/// How much of a subject's face is in contact, and with what.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactEvidence {
    request: ContactRequest,
    whole: (f64, f64),
    contact: (f64, f64),
    nearest: Option<(f64, f64)>,
    touching: Vec<ObjectId>,
    evidence: Evidence,
}

impl ContactEvidence {
    /// Rejects incoherent areas and unreviewable evidence, so an adapter
    /// cannot launder an estimate into the engine as fact.
    ///
    /// The whole is the area of the subject's side looking to the requested
    /// side, measured as the contact is, in plan: a body wholly supported has
    /// as much contact as whole. The area of its whole surface is not it
    /// (#565).
    pub fn try_new(
        request: ContactRequest,
        whole_area_square_metres: f64,
        contact_area_square_metres: f64,
        nearest_distance_metres: Option<f64>,
        touching: Vec<ObjectId>,
        evidence: Evidence,
    ) -> Result<Self, ContactError> {
        let point = |value: f64| (value, value);
        let measured = Self::try_bounded(
            request,
            point(whole_area_square_metres),
            point(contact_area_square_metres),
            nearest_distance_metres.map(point),
            touching,
            evidence,
        )?;
        if !measured.evidence.exact {
            return Err(ContactError::InexactEvidence);
        }
        Ok(measured)
    }

    /// As [`Self::try_new`], every number a `(lower, upper)` interval sure
    /// to hold the true one, for bodies whose own coordinates rounded.
    ///
    /// `touching` names the objects surely in contact; one that only may be
    /// adds to the upper contact area alone. Evidence stating itself exact
    /// must be reviewable and every interval a point.
    ///
    /// # Errors
    ///
    /// [`ContactError::InvalidAreas`] for an interval not finite, negative
    /// or reversed, a face without area, or more contact than face;
    /// [`ContactError::InexactEvidence`] for evidence that cites nothing or
    /// claims an interval exact; [`ContactError::UnrequestedCandidate`] for
    /// a touching object the request did not offer.
    pub fn try_bounded(
        request: ContactRequest,
        whole_area_square_metres: (f64, f64),
        contact_area_square_metres: (f64, f64),
        nearest_distance_metres: Option<(f64, f64)>,
        mut touching: Vec<ObjectId>,
        evidence: Evidence,
    ) -> Result<Self, ContactError> {
        let (whole, contact, nearest) = (
            whole_area_square_metres,
            contact_area_square_metres,
            nearest_distance_metres,
        );
        let valid = |(lower, upper): (f64, f64)| {
            lower.is_finite() && upper.is_finite() && 0.0 <= lower && lower <= upper
        };
        if !valid(whole)
            || !valid(contact)
            || whole.0 <= 0.0
            // A face cannot touch over more than its own area; if it appears
            // to, the measurement is wrong and must not reach a rule.
            || contact.1 > whole.1
            || nearest.is_some_and(|nearest| !valid(nearest))
        {
            return Err(ContactError::InvalidAreas);
        }
        #[allow(clippy::float_cmp)]
        let points = [Some(whole), Some(contact), nearest]
            .into_iter()
            .flatten()
            .all(|(lower, upper)| lower == upper);
        let reviewable = if evidence.exact {
            points && reviewable_exact_evidence(&evidence)
        } else {
            !evidence.locator.trim().is_empty()
        };
        if !reviewable {
            return Err(ContactError::InexactEvidence);
        }
        touching.sort();
        touching.dedup();
        // Only a requested candidate can support the face; anything else
        // answers a question the rule did not ask.
        if touching.iter().any(|object| !request.is_candidate(object)) {
            return Err(ContactError::UnrequestedCandidate);
        }
        Ok(Self {
            request,
            whole,
            contact,
            nearest,
            touching,
            evidence,
        })
    }

    pub fn request(&self) -> &ContactRequest {
        &self.request
    }
    /// The area the contact is a share of: that of the subject's side looking
    /// to the requested side, in plan, and so never its whole surface. Of
    /// bounded evidence the most it may be.
    pub fn whole_area_square_metres(&self) -> f64 {
        self.whole.1
    }
    /// The area in contact; of bounded evidence the least it surely is.
    pub fn contact_area_square_metres(&self) -> f64 {
        self.contact.0
    }
    /// Distance to the nearest candidate when nothing is touching; of
    /// bounded evidence the most it may be.
    pub fn nearest_distance_metres(&self) -> Option<f64> {
        self.nearest.map(|(_, upper)| upper)
    }
    /// The face's area as `(lower, upper)`, a point for exact evidence.
    pub fn whole_area_bounds(&self) -> (f64, f64) {
        self.whole
    }
    /// The area in contact as `(lower, upper)`.
    pub fn contact_area_bounds(&self) -> (f64, f64) {
        self.contact
    }
    /// The distance to the nearest candidate as `(lower, upper)`.
    pub fn nearest_distance_bounds(&self) -> Option<(f64, f64)> {
        self.nearest
    }
    /// The objects surely found in contact, sorted and deduplicated.
    pub fn touching(&self) -> &[ObjectId] {
        &self.touching
    }
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
    /// The objects found in contact and the evidence, given up rather than
    /// copied by a caller keeping them.
    pub fn into_touching_and_evidence(self) -> (Vec<ObjectId>, Evidence) {
        (self.touching, self.evidence)
    }

    /// Fraction of the face in contact, computed exactly; of bounded
    /// evidence the least it surely is.
    ///
    /// The divisor is validated positive in [`Self::try_new`], so this cannot
    /// divide by zero.
    pub fn contact_ratio(&self) -> f64 {
        self.contact.0 / self.whole.1
    }
}

/// Measures surface contact between model objects.
///
/// ADR 0004: every method returns a measurement. None returns a finding.
pub trait ContactService: Send + Sync + 'static {
    /// What the service measures from beside its requests, for a run that
    /// keeps measurements for the next revision of its model
    /// ([`crate::KeptMeasurements`], #409). None unless the service states
    /// it: it is then asked again in every run.
    // gate: reads
    fn content(&self) -> Option<&dyn crate::MeasuredContent> {
        None
    }
    /// How much of the subject's side looking to the requested side, its area
    /// in plan, is in contact with the candidates: where a candidate's side
    /// facing it lies no farther off than the maximum gap, measured
    /// vertically, and neither reaches farther into the other than the
    /// maximum intersection (#567). A spot over several candidates counts
    /// once.
    // gate: measures area, length, number
    fn measure_contact(&self, request: &ContactRequest) -> Result<ContactEvidence, ContactError>;
}

/// Registry handle for a [`ContactService`].
#[derive(Clone)]
pub struct ContactServiceHandle(Arc<dyn ContactService>);

impl ContactServiceHandle {
    pub fn new(service: Arc<dyn ContactService>) -> Self {
        Self(service)
    }
    pub fn measure_contact(
        &self,
        request: &ContactRequest,
    ) -> Result<ContactEvidence, ContactError> {
        crate::revision::kept(("contact", "contact"), self.0.content(), request, || {
            self.0.measure_contact(request)
        })
    }
}

crate::renamed::named! {
    enum ContactError { InvalidAreas, InexactEvidence, Unavailable, Unmeasured(value), Approximate(value), UncheckableOrientation, UnrequestedCandidate }
    struct ContactEvidence { request, whole, contact, nearest, touching, evidence }
    struct ContactRequest { subject, candidates, side, tolerance }
    struct ContactTolerance { maximum_gap_metres, maximum_intersection_metres, minimum_polygon_area_square_metres }
}

crate::renamed::nameless! {
    enum ContactSide { Above, Below }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axioval_ir::SourceId;

    fn id(local: &str) -> ObjectId {
        ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
    }
    fn request() -> ContactRequest {
        ContactRequest::new(
            id("wall"),
            vec![id("slab-b"), id("slab-a")],
            ContactSide::Above,
            ContactTolerance::try_new(0.01, 0.01, 0.001).unwrap(),
        )
    }
    fn evidence() -> Evidence {
        Evidence::exact(SourceId::new("cad", "m").unwrap(), "contact:wall")
    }

    /// Contact larger than the face is physically impossible; accepting it
    /// would let a ratio above 1.0 satisfy any minimum.
    #[test]
    fn contact_exceeding_the_whole_face_is_refused() {
        assert_eq!(
            ContactEvidence::try_new(request(), 10.0, 11.0, None, Vec::new(), evidence()),
            Err(ContactError::InvalidAreas)
        );
    }

    #[test]
    fn zero_or_non_finite_whole_area_is_refused() {
        for whole in [0.0, f64::NAN, f64::INFINITY, -1.0] {
            assert_eq!(
                ContactEvidence::try_new(request(), whole, 0.0, None, Vec::new(), evidence()),
                Err(ContactError::InvalidAreas)
            );
        }
    }

    /// The ratio is exact. Rounding it here would let a value below a declared
    /// minimum round up and silently pass.
    #[test]
    fn contact_ratio_is_exact_and_unrounded() {
        let measured =
            ContactEvidence::try_new(request(), 3.0, 1.0, None, Vec::new(), evidence()).unwrap();
        assert!((measured.contact_ratio() - 1.0 / 3.0).abs() < f64::EPSILON);
    }

    #[test]
    fn bounded_contact_is_never_claimed_exact() {
        let stated = |exact: bool| Evidence {
            exact,
            ..evidence()
        };
        let bounded = |whole, contact, exact| {
            ContactEvidence::try_bounded(
                request(),
                whole,
                contact,
                Some((0.0, 0.1)),
                Vec::new(),
                stated(exact),
            )
        };
        let measured = bounded((3.9, 4.0), (1.0, 1.1), false).unwrap();
        assert_eq!(measured.contact_area_bounds(), (1.0, 1.1));
        assert_eq!(measured.nearest_distance_bounds(), Some((0.0, 0.1)));
        assert!((measured.contact_ratio() - 0.25).abs() < f64::EPSILON);
        assert_eq!(
            bounded((3.9, 4.0), (1.0, 1.1), true),
            Err(ContactError::InexactEvidence)
        );
        for (whole, contact) in [
            ((4.0, 3.9), (1.0, 1.1)),
            ((3.9, 4.0), (1.0, 4.1)),
            ((3.9, 4.0), (-0.1, 1.0)),
        ] {
            assert_eq!(
                bounded(whole, contact, false),
                Err(ContactError::InvalidAreas)
            );
        }
        // A point is exact or refused through the exact constructor.
        assert_eq!(
            ContactEvidence::try_new(request(), 4.0, 1.0, None, Vec::new(), stated(false)),
            Err(ContactError::InexactEvidence)
        );
    }

    #[test]
    fn touching_objects_are_sorted_and_deduplicated() {
        let measured = ContactEvidence::try_new(
            request(),
            4.0,
            2.0,
            None,
            vec![id("slab-b"), id("slab-a"), id("slab-b")],
            evidence(),
        )
        .unwrap();
        assert_eq!(measured.touching(), &[id("slab-a"), id("slab-b")]);
    }

    #[test]
    fn candidates_are_sorted_deduplicated_and_exclude_the_subject() {
        let request = ContactRequest::new(
            id("wall"),
            vec![id("slab-b"), id("wall"), id("slab-a"), id("slab-b")],
            ContactSide::Above,
            ContactTolerance::try_new(0.01, 0.01, 0.001).unwrap(),
        );
        assert_eq!(request.candidates(), &[id("slab-a"), id("slab-b")]);
        assert!(!request.is_candidate(&id("wall")));
    }

    /// Evidence that the face rests on an object the rule did not offer, the
    /// subject included, answers a different question and must not reach it.
    #[test]
    fn touching_an_unrequested_object_is_refused() {
        for stray in ["slab-c", "wall"] {
            assert_eq!(
                ContactEvidence::try_new(request(), 4.0, 2.0, None, vec![id(stray)], evidence()),
                Err(ContactError::UnrequestedCandidate)
            );
        }
    }
}
