//! The water a surface holds with what stands round it (#641): the member list
//! `water_basins`.

use axioval_engine::{
    Basin, MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue,
    PropertyResolutionError, ProximityServiceHandle, RuleContext, basins,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{ObjectId, QuantityDimension};

use crate::facings::closed;
use crate::measured_kinds::{interval, refused, selection};
use crate::member_ends::{incomplete, missing};
use crate::places::{POINT, Place};
use crate::support::{Unavailable, local_origin};

/// Lists the water standing on surfaces.
pub(crate) struct WaterMeasures;

const LIST: &str = "water_basins";

fn length(call: &MeasuredCall, key: &str) -> Option<f64> {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value)) => Some(*value),
        _ => None,
    }
}

/// The object and what of the others stands at it, by plan.
fn bodies(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
    (proximity, joint): (&ProximityServiceHandle, f64),
) -> Result<Vec<ObjectId>, Unavailable> {
    let bounds = |object: &ObjectId| {
        proximity
            .bounds(object)
            .map(|bounds| bounds.enclosing())
            .map_err(|error| incomplete(message!("{object}: {why}", object, why = error)))
    };
    let around = bounds(object)?;
    let mut found = vec![object.clone()];
    let Some(picked) =
        selection(context, call, "with", Some(object)).map_err(crate::selection::property_error)?
    else {
        return Ok(found);
    };
    let mut open = Vec::new();
    for (others, sure) in [(&picked.matched, true), (&picked.undecided, false)] {
        for other in others.iter().filter(|other| *other != object) {
            let its = bounds(other)?;
            let there = (0..2).all(|axis| {
                its.min()[axis] <= around.max()[axis] + joint
                    && its.max()[axis] >= around.min()[axis] - joint
            });
            if there && sure {
                found.push(other.clone());
            } else if there {
                open.push(other);
            }
        }
    }
    match open.first() {
        Some(open) => Err(incomplete(message!(
            "whether {opening} is selected is undecided",
            opening = open
        ))),
        None => Ok(found),
    }
}

fn member(
    (object, index): (&ObjectId, usize),
    basin: &Basin,
    deviation: f64,
    context: &RuleContext<'_>,
) -> MemberFields {
    let exact = deviation <= 0.0;
    let at = |field: &str| format!("{LIST}:{object}#{}:{field}", index + 1);
    let told = |field: &str, value: f64, off: f64, dimension| {
        MemberValue::Measured(interval(
            ((value - off).max(0.0), value + off),
            Some(dimension),
            exact,
            at(field),
        ))
    };
    let rim = basin.round * deviation;
    // The floor and the way out each lie off by the deviation, and so does the
    // rim all round.
    let mut fields = MemberFields::from([
        (
            "volume",
            told(
                "volume",
                basin.volume,
                2.0 * deviation * (basin.area + rim) + rim * basin.depth,
                QuantityDimension::Volume,
            ),
        ),
        (
            "depth",
            told(
                "depth",
                basin.depth,
                2.0 * deviation,
                QuantityDimension::Length,
            ),
        ),
        (
            "level",
            MemberValue::Measured(interval(
                (basin.level - deviation, basin.level + deviation),
                Some(QuantityDimension::Length),
                exact,
                at("level"),
            )),
        ),
        (
            "area",
            told("area", basin.area, rim, QuantityDimension::Area),
        ),
        (
            "runs_over",
            MemberValue::Truth {
                value: basin.overflow.is_some(),
                locator: at("runs_over"),
            },
        ),
    ]);
    match basin.overflow {
        Some(place) => {
            let place = Place::new(
                local_origin(context, &object.source),
                place,
                deviation,
                None,
            );
            fields.extend(place.fields(POINT, &at));
        }
        None => fields.extend(["x", "y"].map(|name| {
            (
                name,
                MemberValue::Measured(Measurement::Absent { locator: at(name) }),
            )
        })),
    }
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
    let joint = length(call, "joint").unwrap_or(0.001);
    let (mut faces, mut deviation, mut evidence) = (Vec::new(), 0.0_f64, Vec::new());
    for body in bodies(call, object, context, (proximity, joint))? {
        let read = closed(proximity, &body)?;
        faces.extend(read.all);
        deviation = deviation.max(read.deviation);
        evidence.push(read.evidence);
    }
    let found = basins(&faces, length(call, "level"), joint).ok_or_else(|| {
        incomplete(message!(
            "the bodies at {object} have too many faces to cut along one another",
            object
        ))
    })?;
    Ok(found
        .iter()
        .enumerate()
        .map(|(index, basin)| MeasuredMember {
            certain: true,
            exact: deviation <= 0.0,
            fields: member((object, index), basin, deviation, context),
            evidence: evidence.clone(),
        })
        .collect())
}

impl MeasuredProvider for WaterMeasures {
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
