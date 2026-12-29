//! `farthest_distance` and `farthest_place` (#639) over a service that answers
//! as told: what is asked of it, and how its answer reads.
#![allow(missing_docs)]

mod common;

use std::sync::{Arc, Mutex};

use axioval_engine::{
    CapabilityRegistry, FarthestPlace, FarthestPlaceRequest, MeasuredMember, Measurement,
    MemberValue, PlanLength, PlanSpan, PlanSpanError, PlanSpanService, PlanSpanServiceHandle,
    measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

struct Told {
    exact: bool,
    asked: Mutex<Vec<FarthestPlaceRequest>>,
}

impl PlanSpanService for Told {
    fn measure_diameter(&self, _: &ObjectId) -> Result<PlanLength, PlanSpanError> {
        unreachable!("no diameter is asked for")
    }

    fn measure_span(
        &self,
        _: &ObjectId,
        _: &ObjectId,
        _: PlanSpan,
    ) -> Result<PlanLength, PlanSpanError> {
        unreachable!("no span is asked for")
    }

    fn measure_farthest_place(
        &self,
        request: &FarthestPlaceRequest,
    ) -> Result<FarthestPlace, PlanSpanError> {
        self.asked.lock().unwrap().push(request.clone());
        let mut evidence = Evidence::exact(source(), "farthest");
        evidence.exact = self.exact;
        Ok(FarthestPlace {
            request: request.clone(),
            distance: (
                5.0,
                if request.blockers.is_empty() {
                    5.0
                } else {
                    5.02
                },
            ),
            at: [3.0, 4.0],
            evidence,
        })
    }
}

fn ask(exact: bool, list: &str) -> (Result<Vec<MeasuredMember>, String>, Arc<Told>) {
    let (project, mut services) = Model::default()
        .object("room", "space")
        .object("w1", "window")
        .object("w2", "window")
        .object("post", "column")
        .services();
    let told = Arc::new(Told {
        exact,
        asked: Mutex::default(),
    });
    services
        .register(PlanSpanServiceHandle::new(told.clone()))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let found = measured_members(&services, &id("room"), list).map_err(|error| error.to_string());
    (found, told)
}

#[test]
fn the_distance_is_as_exact_as_measured_and_a_bracket_is_no_rounding() {
    for exact in [true, false] {
        for (more, upper) in [("", 5.0), (";blockers=column", 5.02)] {
            let (found, told) = ask(exact, &format!("farthest_place;from=window{more}"));
            let [place] = &found.unwrap()[..] else {
                panic!("one place is told")
            };
            assert_eq!(place.exact, exact);
            let MemberValue::Measured(distance) = &place.fields["distance"] else {
                panic!("{place:?}")
            };
            match distance {
                Measurement::Rounded { .. } => assert!(exact && more.is_empty()),
                Measurement::Cited {
                    upper: high,
                    exact: cited,
                    ..
                } => assert!((high - upper).abs() < 1e-12 && *cited == exact),
                other => panic!("{other:?}"),
            }
            let asked = told.asked.lock().unwrap();
            assert_eq!(asked[0].sources, [id("w1"), id("w2")]);
        }
    }
}

#[test]
fn nothing_to_measure_from_and_a_source_in_its_own_way_are_refused() {
    let (found, told) = ask(true, "farthest_place;from=door");
    assert!(found.unwrap_err().contains("nothing is surely selected"));
    let (both, _) = ask(true, "farthest_place;from=window;blockers=window,column");
    assert!(both.unwrap_err().contains("is both measured from"));
    assert!(told.asked.lock().unwrap().is_empty());
}
