//! How far the farthest place of a plan lies from others (#639): the value
//! `farthest_distance` and the member list `farthest_place`.

use std::collections::BTreeSet;

use axioval_engine::{
    FarthestPlace, FarthestPlaceRequest, MeasuredMember, MeasuredProvider, Measurement,
    MemberFields, MemberValue, NotEvaluatedReason, PlanSpanServiceHandle, PropertyResolutionError,
    RuleContext,
};
use axioval_ir::measured::MeasuredCall;
use axioval_ir::{ObjectId, QuantityDimension};

use crate::measured_kinds::{refused, selection};
use crate::places::{POINT, Place};
use crate::support::{Unavailable, local_origin};

/// Measures farthest places.
pub(crate) struct FarthestMeasures;

const DISTANCE: &str = "farthest_distance";
const PLACE: &str = "farthest_place";

fn incomplete(why: String) -> Unavailable {
    (NotEvaluatedReason::IncompleteEvidence, why)
}

fn measured(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<FarthestPlace, Unavailable> {
    let service = context
        .services
        .get::<PlanSpanServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                message!(
                    "the {service} service is not registered",
                    service = "plan-span"
                ),
            )
        })?;
    let picked = |key: &str| -> Result<[Vec<ObjectId>; 2], Unavailable> {
        let picked = selection(context, call, key, Some(object))
            .map_err(crate::selection::property_error)?;
        let listed = |objects: BTreeSet<ObjectId>| objects.into_iter().collect();
        Ok(picked.map_or_else(Default::default, |picked| {
            [listed(picked.matched), listed(picked.undecided)]
        }))
    };
    let [sources, possible_sources] = picked("from")?;
    let [blockers, undecided] = picked("blockers")?;
    if let Some(blocker) = undecided.first() {
        return Err(incomplete(message!(
            "whether {blocker} is in the way is undecided",
            blocker
        )));
    }
    service
        .measure_farthest_place(FarthestPlaceRequest {
            object: object.clone(),
            sources,
            possible_sources,
            blockers,
        })
        .map_err(|error| incomplete(error.to_string()))
}

/// The distance as told: bounds wider than rounding hold what is not known.
fn distance(found: &FarthestPlace, locator: String) -> Measurement {
    let (lower, upper) = found.distance;
    let dimension = Some(QuantityDimension::Length);
    if found.evidence.exact && upper - lower <= 1.0e-6 {
        Measurement::Rounded {
            lower,
            upper,
            dimension,
            locator,
        }
    } else {
        Measurement::Cited {
            lower,
            upper,
            dimension,
            locator,
            exact: found.evidence.exact,
        }
    }
}

impl MeasuredProvider for FarthestMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[DISTANCE]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[PLACE]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        let found = measured(call, object, context).map_err(refused(call.name(), object))?;
        Ok(distance(&found, found.evidence.locator.clone()))
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        let found = measured(call, object, context).map_err(refused(call.name(), object))?;
        let at = |field: &str| format!("{}:{field}", found.evidence.locator);
        let mut fields = MemberFields::from([(
            "distance",
            MemberValue::Measured(distance(&found, at("distance"))),
        )]);
        let lies = Place::new(local_origin(context, &object.source), found.at, 0.0, None);
        fields.extend(lies.fields(POINT, &at));
        Ok(vec![MeasuredMember {
            certain: true,
            exact: found.evidence.exact,
            fields,
            evidence: vec![found.evidence],
        }])
    }
}
