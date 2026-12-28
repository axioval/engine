//! `barrier_openings` and `footholds` (#628) over services that answer as told:
//! what is asked of them, and how each answer reads.
#![allow(missing_docs)]

mod common;

use std::sync::{Arc, Mutex};

use axioval_engine::{
    BarrierError, BarrierEvidence, BarrierFindings, BarrierGap, BarrierOpening, BarrierQuestion,
    BarrierRequest, BarrierUnderside, Bounds3, CapabilityRegistry, Foothold, GeometryFidelity,
    GuardError, GuardEvidence, GuardSearch, GuardService, GuardServiceHandle, MeasuredMember,
    Measurement, MemberValue, ObjectBounds, PropertyResolutionError, ProximityError,
    ProximityEvidence, ProximityRequest, ProximityService, ProximityServiceHandle,
    measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

fn cited(exact: bool) -> Evidence {
    Evidence {
        source: source(),
        locator: "told".into(),
        exact,
        witness: None,
    }
}

/// Answers for a railing, exactly or not, and keeps what it was asked.
struct Told {
    exact: bool,
    barriers: Mutex<Vec<BarrierRequest>>,
}

impl GuardService for Told {
    fn measure_guard_edges(&self, _: GuardSearch) -> Result<GuardEvidence, GuardError> {
        panic!("not asked")
    }

    fn measure_barrier(&self, request: &BarrierRequest) -> Result<BarrierEvidence, BarrierError> {
        self.barriers.lock().unwrap().push(request.clone());
        let gap = BarrierGap {
            why: "no selected surface lies beneath".into(),
            at: [4.0, 5.0, 6.0],
        };
        let (found, gaps) = match request.question {
            BarrierQuestion::Openings => (
                BarrierFindings::Openings(vec![BarrierOpening {
                    sphere: (0.11, 0.115),
                    width: (0.11, 0.12),
                    height: (0.8, 0.8),
                    run: 2.5,
                    at: [1.0, 2.0, 0.5],
                }]),
                vec![],
            ),
            BarrierQuestion::Footholds { .. } => (
                BarrierFindings::Footholds(
                    [true, false]
                        .map(|certain| Foothold {
                            depth: (0.03, 0.03),
                            length: (1.0, 1.0),
                            lowest: (0.1, 0.1),
                            highest: (0.2, 0.2),
                            slope: 0.5,
                            certain,
                            at: [1.0, 2.0, 0.1],
                        })
                        .to_vec(),
                ),
                vec![],
            ),
            BarrierQuestion::Underside { .. } => (
                BarrierFindings::Underside(vec![BarrierUnderside {
                    least: (0.1, 0.1),
                    greatest: (0.2, 0.2),
                    length: (2.0, 2.0),
                    band_length: (0.5, 0.5),
                    least_at: [0.0; 3],
                    greatest_at: [2.0, 0.0, 0.2],
                }]),
                vec![gap],
            ),
        };
        Ok(BarrierEvidence {
            request: request.clone(),
            found,
            gaps,
            evidence: cited(self.exact),
        })
    }
}

impl ProximityService for Told {
    fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        let (low, high) = match object.local_id.as_str() {
            // Just beside the railing, above it, and far off.
            "slab" => ([0.0, 0.2, -0.2], [9.0, 5.0, 0.0]),
            "ceiling" => ([0.0, 0.0, 2.8], [9.0, 5.0, 3.0]),
            "yard" => ([50.0, 50.0, -0.2], [60.0, 60.0, 0.0]),
            _ => ([0.0, 0.0, 0.0], [3.0, 0.1, 1.0]),
        };
        ObjectBounds::try_new(
            object.clone(),
            Bounds3::try_new(low, high).unwrap(),
            GeometryFidelity::Exact,
        )
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        panic!("not asked")
    }
}

type Asked = Result<Vec<MeasuredMember>, PropertyResolutionError>;

fn asked(list: &str, exact: bool) -> (Asked, Arc<Told>) {
    let (project, mut services) = Model::default()
        .object("rail", "railing")
        .object("slab", "slab")
        .object("ceiling", "slab")
        .object("yard", "slab")
        .services();
    let told = Arc::new(Told {
        exact,
        barriers: Mutex::default(),
    });
    services
        .register(GuardServiceHandle::new(told.clone()))
        .unwrap();
    services
        .register(ProximityServiceHandle::new(told.clone()))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    (measured_members(&services, &id("rail"), list), told)
}

fn bounds(member: &MeasuredMember, field: &str) -> (f64, f64) {
    match &member.fields[field] {
        MemberValue::Measured(
            Measurement::Rounded { lower, upper, .. } | Measurement::Cited { lower, upper, .. },
        ) => (*lower, *upper),
        other => panic!("{field}: {other:?}"),
    }
}

fn near(bounds: (f64, f64), (low, high): (f64, f64)) {
    assert!(
        (bounds.0 - low).abs() < 1e-9 && (bounds.1 - high).abs() < 1e-9,
        "{bounds:?}"
    );
}

fn text(member: &MeasuredMember, field: &str) -> String {
    match &member.fields[field] {
        MemberValue::Text { text } => text.clone(),
        other => panic!("{field}: {other:?}"),
    }
}

#[test]
fn openings_are_as_exact_as_the_bodies() {
    for exact in [true, false] {
        let (found, told) = asked("barrier_openings;over=slab;from=0.1;to=0.9", exact);
        let found = found.unwrap();
        let [opening] = &found[..] else {
            panic!("{found:?}")
        };
        assert!(opening.certain);
        assert_eq!(opening.exact, exact);
        near(bounds(opening, "sphere"), (0.11, 0.115));
        near(bounds(opening, "run_length"), (2.5, 2.5));
        assert_eq!(text(opening, "place"), "opening at (1.000, 2.000, 0.500)");
        let requests = told.barriers.lock().unwrap();
        // The slab beside it counts; the ceiling and the yard do not.
        assert_eq!(requests[0].surfaces, [id("slab")]);
        assert_eq!(requests[0].band, (0.1, 0.9));
        assert_eq!((requests[0].reach, requests[0].overhang), (0.3, 0.3));
    }
}

#[test]
fn footholds_are_read_with_their_heights_and_doubt() {
    let (found, told) = asked("footholds;over=slab;depth=0.02;slope=30", false);
    let found = found.unwrap();
    assert_eq!(
        found.iter().map(|one| one.certain).collect::<Vec<_>>(),
        [true, false]
    );
    assert!(found.iter().all(|one| !one.exact));
    near(bounds(&found[0], "height"), (0.1, 0.1));
    near(bounds(&found[0], "height_highest"), (0.2, 0.2));
    let request = told.barriers.lock().unwrap()[0].clone();
    assert_eq!(request.band, (0.0, f64::INFINITY));
    let BarrierQuestion::Footholds {
        room,
        depth,
        steepest,
    } = request.question
    else {
        panic!("{request:?}")
    };
    assert_eq!((room, depth), (0.05, 0.02));
    assert!((steepest - 30.0_f64.to_radians()).abs() < 1e-12);
}

#[test]
fn a_band_upside_down_is_no_question() {
    let (found, _) = asked("barrier_openings;over=slab;from=0.9;to=0.2", true);
    let error = found.unwrap_err().to_string();
    assert!(error.contains("not above"), "{error}");
}
