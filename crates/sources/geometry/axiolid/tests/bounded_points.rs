//! Walks from and to points known only within a bound (#544): the interval
//! holds the walk between every two positions the points may have, and a
//! start whose surroundings are not proven free is refused by name.

mod invented;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidMetricRoutingService, AxiolidPlanSpanService};
use axioval_engine::{
    FarthestPointOutcome, FarthestPointRequest, ForcedWalkOutcome, ForcedWalkRequest,
    LengthInterval, MetricPoint, MetricRouteOutcome, MetricRouteRequest, MetricRoutingService,
    MobilityProfile, NearestTargetOutcome, NearestTargetRequest, PlanSpanService,
};
use axioval_ir::{ObjectId, SourceId};
use invented::{prism, random};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// Where the plan is laid: a turn and a shift.
#[derive(Clone, Copy)]
struct Laid {
    turn: (f64, f64),
    shift: [f64; 2],
}

impl Laid {
    fn at(self, [x, y]: [f64; 2]) -> [f64; 2] {
        let (cos, sin) = self.turn;
        [
            cos * x - sin * y + self.shift[0],
            sin * x + cos * y + self.shift[1],
        ]
    }

    /// A closed, outward-oriented box over a rectangle of the plan.
    fn cuboid(self, [x0, y0, z0]: [f64; 3], [x1, y1, z1]: [f64; 3]) -> TriMesh {
        let points = [z0, z1]
            .iter()
            .flat_map(|z| {
                [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(|corner| {
                    let [x, y] = self.at(corner);
                    Point3::new(x, y, *z)
                })
            })
            .collect();
        TriMesh::new(
            points,
            vec![
                0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2,
                7, 6, 3, 0, 4, 3, 4, 7,
            ],
        )
    }

    fn point(self, name: &str, at: [f64; 2]) -> MetricPoint {
        let [x, y] = self.at(at);
        MetricPoint::try_new(id(name), [x, y, 0.0]).unwrap()
    }
}

/// Three rooms 5 m by 4 m in a row, 0.2 m apart, joined by 1 m doorways at
/// opposite ends, a table in each room but the first, and a cabinet on the
/// far wall of the last.
fn flat(laid: Laid) -> AxiolidMetricRoutingService {
    let mut geometry = AxiolidGeometry::new().with_mesh(
        id("cabinet"),
        laid.cuboid([15.0, 1.5, 0.0], [15.4, 2.5, 1.8]),
    );
    for room in 0..3_u32 {
        let x = 5.2 * f64::from(room);
        geometry = geometry.with_mesh(
            id(&format!("room{room}")),
            laid.cuboid([x, 0.0, 0.0], [x + 5.0, 4.0, 3.0]),
        );
        if room > 0 {
            geometry = geometry.with_mesh(
                id(&format!("table{room}")),
                laid.cuboid([x + 1.5, 1.2, 0.0], [x + 2.0, 2.8, 0.8]),
            );
            let y = if room == 1 { 0.3 } else { 2.7 };
            geometry = geometry.with_mesh(
                id(&format!("door{room}")),
                laid.cuboid([x - 0.2, y, 0.0], [x, y + 1.0, 2.1]),
            );
        }
    }
    let service = (0..3).fold(
        AxiolidMetricRoutingService::new(geometry, source()),
        |service, room| service.with_surface(id(&format!("room{room}"))),
    );
    (1..3).fold(service, |service, door| {
        let door = id(&format!("door{door}"));
        service
            .with_clear_width(door.clone(), 0.95)
            .with_portal(door)
    })
}

fn body(radius: f64) -> MobilityProfile {
    MobilityProfile::try_new(radius, 2.0, 0.02, 0.0).unwrap()
}

/// `point` moved within its bound, straight out to it every other time.
fn moved(state: &mut u64, point: &MetricPoint) -> MetricPoint {
    let [x, y, z] = point.coordinates_metres();
    let angle = std::f64::consts::TAU * random(state);
    let far = if random(state) < 0.5 {
        1.0
    } else {
        random(state)
    };
    let by = 0.999_999 * far * point.within_metres();
    MetricPoint::try_new(
        point.subject().clone(),
        [x + by * angle.cos(), y + by * angle.sin(), z],
    )
    .unwrap()
}

/// Holds the answer for one position to the bounded one. Both hold that
/// position's walk, and the lower bound is the distance of a point, which the
/// bound moves by no more than itself. So is a point's upper bound; a body's
/// is the length of some walk proven, at one position maybe a longer one than
/// at another.
fn holds(wide: &LengthInterval, narrow: &LengthInterval, radius: f64, what: &str) {
    let above = if radius > 0.0 {
        narrow.lower_metres()
    } else {
        narrow.upper_metres()
    };
    assert!(
        wide.lower_metres() <= narrow.lower_metres() + 1e-12
            && above <= wide.upper_metres() + 1e-12,
        "{what} within {radius}: {narrow:?} outside {wide:?}"
    );
}

const LAID: [Laid; 3] = [
    Laid {
        turn: (1.0, 0.0),
        shift: [0.0; 2],
    },
    Laid {
        turn: (0.6, 0.8),
        shift: [1_000.0, 300.0],
    },
    Laid {
        turn: (0.866_025_403_784_438_6, 0.5),
        shift: [-20.0, 7.0],
    },
];

/// Nearest walks, single walks, walks up to an object, farthest points and
/// forced walks, for a point and a body, over bounds from a nanometre to
/// decimetres: every position's own answer lies within the bounded one.
#[test]
fn bounded_ends_bound_the_walks_between_all_their_positions() {
    assert!(sweep(544, &LAID[1..2], &[3e-9, 0.3], 1) >= 16);
}

/// The long sweep, over every placement and bound.
#[test]
#[ignore = "takes minutes; run by hand when the walks change"]
fn many_bounded_ends_bound_the_walks_between_all_their_positions() {
    assert!(sweep(0x0544_0544, &LAID, &[3e-9, 1e-4, 0.05, 0.3], 12) > 800);
}

/// Holds the answers for bounded points to those for `tries` positions of
/// each, counting the answers held.
#[allow(clippy::too_many_lines)]
fn sweep(mut state: u64, placements: &[Laid], bounds: &[f64], tries: usize) -> usize {
    let mut held = 0;
    for &laid in placements {
        let service = flat(laid);
        for &within in bounds {
            let bounded = |name: &str, at: [f64; 2]| laid.point(name, at).within(within).unwrap();
            let origin = bounded("room0", [2.5, 2.0]);
            let targets = vec![
                bounded("room1", [5.2 + 3.2, 2.0]),
                bounded("room2", [10.4 + 3.2, 2.0]),
            ];
            for radius in [0.0, 0.25] {
                let nearest = |origin: MetricPoint, targets: Vec<MetricPoint>| {
                    let request =
                        NearestTargetRequest::try_new(origin, targets, body(radius)).unwrap();
                    match service.nearest_target(&request).unwrap() {
                        NearestTargetOutcome::Reached(reached) => *reached.shortest_distance(),
                        other @ NearestTargetOutcome::Unreachable(_) => panic!("{other:?}"),
                    }
                };
                let route = |origin: MetricPoint, to: MetricPoint, approach: bool| {
                    let request = MetricRouteRequest::new(origin, to, body(radius));
                    let request = if approach {
                        request.approaching()
                    } else {
                        request
                    };
                    match service.route(&request).unwrap() {
                        MetricRouteOutcome::Reachable(route) => *route.shortest_distance(),
                        MetricRouteOutcome::Blocked(blocked) => panic!("{blocked:?}"),
                    }
                };
                let cabinet = laid
                    .point("cabinet", [15.2, 2.0])
                    .within(within.min(0.05))
                    .unwrap();
                let wide = [
                    nearest(origin.clone(), targets.clone()),
                    route(origin.clone(), targets[1].clone(), false),
                    route(origin.clone(), cabinet.clone(), true),
                ];
                assert!(wide.iter().all(|length| {
                    let width = length.upper_metres() - length.lower_metres();
                    // A proven sweep keeps millimetres off the corners.
                    radius > 0.0 || width <= 4.0 * within + 0.05
                }));
                for _ in 0..tries {
                    let start = moved(&mut state, &origin);
                    let ends: Vec<_> = targets.iter().map(|to| moved(&mut state, to)).collect();
                    holds(
                        &wide[0],
                        &nearest(start.clone(), ends.clone()),
                        radius,
                        "nearest",
                    );
                    holds(
                        &wide[1],
                        &route(start.clone(), ends[1].clone(), false),
                        radius,
                        "route",
                    );
                    let end = moved(&mut state, &cabinet);
                    holds(
                        &wide[2],
                        &route(start, end, true),
                        radius,
                        "up to an object",
                    );
                    held += 3;
                }
            }
            let farthest = |targets: Vec<MetricPoint>| {
                let request =
                    FarthestPointRequest::try_new(id("room0"), targets, body(0.0), 0.01).unwrap();
                match service.farthest_point(&request).unwrap() {
                    FarthestPointOutcome::Bounded(bounded) => bounded,
                    other @ FarthestPointOutcome::Unreachable(_) => panic!("{other:?}"),
                }
            };
            let forced = |origin: MetricPoint, targets: Vec<MetricPoint>| {
                let request =
                    ForcedWalkRequest::try_new(origin, targets, id("door1"), body(0.0), 0.01)
                        .unwrap();
                match service.forced_walk(&request).unwrap() {
                    ForcedWalkOutcome::Bounded(bounded) => {
                        LengthInterval::try_new(bounded.lower_metres(), bounded.upper_metres())
                            .unwrap()
                    }
                    ForcedWalkOutcome::NeverEntered(never) => panic!("{never:?}"),
                }
            };
            let (far, through) = (
                farthest(targets.clone()),
                forced(origin.clone(), targets.clone()),
            );
            for _ in 0..tries {
                let ends: Vec<_> = targets.iter().map(|to| moved(&mut state, to)).collect();
                // Each bracket holds the length somewhere, so the two meet.
                let one = farthest(ends.clone());
                assert!(
                    one.distance().lower_metres() <= far.distance().upper_metres()
                        && far.distance().lower_metres() <= one.distance().upper_metres()
                );
                let one = forced(moved(&mut state, &origin), ends);
                assert!(
                    one.lower_metres() <= through.upper_metres()
                        && through.lower_metres() <= one.upper_metres()
                );
                held += 2;
            }
        }
    }
    held
}

/// A start whose bound reaches a wall or a table is refused, though the
/// measured point stands free; one near a doorway only where the door is too
/// narrow for the body.
#[test]
fn a_start_that_may_stand_in_a_wall_or_a_shut_door_is_refused_by_name() {
    let laid = LAID[0];
    let service = flat(laid);
    let walk = |at: [f64; 2], within: f64, radius: f64| {
        let origin = laid.point("room1", at).within(within).unwrap();
        let request = NearestTargetRequest::try_new(
            origin,
            vec![laid.point("room0", [2.5, 2.0])],
            body(radius),
        )
        .unwrap();
        service.nearest_target(&request)
    };
    // Room 1 runs from x 5.2 to 10.2, its table from 6.7 to 7.2, and its
    // first doorway takes y 0.3 to 1.3 in x 5.0 to 5.2.
    for (at, free, blocked, radius) in [
        // 0.2 m from the wall at y 0.
        ([8.5, 0.2], 0.19, 0.21, 0.0),
        // 0.3 m from the table.
        ([7.5, 2.0], 0.29, 0.31, 0.0),
        // A body needs its own room beside it.
        ([7.5, 2.0], 0.04, 0.06, 0.25),
        // In the doorway, 0.5 m from both jambs.
        ([5.1, 0.8], 0.49, 0.51, 0.0),
    ] {
        assert!(walk(at, free, radius).is_ok(), "{at:?} within {free}");
        let refused = walk(at, blocked, radius).unwrap_err().to_string();
        assert!(
            refused.contains("room1 stands somewhere within")
                && refused.contains("not proven free"),
            "{at:?} within {blocked}: {refused}"
        );
    }
    // 0.98 m wide in an opening of 1 m that is 0.95 m clear.
    let refused = walk([5.1, 0.8], 1e-3, 0.49).unwrap_err().to_string();
    assert!(refused.contains("too narrow for the body"), "{refused}");
    // The reach up to a cabinet whose point may lie outside it, in the wall
    // behind, is not proven.
    let end = laid.point("cabinet", [15.2, 2.0]).within(0.3).unwrap();
    let request =
        MetricRouteRequest::new(laid.point("room0", [2.5, 2.0]), end, body(0.0)).approaching();
    let refused = service.route(&request).unwrap_err().to_string();
    assert!(
        refused.contains("the reach to it is not proven free"),
        "{refused}"
    );
}

/// A target that may stand in a table bounds the walk from below by its
/// straight line and hides no other; one on another floor stays unreachable
/// while its bound keeps to that floor.
#[test]
fn a_target_that_may_stand_in_a_table_counts_by_its_straight_line() {
    let laid = LAID[0];
    let service = flat(laid);
    let start = laid.point("room0", [2.5, 2.0]);
    let nearest = |targets: Vec<MetricPoint>| {
        let request = NearestTargetRequest::try_new(start.clone(), targets, body(0.0)).unwrap();
        service.nearest_target(&request)
    };
    let beside = |within: f64| laid.point("room1", [6.6, 2.0]).within(within).unwrap();
    let beyond = laid.point("room2", [13.6, 2.0]);
    let NearestTargetOutcome::Reached(both) = nearest(vec![beside(0.2), beyond.clone()]).unwrap()
    else {
        panic!("room 2 is reached");
    };
    assert_eq!(both.target(), 1);
    let low = both.shortest_distance().lower_metres();
    assert!((low - 3.9).abs() < 1e-6, "4.1 m straight less 0.2 m: {low}");
    let refused = nearest(vec![beside(0.2)]).unwrap_err().to_string();
    assert!(
        refused.contains("room1 stands somewhere within"),
        "{refused}"
    );
    assert!(nearest(vec![beside(0.05)]).is_ok());

    let above = AxiolidGeometry::new()
        .with_mesh(id("low"), laid.cuboid([0.0, 0.0, 0.0], [5.0, 4.0, 3.0]))
        .with_mesh(id("high"), laid.cuboid([0.0, 0.0, 3.3], [5.0, 4.0, 6.0]))
        .with_mesh(id("pit"), laid.cuboid([2.0, 1.5, 0.0], [3.0, 2.5, 1.0]));
    let service = AxiolidMetricRoutingService::new(above, source())
        .with_surface(id("low"))
        .with_surface(id("high"));
    let up = |within: f64| {
        let [x, y] = laid.at([2.5, 2.0]);
        let target = MetricPoint::try_new(id("high"), [x, y, 3.3])
            .and_then(|point| point.within(within))
            .unwrap();
        // The start may even stand in the pit: no walk leaves its floor.
        let start = laid.point("low", [2.5, 2.0]).within(1e-6).unwrap();
        let request = NearestTargetRequest::try_new(start, vec![target], body(0.3)).unwrap();
        service.nearest_target(&request)
    };
    assert!(matches!(up(1e-6), Ok(NearestTargetOutcome::Unreachable(_))));
    let refused = up(2.1).unwrap_err().to_string();
    assert!(refused.contains("another floor"), "{refused}");
}

/// Two rooms of 5 m by 4 m side by side, walked between their measured
/// centres through a doorway at a random height of the plan, turned and far
/// from the origin (#544). Outlines whose corners are exact, or each
/// rounded a little otherwise above than below, are measured, the known distance within the answer and the
/// answer within micrometres of it; a tessellated room is refused by name.
#[test]
fn rooms_with_exact_rounded_and_tessellated_outlines_are_walked_as_far_as_known() {
    let mut state = 0x0544_0546;
    let mut found = [0; 3];
    for case in 0..60 {
        let turn = [(1.0, 0.0), (0.6, 0.8), (30.0_f64.to_radians().cos(), 0.5)][case % 3];
        let far = [0.0, 1_000.0, 450_000.0][case / 3 % 3];
        let laid = Laid {
            turn,
            shift: [far + random(&mut state), 3.0 * far + random(&mut state)],
        };
        let door = (3.0 * random(&mut state).abs() * 8.0).round() / 8.0;
        // A chamfer as deep at every corner leaves the centre in place.
        let cut = 0.1 + 0.4 * random(&mut state).abs();
        let noise = [0.0, 1e-10, 3e-10][case / 9 % 3];
        let mut room = |x: f64| {
            let outline = [
                [x + cut, 0.0],
                [x + 5.0 - cut, 0.0],
                [x + 5.0, cut],
                [x + 5.0, 4.0 - cut],
                [x + 5.0 - cut, 4.0],
                [x + cut, 4.0],
                [x, 4.0 - cut],
                [x, cut],
            ];
            let outline = outline.iter().map(|at| laid.at(*at)).collect();
            let (points, indices) = prism(outline, [0.0, 3.0], false);
            let mut moved = |value: f64| value + noise * random(&mut state);
            let points = points
                .into_iter()
                .map(|at| Point3::new(moved(at.x), moved(at.y), at.z))
                .collect();
            TriMesh::new(points, indices)
        };
        // The doorway keeps to the straight part of the wall.
        let door = door.clamp(0.5, 2.5);
        let tessellated = case % 5 == 4;
        let mut geometry = AxiolidGeometry::new()
            .with_mesh(id("a"), room(0.0))
            .with_mesh(
                id("door"),
                laid.cuboid([5.0, door, 0.0], [5.2, door + 1.0, 2.1]),
            );
        geometry = if tessellated {
            geometry.with_tessellated_mesh(id("b"), room(5.2), 1e-3)
        } else {
            geometry.with_mesh(id("b"), room(5.2))
        };
        let spans = AxiolidPlanSpanService::new(geometry.clone(), source());
        let service = AxiolidMetricRoutingService::new(geometry, source())
            .with_surface(id("a"))
            .with_surface(id("b"))
            .with_portal(id("door"));
        let centre = |name: &str| {
            let centre = spans.measure_centre(&id(name)).unwrap();
            let [x, y] = centre.point();
            MetricPoint::try_new(id(name), [x, y, 0.0])
                .and_then(|point| point.within(centre.radius_metres()))
                .unwrap()
        };
        let (from, to) = (centre("a"), centre("b"));
        let rounded = from.within_metres() > 0.0 || to.within_metres() > 0.0;
        let request = NearestTargetRequest::try_new(from, vec![to], body(0.0)).unwrap();
        let answer = service.nearest_target(&request);
        if tessellated {
            let refused = answer.unwrap_err().to_string();
            assert!(refused.contains("tessellation"), "case {case}: {refused}");
            found[2] += 1;
            continue;
        }
        let aside = (door - 2.0).max(2.0 - (door + 1.0)).max(0.0);
        let known = 2.0 * 2.5_f64.hypot(aside) + 0.2;
        let NearestTargetOutcome::Reached(reached) = answer.unwrap() else {
            panic!("case {case}: the rooms are joined");
        };
        let measured = reached.shortest_distance();
        let slack = 1e-15 * (10.0 + 4.0 * far) + 1e-12 + 4.0 * noise;
        assert!(
            measured.lower_metres() <= known + slack && known <= measured.upper_metres() + slack,
            "case {case}: {known} outside {measured:?}"
        );
        assert!(
            measured.upper_metres() - measured.lower_metres() < 1e-3,
            "case {case}: {measured:?}"
        );
        found[usize::from(rounded)] += 1;
    }
    assert!(found.iter().all(|count| *count >= 6), "{found:?}");
}
