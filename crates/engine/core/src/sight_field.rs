//! The bodies in the sight fields where an alignment crosses another (#646).

use axioval_ir::{Evidence, ObjectId};

use crate::AlignmentError;

/// The sight fields from `alignment` over `other` wherever the two cross: the
/// eye stands `back` before the crossing, on either side the alignment comes
/// from, and looks over a stretch of the other of `reach` either way.
#[derive(Clone, Debug, PartialEq)]
pub struct SightFieldRequest {
    pub alignment: ObjectId,
    pub other: ObjectId,
    pub back: f64,
    pub reach: f64,
    /// The heights the field lies between, above the plane through the eye's
    /// place on the alignment and those looked at on the other.
    pub low: f64,
    pub high: f64,
    /// The bodies looked for, in order and each once.
    pub bodies: Vec<ObjectId>,
}

impl SightFieldRequest {
    /// # Errors
    ///
    /// [`AlignmentError::InvalidMeasurement`] for an alignment seen from
    /// itself, lengths not above zero, heights out of order and bodies not
    /// sorted.
    pub(crate) fn sound(&self) -> Result<(), AlignmentError> {
        let above = |value: f64| value.is_finite() && value > 0.0;
        if self.alignment != self.other
            && above(self.back)
            && above(self.reach)
            && self.low.is_finite()
            && above(self.high - self.low)
            && self.bodies.is_sorted_by(|a, b| a < b)
        {
            Ok(())
        } else {
            Err(AlignmentError::InvalidMeasurement)
        }
    }
}

/// A body that lies in a sight field, or may.
#[derive(Clone, Debug, PartialEq)]
pub struct SightFieldBody {
    pub object: ObjectId,
    pub certain: bool,
    /// How high above the field's lower side it reaches within it.
    pub above: (f64, f64),
}

/// The field from one eye.
#[derive(Clone, Debug, PartialEq)]
pub struct SightFieldView {
    /// Whether the two alignments surely cross there.
    pub certain: bool,
    /// The stations of the crossing and of the eye.
    pub crossing: (f64, f64),
    pub eye: (f64, f64),
    /// The bodies in it; the others surely stand clear.
    pub bodies: Vec<SightFieldBody>,
}

/// Every sight field from an alignment over another.
#[derive(Clone, Debug, PartialEq)]
pub struct SightField {
    pub request: SightFieldRequest,
    pub views: Vec<SightFieldView>,
    pub evidence: Evidence,
}

impl SightField {
    /// Whether it answers `request` and is what it says.
    pub(crate) fn answers(&self, request: &SightFieldRequest) -> bool {
        let ordered = |(low, high): (f64, f64)| low.is_finite() && high.is_finite() && low <= high;
        self.request == *request
            && !self.evidence.locator.trim().is_empty()
            && self.views.iter().all(|view| {
                ordered(view.crossing)
                    && ordered(view.eye)
                    && view.bodies.iter().all(|body| {
                        ordered(body.above) && request.bodies.binary_search(&body.object).is_ok()
                    })
            })
    }
}
