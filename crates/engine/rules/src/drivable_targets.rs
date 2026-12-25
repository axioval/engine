//! What a vehicle gets to from an object: the member list
//! `drivable_targets` (#597).

use std::collections::BTreeMap;

use axioval_engine::vehicle_path::Vehicle;
use axioval_engine::{
    Drive, DrivenSide, DrivingOutcome, DrivingRequest, DrivingServiceHandle, MeasuredMember,
    MeasuredProvider, Measurement, MemberValue, NotEvaluatedReason, PropertyResolutionError,
    RuleContext,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall, MeasuredSelection};
use axioval_ir::{ObjectId, QuantityDimension};

use crate::measured_kinds::{interval, refused, selection};
use crate::support::Unavailable;

/// Measures what vehicles get to.
pub(crate) struct DrivingMeasures;

const TARGETS: &str = "drivable_targets";

/// The objects `key` names: those that surely are, and those that may be.
fn picked(
    context: &RuleContext<'_>,
    call: &MeasuredCall,
    key: &str,
) -> Result<(Vec<ObjectId>, Vec<ObjectId>), Unavailable> {
    let MeasuredSelection {
        matched, undecided, ..
    } = selection(context, call, key, None)
        .map_err(crate::selection::property_error)?
        .ok_or_else(|| {
            (
                NotEvaluatedReason::InvalidDeclaration,
                format!("the objects are named by `{key}`"),
            )
        })?;
    Ok((
        matched.into_iter().collect(),
        undecided.into_iter().collect(),
    ))
}

fn listed(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let metres = |key: &str| match call.argument(key) {
        Some(MeasuredArgument::Length(value) | MeasuredArgument::Number(value)) => *value,
        _ => 0.0,
    };
    let service = context
        .services
        .get::<DrivingServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "no driving service is registered".to_owned(),
            )
        })?;
    let vehicle = Vehicle::try_new(
        metres("length"),
        metres("width"),
        metres("wheelbase"),
        metres("front_overhang"),
        metres("turning_radius"),
    )
    .map_err(|why| (NotEvaluatedReason::InvalidDeclaration, why))?;
    let (surfaces, possible_surfaces) = picked(context, call, "over")?;
    let (obstacles, possible_obstacles) = picked(context, call, "obstacles")?;
    let (mut targets, possible_targets) = picked(context, call, "to")?;
    let certain = targets.len();
    targets.extend(possible_targets);
    let request = DrivingRequest {
        start: object.clone(),
        surfaces,
        possible_surfaces,
        targets,
        obstacles,
        possible_obstacles,
        side: if call.choice("on") == Some("floor") {
            DrivenSide::Floor
        } else {
            DrivenSide::Top
        },
        vehicle,
        height: metres("height"),
        step: metres("step"),
        reversing: matches!(
            call.argument("reversing"),
            Some(MeasuredArgument::Truth(true))
        ),
    };
    if request.targets.is_empty() {
        return Ok(Vec::new());
    }
    let drives = service
        .drives(&request)
        .map_err(|error| (NotEvaluatedReason::IncompleteEvidence, error.to_string()))?;
    Ok(drives
        .into_iter()
        .enumerate()
        .map(|(index, drive)| member(object, drive, index < certain))
        .collect())
}

/// One target as a member of the list.
fn member(object: &ObjectId, drive: Drive, certain: bool) -> MeasuredMember {
    let at = |field: &str| format!("{TARGETS}:{object}->{}:{field}", drive.target);
    let undecided = |why: &str| MemberValue::Undecided {
        why: why.to_owned(),
    };
    let (reached, length) = match &drive.outcome {
        DrivingOutcome::Reached { length } => (
            MemberValue::Truth {
                value: true,
                locator: at("reached"),
            },
            MemberValue::Measured(interval(
                (*length, *length),
                Some(QuantityDimension::Length),
                false,
                at("way_length"),
            )),
        ),
        DrivingOutcome::Separated => (
            MemberValue::Truth {
                value: false,
                locator: at("reached"),
            },
            MemberValue::Measured(Measurement::Absent {
                locator: at("way_length"),
            }),
        ),
        DrivingOutcome::Undecided(why) => (undecided(why), undecided(why)),
    };
    MeasuredMember {
        certain,
        exact: false,
        fields: BTreeMap::from([
            ("reached", reached),
            (
                "target",
                MemberValue::Objects {
                    objects: vec![drive.target.clone()],
                },
            ),
            ("way_length", length),
        ]),
        evidence: vec![drive.evidence],
    }
}

impl MeasuredProvider for DrivingMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[TARGETS]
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
        listed(call, object, context).map_err(refused(call.name(), object))
    }
}
