//! Shared set-up for capabilities that check subjects against counterparts.
//!
//! Both groups are selected, every selected object's extent is requested, and
//! the engine's broad phase proposes the pairs worth measuring. An object whose
//! extent cannot be read is reported, never silently dropped: a clash against
//! it would otherwise be indistinguishable from no clash.
//!
//! A pair whose bodies share material (a whole measured through its parts
//! and one of its own parts, [`axioval_engine::ProximityServiceHandle::shares_body`])
//! is left out of the broad phase's pairs: it is one body, not two.

use std::collections::{BTreeMap, BTreeSet};

use axioval_engine::{
    Bounds3, CandidatePair, CapabilityEvaluation, CompiledRule, GeometryFidelity,
    NotEvaluatedReason, ObjectBounds, ProximityError, ProximityProjection, ProximityServiceHandle,
    RuleContext, projected_candidate_pairs,
};
use axioval_ir::contract::{ParameterValue, Selector};
use axioval_ir::{Object, ObjectId, Severity};

use crate::selection::select_objects;

/// Not-evaluated outcomes, deduplicated: one object may be selected by both
/// groups and fail the same way twice.
#[derive(Default)]
pub(crate) struct Unevaluated(BTreeSet<(ObjectId, NotEvaluatedReason, String)>);

impl Unevaluated {
    pub(crate) fn push(&mut self, object: ObjectId, reason: NotEvaluatedReason, message: String) {
        self.0.insert((object, reason, message));
    }
    /// Each outcome, by object, reason and message.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &(ObjectId, NotEvaluatedReason, String)> {
        self.0.iter()
    }
    #[cfg(feature = "parity-reference")]
    pub(crate) fn drain_into(self, evaluation: &mut CapabilityEvaluation) {
        for (object, reason, message) in self.0 {
            evaluation.push_object_not_evaluated(object, reason, message);
        }
    }
}

/// Pairs ready for narrow-phase measurement.
pub(crate) struct Prepared<'a> {
    pub(crate) service: &'a ProximityServiceHandle,
    pub(crate) subjects: Vec<ObjectId>,
    /// Selected subjects whose extent could not be read.
    pub(crate) unmeasurable_subjects: BTreeSet<ObjectId>,
    /// Counterparts with a readable extent, in identity order.
    pub(crate) counterparts: BTreeSet<ObjectId>,
    /// Selected counterparts whose extent could not be read.
    pub(crate) unmeasurable_counterparts: BTreeSet<ObjectId>,
    /// Of those, the ones a certified box places, with the subjects whose
    /// boxes it may come within the margin of; the rest may be anywhere.
    pub(crate) placed: BTreeMap<ObjectId, BTreeSet<ObjectId>>,
    pub(crate) pairs: Vec<CandidatePair>,
    pub(crate) unevaluated: Unevaluated,
}

/// Whether a pairwise rule measures voids: an object occupying no material
/// whose void the host measured (an opening) as the solid of that void
/// ([`ProximityServiceHandle::measuring_voids`]).
///
/// Distance and containment name their subjects and counterparts in their
/// own right, so a selected opening is measured as its void: how far a
/// duct passes from it, whether a duct lies within it. A clash, a support
/// or a contact is about material, so an opening stays what it is there,
/// an object occupying none, refused as [`ProximityError::NoBody`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Voids {
    /// Voids are no bodies: material only.
    Refused,
    /// Voids are measured as the solids of space they keep free.
    Measured,
}

/// The proximity service a rule measuring `voids` asks, if registered.
pub(crate) fn proximity<'a>(
    context: &RuleContext<'a>,
    voids: Voids,
) -> Option<&'a ProximityServiceHandle> {
    let service = context.services.get::<ProximityServiceHandle>()?;
    Some(match voids {
        Voids::Refused => service,
        Voids::Measured => service.measuring_voids(),
    })
}

pub(crate) fn severity(rule: &CompiledRule) -> Severity {
    match rule.severity {
        axioval_ir::contract::Severity::Error => Severity::Error,
        axioval_ir::contract::Severity::Warning => Severity::Warning,
        axioval_ir::contract::Severity::Info => Severity::Info,
    }
}

pub(crate) fn counterpart_selector(rule: &CompiledRule) -> Option<&Selector> {
    match rule.parameters.get("counterparts")? {
        ParameterValue::Selector { value } => Some(value),
        _ => None,
    }
}

pub(crate) fn reason(error: &ProximityError) -> NotEvaluatedReason {
    match error {
        ProximityError::Unavailable
        | ProximityError::Unmeasured(_)
        | ProximityError::NoBody
        | ProximityError::Refused(_) => NotEvaluatedReason::IncompleteEvidence,
        ProximityError::UnsupportedProjection => NotEvaluatedReason::BackendUnavailable,
        ProximityError::OverBudget { .. } => NotEvaluatedReason::ResourceLimit,
        ProximityError::InvalidMeasurement
        | ProximityError::EvidenceFidelityMismatch
        | ProximityError::SameObject => NotEvaluatedReason::InvalidEvidence,
    }
}

/// Refuses every selected subject because the declaration is unusable.
#[cfg(feature = "parity-reference")]
pub(crate) fn refuse_declaration(
    context: &RuleContext<'_>,
    rule: &CompiledRule,
    message: &str,
) -> CapabilityEvaluation {
    let (subjects, evaluation) = select_objects(context, &rule.selector);
    refuse_all(
        &subjects,
        evaluation,
        &NotEvaluatedReason::InvalidDeclaration,
        message,
    )
}

/// Marks every subject not evaluated for one rule-wide reason.
pub(crate) fn refuse_all(
    subjects: &[&Object],
    mut evaluation: CapabilityEvaluation,
    reason: &NotEvaluatedReason,
    message: &str,
) -> CapabilityEvaluation {
    for object in subjects {
        evaluation.push_object_not_evaluated(object.id.clone(), reason.clone(), message);
    }
    evaluation
}

/// Selects both groups and runs the broad phase within `margin_metres` in
/// `projection`, measuring voids as `voids` says.
///
/// Returns the evaluation early, with every subject refused, when the
/// declaration or the service is unusable.
pub(crate) fn prepare<'a>(
    context: &RuleContext<'a>,
    rule: &CompiledRule,
    margin_metres: Option<f64>,
    (projection, voids): (ProximityProjection, Voids),
) -> Result<Prepared<'a>, CapabilityEvaluation> {
    let (subjects, evaluation) = select_objects(context, &rule.selector);
    let (Some(selector), Some(margin)) = (counterpart_selector(rule), margin_metres) else {
        return Err(refuse_all(
            &subjects,
            evaluation,
            &NotEvaluatedReason::InvalidDeclaration,
            "pairwise declaration is missing or not physically realisable",
        ));
    };
    if context.services.get::<ProximityServiceHandle>().is_none() {
        return Err(refuse_all(
            &subjects,
            evaluation,
            &NotEvaluatedReason::MissingService,
            "proximity service is not registered",
        ));
    }
    let (counterparts, counterpart_selection) = select_objects(context, selector);
    let mut unevaluated = Unevaluated::default();
    for outcome in evaluation
        .not_evaluated_outcomes()
        .iter()
        .chain(counterpart_selection.not_evaluated_outcomes())
    {
        if let Some(object) = outcome.object_id() {
            unevaluated.push(
                object.clone(),
                outcome.reason().clone(),
                outcome.message().to_owned(),
            );
        }
    }
    prepare_among(
        context,
        (&subjects, &counterparts),
        unevaluated,
        (margin, projection, voids),
    )
    .map_err(|(reason, message)| refuse_all(&subjects, evaluation, &reason, &message))
}

/// Reads the extent of every object of both groups, already selected
/// (`unevaluated` the objects their selections left undecided), and runs
/// the broad phase within `margin` in `projection`, measuring voids as
/// `voids` says; why every subject is refused, when the service is
/// unusable.
pub(crate) fn prepare_among<'a>(
    context: &RuleContext<'a>,
    (subjects, counterparts): (&[&Object], &[&Object]),
    mut unevaluated: Unevaluated,
    (margin, projection, voids): (f64, ProximityProjection, Voids),
) -> Result<Prepared<'a>, (NotEvaluatedReason, String)> {
    let Some(service) = proximity(context, voids) else {
        return Err((
            NotEvaluatedReason::MissingService,
            "proximity service is not registered".to_owned(),
        ));
    };
    let mut bounds: BTreeMap<&ObjectId, ObjectBounds> = BTreeMap::new();
    let mut unmeasurable = BTreeSet::new();
    for object in subjects.iter().chain(counterparts) {
        if bounds.contains_key(&object.id) || unmeasurable.contains(&object.id) {
            continue;
        }
        // A plan distance needs no height, which a body from a source with
        // another height reference lacks (#192).
        let extent = if projection == ProximityProjection::Horizontal {
            service.bounds_in_plan(&object.id)
        } else {
            service.bounds(&object.id)
        };
        match extent {
            Ok(extent) if extent.object() == &object.id => {
                bounds.insert(&object.id, extent);
            }
            outcome => {
                let (reason, message) = match outcome {
                    Err(error) => (reason(&error), error.to_string()),
                    // An extent naming another object answers a different question.
                    Ok(_) => (
                        NotEvaluatedReason::InvalidEvidence,
                        "proximity bounds name a different object".to_owned(),
                    ),
                };
                unevaluated.push(
                    object.id.clone(),
                    reason,
                    message!(
                        "{message}; pairs involving this object were not checked",
                        message
                    ),
                );
                unmeasurable.insert(object.id.clone());
            }
        }
    }

    // A pair within the rounding of the margin is at it, so it is judged.
    let margin = margin + crate::limits::SEARCH;
    let placed = placed(
        service,
        subjects
            .iter()
            .filter_map(|object| bounds.get(&object.id))
            .collect(),
        counterparts
            .iter()
            .map(|object| &object.id)
            .filter(|object| unmeasurable.contains(*object))
            .collect(),
        (margin, projection),
    );
    let group = |objects: &[&Object]| -> Vec<ObjectBounds> {
        objects
            .iter()
            .filter_map(|object| bounds.get(&object.id).cloned())
            .collect()
    };
    let pairs =
        match projected_candidate_pairs(&group(subjects), &group(counterparts), projection, margin)
        {
            // A whole measured through its parts and one of those parts are one
            // piece of material, never a pair: leaving them in would report the
            // whole clashing with, containing or touching itself.
            Ok(mut pairs) => {
                pairs.retain(|pair| !service.shares_body(pair.subject(), pair.counterpart()));
                pairs
            }
            Err(error) => {
                return Err((NotEvaluatedReason::InvalidEvidence, error.to_string()));
            }
        };
    Ok(Prepared {
        service,
        subjects: subjects
            .iter()
            .filter(|object| bounds.contains_key(&object.id))
            .map(|object| object.id.clone())
            .collect(),
        unmeasurable_subjects: subjects
            .iter()
            .filter(|object| unmeasurable.contains(&object.id))
            .map(|object| object.id.clone())
            .collect(),
        counterparts: counterparts
            .iter()
            .filter(|object| bounds.contains_key(&object.id))
            .map(|object| object.id.clone())
            .collect(),
        unmeasurable_counterparts: counterparts
            .iter()
            .filter(|object| unmeasurable.contains(&object.id))
            .map(|object| object.id.clone())
            .collect(),
        placed,
        pairs,
        unevaluated,
    })
}

/// Which of `subjects` each of the `unmeasured` counterparts may come within
/// `margin` of, for those the service places in certified boxes (#569): the
/// broad phase over its boxes, as over a measured body's. The body lies in
/// their union, so it is farther than the margin from every other subject. A
/// counterpart without a box, or a search that fails, is left out: it may be
/// anywhere.
fn placed(
    service: &ProximityServiceHandle,
    subjects: Vec<&ObjectBounds>,
    unmeasured: BTreeSet<&ObjectId>,
    (margin, projection): (f64, ProximityProjection),
) -> BTreeMap<ObjectId, BTreeSet<ObjectId>> {
    let mut by_id: BTreeMap<&ObjectId, ObjectBounds> = BTreeMap::new();
    for subject in subjects {
        by_id.insert(subject.object(), subject.clone());
    }
    let subjects: Vec<ObjectBounds> = by_id.into_values().collect();
    let mut placed = BTreeMap::new();
    for counterpart in unmeasured {
        let Ok(boxes) = service.enclosing_boxes(counterpart) else {
            continue;
        };
        let near = |bounds: Bounds3| {
            let bounds =
                ObjectBounds::try_new(counterpart.clone(), bounds, GeometryFidelity::Exact);
            projected_candidate_pairs(&subjects, &[bounds.ok()?], projection, margin).ok()
        };
        let reached: Option<Vec<_>> = boxes.into_iter().map(near).collect();
        if let Some(reached) = reached {
            let subjects = reached.into_iter().flatten();
            placed.insert(
                counterpart.clone(),
                subjects.map(|pair| pair.subject().clone()).collect(),
            );
        }
    }
    placed
}

/// Human-readable suffix for measurements on tessellated geometry.
pub(crate) fn fidelity_note(fidelity: GeometryFidelity) -> String {
    if fidelity.is_exact() {
        String::new()
    } else {
        message!(
            " (approximate: tessellated geometry, true surfaces within {deviation_metres:.4} m)",
            deviation_metres = fidelity.deviation_metres()
        )
    }
}
