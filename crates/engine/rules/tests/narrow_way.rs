//! `narrowest_width` and `narrow_places` (#633) over a service that answers
//! as told: what is asked of it, and how its answer reads.
#![allow(missing_docs)]

mod common;

use std::sync::{Arc, Mutex};

use axioval_engine::{
    CapabilityRegistry, Drive, DrivenSide, DrivingError, DrivingRequest, DrivingService,
    DrivingServiceHandle, Measurement, MemberValue, NarrowPlace, NarrowWayRequest, NarrowWays,
    PropertyResolution, ServiceRegistry, measured_members, measured_value,
};
use axioval_ir::{Evidence, Project, PropertyValue};
use common::{Model, id, source};

/// A way 1.2 to 1.25 m wide, with a gap behind a column.
#[derive(Default)]
struct Told {
    asked: Mutex<Vec<NarrowWayRequest>>,
    exact: bool,
}

impl DrivingService for Told {
    fn drives(&self, _: &DrivingRequest) -> Result<Vec<Drive>, DrivingError> {
        Err(DrivingError::Unavailable("not asked".into()))
    }

    fn narrow_ways(&self, request: &NarrowWayRequest) -> Result<NarrowWays, DrivingError> {
        self.asked.lock().unwrap().push(request.clone());
        let place = |width: (f64, f64), at: [f64; 2]| NarrowPlace {
            width,
            length: (3.0, 3.0),
            bypassed: Some(false),
            certain: true,
            middle: at,
            within: 1.0e-6,
            height: (0.5, 0.5),
        };
        Ok(NarrowWays {
            request: request.clone(),
            narrowest: (1.2, 1.25),
            places: vec![
                NarrowPlace {
                    bypassed: None,
                    certain: false,
                    ..place((0.2, 0.2), [4.0, 1.0])
                },
                place((1.2, 1.25), [9.5, 1.4]),
            ],
            evidence: Evidence {
                source: source(),
                locator: "narrow-way:hall".into(),
                exact: self.exact,
                witness: None,
                place: None,
            },
        })
    }
}

fn services(exact: bool) -> (Project, ServiceRegistry, Arc<Told>) {
    let mut model = Model::default().object("hall", "space");
    for (object, kind) in [("lobby", "space"), ("post", "column"), ("shelf", "shelf")] {
        model = model.object(object, kind);
    }
    let (project, mut services) = model.services();
    let told = Arc::new(Told {
        exact,
        ..Told::default()
    });
    services
        .register(DrivingServiceHandle::new(told.clone()))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    (project, services, told)
}

#[test]
fn the_width_is_as_exact_as_the_measurement_and_asked_for_as_stated() {
    for exact in [true, false] {
        let (project, services, told) = services(exact);
        let found = measured_value(
            &services,
            &project,
            &id("hall"),
            "narrowest_width;band_to=2;band_from=0.1;on=floor;obstacles=column,shelf;with=space;\
             recess=0.8",
        )
        .unwrap();
        let PropertyResolution::Present(found) = found else {
            panic!("{found:?}")
        };
        let found = found.into_property();
        assert_eq!(found.evidence.unwrap().exact, exact);
        let PropertyValue::Measured { lower, upper, .. } = found.value else {
            panic!("{:?}", found.value)
        };
        assert_eq!((lower, upper), (1.2, 1.25));
        let asked = told.asked.lock().unwrap();
        let [request] = &asked[..] else {
            panic!("{asked:?}")
        };
        assert_eq!(request.surface, id("hall"));
        // Never on over itself.
        assert_eq!(request.continuing, [id("lobby")]);
        assert_eq!(request.obstacles, [id("post"), id("shelf")]);
        assert_eq!(request.side, DrivenSide::Floor);
        assert_eq!((request.band, request.recess), ((0.1, 2.0), Some(0.8)));
        assert_eq!(request.below, None);
        assert!((request.user_width - 0.6).abs() < 1e-12);
    }
}

#[test]
fn each_place_states_its_width_where_it_lies_and_a_lasting_key() {
    let (_, services, told) = services(true);
    let list = "narrow_places;band_to=2;below=1.5";
    let found = measured_members(&services, &id("hall"), list).unwrap();
    assert_eq!(told.asked.lock().unwrap()[0].below, Some(1.5));
    assert_eq!(told.asked.lock().unwrap()[0].side, DrivenSide::Top);
    let [gap, narrow] = &found[..] else {
        panic!("{found:?}")
    };
    assert!(!gap.certain && narrow.certain && narrow.exact);
    assert!(matches!(
        gap.fields["bypassed"],
        MemberValue::Undecided { .. }
    ));
    assert!(matches!(
        narrow.fields["bypassed"],
        MemberValue::Truth { value: false, .. }
    ));
    for (field, value) in [("x", 9.5), ("y", 1.4), ("z", 0.5), ("length", 3.0)] {
        let MemberValue::Measured(
            Measurement::Rounded { lower, upper, .. } | Measurement::Value { lower, upper, .. },
        ) = &narrow.fields[field]
        else {
            panic!("{:?}", narrow.fields[field])
        };
        assert!((lower - value).abs() < 1e-5 && (upper - value).abs() < 1e-5);
    }
    let MemberValue::Text { text } = &narrow.fields["key"] else {
        panic!("{:?}", narrow.fields["key"])
    };
    assert_eq!(text, "place:9500,1400,500");
}

#[test]
fn a_band_that_is_none_and_a_service_that_does_not_measure_are_refused() {
    /// Drives, and measures no width.
    struct Drives;
    impl DrivingService for Drives {
        fn drives(&self, _: &DrivingRequest) -> Result<Vec<Drive>, DrivingError> {
            Ok(Vec::new())
        }
    }
    let (project, services, told) = services(true);
    let error = measured_value(
        &services,
        &project,
        &id("hall"),
        "narrowest_width;band_to=1;band_from=1",
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("`band_to` is not above"), "{error}");
    assert!(told.asked.lock().unwrap().is_empty());

    let (project, mut services) = Model::default().object("hall", "space").services();
    services
        .register(DrivingServiceHandle::new(Arc::new(Drives)))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let error = measured_value(
        &services,
        &project,
        &id("hall"),
        "narrowest_width;band_to=2",
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("does not measure how narrow"), "{error}");
}
