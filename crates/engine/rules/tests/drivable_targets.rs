//! `drivable_targets` (#597) over a service that answers as told: what is
//! asked of it, and how each outcome reads.
#![allow(missing_docs)]

mod common;

use std::sync::{Arc, Mutex};

use axioval_engine::{
    CapabilityRegistry, Drive, DrivenSide, DrivingError, DrivingOutcome, DrivingRequest,
    DrivingService, DrivingServiceHandle, MeasuredMember, Measurement, MemberValue,
    PropertyResolutionError, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

/// Reaches `near`, not `far`, and does not know of any other.
#[derive(Default)]
struct Told(Mutex<Vec<DrivingRequest>>);

impl DrivingService for Told {
    fn drives(&self, request: &DrivingRequest) -> Result<Vec<Drive>, DrivingError> {
        self.0.lock().unwrap().push(request.clone());
        Ok(request
            .targets
            .iter()
            .map(|target: &ObjectId| Drive {
                target: target.clone(),
                outcome: match target.local_id.as_str() {
                    "near" => DrivingOutcome::Reached { length: 12.5 },
                    "far" => DrivingOutcome::Separated,
                    _ => DrivingOutcome::Undecided("no way was found".into()),
                },
                evidence: Evidence {
                    source: source(),
                    locator: format!("driving:{target}"),
                    exact: false,
                    witness: None,
                    place: None,
                },
            })
            .collect())
    }
}

const LIST: &str = "drivable_targets;to=bay;over=slab;obstacles=wall;length=4.74;width=1.76;\
                    wheelbase=2.7;front_overhang=0.94;height=2.1";

fn asked(
    more: &str,
) -> (
    Result<Vec<MeasuredMember>, PropertyResolutionError>,
    Vec<DrivingRequest>,
) {
    let mut model = Model::default().object("gate", "gate");
    for (object, kind) in [
        ("far", "bay"),
        ("near", "bay"),
        ("odd", "bay"),
        ("yard", "slab"),
        ("w", "wall"),
    ] {
        model = model.object(object, kind);
    }
    let (project, mut services) = model.services();
    let told = Arc::new(Told::default());
    services
        .register(DrivingServiceHandle::new(told.clone()))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let found = measured_members(&services, &id("gate"), &format!("{LIST};{more}"));
    let requests = told.0.lock().unwrap().clone();
    (found, requests)
}

#[test]
fn each_target_is_reached_not_reached_or_open_and_never_exact() {
    let (found, requests) = asked("turning_radius=5.85");
    let found = found.unwrap();
    assert!(found.iter().all(|member| member.certain && !member.exact));
    let reached: Vec<Option<bool>> = found
        .iter()
        .map(|member| match &member.fields["reached"] {
            MemberValue::Truth { value, .. } => Some(*value),
            MemberValue::Undecided { why } => {
                assert_eq!(why, "no way was found");
                None
            }
            other => panic!("{other:?}"),
        })
        .collect();
    // In the order of their identities.
    assert_eq!(reached, [Some(false), Some(true), None]);
    assert!(matches!(
        &found[1].fields["way_length"],
        MemberValue::Measured(Measurement::Cited { exact: false, .. })
    ));
    assert!(matches!(
        &found[0].fields["way_length"],
        MemberValue::Measured(Measurement::Absent { .. })
    ));
    let [request] = &requests[..] else {
        panic!("{requests:?}")
    };
    assert_eq!(request.surfaces, [id("yard")]);
    assert_eq!(request.obstacles, [id("w")]);
    assert_eq!((request.side, request.reversing), (DrivenSide::Top, false));
    assert!((request.step - 0.03).abs() < 1e-12 && (request.height - 2.1).abs() < 1e-12);
}

#[test]
fn a_vehicle_that_cannot_be_is_refused_before_it_is_asked_for() {
    let (found, requests) = asked("turning_radius=2.5");
    let error = found.unwrap_err().to_string();
    assert!(error.contains("turning radius is too small"), "{error}");
    assert!(requests.is_empty());
    let (_, requests) = asked("turning_radius=5.85;on=floor;reversing=true");
    assert_eq!(
        (requests[0].side, requests[0].reversing),
        (DrivenSide::Floor, true)
    );
}
