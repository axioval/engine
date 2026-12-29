//! `route_legs` (#634) over a service that answers as told: what is asked of
//! it, how its answer reads, and what an undecided target leaves open.
#![allow(missing_docs)]

mod common;

use std::sync::{Arc, Mutex};

use axioval_engine::{
    CapabilityRegistry, CentrePlacement, ElevationInterval, FarthestPointEvidence,
    FarthestPointOutcome, FarthestPointRequest, LegEntrance, LengthInterval, MeasuredMember,
    Measurement, MemberValue, MetricPoint, MetricRouteOutcome, MetricRouteRequest,
    MetricRoutingError, MetricRoutingService, MetricRoutingServiceHandle, PlanCentre, PlanLength,
    PlanRectangle, PlanSpan, PlanSpanError, PlanSpanService, PlanSpanServiceHandle, RouteLeg,
    RouteLegs, RouteLegsRequest, VerticalExtent, VerticalExtentError, VerticalExtentService,
    VerticalExtentServiceHandle, measured_members,
};
use axioval_ir::{Evidence, ObjectId};
use common::{Model, id, source};

/// A house in which every object's centre lies as far along x as its name
/// says, and every walk leads through the door `mid`.
#[derive(Default)]
struct Told {
    asked: Mutex<Vec<RouteLegsRequest>>,
}

fn exact(locator: &str) -> Evidence {
    Evidence::exact(source(), locator)
}

fn along(object: &ObjectId) -> f64 {
    let digits: String = object
        .local_id
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap()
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

    fn measure_centre(&self, object: &ObjectId) -> Result<PlanCentre, PlanSpanError> {
        PlanCentre::try_new(
            object.clone(),
            [along(object), 0.0],
            0.0,
            CentrePlacement::Inside,
            exact("centre"),
        )
    }

    fn measure_rectangle(&self, _: &ObjectId) -> Result<PlanRectangle, PlanSpanError> {
        unreachable!("no rectangle is asked for")
    }
}

impl VerticalExtentService for Told {
    fn measure_vertical_extent(
        &self,
        object: &ObjectId,
    ) -> Result<VerticalExtent, VerticalExtentError> {
        VerticalExtent::try_new(
            object.clone(),
            ElevationInterval::exact(0.0).unwrap(),
            ElevationInterval::exact(2.0).unwrap(),
            exact("extent"),
        )
    }
}

fn length(low: f64, high: f64) -> LengthInterval {
    LengthInterval::try_new(low, high).unwrap()
}

impl MetricRoutingService for Told {
    fn route(&self, _: &MetricRouteRequest) -> Result<MetricRouteOutcome, MetricRoutingError> {
        unreachable!("no single route is asked for")
    }

    fn climbs_connectors(&self) -> bool {
        true
    }

    fn farthest_point(
        &self,
        request: &FarthestPointRequest,
    ) -> Result<FarthestPointOutcome, MetricRoutingError> {
        Ok(FarthestPointOutcome::Bounded(
            FarthestPointEvidence::try_new(
                length(9.0, 9.0),
                MetricPoint::try_new(request.region().clone(), [1.0, 0.0, 0.0])?,
                true,
                exact("farthest"),
            )?,
        ))
    }

    /// To the nearest target by its place: 3 m in the space, then 6 m past the
    /// door, one way for 5 m with one target and 4 m with more.
    fn route_legs(&self, request: &RouteLegsRequest) -> Result<RouteLegs, MetricRoutingError> {
        self.asked.lock().unwrap().push(request.clone());
        let target = (0..request.targets.len()).min_by(|&a, &b| {
            let at = |index: usize| request.targets[index].coordinates_metres()[0];
            at(a).total_cmp(&at(b))
        });
        let one_way = if request.targets.len() > 1 { 1.0 } else { 2.0 };
        let leg = RouteLeg {
            object: id("room1"),
            climbs: false,
            entrance: None,
            length: length(3.0, 3.0),
            one_way: length(3.0, 3.0),
            width: Ok(None),
            step: 0.0,
            rise: 0.0,
            plan_length: 3.0,
            turn: 0.0,
            start: [1.0, 0.0, 0.0],
            end: [4.0, 0.0, 0.0],
        };
        Ok(RouteLegs {
            request: request.clone(),
            target,
            legs: vec![
                leg.clone(),
                RouteLeg {
                    object: id("hall2"),
                    entrance: Some(LegEntrance {
                        object: id("mid4"),
                        width: (0.0, 1.0),
                    }),
                    length: length(6.0, 6.0),
                    one_way: length(one_way, one_way),
                    width: Ok(Some((1.5, 1.5))),
                    turn: std::f64::consts::FRAC_PI_2,
                    start: leg.end,
                    end: [4.0, 6.0, 0.0],
                    ..leg
                },
            ],
            evidence: exact("walk"),
        })
    }
}

fn ask(kinds: &[(&str, &str)], list: &str) -> (Result<Vec<MeasuredMember>, String>, Arc<Told>) {
    let mut model = Model::default();
    for (object, kind) in kinds {
        model = model.object(object, kind);
    }
    let (project, mut services) = model.services();
    let told = Arc::new(Told::default());
    services
        .register(MetricRoutingServiceHandle::new(told.clone()))
        .unwrap();
    services
        .register(PlanSpanServiceHandle::new(told.clone()))
        .unwrap();
    services
        .register(VerticalExtentServiceHandle::new(told.clone()))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    let found = measured_members(&services, &id("room1"), list).map_err(|error| error.to_string());
    (found, told)
}

const HOUSE: [(&str, &str); 5] = [
    ("room1", "space"),
    ("hall2", "space"),
    ("mid4", "door"),
    ("out8", "exit"),
    ("out9", "exit"),
];

const WALK: &str = "walking_height=2;walking_step=0.02";

fn bounds(member: &MeasuredMember, field: &str) -> Option<(f64, f64)> {
    match &member.fields[field] {
        MemberValue::Measured(
            Measurement::Rounded { lower, upper, .. }
            | Measurement::Cited { lower, upper, .. }
            | Measurement::Value { lower, upper, .. },
        ) => Some((*lower, *upper)),
        MemberValue::Measured(Measurement::Absent { .. }) => None,
        other => panic!("{field}: {other:?}"),
    }
}

#[test]
fn each_leg_states_what_it_passes_as_exactly_as_the_walk() {
    let (found, told) = ask(
        &HOUSE,
        &format!("route_legs;to=exit;turn=45;stair_length=horizontal-plus-vertical;{WALK}"),
    );
    let found = found.unwrap();
    let asked = told.asked.lock().unwrap();
    let [request] = &asked[..] else {
        panic!("{asked:?}")
    };
    // From the farthest point, to both exits, once.
    assert_eq!(request.origin.subject(), &id("room1"));
    assert_eq!(request.targets.len(), 2);
    assert!((request.turn.unwrap() - std::f64::consts::FRAC_PI_4).abs() < 1e-12);
    let [room, hall] = &found[..] else {
        panic!("{found:?}")
    };
    assert!(found.iter().all(|leg| leg.exact && leg.certain));
    assert_eq!(bounds(hall, "walked"), Some((9.0, 9.0)));
    assert_eq!(bounds(hall, "one_way"), Some((1.0, 1.0)));
    assert_eq!(bounds(room, "width"), None);
    assert_eq!(bounds(room, "entrance_width"), None);
    // A leaf nobody measured: a bound, and no rounding.
    assert!(matches!(
        hall.fields["entrance_width"],
        MemberValue::Measured(Measurement::Cited { lower: 0.0, .. })
    ));
    let truth = |leg: &MeasuredMember, field: &str| match &leg.fields[field] {
        MemberValue::Truth { value, .. } => *value,
        other => panic!("{other:?}"),
    };
    assert!(truth(room, "own") && !truth(hall, "own"));
    assert!(!truth(room, "last") && truth(hall, "last"));
}

#[test]
fn walks_start_at_the_doors_the_space_has() {
    let model = [HOUSE.as_slice(), &[("side7", "door")]].concat();
    let mut drawn = Model::default();
    for (object, kind) in model {
        drawn = drawn.object(object, kind);
    }
    let (project, mut registry) = drawn
        .edge("bounds", "room1", "mid4")
        .edge("bounds", "hall2", "side7")
        .services();
    let told = Arc::new(Told::default());
    registry
        .register(MetricRoutingServiceHandle::new(told.clone()))
        .unwrap();
    registry
        .register(PlanSpanServiceHandle::new(told.clone()))
        .unwrap();
    registry
        .register(VerticalExtentServiceHandle::new(told.clone()))
        .unwrap();
    axioval_rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut registry, &project);
    let list = format!("route_legs;to=exit;doors=door;door_path=bounds:forward;{WALK}");
    assert_eq!(
        measured_members(&registry, &id("room1"), &list)
            .unwrap()
            .len(),
        2
    );
    let asked = told.asked.lock().unwrap();
    assert_eq!(asked[0].origin.subject(), &id("mid4"));
    assert_eq!(asked.len(), 1);
}

/// Every walk of the service leads over the room first; one leading nowhere may
/// lead anywhere.
#[test]
fn the_ways_passing_are_as_exact_as_the_walks() {
    let (found, told) = ask(&HOUSE, &format!("passing_routes;from=space;to=exit;{WALK}"));
    let found = found.unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|way| way.exact && way.certain));
    assert_eq!(bounds(&found[0], "leg"), Some((1.0, 1.0)));
    assert_eq!(bounds(&found[0], "walked"), Some((0.0, 0.0)));
    // One walk for each space, however often it is read.
    assert_eq!(told.asked.lock().unwrap().len(), 2);
    let (open, _) = ask(&HOUSE, &format!("passing_routes;from=space;to=gate;{WALK}"));
    let open = open.unwrap();
    assert_eq!(open.len(), 2);
    assert!(open.iter().all(|way| !way.certain));
    assert!(matches!(
        &open[0].fields["leg"],
        MemberValue::Undecided { .. }
    ));
}

#[test]
fn a_walk_to_nowhere_is_refused() {
    let (found, _) = ask(&HOUSE, &format!("route_legs;to=gate;{WALK}"));
    let why = found.unwrap_err();
    assert!(why.contains("nothing is selected for the walk"), "{why}");
    let (found, _) = ask(&HOUSE, &format!("route_legs;to=exit;doors=door;{WALK}"));
    let why = found.unwrap_err();
    assert!(why.contains("only with `door_path`"), "{why}");
}
