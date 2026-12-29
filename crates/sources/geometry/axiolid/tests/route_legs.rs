//! A walk taken apart into its legs (#634): what each leads over, by which
//! door, how narrow it gets and how far it leads one way only.

use std::sync::Arc;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidMetricRoutingService};
use axioval_engine::{
    ClimbLength, ConnectorRouting, FarthestPointOutcome, FarthestPointRequest, MetricPoint,
    MetricRoutingServiceHandle, MobilityProfile, RouteLeg, RouteLegs, RouteLegsRequest,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// A body over the plan `outline`, counter-clockwise and convex from its
/// first corner, between two heights.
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

/// A corridor along x from 0 to 20, 2 m wide, with an arm from (0, 2) to
/// (2, 10): the arm and the corridor's west end are a corner.
fn corridor() -> TriMesh {
    // Fanned from the inner corner, which sees every other.
    body(
        &[
            [2.0, 2.0],
            [2.0, 10.0],
            [0.0, 10.0],
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 2.0],
        ],
        [0.0, 2.5],
    )
}

struct House {
    geometry: AxiolidGeometry,
    surfaces: Vec<&'static str>,
    portals: Vec<(&'static str, Option<f64>)>,
}

impl House {
    fn new() -> Self {
        Self {
            geometry: AxiolidGeometry::new(),
            surfaces: Vec::new(),
            portals: Vec::new(),
        }
    }

    fn body(mut self, local: &str, mesh: TriMesh) -> Self {
        self.geometry = self.geometry.with_mesh(id(local), mesh);
        self
    }

    fn space(mut self, local: &'static str, mesh: TriMesh) -> Self {
        self.surfaces.push(local);
        self.body(local, mesh)
    }

    fn door(mut self, local: &'static str, mesh: TriMesh, clear: Option<f64>) -> Self {
        self.portals.push((local, clear));
        self.body(local, mesh)
    }

    fn legs(self, from: (&str, [f64; 2]), to: &[(&str, [f64; 2])], turn: Option<f64>) -> RouteLegs {
        let mut service = AxiolidMetricRoutingService::new(self.geometry, source());
        for surface in self.surfaces {
            service = service.with_surface(id(surface));
        }
        for (portal, clear) in self.portals {
            service = service.with_portal(id(portal));
            if let Some(clear) = clear {
                service = service.with_clear_width(id(portal), clear);
            }
        }
        let point = |(subject, at): (&str, [f64; 2])| {
            MetricPoint::try_new(id(subject), [at[0], at[1], 0.0]).unwrap()
        };
        MetricRoutingServiceHandle::new(Arc::new(service))
            .route_legs(&RouteLegsRequest {
                origin: point(from),
                targets: to.iter().copied().map(point).collect(),
                profile: MobilityProfile::try_new(0.0, 2.0, 0.02, 0.0).unwrap(),
                connectors: ConnectorRouting::try_new(Vec::new(), ClimbLength::slope()).unwrap(),
                turn,
            })
            .unwrap()
    }
}

fn names(legs: &RouteLegs) -> Vec<String> {
    legs.legs
        .iter()
        .map(|leg| {
            leg.entrance.as_ref().map_or_else(
                || leg.object.local_id.clone(),
                |by| format!("{} by {}", leg.object.local_id, by.object.local_id),
            )
        })
        .collect()
}

#[track_caller]
fn near(found: (f64, f64), expected: f64) {
    assert!(
        (found.0 - expected).abs() < 1.0e-6 && (found.1 - expected).abs() < 1.0e-6,
        "{found:?} is not {expected}"
    );
}

fn one_way(leg: &RouteLeg) -> (f64, f64) {
    (leg.one_way.lower_metres(), leg.one_way.upper_metres())
}

fn length(leg: &RouteLeg) -> (f64, f64) {
    (leg.length.lower_metres(), leg.length.upper_metres())
}

/// From the end of the arm, the way out is east, or through a door at the
/// west end of the corridor: both only past the arm.
#[test]
fn a_dead_end_leads_one_way_up_to_where_the_ways_part() {
    let out = ("corridor", [19.9, 1.0]);
    let west = ("corridor", [0.1, 1.0]);
    let from = ("corridor", [1.0, 9.0]);
    let one = House::new()
        .space("corridor", corridor())
        .legs(from, &[out], None);
    assert_eq!(names(&one), ["corridor"]);
    near(one_way(&one.legs[0]), length(&one.legs[0]).1);

    let two = House::new()
        .space("corridor", corridor())
        .legs(from, &[out, west], None);
    let leg = &two.legs[0];
    assert_eq!(two.target, Some(1));
    // Straight from (1, 9) to (0.1, 1): the line across the way last divides
    // the arm from both ways out where it reaches the inner corner (2, 2).
    let walk = [-0.9_f64, -8.0];
    let whole = walk[0].hypot(walk[1]);
    let expected = (walk[0] * 1.0 + walk[1] * -7.0) / whole;
    near(length(leg), whole);
    near(one_way(leg), expected);
}

/// A column in the dead end leaves two ways past it and still one direction;
/// a ring round a core has two from the start.
#[test]
fn passing_a_column_is_no_other_way_and_a_ring_is_one() {
    let column = cuboid([0.8, 1.2], [5.0, 5.4], [0.0, 2.5]);
    let to = [("corridor", [19.9, 1.0]), ("corridor", [0.1, 1.0])];
    let past = House::new()
        .space("corridor", corridor())
        .body("column", column)
        .legs(("corridor", [1.0, 9.0]), &to, None);
    let (low, high) = one_way(&past.legs[0]);
    assert!(low > 6.8 && high < 7.3, "{low} {high}");

    let ring = House::new()
        .space("hall", cuboid([0.0, 12.0], [0.0, 10.0], [0.0, 2.5]))
        .body("core", cuboid([2.0, 10.0], [2.0, 8.0], [0.0, 2.5]))
        .legs(
            ("hall", [6.0, 9.0]),
            &[("hall", [1.0, 0.5]), ("hall", [11.0, 0.5])],
            None,
        );
    near(one_way(&ring.legs[0]), 0.0);
    near(ring.legs[0].width.clone().unwrap().unwrap(), 2.0);
}

/// Out of a room by its door, along a corridor past a cupboard and a smoke
/// door within the corridor, to the exit.
#[test]
fn legs_part_at_doors_and_say_how_narrow_they_are() {
    let house = || {
        House::new()
            .space("corridor", corridor())
            .space("room", cuboid([8.0, 12.0], [2.2, 6.0], [0.0, 2.5]))
            .body("wall", cuboid([2.0, 9.0], [2.0, 2.2], [0.0, 2.5]))
            .body("wall 2", cuboid([10.0, 20.0], [2.0, 2.2], [0.0, 2.5]))
            .door(
                "door",
                cuboid([9.0, 10.0], [2.0, 2.2], [0.0, 2.1]),
                Some(0.9),
            )
            .door("smoke", cuboid([13.0, 13.1], [0.0, 2.0], [0.0, 2.1]), None)
            .body("cupboard", cuboid([15.0, 16.0], [0.0, 0.7], [0.0, 2.0]))
    };
    let out = [("corridor", [19.9, 1.0]), ("corridor", [1.0, 9.9])];
    let found = house().legs(("room", [9.5, 5.0]), &out, None);
    assert_eq!(
        names(&found),
        ["room", "corridor by door", "corridor by smoke"]
    );
    let [room, before, after] = &found.legs[..] else {
        panic!()
    };
    // The room's only door: one way up to where a line across the door, square
    // to the walk, reaches past the wall.
    let (low, high) = one_way(room);
    assert!(
        low > length(room).1 - 0.1 && high <= length(room).1,
        "{low} {high}"
    );
    near(one_way(before), 0.0);
    near(one_way(after), 0.0);
    near(before.entrance.as_ref().unwrap().width, 0.9);
    let smoke = after.entrance.as_ref().unwrap().width;
    assert!(smoke.0 == 0.0 && (smoke.1 - 2.0).abs() < 1.0e-6);
    near(before.width.clone().unwrap().unwrap(), 2.0);
    near(after.width.clone().unwrap().unwrap(), 1.3);
    near((room.end[1], before.start[1]), 2.1);
    let total: f64 = found.legs.iter().map(|leg| leg.plan_length).sum();
    let walk = |x: f64, y: f64| x.hypot(y);
    // Past the door's east jamb, straight to the exit.
    near((total, total), walk(0.5, 3.0) + walk(9.9, 1.0));

    // Out of the door the walk turns, in the wall and so into the leg.
    assert!(before.turn > std::f64::consts::FRAC_PI_4 && after.turn == 0.0);
}

/// A turn within one surface begins a leg only where asked.
#[test]
fn a_leg_ends_where_the_walk_turns_as_far_as_asked() {
    let legs = |turn: Option<f64>| {
        House::new().space("corridor", corridor()).legs(
            ("corridor", [1.0, 9.0]),
            &[("corridor", [19.0, 1.0])],
            turn,
        )
    };
    assert_eq!(legs(None).legs.len(), 1);
    assert_eq!(legs(Some(1.5)).legs.len(), 1);
    let turned = legs(Some(std::f64::consts::FRAC_PI_4));
    let [first, second] = &turned.legs[..] else {
        panic!("{turned:?}")
    };
    // (1, 9) to the inner corner (2, 2), then to (19, 1).
    let angle = 7.0_f64.atan2(1.0) - 1.0_f64.atan2(17.0);
    near((second.turn, second.turn), angle);
    near((first.end[0], second.start[0]), 2.0);
    assert!(second.entrance.is_none());
}

#[test]
fn no_way_out_has_no_legs_and_no_target() {
    let found = House::new()
        .space("corridor", corridor())
        .space("cell", cuboid([30.0, 32.0], [0.0, 2.0], [0.0, 2.5]))
        .legs(("cell", [31.0, 1.0]), &[("corridor", [1.0, 1.0])], None);
    assert_eq!(found.target, None);
    assert!(found.legs.is_empty() && found.evidence.exact);
}

/// The farthest point of a corridor in a house turned against the axes, where
/// corners of one wall line lie a rounding beside it (axiolid/kernel#588): as
/// far as in the house on the axes, and a point a walk may start at.
#[test]
fn a_turned_house_has_the_farthest_point_of_one_on_the_axes() {
    let farthest = |turned: bool| {
        let at = |x: f64, y: f64| {
            if turned {
                [0.8 * x - 0.6 * y, 0.6 * x + 0.8 * y]
            } else {
                [x, y]
            }
        };
        let block = |x: [f64; 2], y: [f64; 2], z: [f64; 2]| {
            body(
                &[
                    at(x[0], y[0]),
                    at(x[1], y[0]),
                    at(x[1], y[1]),
                    at(x[0], y[1]),
                ],
                z,
            )
        };
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("corridor"), block([0.0, 20.0], [0.0, 2.0], [0.0, 2.5]))
            .with_mesh(id("room"), block([0.0, 4.0], [2.2, 6.2], [0.0, 2.5]))
            .with_mesh(id("door"), block([0.2, 1.2], [2.0, 2.2], [0.0, 2.1]));
        let service = MetricRoutingServiceHandle::new(Arc::new(
            AxiolidMetricRoutingService::new(geometry, source())
                .with_surface(id("corridor"))
                .with_surface(id("room"))
                .with_portal(id("door")),
        ));
        let [x, y] = at(19.0, 1.0);
        let out = MetricPoint::try_new(id("corridor"), [x, y, 0.0]).unwrap();
        let connectors = ConnectorRouting::try_new(Vec::new(), ClimbLength::slope()).unwrap();
        let profile = MobilityProfile::try_new(0.0, 2.0, 0.02, 0.0).unwrap();
        let request = |space: &str| {
            FarthestPointRequest::try_new(id(space), vec![out.clone()], profile, 0.01).unwrap()
        };
        ["corridor", "room"].map(|space| {
            let across = request(space).with_connectors(connectors.clone());
            [request(space), across].map(|request| {
                let found = service.farthest_point(&request).unwrap();
                let FarthestPointOutcome::Bounded(found) = found else {
                    panic!("{space} is cut off")
                };
                service
                    .route_legs(&RouteLegsRequest {
                        origin: found.witness().clone(),
                        targets: vec![out.clone()],
                        profile,
                        connectors: connectors.clone(),
                        turn: None,
                    })
                    .unwrap();
                let distance = *found.distance();
                (distance.lower_metres(), distance.upper_metres())
            })
        })
    };
    let (straight, turned) = (farthest(false), farthest(true));
    for (a, b) in straight.iter().flatten().zip(turned.iter().flatten()) {
        assert!(
            (a.0 - b.0).abs() < 0.011 && (a.1 - b.1).abs() < 0.011,
            "{a:?} {b:?}"
        );
    }
}
