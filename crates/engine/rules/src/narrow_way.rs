//! How narrow the way over a surface is (#633): the measured value
//! `narrowest_width` and the member list `narrow_places`.

use std::collections::BTreeSet;

use axioval_engine::{
    DrivenSide, DrivingServiceHandle, MeasuredMember, MeasuredProvider, Measurement, MemberFields,
    MemberValue, NarrowPlace, NarrowWayRequest, NarrowWays, NotEvaluatedReason,
    PropertyResolutionError, RuleContext,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{ObjectId, QuantityDimension};

use crate::door_swing::Swings;
use crate::measured_kinds::{interval, refused, selection};
use crate::places::{KEY, POINT, Place, keep_unique, key};
use crate::support::{Unavailable, invalid, local_origin};

/// Measures how narrow ways are.
pub(crate) struct NarrowWayMeasures;

const NARROWEST: &str = "narrowest_width";
const PLACES: &str = "narrow_places";

fn metres(call: &MeasuredCall, key: &str) -> Option<f64> {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value) | MeasuredArgument::Number(value)) => Some(*value),
        _ => None,
    }
}

/// The objects `key` names, none where it is not stated: those that surely
/// are, and those that may be.
fn picked(
    context: &RuleContext<'_>,
    call: &MeasuredCall,
    key: &str,
) -> Result<(Vec<ObjectId>, Vec<ObjectId>), Unavailable> {
    let picked = selection(context, call, key, None).map_err(crate::selection::property_error)?;
    let listed = |objects: BTreeSet<ObjectId>| objects.into_iter().collect();
    Ok(picked.map_or_else(Default::default, |picked| {
        (listed(picked.matched), listed(picked.undecided))
    }))
}

fn measured(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<NarrowWays, Unavailable> {
    let service = context
        .services
        .get::<DrivingServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "no driving service is registered".to_owned(),
            )
        })?;
    let band = (
        metres(call, "band_from").unwrap_or(0.0),
        metres(call, "band_to").unwrap_or(0.0),
    );
    if band.0 >= band.1 {
        return Err(invalid("`band_to` is not above `band_from`"));
    }
    let (obstacles, possible_obstacles) = picked(context, call, "obstacles")?;
    let (continuing, undecided) = picked(context, call, "with")?;
    if let Some(surface) = undecided.iter().find(|surface| *surface != object) {
        return Err((
            NotEvaluatedReason::IncompleteEvidence,
            message!(
                "whether the way goes on over {surface} is undecided",
                surface
            ),
        ));
    }
    let doors = selection(context, call, "open_doors", None)
        .map_err(crate::selection::property_error)?
        .map(|doors| Swings::of_selection(context, &doors))
        .unwrap_or_default();
    service
        .narrow_ways(NarrowWayRequest {
            surface: object.clone(),
            continuing,
            side: if call.choice("on") == Some("floor") {
                DrivenSide::Floor
            } else {
                DrivenSide::Top
            },
            obstacles,
            possible_obstacles,
            swept: doors.sure,
            possible_swept: doors.maybe,
            unread_doors: doors.unknown,
            band,
            recess: metres(call, "recess"),
            user_width: metres(call, "user_width").unwrap_or(0.6),
            below: metres(call, "below"),
        })
        .map_err(|error| (NotEvaluatedReason::IncompleteEvidence, error.to_string()))
}

/// One place as a member of the list.
fn member(
    place: &NarrowPlace,
    index: usize,
    found: &NarrowWays,
    context: &RuleContext<'_>,
) -> MeasuredMember {
    let at = |field: &str| format!("{}#{index}:{field}", found.evidence.locator);
    let length = |field: &str, bounds: (f64, f64)| {
        MemberValue::Measured(interval(
            bounds,
            Some(QuantityDimension::Length),
            found.evidence.exact,
            at(field),
        ))
    };
    let lies = Place::new(
        local_origin(context, &found.request.surface.source),
        place.middle,
        place.within,
        Some(place.height),
    );
    let mut fields = MemberFields::from([
        ("width", length("width", place.width)),
        ("length", length("length", place.length)),
        (
            "bypassed",
            match place.bypassed {
                Some(value) => MemberValue::Truth {
                    value,
                    locator: at("bypassed"),
                },
                None => MemberValue::Undecided {
                    why: "it depends on what may or may not stand there whether another way as \
                          wide leads round it"
                        .to_owned(),
                },
            },
        ),
        (KEY, key("place", &[lies])),
    ]);
    fields.extend(lies.fields(POINT, &at));
    MeasuredMember {
        certain: place.certain,
        exact: found.evidence.exact,
        fields,
        evidence: vec![found.evidence.clone()],
    }
}

impl MeasuredProvider for NarrowWayMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[NARROWEST]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[PLACES]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        let found = measured(call, object, context).map_err(refused(call.name(), object))?;
        Ok(interval(
            found.narrowest,
            Some(QuantityDimension::Length),
            found.evidence.exact,
            found.evidence.locator,
        ))
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        let found = measured(call, object, context).map_err(refused(call.name(), object))?;
        let mut members: Vec<MeasuredMember> = found
            .places
            .iter()
            .enumerate()
            .map(|(index, place)| member(place, index, &found, context))
            .collect();
        keep_unique(&mut members);
        Ok(members)
    }
}
