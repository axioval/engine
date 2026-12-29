//! How two alignments lie to one another (#653): the member lists
//! `alignment_crossings` and `alignment_spacing`.

use std::sync::Arc;

use axioval_engine::{
    AlignmentPair, AlignmentPairRequest, MeasuredMember, MeasuredMemo, MeasuredProvider,
    Measurement, MemberFields, MemberValue, PropertyResolutionError, RuleContext,
};
use axioval_ir::measured::MeasuredCall;
use axioval_ir::{ObjectId, QuantityDimension};

use crate::alignment_pieces::{metres, service, unavailable};
use crate::measured_kinds::{interval, objects_of_kinds, refused};
use crate::places::{POINT, Place};
use crate::support::{Unavailable, local_origin};

/// Compares alignments.
pub(crate) struct TrackMeasures;

const CROSSINGS: &str = "alignment_crossings";
const SPACING: &str = "alignment_spacing";

/// Each other alignment beside `alignment`, compared once for both lists.
fn pairs(
    call: &MeasuredCall,
    alignment: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<Arc<AlignmentPair>>, Unavailable> {
    let service = service(context)?;
    let (from, to) = (metres(call, "from"), metres(call, "to"));
    objects_of_kinds(context, call, "with", alignment)
        .map_err(crate::selection::property_error)?
        .into_iter()
        .map(|other| {
            #[derive(Hash, PartialEq, Eq)]
            struct Beside([ObjectId; 2], [Option<u64>; 2]);
            let key = Beside(
                [alignment.clone(), other.clone()],
                [from, to].map(|station| station.map(f64::to_bits)),
            );
            MeasuredMemo::of(context.services, key, || {
                service
                    .measure_alignment_pair(&AlignmentPairRequest {
                        alignment: alignment.clone(),
                        other,
                        from,
                        to,
                    })
                    .map(Arc::new)
                    .map_err(|error| unavailable(&error))
            })
        })
        .collect()
}

fn members(
    call: &MeasuredCall,
    alignment: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let mut found = Vec::new();
    for pair in pairs(call, alignment, context)? {
        let exact = pair.evidence.exact;
        let other = &pair.request.other;
        let start = || {
            MemberFields::from([(
                "other",
                MemberValue::Objects {
                    objects: vec![other.clone()],
                },
            )])
        };
        let of = |bounds, dimension, locator| {
            MemberValue::Measured(interval(bounds, Some(dimension), exact, locator))
        };
        let length = QuantityDimension::Length;
        let mut member = |certain, fields| {
            found.push(MeasuredMember {
                certain,
                exact,
                fields,
                evidence: vec![pair.evidence.clone()],
            });
        };
        if call.name() == SPACING {
            let at = |field: &str| format!("{SPACING}:{alignment}:{other}:{field}");
            let mut fields = start();
            fields.extend([
                ("least", of(pair.least.distance, length, at("least"))),
                (
                    "least_station",
                    of(pair.least.station, length, at("least_station")),
                ),
                (
                    "greatest",
                    of(pair.greatest.distance, length, at("greatest")),
                ),
                (
                    "greatest_station",
                    of(pair.greatest.station, length, at("greatest_station")),
                ),
            ]);
            member(true, fields);
            continue;
        }
        for (index, crossing) in pair.crossings.iter().enumerate() {
            let at = |field: &str| format!("{CROSSINGS}:{alignment}:{other}#{}:{field}", index + 1);
            let mut fields = start();
            fields.extend([
                ("station", of(crossing.station, length, at("station"))),
                (
                    "other_station",
                    of(crossing.other_station, length, at("other_station")),
                ),
                (
                    "angle",
                    of(crossing.angle, QuantityDimension::PlaneAngle, at("angle")),
                ),
                ("height", of(crossing.height, length, at("height"))),
            ]);
            let frame = local_origin(context, &alignment.source);
            let place = Place::new(frame, crossing.at, crossing.within, None);
            fields.extend(place.fields(POINT, &at));
            member(crossing.certain, fields);
        }
    }
    Ok(found)
}

impl MeasuredProvider for TrackMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[CROSSINGS, SPACING]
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
        members(call, object, context).map_err(refused(call.name(), object))
    }
}
