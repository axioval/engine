//! Free-space evidence and typed host-service contract tests.

use axioval_engine::{
    AreaInterval, BoxClearance, ClearanceOutcome, ClearancePlacementEvidence, ClearanceRequest,
    ClearanceShape, CompleteClearanceEvidence, CompletePlacementEvidence, CompleteSupportEvidence,
    ContainmentEvidence, ContainmentOutcome, ContainmentRequest, CylinderClearance, ElevationBand,
    FrameOffsetPlacement, FreeAreaEvidence, FreeAreaRequest, FreeSpaceError, FreeSpaceService,
    FreeSpaceServiceHandle, MetricDirection, MetricFrame, MetricPoint, MobilityProfile,
    ObstructionEvidence, PlacementDomain, PlacementOrientation, PlacementOutcome, PlacementRequest,
    PlacementShape, ServiceRegistry, SignedDistanceInterval, SupportCoverageEvidence,
    SupportCoverageOutcome, SupportCoverageRequest, SupportedPlacement, ThresholdVerdict,
    UnmeasuredObstacles,
};
use axioval_ir::{Evidence, ObjectId, SourceId};
use std::sync::Arc;

fn object(doc: &str, local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("test", doc).unwrap(), local).unwrap()
}
fn point(doc: &str, local: &str) -> MetricPoint {
    MetricPoint::try_new(object(doc, local), [0.0, 0.0, 0.0]).unwrap()
}
fn evidence(locator: &str) -> Evidence {
    Evidence::exact(SourceId::new("test", "geometry").unwrap(), locator)
}
fn profile() -> MobilityProfile {
    MobilityProfile::try_new(0.4, 1.8, 0.05, 0.08).unwrap()
}
fn request(doc: &str, local: &str) -> ClearanceRequest {
    let frame = MetricFrame::try_new(
        point(doc, local),
        MetricDirection::try_new([1.0, 0.0, 0.0]).unwrap(),
        MetricDirection::try_new([0.0, 1.0, 0.0]).unwrap(),
        MetricDirection::try_new([0.0, 0.0, 1.0]).unwrap(),
    )
    .unwrap();
    ClearanceRequest::new(
        frame,
        ClearanceShape::Box(BoxClearance::try_new(1.5, 1.2, 2.0).unwrap()),
        vec![object(doc, "wall")],
    )
}

fn placement_request(doc: &str, local: &str) -> PlacementRequest {
    PlacementRequest::new(
        object(doc, local),
        placement_shape(),
        vec![object(doc, "wall")],
    )
}

/// A box fixed to the identity axes, which every anchor in these tests uses.
fn placement_shape() -> PlacementShape {
    PlacementShape::Box {
        shape: BoxClearance::try_new(1.5, 1.2, 2.0).unwrap(),
        orientation: PlacementOrientation::Fixed(placement_frame("cad", "door")),
    }
}

fn any_box() -> PlacementShape {
    PlacementShape::Box {
        shape: BoxClearance::try_new(1.5, 1.2, 2.0).unwrap(),
        orientation: PlacementOrientation::Any,
    }
}

fn quarter_turn(doc: &str, local: &str) -> MetricFrame {
    MetricFrame::try_new(
        point(doc, local),
        direction([0.0, 1.0, 0.0]),
        direction([-1.0, 0.0, 0.0]),
        direction([0.0, 0.0, 1.0]),
    )
    .unwrap()
}

#[test]
fn fixed_orientation_witness_must_follow_the_fixed_axes() {
    let r = placement_request("cad", "room");
    assert_eq!(
        ClearancePlacementEvidence::try_new(
            r.clone(),
            quarter_turn("cad", "room"),
            evidence("rotated")
        ),
        Err(FreeSpaceError::PlacementOrientationMismatch)
    );
    assert!(
        ClearancePlacementEvidence::try_new(r, placement_frame("cad", "room"), evidence("aligned"))
            .is_ok()
    );
}

#[test]
fn any_orientation_accepts_a_rotated_witness() {
    let r = PlacementRequest::new(object("cad", "room"), any_box(), vec![]);
    assert!(
        ClearancePlacementEvidence::try_new(r, quarter_turn("cad", "room"), evidence("rotated"))
            .is_ok()
    );
}

#[test]
fn cylinder_placement_carries_no_orientation() {
    let shape = PlacementShape::Cylinder(CylinderClearance::try_new(0.75, 2.0).unwrap());
    assert_eq!(shape.orientation(), None);
    let r = PlacementRequest::new(object("cad", "room"), shape, vec![]);
    assert!(
        ClearancePlacementEvidence::try_new(r, quarter_turn("cad", "room"), evidence("any"))
            .is_ok()
    );
}

#[test]
fn frame_offset_box_must_be_fixed_to_the_anchor_axes() {
    for shape in [
        any_box(),
        PlacementShape::Box {
            shape: BoxClearance::try_new(1.5, 1.2, 2.0).unwrap(),
            orientation: PlacementOrientation::Fixed(quarter_turn("cad", "door")),
        },
    ] {
        assert_eq!(
            PlacementRequest::new_in_domain(
                object("cad", "room"),
                shape,
                vec![],
                relative_domain("cad"),
            ),
            Err(FreeSpaceError::OrientationDomainConflict)
        );
    }
}

fn direction(components: [f64; 3]) -> MetricDirection {
    MetricDirection::try_new(components).unwrap()
}

fn placement_frame(doc: &str, local: &str) -> MetricFrame {
    MetricFrame::try_new(
        point(doc, local),
        MetricDirection::try_new([1.0, 0.0, 0.0]).unwrap(),
        MetricDirection::try_new([0.0, 1.0, 0.0]).unwrap(),
        MetricDirection::try_new([0.0, 0.0, 1.0]).unwrap(),
    )
    .unwrap()
}

#[test]
fn obstacle_candidates_are_deterministic_and_source_qualified() {
    let frame = request("cad", "door").frame().clone();
    let a = object("a", "wall");
    let b = object("b", "wall");
    let req = ClearanceRequest::new(
        frame,
        ClearanceShape::Box(BoxClearance::try_new(1.0, 1.0, 1.0).unwrap()),
        vec![b.clone(), a.clone(), a.clone()],
    );
    assert_eq!(req.obstacles(), &[a, b]);
}

#[test]
fn area_bounds_compare_to_minimum_without_guessing() {
    let bounded = AreaInterval::try_new(8.0, 12.0).unwrap();
    assert_eq!(
        bounded.compare_minimum(7.0).unwrap(),
        ThresholdVerdict::Satisfied
    );
    assert_eq!(
        bounded.compare_minimum(13.0).unwrap(),
        ThresholdVerdict::Violated
    );
    assert_eq!(
        bounded.compare_minimum(10.0).unwrap(),
        ThresholdVerdict::Indeterminate
    );
}

#[test]
fn invalid_area_bounds_fail_closed() {
    assert_eq!(
        AreaInterval::try_new(3.0, 2.0),
        Err(FreeSpaceError::InvalidAreaInterval)
    );
    assert_eq!(
        AreaInterval::try_new(0.0, f64::NAN),
        Err(FreeSpaceError::InvalidAreaInterval)
    );
}

#[test]
fn frame_rejects_parallel_axes() {
    let result = MetricFrame::try_new(
        point("cad", "door"),
        MetricDirection::try_new([1.0, 0.0, 0.0]).unwrap(),
        MetricDirection::try_new([2.0, 0.0, 0.0]).unwrap(),
        MetricDirection::try_new([0.0, 0.0, 1.0]).unwrap(),
    );
    assert_eq!(result, Err(FreeSpaceError::InvalidMetricFrame));
}

#[test]
fn frame_rejects_left_handed_axes() {
    assert_eq!(
        MetricFrame::try_new(
            point("cad", "door"),
            MetricDirection::try_new([1.0, 0.0, 0.0]).unwrap(),
            MetricDirection::try_new([0.0, 1.0, 0.0]).unwrap(),
            MetricDirection::try_new([0.0, 0.0, -1.0]).unwrap(),
        ),
        Err(FreeSpaceError::InvalidMetricFrame)
    );
}

#[test]
fn shapes_reject_non_finite_or_non_positive_dimensions() {
    assert_eq!(
        BoxClearance::try_new(0.0, 1.0, 1.0),
        Err(FreeSpaceError::InvalidClearanceShape)
    );
    assert_eq!(
        BoxClearance::try_new(1.0, f64::INFINITY, 1.0),
        Err(FreeSpaceError::InvalidClearanceShape)
    );
}

#[test]
fn source_qualified_clearance_subjects_do_not_collapse() {
    assert_ne!(
        request("architect", "door-7"),
        request("proprietary-cad", "door-7")
    );
}

#[test]
fn clear_requires_exact_complete_evidence() {
    let mut approximate = evidence("partial-scene");
    approximate.exact = false;
    assert_eq!(
        CompleteClearanceEvidence::try_new(request("cad", "door"), approximate),
        Err(FreeSpaceError::IncompleteClearanceEvidence)
    );
}

#[test]
fn obstruction_requires_an_exact_nonempty_witness() {
    let req = request("cad", "door");
    assert_eq!(
        ObstructionEvidence::try_new(req.clone(), vec![], evidence("collision")),
        Err(FreeSpaceError::EmptyObstructionEvidence)
    );
    let hit = ObstructionEvidence::try_new(req, vec![object("cad", "wall")], evidence("collision"))
        .unwrap();
    assert_eq!(hit.blockers(), &[object("cad", "wall")]);
    assert_eq!(
        ObstructionEvidence::try_new(
            request("cad", "door"),
            vec![object("cad", "not-selected")],
            evidence("wrong-candidate"),
        ),
        Err(FreeSpaceError::UnexpectedObstacleEvidence)
    );
}

#[derive(Clone)]
struct DeterministicFreeSpace;
impl FreeSpaceService for DeterministicFreeSpace {
    fn assess_clearance(&self, req: &ClearanceRequest) -> Result<ClearanceOutcome, FreeSpaceError> {
        Ok(ClearanceOutcome::Obstructed(ObstructionEvidence::try_new(
            req.clone(),
            vec![object("cad", "wall")],
            evidence("exact-collision"),
        )?))
    }
    fn find_placement(&self, req: &PlacementRequest) -> Result<PlacementOutcome, FreeSpaceError> {
        let frame = MetricFrame::try_new(
            MetricPoint::try_new(req.scope().clone(), [2.0, 3.0, 0.0]).unwrap(),
            MetricDirection::try_new([1.0, 0.0, 0.0]).unwrap(),
            MetricDirection::try_new([0.0, 1.0, 0.0]).unwrap(),
            MetricDirection::try_new([0.0, 0.0, 1.0]).unwrap(),
        )?;
        Ok(PlacementOutcome::Found(
            ClearancePlacementEvidence::try_new(req.clone(), frame, evidence("exact-placement"))?,
        ))
    }
    fn measure_free_area(&self, req: &FreeAreaRequest) -> Result<FreeAreaEvidence, FreeSpaceError> {
        FreeAreaEvidence::try_new(
            req.clone(),
            AreaInterval::exact(24.0)?,
            evidence("exact-area"),
        )
    }
}

#[test]
fn typed_free_space_service_is_backend_neutral_and_registerable() {
    let handle = FreeSpaceServiceHandle::new(Arc::new(DeterministicFreeSpace));
    let outcome = handle.assess_clearance(&request("cad", "door")).unwrap();
    let ClearanceOutcome::Obstructed(hit) = outcome else {
        panic!("expected obstruction")
    };
    assert_eq!(hit.blockers(), &[object("cad", "wall")]);
    let area_request = FreeAreaRequest::new(object("cad", "room"), profile(), vec![]);
    let measured = handle.measure_free_area(&area_request).unwrap();
    assert!((measured.available_area().lower_square_metres() - 24.0).abs() < f64::EPSILON);
    let mut services = ServiceRegistry::new();
    services.register(handle).unwrap();
    assert!(services.get::<FreeSpaceServiceHandle>().is_some());
}

#[derive(Clone)]
struct WrongRequestFreeSpace;
impl FreeSpaceService for WrongRequestFreeSpace {
    fn assess_clearance(
        &self,
        _req: &ClearanceRequest,
    ) -> Result<ClearanceOutcome, FreeSpaceError> {
        Ok(ClearanceOutcome::Clear(CompleteClearanceEvidence::try_new(
            request("cad", "other-door"),
            evidence("complete-other-door"),
        )?))
    }
    fn find_placement(&self, _req: &PlacementRequest) -> Result<PlacementOutcome, FreeSpaceError> {
        Ok(PlacementOutcome::NoPlacement(
            CompletePlacementEvidence::try_new(
                placement_request("cad", "other-room"),
                evidence("complete-other-room"),
            )?,
        ))
    }
    fn measure_free_area(
        &self,
        _req: &FreeAreaRequest,
    ) -> Result<FreeAreaEvidence, FreeSpaceError> {
        FreeAreaEvidence::try_new(
            FreeAreaRequest::new(object("cad", "other-room"), profile(), vec![]),
            AreaInterval::exact(8.0)?,
            evidence("area-other-room"),
        )
    }
}

#[test]
fn service_rejects_clearance_evidence_for_another_request() {
    let handle = FreeSpaceServiceHandle::new(Arc::new(WrongRequestFreeSpace));
    assert_eq!(
        handle.assess_clearance(&request("cad", "door")),
        Err(FreeSpaceError::ResponseRequestMismatch)
    );
}

#[test]
fn service_rejects_area_evidence_for_another_request() {
    let handle = FreeSpaceServiceHandle::new(Arc::new(WrongRequestFreeSpace));
    let req = FreeAreaRequest::new(object("cad", "room"), profile(), vec![]);
    assert_eq!(
        handle.measure_free_area(&req),
        Err(FreeSpaceError::ResponseRequestMismatch)
    );
}

#[test]
fn no_placement_requires_complete_exact_search_evidence() {
    let mut partial = evidence("partial-search");
    partial.exact = false;
    assert_eq!(
        CompletePlacementEvidence::try_new(placement_request("cad", "room"), partial),
        Err(FreeSpaceError::IncompleteClearanceEvidence)
    );
}

#[test]
fn placement_search_returns_an_exact_frame_witness() {
    let req = placement_request("cad", "room");
    let handle = FreeSpaceServiceHandle::new(Arc::new(DeterministicFreeSpace));
    let PlacementOutcome::Found(found) = handle.find_placement(&req).unwrap() else {
        panic!("expected placement witness")
    };
    assert_eq!(found.request(), &req);
    assert_eq!(found.frame().origin().subject(), &object("cad", "room"));
}

#[test]
fn service_rejects_placement_evidence_for_another_request() {
    let req = placement_request("cad", "room");
    let handle = FreeSpaceServiceHandle::new(Arc::new(WrongRequestFreeSpace));
    assert_eq!(
        handle.find_placement(&req),
        Err(FreeSpaceError::ResponseRequestMismatch)
    );
}

#[test]
fn placement_domains_validate_metric_bounds() {
    assert_eq!(
        SignedDistanceInterval::try_new(1.0, -1.0),
        Err(FreeSpaceError::InvalidOffsetInterval)
    );
    assert_eq!(
        SupportedPlacement::try_new(object("cad", "floor"), -0.1),
        Err(FreeSpaceError::InvalidSupportGap)
    );
}

#[test]
fn supported_placement_is_explicitly_request_bound() {
    let support = SupportedPlacement::try_new(object("cad", "floor"), 0.01).unwrap();
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        PlacementDomain::Supported(support.clone()),
    )
    .unwrap();
    assert_eq!(r.domain(), &PlacementDomain::Supported(support));
}

fn relative_domain(src: &str) -> PlacementDomain {
    let offsets = FrameOffsetPlacement::new(
        placement_frame(src, "room"),
        SignedDistanceInterval::try_new(-1.0, 1.0).unwrap(),
        SignedDistanceInterval::try_new(0.0, 2.0).unwrap(),
        SignedDistanceInterval::exact(0.0).unwrap(),
    );
    PlacementDomain::FrameOffsets(offsets)
}

#[test]
fn placement_witness_must_satisfy_frame_offset_domain() {
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        relative_domain("cad"),
    )
    .unwrap();
    let found = MetricFrame::try_new(
        MetricPoint::try_new(object("cad", "room"), [2.0, 0.0, 0.0]).unwrap(),
        direction([1.0, 0.0, 0.0]),
        direction([0.0, 1.0, 0.0]),
        direction([0.0, 0.0, 1.0]),
    )
    .unwrap();
    assert_eq!(
        ClearancePlacementEvidence::try_new(r, found, evidence("placement")),
        Err(FreeSpaceError::PlacementDomainMismatch)
    );
}

#[test]
fn relative_domain_anchor_may_stand_on_another_object_but_witnesses_stay_in_scope() {
    // The anchor is a door's frame; the search scope is the room in front of it.
    let offsets = FrameOffsetPlacement::new(
        placement_frame("cad", "door"),
        SignedDistanceInterval::try_new(-1.0, 1.0).unwrap(),
        SignedDistanceInterval::try_new(0.0, 2.0).unwrap(),
        SignedDistanceInterval::exact(0.0).unwrap(),
    );
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        PlacementDomain::FrameOffsets(offsets.clone()),
    )
    .unwrap();
    let in_room = placement_frame_at("cad", "room", [0.5, 1.0, 0.0]);
    assert!(offsets.contains_frame(&in_room));
    assert!(ClearancePlacementEvidence::try_new(r.clone(), in_room, evidence("placement")).is_ok());
    let on_door = placement_frame_at("cad", "door", [0.5, 1.0, 0.0]);
    assert_eq!(
        ClearancePlacementEvidence::try_new(r, on_door, evidence("placement")),
        Err(FreeSpaceError::PlacementScopeMismatch)
    );
}

#[test]
fn elevation_band_defaults_to_the_shape_height_and_rejects_bad_bands() {
    let r = placement_request("cad", "room");
    assert_eq!(r.band(), None);
    assert_eq!(
        r.effective_band(),
        ElevationBand::try_new(0.0, 2.0).unwrap()
    );
    let band = ElevationBand::try_new(0.1, 0.67).unwrap();
    let banded = r.clone().with_band(band);
    assert_eq!(banded.band(), Some(band));
    assert_eq!(banded.effective_band(), band);
    assert_ne!(banded, r, "the band is part of the request identity");
    for (from, to) in [(-0.1, 1.0), (1.0, 1.0), (1.0, 0.5), (0.0, f64::INFINITY)] {
        assert_eq!(
            ElevationBand::try_new(from, to),
            Err(FreeSpaceError::InvalidElevationBand)
        );
    }
}

#[test]
fn merged_scopes_are_sorted_and_never_the_scope_or_an_obstacle() {
    let r = placement_request("cad", "room")
        .with_merged_scopes(vec![
            object("cad", "b"),
            object("cad", "a"),
            object("cad", "b"),
        ])
        .unwrap();
    assert_eq!(r.merged_scopes(), &[object("cad", "a"), object("cad", "b")]);
    assert_eq!(
        placement_request("cad", "room").with_merged_scopes(vec![object("cad", "room")]),
        Err(FreeSpaceError::MergedScopeConflict)
    );
    assert_eq!(
        placement_request("cad", "room").with_merged_scopes(vec![object("cad", "wall")]),
        Err(FreeSpaceError::MergedScopeConflict)
    );
}

fn placement_frame_at(doc: &str, local: &str, xyz: [f64; 3]) -> MetricFrame {
    MetricFrame::try_new(
        MetricPoint::try_new(object(doc, local), xyz).unwrap(),
        direction([1.0, 0.0, 0.0]),
        direction([0.0, 1.0, 0.0]),
        direction([0.0, 0.0, 1.0]),
    )
    .unwrap()
}

#[test]
fn placement_witness_within_frame_offsets_is_accepted() {
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        relative_domain("cad"),
    )
    .unwrap();
    let witness = ClearancePlacementEvidence::try_new(
        r.clone(),
        placement_frame_at("cad", "room", [0.5, 1.0, 0.0]),
        evidence("inside"),
    )
    .unwrap();
    assert_eq!(witness.request(), &r);
}

#[test]
fn support_and_frame_offset_constraints_can_be_conjoined() {
    let support = SupportedPlacement::try_new(object("cad", "floor"), 0.01).unwrap();
    let PlacementDomain::FrameOffsets(offsets) = relative_domain("cad") else {
        unreachable!()
    };
    let domain = PlacementDomain::SupportedFrameOffsets {
        support: support.clone(),
        offsets,
    };
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        domain.clone(),
    )
    .unwrap();
    assert_eq!(r.domain(), &domain);
    let frame = placement_frame_at("cad", "room", [0.5, 1.0, 0.0]);
    let proof = CompleteSupportEvidence::try_new(
        object("cad", "floor"),
        frame.clone(),
        0.005,
        evidence("combined-support"),
    )
    .unwrap();
    let found = ClearancePlacementEvidence::try_new_supported(
        r.clone(),
        frame,
        proof,
        evidence("combined-placement"),
    )
    .unwrap();
    assert_eq!(found.request(), &r);
}

#[test]
fn placement_witness_must_preserve_anchor_orientation() {
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        relative_domain("cad"),
    )
    .unwrap();
    let found = MetricFrame::try_new(
        point("cad", "room"),
        direction([0.0, 1.0, 0.0]),
        direction([-1.0, 0.0, 0.0]),
        direction([0.0, 0.0, 1.0]),
    )
    .unwrap();
    assert_eq!(
        ClearancePlacementEvidence::try_new(r, found, evidence("rotated")),
        Err(FreeSpaceError::PlacementDomainMismatch)
    );
}

#[test]
fn exact_offset_domain_rejects_tolerance_expansion() {
    let offsets = FrameOffsetPlacement::new(
        placement_frame("cad", "room"),
        SignedDistanceInterval::exact(0.0).unwrap(),
        SignedDistanceInterval::exact(0.0).unwrap(),
        SignedDistanceInterval::exact(0.0).unwrap(),
    );
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        PlacementDomain::FrameOffsets(offsets),
    )
    .unwrap();
    let found = placement_frame_at("cad", "room", [5.0e-10, 0.0, 0.0]);
    assert_eq!(
        ClearancePlacementEvidence::try_new(r, found, evidence("outside-exact")),
        Err(FreeSpaceError::PlacementDomainMismatch)
    );
}

#[test]
fn supported_domain_rejects_found_witness_without_support_proof() {
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        PlacementDomain::Supported(
            SupportedPlacement::try_new(object("cad", "floor"), 0.01).unwrap(),
        ),
    )
    .unwrap();
    assert_eq!(
        ClearancePlacementEvidence::try_new(
            r,
            placement_frame("cad", "room"),
            evidence("placement")
        ),
        Err(FreeSpaceError::MissingSupportEvidence)
    );
}

#[test]
fn supported_witness_requires_exact_frame_bound_support_proof() {
    let frame = placement_frame("cad", "room");
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        PlacementDomain::Supported(
            SupportedPlacement::try_new(object("cad", "floor"), 0.01).unwrap(),
        ),
    )
    .unwrap();
    let support = CompleteSupportEvidence::try_new(
        object("cad", "floor"),
        frame.clone(),
        0.005,
        evidence("full-base-support"),
    )
    .unwrap();
    let found = ClearancePlacementEvidence::try_new_supported(
        r.clone(),
        frame,
        support,
        evidence("placement"),
    )
    .unwrap();
    assert_eq!(found.request(), &r);
}

#[test]
fn support_proof_must_name_requested_source_qualified_support() {
    let frame = placement_frame("cad", "room");
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        PlacementDomain::Supported(
            SupportedPlacement::try_new(object("cad", "floor"), 0.01).unwrap(),
        ),
    )
    .unwrap();
    let proof = CompleteSupportEvidence::try_new(
        object("other", "floor"),
        frame.clone(),
        0.0,
        evidence("wrong-support"),
    )
    .unwrap();
    assert_eq!(
        ClearancePlacementEvidence::try_new_supported(r, frame, proof, evidence("placement")),
        Err(FreeSpaceError::SupportEvidenceMismatch)
    );
}

#[test]
fn support_proof_must_match_frame_and_gap_limit() {
    let frame = placement_frame("cad", "room");
    let r = PlacementRequest::new_in_domain(
        object("cad", "room"),
        placement_shape(),
        vec![],
        PlacementDomain::Supported(
            SupportedPlacement::try_new(object("cad", "floor"), 0.01).unwrap(),
        ),
    )
    .unwrap();
    let moved = placement_frame_at("cad", "room", [0.1, 0.0, 0.0]);
    let wrong_frame =
        CompleteSupportEvidence::try_new(object("cad", "floor"), moved, 0.0, evidence("support"))
            .unwrap();
    assert_eq!(
        ClearancePlacementEvidence::try_new_supported(
            r.clone(),
            frame.clone(),
            wrong_frame,
            evidence("placement")
        ),
        Err(FreeSpaceError::SupportEvidenceMismatch)
    );
    let excessive = CompleteSupportEvidence::try_new(
        object("cad", "floor"),
        frame.clone(),
        0.02,
        evidence("support"),
    )
    .unwrap();
    assert_eq!(
        ClearancePlacementEvidence::try_new_supported(r, frame, excessive, evidence("placement")),
        Err(FreeSpaceError::SupportEvidenceMismatch)
    );
}

#[test]
fn support_proof_must_be_exact_and_reviewable() {
    let approximate = Evidence {
        source: SourceId::new("test", "geometry").unwrap(),
        locator: "support".into(),
        exact: false,
        witness: None,
        place: None,
    };
    assert_eq!(
        CompleteSupportEvidence::try_new(
            object("cad", "floor"),
            placement_frame("cad", "room"),
            0.0,
            approximate
        ),
        Err(FreeSpaceError::InexactSupportEvidence)
    );
}

fn containment(doc: &str, scopes: Vec<ObjectId>) -> ContainmentRequest {
    let volume = request(doc, "wc");
    ContainmentRequest::new(volume.frame().clone(), volume.shape(), scopes)
}

/// Answers every containment question about another volume.
struct WrongContainment;
impl FreeSpaceService for WrongContainment {
    fn assess_clearance(&self, req: &ClearanceRequest) -> Result<ClearanceOutcome, FreeSpaceError> {
        DeterministicFreeSpace.assess_clearance(req)
    }
    fn find_placement(&self, req: &PlacementRequest) -> Result<PlacementOutcome, FreeSpaceError> {
        DeterministicFreeSpace.find_placement(req)
    }
    fn measure_free_area(&self, req: &FreeAreaRequest) -> Result<FreeAreaEvidence, FreeSpaceError> {
        DeterministicFreeSpace.measure_free_area(req)
    }
    fn assess_containment(
        &self,
        _req: &ContainmentRequest,
    ) -> Result<ContainmentOutcome, FreeSpaceError> {
        Ok(ContainmentOutcome::Inside(ContainmentEvidence::try_new(
            containment("other", vec![object("other", "room")]),
            evidence("inside-other-room"),
        )?))
    }
}

#[test]
fn containment_scopes_are_deterministic() {
    let request = containment(
        "cad",
        vec![object("cad", "b"), object("cad", "a"), object("cad", "b")],
    );
    assert_eq!(request.scopes(), &[object("cad", "a"), object("cad", "b")]);
}

#[test]
fn a_service_without_containment_refuses_rather_than_answering() {
    let handle = FreeSpaceServiceHandle::new(Arc::new(DeterministicFreeSpace));
    assert!(matches!(
        handle.assess_containment(&containment("cad", vec![object("cad", "room")])),
        Err(FreeSpaceError::Unavailable(_))
    ));
}

#[test]
fn containment_evidence_must_be_exact_and_bound_to_the_request() {
    let mut approximate = evidence("inside");
    approximate.exact = false;
    assert_eq!(
        ContainmentEvidence::try_new(containment("cad", vec![]), approximate),
        Err(FreeSpaceError::IncompleteClearanceEvidence)
    );
    let handle = FreeSpaceServiceHandle::new(Arc::new(WrongContainment));
    assert_eq!(
        handle.assess_containment(&containment("cad", vec![object("cad", "room")])),
        Err(FreeSpaceError::ResponseRequestMismatch)
    );
}

fn coverage(doc: &str, supports: Vec<ObjectId>) -> SupportCoverageRequest {
    let volume = request(doc, "door");
    SupportCoverageRequest::try_new(
        volume.frame().clone(),
        volume.shape(),
        supports,
        -0.02,
        0.02,
    )
    .unwrap()
}

/// Answers every support question about another volume.
struct WrongSupport;
impl FreeSpaceService for WrongSupport {
    fn assess_clearance(&self, req: &ClearanceRequest) -> Result<ClearanceOutcome, FreeSpaceError> {
        DeterministicFreeSpace.assess_clearance(req)
    }
    fn find_placement(&self, req: &PlacementRequest) -> Result<PlacementOutcome, FreeSpaceError> {
        DeterministicFreeSpace.find_placement(req)
    }
    fn measure_free_area(&self, req: &FreeAreaRequest) -> Result<FreeAreaEvidence, FreeSpaceError> {
        DeterministicFreeSpace.measure_free_area(req)
    }
    fn assess_support_coverage(
        &self,
        _req: &SupportCoverageRequest,
    ) -> Result<SupportCoverageOutcome, FreeSpaceError> {
        Ok(SupportCoverageOutcome::Supported(
            SupportCoverageEvidence::try_new(
                coverage("other", vec![object("other", "slab")]),
                evidence("supported-other"),
            )?,
        ))
    }
}

#[test]
fn support_coverage_is_refused_by_default_and_bound_to_its_request() {
    let request = coverage(
        "cad",
        vec![object("cad", "b"), object("cad", "a"), object("cad", "b")],
    );
    assert_eq!(
        request.supports(),
        &[object("cad", "a"), object("cad", "b")]
    );
    let volume = self::request("cad", "door");
    assert_eq!(
        SupportCoverageRequest::try_new(volume.frame().clone(), volume.shape(), vec![], 0.1, 0.0),
        Err(FreeSpaceError::InvalidElevationBand)
    );
    let handle = FreeSpaceServiceHandle::new(Arc::new(DeterministicFreeSpace));
    assert!(matches!(
        handle.assess_support_coverage(&request),
        Err(FreeSpaceError::Unavailable(_))
    ));
    let mut approximate = evidence("supported");
    approximate.exact = false;
    assert_eq!(
        SupportCoverageEvidence::try_new(request.clone(), approximate),
        Err(FreeSpaceError::InexactSupportEvidence)
    );
    let handle = FreeSpaceServiceHandle::new(Arc::new(WrongSupport));
    assert_eq!(
        handle.assess_support_coverage(&request),
        Err(FreeSpaceError::ResponseRequestMismatch)
    );
}

#[test]
fn unmeasured_obstacles_are_sorted_once_each_and_never_empty() {
    assert!(UnmeasuredObstacles::new(Vec::new()).is_none());
    let listed = UnmeasuredObstacles::new(vec![
        (object("a", "b"), "second".into()),
        (object("a", "a"), "first".into()),
        (object("a", "b"), "again".into()),
    ])
    .unwrap();
    let names: Vec<_> = listed
        .obstacles()
        .iter()
        .map(|(id, why)| (id.local_id.as_str(), why.as_str()))
        .collect();
    assert_eq!(names, [("a", "first"), ("b", "second")]);
}

#[test]
fn unmeasured_obstacles_name_three_and_count_the_rest() {
    let many = |n: usize| {
        UnmeasuredObstacles::new(
            (0..n)
                .map(|i| (object("a", &format!("o{i}")), format!("why{i}")))
                .collect(),
        )
        .unwrap()
    };
    // Noted as one message, so a report can word it in another language.
    let recording = axioval_ir::wording::Recording::start();
    let three = many(3).to_string();
    assert!(recording.knows(&three));
    assert!(
        three.starts_with("3 unmeasured obstacle(s) could reach it: "),
        "{three}"
    );
    assert!(
        three.ends_with("o2 (why2)") && !three.contains("more"),
        "{three}"
    );
    let five = FreeSpaceError::UnmeasuredObstacles(Box::new(many(5))).to_string();
    assert!(
        five.starts_with("free space is undecided: 5 unmeasured"),
        "{five}"
    );
    assert!(
        five.contains("o2 (why2), +2 more") && !five.contains("o3"),
        "{five}"
    );
}
