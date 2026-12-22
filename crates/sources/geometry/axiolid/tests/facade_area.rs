//! Facade areas over real Axiolid geometry.

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidFacadeAreaService, AxiolidGeometry};
use axioval_engine::{FacadeAreaError, FacadeAreaService, FacadeFaceSide};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").expect("valid source")
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).expect("valid id")
}

/// The points and outward-oriented triangles of a closed box, with indices
/// starting at `base`.
fn shell(min: [f64; 3], max: [f64; 3], base: u32) -> (Vec<Point3>, Vec<u32>) {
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
    let indices = [
        0, 2, 1, 0, 3, 2, // floor, facing down
        4, 5, 6, 4, 6, 7, // ceiling, facing up
        0, 1, 5, 0, 5, 4, // sides
        1, 2, 6, 1, 6, 5, //
        2, 3, 7, 2, 7, 6, //
        3, 0, 4, 3, 4, 7,
    ]
    .map(|index| index + base)
    .to_vec();
    (points, indices)
}

/// One mesh of closed boxes, each `(min, max)`.
fn boxes(parts: &[([f64; 3], [f64; 3])]) -> TriMesh {
    let (mut points, mut indices) = (Vec::new(), Vec::new());
    for (min, max) in parts {
        let base = u32::try_from(points.len()).unwrap();
        let (more, faces) = shell(*min, *max, base);
        points.extend(more);
        indices.extend(faces);
    }
    TriMesh::new(points, indices)
}

fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
    boxes(&[(min, max)])
}

/// A 10 m long, 0.3 m thick, 3 m high wall south of a 10 x 4 m room.
fn wall() -> TriMesh {
    cuboid([0.0, -0.3, 0.0], [10.0, 0.0, 3.0])
}

fn room() -> TriMesh {
    cuboid([0.0, 0.0, 0.0], [10.0, 4.0, 3.0])
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-9
}

#[test]
fn a_wall_facing_a_room_counts_its_outer_face_and_free_ends() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let area = service.measure_facade_area(&id("wall")).unwrap();
    // The 10 x 3 outer face and the two 0.3 x 3 ends; the inner face is
    // flush with the room, and the top and bottom are not steep.
    assert!(area.is_exact());
    assert_eq!(area.object(), &id("wall"));
    assert!(close(area.lower_square_metres(), 31.8), "{area:?}");
    assert!(area.evidence().locator.starts_with("facade-area:"));
}

#[test]
fn only_a_declared_space_makes_a_face_interior() {
    // Undeclared, the room is just another body flush with the inner face.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry);
    let area = service.measure_facade_area(&id("wall")).unwrap();
    assert!(close(area.lower_square_metres(), 31.8), "{area:?}");

    // A room set back 0.2 m from the wall is still what the inner face
    // looks into; without it, the inner face looks outside.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_mesh(id("room"), cuboid([0.0, 0.2, 0.0], [10.0, 4.0, 3.0]));
    let declared = AxiolidFacadeAreaService::new(geometry.clone()).with_space(id("room"));
    let area = declared.measure_facade_area(&id("wall")).unwrap();
    assert!(close(area.lower_square_metres(), 31.8), "{area:?}");
    let alone = AxiolidFacadeAreaService::new(AxiolidGeometry::new().with_mesh(id("wall"), wall()));
    let area = alone.measure_facade_area(&id("wall")).unwrap();
    assert!(close(area.lower_square_metres(), 61.8), "{area:?}");
}

#[test]
fn a_window_between_wall_panels_covers_their_ends() {
    // Panels x 0..4 and 6..10, a window x 4..6 filling the gap.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("west"), cuboid([0.0, -0.3, 0.0], [4.0, 0.0, 3.0]))
        .with_mesh(id("east"), cuboid([6.0, -0.3, 0.0], [10.0, 0.0, 3.0]))
        .with_mesh(id("window"), cuboid([4.0, -0.3, 0.0], [6.0, 0.0, 3.0]))
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let west = service.measure_facade_area(&id("west")).unwrap();
    assert!(close(west.lower_square_metres(), 12.9), "{west:?}");
    let window = service.measure_facade_area(&id("window")).unwrap();
    assert!(close(window.lower_square_metres(), 6.0), "{window:?}");
}

#[test]
fn a_reveal_facing_its_own_body_is_not_facade() {
    // One wall with a 0.8 m full-height gap: the reveals face each other.
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("wall"),
            boxes(&[
                ([0.0, -0.3, 0.0], [4.0, 0.0, 3.0]),
                ([4.8, -0.3, 0.0], [8.8, 0.0, 3.0]),
            ]),
        )
        .with_mesh(id("room"), cuboid([0.0, 0.0, 0.0], [8.8, 4.0, 3.0]));
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let area = service.measure_facade_area(&id("wall")).unwrap();
    assert!(close(area.lower_square_metres(), 25.8), "{area:?}");
}

#[test]
fn a_body_in_front_of_a_face_does_not_make_it_interior() {
    // Another wall 0.5 m in front of this one, across a narrow courtyard:
    // every probe from the outer face meets it first.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_mesh(id("opposite"), cuboid([0.0, -1.0, 0.0], [10.0, -0.8, 3.0]))
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let area = service.measure_facade_area(&id("wall")).unwrap();
    assert!(close(area.lower_square_metres(), 31.8), "{area:?}");
}

#[test]
fn a_partly_covered_face_widens_the_interval_instead_of_being_guessed() {
    // An annex against the first 2 m of the outer face. The face is two
    // triangles; one is uncovered at every sample, the other only at some.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_mesh(id("annex"), cuboid([0.0, -2.0, 0.0], [2.0, -0.3, 3.0]))
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let area = service.measure_facade_area(&id("wall")).unwrap();
    assert!(!area.is_exact());
    assert!(close(area.lower_square_metres(), 16.8), "{area:?}");
    assert!(close(area.upper_square_metres(), 31.8), "{area:?}");
    assert!(area.evidence().locator.ends_with(":partial=1"), "{area:?}");
}

#[test]
fn a_tessellated_wall_measures_an_interval_around_its_mesh() {
    let geometry = AxiolidGeometry::new()
        .with_tessellated_mesh(id("wall"), wall(), 0.001)
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let area = service.measure_facade_area(&id("wall")).unwrap();
    assert!(!area.is_exact() && !area.evidence().exact);
    assert!(area.lower_square_metres() < 31.8 && 31.8 < area.upper_square_metres());

    // A declared zero deviation still never measures a point.
    let geometry = AxiolidGeometry::new()
        .with_tessellated_mesh(id("wall"), wall(), 0.0)
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    assert!(!service.measure_facade_area(&id("wall")).unwrap().is_exact());
}

#[test]
fn a_tessellation_within_reach_leaves_undecided_only_the_faces_it_could_change() {
    // A room within 1 mm of its mesh, flush with the inner face: every
    // probe of that face starts inside the mesh, within the deviation of
    // its surface, so the face may look into the room or be held against
    // nothing. It counts as possibly facade; the outer face and the ends,
    // whose probes stay farther than 1 mm from the room, are decided.
    let near = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_tessellated_mesh(id("room"), room(), 0.001);
    let service = AxiolidFacadeAreaService::new(near).with_space(id("room"));
    let area = service.measure_facade_area(&id("wall")).unwrap();
    assert!(!area.is_exact() && !area.evidence().exact, "{area:?}");
    assert!(close(area.lower_square_metres(), 31.8), "{area:?}");
    assert!(close(area.upper_square_metres(), 61.8), "{area:?}");
    assert!(area.evidence().locator.ends_with(":partial=2"), "{area:?}");
    // The outward faces close an envelope across it, which an undecided
    // face leaves unbounded: they still refuse.
    assert!(matches!(
        service.measure_facade_faces(&id("wall")),
        Err(FacadeAreaError::Unavailable(_))
    ));

    let far = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_tessellated_mesh(
            id("vault"),
            cuboid([20.0, 0.0, 0.0], [22.0, 2.0, 3.0]),
            0.001,
        );
    let service = AxiolidFacadeAreaService::new(far);
    assert!(service.measure_facade_area(&id("wall")).unwrap().is_exact());
}

#[test]
fn a_tessellation_whose_reading_changes_nothing_keeps_the_area_exact() {
    // Bodies with a face warped 0.34 µm (engine#454): one 0.5 m in front
    // of the outer face, which every probe of that face meets squarely and
    // which reads as outside whether met or not, and a chimney against the
    // wall's east end, deep inside which every probe of that end starts.
    let warped = 3.4e-7;
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_tessellated_mesh(
            id("opposite"),
            cuboid([0.0, -1.0, 0.0], [10.0, -0.8, 3.0]),
            warped,
        )
        .with_tessellated_mesh(
            id("chimney"),
            cuboid([10.0, -0.5, 0.0], [10.6, 0.2, 3.0]),
            warped,
        )
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let area = service.measure_facade_area(&id("wall")).unwrap();
    // The outer face and the west end; the east end is held.
    assert!(area.is_exact() && area.evidence().exact, "{area:?}");
    assert!(close(area.lower_square_metres(), 30.9), "{area:?}");
    assert!(area.evidence().locator.ends_with(":partial=0"), "{area:?}");
}

#[test]
fn a_tessellation_before_a_space_leaves_the_probes_passing_it_undecided() {
    // A room declared 0.2 m behind the inner face, and between them a
    // tessellated lining whose top the inner face's probes pass within its
    // deviation: they may meet the lining (outside) or reach the room past
    // it (interior). The outer face and the ends stay decided.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_tessellated_mesh(
            id("lining"),
            cuboid([0.0, 0.05, 0.0], [10.0, 0.1, 2.25]),
            0.02,
        )
        .with_mesh(id("room"), cuboid([0.0, 0.2, 0.0], [10.0, 4.0, 3.0]));
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let area = service.measure_facade_area(&id("wall")).unwrap();
    assert!(!area.is_exact(), "{area:?}");
    assert!(close(area.lower_square_metres(), 31.8), "{area:?}");
    assert!(close(area.upper_square_metres(), 61.8), "{area:?}");
}

#[test]
fn unknown_bodiless_and_unmeasured_objects_refuse() {
    let base = || AxiolidGeometry::new().with_mesh(id("wall"), wall());
    let service = AxiolidFacadeAreaService::new(base());
    assert_eq!(
        service.measure_facade_area(&id("ghost")),
        Err(FacadeAreaError::UnknownObject(id("ghost")))
    );

    let service = AxiolidFacadeAreaService::new(base().with_no_body(id("storey")));
    assert!(matches!(
        service.measure_facade_area(&id("storey")),
        Err(FacadeAreaError::Unavailable(_))
    ));

    // An unmeasured body could stand against any face.
    let service = AxiolidFacadeAreaService::new(base().with_unmeasured(id("pipe"), "no mesh"));
    assert!(matches!(
        service.measure_facade_area(&id("wall")),
        Err(FacadeAreaError::Unavailable(_))
    ));

    // So could a declared space without a body.
    let service =
        AxiolidFacadeAreaService::new(base().with_no_body(id("room"))).with_space(id("room"));
    assert!(matches!(
        service.measure_facade_area(&id("wall")),
        Err(FacadeAreaError::Unavailable(_))
    ));
}

#[test]
fn a_face_area_is_the_largest_plane_face() {
    // One wall modelled as two boxes: the coplanar sides join into one
    // 10 x 3 face, and the butt joint's faces stay two small ones.
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("wall"),
            boxes(&[
                ([0.0, -0.3, 0.0], [4.0, 0.0, 3.0]),
                ([4.0, -0.3, 0.0], [10.0, 0.0, 3.0]),
            ]),
        )
        .with_mesh(id("slab"), cuboid([0.0, 0.0, 3.0], [10.0, 4.0, 3.25]))
        .with_tessellated_mesh(id("vault"), room(), 0.001)
        .with_no_body(id("storey"));
    let service = AxiolidFacadeAreaService::new(geometry);
    let area = service.measure_face_area(&id("wall")).unwrap();
    assert!(area.is_exact() && area.evidence().exact);
    assert!(close(area.lower_square_metres(), 30.0), "{area:?}");
    assert!(area.evidence().locator.starts_with("face-area:"));
    let area = service.measure_face_area(&id("slab")).unwrap();
    assert!(close(area.upper_square_metres(), 40.0), "{area:?}");

    // A tessellated body's planes are chords, never certified faces.
    assert!(matches!(
        service.measure_face_area(&id("vault")),
        Err(FacadeAreaError::Unavailable(_))
    ));
    assert!(matches!(
        service.measure_face_area(&id("storey")),
        Err(FacadeAreaError::Unavailable(_))
    ));
    assert_eq!(
        service.measure_face_area(&id("ghost")),
        Err(FacadeAreaError::UnknownObject(id("ghost")))
    );
}

#[test]
fn a_window_before_a_room_lists_one_face_looking_out() {
    // A 2 x 1.5 m window in the wall's plane, the room behind it.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("window"), cuboid([4.0, -0.3, 1.0], [6.0, 0.0, 2.5]))
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let faces = service.measure_facade_faces(&id("window")).unwrap();
    assert!(faces.evidence().exact);
    assert!(faces.evidence().locator.starts_with("facade-faces:"));
    // Its outer face looks south; its sides, top and bottom look outside
    // too, since nothing holds them.
    let south: Vec<_> = faces
        .faces()
        .iter()
        .filter(|face| face.normal().upper()[1] < 0.0)
        .collect();
    assert_eq!(south.len(), 2, "{faces:?}");
    let area: f64 = south.iter().map(|face| face.area_square_metres().0).sum();
    assert!(close(area, 3.0), "{area}");
    assert!(
        south
            .iter()
            .all(|face| face.side() == FacadeFaceSide::Outside && close(face.centroid()[1], -0.3))
    );
    assert!(
        faces
            .faces()
            .iter()
            .all(|face| face.normal().lower()[1] <= 0.0),
        "the face against the room looks into it: {faces:?}"
    );

    // Standing alone, its inner face looks outside as well.
    let alone = AxiolidFacadeAreaService::new(
        AxiolidGeometry::new().with_mesh(id("window"), cuboid([4.0, -0.3, 1.0], [6.0, 0.0, 2.5])),
    );
    let faces = alone.measure_facade_faces(&id("window")).unwrap();
    assert!(
        faces
            .faces()
            .iter()
            .any(|face| face.normal().lower()[1] > 0.0)
    );
}

#[test]
fn a_roof_looks_up_and_a_slab_under_a_room_does_not() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("floor"), cuboid([0.0, 0.0, -0.3], [10.0, 4.0, 0.0]))
        .with_mesh(id("roof"), cuboid([0.0, 0.0, 3.0], [10.0, 4.0, 3.3]))
        .with_mesh(id("room"), room());
    let service = AxiolidFacadeAreaService::new(geometry).with_space(id("room"));
    let up = |object: &str| -> f64 {
        let faces = service.measure_facade_faces(&id(object)).unwrap();
        faces
            .faces()
            .iter()
            .filter(|face| face.normal().lower()[2] > 0.0)
            .map(|face| face.area_square_metres().0)
            .sum()
    };
    assert!(close(up("roof"), 40.0));
    assert!(close(up("floor"), 0.0));
    // The facade area still counts steep faces only.
    let roof = service.measure_facade_area(&id("roof")).unwrap();
    assert!(close(roof.lower_square_metres(), 8.4), "{roof:?}");
}

/// A box building 10 x 8 m in plan and 3.6 m high: four walls 0.3 m thick
/// (the south and north ones running the whole length), a floor slab and a
/// roof slab 0.3 m thick, a full-height 2 m window between the south wall's
/// two panels and the room inside.
fn building() -> AxiolidGeometry {
    AxiolidGeometry::new()
        .with_mesh(id("south"), cuboid([0.0, 0.0, 0.0], [2.0, 0.3, 3.0]))
        .with_mesh(id("window"), cuboid([2.0, 0.0, 0.0], [4.0, 0.3, 3.0]))
        .with_mesh(id("south-east"), cuboid([4.0, 0.0, 0.0], [10.0, 0.3, 3.0]))
        .with_mesh(id("north"), cuboid([0.0, 7.7, 0.0], [10.0, 8.0, 3.0]))
        .with_mesh(id("west"), cuboid([0.0, 0.3, 0.0], [0.3, 7.7, 3.0]))
        .with_mesh(id("east"), cuboid([9.7, 0.3, 0.0], [10.0, 7.7, 3.0]))
        .with_mesh(id("floor"), cuboid([0.0, 0.0, -0.3], [10.0, 8.0, 0.0]))
        .with_mesh(id("roof"), cuboid([0.0, 0.0, 3.0], [10.0, 8.0, 3.3]))
        .with_mesh(id("room"), cuboid([0.3, 0.3, 0.0], [9.7, 7.7, 3.0]))
}

#[test]
fn the_outward_faces_of_a_building_enclose_its_gross_volume() {
    let service = AxiolidFacadeAreaService::new(building()).with_space(id("room"));
    let all: Vec<ObjectId> = [
        "south",
        "window",
        "south-east",
        "north",
        "west",
        "east",
        "floor",
        "roof",
    ]
    .map(id)
    .to_vec();
    let volume = service.measure_enclosed_volume(&all).unwrap();
    let (lower, upper) = volume.cubic_metres();
    assert!(
        lower <= 288.0 && 288.0 <= upper && upper - lower < 1e-4,
        "{lower} {upper}"
    );
    assert!(volume.evidence().exact);
    assert_eq!(volume.objects().len(), 8);
    // Without the roof, or the window, the faces do not close.
    for left_out in ["roof", "window"] {
        let some: Vec<ObjectId> = all
            .iter()
            .filter(|object| object.local_id != left_out)
            .cloned()
            .collect();
        let why = service.measure_enclosed_volume(&some).unwrap_err();
        assert!(
            why.to_string().contains("do not close"),
            "{left_out}: {why}"
        );
    }
}

/// A wall `min` to `max`, its thickness along y, with a rectangular hole
/// through it over `x` and `z`: one closed mesh wound outward.
fn holed(min: [f64; 3], max: [f64; 3], x: [f64; 2], z: [f64; 2]) -> TriMesh {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let mut points = Vec::new();
    for y in [y0, y1] {
        for [px, pz] in [[x0, z0], [x1, z0], [x1, z1], [x0, z1]] {
            points.push(Point3::new(px, y, pz));
        }
        for [px, pz] in [[x[0], z[0]], [x[1], z[0]], [x[1], z[1]], [x[0], z[1]]] {
            points.push(Point3::new(px, y, pz));
        }
    }
    // Front (y0) corners: outer 0..4, hole 4..8; the back's eight on.
    let (outer, hole) = (|i: u32| i % 4, |i: u32| 4 + i % 4);
    let mut indices = Vec::new();
    for i in 0..4 {
        let j = i + 1;
        // The front's frame piece along edge i, facing -y, and the back's.
        indices.extend([outer(i), outer(j), hole(j), outer(i), hole(j), hole(i)]);
        indices.extend([
            8 + outer(i),
            8 + hole(j),
            8 + outer(j),
            8 + outer(i),
            8 + hole(i),
            8 + hole(j),
        ]);
        // The outer side and the reveal along edge i.
        indices.extend([
            outer(i),
            8 + outer(i),
            8 + outer(j),
            outer(i),
            8 + outer(j),
            outer(j),
        ]);
        indices.extend([
            hole(j),
            8 + hole(j),
            8 + hole(i),
            hole(j),
            8 + hole(i),
            hole(i),
        ]);
    }
    TriMesh::new(points, indices)
}

/// [`building`] with the south wall one piece holed over `x` and z 1..2.5
/// and, when `window` is set, a window 0.1 m thick filling the hole 0.1 m
/// back from the wall's outer face.
fn recessed_building(x: [f64; 2], window: bool) -> AxiolidGeometry {
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("south"),
            holed([0.0, 0.0, 0.0], [10.0, 0.3, 3.0], x, [1.0, 2.5]),
        )
        .with_mesh(id("north"), cuboid([0.0, 7.7, 0.0], [10.0, 8.0, 3.0]))
        .with_mesh(id("west"), cuboid([0.0, 0.3, 0.0], [0.3, 7.7, 3.0]))
        .with_mesh(id("east"), cuboid([9.7, 0.3, 0.0], [10.0, 7.7, 3.0]))
        .with_mesh(id("floor"), cuboid([0.0, 0.0, -0.3], [10.0, 8.0, 0.0]))
        .with_mesh(id("roof"), cuboid([0.0, 0.0, 3.0], [10.0, 8.0, 3.3]))
        .with_mesh(id("room"), cuboid([0.3, 0.3, 0.0], [9.7, 7.7, 3.0]));
    if window {
        geometry.with_mesh(id("window"), cuboid([x[0], 0.1, 1.0], [x[1], 0.2, 2.5]))
    } else {
        geometry
    }
}

/// The envelope of [`recessed_building`] less `left_out`.
fn recessed_envelope(left_out: &[&str]) -> Vec<ObjectId> {
    ["south", "window", "north", "west", "east", "floor", "roof"]
        .into_iter()
        .filter(|name| !left_out.contains(name))
        .map(id)
        .collect()
}

#[test]
fn reveals_before_a_window_set_back_close_the_envelope() {
    // engine#362: a 2 m wide window, whose reveals look across more than
    // the probes' reach, and a 0.6 m wide one. Either way the envelope
    // closes over the 0.1 m deep recess in front of the window and leaves
    // out the reveal behind it: 288 m³ less 0.1 m times the window's face.
    for (x, recess) in [([2.0, 4.0], 0.3), ([2.0, 2.6], 0.09)] {
        let service =
            AxiolidFacadeAreaService::new(recessed_building(x, true)).with_space(id("room"));
        let volume = service
            .measure_enclosed_volume(&recessed_envelope(&[]))
            .unwrap();
        let (lower, upper) = volume.cubic_metres();
        let expected = 288.0 - recess;
        assert!(
            lower <= expected && expected <= upper && upper - lower < 1e-4,
            "{x:?}: {lower} {upper}"
        );
        assert!(volume.evidence().exact);
        assert!(
            volume.evidence().locator.contains(":reveal-faces="),
            "{volume:?}"
        );
        // The reveals are no outward faces: the wall's are its outer face
        // less the hole and its two ends.
        let faces = service.measure_facade_faces(&id("south")).unwrap();
        let area: f64 = faces
            .faces()
            .iter()
            .map(|face| face.area_square_metres().0)
            .sum();
        let hole = (x[1] - x[0]) * 1.5;
        assert!(close(area, 30.0 - hole + 2.0 * 0.9), "{x:?}: {area}");
        assert!(
            faces
                .faces()
                .iter()
                .all(|face| face.side() == FacadeFaceSide::Outside)
        );
    }
}

#[test]
fn an_envelope_open_at_a_wall_or_a_hole_still_refuses() {
    let service =
        AxiolidFacadeAreaService::new(recessed_building([2.0, 4.0], true)).with_space(id("room"));
    let why = service
        .measure_enclosed_volume(&recessed_envelope(&["east"]))
        .unwrap_err();
    assert!(why.to_string().contains("do not close"), "{why}");
    // A hole with no window: its reveals run from the outer face to the
    // room and close nothing.
    let service =
        AxiolidFacadeAreaService::new(recessed_building([2.0, 4.0], false)).with_space(id("room"));
    let why = service
        .measure_enclosed_volume(&recessed_envelope(&["window"]))
        .unwrap_err();
    assert!(why.to_string().contains("do not close"), "{why}");
}

/// A wall south of a room, with `body` unmeasured within `bounds`.
fn wall_beside_an_unmeasured(bounds: Vec<([f64; 3], [f64; 3])>) -> AxiolidFacadeAreaService {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), wall())
        .with_mesh(id("room"), room())
        .with_unmeasured(id("body"), "curved")
        .with_unmeasured_bounds(id("body"), bounds);
    AxiolidFacadeAreaService::new(geometry).with_space(id("room"))
}

/// engine#507: a body unmeasured within a certified bound changes nothing
/// about the faces whose probes stay clear of the bound.
#[test]
fn an_unmeasured_body_leaves_open_only_the_faces_its_bound_could_change() {
    let measured = AxiolidFacadeAreaService::new(
        AxiolidGeometry::new()
            .with_mesh(id("wall"), wall())
            .with_mesh(id("room"), room()),
    )
    .with_space(id("room"));
    let area = measured.measure_facade_area(&id("wall")).unwrap();
    let faces = measured.measure_facade_faces(&id("wall")).unwrap();
    for bounds in [
        // Far away, within the room behind the wall, or in two parts apart
        // on either side, though one box around both would hold the wall.
        vec![([50.0; 3], [51.0; 3])],
        vec![([4.0, 0.5, 0.0], [6.0, 2.0, 1.0])],
        vec![
            ([0.0, -20.0, 0.0], [10.0, -10.0, 3.0]),
            ([0.0, 10.0, 0.0], [10.0, 20.0, 3.0]),
        ],
    ] {
        let service = wall_beside_an_unmeasured(bounds.clone());
        assert_eq!(
            service.measure_facade_area(&id("wall")).as_ref(),
            Ok(&area),
            "{bounds:?}"
        );
        assert_eq!(
            service.measure_facade_faces(&id("wall")).as_ref(),
            Ok(&faces),
            "{bounds:?}"
        );
    }
    // Ahead of the outer face but clear of it: another body met first reads
    // as the outside too.
    let ahead = wall_beside_an_unmeasured(vec![([0.0, -0.9, 0.0], [10.0, -0.5, 3.0])]);
    assert_eq!(ahead.measure_facade_area(&id("wall")).as_ref(), Ok(&area));

    // Flush with the outer face it may cover it.
    let flush = wall_beside_an_unmeasured(vec![([0.0, -0.9, 0.0], [10.0, -0.3, 3.0])]);
    let open = flush.measure_facade_area(&id("wall")).unwrap();
    assert!(!open.is_exact());
    assert!(close(
        open.lower_square_metres(),
        area.lower_square_metres() - 30.0
    ));
    assert!(close(
        open.upper_square_metres(),
        area.upper_square_metres()
    ));
    let named = |locator: &str| locator.ends_with(&format!(":bounded-not-measured={}", id("body")));
    assert!(named(&open.evidence().locator), "{open:?}");
    let listed = flush.measure_facade_faces(&id("wall")).unwrap();
    assert!(named(&listed.evidence().locator), "{listed:?}");
    for face in listed.faces() {
        let south = face.normal().upper()[1] < -0.5;
        assert_eq!(face.side() == FacadeFaceSide::Partly, south, "{face:?}");
        assert_eq!(face.undecided_by() == [id("body")], south, "{face:?}");
    }
    // The envelope closes across it, so its volume names it.
    let Err(FacadeAreaError::Unavailable(why)) = flush.measure_enclosed_volume(&[id("wall")])
    else {
        panic!("an envelope beside an unmeasured body was measured");
    };
    assert!(why.contains(&id("body").to_string()), "{why}");
}

/// An unmeasured space hides the outside only from faces its bound comes
/// before; the unmeasured object itself is refused by name, and one without
/// a bound still leaves every face open.
#[test]
fn unmeasured_spaces_and_bodies_without_a_bound_keep_their_reach() {
    let base = || {
        AxiolidGeometry::new()
            .with_mesh(id("wall"), wall())
            .with_unmeasured(id("room"), "curved")
    };
    let bounded = |min, max| {
        AxiolidFacadeAreaService::new(base().with_unmeasured_bound(id("room"), min, max))
            .with_space(id("room"))
    };
    // The room behind the wall may or may not begin within a metre of it.
    let near = bounded([0.0, 0.2, 0.0], [10.0, 4.0, 3.0]);
    let area = near.measure_facade_area(&id("wall")).unwrap();
    assert!(close(area.lower_square_metres(), 31.8), "{area:?}");
    assert!(close(area.upper_square_metres(), 61.8), "{area:?}");
    let far = bounded([0.0, 1.5, 0.0], [10.0, 4.0, 3.0]);
    let area = far.measure_facade_area(&id("wall")).unwrap();
    assert!(area.is_exact() && close(area.lower_square_metres(), 61.8));
    let Err(FacadeAreaError::Unavailable(why)) = far.measure_facade_area(&id("room")) else {
        panic!("an unmeasured subject was measured");
    };
    assert!(why.contains("curved"), "{why}");

    let unbounded = AxiolidFacadeAreaService::new(base()).with_space(id("room"));
    let Err(FacadeAreaError::Unavailable(why)) = unbounded.measure_facade_faces(&id("wall")) else {
        panic!("a body anywhere left a face known");
    };
    assert!(why.contains(&id("room").to_string()), "{why}");
}

/// A turned body lies within its enclosing solid, not only within the box
/// around it, so a face in the box's corner is clear of it.
#[test]
fn an_enclosing_solid_clears_faces_the_box_around_it_reaches() {
    let turned = |min: [f64; 3], max: [f64; 3]| {
        let mut mesh = cuboid(min, max);
        for point in &mut mesh.positions {
            *point = Point3::new(point.x - point.y, point.x + point.y, point.z)
                * std::f64::consts::FRAC_1_SQRT_2;
        }
        mesh
    };
    // A long diagonal wall; the block stands in its box, 4 m off its side.
    let base = AxiolidGeometry::new()
        .with_mesh(id("block"), cuboid([8.0, 2.0, 0.0], [9.0, 3.0, 3.0]))
        .with_unmeasured(id("diagonal"), "curved")
        .with_unmeasured_bound(id("diagonal"), [-1.0, -1.0, 0.0], [15.0, 15.0, 3.0]);
    let boxed = AxiolidFacadeAreaService::new(base.clone());
    let area = boxed.measure_facade_area(&id("block")).unwrap();
    assert!(close(area.lower_square_metres(), 0.0), "{area:?}");
    for deviation in [None, Some(0.05)] {
        let solid = AxiolidFacadeAreaService::new(base.clone().with_unmeasured_enclosure(
            id("diagonal"),
            turned([0.0, -0.2, 0.0], [20.0, 0.2, 3.0]),
            deviation,
            None,
        ));
        let area = solid.measure_facade_area(&id("block")).unwrap();
        assert!(area.is_exact() && close(area.lower_square_metres(), 12.0));
    }
    // A deviation reaching the block leaves it open again.
    let loose = AxiolidFacadeAreaService::new(base.with_unmeasured_enclosure(
        id("diagonal"),
        turned([0.0, -0.2, 0.0], [20.0, 0.2, 3.0]),
        Some(5.0),
        None,
    ));
    let area = loose.measure_facade_area(&id("block")).unwrap();
    assert!(close(area.lower_square_metres(), 0.0), "{area:?}");
}

/// A deterministic stream of values in `[0, 1)`.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        f64::from(u32::try_from(self.0 >> 33).unwrap()) / f64::from(1_u32 << 31)
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.next()
    }
}

/// The box around a mesh.
fn around(mesh: &TriMesh) -> ([f64; 3], [f64; 3]) {
    let points: Vec<[f64; 3]> = mesh.positions.iter().map(Point3::to_array).collect();
    (
        std::array::from_fn(|axis| points.iter().map(|p| p[axis]).fold(f64::MAX, f64::min)),
        std::array::from_fn(|axis| points.iter().map(|p| p[axis]).fold(f64::MIN, f64::max)),
    )
}

/// engine#507: over many buildings, turns and placements, whatever is
/// decided beside a body unmeasured within its bound is what is measured
/// when the body is: every area interval holds the measured one, and every
/// face the body is not named for looks as it does measured.
#[test]
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::float_cmp
)]
fn decided_faces_agree_with_the_fully_measured_scene() {
    let mut draw = Draw(507);
    let (mut decided, mut open, mut volumes) = (0, 0, 0);
    let half = 0.75_f64.sqrt();
    for round in 0..300 {
        let (cos, sin) = [(1.0, 0.0), (half, 0.5), (0.6, 0.8), (0.0, 1.0)][round % 4];
        let origin = [[0.0, 0.0], [600_000.0, 5_600_000.0], [-300.0, 47.0]][round % 3];
        let place = |mut mesh: TriMesh| {
            for point in &mut mesh.positions {
                *point = Point3::new(
                    point.x * cos - point.y * sin + origin[0],
                    point.x * sin + point.y * cos + origin[1],
                    point.z,
                );
            }
            mesh
        };
        // A room between four walls and two slabs.
        let (w, d, h) = (
            draw.between(2.0, 6.0),
            draw.between(2.0, 6.0),
            draw.between(2.2, 3.5),
        );
        let t = draw.between(0.1, 0.5);
        let parts = [
            ("south", cuboid([-t, -t, 0.0], [w + t, 0.0, h])),
            ("north", cuboid([-t, d, 0.0], [w + t, d + t, h])),
            ("west", cuboid([-t, 0.0, 0.0], [0.0, d, h])),
            ("east", cuboid([w, 0.0, 0.0], [w + t, d, h])),
            ("roof", cuboid([-t, -t, h], [w + t, d + t, h + 0.2])),
            ("floor", cuboid([-t, -t, -0.2], [w + t, d + t, 0.0])),
        ];
        let space = cuboid([0.0; 3], [w, d, h]);
        // The body: one or two boxes, turned on their own, flush with a
        // face, apart from it, crossing it or inside the room.
        let single = |draw: &mut Draw| {
            let size = [
                draw.between(0.1, 3.0),
                draw.between(0.1, 3.0),
                draw.between(0.1, 3.0),
            ];
            let mut min = [
                draw.between(-3.0, w + 1.0),
                draw.between(-3.0, d + 1.0),
                draw.between(-1.0, h),
            ];
            match draw.next() {
                pick if pick < 0.3 => min[1] = -t - size[1],
                pick if pick < 0.4 => min[0] = w + t,
                pick if pick < 0.5 => min[2] = h + 0.2,
                _ => {}
            }
            let own = if draw.next() < 0.5 { 0.0 } else { 0.4_f64 };
            let mut mesh = cuboid(min, std::array::from_fn(|axis| min[axis] + size[axis]));
            for point in &mut mesh.positions {
                let (x, y) = (point.x - min[0], point.y - min[1]);
                point.x = min[0] + x * own.cos() - y * own.sin();
                point.y = min[1] + x * own.sin() + y * own.cos();
            }
            place(mesh)
        };
        let first = single(&mut draw);
        let mut bounds = vec![around(&first)];
        let (mut points, mut indices) = (first.positions, first.indices);
        if round % 5 == 0 {
            // Far enough away that the two never overlap.
            let mut second = single(&mut draw);
            for point in &mut second.positions {
                point.z += 7.0;
            }
            bounds.push(around(&second));
            let base = u32::try_from(points.len()).unwrap();
            points.extend(second.positions);
            indices.extend(second.indices.iter().map(|index| index + base));
        }
        let body = TriMesh::new(points, indices);
        // Bounds are often loose.
        if round % 2 == 0 {
            let loose = draw.between(0.0, 0.4);
            for (min, max) in &mut bounds {
                *min = min.map(|value| value - loose);
                *max = max.map(|value| value + loose);
            }
        }
        let mut base = AxiolidGeometry::new().with_mesh(id("space"), place(space));
        for (name, mesh) in &parts {
            base = base.with_mesh(id(name), place(mesh.clone()));
        }
        let is_space = round % 7 == 0;
        let service = |geometry| {
            let service = AxiolidFacadeAreaService::new(geometry).with_space(id("space"));
            if is_space {
                service.with_space(id("body"))
            } else {
                service
            }
        };
        let mut unmeasured = base
            .clone()
            .with_unmeasured(id("body"), "refused")
            .with_unmeasured_bounds(id("body"), bounds);
        if round % 3 == 0 {
            unmeasured = unmeasured.with_unmeasured_enclosure(id("body"), body.clone(), None, None);
        }
        let truth = service(base.with_mesh(id("body"), body));
        let bounded = service(unmeasured);
        for (name, _) in &parts {
            let (known, found) = (
                truth.measure_facade_area(&id(name)).unwrap(),
                bounded.measure_facade_area(&id(name)).unwrap(),
            );
            assert!(
                found.lower_square_metres() <= known.lower_square_metres() + 1e-9
                    && known.upper_square_metres() <= found.upper_square_metres() + 1e-9,
                "round {round}, {name}: {found:?} against {known:?}"
            );
            if !found.evidence().locator.contains("bounded-not-measured") {
                assert_eq!(found, known, "round {round}, {name}");
            }
            let (known, found) = (
                truth.measure_facade_faces(&id(name)).unwrap(),
                bounded.measure_facade_faces(&id(name)).unwrap(),
            );
            let same = |face: &axioval_engine::FacadeFace, other: &axioval_engine::FacadeFace| {
                face.centroid() == other.centroid() && face.normal() == other.normal()
            };
            for face in found.faces() {
                if !face.undecided_by().is_empty() {
                    open += 1;
                    continue;
                }
                decided += 1;
                assert!(
                    known
                        .faces()
                        .iter()
                        .any(|other| same(face, other) && face.side() == other.side()),
                    "round {round}, {name}: {face:?}"
                );
            }
            for face in known.faces() {
                assert!(
                    found.faces().iter().any(|other| same(face, other)),
                    "round {round}, {name}: {face:?} is missing"
                );
            }
        }
        let walls: Vec<ObjectId> = parts.iter().map(|(name, _)| id(name)).collect();
        if let Ok(volume) = bounded.measure_enclosed_volume(&walls) {
            volumes += 1;
            assert_eq!(truth.measure_enclosed_volume(&walls), Ok(volume));
        }
    }
    // The sweep reaches both sides.
    assert!(
        decided > 8_000 && open > 300 && volumes > 5,
        "{decided} {open} {volumes}"
    );
}
