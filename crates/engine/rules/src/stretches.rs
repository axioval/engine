//! A body's sections all along an alignment (#642): the member list
//! `sections_along`.

use std::sync::Arc;

use axioval_engine::{
    AlignmentBody, AlignmentBodyRequest, MeasuredMember, MeasuredMemo, MeasuredProvider,
    Measurement, MemberFields, MemberValue, PropertyResolutionError, RuleContext,
};
use axioval_ir::measured::MeasuredCall;
use axioval_ir::{ObjectId, QuantityDimension};

use crate::alignment_pieces::{metres, service, unavailable};
use crate::measured_kinds::{interval, objects_of_kinds, refused};
use crate::support::Unavailable;

/// Follows bodies along alignments.
pub(crate) struct StretchMeasures;

const LIST: &str = "sections_along";

/// The fields of one value: at its least and where, at its greatest and where.
const WIDTH: [&str; 4] = [
    "least_width",
    "least_width_station",
    "greatest_width",
    "greatest_width_station",
];
const HEIGHT: [&str; 4] = [
    "least_height",
    "least_height_station",
    "greatest_height",
    "greatest_height_station",
];
const AREA: [&str; 4] = [
    "least_area",
    "least_area_station",
    "greatest_area",
    "greatest_area_station",
];
const UNDERSIDE: [&str; 4] = [
    "least_underside",
    "least_underside_station",
    "greatest_underside",
    "greatest_underside_station",
];

/// `object` along `alignment`, followed once for a run.
fn followed(
    call: &MeasuredCall,
    (alignment, object): (&ObjectId, &ObjectId),
    context: &RuleContext<'_>,
) -> Result<Arc<AlignmentBody>, Unavailable> {
    #[derive(Hash, PartialEq, Eq)]
    struct Followed([ObjectId; 2], [Option<u64>; 3]);
    let service = service(context)?;
    let [from, to, inset] = ["from", "to", "inset"].map(|key| metres(call, key));
    let key = Followed(
        [alignment.clone(), object.clone()],
        [from, to, inset].map(|value| value.map(f64::to_bits)),
    );
    MeasuredMemo::of(context.services, key, || {
        service
            .measure_alignment_body(&AlignmentBodyRequest {
                alignment: alignment.clone(),
                object: object.clone(),
                from,
                to,
                inset: inset.unwrap_or(0.01),
            })
            .map(Arc::new)
            .map_err(|error| unavailable(&error))
    })
}

fn members(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let mut found = Vec::new();
    let alignments = objects_of_kinds(context, call, "alignment", object)
        .map_err(crate::selection::property_error)?;
    for alignment in alignments {
        let body = followed(call, (&alignment, object), context)?;
        let exact = body.evidence.exact;
        for (index, stretch) in body.stretches.iter().enumerate() {
            let told = |field: &str, bounds, dimension| {
                MemberValue::Measured(interval(
                    bounds,
                    Some(dimension),
                    exact,
                    format!("{LIST}:{object}:{alignment}#{}:{field}", index + 1),
                ))
            };
            let length = QuantityDimension::Length;
            let mut fields = MemberFields::from([
                (
                    "along",
                    MemberValue::Objects {
                        objects: vec![alignment.clone()],
                    },
                ),
                ("start", told("start", stretch.start, length)),
                ("end", told("end", stretch.end, length)),
            ]);
            for (names, value, dimension) in [
                (WIDTH, stretch.width, length),
                (HEIGHT, stretch.height, length),
                (AREA, stretch.area, QuantityDimension::Area),
                (UNDERSIDE, stretch.underside, length),
            ] {
                let [least, least_at, greatest, greatest_at] = names;
                fields.extend([
                    (least, told(least, value.least, dimension)),
                    (least_at, told(least_at, value.least_station, length)),
                    (greatest, told(greatest, value.greatest, dimension)),
                    (
                        greatest_at,
                        told(greatest_at, value.greatest_station, length),
                    ),
                ]);
            }
            found.push(MeasuredMember {
                certain: true,
                exact,
                fields,
                evidence: vec![body.evidence.clone()],
            });
        }
    }
    Ok(found)
}

impl MeasuredProvider for StretchMeasures {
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
