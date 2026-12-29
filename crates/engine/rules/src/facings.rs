//! How far apart two bodies stand where they face each other (#649): the member
//! list `facing_gaps`.

use axioval_engine::{
    FacingPart, MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue,
    PropertyResolutionError, ProximityServiceHandle, RuleContext, facing,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{ObjectId, QuantityDimension};

use crate::measured_kinds::{interval, refused, selection};
use crate::member_ends::{Faces, faces, incomplete, missing};
use crate::places::{POINT, Place};
use crate::support::{Unavailable, invalid, local_origin};

/// Measures the gaps between facing faces.
pub(crate) struct FacingMeasures;

const LIST: &str = "facing_gaps";

fn length(call: &MeasuredCall, key: &str) -> f64 {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value)) => *value,
        _ => 0.0,
    }
}

/// A body's faces, all of them round a volume.
pub(crate) fn closed(
    proximity: &ProximityServiceHandle,
    object: &ObjectId,
) -> Result<Faces, Unavailable> {
    let read = faces(proximity, object)?;
    proximity
        .measure_body_volume(object)
        .map_err(|error| incomplete(message!("{object}: {why}", object, why = error)))?;
    Ok(read)
}

/// One part of the object's faces as a member, both bodies known within
/// `deviation` together.
fn member(
    (object, other): (&ObjectId, &ObjectId),
    (index, part): (usize, &FacingPart),
    deviation: f64,
    context: &RuleContext<'_>,
) -> MemberFields {
    let exact = deviation <= 0.0;
    let at = |field: &str| format!("{LIST}:{object}->{other}#{}:{field}", index + 1);
    let told = |field: &str, value: f64, off: f64, dimension| {
        MemberValue::Measured(interval(
            ((value - off).max(0.0), value + off),
            Some(dimension),
            exact,
            at(field),
        ))
    };
    let metres = |field: &str, value, off| told(field, value, off, QuantityDimension::Length);
    // The part's outline may lie off by the deviation all round.
    let rim = 4.0 * part.length * deviation;
    let mut fields = MemberFields::from([
        (
            "other",
            MemberValue::Objects {
                objects: vec![other.clone()],
            },
        ),
        ("least", metres("least", part.least.0, deviation)),
        ("greatest", metres("greatest", part.greatest.0, deviation)),
        ("length", metres("length", part.length, 2.0 * deviation)),
        (
            "area",
            told("area", part.area, rim, QuantityDimension::Area),
        ),
    ]);
    let [x, y, z] = part.greatest.1;
    let height = Some((z - deviation, z + deviation));
    let origin = local_origin(context, &object.source);
    fields.extend(Place::new(origin, [x, y], deviation, height).fields(POINT, &at));
    fields
}

fn members(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let proximity = context
        .services
        .get::<ProximityServiceHandle>()
        .ok_or_else(|| missing("proximity"))?;
    let picked = selection(context, call, "to", Some(object))
        .map_err(crate::selection::property_error)?
        .ok_or_else(|| invalid("`to` is required"))?;
    let (reach, from) = (length(call, "reach"), length(call, "from"));
    let bounds = |object: &ObjectId| {
        proximity
            .bounds(object)
            .map(|bounds| bounds.enclosing())
            .map_err(|error| incomplete(message!("{object}: {why}", object, why = error)))
    };
    let around = bounds(object)?;
    let mut read: Option<Faces> = None;
    let mut found = Vec::new();
    for (other, certain) in picked
        .matched
        .iter()
        .map(|other| (other, true))
        .chain(picked.undecided.iter().map(|other| (other, false)))
        .filter(|(other, _)| *other != object)
    {
        let its = bounds(other)?;
        let apart = (0..3).any(|axis| {
            its.min()[axis] > around.max()[axis] + reach
                || its.max()[axis] < around.min()[axis] - reach
        });
        if apart {
            continue;
        }
        if read.is_none() {
            read = Some(closed(proximity, object)?);
        }
        let Some(own) = &read else {
            continue;
        };
        let theirs = closed(proximity, other)?;
        let deviation = own.deviation + theirs.deviation;
        let parts = facing(&own.all, &theirs.all, (from, reach));
        found.extend(parts.iter().enumerate().map(|part| MeasuredMember {
            certain,
            exact: deviation <= 0.0,
            fields: member((object, other), part, deviation, context),
            evidence: vec![own.evidence.clone(), theirs.evidence.clone()],
        }));
    }
    Ok(found)
}

impl MeasuredProvider for FacingMeasures {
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
