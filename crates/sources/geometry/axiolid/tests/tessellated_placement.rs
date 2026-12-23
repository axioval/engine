//! Placement next to tessellated bodies, bracketed by their chord deviation
//! (#302): decided where the deviation cannot tip the verdict, refused where
//! it can.

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidFreeSpaceService, AxiolidGeometry, VerticalExtentBounds};
use axioval_engine::{
    BoxClearance, CylinderClearance, EntranceReach, FreeSpaceError, FreeSpaceService,
    MetricDirection, MetricFrame, MetricPoint, PlacementDomain, PlacementOrientation,
    PlacementOutcome, PlacementRequest, PlacementShape, SupportedPlacement,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").expect("valid source")
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).expect("valid id")
}

/// A plan point.
type Xy = (f64, f64);

/// Closed, outward-wound upright prisms over the given plan quads
/// (counter-clockwise corners), as one mesh of separate shells.
fn prisms(quads: &[[Xy; 4]], z0: f64, z1: f64) -> TriMesh {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for quad in quads {
        let base = u32::try_from(positions.len()).unwrap();
        for z in [z0, z1] {
            for (x, y) in quad {
                positions.push(Point3::new(*x, *y, z));
            }
        }
        let (b, t) = (base, base + 4);
        indices.extend([b, b + 2, b + 1, b, b + 3, b + 2]);
        indices.extend([t, t + 1, t + 2, t, t + 2, t + 3]);
        for i in 0..4 {
            let j = (i + 1) % 4;
            indices.extend([b + i, b + j, t + j, b + i, t + j, t + i]);
        }
    }
    TriMesh::new(positions, indices)
}

fn rect(x0: f64, x1: f64, y0: f64, y1: f64) -> [Xy; 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// Sides of the polygon a round hole or column is tessellated with.
const SIDES: u32 = 16;

/// How far a chord of a polygon of [`SIDES`] sides inscribed in a circle of
/// `radius` lies from the arc: the deviation a host declares.
fn sagitta(radius: f64) -> f64 {
    radius * (1.0 - (std::f64::consts::PI / f64::from(SIDES)).cos())
}

/// The quads of a `side` square centred on `centre` less the inscribed
/// [`SIDES`]-gon of a round hole of `radius`: each quad runs from two
/// consecutive polygon corners out along their rays to the square, whose
/// corners lie on the 45° rays.
fn holed_cell(centre: Xy, side: f64, radius: f64) -> Vec<[Xy; 4]> {
    let at = |k: u32| {
        let angle = 2.0 * std::f64::consts::PI * f64::from(k) / f64::from(SIDES);
        let (s, c) = angle.sin_cos();
        let reach = side / 2.0 / c.abs().max(s.abs());
        (
            (centre.0 + radius * c, centre.1 + radius * s),
            (centre.0 + reach * c, centre.1 + reach * s),
        )
    };
    (0..SIDES)
        .map(|k| {
            let (p0, q0) = at(k);
            let (p1, q1) = at(k + 1);
            [p0, q0, q1, p1]
        })
        .collect()
}

/// A round column of `radius` tessellated as quads of a ring around a
/// small square core, centred on `centre`.
fn round_column(centre: Xy, radius: f64) -> Vec<[Xy; 4]> {
    let core = radius / 4.0;
    let at = |k: u32, r: f64| {
        let angle = 2.0 * std::f64::consts::PI * f64::from(k) / f64::from(SIDES);
        let (s, c) = angle.sin_cos();
        (centre.0 + r * c, centre.1 + r * s)
    };
    let mut quads: Vec<[Xy; 4]> = (0..SIDES)
        .map(|k| {
            [
                at(k, core),
                at(k, radius),
                at(k + 1, radius),
                at(k + 1, core),
            ]
        })
        .collect();
    // The core polygon as fan quads about its centre (two triangles of a
    // degenerate quad would repeat a corner, so pair up its sides).
    for k in (0..SIDES).step_by(2) {
        quads.push([centre, at(k, core), at(k + 1, core), at(k + 2, core)]);
    }
    quads
}

/// The synthetic room of #302: a 12 x 8 floor slab under two spaces split
/// by a partition, walls, a ceiling, and a round hole of radius 0.3 m in
/// the slab's corner under space `a`. The slab is tessellated within its
/// chord deviation; `certified` registers the extent its construction
/// gives (the slab's top at the floor), as a host with its exact boundary
/// does.
fn holed_room(certified: bool) -> AxiolidGeometry {
    let radius = 0.3;
    let mut slab: Vec<[Xy; 4]> = vec![
        rect(0.0, 12.0, 1.5, 8.0),
        rect(0.0, 12.0, 0.0, 0.5),
        rect(0.0, 0.5, 0.5, 1.5),
        rect(1.5, 12.0, 0.5, 1.5),
    ];
    slab.extend(holed_cell((1.0, 1.0), 1.0, radius));
    let walls = [
        rect(0.0, 12.0, 0.0, 0.2),
        rect(0.0, 12.0, 7.8, 8.0),
        rect(0.0, 0.2, 0.2, 7.8),
        rect(11.8, 12.0, 0.2, 7.8),
        rect(5.9, 6.1, 0.2, 7.8),
    ];
    let geometry = AxiolidGeometry::new()
        .with_tessellated_mesh(id("slab"), prisms(&slab, -0.25, 0.0), sagitta(radius))
        .with_mesh(id("walls"), prisms(&walls, 0.0, 2.8))
        .with_mesh(
            id("ceiling"),
            prisms(&[rect(0.0, 12.0, 0.0, 8.0)], 2.8, 3.05),
        )
        .with_mesh(id("a"), prisms(&[rect(0.2, 5.9, 0.2, 7.8)], 0.0, 2.8))
        .with_mesh(id("b"), prisms(&[rect(6.1, 11.8, 0.2, 7.8)], 0.0, 2.8));
    if certified {
        geometry.with_extent_bounds(
            id("slab"),
            ([0.0, 0.0, -0.25], [12.0, 8.0, 0.0]),
            Some(([0.0, 0.0, -0.25], [12.0, 8.0, 0.0])),
        )
    } else {
        geometry
    }
}

const ELEMENTS: [&str; 3] = ["slab", "walls", "ceiling"];

fn upright(x: f64, y: f64) -> MetricDirection {
    MetricDirection::try_new([x, y, 0.0]).unwrap()
}

/// A rectangle along the plan axis `(x, y)`, or at any orientation.
fn rectangle(width: f64, depth: f64, along: Option<Xy>) -> PlacementShape {
    PlacementShape::Box {
        shape: BoxClearance::try_new(width, depth, 2.0).unwrap(),
        orientation: along.map_or(PlacementOrientation::Any, |(x, y)| {
            PlacementOrientation::Fixed(
                MetricFrame::try_new(
                    MetricPoint::try_new(id("frame"), [0.0, 0.0, 0.0]).unwrap(),
                    upright(x, y),
                    upright(-y, x),
                    MetricDirection::try_new([0.0, 0.0, 1.0]).unwrap(),
                )
                .unwrap(),
            )
        }),
    }
}

fn place(
    geometry: AxiolidGeometry,
    scope: &str,
    shape: PlacementShape,
    obstacles: &[&str],
) -> Result<PlacementOutcome, FreeSpaceError> {
    let request = PlacementRequest::new_in_domain(
        id(scope),
        shape,
        obstacles.iter().map(|o| id(o)).collect(),
        PlacementDomain::Supported(SupportedPlacement::try_new(id(scope), 0.0).unwrap()),
    )
    .unwrap();
    AxiolidFreeSpaceService::new(geometry, source()).find_placement(&request)
}

/// The witness's locator, which names what was bracketed.
fn found(outcome: Result<PlacementOutcome, FreeSpaceError>) -> String {
    match outcome {
        Ok(PlacementOutcome::Found(witness)) => {
            assert!(witness.evidence().exact);
            witness.evidence().locator.clone()
        }
        other => panic!("expected a placement, got {other:?}"),
    }
}

fn nowhere(outcome: Result<PlacementOutcome, FreeSpaceError>) -> String {
    match outcome {
        Ok(PlacementOutcome::NoPlacement(proof)) => {
            assert!(proof.evidence().exact);
            proof.evidence().locator.clone()
        }
        other => panic!("expected no placement, got {other:?}"),
    }
}

/// Both spaces of the room take a 0.9 m square at any orientation, and
/// refute one larger than either space, although the slab under them is
/// tessellated: its certified extent ends at the floor, so it occupies none
/// of the band whatever its curved hole does.
#[test]
fn a_room_over_a_slab_with_a_round_hole_is_decided() {
    for space in ["a", "b"] {
        found(place(
            holed_room(true),
            space,
            rectangle(0.9, 0.9, None),
            &ELEMENTS,
        ));
        nowhere(place(
            holed_room(true),
            space,
            rectangle(6.0, 6.0, Some((1.0, 0.0))),
            &ELEMENTS,
        ));
    }
}

/// A tessellated column standing in space `a` of [`holed_room`] with an
/// open quad beside it at `z`, its bottom at `bottom` and its top 1 m above:
/// one body of a closed piece and an open one.
fn column_with_sheet(bottom: f64) -> TriMesh {
    let mut column = prisms(&[rect(2.9, 3.2, 3.8, 4.2)], 0.0, 2.8);
    let first = u32::try_from(column.positions.len()).unwrap();
    column.positions.extend(
        [
            (1.0, 1.0, bottom),
            (1.2, 1.0, bottom),
            (1.2, 1.0, bottom + 1.0),
            (1.0, 1.0, bottom + 1.0),
        ]
        .map(|(x, y, z)| Point3::new(x, y, z)),
    );
    column
        .indices
        .extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
    column
}

/// The sure core of a tessellated obstacle (`solid_column`) needs only the
/// pieces standing across its column to be closed: the column proves that a
/// 5 m square fits nowhere in space `a`, beside an open quad hanging in the
/// band. A quad standing on the floor leaves its piece's inside undecided:
/// the body is bounded by its vertices' hull (#401), and the absence rests
/// on its closed column alone.
#[test]
fn a_tessellated_column_beside_an_open_piece_is_measured() {
    let square = || rectangle(5.0, 5.0, Some((1.0, 0.0)));
    let obstacles = ["slab", "walls", "ceiling", "column"];
    found(place(holed_room(true), "a", square(), &ELEMENTS));
    let hanging =
        holed_room(true).with_tessellated_mesh(id("column"), column_with_sheet(1.0), 0.001);
    nowhere(place(hanging, "a", square(), &obstacles));
    let standing =
        holed_room(true).with_tessellated_mesh(id("column"), column_with_sheet(0.0), 0.001);
    let locator = nowhere(place(standing, "a", square(), &obstacles));
    assert!(
        locator.contains(":bounded-not-measured=cad:model/column"),
        "{locator}"
    );
}

/// Without a certified extent the slab's top may lie its chord deviation
/// above the floor, inside the band, wherever it is: no witness holds for
/// every such slab, so a fit is refused rather than passed.
#[test]
fn a_slab_that_may_rise_into_the_band_refuses_a_fit() {
    assert_eq!(
        place(
            holed_room(false),
            "a",
            rectangle(0.9, 0.9, Some((1.0, 0.0))),
            &ELEMENTS
        ),
        Err(FreeSpaceError::ApproximatePlacement(
            "whether the placement fits is open: cad:model/slab is known within 5.76 mm".into()
        ))
    );
    // The scope alone still refutes what fits nowhere in it.
    nowhere(place(
        holed_room(false),
        "a",
        rectangle(6.0, 6.0, Some((1.0, 0.0))),
        &ELEMENTS,
    ));
}

/// A certified height alone (#393, `with_vertical_extent_bounds`, as a host
/// reads it from an extrusion with flat caps whatever its outline) keeps
/// the slab out of the band as its exact boundary's extent does. One that
/// contradicts the slab's mesh by more than its deviation is ignored, so
/// the slab may rise into the band again and the fit is refused.
#[test]
fn a_slab_whose_certified_height_ends_at_the_floor_is_decided() {
    let height = |outer, inner| VerticalExtentBounds { outer, inner };
    let certified =
        holed_room(false).with_vertical_extent_bounds(id("slab"), height((-0.25, 0.0), None));
    found(place(
        certified,
        "a",
        rectangle(0.9, 0.9, Some((1.0, 0.0))),
        &ELEMENTS,
    ));
    let contradicted = holed_room(false)
        .with_vertical_extent_bounds(id("slab"), height((-0.25, -0.1), Some((-0.25, -0.1))));
    assert_eq!(
        place(
            contradicted,
            "a",
            rectangle(0.9, 0.9, Some((1.0, 0.0))),
            &ELEMENTS
        ),
        Err(FreeSpaceError::ApproximatePlacement(
            "whether the placement fits is open: cad:model/slab is known within 5.76 mm".into()
        ))
    );
    // A later, looser certificate keeps the tighter one.
    let combined =
        holed_room(true).with_vertical_extent_bounds(id("slab"), height((-1.0, 0.5), None));
    found(place(
        combined,
        "a",
        rectangle(0.9, 0.9, Some((1.0, 0.0))),
        &ELEMENTS,
    ));
}

/// A 4 x 1.2 room whose far part a tessellated body fills from `x = gap`.
/// A 1.0 m wide rectangle along x fits only beside it.
fn alcove(gap: f64, deviation: f64) -> AxiolidGeometry {
    AxiolidGeometry::new()
        .with_mesh(id("room"), prisms(&[rect(0.0, 4.0, 0.0, 1.2)], 0.0, 3.0))
        .with_tessellated_mesh(
            id("body"),
            prisms(&[rect(gap, 4.0, -0.5, 1.7)], 0.0, 3.0),
            deviation,
        )
}

/// A fit wider than the rectangle by more than the deviation is found, one
/// narrower by more than it is refuted, and one within it of the
/// rectangle's width is refused: the body's true face may lie on either
/// side of it.
#[test]
fn a_fit_within_the_deviation_is_refused_not_decided() {
    let deviation = 0.01;
    let shape = || rectangle(1.0, 1.0, Some((1.0, 0.0)));
    let locator = found(place(alcove(1.03, deviation), "room", shape(), &["body"]));
    assert!(
        locator.contains(":within-chord-deviation=") && locator.contains("body"),
        "{locator}"
    );
    nowhere(place(alcove(0.97, deviation), "room", shape(), &["body"]));
    for gap in [0.995, 1.0, 1.005] {
        assert_eq!(
            place(alcove(gap, deviation), "room", shape(), &["body"]),
            Err(FreeSpaceError::ApproximatePlacement(
                "whether the placement fits is open: cad:model/body is known within 10.0 mm".into()
            )),
            "gap {gap}"
        );
    }
    // Exact, the same body decides both sides of the width.
    let exact = |gap: f64| {
        AxiolidGeometry::new()
            .with_mesh(id("room"), prisms(&[rect(0.0, 4.0, 0.0, 1.2)], 0.0, 3.0))
            .with_mesh(id("body"), prisms(&[rect(gap, 4.0, -0.5, 1.7)], 0.0, 3.0))
    };
    let locator = found(place(exact(1.005), "room", shape(), &["body"]));
    assert!(!locator.contains("within-chord-deviation"), "{locator}");
    nowhere(place(exact(0.995), "room", shape(), &["body"]));
}

/// A tessellated plate 1 nm thick, leaning by 5 nm (#377), whose height is
/// certified: its plan is a sliver the overlay's union refuses. Its band
/// footprint is boxed before it is grown by the deviation, so a rectangle
/// is found beside it clear of the plate grown by that, never through it.
#[test]
fn a_tessellated_plate_of_nanometres_is_boxed_before_it_is_grown() {
    let deviation = 0.01;
    let mut plate = prisms(&[rect(2.5, 2.5 + 1.0e-9, 0.0, 2.0)], 0.0, 3.0);
    for point in &mut plate.positions {
        if point.z > 0.0 {
            point.x += 5.0e-9;
            point.y -= 3.0e-9;
        }
    }
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("room"), prisms(&[rect(0.0, 4.0, 0.0, 2.0)], 0.0, 3.0))
        .with_tessellated_mesh(id("plate"), plate, deviation)
        .with_vertical_extent_bounds(
            id("plate"),
            VerticalExtentBounds {
                outer: (0.0, 3.0),
                inner: Some((0.0, 3.0)),
            },
        );
    let outcome = place(
        geometry,
        "room",
        rectangle(1.5, 1.0, Some((1.0, 0.0))),
        &["plate"],
    );
    let Ok(PlacementOutcome::Found(witness)) = outcome else {
        panic!("expected a placement beside the plate, got {outcome:?}");
    };
    let [x, _, _] = witness.frame().origin().coordinates_metres();
    assert!(x + 0.75 <= 2.5 - deviation && x >= 0.75, "centre x {x}");
}

/// A tessellated scope is searched eroded by its deviation for a witness
/// and grown by it for a proof of absence.
#[test]
fn a_tessellated_scope_is_bracketed_both_ways() {
    let room = |side: f64| {
        AxiolidGeometry::new().with_tessellated_mesh(
            id("room"),
            prisms(&[rect(0.0, side, 0.0, side)], 0.0, 3.0),
            0.01,
        )
    };
    let shape = || rectangle(1.0, 1.0, Some((1.0, 0.0)));
    found(place(room(1.05), "room", shape(), &[]));
    nowhere(place(room(0.95), "room", shape(), &[]));
    assert_eq!(
        place(room(1.0), "room", shape(), &[]),
        Err(FreeSpaceError::ApproximatePlacement(
            "whether the placement fits is open: cad:model/room is known within 10.0 mm".into()
        ))
    );
}

/// A deviation that bounds nothing refuses as before.
#[test]
fn a_deviation_that_bounds_nothing_refuses() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("room"), prisms(&[rect(0.0, 4.0, 0.0, 4.0)], 0.0, 3.0))
        .with_tessellated_mesh(
            id("column"),
            prisms(&round_column((3.0, 3.0), 0.2), 0.0, 3.0),
            f64::NAN,
        );
    assert_eq!(
        place(geometry, "room", rectangle(0.9, 0.9, None), &["column"]),
        Err(FreeSpaceError::ApproximatePlacement(
            "nothing bounds how far cad:model/column lies from its mesh".into()
        ))
    );
}

/// The room of #304's coordinates: a 5 x 4 room at (600 000, 5 600 000),
/// turned by 2.3°, with a round tessellated column in it. Band footprints
/// there need a snapping tolerance coarser than `ON_SURFACE` (eight units in
/// the last place of 5.6e6 are 1e-8 m); the verdicts are those of the room
/// at the origin.
#[test]
fn a_room_far_from_the_origin_is_decided() {
    let (s, c) = 2.3_f64.to_radians().sin_cos();
    let at = |(x, y): Xy| (600_000.0 + x * c - y * s, 5_600_000.0 + x * s + y * c);
    let quad = |q: [Xy; 4]| q.map(at);
    let column: Vec<[Xy; 4]> = round_column((3.8, 2.0), 0.3)
        .into_iter()
        .map(quad)
        .collect();
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("room"),
            prisms(&[quad(rect(0.0, 5.0, 0.0, 4.0))], 0.0, 3.0),
        )
        .with_mesh(
            id("wall"),
            prisms(&[quad(rect(5.0, 5.2, -0.2, 4.2))], 0.0, 3.0),
        )
        .with_tessellated_mesh(id("column"), prisms(&column, 0.0, 3.0), sagitta(0.3));
    let obstacles = ["wall", "column"];
    let locator = found(place(
        geometry.clone(),
        "room",
        rectangle(0.9, 0.9, None),
        &obstacles,
    ));
    assert!(locator.contains("column"), "{locator}");
    nowhere(place(
        geometry,
        "room",
        rectangle(4.5, 4.5, Some((c, s))),
        &obstacles,
    ));
}

/// A tessellated body elsewhere on the floor, its plan box apart from the
/// room's, is left out of the room's search: the fit is found as without
/// it, and the evidence names no body it was bracketed by.
#[test]
fn a_tessellated_body_elsewhere_is_left_out() {
    let geometry = || {
        AxiolidGeometry::new()
            .with_mesh(id("room"), prisms(&[rect(0.0, 4.0, 0.0, 1.2)], 0.0, 3.0))
            .with_tessellated_mesh(
                id("far"),
                prisms(&[rect(10.0, 12.0, 0.0, 1.2)], 0.0, 3.0),
                0.01,
            )
    };
    let shape = || rectangle(1.0, 1.0, Some((1.0, 0.0)));
    let locator = found(place(geometry(), "room", shape(), &["far"]));
    assert!(!locator.contains("within-chord-deviation"), "{locator}");
    nowhere(place(
        geometry(),
        "room",
        rectangle(6.0, 6.0, Some((1.0, 0.0))),
        &["far"],
    ));
}

/// An unmeasured obstacle refuses a search it may reach, but one the host
/// bounds apart from the room (`with_unmeasured_bound`) is left out.
#[test]
fn an_unmeasured_obstacle_bounded_elsewhere_is_left_out() {
    let room = || {
        AxiolidGeometry::new()
            .with_mesh(id("room"), prisms(&[rect(0.0, 4.0, 0.0, 1.2)], 0.0, 3.0))
            .with_unmeasured(id("lost"), "not meshed")
    };
    let shape = || rectangle(1.0, 1.0, Some((1.0, 0.0)));
    assert!(matches!(
        place(room(), "room", shape(), &["lost"]),
        Err(FreeSpaceError::UnmeasuredObstacles(_))
    ));
    let far = room().with_unmeasured_bound(id("lost"), [10.0, 0.0, 0.0], [12.0, 1.2, 3.0]);
    found(place(far, "room", shape(), &["lost"]));
    let near = room().with_unmeasured_bound(id("lost"), [3.0, 0.0, 0.0], [5.0, 1.2, 3.0]);
    assert!(matches!(
        place(near, "room", shape(), &["lost"]),
        Err(FreeSpaceError::UnmeasuredObstacles(_))
    ));
    // Under the whole room but below its floor (a slab whose top is the
    // floor), or high above the band: it occupies nothing in the band.
    let below = room().with_unmeasured_bound(id("lost"), [-1.0, -1.0, -0.3], [5.0, 2.2, 0.0]);
    found(place(below, "room", shape(), &["lost"]));
    let above = room().with_unmeasured_bound(id("lost"), [-1.0, -1.0, 10.0], [5.0, 2.2, 11.0]);
    found(place(above, "room", shape(), &["lost"]));
    // Reaching a hair above the floor, it may stand in the band.
    let into = room().with_unmeasured_bound(id("lost"), [-1.0, -1.0, -0.3], [5.0, 2.2, 0.01]);
    assert!(matches!(
        place(into, "room", shape(), &["lost"]),
        Err(FreeSpaceError::UnmeasuredObstacles(_))
    ));
}

/// An upright box over `[x0, x1] x [y0, y1]` from `z0` to `z1` with its top
/// left out: an open shell, as a sanitary terminal's authored body is.
fn open_box(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> TriMesh {
    let mut shell = prisms(&[rect(x0, x1, y0, y1)], z0, z1);
    // The top's two triangles follow the bottom's in `prisms`.
    shell.indices.drain(6..12);
    shell
}

/// A room `side` square, 3 m high, with `obstacle` registered by `with`.
fn room_with(side: f64, with: impl FnOnce(AxiolidGeometry) -> AxiolidGeometry) -> AxiolidGeometry {
    with(
        AxiolidGeometry::new()
            .with_mesh(id("room"), prisms(&[rect(0.0, side, 0.0, side)], 0.0, 3.0)),
    )
}

/// What an undecided search reports about obstacles bounded rather than
/// measured.
fn bounded(outcome: Result<PlacementOutcome, FreeSpaceError>) -> String {
    match outcome {
        Err(FreeSpaceError::Unavailable(why)) if why.contains("bounded rather than measured") => {
            why
        }
        other => panic!("expected an undecided search around bounds, got {other:?}"),
    }
}

/// #401: an open shell standing on the floor has no inside, so its band
/// footprint is refused; its body lies within the hull of its vertices, a
/// possible obstacle. A square fits beside the hull (the witness names it
/// as bounded), a room where the square fits only over the shell stays
/// undecided naming it, and a room too small without it proves absence.
/// The hull follows the shell turned 45 degrees, where its box would not.
#[test]
fn an_open_shell_is_a_possible_obstacle_within_its_vertices_hull() {
    let square = || rectangle(1.0, 1.0, Some((1.0, 0.0)));
    let shell = |geometry: AxiolidGeometry, mesh| geometry.with_mesh(id("basin"), mesh);
    let corner = room_with(3.0, |g| shell(g, open_box(0.1, 0.7, 0.1, 0.8, 0.0, 0.9)));
    let locator = found(place(corner, "room", square(), &["basin"]));
    assert!(
        locator.contains(":bounded-not-measured=cad:model/basin"),
        "{locator}"
    );
    let middle = || open_box(0.5, 0.9, 0.5, 0.9, 0.0, 0.9);
    let why = bounded(place(
        room_with(1.4, |g| shell(g, middle())),
        "room",
        square(),
        &["basin"],
    ));
    assert!(why.contains("cad:model/basin"), "{why}");
    nowhere(place(
        room_with(0.9, |g| shell(g, middle())),
        "room",
        square(),
        &["basin"],
    ));
    // Hanging in the band above the floor, its surface is its footprint,
    // as before: nothing is bounded.
    let hanging = room_with(3.0, |g| shell(g, open_box(0.1, 0.7, 0.1, 0.8, 0.5, 0.9)));
    let locator = found(place(hanging, "room", square(), &["basin"]));
    assert!(!locator.contains("bounded"), "{locator}");
    // A diamond (a square turned 45 degrees) in a 2 m room's corner: its
    // hull leaves the far corner free for a 1.1 m square, its box (0.5 to
    // 1.5 m along each axis) would not.
    let diamond = {
        let mut mesh = open_box(-0.5, 0.5, -0.5, 0.5, 0.0, 0.9);
        let turn = std::f64::consts::FRAC_1_SQRT_2;
        for point in &mut mesh.positions {
            let (x, y) = (point.x, point.y);
            point.x = (x - y) * turn * 0.7 + 1.0;
            point.y = (x + y) * turn * 0.7 + 1.0;
        }
        mesh
    };
    let room = room_with(2.0, |g| shell(g, diamond));
    found(place(
        room,
        "room",
        rectangle(0.55, 0.55, Some((1.0, 0.0))),
        &["basin"],
    ));
}

/// #401: an unmeasured obstacle the host encloses in a closed solid (a
/// curved wall whose openings the exact boolean refused, within its uncut
/// body) is a possible obstacle within that solid, widened by its chord
/// deviation: a square fits beside it, and a room where the square fits
/// only within the enclosure stays undecided naming it. An enclosure out
/// of the band (below the floor, by its certified height) occupies
/// nothing. An enclosure for a measured object, or a deviation that bounds
/// nothing, is not declared, and the bare unmeasured body refuses as
/// before.
#[test]
fn an_unmeasured_obstacle_is_a_possible_obstacle_within_its_enclosure() {
    let square = || rectangle(1.0, 1.0, Some((1.0, 0.0)));
    let lost = |geometry: AxiolidGeometry| geometry.with_unmeasured(id("wall"), "refused");
    let enclosed = |side: f64, x0: f64, z0: f64, height: Option<VerticalExtentBounds>| {
        room_with(side, |g| {
            lost(g).with_unmeasured_enclosure(
                id("wall"),
                prisms(&[rect(x0, x0 + 0.2, 0.0, side)], z0, z0 + 3.0),
                Some(0.001),
                height,
            )
        })
    };
    let locator = found(place(
        enclosed(3.0, 2.8, 0.0, None),
        "room",
        square(),
        &["wall"],
    ));
    assert!(
        locator.contains(":bounded-not-measured=cad:model/wall"),
        "{locator}"
    );
    // The square fits in a 1.2 m room only where the wall's body may be.
    let why = bounded(place(
        enclosed(1.2, 0.5, 0.0, None),
        "room",
        square(),
        &["wall"],
    ));
    assert!(why.contains("cad:model/wall"), "{why}");
    // Below the floor, its certified top at the floor: out of the band.
    let below = Some(VerticalExtentBounds {
        outer: (-3.0, 0.0),
        inner: None,
    });
    found(place(
        enclosed(1.2, 0.5, -3.0, below),
        "room",
        square(),
        &["wall"],
    ));
    // Without its certified top, its deviation may lift it into the band.
    bounded(place(
        enclosed(1.2, 0.5, -3.0, None),
        "room",
        square(),
        &["wall"],
    ));
    let refused = |geometry: AxiolidGeometry| {
        assert!(matches!(
            place(geometry, "room", square(), &["wall"]),
            Err(FreeSpaceError::UnmeasuredObstacles(_))
        ));
    };
    let solid = || prisms(&[rect(2.8, 3.0, 0.0, 3.0)], 0.0, 3.0);
    refused(room_with(3.0, |g| {
        lost(g).with_unmeasured_enclosure(id("wall"), solid(), Some(f64::NAN), None)
    }));
    // Declared before the body is unmeasured, it is not kept.
    refused(room_with(3.0, |g| {
        lost(g.with_unmeasured_enclosure(id("wall"), solid(), None, None))
    }));
}

/// A whole that could not be composed lies within its parts' bodies and the
/// enclosures of those unmeasured (#569): it is a possible obstacle there and
/// nowhere else, though its box fills the room. A part with neither, or an
/// open one, leaves it without an enclosure.
#[test]
fn an_unmeasured_whole_is_a_possible_obstacle_within_its_parts() {
    // Two layers along two walls of a 3 m room, the second cut by an opening
    // nobody could subtract.
    let west = || prisms(&[rect(0.0, 0.2, 0.0, 3.0)], 0.0, 3.0);
    let south = |thick: f64| prisms(&[rect(0.0, 3.0, 0.0, thick)], 0.0, 3.0);
    let parts = [id("west"), id("south"), id("opening")];
    let of_parts = |g: AxiolidGeometry, thick: f64| {
        g.with_mesh(id("west"), west())
            .with_no_body(id("opening"))
            .with_unmeasured(id("south"), "refused")
            .with_unmeasured_enclosure(id("south"), south(thick), Some(0.001), None)
    };
    let whole = |side: f64, thick: f64| {
        room_with(side, |g| {
            let g = of_parts(g, thick).with_unmeasured(id("whole"), "its part is unmeasured");
            let (mesh, deviation) = g.parts_enclosure(&parts).expect("both parts are bounded");
            assert_eq!(deviation, Some(0.001));
            g.with_unmeasured_enclosure(id("whole"), mesh, deviation, None)
        })
    };
    let square = || rectangle(1.0, 1.0, Some((1.0, 0.0)));
    let locator = found(place(whole(3.0, 0.2), "room", square(), &["whole"]));
    assert!(
        locator.contains(":bounded-not-measured=cad:model/whole"),
        "{locator}"
    );
    // A second layer that may fill all but half a metre leaves it open.
    let why = bounded(place(whole(3.0, 2.5), "room", square(), &["whole"]));
    assert!(why.contains("cad:model/whole"), "{why}");

    let geometry = of_parts(AxiolidGeometry::new(), 0.2);
    assert_eq!(
        geometry.parts_enclosure(&[id("west"), id("opening")]),
        Some((west(), None))
    );
    assert_eq!(geometry.parts_enclosure(&[id("opening")]), None);
    assert_eq!(geometry.parts_enclosure(&[id("west"), id("nobody")]), None);
    let bare = geometry
        .clone()
        .with_unmeasured(id("bare"), "nothing known");
    assert_eq!(bare.parts_enclosure(&[id("west"), id("bare")]), None);
    let open = geometry.with_mesh(id("tray"), open_box(0.1, 0.7, 0.1, 0.8, 0.0, 0.9));
    assert_eq!(open.parts_enclosure(&[id("west"), id("tray")]), None);
}

/// An unmeasured obstacle nothing bounds is reported before any band
/// footprint is built, so another obstacle whose band the overlay refuses
/// cannot mask it.
#[test]
fn an_unbounded_unmeasured_obstacle_is_named_before_a_refused_band() {
    let mut broken = prisms(&[rect(1.0, 2.0, 0.2, 0.8)], 0.0, 3.0);
    // A triangle addressing no position: the shell is neither open nor
    // closed, so no band footprint is read from it.
    broken.indices.extend([0, 1, 99]);
    let room = || {
        AxiolidGeometry::new()
            .with_mesh(id("room"), prisms(&[rect(0.0, 4.0, 0.0, 1.2)], 0.0, 3.0))
            .with_mesh(id("broken"), broken.clone())
    };
    let shape = || rectangle(1.0, 1.0, Some((1.0, 0.0)));
    // The measured obstacle alone refuses its band.
    let alone = place(room(), "room", shape(), &["broken"]);
    assert!(
        matches!(alone, Err(FreeSpaceError::Unavailable(_))),
        "{alone:?}"
    );
    let lost = room().with_unmeasured(id("lost"), "not meshed");
    let Err(FreeSpaceError::UnmeasuredObstacles(named)) =
        place(lost, "room", shape(), &["broken", "lost"])
    else {
        panic!("the unmeasured obstacle must be named");
    };
    assert_eq!(named.obstacles(), [(id("lost"), "not meshed".to_owned())]);
}

/// An unmeasured obstacle bounded by several boxes (a whole by its parts,
/// #358) lies within their union, not the box around them: it is left out
/// of a room between its boxes, and refuses once any one of them reaches
/// into the room. One invalid box, or none, leaves it unbounded.
#[test]
fn an_unmeasured_obstacle_bounded_by_boxes_either_side_is_left_out() {
    let room = || {
        AxiolidGeometry::new()
            .with_mesh(id("room"), prisms(&[rect(0.0, 4.0, 0.0, 1.2)], 0.0, 3.0))
            .with_unmeasured(id("lost"), "not meshed")
    };
    let shape = || rectangle(1.0, 1.0, Some((1.0, 0.0)));
    let refused = |geometry: AxiolidGeometry| {
        assert!(matches!(
            place(geometry, "room", shape(), &["lost"]),
            Err(FreeSpaceError::UnmeasuredObstacles(_))
        ));
    };
    let (west, east) = (
        ([-3.0, 0.0, 0.0], [-1.0, 1.2, 3.0]),
        ([5.0, 0.0, 0.0], [7.0, 1.2, 3.0]),
    );
    found(place(
        room().with_unmeasured_bounds(id("lost"), vec![west, east]),
        "room",
        shape(),
        &["lost"],
    ));
    // The box around both covers the room.
    refused(room().with_unmeasured_bound(id("lost"), west.0, east.1));
    let reaching = ([3.0, 0.0, 0.0], [7.0, 1.2, 3.0]);
    refused(room().with_unmeasured_bounds(id("lost"), vec![west, reaching]));
    // One box under the floor and one apart in plan: neither stands in
    // the band over the room.
    let below = ([-1.0, -1.0, -0.3], [5.0, 2.2, 0.0]);
    found(place(
        room().with_unmeasured_bounds(id("lost"), vec![below, east]),
        "room",
        shape(),
        &["lost"],
    ));
    let invalid = ([f64::NAN, 0.0, 0.0], [12.0, 1.2, 3.0]);
    refused(room().with_unmeasured_bounds(id("lost"), vec![east, invalid]));
    refused(room().with_unmeasured_bounds(id("lost"), Vec::new()));
}

/// Sides of the polygon a round room is tessellated with.
const ROUND_SIDES: u32 = 32;

/// The corners of a round room of `radius` about `centre`, tessellated as
/// the inscribed [`ROUND_SIDES`]-gon, counter-clockwise.
fn round_corners(centre: Xy, radius: f64) -> Vec<Xy> {
    (0..ROUND_SIDES)
        .map(|k| {
            let angle = 2.0 * std::f64::consts::PI * f64::from(k) / f64::from(ROUND_SIDES);
            let (s, c) = angle.sin_cos();
            (centre.0 + radius * c, centre.1 + radius * s)
        })
        .collect()
}

/// A closed, outward-wound upright prism over a convex counter-clockwise
/// plan polygon, its caps fanned from the first corner.
fn convex_prism(polygon: &[Xy], z0: f64, z1: f64) -> TriMesh {
    let n = u32::try_from(polygon.len()).unwrap();
    let mut positions: Vec<Point3> = polygon
        .iter()
        .map(|(x, y)| Point3::new(*x, *y, z0))
        .collect();
    positions.extend(polygon.iter().map(|(x, y)| Point3::new(*x, *y, z1)));
    let mut indices = Vec::new();
    for i in 1..n - 1 {
        indices.extend([0, i + 1, i, n, n + i, n + i + 1]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        indices.extend([i, j, n + j, i, n + j, n + i]);
    }
    TriMesh::new(positions, indices)
}

/// How far the chords of a round room of `radius` lie from its wall.
fn round_sagitta(radius: f64) -> f64 {
    radius * (1.0 - (std::f64::consts::PI / f64::from(ROUND_SIDES)).cos())
}

/// A round room of radius 2 m, its curved wall tessellated within its
/// chord deviation, and a circle of `radius` metres to place in it.
fn round_room(radius: f64) -> Result<PlacementOutcome, FreeSpaceError> {
    round_room_on(radius, None)
}

/// [`round_room`] standing on an exact slab whose top is its floor, the
/// slab an obstacle as every element is by default, with the room's extent
/// certified by its host (`with_extent_bounds`) when `certified` is
/// `Some(true)`. `None` leaves the slab out.
fn round_room_on(radius: f64, certified: Option<bool>) -> Result<PlacementOutcome, FreeSpaceError> {
    let mut geometry = AxiolidGeometry::new().with_tessellated_mesh(
        id("room"),
        convex_prism(&round_corners((5.0, 5.0), 2.0), 0.0, 3.0),
        round_sagitta(2.0),
    );
    let mut obstacles = Vec::new();
    if let Some(certified) = certified {
        geometry = geometry.with_mesh(id("slab"), prisms(&[rect(0.0, 10.0, 0.0, 10.0)], -0.3, 0.0));
        obstacles.push(id("slab"));
        if certified {
            // The construction's extent: the arc's extremes outside, its
            // vertices (on the arc) inside; the floor and ceiling exact.
            geometry = geometry.with_extent_bounds(
                id("room"),
                ([3.0, 3.0, 0.0], [7.0, 7.0, 3.0]),
                Some(([3.0, 3.0, 0.0], [7.0, 7.0, 3.0])),
            );
        }
    }
    let request = PlacementRequest::new_in_domain(
        id("room"),
        PlacementShape::Cylinder(CylinderClearance::try_new(radius, 2.0).unwrap()),
        obstacles,
        PlacementDomain::Supported(SupportedPlacement::try_new(id("room"), 0.0).unwrap()),
    )
    .unwrap();
    AxiolidFreeSpaceService::new(geometry, source()).find_placement(&request)
}

/// A curved, tessellated room (#377) decides a circle both ways: a 1.5 m
/// circle, clear of the wall by far more than the deviation, is placed and
/// cites the deviation; one wider than the room grown by its deviation is
/// refuted.
#[test]
fn a_curved_tessellated_room_decides_a_circle_both_ways() {
    let locator = found(round_room(0.75));
    assert!(
        locator.contains(":within-chord-deviation=") && locator.contains("room"),
        "{locator}"
    );
    nowhere(round_room(2.0 + 2.0 * round_sagitta(2.0)));
}

/// A circle within the chord deviation of the round room's radius may fit
/// the true wall or not: the search refuses rather than decide.
#[test]
fn a_circle_within_the_deviation_of_a_curved_room_is_undecided() {
    let d = round_sagitta(2.0);
    for radius in [2.0 - 1.5 * d, 2.0 - d / 2.0, 2.0] {
        assert_eq!(
            round_room(radius),
            Err(FreeSpaceError::ApproximatePlacement(
                "whether the placement fits is open: cad:model/room is known within 9.63 mm".into()
            )),
            "radius {radius}"
        );
    }
}

/// The round room on a slab, as every space stands, with the slab an
/// obstacle: certified by its host, the room's floor is the slab's top and
/// the circle is decided both ways. Uncertified, the floor may lie anywhere
/// within the chord deviation of the mesh's, so the slab may reach into
/// the band over it: the search refuses rather than pass.
#[test]
fn a_curved_room_on_a_slab_is_decided_only_over_a_certified_floor() {
    found(round_room_on(0.75, Some(true)));
    nowhere(round_room_on(2.0 + 2.0 * round_sagitta(2.0), Some(true)));
    assert_eq!(
        round_room_on(0.75, Some(false)),
        Err(FreeSpaceError::ApproximatePlacement(
            "whether the placement fits is open: cad:model/room is known within 9.63 mm".into()
        ))
    );
}

/// A large room with curved furniture (#393): a round table and a round
/// pillar, tessellated and without certified extents, take only what
/// their chord deviation may add to their footprints, so a circle and a
/// rectangle with room to spare are found, the evidence naming the
/// bodies they were bracketed by, and a circle larger than the room
/// refuted.
#[test]
fn a_large_room_with_curved_furniture_holds_a_shape_with_room_to_spare() {
    let geometry = || {
        AxiolidGeometry::new()
            .with_mesh(id("room"), prisms(&[rect(0.0, 6.0, 0.0, 5.0)], 0.0, 2.8))
            .with_mesh(
                id("slab"),
                prisms(&[rect(-0.2, 6.2, -0.2, 5.2)], -0.25, 0.0),
            )
            .with_tessellated_mesh(
                id("table"),
                prisms(&round_column((3.0, 2.5), 0.5), 0.0, 0.75),
                sagitta(0.5),
            )
            .with_tessellated_mesh(
                id("pillar"),
                prisms(&round_column((0.5, 0.5), 0.3), 0.0, 2.8),
                sagitta(0.3),
            )
    };
    let obstacles = ["slab", "table", "pillar"];
    let circle =
        |radius: f64| PlacementShape::Cylinder(CylinderClearance::try_new(radius, 2.0).unwrap());
    for shape in [circle(0.75), rectangle(1.2, 1.5, None)] {
        let locator = found(place(geometry(), "room", shape, &obstacles));
        assert!(
            locator.contains(":within-chord-deviation=") && locator.contains("table"),
            "{locator}"
        );
    }
    nowhere(place(geometry(), "room", circle(2.6), &obstacles));
}

/// A room 6 m by 3 m entered through a round door of radius 0.5 m
/// straddling its south wall at x 0.75, tessellated within `deviation` and
/// `height` high; a bed 0.5 m high stands from the south wall at x 1.4..3.4
/// up to y 2.2, leaving 0.8 m north of it.
fn round_entrance(height: f64, deviation: f64) -> AxiolidGeometry {
    AxiolidGeometry::new()
        .with_mesh(id("room"), prisms(&[rect(0.0, 6.0, 0.0, 3.0)], 0.0, 3.0))
        .with_mesh(id("bed"), prisms(&[rect(1.4, 3.4, 0.0, 2.2)], 0.0, 0.5))
        .with_tessellated_mesh(
            id("door"),
            convex_prism(&round_corners((0.75, 0.0), 0.5), 0.0, height),
            deviation,
        )
}

fn reached_from(geometry: AxiolidGeometry, path: f64) -> Result<PlacementOutcome, FreeSpaceError> {
    let circle = PlacementShape::Cylinder(CylinderClearance::try_new(0.75, 2.0).unwrap());
    let request = PlacementRequest::new_in_domain(
        id("room"),
        circle,
        vec![id("bed"), id("door")],
        PlacementDomain::Supported(SupportedPlacement::try_new(id("room"), 0.0).unwrap()),
    )
    .unwrap()
    .with_entrance_reach(EntranceReach::try_new(vec![id("door")], path, 0.05).unwrap());
    AxiolidFreeSpaceService::new(geometry, source()).find_placement(&request)
}

/// A tessellated entrance is bracketed by its chord deviation (#475): a
/// path that clears the bed by far more than it is decided, both ways, and
/// the verdict names the entrance it was decided around.
#[test]
fn a_round_entrance_is_bracketed_by_its_deviation() {
    let geometry = || round_entrance(2.1, round_sagitta(0.5));
    let named = |locator: &str| {
        assert!(
            locator.contains(":within-chord-deviation=cad:model/door="),
            "{locator}"
        );
    };
    // A 1.2 m path does not pass the 0.8 m north of the bed.
    named(&nowhere(reached_from(geometry(), 1.2)));
    // A 0.7 m one does.
    named(&found(reached_from(geometry(), 0.7)));
}

/// A body no taller than twice its deviation surely contains no column, so
/// nothing is surely reached through it: a fit that needs the reach is
/// refused, never proven; one no path can reach even if it may is still
/// refuted.
#[test]
fn an_entrance_too_thin_to_hold_a_column_is_refused() {
    assert_eq!(
        reached_from(round_entrance(0.05, 0.03), 0.7),
        Err(FreeSpaceError::ApproximatePlacement(
            "whether the placement fits is open: cad:model/door is known within 30.0 mm".into()
        ))
    );
    nowhere(reached_from(round_entrance(0.05, 0.03), 1.2));
}
