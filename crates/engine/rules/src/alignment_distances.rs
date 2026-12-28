//! How far other objects lie ahead of or behind an object along an
//! alignment: the member list `alignment_distances` (#624).
//!
//! Each distance runs between the ends of the two bodies as the alignment
//! service reaches them ([`axioval_engine::AlignmentSpan`]), along the plan
//! curve and never between station labels, which a station equation makes
//! jump. An object that cannot be placed along the alignment may lie
//! anywhere: it is an undecided member naming why, never left out.

use std::collections::BTreeSet;
use std::sync::Arc;

use axioval_engine::{
    AlignmentError, AlignmentRequest, AlignmentServiceHandle, AlignmentSpan, MeasuredMember,
    MeasuredMemo, MeasuredProvider, Measurement, MemberFields, MemberValue, NotEvaluatedReason,
    PropertyResolutionError, RuleContext,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::measured_kinds::{every_object_of_kinds, interval, refused, selection_cow};
use crate::support::{Traversal, Unavailable};

/// Measures the clear distances along an alignment.
pub(crate) struct AlignmentDistanceMeasures;

const DISTANCES: &str = "alignment_distances";
const LENGTH: Option<QuantityDimension> = Some(QuantityDimension::Length);

/// The project's alignments of the kinds `call` names, read once per run.
fn alignments(
    context: &RuleContext<'_>,
    call: &MeasuredCall,
) -> Result<Arc<BTreeSet<ObjectId>>, Unavailable> {
    #[derive(Hash, PartialEq, Eq)]
    struct Kinds(String);
    let key = Kinds(format!("{:?}", call.argument("alignment")));
    MeasuredMemo::of(context.services, key, || {
        every_object_of_kinds(context, call, "alignment")
            .map(Arc::new)
            .map_err(crate::selection::property_error)
    })
}

/// The one alignment of `object`, chosen as `station` chooses it.
fn alignment(
    context: &RuleContext<'_>,
    call: &MeasuredCall,
    object: &ObjectId,
) -> Result<(ObjectId, Vec<Evidence>), Unavailable> {
    let all = alignments(context, call)?;
    let candidates = all.iter().filter(|candidate| *candidate != object);
    let (found, evidence) = if let Some(MeasuredArgument::Path(steps)) = call.argument("path") {
        let candidates: Vec<ObjectId> = candidates.cloned().collect();
        Traversal::path(steps)?.related_ids(context, object, &candidates)?
    } else {
        let own = candidates.filter(|candidate| candidate.source == object.source);
        (own.cloned().collect(), Vec::new())
    };
    let open = |why: String| (NotEvaluatedReason::IncompleteEvidence, why);
    match found.as_slice() {
        [only] => Ok((only.clone(), evidence)),
        [] => Err(open(message!(
            "no alignment of the stated kinds is selected for {object}",
            object
        ))),
        [first, second, ..] => Err(open(message!(
            "{candidates} alignments are selected ({first}, {second}, ...); name one with `path`",
            candidates = found.len(),
            first,
            second
        ))),
    }
}

/// How far `object` reaches along `alignment`, measured once per run.
fn span(
    context: &RuleContext<'_>,
    object: &ObjectId,
    alignment: &ObjectId,
) -> Result<Arc<AlignmentSpan>, Unavailable> {
    #[derive(Hash, PartialEq, Eq)]
    struct Key(ObjectId, ObjectId);
    let key = Key(object.clone(), alignment.clone());
    MeasuredMemo::of(context.services, key, || {
        let service = context
            .services
            .get::<AlignmentServiceHandle>()
            .ok_or_else(|| {
                (
                    NotEvaluatedReason::MissingService,
                    "no alignment service is registered".to_owned(),
                )
            })?;
        let request = AlignmentRequest::try_new(object.clone(), alignment.clone())
            .map_err(|error| (NotEvaluatedReason::InvalidDeclaration, error.to_string()))?;
        service
            .measure_alignment_span(&request)
            .map(Arc::new)
            .map_err(|error| {
                let reason = match error {
                    AlignmentError::InvalidMeasurement | AlignmentError::InexactEvidence => {
                        NotEvaluatedReason::InvalidEvidence
                    }
                    _ => NotEvaluatedReason::IncompleteEvidence,
                };
                (reason, error.to_string())
            })
    })
}

fn listed(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), Unavailable> {
    let (alignment, mut evidence) = alignment(context, call, object)?;
    let own = span(context, object, &alignment)?;
    evidence.push(own.evidence().clone());
    let to = selection_cow(context, call, "to")
        .map_err(crate::selection::property_error)?
        .ok_or_else(|| {
            (
                NotEvaluatedReason::InvalidDeclaration,
                "the other objects are named by `to`".to_owned(),
            )
        })?;
    let others = to
        .matched
        .iter()
        .map(|other| (other, true))
        .chain(to.undecided.iter().map(|other| (other, false)))
        .filter(|(other, _)| *other != object);
    let mut members = Vec::new();
    for (other, certain) in others {
        let named = MemberValue::Objects {
            objects: vec![other.clone()],
        };
        members.push(match span(context, other, &alignment) {
            Ok(its) => {
                let exact = own.evidence().exact && its.evidence().exact;
                let length = |value: (f64, f64), field: &str| {
                    let locator = axioval_ir::locator!(
                        "alignment_distances:{object}->{other}:{field}:{alignment}",
                        object,
                        field,
                        other = other.local_id,
                        alignment = alignment.local_id
                    );
                    MemberValue::Measured(interval(value, LENGTH, exact, locator))
                };
                MeasuredMember {
                    certain,
                    exact,
                    fields: MemberFields::from([
                        ("beside", length(own.beside(&its), "beside")),
                        ("distance", length(own.clear_to(&its), "distance")),
                        ("other", named),
                    ]),
                    evidence: vec![its.evidence().clone()],
                }
            }
            Err((_, why)) => {
                let undecided = || MemberValue::Undecided { why: why.clone() };
                MeasuredMember {
                    certain,
                    exact: false,
                    fields: MemberFields::from([
                        ("beside", undecided()),
                        ("distance", undecided()),
                        ("other", named),
                    ]),
                    evidence: Vec::new(),
                }
            }
        });
    }
    Ok((members, evidence))
}

impl MeasuredProvider for AlignmentDistanceMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[DISTANCES]
    }

    fn measure(
        &self,
        _: &MeasuredCall,
        _: &ObjectId,
        _: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        Err(PropertyResolutionError::InvalidRequest)
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        self.members_cited(call, object, context)
            .map(|(members, _)| members)
    }

    fn members_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        listed(call, object, context).map_err(refused(call.name(), object))
    }
}
