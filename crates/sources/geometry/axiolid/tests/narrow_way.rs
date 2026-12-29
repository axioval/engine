//! How narrow the way over a surface is (#633).
#![allow(missing_docs)]

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::AxiolidGeometry;
use axioval_axiolid::driving::driving;
use axioval_engine::{
    DrivenSide, DrivingError, MetricDirection, NarrowPlace, NarrowWayRequest, NarrowWays,
    SweptDoor, SwingSector,
};
use axioval_ir::{ObjectId, SourceId};

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "model").unwrap(), local).unwrap()
}

type Corner = [f64; 3];
type Place = (f64, Corner);

/// Turns no axis lies on, and one far out.
const PLACES: [Place; 5] = [
    (0.0, [0.0; 3]),
    (0.37, [2.0, 9.0, -4.0]),
    (std::f64::consts::FRAC_PI_4, [0.0; 3]),
    (2.2, [1500.0, -300.0, 90.0]),
    (1.1, [412_000.0, 5_653_000.0, 240.0]),
];

fn turned([x, y, z]: Corner, (turn, shift): Place) -> Corner {
    [
        x * turn.cos() - y * turn.sin() + shift[0],
        x * turn.sin() + y * turn.cos() + shift[1],
        z + shift[2],
    ]
}

/// A prism over a plan outline seen anticlockwise, its top face cut into
/// triangles by ears.
fn prism(outline: &[[f64; 2]], (low, high): (f64, f64), place: Place) -> TriMesh {
    let count = outline.len();
    let mut points: Vec<Point3> = Vec::new();
    for z in [low, high] {
        points.extend(
            outline
                .iter()
                .map(|[x, y]| Point3::from(turned([*x, *y, z], place))),
        );
    }
    let mut left: Vec<usize> = (0..count).collect();
    let mut indices: Vec<u32> = Vec::new();
    let of = |index: usize| u32::try_from(index).unwrap();
    let cross = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    while left.len() > 2 {
        let ear = (0..left.len())
            .find(|&at| {
                let [a, b, c] = [left.len() - 1, 0, 1].map(|off| left[(at + off) % left.len()]);
                let corners = [outline[a], outline[b], outline[c]];
                cross(corners[0], corners[1], corners[2]) > 1e-12
                    && left.iter().all(|&other| {
                        [a, b, c].contains(&other) || {
                            let p = outline[other];
                            (0..3).any(|side| {
                                cross(corners[side], corners[(side + 1) % 3], p) < -1e-12
                            })
                        }
                    })
            })
            .unwrap();
        let [a, b, c] = [left.len() - 1, 0, 1].map(|off| left[(ear + off) % left.len()]);
        indices.extend([a, c, b].map(of));
        indices.extend([a + count, b + count, c + count].map(of));
        left.remove(ear);
    }
    for i in 0..count {
        let j = (i + 1) % count;
        indices.extend([i, j, count + j, i, count + j, count + i].map(of));
    }
    TriMesh::new(points, indices)
}

fn rect((x0, x1): (f64, f64), (y0, y1): (f64, f64)) -> Vec<[f64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn round([x, y]: [f64; 2], radius: f64) -> Vec<[f64; 2]> {
    (0..24)
        .map(|step| {
            let angle = f64::from(step) * std::f64::consts::TAU / 24.0;
            [x + radius * angle.cos(), y + radius * angle.sin()]
        })
        .collect()
}

fn asking(side: DrivenSide) -> NarrowWayRequest {
    NarrowWayRequest {
        surface: id("way"),
        continuing: Vec::new(),
        side,
        obstacles: Vec::new(),
        possible_obstacles: Vec::new(),
        swept: Vec::new(),
        possible_swept: Vec::new(),
        unread_doors: Vec::new(),
        band: (0.0, 2.0),
        recess: None,
        user_width: 0.6,
        below: Some(1.5),
    }
}

fn ask(geometry: AxiolidGeometry, request: NarrowWayRequest) -> Result<NarrowWays, DrivingError> {
    driving(geometry).narrow_ways(request)
}

fn is(bounds: (f64, f64), value: f64) {
    assert!(
        (bounds.0 - value).abs() < 1.0e-6 && (bounds.1 - value).abs() < 1.0e-6,
        "{bounds:?} is not {value}"
    );
}

fn lies(place: &NarrowPlace, at: Corner, by: Place) {
    let [x, y, z] = turned(at, by);
    let [px, py] = place.middle;
    assert!(
        (px - x).hypot(py - y) < 1.0e-3 && (place.height.0 - z).abs() < 1.0e-6,
        "{place:?} is not at {:?}",
        [x, y, z]
    );
}

/// 20 m of corridor, 2 m wide but for 3 m of it.
fn jogged() -> Vec<[f64; 2]> {
    vec![
        [0.0, 0.0],
        [8.0, 0.0],
        [8.0, 0.8],
        [11.0, 0.8],
        [11.0, 0.0],
        [20.0, 0.0],
        [20.0, 2.0],
        [0.0, 2.0],
    ]
}

#[test]
fn a_corridor_is_as_wide_as_its_narrowest_stretch() {
    for place in PLACES {
        let geometry =
            AxiolidGeometry::new().with_mesh(id("way"), prism(&jogged(), (0.0, 2.5), place));
        let found = ask(geometry, asking(DrivenSide::Floor)).unwrap();
        is(found.narrowest, 1.2);
        assert_eq!(found.places.len(), 1, "{:?}", found.places);
        let narrow = &found.places[0];
        is(narrow.width, 1.2);
        is(narrow.length, 3.0);
        assert!(narrow.certain && narrow.bypassed == Some(false));
        assert!(found.evidence.exact);
        lies(narrow, [9.5, 1.4, 0.0], place);
    }
}

#[test]
fn a_corner_leaves_both_legs_as_wide_as_they_are() {
    let corner = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 8.0],
        [8.0, 8.0],
        [8.0, 1.4],
        [0.0, 1.4],
    ];
    for place in PLACES {
        let geometry =
            AxiolidGeometry::new().with_mesh(id("way"), prism(&corner, (0.0, 2.5), place));
        let found = ask(geometry, asking(DrivenSide::Floor)).unwrap();
        is(found.narrowest, 1.4);
        assert_eq!(found.places.len(), 1, "{:?}", found.places);
        is(found.places[0].width, 1.4);
    }
}

#[test]
fn beside_a_column_the_wider_side_is_the_way() {
    for place in PLACES {
        // A square column off the middle of a pavement 2.4 m wide: 0.4 m
        // behind it, 1.6 m before it. The pavement is a slab.
        let geometry = AxiolidGeometry::new()
            .with_mesh(
                id("way"),
                prism(&rect((0.0, 20.0), (0.0, 2.4)), (-0.3, 0.0), place),
            )
            .with_mesh(
                id("post"),
                prism(&rect((9.8, 10.2), (0.4, 0.8)), (0.0, 3.0), place),
            )
            // What hangs above the band or lies flat on the slab is no
            // obstacle.
            .with_mesh(
                id("sign"),
                prism(&rect((4.0, 5.0), (0.0, 2.4)), (2.2, 2.6), place),
            )
            .with_mesh(
                id("slab"),
                prism(&rect((0.0, 20.0), (0.0, 2.4)), (-0.6, 0.0), place),
            );
        let request = NarrowWayRequest {
            obstacles: vec![id("post"), id("sign"), id("slab")],
            below: Some(1.8),
            ..asking(DrivenSide::Top)
        };
        let found = ask(geometry, request).unwrap();
        is(found.narrowest, 1.6);
        assert_eq!(found.places.len(), 2, "{:?}", found.places);
        is(found.places[0].width, 0.4);
        assert_eq!(found.places[0].bypassed, Some(true));
        is(found.places[1].width, 1.6);
        is(found.places[1].length, 0.4);
        assert_eq!(found.places[1].bypassed, Some(false));
        lies(&found.places[1], [10.0, 1.6, 0.0], place);
    }
}

#[test]
fn a_round_column_bounds_the_way_by_its_deviation() {
    // A circle's polygon lies inside it, by at most `off`.
    let off = 0.3 * (1.0 - (std::f64::consts::PI / 24.0).cos());
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("way"),
            prism(&rect((0.0, 20.0), (0.0, 2.0)), (0.0, 2.5), PLACES[1]),
        )
        .with_tessellated_mesh(
            id("post"),
            prism(&round([10.0, 0.5], 0.3), (0.0, 2.5), PLACES[1]),
            off,
        );
    let found = ask(
        geometry,
        NarrowWayRequest {
            obstacles: vec![id("post")],
            ..asking(DrivenSide::Floor)
        },
    )
    .unwrap();
    let (low, high) = found.narrowest;
    assert!(
        low <= 1.2 && 1.2 <= high && high - low < 4.0 * off,
        "{low} {high}"
    );
    assert!(!found.evidence.exact);
    assert_eq!(found.places.len(), 2, "{:?}", found.places);
    assert!(found.places.iter().all(|place| place.certain));
}

#[test]
fn a_door_standing_open_narrows_the_way_by_its_leaf() {
    for place in PLACES {
        let direction = |x: f64, y: f64| {
            let [x, y, _] = turned([x, y, 0.0], (place.0, [0.0; 3]));
            MetricDirection::try_new([x, y, 0.0]).unwrap()
        };
        let sector = SwingSector::try_new(
            turned([5.0, 0.0, 0.0], place),
            0.9,
            direction(1.0, 0.0),
            direction(0.0, 1.0),
            false,
        )
        .unwrap();
        let geometry = AxiolidGeometry::new().with_mesh(
            id("way"),
            prism(&rect((0.0, 12.0), (0.0, 2.1)), (0.0, 2.5), place),
        );
        let door = SweptDoor::try_new(id("door"), vec![sector]).unwrap();
        let request = NarrowWayRequest {
            swept: vec![door.clone()],
            ..asking(DrivenSide::Floor)
        };
        let found = ask(geometry.clone(), request).unwrap();
        assert!(
            found.narrowest.0 <= 1.2 + 1e-6 && 1.2 - 1e-6 <= found.narrowest.1,
            "{:?}",
            found.narrowest
        );
        assert!(found.narrowest.1 - found.narrowest.0 < 0.01);
        // One that may or may not count leaves both answers open.
        let request = NarrowWayRequest {
            possible_swept: vec![door],
            ..asking(DrivenSide::Floor)
        };
        let found = ask(geometry, request).unwrap();
        assert!(found.narrowest.0 <= 1.2 + 1e-6 && found.narrowest.1 >= 2.1 - 1e-6);
        assert!(found.places.iter().all(|place| !place.certain));
    }
}

#[test]
fn a_door_whose_leaves_are_unknown_refuses_only_the_ways_it_may_reach() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("way"),
            prism(&rect((0.0, 12.0), (0.0, 2.1)), (0.0, 2.5), PLACES[1]),
        )
        .with_mesh(
            id("near"),
            prism(&rect((5.0, 5.9), (-0.5, -0.4)), (0.0, 2.0), PLACES[1]),
        )
        .with_mesh(
            id("far"),
            prism(&rect((5.0, 5.9), (-2.0, -1.9)), (0.0, 2.0), PLACES[1]),
        );
    let unread = |doors: &[&str]| NarrowWayRequest {
        unread_doors: doors
            .iter()
            .map(|door| (id(door), "it states no operation".to_owned()))
            .collect(),
        ..asking(DrivenSide::Floor)
    };
    is(
        ask(geometry.clone(), unread(&["far"])).unwrap().narrowest,
        2.1,
    );
    let error = ask(geometry.clone(), unread(&["far", "near"]))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("near") && error.contains("states no operation"),
        "{error}"
    );
    // One without a body may stand anywhere.
    assert!(ask(geometry, unread(&["elsewhere"])).is_err());
}

#[test]
fn an_object_that_may_stand_in_the_way_leaves_its_width_open() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("way"),
            prism(&rect((0.0, 12.0), (0.0, 2.0)), (0.0, 2.5), PLACES[1]),
        )
        .with_mesh(
            id("cupboard"),
            prism(&rect((4.0, 5.0), (0.0, 0.6)), (0.0, 1.0), PLACES[1]),
        )
        .with_mesh(
            id("printer"),
            prism(&rect((8.0, 9.0), (0.0, 0.9)), (0.0, 1.0), PLACES[1]),
        );
    let request = NarrowWayRequest {
        obstacles: vec![id("cupboard")],
        possible_obstacles: vec![id("printer")],
        ..asking(DrivenSide::Floor)
    };
    let found = ask(geometry.clone(), request.clone()).unwrap();
    is((found.narrowest.0, found.narrowest.0), 1.1);
    is((found.narrowest.1, found.narrowest.1), 1.4);
    let told: Vec<_> = found
        .places
        .iter()
        .map(|place| ((place.width.0 * 1e3).round(), place.certain))
        .collect();
    assert_eq!(told, [(1100.0, false), (1400.0, true)]);

    // One that cannot be measured is refused, never left out.
    let error = ask(
        geometry.clone().with_unmeasured(id("crate"), "no kernel"),
        NarrowWayRequest {
            obstacles: vec![id("crate")],
            ..request.clone()
        },
    )
    .unwrap_err();
    assert!(error.to_string().contains("crate"), "{error}");
    // One known only to lie within a solid may take all of it or nothing.
    let bounded = geometry
        .with_unmeasured(id("crate"), "no kernel")
        .with_unmeasured_enclosure(
            id("crate"),
            prism(&rect((10.0, 10.5), (0.0, 0.5)), (0.0, 1.0), PLACES[1]),
            Some(0.0),
            None,
        );
    let found = ask(
        bounded,
        NarrowWayRequest {
            obstacles: vec![id("crate")],
            possible_obstacles: Vec::new(),
            ..request
        },
    )
    .unwrap();
    assert!(
        found.narrowest.0 < 1.51 && found.narrowest.1 >= 2.0 - 1e-6,
        "{:?}",
        found.narrowest
    );
}

#[test]
fn a_way_in_pieces_is_one_where_they_meet() {
    for place in PLACES {
        // Slabs of 1 m along a pavement 1.8 m wide: alone, none is a way.
        let mut geometry = AxiolidGeometry::new();
        let names = ["way", "b", "c", "d", "e"];
        for (index, name) in names.iter().enumerate() {
            // The last lies a joint of 8 mm off, and one storey up lies more.
            let from = f64::from(u8::try_from(index).unwrap());
            let gap = if index == 4 { 0.008 } else { 0.0 };
            geometry = geometry.with_mesh(
                id(name),
                prism(
                    &rect((from + gap, from + 1.0), (0.0, 1.8)),
                    (-0.2, 0.0),
                    place,
                ),
            );
        }
        geometry = geometry.with_mesh(
            id("above"),
            prism(&rect((0.0, 5.0), (0.0, 0.9)), (2.9, 3.0), place),
        );
        let alone = NarrowWayRequest {
            below: Some(2.0),
            ..asking(DrivenSide::Top)
        };
        let found = ask(geometry.clone(), alone.clone()).unwrap();
        is((found.narrowest.0, found.narrowest.0), 1.0);
        assert!(found.places.is_empty());
        let found = ask(
            geometry,
            NarrowWayRequest {
                continuing: names[1..]
                    .iter()
                    .map(|name| id(name))
                    .chain([id("above")])
                    .collect(),
                ..alone
            },
        )
        .unwrap();
        assert!(
            (found.narrowest.0 - 1.8).abs() < 1e-3,
            "{:?}",
            found.narrowest
        );
    }
}

#[test]
fn a_way_that_is_closed_has_no_width() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("way"),
            prism(&rect((0.0, 12.0), (0.0, 2.0)), (0.0, 2.5), PLACES[1]),
        )
        .with_mesh(
            id("wall"),
            prism(&rect((5.0, 5.2), (-0.1, 2.1)), (0.0, 1.0), PLACES[1]),
        );
    let request = NarrowWayRequest {
        obstacles: vec![id("wall")],
        ..asking(DrivenSide::Floor)
    };
    let found = ask(geometry.clone(), request.clone()).unwrap();
    is(found.narrowest, 0.0);
    is(found.places[0].width, 0.0);
    is(found.places[0].length, 0.2);
    // Above the obstacle the way is open.
    let found = ask(
        geometry,
        NarrowWayRequest {
            band: (1.2, 2.0),
            ..request
        },
    )
    .unwrap();
    is(found.narrowest, 2.0);
}

#[test]
fn a_request_that_is_none_is_refused() {
    let geometry = AxiolidGeometry::new().with_mesh(
        id("way"),
        prism(&rect((0.0, 12.0), (0.0, 2.0)), (0.0, 2.5), PLACES[0]),
    );
    for request in [
        NarrowWayRequest {
            band: (2.0, 1.0),
            ..asking(DrivenSide::Floor)
        },
        NarrowWayRequest {
            below: Some(f64::NAN),
            ..asking(DrivenSide::Floor)
        },
    ] {
        assert!(ask(geometry.clone(), request).is_err());
    }
    assert!(ask(AxiolidGeometry::new(), asking(DrivenSide::Floor)).is_err());
}
