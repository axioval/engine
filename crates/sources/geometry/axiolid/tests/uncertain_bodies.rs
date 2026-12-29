//! Walks past bodies known only within bounds (#661): a body that could not be
//! meshed, a tessellation, a mesh that does not close.

use std::sync::Arc;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidMetricRoutingService};
use axioval_engine::{
    ClimbLength, ConnectorRouting, FarthestPointOutcome, FarthestPointRequest, MetricPoint,
    MetricRoutingServiceHandle, MobilityProfile, NearestTargetOutcome, NearestTargetRequest,
    RouteLegsRequest,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// A closed body over a convex plan, counter-clockwise, between two heights.
fn body(outline: &[[f64; 2]], z: [f64; 2]) -> TriMesh {
    let n = u32::try_from(outline.len()).unwrap();
    let points = z
        .iter()
        .flat_map(|&z| outline.iter().map(move |p| Point3::new(p[0], p[1], z)))
        .collect();
    let mut indices = Vec::new();
    for i in 1..n - 1 {
        indices.extend([0, i + 1, i, n, n + i, n + i + 1]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        indices.extend([i, j, n + j, i, n + j, n + i]);
    }
    TriMesh::new(points, indices)
}

fn cuboid(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> TriMesh {
    body(&[[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]], z)
}

/// A room 10 m by 4 m.
fn room() -> AxiolidGeometry {
    AxiolidGeometry::new().with_mesh(id("room"), cuboid([0.0, 10.0], [0.0, 4.0], [0.0, 3.0]))
}

fn service(geometry: AxiolidGeometry) -> MetricRoutingServiceHandle {
    let service = AxiolidMetricRoutingService::new(geometry, source()).with_surface(id("room"));
    MetricRoutingServiceHandle::new(Arc::new(service))
}

fn at(x: f64, y: f64) -> MetricPoint {
    MetricPoint::try_new(id("room"), [x, y, 0.0]).unwrap()
}

fn walker() -> MobilityProfile {
    MobilityProfile::try_new(0.0, 2.0, 0.02, 0.0).unwrap()
}

/// Across the room, 8 m straight on: the bounds of the walk, or why not.
fn across(geometry: AxiolidGeometry) -> Result<(f64, f64), String> {
    let request =
        NearestTargetRequest::try_new(at(1.0, 2.0), vec![at(9.0, 2.0)], walker()).unwrap();
    match service(geometry).nearest_target(&request) {
        Ok(NearestTargetOutcome::Reached(found)) => {
            assert!(found.evidence().exact);
            let distance = found.shortest_distance();
            Ok((distance.lower_metres(), distance.upper_metres()))
        }
        Ok(NearestTargetOutcome::Unreachable(_)) => Err("unreachable".into()),
        Err(error) => Err(error.to_string()),
    }
}

fn bounded(low: [f64; 3], high: [f64; 3]) -> AxiolidGeometry {
    room()
        .with_unmeasured(id("machine"), "it could not be meshed")
        .with_unmeasured_bound(id("machine"), low, high)
}

fn near((low, high): (f64, f64), a: f64, b: f64) -> bool {
    (low - a).abs() < 1e-3 && (high - b).abs() < 1e-3
}

#[test]
fn a_body_that_may_stand_in_the_way_bounds_the_walk_from_both_sides() {
    let found = across(bounded([4.0, 0.0, 0.0], [6.0, 3.0, 2.0])).unwrap();
    let round = 2.0 * 3.0_f64.hypot(1.0) + 2.0;
    assert!(near(found, 8.0, round), "{found:?}");
    // Beside the way, over it and under the step it changes nothing.
    for (low, high) in [
        ([4.0, 0.0, 0.0], [6.0, 1.0, 2.0]),
        ([4.0, 0.0, 2.1], [6.0, 4.0, 2.9]),
        ([4.0, 0.0, 0.0], [6.0, 4.0, 0.02]),
    ] {
        let clear = across(bounded(low, high)).unwrap();
        assert_eq!(clear, across(room()).unwrap(), "{low:?}");
    }
    // From wall to wall it may close every way, or none.
    let closed = across(bounded([4.0, 0.0, 0.0], [6.0, 4.0, 2.0])).unwrap_err();
    assert!(closed.contains("known only within bounds"), "{closed}");
}

/// Only what surely stands there cuts a way off.
#[test]
fn a_wall_beside_such_a_body_still_cuts_off() {
    let geometry = bounded([1.0, 0.0, 0.0], [2.0, 1.0, 2.0])
        .with_mesh(id("wall"), cuboid([5.0, 5.2], [0.0, 4.0], [0.0, 3.0]));
    assert_eq!(across(geometry), Err("unreachable".into()));
}

#[test]
fn a_round_column_bounds_the_walk_by_its_chords() {
    let round: Vec<[f64; 2]> = (0..24)
        .map(|index| {
            let (sin, cos) = (f64::from(index) * std::f64::consts::TAU / 24.0).sin_cos();
            [5.0 + 0.5 * cos, 2.0 + 0.5 * sin]
        })
        .collect();
    let column = body(&round, [0.0, 3.0]);
    let geometry = room().with_tessellated_mesh(id("column"), column, 0.005);
    let (low, high) = across(geometry).unwrap();
    // Two tangents and the arc between them.
    let tangent = (16.0_f64 - 0.25).sqrt();
    let arc = 0.5 * (std::f64::consts::PI - 2.0 * (0.5_f64 / 4.0).acos());
    let true_one = 2.0 * tangent + arc;
    assert!(
        low <= true_one && true_one <= high,
        "{low} {true_one} {high}"
    );
    assert!(high - true_one < 0.02 && low >= 8.0 - 1e-6, "{low} {high}");
}

/// A box without its top reaches down to the floor, so nobody knows what it
/// takes of the band.
#[test]
fn a_mesh_that_does_not_close_may_take_all_it_spans() {
    let mut open = cuboid([4.0, 6.0], [0.0, 3.0], [0.0, 2.5]);
    open.indices.drain(3..6);
    open.indices.drain(6..9);
    let found = across(room().with_mesh(id("machine"), open)).unwrap();
    let round = 2.0 * 3.0_f64.hypot(1.0) + 2.0;
    assert!(near(found, 8.0, round), "{found:?}");
}

/// Places such a body may cover are not walked from; the others' ways lead
/// round it or not.
#[test]
fn the_farthest_place_is_one_the_body_cannot_cover() {
    let farthest = |geometry: AxiolidGeometry| {
        let targets = vec![at(0.1, 2.0)];
        let request = FarthestPointRequest::try_new(id("room"), targets, walker(), 0.001).unwrap();
        match service(geometry).farthest_point(&request).unwrap() {
            FarthestPointOutcome::Bounded(found) => (
                found.distance().lower_metres(),
                found.distance().upper_metres(),
            ),
            other @ FarthestPointOutcome::Unreachable(_) => panic!("{other:?}"),
        }
    };
    let corner = 9.9_f64.hypot(2.0);
    assert!(near(farthest(room()), corner, corner));
    // Over the far end but for 2 m: the corners are its, not the walk's.
    let short = 7.9_f64.hypot(2.0);
    let covered = farthest(bounded([8.0, 0.0, 0.0], [10.0, 4.0, 2.0]));
    assert!(near(covered, short, short), "{covered:?}");
    // Before the lower corner the way there leads round it.
    let (low, high) = farthest(bounded([5.0, 0.0, 0.0], [6.0, 3.0, 2.0]));
    let round = 4.9_f64.hypot(1.0) + 1.0 + 4.0_f64.hypot(3.0);
    assert!(
        (low - corner).abs() < 1e-2 && (high - round).abs() < 1e-2,
        "{low} {high} {round}"
    );
}

/// Legs are told where the body changes nothing about them.
#[test]
fn a_walk_has_its_legs_only_where_the_body_leaves_them_alone() {
    let legs = |geometry: AxiolidGeometry| {
        service(geometry).route_legs(&RouteLegsRequest {
            origin: at(1.0, 2.0),
            targets: vec![at(9.0, 2.0)],
            profile: walker(),
            connectors: ConnectorRouting::try_new(Vec::new(), ClimbLength::slope()).unwrap(),
            turn: None,
        })
    };
    let beside = legs(bounded([4.0, 0.0, 0.0], [6.0, 1.0, 2.0])).unwrap();
    let [leg] = &beside.legs[..] else {
        panic!("one leg")
    };
    assert!((leg.length.upper_metres() - 8.0).abs() < 1e-3);
    // Four metres wide without it, three with.
    assert!(leg.width.is_err(), "{leg:?}");
    let within = legs(bounded([4.0, 0.0, 0.0], [6.0, 3.0, 2.0])).unwrap_err();
    assert!(within.to_string().contains("leads another way"), "{within}");
}
