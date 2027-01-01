//! `barrier_openings`, `footholds`, `underside_gaps` (#628, #623) and
//! `surface_distances` over services that answer as told: what is asked of
//! them, and how each answer reads.
#![allow(missing_docs)]

mod common;

use std::sync::{Arc, Mutex};

use axioval_engine::{
    BarrierError, BarrierEvidence, BarrierFindings, BarrierGap, BarrierOpening, BarrierQuestion,
    BarrierRequest, BarrierRun, BarrierUnderside, Bounds3, CapabilityRegistry, Foothold,
    GeometryFidelity, GuardError, GuardEvidence, GuardSearch, GuardService, GuardServiceHandle,
    LocalHeightRequest, LocalHeights, MeasuredMember, Measurement, MemberValue, ObjectBounds,
    PropertyResolutionError, ProximityError, ProximityEvidence, ProximityRequest, ProximityService,
    ProximityServiceHandle, SubjectSurface, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

fn cited(exact: bool) -> Evidence {
    Evidence {
        source: source(),
        locator: "told".into(),
        exact,
        witness: None,
        place: None,
    }
}

/// A run told from its far end.
const RUN: BarrierRun = BarrierRun {
    ends: [[3.0, 2.0], [0.5, 2.0]],
    length: 2.5,
    within: 0.004,
};

/// Answers for a railing, exactly or not, and keeps what it was asked.
struct Told {
    exact: bool,
    barriers: Mutex<Vec<BarrierRequest>>,
    heights: Mutex<Vec<LocalHeightRequest>>,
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
                    run: RUN,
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
                            // The two lie at one place.
                            ends: [[2.0, 2.0, 0.2], [1.0, 2.0, 0.1]],
                        })
                        .to_vec(),
                ),
                vec![],
            ),
            BarrierQuestion::Underside { .. } => (
                BarrierFindings::Underside(vec![BarrierUnderside {
                    run: RUN,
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
            within: if self.exact { 0.0 } else { 0.002 },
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

    fn measure_local_heights(
        &self,
        request: &LocalHeightRequest,
    ) -> Result<LocalHeights, ProximityError> {
        self.heights.lock().unwrap().push(request.clone());
        Ok(LocalHeights {
            request: request.clone(),
            least: (1.0, 1.0),
            greatest: (2.0, 2.0),
            area: (8.0, 8.0),
            band_area: (4.0, 4.0),
            uncovered_area: (0.0, 0.0),
            least_at: [0.0; 3],
            greatest_at: [10.0, 0.0, 11.5],
            within: 0.0,
            evidence: cited(self.exact),
        })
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
        heights: Mutex::default(),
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
            Measurement::Value { lower, upper, .. }
            | Measurement::Rounded { lower, upper, .. }
            | Measurement::Cited { lower, upper, .. },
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
        let off = if exact { 0.0 } else { 0.002 };
        near(bounds(opening, "x"), (1.0 - off, 1.0 + off));
        near(bounds(opening, "z"), (0.5 - off, 0.5 + off));
        near(bounds(opening, "start_x"), (0.496, 0.504));
        near(bounds(opening, "end_x"), (2.996, 3.004));
        // The run's, not the opening's.
        assert_eq!(text(opening, "key"), "run:500,2000/3000,2000");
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
    near(bounds(&found[0], "start_x"), (0.998, 1.002));
    near(bounds(&found[0], "end_z"), (0.198, 0.202));
    // Two at one place: neither has a key.
    for one in &found {
        assert!(matches!(&one.fields["key"], MemberValue::Undecided { why }
            if why.contains("another member")));
    }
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
fn a_run_not_measured_is_a_possible_member_that_says_why() {
    let (found, told) = asked("underside_gaps;over=slab;support_width=0.1;to=0.12", true);
    let found = found.unwrap();
    assert_eq!(found.len(), 2);
    near(bounds(&found[0], "band_length"), (0.5, 0.5));
    near(bounds(&found[0], "greatest_x"), (2.0, 2.0));
    near(bounds(&found[0], "end_y"), (1.996, 2.004));
    assert!(!found[1].certain && !found[1].exact);
    assert!(matches!(
        &found[1].fields["greatest"],
        MemberValue::Undecided { why } if why == "no selected surface lies beneath"
    ));
    assert_eq!(
        text(&found[1], "least_place"),
        "not measured at (4.000, 5.000, 6.000)"
    );
    assert_eq!(
        told.barriers.lock().unwrap()[0].question,
        BarrierQuestion::Underside {
            supports: 0.1,
            bridged: 0.0
        }
    );
}

#[test]
fn local_distances_are_one_member() {
    let (found, told) = asked(
        "surface_distances;surface=slab;edge=bottom;from=1.25",
        false,
    );
    // The slab lies only beside it here.
    assert!(
        found
            .unwrap_err()
            .to_string()
            .contains("no selected surface lies beneath it")
    );
    let (own, own_told) = asked("surface_distances;from=1.25;to=1.75", true);
    let own = own.unwrap();
    assert_eq!(own.len(), 1);
    near(bounds(&own[0], "greatest"), (2.0, 2.0));
    near(bounds(&own[0], "band_area"), (4.0, 4.0));
    near(bounds(&own[0], "greatest_z"), (11.5, 11.5));
    assert!(own[0].certain && own[0].exact);
    let request = own_told.heights.lock().unwrap()[0].clone();
    assert_eq!(
        (request.edge, request.surfaces.len()),
        (SubjectSurface::Top, 0)
    );
    assert_eq!(request.band, (1.25, 1.75));
    assert!(told.heights.lock().unwrap().is_empty());
}

#[test]
fn a_band_upside_down_or_an_underside_to_itself_is_no_question() {
    for (list, why) in [
        ("barrier_openings;over=slab;from=0.9;to=0.2", "not above"),
        ("surface_distances;edge=bottom", "from the top"),
    ] {
        let (found, _) = asked(list, true);
        let error = found.unwrap_err().to_string();
        assert!(error.contains(why), "{error}");
    }
}
