//! `axioval:derived.adjacent-across` over real Axiolid geometry.
//!
//! Rooms `a` (x 0..4) and `b` (x 4.2..8) stand either side of wall `w`
//! (x 4..4.2); wall `e` (x -0.2..0) has `a` on one side only. A slab `s`
//! (z 3..3.2) covers both, with room `up` above it. Everything below the
//! slab is 3 m high.

use std::sync::Arc;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidDerivedRelationshipService, AxiolidGeometry};
use axioval_engine::{
    AdjacentSide, Derivation, DerivedRelationshipServiceHandle, RelationshipQuery,
    RelationshipSelectionError, RelationshipSelectionRequest, SemanticRelationship,
    TraversalDirection, across_side,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").expect("valid source")
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).expect("valid id")
}

/// A closed, outward-oriented box.
fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
    let (points, indices) = parts(min, max);
    TriMesh::new(points, indices)
}

/// A box's points and triangles.
fn parts(min: [f64; 3], max: [f64; 3]) -> (Vec<Point3>, Vec<u32>) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let points = vec![
        Point3::new(x0, y0, z0),
        Point3::new(x1, y0, z0),
        Point3::new(x1, y1, z0),
        Point3::new(x0, y1, z0),
        Point3::new(x0, y0, z1),
        Point3::new(x1, y0, z1),
        Point3::new(x1, y1, z1),
        Point3::new(x0, y1, z1),
    ];
    let indices = vec![
        0, 2, 1, 0, 3, 2, // floor, facing down
        4, 5, 6, 4, 6, 7, // ceiling, facing up
        0, 1, 5, 0, 5, 4, // sides
        1, 2, 6, 1, 6, 5, //
        2, 3, 7, 2, 7, 6, //
        3, 0, 4, 3, 4, 7,
    ];
    (points, indices)
}

const SPACES: &[&str] = &["a", "b", "up"];

fn geometry() -> AxiolidGeometry {
    AxiolidGeometry::new()
        .with_mesh(id("a"), cuboid([0.0, 0.0, 0.0], [4.0, 4.0, 3.0]))
        .with_mesh(id("b"), cuboid([4.2, 0.0, 0.0], [8.0, 4.0, 3.0]))
        .with_mesh(id("up"), cuboid([0.0, 0.0, 3.2], [8.0, 4.0, 6.0]))
        .with_mesh(id("w"), cuboid([4.0, 0.0, 0.0], [4.2, 4.0, 3.0]))
        .with_mesh(id("e"), cuboid([-0.2, 0.0, 0.0], [0.0, 4.0, 3.0]))
        .with_mesh(id("s"), cuboid([0.0, 0.0, 3.0], [8.0, 4.0, 3.2]))
}

fn service(geometry: AxiolidGeometry, spaces: &[&str]) -> DerivedRelationshipServiceHandle {
    let mut service = AxiolidDerivedRelationshipService::new(geometry);
    for space in spaces {
        service = service.with_space(id(space));
    }
    for element in ["w", "e", "s", "bent"] {
        service = service.with_separating_element(id(element));
    }
    DerivedRelationshipServiceHandle::new(Arc::new(service))
}

const ACROSS: &str = "axioval:derived.adjacent-across";

fn request(
    anchor: &str,
    universe: &[&str],
    direction: TraversalDirection,
) -> RelationshipSelectionRequest {
    RelationshipSelectionRequest::try_new(
        id(anchor),
        universe.iter().map(|local| id(local)).collect(),
        RelationshipQuery::Related {
            relationship: SemanticRelationship::try_new(ACROSS).unwrap(),
            direction,
            follow_chain: false,
        },
    )
    .unwrap()
}

/// The spaces beside `element` and the face each lies on, from the
/// evidence.
fn beside(
    handle: &DerivedRelationshipServiceHandle,
    element: &str,
) -> Result<Vec<(String, AdjacentSide)>, RelationshipSelectionError> {
    let universe = ["a", "b", "up", "w", "e", "s"];
    let selection = handle.select(&request(element, &universe, TraversalDirection::Forward))?;
    let mut found = Vec::new();
    for space in selection.candidates() {
        for item in selection.evidence() {
            if let Some(side) = across_side(&item.locator, &id(element), space) {
                found.push((space.local_id.clone(), side));
            }
        }
    }
    found.sort();
    Ok(found)
}

#[test]
fn a_wall_between_two_rooms_relates_to_both_one_on_each_face() {
    let handle = service(geometry(), SPACES);
    assert_eq!(
        beside(&handle, "w").unwrap(),
        [
            ("a".to_owned(), AdjacentSide::Negative),
            ("b".to_owned(), AdjacentSide::Positive)
        ]
    );
    // The canonical identity fixes the defaults, and every locator names it.
    let derivation = Derivation::parse(&SemanticRelationship::try_new(ACROSS).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        derivation.to_string(),
        "axioval:derived.adjacent-across;tolerance=0.05;overlap=0.3"
    );
}

#[test]
fn a_wall_with_a_room_on_one_side_relates_to_that_room_and_notes_the_other_face() {
    let handle = service(geometry(), SPACES);
    assert_eq!(
        beside(&handle, "e").unwrap(),
        [("a".to_owned(), AdjacentSide::Positive)]
    );
    let selection = handle
        .select(&request(
            "e",
            &["a", "b", "up"],
            TraversalDirection::Forward,
        ))
        .unwrap();
    assert!(
        selection
            .evidence()
            .iter()
            .any(|item| item.locator.contains("model/e:side=-") && item.locator.contains(":none")),
        "{:?}",
        selection.evidence()
    );
}

#[test]
fn a_slab_relates_to_the_rooms_above_and_below_it() {
    let handle = service(geometry(), SPACES);
    assert_eq!(
        beside(&handle, "s").unwrap(),
        [
            ("a".to_owned(), AdjacentSide::Negative),
            ("b".to_owned(), AdjacentSide::Negative),
            ("up".to_owned(), AdjacentSide::Positive)
        ]
    );
    // The room upstairs shares no height with the wall below it.
    assert!(
        !beside(&handle, "w")
            .unwrap()
            .iter()
            .any(|(space, _)| space == "up")
    );
}

#[test]
fn walking_backward_from_a_room_reaches_every_element_beside_it() {
    let handle = service(geometry(), SPACES);
    let selection = handle
        .select(&request(
            "b",
            &["a", "b", "up", "w", "e", "s"],
            TraversalDirection::Backward,
        ))
        .unwrap();
    let reached: Vec<&str> = selection
        .candidates()
        .iter()
        .map(|object| object.local_id.as_str())
        .collect();
    assert_eq!(reached, ["s", "w"]);
}

#[test]
fn a_room_whose_boundary_straddles_the_tolerance_leaves_the_wall_undecided() {
    // Exactly at the tolerance: rounding cannot tell within from beyond.
    let exact = geometry().with_mesh(id("b"), cuboid([4.25, 0.0, 0.0], [8.0, 4.0, 3.0]));
    let refused = beside(&service(exact, SPACES), "w").unwrap_err();
    assert!(
        matches!(&refused, RelationshipSelectionError::Unavailable(why) if why.contains("undecided")),
        "{refused:?}"
    );
    // A tessellated room 0.04 m away, within 0.02 m: it may be 0.06 m away.
    let tessellated =
        geometry().with_tessellated_mesh(id("b"), cuboid([4.24, 0.0, 0.0], [8.0, 4.0, 3.0]), 0.02);
    assert!(matches!(
        beside(&service(tessellated, SPACES), "w"),
        Err(RelationshipSelectionError::Unavailable(_))
    ));
    // Within its deviation of nothing: 0.01 m away it is surely beside.
    let near =
        geometry().with_tessellated_mesh(id("b"), cuboid([4.21, 0.0, 0.0], [8.0, 4.0, 3.0]), 0.01);
    assert_eq!(
        beside(&service(near, SPACES), "w").unwrap(),
        [
            ("a".to_owned(), AdjacentSide::Negative),
            ("b".to_owned(), AdjacentSide::Positive)
        ]
    );
    // Well beyond the tolerance it is surely not.
    let far = geometry().with_mesh(id("b"), cuboid([4.5, 0.0, 0.0], [8.0, 4.0, 3.0]));
    assert_eq!(
        beside(&service(far, SPACES), "w").unwrap(),
        [("a".to_owned(), AdjacentSide::Negative)]
    );
}

#[test]
fn a_room_meeting_the_wall_along_less_than_the_overlap_is_not_beside_it() {
    // `b` meets the wall's face along 0.2 m only (y 3.8..4).
    let short = geometry().with_mesh(id("b"), cuboid([4.2, 3.8, 0.0], [8.0, 8.0, 3.0]));
    assert_eq!(
        beside(&service(short, SPACES), "w").unwrap(),
        [("a".to_owned(), AdjacentSide::Negative)]
    );
}

#[test]
fn an_element_neither_a_straight_wall_nor_a_flat_slab_refuses() {
    // An L-shaped wall: two boxes in one mesh.
    let (mut points, mut indices) = parts([4.0, 0.0, 0.0], [4.2, 4.0, 3.0]);
    let (more, triangles) = parts([4.2, 3.8, 0.0], [6.0, 4.0, 3.0]);
    points.extend(more);
    indices.extend(triangles.iter().map(|index| index + 8));
    let bent = geometry().with_mesh(id("bent"), TriMesh::new(points, indices));
    let handle = service(bent, SPACES);
    let refused = handle
        .select(&request("bent", &["a", "b"], TraversalDirection::Forward))
        .unwrap_err();
    assert!(
        matches!(&refused, RelationshipSelectionError::Unavailable(why) if why.contains("bent")),
        "{refused:?}"
    );
}

/// A box turned by the unit direction `(c, s)` about its corner and moved to
/// `at`.
fn turned(size: [f64; 3], (c, s): (f64, f64), at: [f64; 3]) -> TriMesh {
    let (points, indices) = parts([0.0; 3], size);
    let points = points
        .into_iter()
        .map(|p| {
            Point3::new(
                at[0] + c * p.x - s * p.y,
                at[1] + s * p.x + c * p.y,
                at[2] + p.z,
            )
        })
        .collect();
    TriMesh::new(points, indices)
}

/// The box a missing boundary end is ruled out by (#505) encloses the body,
/// its chord deviation included, so the gap between two boxes never exceeds
/// the distance of any two points of the bodies.
#[test]
fn an_enclosing_box_never_puts_two_bodies_farther_apart_than_they_are() {
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let turns = [
        (1.0, 0.0),
        (0.6, 0.8),
        (3.0_f64.sqrt() / 2.0, 0.5),
        (half, -half),
        (-0.8, 0.6),
    ];
    let points = |mesh: &TriMesh| {
        use axiolid_mesh::TriangleMeshView;
        (0..mesh.position_count())
            .map(|index| mesh.position(index))
            .collect::<Vec<_>>()
    };
    for origin in [[0.0, 0.0, 0.0], [3_500_000.0, 5_600_000.0, 40.0]] {
        for wall_turn in turns {
            for room_turn in turns {
                for step in 0..12 {
                    let away = f64::from(step) * 0.7 - 3.0;
                    let wall = turned([6.0, 0.2, 3.0], wall_turn, origin);
                    let room = turned(
                        [4.0, 3.0, 2.5],
                        room_turn,
                        [origin[0] + away, origin[1] + away * 0.5, origin[2] + 1.0],
                    );
                    let deviation = 0.05;
                    let nearest = points(&wall)
                        .iter()
                        .flat_map(|a| points(&room).into_iter().map(move |b| (*a - b).length()))
                        .fold(f64::INFINITY, f64::min);
                    let handle = service(
                        AxiolidGeometry::new()
                            .with_mesh(id("w"), wall)
                            .with_tessellated_mesh(id("a"), room, deviation),
                        &["a"],
                    );
                    let (wall, room) = (
                        handle.enclosing_box(&id("w")).unwrap(),
                        handle.enclosing_box(&id("a")).unwrap(),
                    );
                    // The true room may bulge past its mesh by the deviation.
                    assert!(
                        wall.gap(&room) <= (nearest - deviation).max(0.0) + 1e-9,
                        "{wall_turn:?} {room_turn:?} {away}"
                    );
                }
            }
        }
    }
    // A body with no known place has no box.
    let handle = service(geometry(), SPACES);
    assert!(handle.enclosing_box(&id("nowhere")).is_none());
}

/// Plan rings with their elevations, lowest first.
type Rings = Vec<(Vec<[f64; 2]>, f64)>;

/// The closed solid through `rings`: the same number of plan corners at
/// each elevation, counter-clockwise, neighbouring rings joined by quads
/// and the first and last capped by ear clipping.
fn loft(rings: &[(Vec<[f64; 2]>, f64)]) -> (Vec<Point3>, Vec<u32>) {
    let count = rings[0].0.len();
    let points = rings
        .iter()
        .flat_map(|(ring, z)| ring.iter().map(|[x, y]| Point3::new(*x, *y, *z)))
        .collect();
    let at = |ring: usize, corner: usize| u32::try_from(ring * count + corner % count).unwrap();
    let mut indices = Vec::new();
    for [a, b, c] in ears(&rings[0].0) {
        indices.extend([at(0, a), at(0, c), at(0, b)]);
    }
    for ring in 0..rings.len() - 1 {
        for i in 0..count {
            let (a, b) = (at(ring, i), at(ring, i + 1));
            let (c, d) = (at(ring + 1, i + 1), at(ring + 1, i));
            indices.extend([a, b, c, a, c, d]);
        }
    }
    for [a, b, c] in ears(&rings[rings.len() - 1].0) {
        indices.extend([
            at(rings.len() - 1, a),
            at(rings.len() - 1, b),
            at(rings.len() - 1, c),
        ]);
    }
    (points, indices)
}

/// The triangles of a counter-clockwise simple polygon.
fn ears(ring: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let cross = |a: usize, b: usize, c: usize| {
        let (a, b, c) = (ring[a], ring[b], ring[c]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut found = Vec::new();
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n)
            .find(|&i| {
                let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
                cross(a, b, c) > 1e-12
                    && !left.iter().any(|&p| {
                        p != a
                            && p != b
                            && p != c
                            && cross(a, b, p) >= 0.0
                            && cross(b, c, p) >= 0.0
                            && cross(c, a, p) >= 0.0
                    })
            })
            .expect("a simple polygon has an ear");
        found.push([left[(ear + n - 1) % n], left[ear], left[(ear + 1) % n]]);
        left.remove(ear);
    }
    found.push([left[0], left[1], left[2]]);
    found
}

fn rectangle([x0, x1]: [f64; 2], [y0, y1]: [f64; 2]) -> Vec<[f64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// A prism over `plan`, with a point at mid height on every vertical edge
/// where `pierced`.
fn prism(plan: Vec<[f64; 2]>, [z0, z1]: [f64; 2], pierced: bool) -> (Vec<Point3>, Vec<u32>) {
    let mut rings = vec![(plan.clone(), z0)];
    if pierced {
        rings.push((plan.clone(), f64::midpoint(z0, z1)));
    }
    rings.push((plan, z1));
    loft(&rings)
}

/// Where the coordinates of a model lie: turned by a unit direction, moved
/// to a place, and each then moved by up to `noise` metres.
#[derive(Clone, Copy, Debug)]
struct Placed {
    turn: (f64, f64),
    at: [f64; 3],
    noise: f64,
    seed: u64,
}

const AS_WRITTEN: Placed = Placed {
    turn: (1.0, 0.0),
    at: [0.0; 3],
    noise: 0.0,
    seed: 0,
};

/// The offset of a model stated in map coordinates.
const FAR: [f64; 3] = [412_000.0, 5_653_000.0, 240.0];

/// A number in `[-1, 1)` from a running state (splitmix64).
fn random(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    #[allow(clippy::cast_precision_loss)]
    let unit = ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64;
    2.0 * unit - 1.0
}

impl Placed {
    fn place(mut self, (points, indices): (Vec<Point3>, Vec<u32>)) -> TriMesh {
        let (c, s) = self.turn;
        // Each body draws noise of its own.
        self.seed ^= points.iter().fold(0, |seed: u64, p| {
            seed.rotate_left(7) ^ (p.x + 3.0 * p.y + 7.0 * p.z).to_bits()
        });
        let points = points
            .into_iter()
            .map(|p| {
                let mut moved = |value: f64| value + self.noise * random(&mut self.seed);
                Point3::new(
                    moved(self.at[0] + c * p.x - s * p.y),
                    moved(self.at[1] + s * p.x + c * p.y),
                    moved(self.at[2] + p.z),
                )
            })
            .collect();
        TriMesh::new(points, indices)
    }
}

/// Two rooms `a` (y 0..3) and `b` (y 3.2..6.2) either side of wall `w`,
/// between slab `s` below them and slab `up` above, which reach over both;
/// all four are separating elements.
struct Storey {
    wall: Vec<[f64; 2]>,
    /// The rooms' extents along the wall.
    rooms: [[f64; 2]; 2],
    /// The slabs' rings, from their underside at 0 upwards.
    slab: fn() -> Rings,
    pierced: bool,
}

fn plate() -> Vec<[f64; 2]> {
    rectangle([0.0, 4.0], [0.0, 6.2])
}

fn plain_slab() -> Rings {
    vec![(plate(), 0.0), (plate(), 0.2)]
}

fn pierced_slab() -> Rings {
    vec![(plate(), 0.0), (plate(), 0.1), (plate(), 0.2)]
}

/// A slab whose upper half stands back from its edge.
fn rebated_slab() -> Rings {
    let inner = rectangle([0.1, 3.9], [0.1, 6.1]);
    vec![
        (plate(), 0.0),
        (plate(), 0.1),
        (inner.clone(), 0.1),
        (inner, 0.2),
    ]
}

/// A slab whose lower edge is chamfered.
fn chamfered_slab() -> Rings {
    let inner = rectangle([0.05, 3.95], [0.05, 6.15]);
    vec![(inner, 0.0), (plate(), 0.05), (plate(), 0.2)]
}

impl Default for Storey {
    fn default() -> Self {
        Self {
            wall: rectangle([0.0, 4.0], [3.0, 3.2]),
            rooms: [[0.0, 4.0]; 2],
            slab: plain_slab,
            pierced: false,
        }
    }
}

const ELEMENTS: [&str; 3] = ["w", "s", "up"];

impl Storey {
    fn service(&self, placed: Placed) -> DerivedRelationshipServiceHandle {
        let slab = |z: f64| {
            let rings: Vec<_> = (self.slab)()
                .into_iter()
                .map(|(ring, height)| (ring, z + height))
                .collect();
            placed.place(loft(&rings))
        };
        let room = |along: [f64; 2], across: [f64; 2]| {
            placed.place(prism(rectangle(along, across), [0.0, 2.5], self.pierced))
        };
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("a"), room(self.rooms[0], [0.0, 3.0]))
            .with_mesh(id("b"), room(self.rooms[1], [3.2, 6.2]))
            .with_mesh(
                id("w"),
                placed.place(prism(self.wall.clone(), [0.0, 2.5], self.pierced)),
            )
            .with_mesh(id("s"), slab(-0.2))
            .with_mesh(id("up"), slab(2.5));
        let mut service = AxiolidDerivedRelationshipService::new(geometry);
        for space in ["a", "b"] {
            service = service.with_space(id(space));
        }
        for element in ELEMENTS {
            service = service.with_separating_element(id(element));
        }
        DerivedRelationshipServiceHandle::new(Arc::new(service))
    }
}

/// The spaces beside `element`, in order, or why they are not known.
fn reached(handle: &DerivedRelationshipServiceHandle, element: &str) -> Result<String, String> {
    handle
        .select(&request(element, &["a", "b"], TraversalDirection::Forward))
        .map(|selection| {
            selection
                .candidates()
                .iter()
                .map(|space| space.local_id.as_str())
                .collect()
        })
        .map_err(|error| error.to_string())
}

/// A slab is told by its faces: points on its side faces, a rebate or a
/// chamfered edge leave it the slab it is (#527).
#[test]
fn a_slab_with_points_on_its_side_faces_is_still_a_slab() {
    for (name, slab) in [
        ("plain", plain_slab as fn() -> _),
        ("pierced", pierced_slab),
        ("rebated", rebated_slab),
        ("chamfered", chamfered_slab),
    ] {
        let storey = Storey {
            slab,
            pierced: true,
            ..Storey::default()
        };
        for turn in [(1.0, 0.0), (0.6, 0.8)] {
            for at in [[0.0; 3], FAR] {
                let placed = Placed {
                    turn,
                    at,
                    ..AS_WRITTEN
                };
                let handle = storey.service(placed);
                for element in ["s", "up"] {
                    assert_eq!(
                        reached(&handle, element).as_deref(),
                        Ok("ab"),
                        "{name} {element} {placed:?}"
                    );
                }
            }
        }
    }
}

/// A body lower than it is wide is a slab or refused, never a wall, and one
/// whose recess a space reaches into is undecided there.
#[test]
fn a_low_body_without_flat_faces_is_refused_by_name() {
    // A ridge: its top is a line.
    let ridge = || vec![(plate(), 0.0), (rectangle([1.9, 2.1], [0.1, 6.1]), 0.2)];
    let handle = Storey {
        slab: ridge,
        ..Storey::default()
    }
    .service(AS_WRITTEN);
    let refused = reached(&handle, "s").unwrap_err();
    assert!(
        refused.contains("neither a flat slab nor a wall") && refused.contains("model/s"),
        "{refused}"
    );

    // Slab `s` steps down by 1 m over a quarter of it; room `b` stands on
    // the lower part, too far below the top to be beside it.
    let step = |inner: Vec<[f64; 2]>| {
        vec![
            (plate(), -1.2),
            (plate(), -1.0),
            (inner.clone(), -1.0),
            (inner, 0.0),
        ]
    };
    let upper = rectangle([0.0, 4.0], [0.0, 4.6]);
    let geometry = |room: [f64; 2]| {
        AxiolidGeometry::new()
            .with_mesh(id("s"), AS_WRITTEN.place(loft(&step(upper.clone()))))
            .with_mesh(
                id("a"),
                AS_WRITTEN.place(prism(rectangle([0.0, 4.0], [0.0, 3.0]), [0.0, 2.5], false)),
            )
            .with_mesh(
                id("b"),
                AS_WRITTEN.place(prism(rectangle([0.0, 4.0], [4.7, 6.2]), room, false)),
            )
    };
    let refused = reached(&service(geometry([-1.0, -0.1]), &["a", "b"]), "s").unwrap_err();
    assert!(
        refused.contains("undecided") && refused.contains("model/b"),
        "{refused}"
    );
    assert_eq!(
        reached(&service(geometry([1.0, 2.0]), &["a", "b"]), "s").as_deref(),
        Ok("a")
    );
}

/// A wall is read by its two parallel long faces whatever the cut of its
/// ends, and a space counts along each face's own length (#521).
#[test]
fn a_wall_with_cut_ends_is_read_along_each_faces_own_length() {
    let read = |wall: &[[f64; 2]], rooms: [[f64; 2]; 2]| {
        let handle = Storey {
            wall: wall.to_vec(),
            rooms,
            ..Storey::default()
        }
        .service(AS_WRITTEN);
        reached(&handle, "w")
    };
    let whole = [[0.0, 4.0]; 2];
    let mitred = [[0.0, 3.0], [4.0, 3.0], [3.8, 3.2], [0.0, 3.2]];
    let both = [[0.2, 3.0], [3.8, 3.0], [4.0, 3.2], [0.0, 3.2]];
    let stepped = [
        [0.0, 3.0],
        [4.0, 3.0],
        [4.0, 3.1],
        [3.9, 3.1],
        [3.9, 3.2],
        [0.0, 3.2],
    ];
    let pointed = [[0.0, 3.0], [3.9, 3.0], [4.0, 3.1], [3.9, 3.2], [0.0, 3.2]];
    assert_eq!(read(&mitred, whole).as_deref(), Ok("ab"));
    assert_eq!(read(&both, whole).as_deref(), Ok("ab"));
    assert_eq!(read(&pointed, whole).as_deref(), Ok("ab"));
    // Room `b` meets the wall's hull along 0.4 m, but its own face, which
    // ends at 3.8, along 0.2 m only; room `a` meets the longer face.
    let ends = [[3.6, 8.0], [3.6, 8.0]];
    assert_eq!(read(&mitred, ends).as_deref(), Ok("a"));
    // With 0.3 m on the shorter face, exactly the overlap: undecided.
    let refused = read(&mitred, [[0.0, 4.0], [3.5, 8.0]]).unwrap_err();
    assert!(refused.contains("undecided"), "{refused}");
    // Not one thickness: a rebate along the end, a recess along a part, a
    // taper, a slot from face to face.
    let recess = [
        [0.0, 3.0],
        [4.0, 3.0],
        [4.0, 3.2],
        [3.0, 3.2],
        [3.0, 3.1],
        [1.0, 3.1],
        [1.0, 3.2],
        [0.0, 3.2],
    ];
    let thinner = [
        [0.0, 3.0],
        [4.0, 3.0],
        [4.0, 3.1],
        [3.0, 3.1],
        [3.0, 3.2],
        [0.0, 3.2],
    ];
    let tapered = [[0.0, 3.0], [4.0, 3.0], [4.0, 3.19], [0.0, 3.2]];
    let wedge = [[0.0, 3.0], [4.0, 3.0], [2.0, 3.2], [0.0, 3.2]];
    for plan in [&stepped[..], &recess, &thinner, &tapered, &wedge] {
        let refused = read(plan, whole).unwrap_err();
        assert!(
            refused.contains("model/w is not a straight wall of one thickness")
                || refused.contains("model/w is neither a flat slab nor a wall")
                    && refused.contains("its long sides are not parallel"),
            "{plan:?}: {refused}"
        );
    }
}

/// How far the sweep's coordinates are moved, in metres.
const NOISES: [f64; 3] = [0.0, 5e-9, 5e-8];

/// Where the sweep's models lie.
const PLACES: [[f64; 3]; 3] = [[0.0; 3], [37.0, -12.0, 3.1], FAR];

/// Walls of invented sizes and end cuts, with a room on each side, turned,
/// moved far out and rounded, against what their construction says: every
/// answer is the construction's, and every one clear of the thresholds is
/// given.
#[test]
fn a_sweep_of_cut_turned_and_far_walls_agrees_with_their_construction() {
    let cases = 1200_u64;
    let threads = 8;
    let beside: u64 = std::thread::scope(|scope| {
        let parts: Vec<_> = (0..threads)
            .map(|part| scope.spawn(move || (part..cases).step_by(8).map(swept_wall).sum::<u64>()))
            .collect();
        parts.into_iter().map(|part| part.join().unwrap()).sum()
    });
    assert!((cases / 2..cases).contains(&beside), "{beside}");
}

/// Case `case` of the sweep: 1 where a room lies beside the wall, else 0.
fn swept_wall(case: u64) -> u64 {
    let (tolerance, overlap) = (0.05, 0.3);
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let turns = [
        (1.0, 0.0),
        (0.0, 1.0),
        (0.6, 0.8),
        (3.0_f64.sqrt() / 2.0, 0.5),
        (half, -half),
        (28.0_f64.to_radians().cos(), 28.0_f64.to_radians().sin()),
    ];
    let pick = |of: usize, every: u64| usize::try_from(case / every).unwrap() % of;
    let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
    let mut within = |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
    let (length, thickness) = (within(1.5, 9.0), within(0.05, 0.5));
    // Each face's own ends: the `+` face's cut back or run on by up to two
    // thicknesses.
    let mut cut = || {
        if within(0.0, 1.0) < 0.4 {
            0.0
        } else {
            within(-2.0, 2.0) * thickness
        }
    };
    let (minus, plus) = ([0.0, length], [cut(), length + cut()]);
    let wall = vec![
        [minus[0], 0.0],
        [minus[1], 0.0],
        [plus[1], thickness],
        [plus[0], thickness],
    ];
    let height = within(2.0, 4.0);
    let mut room = || {
        let from = within(-3.0, length);
        let gap = [0.0, 0.0, 0.02, within(0.0, 0.1)][pick(4, 1)];
        ([from, from + within(0.5, 6.0)], gap)
    };
    let rooms = [room(), room()];
    let placed = Placed {
        turn: turns[pick(turns.len(), 1)],
        at: PLACES[pick(PLACES.len(), 6)],
        noise: NOISES[pick(NOISES.len(), 18)],
        seed: case,
    };
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("w"),
            placed.place(prism(wall.clone(), [0.0, height], case.is_multiple_of(5))),
        )
        .with_mesh(
            id("a"),
            placed.place(prism(
                rectangle(rooms[0].0, [-rooms[0].1 - 3.0, -rooms[0].1]),
                [0.0, 2.5],
                false,
            )),
        )
        .with_mesh(
            id("b"),
            placed.place(prism(
                rectangle(
                    rooms[1].0,
                    [thickness + rooms[1].1, thickness + rooms[1].1 + 3.0],
                ),
                [0.5, 2.5],
                false,
            )),
        );
    let answer = reached(&service(geometry, &["a", "b"]), "w");
    let mut expected = String::new();
    // A face shorter than the wall is thick is no long face.
    let mut clear = plus[1] - plus[0] > thickness;
    for (name, face, (along, gap)) in [("a", minus, rooms[0]), ("b", plus, rooms[1])] {
        let shared = along[1].min(face[1]) - along[0].max(face[0]);
        clear &= (shared - overlap).abs() > 2e-4 && (gap - tolerance).abs() > 1e-4;
        if shared >= overlap && gap <= tolerance {
            expected.push_str(name);
        }
    }
    if clear {
        assert_eq!(
            answer.as_deref(),
            Ok(expected.as_str()),
            "{case} {placed:?} {wall:?}"
        );
    }
    u64::from(!expected.is_empty())
}

/// Turned bodies written with a few nanometres of rounding, or as many as
/// single precision leaves, relate as the exact ones do (#524).
#[test]
fn a_turned_storey_with_rounded_coordinates_relates_as_the_exact_one() {
    let (sin, cos) = 28.0_f64.to_radians().sin_cos();
    for seed in 0..6 {
        for turn in [(1.0, 0.0), (cos, sin), (0.6, 0.8)] {
            for at in PLACES {
                for noise in [0.0, 5e-9, 5e-8] {
                    let placed = Placed {
                        turn,
                        at,
                        noise,
                        seed,
                    };
                    let slab = [plain_slab, pierced_slab, rebated_slab, chamfered_slab]
                        [usize::try_from(seed).unwrap() % 4];
                    let handle = Storey {
                        slab,
                        pierced: seed.is_multiple_of(2),
                        ..Storey::default()
                    }
                    .service(placed);
                    for element in ELEMENTS {
                        assert_eq!(
                            reached(&handle, element).as_deref(),
                            Ok("ab"),
                            "{element} {placed:?}"
                        );
                    }
                }
            }
        }
    }
}

/// Only what single precision explains is rounding: a wall 5 nm thicker at
/// one end is read, one 20 um or 0.3 mm thicker is refused.
#[test]
fn a_skewed_wall_is_refused_beyond_the_rounding_of_its_coordinates() {
    let read = |skew: f64, turn: (f64, f64)| {
        let wall = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 0.2 + skew], [0.0, 0.2]];
        let placed = Placed { turn, ..AS_WRITTEN };
        let room = rectangle([0.0, 4.0], [-3.0, 0.0]);
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("w"), placed.place(prism(wall, [0.0, 2.5], false)))
            .with_mesh(id("a"), placed.place(prism(room, [0.0, 2.5], false)));
        reached(&service(geometry, &["a"]), "w")
    };
    for turn in [(1.0, 0.0), (0.6, 0.8)] {
        for skew in [0.0, 5e-9, 5e-8] {
            assert_eq!(read(skew, turn).as_deref(), Ok("a"), "{skew} {turn:?}");
        }
        for skew in [2e-5, 3e-4] {
            let refused = read(skew, turn).unwrap_err();
            assert!(
                refused.contains("not parallel") || refused.contains("one thickness"),
                "{refused}"
            );
        }
    }
}

/// A gently curved wall is no straight one, however slight each bend of
/// its faces: 4 m long, 0.4 mm out of line, a corner every 2 cm.
#[test]
fn a_slightly_curved_wall_is_not_read_as_a_straight_one() {
    let bow = |u: f64| 4e-4 * (1.0 - ((u - 2.0) / 2.0).powi(2));
    let line = (0..=200).map(|step| f64::from(step) * 0.02);
    let mut wall: Vec<[f64; 2]> = line.clone().map(|u| [u, bow(u)]).collect();
    wall.extend(line.rev().map(|u| [u, 0.2 + bow(u)]));
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("w"), AS_WRITTEN.place(prism(wall, [0.0, 2.5], false)))
        .with_mesh(id("a"), cuboid([0.0, -3.0, 0.0], [4.0, 0.0, 2.5]));
    let refused = reached(&service(geometry, &["a"]), "w").unwrap_err();
    assert!(refused.contains("model/w"), "{refused}");
}
