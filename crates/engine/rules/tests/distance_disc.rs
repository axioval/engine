//! Distance from and to reach discs: the circle of a stated radius about an
//! object's placement point, whatever its body is (#482).
#![allow(missing_docs)]

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use axioval_engine::{
    Bounds3, CapabilityEvaluation, ConvexPlanRegion, GeometryFidelity, LineDistanceEvidence,
    LineDistanceRequest, LineProjection, NotEvaluatedReason, ObjectBounds, ProximityError,
    ProximityEvidence, ProximityRequest, ProximityService, ProximityServiceHandle, RuleCapability,
};
use axioval_ir::contract::ParameterValue;
use axioval_ir::{Evidence, ObjectId, PropertyValue, QuantityDimension};
use axioval_rules::Distance;
use common::doors::{Doors, hinged};
use common::{
    Model, findings, kind, number, property, rule, selector, source, string, unevaluated,
};

const CAPABILITY: &str = "axioval:capability.distance";

/// The template held to the implementation it replaced, which reads the
/// same distances; a missing radius is the template's alone.
static HELD: common::Held = common::Held(&Distance, &axioval_rules::reference::Distance);

type PlanBox = ([f64; 2], [f64; 2]);

/// Plan boxes per object, their distance to a point measured exactly; and
/// those that surely hold an object that is not measured.
#[derive(Default)]
struct Boxes(BTreeMap<String, PlanBox>, BTreeMap<String, Vec<PlanBox>>);

impl ProximityService for Boxes {
    fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        let (low, high) = self
            .0
            .get(&object.local_id)
            .ok_or(ProximityError::Unavailable)?;
        ObjectBounds::try_new(
            object.clone(),
            Bounds3::try_new([low[0], low[1], 0.0], [high[0], high[1], 1.0])?,
            GeometryFidelity::Exact,
        )
    }

    fn enclosing_boxes(&self, object: &ObjectId) -> Result<Vec<Bounds3>, ProximityError> {
        match self.1.get(&object.local_id) {
            Some(boxes) => boxes
                .iter()
                .map(|(low, high)| Bounds3::try_new([low[0], low[1], 0.0], [high[0], high[1], 1.0]))
                .collect(),
            None => Ok(vec![self.bounds(object)?.enclosing()]),
        }
    }

    fn measure_proximity(&self, _: &ProximityRequest) -> Result<ProximityEvidence, ProximityError> {
        panic!("a disc is measured from its centre")
    }

    fn measure_line_distance(
        &self,
        request: &LineDistanceRequest,
    ) -> Result<LineDistanceEvidence, ProximityError> {
        assert_eq!(request.projection(), LineProjection::Plan);
        assert_eq!(request.start(), request.end());
        let object = request.object();
        let (low, high) = self
            .0
            .get(&object.local_id)
            .ok_or(ProximityError::Unavailable)?;
        let [x, y, _] = request.start().lower();
        let plan =
            ConvexPlanRegion::try_new(vec![*low, [high[0], low[1]], *high, [low[0], high[1]]])
                .unwrap();
        let distance = plan.distance_to([x, y]);
        LineDistanceEvidence::try_new(
            request.clone(),
            distance,
            distance,
            Evidence::exact(source(), format!("line:{}", object.local_id)),
        )
    }
}

fn metres(value: f64) -> PropertyValue {
    PropertyValue::Quantity {
        value,
        dimension: QuantityDimension::Length,
    }
}

/// Crane `a` at the origin, turned by 37°, sweeps 10 m; crane `b` at
/// (24, 32), 40 m away, sweeps 5 m; `mute` states nothing. Container `near`
/// stands 2 m beyond `a`'s circle, `under` in it, `far` 80 m off. Door `d`
/// hinged at (0, 15) sweeps 1 m from +x to -y, 4 m beyond `a`'s circle.
fn site() -> (Model, Doors, Boxes) {
    let model = Model::default()
        .object("a", "crane")
        .object("b", "crane")
        .object("mute", "mute")
        .object("near", "container")
        .object("under", "yard")
        .object("far", "yard")
        .object("d", "door")
        .value("a", "Pset", "Jib", metres(10.0))
        .value("b", "Pset", "Jib", metres(5.0));
    let frames = Doors::default()
        .placed("a", [0.0, 0.0, 3.0], 37.0)
        .placed("b", [24.0, 32.0, 0.0], 0.0)
        .placed("mute", [0.0, 50.0, 0.0], 0.0)
        .door(
            "d",
            vec![hinged(
                [0.0, 15.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, -1.0, 0.0],
                1.0,
                false,
            )],
            1.0,
            None,
        );
    let boxes = Boxes(
        BTreeMap::from([
            ("near".to_owned(), ([12.0, -1.0], [14.0, 1.0])),
            ("under".to_owned(), ([4.0, -1.0], [6.0, 1.0])),
            ("far".to_owned(), ([90.0, -1.0], [91.0, 1.0])),
        ]),
        BTreeMap::new(),
    );
    (model, frames, boxes)
}

fn run_with(
    capability: &dyn RuleCapability,
    subjects: &str,
    counterparts: &str,
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    run_in(site(), capability, (subjects, counterparts), parameters)
}

fn run_in(
    (model, frames, boxes): (Model, Doors, Boxes),
    capability: &dyn RuleCapability,
    (subjects, counterparts): (&str, &str),
    parameters: Vec<(&str, ParameterValue)>,
) -> CapabilityEvaluation {
    let mut all = vec![
        ("counterparts", selector(kind(counterparts))),
        ("projection", string("horizontal")),
        ("mode", string("none_closer_than")),
    ];
    all.extend(parameters);
    let (proximity, frames) = (Arc::new(boxes), frames.handle());
    model.evaluate_measured(
        capability,
        &rule(CAPABILITY, kind(subjects), all),
        move |services| {
            services
                .register(ProximityServiceHandle::new(proximity.clone()))
                .unwrap();
            services.register(frames.clone()).unwrap();
        },
    )
}

fn disc(side: &str) -> Vec<(&'static str, ParameterValue)> {
    let (extent, radius) = match side {
        "subject" => ("subject_extent", "subject_radius_property"),
        _ => ("counterpart_extent", "counterpart_radius_property"),
    };
    vec![
        (extent, string("disc")),
        (radius, property(Some("Pset"), "Jib")),
    ]
}

fn at_least(
    minimum: f64,
    discs: Vec<(&'static str, ParameterValue)>,
) -> Vec<(&'static str, ParameterValue)> {
    let mut parameters = vec![("minimum_metres", number(minimum))];
    parameters.extend(discs);
    parameters
}

#[test]
fn containers_keep_clear_of_the_circle_a_jib_sweeps() {
    // 2 m from the circle: at the minimum it passes, above it is found.
    for (minimum, found) in [(2.0, false), (2.5, true)] {
        let outcome = run_with(
            &HELD,
            "container",
            "crane",
            at_least(minimum, disc("counterpart")),
        );
        assert!(unevaluated(&outcome).is_empty(), "{outcome:#?}");
        assert_eq!(!findings(&outcome).is_empty(), found, "{outcome:#?}");
        if found {
            let message = &findings(&outcome)[0].1;
            assert!(
                message.contains("/a at horizontal distance 2.0000 m"),
                "{message}"
            );
        }
    }
    // From the crane's side the same distance.
    let outcome = run_with(&HELD, "crane", "container", at_least(2.5, disc("subject")));
    assert_eq!(common::flagged(&outcome), ["a"]);
    // What stands under the jib is at no distance from its circle.
    let outcome = run_with(&HELD, "crane", "yard", at_least(0.1, disc("subject")));
    let found = findings(&outcome);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .1
            .contains("/under at horizontal distance 0.0000 m"),
        "{found:?}"
    );
}

/// A shed that cannot be measured leaves the crane open only where a box it
/// surely lies in comes within the minimum of the jib's circle (#569).
#[test]
fn an_unmeasured_body_matters_to_a_disc_only_where_its_box_reaches() {
    let (reached, clear) = (([11.0, -1.0], [12.0, 1.0]), ([30.0, -30.0], [31.0, -29.0]));
    for (boxes, open) in [
        (Some(vec![clear]), false),
        (Some(vec![reached]), true),
        (Some(vec![clear, reached]), true),
        (None, true),
    ] {
        let (model, frames, mut plan) = site();
        if let Some(boxes) = boxes.clone() {
            plan.1.insert("shed".into(), boxes);
        }
        let outcome = run_in(
            (model.object("shed", "shed"), frames, plan),
            &HELD,
            ("crane", "shed"),
            at_least(2.5, disc("subject")),
        );
        assert!(findings(&outcome).is_empty(), "{outcome:#?}");
        let left: Vec<String> = unevaluated(&outcome)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        assert_eq!(left.contains(&"a".to_owned()), open, "{boxes:?}: {left:?}");
        assert!(left.contains(&"shed".to_owned()), "{left:?}");
    }
}

#[test]
fn two_circles_are_apart_by_their_centres_less_both_radii() {
    // 40 m between the centres, 15 m of radii.
    let both = || {
        let mut both = disc("subject");
        both.extend(disc("counterpart"));
        both
    };
    let outcome = run_with(&HELD, "crane", "crane", at_least(25.0, both()));
    assert!(findings(&outcome).is_empty() && unevaluated(&outcome).is_empty());
    let outcome = run_with(&HELD, "crane", "crane", at_least(25.5, both()));
    let found = findings(&outcome);
    assert_eq!(common::flagged(&outcome), ["a", "b"]);
    assert!(
        found[0].1.contains("horizontal distance 25.0000 m"),
        "{found:?}"
    );
}

#[test]
fn a_circle_is_measured_to_a_door_swing() {
    let mut extents = disc("subject");
    extents.push(("counterpart_extent", string("leaf_swing")));
    let outcome = run_with(&HELD, "crane", "door", at_least(4.5, extents.clone()));
    // `a` is 4 m from the leaf's sweep, `b` farther.
    let found = findings(&outcome);
    assert_eq!(common::flagged(&outcome), ["a"], "{found:?}");
    assert!(
        found[0].1.contains("horizontal distance 4.0000 m"),
        "{found:?}"
    );
    let outcome = run_with(&HELD, "crane", "door", at_least(3.9, extents));
    assert!(findings(&outcome).is_empty() && unevaluated(&outcome).is_empty());
}

#[test]
fn a_subject_stating_no_radius_is_one_finding() {
    let outcome = run_with(
        &Distance,
        "mute",
        "container",
        at_least(1.0, disc("subject")),
    );
    assert_eq!(
        findings(&outcome),
        [(
            "mute".to_owned(),
            "missing value: its Pset.Jib is not stated".to_owned()
        )]
    );
    assert!(unevaluated(&outcome).is_empty(), "{outcome:#?}");
}

#[test]
fn a_counterpart_stating_no_radius_leaves_the_subject_open() {
    let outcome = run_with(
        &HELD,
        "container",
        "mute",
        at_least(1.0, disc("counterpart")),
    );
    assert!(findings(&outcome).is_empty(), "{outcome:#?}");
    assert_eq!(
        unevaluated(&outcome),
        [
            ("near".to_owned(), NotEvaluatedReason::IncompleteEvidence),
            ("mute".to_owned(), NotEvaluatedReason::IncompleteEvidence)
        ]
    );
}

#[test]
fn a_radius_known_to_an_interval_widens_the_distance() {
    let (_, frames, boxes) = site();
    let interval = PropertyValue::Measured {
        lower: 9.0,
        upper: 10.0,
        dimension: Some(QuantityDimension::Length),
    };
    let model = Model::default()
        .object("a", "crane")
        .object("near", "container")
        .value("a", "Pset", "Jib", interval);
    let (proximity, frames) = (Arc::new(boxes), frames.handle());
    let run = |minimum: f64| {
        let mut parameters = vec![
            ("counterparts", selector(kind("crane"))),
            ("projection", string("horizontal")),
            ("mode", string("none_closer_than")),
        ];
        parameters.extend(at_least(minimum, disc("counterpart")));
        let (proximity, frames) = (proximity.clone(), frames.clone());
        model.clone().evaluate_measured(
            &HELD,
            &rule(CAPABILITY, kind("container"), parameters),
            move |services| {
                services
                    .register(ProximityServiceHandle::new(proximity.clone()))
                    .unwrap();
                services.register(frames.clone()).unwrap();
            },
        )
    };
    // Between 2 and 3 m from the circle.
    let passed = run(2.0);
    assert!(findings(&passed).is_empty() && unevaluated(&passed).is_empty());
    let open = run(2.5);
    assert!(findings(&open).is_empty());
    assert_eq!(
        unevaluated(&open),
        [("near".to_owned(), NotEvaluatedReason::IncompleteEvidence)]
    );
    assert!(
        open.not_evaluated_outcomes()[0]
            .message()
            .contains("between 2.0000 and 3.0000 m to test:model/a straddles"),
        "{open:#?}"
    );
    assert_eq!(common::flagged(&run(3.5)), ["near"]);
}

#[test]
fn a_disc_is_declared_with_its_radius_and_in_plan() {
    let refused = |parameters: Vec<(&'static str, ParameterValue)>| {
        let outcome = run_with(&HELD, "container", "crane", at_least(1.0, parameters));
        assert_eq!(
            unevaluated(&outcome),
            [("near".to_owned(), NotEvaluatedReason::InvalidDeclaration)]
        );
        outcome.not_evaluated_outcomes()[0].message().to_owned()
    };
    assert_eq!(
        refused(vec![("subject_extent", string("disc"))]),
        "`subject_extent` `disc` needs `subject_radius_property`"
    );
    assert_eq!(
        refused(vec![(
            "counterpart_radius_property",
            property(Some("Pset"), "Jib")
        )]),
        "`counterpart_radius_property` applies only to `counterpart_extent` `disc`"
    );
    let mut spatial = disc("counterpart");
    spatial.push(("projection", string("minimum_3d")));
    assert_eq!(
        refused(spatial),
        "a `disc` extent is a plan footprint: declare `projection` `horizontal`"
    );
}
