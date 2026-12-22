//! How far two bodies lie apart in space, as what they are (#542).
//!
//! A proximity service measures the distance between two bodies'
//! **surfaces**, and states beside it whether either lies inside the other
//! ([`Enclosure`]). Which of the two is the distance depends on the objects:
//!
//! - Two **solids**, one inside the other, share material: they are 0 m
//!   apart, however much material surrounds the inner one.
//! - Where either is a volume of air or drawn where nothing is built (a
//!   space, an opening, a virtual element), the surfaces' distance is the
//!   answer: how far a device is from the walls of its room.
//! - Where it is not known which, or not known whether one lies inside the
//!   other, both readings stand, and a check is decided only where they
//!   agree.
//!
//! Every reader of a `minimum_3d` distance goes through here, so none reads
//! the surfaces' distance of nested solids as room between them.

use axioval_engine::{
    BodyContainment, Enclosure, ObjectNature, ProjectedDistanceEvidence, RuleContext,
    TypeHierarchyServiceHandle,
};
use axioval_ir::ObjectId;

/// The distance two solids are apart when one lies inside the other.
const NONE: (f64, f64) = (0.0, 0.0);

/// A distance with the readings it may have.
#[derive(Clone, Debug)]
pub(crate) struct SolidDistance {
    /// The surfaces' distance.
    surfaces: (f64, f64),
    inside: Inside,
}

/// What an enclosing body makes of the surfaces' distance.
#[derive(Clone, Debug)]
enum Inside {
    /// Nothing: the surfaces' distance is the distance.
    No,
    /// The bodies share material: zero.
    Yes(BodyContainment),
    /// Either may be, for this reason.
    Open(String),
}

/// Whether an object is made of material, as its source's vocabulary says;
/// why that is not known.
fn is_solid(context: &RuleContext<'_>, object: &ObjectId) -> Result<bool, String> {
    let kind = crate::selection::object_by_id(context, object)
        .ok_or_else(|| "the object is not in the run".to_owned())?
        .kind();
    let hierarchy = context
        .services
        .get::<TypeHierarchyServiceHandle>()
        .ok_or_else(|| "no type hierarchy is registered".to_owned())?;
    match hierarchy.nature(&object.source, kind) {
        Ok(ObjectNature::Physical) => Ok(true),
        Ok(ObjectNature::Spatial | ObjectNature::Void | ObjectNature::Virtual) => Ok(false),
        // A group has the body of its members, whatever those are.
        Ok(ObjectNature::Abstract) => Err(message!("`{kind}` objects may be either", kind)),
        Err(error) => Err(error.to_string()),
    }
}

/// Whether both objects are made of material, or which one is not known to
/// be, and why.
fn both_solid(
    context: &RuleContext<'_>,
    subject: &ObjectId,
    counterpart: &ObjectId,
) -> Result<bool, (ObjectId, String)> {
    let mut unknown = None;
    for object in [subject, counterpart] {
        match is_solid(context, object) {
            Ok(true) => {}
            // Air on either side decides, whatever the other is.
            Ok(false) => return Ok(false),
            Err(why) => unknown = unknown.or_else(|| Some((object.clone(), why))),
        }
    }
    unknown.map_or(Ok(true), Err)
}

impl SolidDistance {
    /// The distance of two objects, read by what their source says they
    /// are. Their nature is asked only where it matters.
    pub(crate) fn between(context: &RuleContext<'_>, measured: &ProjectedDistanceEvidence) -> Self {
        Self::read(measured, || {
            both_solid(
                context,
                measured.request().subject(),
                measured.request().counterpart(),
            )
        })
    }

    /// The distance of two objects whose part in the check makes them
    /// solids: rails, members and what they rest on.
    pub(crate) fn of_solids(measured: &ProjectedDistanceEvidence) -> Self {
        Self::read(measured, || Ok(true))
    }

    fn read(
        measured: &ProjectedDistanceEvidence,
        solid: impl FnOnce() -> Result<bool, (ObjectId, String)>,
    ) -> Self {
        let surfaces = measured.interval_metres();
        let (subject, counterpart) = (
            measured.request().subject(),
            measured.request().counterpart(),
        );
        // Surfaces that may meet may be zero apart in either reading.
        let same = surfaces.0 <= 0.0;
        let inside = match measured.enclosure() {
            Enclosure::Outside => Inside::No,
            Enclosure::Undecided(_) if same => Inside::No,
            Enclosure::Inside(containment) => match solid() {
                Ok(true) => Inside::Yes(containment),
                Ok(false) => Inside::No,
                Err(_) if same => Inside::No,
                Err((object, why)) => {
                    let (inner, outer) = if containment.of_subject() {
                        (subject, counterpart)
                    } else {
                        (counterpart, subject)
                    };
                    let part = if containment.is_whole() {
                        ""
                    } else {
                        "a part of "
                    };
                    Inside::Open(message!(
                        "{part}{inner} lies inside {outer}, and whether {object} is a solid or a volume of air is not known: {why}",
                        part,
                        inner,
                        outer,
                        object,
                        why
                    ))
                }
            },
            Enclosure::Undecided(why) => match solid() {
                Ok(false) => Inside::No,
                Ok(true) | Err(_) => Inside::Open(message!(
                    "whether {subject} or {counterpart} lies inside the other is not known: {why}",
                    subject,
                    counterpart,
                    why
                )),
            },
        };
        Self { surfaces, inside }
    }

    /// A distance that is no distance in space, or has only one reading.
    pub(crate) fn plain(interval: (f64, f64)) -> Self {
        Self {
            surfaces: interval,
            inside: Inside::No,
        }
    }

    /// The least interval holding every reading.
    pub(crate) fn interval(&self) -> (f64, f64) {
        match self.inside {
            Inside::No => self.surfaces,
            Inside::Yes(_) => NONE,
            Inside::Open(_) => (0.0, self.surfaces.1),
        }
    }

    /// Whether `test` holds of every reading.
    pub(crate) fn surely(&self, test: impl Fn((f64, f64)) -> bool) -> bool {
        match self.inside {
            Inside::No => test(self.surfaces),
            Inside::Yes(_) => test(NONE),
            Inside::Open(_) => test(NONE) && test(self.surfaces),
        }
    }

    /// Whether `test` holds of some reading.
    pub(crate) fn possibly(&self, test: impl Fn((f64, f64)) -> bool) -> bool {
        !self.surely(|reading| !test(reading))
    }

    /// What a finding says of a body inside the other, after the distance:
    /// `it` is the counterpart, `the object` the subject.
    pub(crate) fn words(&self) -> String {
        let Inside::Yes(containment) = self.inside else {
            return String::new();
        };
        let words = match containment {
            BodyContainment::SubjectInsideCounterpart => "the object lies inside it",
            BodyContainment::CounterpartInsideSubject => "it lies inside the object",
            BodyContainment::SubjectPartInsideCounterpart => "a part of the object lies inside it",
            BodyContainment::CounterpartPartInsideSubject => "a part of it lies inside the object",
        };
        let (lower, upper) = self.surfaces;
        // Nothing but rounding reads as the point it is.
        let apart = if upper - lower <= 8.0 * f64::EPSILON * upper.max(1.0) {
            message!("{lower:.4} m", lower)
        } else {
            message!("{lower:.4} to {upper:.4} m", lower, upper)
        };
        message!("; {words}, their surfaces {apart} apart", words, apart)
    }

    /// Why two readings stand, if they do.
    pub(crate) fn open(&self) -> Option<&str> {
        match &self.inside {
            Inside::Open(why) => Some(why),
            Inside::No | Inside::Yes(_) => None,
        }
    }
}
