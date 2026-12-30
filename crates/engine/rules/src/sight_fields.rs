//! What stands in the sight field of a crossing (#646): the member list
//! `sight_field_bodies`.

use std::collections::BTreeSet;
use std::sync::Arc;

use axioval_engine::{
    MeasuredMember, MeasuredMemo, MeasuredProvider, Measurement, MemberFields, MemberValue,
    PropertyResolutionError, RuleContext, SightField, SightFieldRequest,
};
use axioval_ir::measured::MeasuredCall;
use axioval_ir::{ObjectId, QuantityDimension};

use crate::alignment_pieces::{metres, service, unavailable};
use crate::measured_kinds::{interval, objects_of_kinds, refused, selection};
use crate::selection::property_error;
use crate::support::{Unavailable, invalid};

/// Looks over sight fields.
pub(crate) struct SightFieldMeasures;

const LIST: &str = "sight_field_bodies";

/// The lengths of a field in the order they are stated: `back`, `reach`,
/// `low`, `high`.
type Lengths = [f64; 4];

fn looked(
    (alignment, other): (&ObjectId, ObjectId),
    [back, reach, low, high]: Lengths,
    bodies: Vec<ObjectId>,
    context: &RuleContext<'_>,
) -> Result<Arc<SightField>, Unavailable> {
    #[derive(Hash, PartialEq, Eq)]
    struct Looked([ObjectId; 2], [u64; 4], Vec<ObjectId>);
    let service = service(context)?;
    let key = Looked(
        [alignment.clone(), other.clone()],
        [back, reach, low, high].map(f64::to_bits),
        bodies.clone(),
    );
    MeasuredMemo::of(context.services, key, || {
        service
            .measure_sight_field(&SightFieldRequest {
                alignment: alignment.clone(),
                other,
                back,
                reach,
                low,
                high,
                bodies,
            })
            .map(Arc::new)
            .map_err(|error| unavailable(&error))
    })
}

fn members(
    call: &MeasuredCall,
    alignment: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let mut lengths: Lengths = [0.0; 4];
    for (length, key) in lengths.iter_mut().zip(["back", "reach", "low", "high"]) {
        *length = metres(call, key)
            .ok_or_else(|| invalid(message!("`{name}` is required", name = key)))?;
    }
    let picked = selection(context, call, "bodies", Some(alignment))
        .map_err(property_error)?
        .ok_or_else(|| invalid(message!("`{name}` is required", name = "bodies")))?;
    let others = objects_of_kinds(context, call, "with", alignment).map_err(property_error)?;
    let bodies: BTreeSet<ObjectId> = picked
        .matched
        .union(&picked.undecided)
        .filter(|body| *body != alignment && !others.contains(*body))
        .cloned()
        .collect();
    let mut found = Vec::new();
    for other in others {
        if lengths[3] <= lengths[2] {
            return Err(invalid("`high` lies not above `low`"));
        }
        let field = looked(
            (alignment, other.clone()),
            lengths,
            bodies.iter().cloned().collect(),
            context,
        )?;
        let exact = field.evidence.exact;
        for view in &field.views {
            for body in &view.bodies {
                let told = |field: &str, bounds| {
                    MemberValue::Measured(interval(
                        bounds,
                        Some(QuantityDimension::Length),
                        exact,
                        format!(
                            "{LIST}:{alignment}->{other}@{:.3}:{}:{field}",
                            view.eye.0, body.object
                        ),
                    ))
                };
                let objects = |object: &ObjectId| MemberValue::Objects {
                    objects: vec![object.clone()],
                };
                found.push(MeasuredMember {
                    certain: view.certain && body.certain && picked.matched.contains(&body.object),
                    exact,
                    fields: MemberFields::from([
                        ("body", objects(&body.object)),
                        ("along", objects(&other)),
                        ("station", told("station", view.crossing)),
                        ("eye_station", told("eye_station", view.eye)),
                        ("above", told("above", body.above)),
                    ]),
                    evidence: vec![field.evidence.clone()],
                });
            }
        }
    }
    Ok(found)
}

impl MeasuredProvider for SightFieldMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[LIST]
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
        members(call, object, context).map_err(refused(LIST, object))
    }
}
