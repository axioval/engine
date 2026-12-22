//! Walkability topology contract tests.
use axioval_engine::{
    LengthInterval, PassageAdmission, ServiceRegistry, StretchLimit, VerifiedWalkablePassage,
    VerticalConnector, VerticalConnectorKind, WalkabilityError, WalkabilityRegion,
    WalkabilityRegionId, WalkabilityRequest, WalkabilityRouteOutcome, WalkabilityService,
    WalkabilityServiceHandle, WalkabilitySnapshot, WalkableRise, WalkableStretch,
};
use axioval_ir::{Evidence, ObjectId, SourceId};
use std::sync::Arc;
fn oid(src: &str, id: &str) -> ObjectId {
    ObjectId::new(SourceId::new("test", src).unwrap(), id).unwrap()
}
fn ev(loc: &str) -> Evidence {
    Evidence::exact(SourceId::new("test", "geometry").unwrap(), loc)
}
fn rid(id: &str) -> WalkabilityRegionId {
    WalkabilityRegionId::new(id).unwrap()
}
fn req(src: &str) -> WalkabilityRequest {
    WalkabilityRequest::try_new(
        vec![oid(src, "space")],
        vec![oid(src, "door")],
        vec![oid(src, "wall")],
        0.9,
        None,
        true,
        false,
    )
    .unwrap()
}
fn region(id: &str, objs: Vec<ObjectId>) -> WalkabilityRegion {
    WalkabilityRegion::new(rid(id), objs)
}
fn edge(a: &str, b: &str, lo: f64, hi: f64) -> VerifiedWalkablePassage {
    VerifiedWalkablePassage::try_new(
        rid(a),
        rid(b),
        None,
        LengthInterval::try_new(lo, hi).unwrap(),
        ev("passage"),
    )
    .unwrap()
}
#[test]
fn request_is_deterministic_and_source_qualified() {
    let r = req("cad");
    let r2 = WalkabilityRequest::try_new(
        vec![oid("cad", "space"), oid("cad", "space")],
        vec![oid("cad", "door")],
        vec![oid("cad", "wall")],
        0.9,
        None,
        true,
        false,
    )
    .unwrap();
    assert_eq!(r, r2);
    assert_ne!(r, req("other"));
    assert_eq!(r.surfaces().len(), 1);
}
#[test]
fn request_rejects_invalid_width() {
    assert_eq!(
        WalkabilityRequest::try_new(
            vec![oid("cad", "space")],
            vec![],
            vec![],
            f64::NAN,
            None,
            false,
            false
        ),
        Err(WalkabilityError::InvalidMinimumWidth)
    );
}
fn snapshot(edges: Vec<VerifiedWalkablePassage>) -> WalkabilitySnapshot {
    WalkabilitySnapshot::try_new(
        req("cad"),
        vec![
            region("a", vec![oid("cad", "space")]),
            region("b", vec![oid("cad", "door")]),
        ],
        edges,
        ev("complete"),
    )
    .unwrap()
}
#[test]
fn possible_obstacles_name_requested_obstacles_only() {
    let wall = oid("cad", "wall");
    let declared = snapshot(vec![edge("a", "b", 0.0, 1.0)])
        .with_possible_obstacles(vec![wall.clone(), wall.clone()])
        .unwrap();
    assert_eq!(declared.possible_obstacles(), std::slice::from_ref(&wall));
    assert!(
        snapshot(vec![edge("a", "b", 0.0, 1.0)])
            .possible_obstacles()
            .is_empty()
    );
    assert_eq!(
        snapshot(vec![edge("a", "b", 0.0, 1.0)])
            .with_possible_obstacles(vec![oid("cad", "space")])
            .map(|_| ()),
        Err(WalkabilityError::UnexpectedMappedObject)
    );
}
/// An undecided surface is a requested one, and is named between two objects
/// only where a possible route could use it (#514).
#[test]
fn undecided_surfaces_are_requested_and_named_where_a_route_could_use_them() {
    let (space, door) = (oid("cad", "space"), oid("cad", "door"));
    let admit = |_: &VerifiedWalkablePassage| PassageAdmission::Admitted;
    let declared = |upper: f64| {
        snapshot(vec![edge("a", "b", 0.0, upper)])
            .with_undecided_surfaces([(space.clone(), "a tessellation".to_owned())])
            .unwrap()
    };
    let open = declared(1.0);
    assert_eq!(open.undecided_surfaces()[&space], "a tessellation");
    assert_eq!(
        open.undecided_surfaces_between(&door, &space, admit),
        Ok(vec![&space])
    );
    assert_eq!(
        open.undecided_surfaces_between(&door, &space, |_| PassageAdmission::Refused),
        Ok(Vec::new())
    );
    assert_eq!(
        declared(0.8).undecided_surfaces_between(&door, &space, admit),
        Ok(Vec::new())
    );
    assert_eq!(
        snapshot(vec![edge("a", "b", 0.0, 1.0)])
            .with_undecided_surfaces([(oid("cad", "wall"), String::new())])
            .map(|_| ()),
        Err(WalkabilityError::UnexpectedMappedObject)
    );
}
/// A surface step limit is absent unless stated, and a passage's step joins
/// two different requested surfaces (#532).
#[test]
fn a_surface_step_is_a_limit_on_the_request_and_a_fact_of_a_passage() {
    assert_eq!(req("cad").surface_step_metres(), None);
    let limited = req("cad").with_surface_step(0.0).unwrap();
    assert_eq!(limited.surface_step_metres(), Some(0.0));
    for bad in [-0.01, f64::NAN, f64::INFINITY] {
        assert_eq!(
            req("cad").with_surface_step(bad),
            Err(WalkabilityError::InvalidTolerance)
        );
    }
    let (space, wall) = (oid("cad", "space"), oid("cad", "wall"));
    for (other, height) in [(&space, 0.1), (&wall, 0.0), (&wall, f64::NAN)] {
        assert_eq!(
            WalkableRise::try_new([space.clone(), other.clone()], height),
            Err(WalkabilityError::InvalidStep)
        );
    }
    // A wall is no requested surface.
    let step = WalkableRise::try_new([wall.clone(), space.clone()], 0.1).unwrap();
    assert_eq!(step.surfaces(), &[space, wall]);
    assert_eq!(
        WalkabilitySnapshot::try_new(
            req("cad"),
            vec![region("a", vec![]), region("b", vec![])],
            vec![edge("a", "b", 0.0, 1.0).with_step(step)],
            ev("complete"),
        ),
        Err(WalkabilityError::InvalidStep)
    );
}
/// A doubt is named where an unproven passage could carry the route (#530).
#[test]
fn doubts_are_named_where_an_unproven_passage_could_carry_the_route() {
    let (space, door) = (oid("cad", "space"), oid("cad", "door"));
    let named = |lower: f64, upper: f64| {
        snapshot(vec![edge("a", "b", lower, upper).with_doubt("a sill")])
            .doubts_between(&space, &door, |_| PassageAdmission::Admitted)
            .unwrap()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(named(0.0, 1.0), ["a sill"]);
    assert!(named(1.0, 1.0).is_empty());
    assert!(named(0.0, 0.8).is_empty());
}
#[test]
fn width_bounds_make_routes_three_valued() {
    let from = oid("cad", "space");
    let to = oid("cad", "door");
    assert!(matches!(
        snapshot(vec![edge("a", "b", 1.0, 1.0)])
            .route_between(&from, &to)
            .unwrap(),
        WalkabilityRouteOutcome::Reachable(_)
    ));
    assert_eq!(
        snapshot(vec![edge("a", "b", 0.5, 0.8)])
            .route_between(&from, &to)
            .unwrap(),
        WalkabilityRouteOutcome::Unreachable
    );
    assert_eq!(
        snapshot(vec![edge("a", "b", 0.8, 1.0)])
            .route_between(&from, &to)
            .unwrap(),
        WalkabilityRouteOutcome::Indeterminate
    );
}
#[test]
fn snapshot_requires_complete_exact_evidence() {
    let mut e = ev("partial");
    e.exact = false;
    assert_eq!(
        WalkabilitySnapshot::try_new(req("cad"), vec![region("a", vec![])], vec![], e),
        Err(WalkabilityError::IncompleteEvidence)
    );
}
#[test]
fn snapshot_rejects_unknown_passage_endpoint() {
    assert_eq!(
        WalkabilitySnapshot::try_new(
            req("cad"),
            vec![region("a", vec![])],
            vec![edge("a", "missing", 1.0, 1.0)],
            ev("complete")
        ),
        Err(WalkabilityError::UnknownRegion)
    );
}
struct Fixed;
impl WalkabilityService for Fixed {
    fn snapshot(&self, r: &WalkabilityRequest) -> Result<WalkabilitySnapshot, WalkabilityError> {
        WalkabilitySnapshot::try_new(
            r.clone(),
            vec![region("only", vec![oid("cad", "space")])],
            vec![],
            ev("complete"),
        )
    }
}
#[test]
fn service_is_typed_and_request_bound() {
    let h = WalkabilityServiceHandle::new(Arc::new(Fixed));
    let mut services = ServiceRegistry::new();
    services.register(h.clone()).unwrap();
    assert!(services.get::<WalkabilityServiceHandle>().is_some());
    assert_eq!(h.snapshot(&req("cad")).unwrap().request(), &req("cad"));
}
struct Wrong;
impl WalkabilityService for Wrong {
    fn snapshot(&self, _: &WalkabilityRequest) -> Result<WalkabilitySnapshot, WalkabilityError> {
        WalkabilitySnapshot::try_new(
            req("wrong"),
            vec![region("only", vec![])],
            vec![],
            ev("complete"),
        )
    }
}
#[test]
fn service_rejects_another_request() {
    let h = WalkabilityServiceHandle::new(Arc::new(Wrong));
    assert_eq!(
        h.snapshot(&req("cad")),
        Err(WalkabilityError::ResponseRequestMismatch)
    );
}

#[test]
fn snapshot_rejects_unrequested_object_mapping() {
    let r = req("cad");
    let bad = region("a", vec![oid("cad", "other")]);
    assert_eq!(
        WalkabilitySnapshot::try_new(r, vec![bad], vec![], ev("complete")),
        Err(WalkabilityError::UnexpectedMappedObject)
    );
}

#[test]
fn snapshot_rejects_duplicate_passage() {
    let r = req("cad");
    let e = edge("a", "b", 1.2, 1.2);
    assert_eq!(
        WalkabilitySnapshot::try_new(
            r,
            vec![region("a", vec![]), region("b", vec![])],
            vec![e.clone(), e],
            ev("complete")
        ),
        Err(WalkabilityError::DuplicatePassage)
    );
}

#[test]
fn snapshot_enforces_portal_policy() {
    let r = WalkabilityRequest::try_new(
        vec![oid("cad", "space")],
        vec![oid("cad", "door")],
        vec![],
        1.0,
        None,
        false,
        true,
    )
    .unwrap();
    let e = VerifiedWalkablePassage::try_new(
        rid("a"),
        rid("b"),
        Some(oid("cad", "door")),
        LengthInterval::exact(1.2).unwrap(),
        ev("door"),
    )
    .unwrap();
    assert_eq!(
        WalkabilitySnapshot::try_new(
            r,
            vec![region("a", vec![]), region("b", vec![])],
            vec![e],
            ev("complete")
        ),
        Err(WalkabilityError::ForbiddenPortalPassage)
    );
}

fn stair() -> VerticalConnector {
    VerticalConnector::new(oid("cad", "stair"), VerticalConnectorKind::Stair)
}

#[test]
fn a_connector_has_one_kind() {
    assert_eq!(
        req("cad").with_connectors(vec![
            stair(),
            VerticalConnector::new(oid("cad", "stair"), VerticalConnectorKind::Ramp),
        ]),
        Err(WalkabilityError::ConflictingConnector)
    );
    let r = req("cad").with_connectors(vec![stair(), stair()]).unwrap();
    assert_eq!(r.connectors(), &[stair()]);
}

#[test]
fn a_passage_is_a_portal_or_a_connector_never_both() {
    let crossing = VerifiedWalkablePassage::try_new(
        rid("a"),
        rid("b"),
        Some(oid("cad", "door")),
        LengthInterval::try_new(1.0, 1.0).unwrap(),
        ev("passage"),
    )
    .unwrap();
    assert_eq!(
        crossing.with_connector(stair()),
        Err(WalkabilityError::PortalConnectorPassage)
    );
}

fn levels(request: WalkabilityRequest) -> Result<WalkabilitySnapshot, WalkabilityError> {
    WalkabilitySnapshot::try_new(
        request,
        vec![
            region("a", vec![oid("cad", "space")]),
            region("b", vec![oid("cad", "door")]),
        ],
        vec![edge("a", "b", 1.0, 1.0).with_connector(stair()).unwrap()],
        ev("complete"),
    )
}

#[test]
fn a_connector_passage_must_be_requested() {
    assert_eq!(
        levels(req("cad")),
        Err(WalkabilityError::ForbiddenConnectorPassage)
    );
    let ramp = VerticalConnector::new(oid("cad", "stair"), VerticalConnectorKind::Ramp);
    assert_eq!(
        levels(req("cad").with_connectors(vec![ramp]).unwrap()),
        Err(WalkabilityError::ForbiddenConnectorPassage)
    );
}

#[test]
fn forbidding_a_connector_kind_makes_a_route_through_it_unreachable() {
    let snapshot = levels(req("cad").with_connectors(vec![stair()]).unwrap()).unwrap();
    let (from, to) = (oid("cad", "space"), oid("cad", "door"));
    assert!(matches!(
        snapshot.route_between(&from, &to).unwrap(),
        WalkabilityRouteOutcome::Reachable(_)
    ));
    assert!(matches!(
        snapshot
            .route_between_avoiding(&from, &to, &[VerticalConnectorKind::Lift])
            .unwrap(),
        WalkabilityRouteOutcome::Reachable(_)
    ));
    assert_eq!(
        snapshot
            .route_between_avoiding(&from, &to, &[VerticalConnectorKind::Stair])
            .unwrap(),
        WalkabilityRouteOutcome::Unreachable
    );
}

#[test]
fn stated_clear_widths_name_requested_entrances_once() {
    let door = oid("cad", "door");
    let stated = req("cad")
        .with_stated_clear_widths([(door.clone(), 0.85)])
        .unwrap();
    assert_eq!(stated.stated_clear_width(&door), Some(0.85));
    assert_eq!(stated.stated_clear_width(&oid("cad", "space")), None);
    assert_ne!(stated, req("cad"));
    for bad in [
        vec![(oid("cad", "space"), 0.85)],
        vec![(door.clone(), 0.0)],
        vec![(door.clone(), f64::INFINITY)],
        vec![(door.clone(), 0.85), (door.clone(), 0.9)],
    ] {
        assert_eq!(
            req("cad").with_stated_clear_widths(bad),
            Err(WalkabilityError::InvalidStatedClearWidth)
        );
    }
}

/// `a` (the space) to `d` (the door) through `m`: `a`–`m` crosses the
/// gate, `m`–`d` climbs a stair; `x` (far), off to the side of `a`, lies
/// behind a crossing too narrow for the width.
fn chain() -> (WalkabilitySnapshot, VerifiedWalkablePassage) {
    let request = WalkabilityRequest::try_new(
        vec![oid("cad", "space"), oid("cad", "far")],
        vec![oid("cad", "door"), oid("cad", "gate"), oid("cad", "side")],
        vec![],
        0.9,
        None,
        true,
        false,
    )
    .unwrap()
    .with_connectors(vec![VerticalConnector::new(
        oid("cad", "stair"),
        VerticalConnectorKind::Stair,
    )])
    .unwrap();
    let gate = VerifiedWalkablePassage::try_new(
        rid("a"),
        rid("m"),
        Some(oid("cad", "gate")),
        LengthInterval::try_new(1.0, 1.0).unwrap(),
        ev("gate"),
    )
    .unwrap();
    let stair = edge("m", "d", 1.0, 1.0)
        .with_connector(VerticalConnector::new(
            oid("cad", "stair"),
            VerticalConnectorKind::Stair,
        ))
        .unwrap();
    let side = VerifiedWalkablePassage::try_new(
        rid("a"),
        rid("x"),
        Some(oid("cad", "side")),
        LengthInterval::try_new(0.0, 0.5).unwrap(),
        ev("side"),
    )
    .unwrap();
    let snapshot = WalkabilitySnapshot::try_new(
        request,
        vec![
            region("a", vec![oid("cad", "space")]),
            region("m", vec![oid("cad", "gate")]),
            region("d", vec![oid("cad", "door")]),
            region("x", vec![oid("cad", "far")]),
        ],
        vec![gate.clone(), stair, side],
        ev("complete"),
    )
    .unwrap();
    (snapshot, gate)
}

#[test]
fn a_rules_admission_narrows_both_graphs_three_valued() {
    let (snapshot, gate) = chain();
    let (from, to) = (oid("cad", "space"), oid("cad", "door"));
    let admit_all = |_: &VerifiedWalkablePassage| PassageAdmission::Admitted;
    assert!(matches!(
        snapshot
            .route_between_admitting(&from, &to, admit_all)
            .unwrap(),
        WalkabilityRouteOutcome::Reachable(_)
    ));
    // An undecided gate keeps the route possible, never definite.
    let undecided_gate = |passage: &VerifiedWalkablePassage| {
        if passage == &gate {
            PassageAdmission::Undecided
        } else {
            PassageAdmission::Admitted
        }
    };
    assert_eq!(
        snapshot
            .route_between_admitting(&from, &to, undecided_gate)
            .unwrap(),
        WalkabilityRouteOutcome::Indeterminate
    );
    assert!(
        snapshot
            .blocking_passages(&from, &to, undecided_gate)
            .unwrap()
            .is_empty()
    );
    // Forbidding stairs is a refusal: the stair is the cut, and the
    // narrow side crossing, which guards only `far`, is not part of it.
    assert_eq!(
        snapshot
            .route_between_avoiding(&from, &to, &[VerticalConnectorKind::Stair])
            .unwrap(),
        WalkabilityRouteOutcome::Unreachable
    );
    let no_stairs = |passage: &VerifiedWalkablePassage| {
        if passage.connector().is_some() {
            PassageAdmission::Refused
        } else {
            PassageAdmission::Admitted
        }
    };
    let blocking = snapshot.blocking_passages(&from, &to, no_stairs).unwrap();
    assert_eq!(blocking.len(), 1, "{blocking:?}");
    assert_eq!(
        blocking[0].connector().map(VerticalConnector::object),
        Some(&oid("cad", "stair"))
    );
    // The side crossing is too narrow for the width: it blocks `far`.
    let far = oid("cad", "far");
    let blocking = snapshot.blocking_passages(&from, &far, admit_all).unwrap();
    assert_eq!(blocking.len(), 1, "{blocking:?}");
    assert_eq!(blocking[0].portal(), Some(&oid("cad", "side")));
    assert_eq!(
        snapshot.blocking_passages(&from, &oid("cad", "nowhere"), admit_all),
        Err(WalkabilityError::ObjectUnavailable)
    );
}

#[test]
fn nothing_blocks_a_region_nothing_joins() {
    let snapshot = snapshot(vec![]);
    let admit_all = |_: &VerifiedWalkablePassage| PassageAdmission::Admitted;
    let (from, to) = (oid("cad", "space"), oid("cad", "door"));
    assert_eq!(
        snapshot
            .route_between_admitting(&from, &to, admit_all)
            .unwrap(),
        WalkabilityRouteOutcome::Unreachable
    );
    assert!(
        snapshot
            .blocking_passages(&from, &to, admit_all)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn tolerances_default_to_zero_and_must_be_finite_and_non_negative() {
    let request = req("cad");
    assert!(request.obstruction_depth_metres().abs() < f64::EPSILON);
    assert!(request.surface_gap_metres().abs() < f64::EPSILON);
    let request = request
        .with_obstruction_depth(0.01)
        .and_then(|request| request.with_surface_gap(0.05))
        .unwrap();
    assert!((request.obstruction_depth_metres() - 0.01).abs() < f64::EPSILON);
    assert!((request.surface_gap_metres() - 0.05).abs() < f64::EPSILON);
    assert_ne!(request, req("cad"));
    for bad in [-0.01, f64::NAN, f64::INFINITY] {
        assert_eq!(
            req("cad").with_obstruction_depth(bad),
            Err(WalkabilityError::InvalidTolerance)
        );
        assert_eq!(
            req("cad").with_surface_gap(bad),
            Err(WalkabilityError::InvalidTolerance)
        );
    }
}

#[test]
fn a_stretch_must_be_too_narrow_and_name_requested_objects() {
    let space = oid("cad", "space");
    let stretch = |obstacles: Vec<ObjectId>| {
        WalkableStretch::try_new(
            space.clone(),
            StretchLimit::Obstructed,
            [1.0, 2.0, 0.0],
            obstacles,
        )
        .unwrap()
    };
    let located = |lo: f64, hi: f64, stretch: WalkableStretch| {
        edge("a", "b", lo, hi).with_stretch(stretch).unwrap()
    };
    // Too narrow for the 0.9 m body, and the wall is a requested obstacle.
    let accepted = snapshot(vec![located(0.0, 0.8, stretch(vec![oid("cad", "wall")]))]);
    let found = accepted.passages()[0].stretch().unwrap();
    assert_eq!(found.surface(), &space);
    assert_eq!(found.limit(), StretchLimit::Obstructed);
    assert!(
        found
            .at()
            .iter()
            .zip([1.0, 2.0, 0.0])
            .all(|(at, expected)| (at - expected).abs() < f64::EPSILON)
    );
    assert_eq!(found.obstacles(), [oid("cad", "wall")]);
    assert_eq!(found.headroom(), None);
    let refused = |passage: VerifiedWalkablePassage| {
        WalkabilitySnapshot::try_new(
            req("cad"),
            vec![
                region("a", vec![oid("cad", "space")]),
                region("b", vec![oid("cad", "door")]),
            ],
            vec![passage],
            ev("complete"),
        )
    };
    // Wide enough for the body: not a stretch it cannot pass.
    assert_eq!(
        refused(located(0.0, 0.9, stretch(vec![]))),
        Err(WalkabilityError::InvalidStretch)
    );
    // An obstacle the request never named.
    assert_eq!(
        refused(located(0.0, 0.5, stretch(vec![oid("cad", "chair")]))),
        Err(WalkabilityError::InvalidStretch)
    );
    // A surface the request never named.
    let elsewhere =
        WalkableStretch::try_new(oid("cad", "hall"), StretchLimit::Narrow, [0.0; 3], vec![])
            .unwrap();
    assert_eq!(
        refused(located(0.0, 0.5, elsewhere)),
        Err(WalkabilityError::InvalidStretch)
    );
    // Never on a portal or a climb, and never unplaced.
    let portal = VerifiedWalkablePassage::try_new(
        rid("a"),
        rid("b"),
        Some(oid("cad", "door")),
        LengthInterval::try_new(0.0, 0.5).unwrap(),
        ev("crossing"),
    )
    .unwrap();
    assert_eq!(
        portal.with_stretch(stretch(vec![])),
        Err(WalkabilityError::InvalidStretch)
    );
    assert_eq!(
        located(0.0, 0.5, stretch(vec![])).with_connector(stair()),
        Err(WalkabilityError::InvalidStretch)
    );
    assert_eq!(
        WalkableStretch::try_new(
            space.clone(),
            StretchLimit::Narrow,
            [f64::NAN, 0.0, 0.0],
            vec![]
        ),
        Err(WalkabilityError::InvalidStretch)
    );
    // Only a low stretch states a headroom.
    let headroom = LengthInterval::try_new(1.8, 1.8).unwrap();
    assert_eq!(
        stretch(vec![]).with_headroom(headroom),
        Err(WalkabilityError::InvalidStretch)
    );
    let low = WalkableStretch::try_new(space, StretchLimit::Low, [0.0; 3], vec![])
        .unwrap()
        .with_headroom(headroom)
        .unwrap();
    assert_eq!(low.headroom(), Some(headroom));
    assert_eq!(StretchLimit::Low.as_str(), "low");
}
