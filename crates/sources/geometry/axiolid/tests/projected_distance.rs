//! Distances in a projection, measured over real Axiolid geometry.
//!
//! Each projection answers a different question: how far apart two bodies
//! are in plan, how far one sits above the other, whether their footprints
//! overlap. Exact meshes give points; tessellated ones give intervals and may
//! leave a relation open, never decide it on geometry they only approximate.

use std::f64::consts::TAU;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidProximityService};
use axioval_engine::{
    CounterpartSurface, ProjectedDistanceEvidence, ProximityError, ProximityProjection,
    ProximityRequest, ProximityService, SubjectSurface, VerticalDirection, VerticalSurfaces,
};
use axioval_ir::{ObjectId, SourceId};

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "model").unwrap(), local).unwrap()
}

/// A closed, outward-oriented axis-aligned box.
fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    TriMesh::new(
        vec![
            Point3::new(x0, y0, z0),
            Point3::new(x1, y0, z0),
            Point3::new(x1, y1, z0),
            Point3::new(x0, y1, z0),
            Point3::new(x0, y0, z1),
            Point3::new(x1, y0, z1),
            Point3::new(x1, y1, z1),
            Point3::new(x0, y1, z1),
        ],
        vec![
            0, 2, 1, 0, 3, 2, // bottom
            4, 5, 6, 4, 6, 7, // top
            0, 1, 5, 0, 5, 4, // front
            3, 7, 6, 3, 6, 2, // back
            0, 4, 7, 0, 7, 3, // left
            1, 2, 6, 1, 6, 5, // right
        ],
    )
}

/// Two meshes as one body, for footprints no single box describes.
fn joined(first: TriMesh, second: &TriMesh) -> TriMesh {
    let offset = u32::try_from(first.positions.len()).unwrap();
    let mut positions = first.positions;
    positions.extend(second.positions.iter().copied());
    let mut indices = first.indices;
    indices.extend(second.indices.iter().map(|index| index + offset));
    TriMesh::new(positions, indices)
}

/// A closed vertical prism approximating a cylinder with `sides` chords.
fn column(centre: [f64; 2], radius: f64, z: [f64; 2], sides: u32) -> TriMesh {
    let mut positions = Vec::new();
    for level in z {
        for side in 0..sides {
            let angle = TAU * f64::from(side) / f64::from(sides);
            positions.push(Point3::new(
                centre[0] + radius * angle.cos(),
                centre[1] + radius * angle.sin(),
                level,
            ));
        }
    }
    positions.push(Point3::new(centre[0], centre[1], z[0]));
    positions.push(Point3::new(centre[0], centre[1], z[1]));
    let (bottom_centre, top_centre) = (2 * sides, 2 * sides + 1);
    let mut indices = Vec::new();
    for side in 0..sides {
        let next = (side + 1) % sides;
        let (b0, b1, t0, t1) = (side, next, side + sides, next + sides);
        indices.extend([b0, b1, t1, b0, t1, t0]);
        indices.extend([bottom_centre, b1, b0]);
        indices.extend([top_centre, t0, t1]);
    }
    TriMesh::new(positions, indices)
}

fn measure(
    geometry: &AxiolidGeometry,
    subject: &str,
    counterpart: &str,
    projection: ProximityProjection,
) -> ProjectedDistanceEvidence {
    AxiolidProximityService::new(geometry.clone())
        .measure_distance(
            &ProximityRequest::projected(id(subject), id(counterpart), projection).unwrap(),
        )
        .expect("measurable")
}

fn assert_point(measured: &ProjectedDistanceEvidence, expected: f64) {
    let (lower, upper) = measured.interval_metres();
    assert!(measured.evidence().exact, "exact geometry, exact evidence");
    if expected.is_infinite() {
        assert!(
            lower.is_infinite() && upper.is_infinite(),
            "{lower}..{upper}"
        );
    } else {
        assert!(
            (lower - expected).abs() < 1e-9 && (upper - expected).abs() < 1e-9,
            "{lower}..{upper}, expected {expected}"
        );
    }
}

fn vertical(offset: f64) -> ProximityProjection {
    directed(offset, VerticalDirection::Either)
}

fn directed(offset: f64, direction: VerticalDirection) -> ProximityProjection {
    ProximityProjection::Vertical {
        footprint_offset_metres: offset,
        direction,
        surfaces: VerticalSurfaces::Extents,
    }
}

fn between(
    direction: VerticalDirection,
    subject: SubjectSurface,
    counterpart: CounterpartSurface,
) -> ProximityProjection {
    ProximityProjection::Vertical {
        footprint_offset_metres: 0.0,
        direction,
        surfaces: VerticalSurfaces::Between {
            subject,
            counterpart,
        },
    }
}

/// A slab over `x0..x1`, `y0..y1`, 0.2 m thick, whose underside rises from
/// `z0` at `x0` to `z1` at `x1`.
fn sloped(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> TriMesh {
    let t = 0.2;
    TriMesh::new(
        vec![
            Point3::new(x0, y0, z0),
            Point3::new(x1, y0, z1),
            Point3::new(x1, y1, z1),
            Point3::new(x0, y1, z0),
            Point3::new(x0, y0, z0 + t),
            Point3::new(x1, y0, z1 + t),
            Point3::new(x1, y1, z1 + t),
            Point3::new(x0, y1, z0 + t),
        ],
        vec![
            0, 2, 1, 0, 3, 2, // underside
            4, 5, 6, 4, 6, 7, // top
            0, 1, 5, 0, 5, 4, // front
            3, 7, 6, 3, 6, 2, // back
            0, 4, 7, 0, 7, 3, // left
            1, 2, 6, 1, 6, 5, // right
        ],
    )
}

#[test]
fn a_sprinkler_is_measured_to_the_sloped_underside_right_above_it() {
    use CounterpartSurface::{Bottom, Nearest, Top};
    use SubjectSurface::{Bottom as Base, Top as Head};
    use VerticalDirection::{Above, Below, Either};
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("sprinkler"), cuboid([1.9, 0.4, 2.5], [2.1, 0.6, 2.6]))
        .with_mesh(id("slab"), sloped(0.0, 4.0, 0.0, 1.0, 3.0, 4.0))
        .with_mesh(id("floor"), cuboid([0.0, 0.0, -0.2], [4.0, 1.0, 0.0]))
        .with_mesh(id("wall"), cuboid([2.1, 0.0, 0.0], [2.3, 1.0, 3.0]));
    // The underside over x 1.9..2.1 is lowest at 3.475 m; the slab's lowest
    // point, 3 m, lies elsewhere, so the extent gap is 0.4 m.
    assert_point(&measure(&geometry, "sprinkler", "slab", above()), 0.4);
    assert_point(
        &measure(
            &geometry,
            "sprinkler",
            "slab",
            between(Above, Head, Nearest),
        ),
        0.875,
    );
    assert_point(
        &measure(
            &geometry,
            "sprinkler",
            "slab",
            between(Either, Base, Nearest),
        ),
        0.975,
    );
    // Levels: the slab's top (4.2 m) from the sprinkler's top.
    assert_point(
        &measure(&geometry, "sprinkler", "slab", between(Above, Head, Top)),
        1.6,
    );
    assert_point(
        &measure(&geometry, "sprinkler", "slab", between(Below, Head, Bottom)),
        f64::INFINITY,
    );
    assert_point(
        &measure(
            &geometry,
            "sprinkler",
            "floor",
            between(Below, Base, Nearest),
        ),
        2.5,
    );
    assert_point(
        &measure(
            &geometry,
            "sprinkler",
            "floor",
            between(Above, Base, Nearest),
        ),
        f64::INFINITY,
    );
    // A wall only touching the footprint's edge stands over none of it.
    assert_point(
        &measure(
            &geometry,
            "sprinkler",
            "wall",
            between(Above, Head, Nearest),
        ),
        f64::INFINITY,
    );
    let evidence = measure(
        &geometry,
        "sprinkler",
        "slab",
        between(Above, Head, Nearest),
    );
    assert!(
        evidence
            .evidence()
            .locator
            .contains(":vertical-above-top-to-nearest:"),
        "{}",
        evidence.evidence().locator
    );
}

#[test]
fn a_tessellated_nearest_surface_is_an_interval_holding_the_distance() {
    let deviation = 0.01;
    let geometry = AxiolidGeometry::new()
        .with_tessellated_mesh(
            id("sprinkler"),
            column([2.0, 0.5], 0.1, [2.5, 2.6], 24),
            deviation,
        )
        .with_mesh(id("slab"), sloped(0.0, 4.0, 0.0, 1.0, 3.0, 4.0));
    let measured = measure(
        &geometry,
        "sprinkler",
        "slab",
        between(
            VerticalDirection::Above,
            SubjectSurface::Top,
            CounterpartSurface::Nearest,
        ),
    );
    let (lower, upper) = measured.interval_metres();
    assert!(!measured.evidence().exact);
    // The underside over the head's disc is lowest near 3.475 m.
    assert!(lower <= 0.875 && 0.875 <= upper, "{lower}..{upper}");
    assert!(upper.is_finite() && upper - lower < 0.2, "{lower}..{upper}");
}

#[test]
fn a_nearest_surface_takes_no_footprint_offset() {
    let projection = ProximityProjection::Vertical {
        footprint_offset_metres: 0.5,
        direction: VerticalDirection::Above,
        surfaces: VerticalSurfaces::Between {
            subject: SubjectSurface::Top,
            counterpart: CounterpartSurface::Nearest,
        },
    };
    assert_eq!(
        ProximityRequest::projected(id("a"), id("b"), projection),
        Err(ProximityError::InvalidMeasurement)
    );
}

fn above() -> ProximityProjection {
    directed(0.0, VerticalDirection::Above)
}

fn below() -> ProximityProjection {
    directed(0.0, VerticalDirection::Below)
}

#[test]
fn minimum_3d_is_the_separation_in_space() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("a"), cuboid([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]))
        .with_mesh(id("b"), cuboid([4.0, 0.0, 4.0], [5.0, 1.0, 5.0]));
    assert_point(
        &measure(&geometry, "a", "b", ProximityProjection::Minimum3d),
        18.0_f64.sqrt(),
    );
}

/// Bodies on different storeys are three metres apart in plan, whatever
/// their height.
#[test]
fn horizontal_distance_ignores_height() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("low"), cuboid([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]))
        .with_mesh(id("high"), cuboid([4.0, 0.0, 9.0], [5.0, 1.0, 10.0]));
    assert_point(
        &measure(&geometry, "low", "high", ProximityProjection::Horizontal),
        3.0,
    );
    let above = AxiolidGeometry::new()
        .with_mesh(id("low"), cuboid([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]))
        .with_mesh(id("high"), cuboid([0.5, 0.5, 9.0], [2.0, 2.0, 10.0]));
    assert_point(
        &measure(&above, "low", "high", ProximityProjection::Horizontal),
        0.0,
    );
}

/// The notch of an L-shaped footprint: its convex hull or its box would put
/// the post inside; the footprint itself is half a metre away.
#[test]
fn horizontal_distance_to_a_non_convex_footprint_is_exact() {
    let l_shape = joined(
        cuboid([0.0, 0.0, 0.0], [3.0, 1.0, 1.0]),
        &cuboid([0.0, 0.0, 0.0], [1.0, 3.0, 1.0]),
    );
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("l"), l_shape)
        .with_mesh(id("post"), cuboid([1.5, 1.5, 0.0], [2.0, 2.0, 1.0]));
    assert_point(
        &measure(&geometry, "post", "l", ProximityProjection::Horizontal),
        0.5,
    );
}

/// A single vertical sheet has no plan area; its footprint is a line.
#[test]
fn horizontal_distance_reaches_an_edge_on_sheet() {
    let sheet = TriMesh::new(
        vec![
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
            Point3::new(0.0, 1.0, 3.0),
            Point3::new(0.0, 0.0, 3.0),
        ],
        vec![0, 1, 2, 0, 2, 3],
    );
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("sheet"), sheet)
        .with_mesh(id("box"), cuboid([2.0, 0.2, 5.0], [3.0, 0.8, 6.0]));
    assert_point(
        &measure(&geometry, "box", "sheet", ProximityProjection::Horizontal),
        2.0,
    );
}

#[test]
fn vertical_distance_needs_overlapping_footprints() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("column"), cuboid([1.0, 1.0, 0.0], [1.4, 1.4, 2.6]))
        .with_mesh(id("slab"), cuboid([0.0, 0.0, 3.0], [4.0, 4.0, 3.2]))
        .with_mesh(id("beside"), cuboid([5.0, 0.0, 3.0], [6.0, 1.0, 3.2]));
    assert_point(&measure(&geometry, "column", "slab", vertical(0.0)), 0.4);
    // Nothing is above or below a body standing beside it.
    assert_point(
        &measure(&geometry, "column", "beside", vertical(0.0)),
        f64::INFINITY,
    );
}

/// A grown footprint reaches a body that is not directly above.
#[test]
fn a_footprint_offset_relates_bodies_that_are_nearly_above() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("lamp"), cuboid([0.0, 0.0, 2.0], [0.5, 0.5, 2.5]))
        .with_mesh(id("desk"), cuboid([1.0, 0.0, 0.0], [2.0, 1.0, 0.8]));
    assert_point(
        &measure(&geometry, "lamp", "desk", vertical(0.0)),
        f64::INFINITY,
    );
    assert_point(&measure(&geometry, "lamp", "desk", vertical(0.6)), 1.2);
    // The offset is exclusive: a footprint exactly at it only touches.
    assert_point(
        &measure(&geometry, "lamp", "desk", vertical(0.5)),
        f64::INFINITY,
    );
}

/// A sprinkler under a ceiling and over a floor, a riser passing it and a
/// pendant reaching down past its top: each direction sees only its side.
#[test]
fn a_vertical_direction_relates_only_its_side() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("sprinkler"), cuboid([1.0, 1.0, 2.6], [1.1, 1.1, 2.7]))
        .with_mesh(id("ceiling"), cuboid([0.0, 0.0, 3.0], [4.0, 4.0, 3.2]))
        .with_mesh(id("floor"), cuboid([0.0, 0.0, -0.2], [4.0, 4.0, 0.0]))
        .with_mesh(id("riser"), cuboid([0.9, 0.9, -1.0], [1.2, 1.2, 4.0]))
        .with_mesh(id("pendant"), cuboid([0.95, 0.95, 2.65], [1.15, 1.15, 3.0]));
    let cases = [
        ("ceiling", 0.3, f64::INFINITY, 0.3),
        ("floor", f64::INFINITY, 2.6, 2.6),
        ("riser", 0.0, 0.0, 0.0),
        ("pendant", 0.0, f64::INFINITY, 0.0),
    ];
    for (counterpart, up, down, either) in cases {
        assert_point(&measure(&geometry, "sprinkler", counterpart, above()), up);
        assert_point(&measure(&geometry, "sprinkler", counterpart, below()), down);
        assert_point(
            &measure(&geometry, "sprinkler", counterpart, vertical(0.0)),
            either,
        );
        // Seen from the counterpart, above is below.
        assert_point(&measure(&geometry, counterpart, "sprinkler", below()), up);
    }
    // A direction does not relate a body standing beside the subject.
    let beside = AxiolidGeometry::new()
        .with_mesh(id("sprinkler"), cuboid([1.0, 1.0, 2.6], [1.1, 1.1, 2.7]))
        .with_mesh(id("duct"), cuboid([2.0, 1.0, 3.0], [3.0, 2.0, 3.4]));
    assert_point(
        &measure(&beside, "sprinkler", "duct", above()),
        f64::INFINITY,
    );
    assert_point(
        &measure(
            &beside,
            "sprinkler",
            "duct",
            directed(1.0, VerticalDirection::Above),
        ),
        0.3,
    );
    let evidence = measure(&geometry, "sprinkler", "ceiling", above());
    assert!(evidence.evidence().locator.contains(":vertical-above:"));
}

/// A tessellated end within the deviation of the subject's leaves the side
/// open; one clear of it decides.
#[test]
fn a_tessellated_side_within_the_deviation_is_open() {
    let deviation = 0.02;
    let with_column = |z: [f64; 2]| {
        AxiolidGeometry::new()
            .with_mesh(id("slab"), cuboid([0.0, 0.0, 3.0], [4.0, 4.0, 3.2]))
            .with_tessellated_mesh(id("column"), column([2.0, 2.0], 0.2, z, 24), deviation)
    };
    let interval = |geometry: &AxiolidGeometry, projection| {
        let measured = measure(geometry, "slab", "column", projection);
        assert!(!measured.evidence().exact);
        measured.interval_metres()
    };
    let close = |(lower, upper): (f64, f64), expected: (f64, f64)| {
        let near = |a: f64, b: f64| (a.is_infinite() && b.is_infinite()) || (a - b).abs() < 1e-9;
        assert!(
            near(lower, expected.0) && near(upper, expected.1),
            "{lower}..{upper}, expected {expected:?}"
        );
    };
    // The column's top is 0.01 m under the slab's: it may reach past it.
    let reaching = with_column([0.0, 3.19]);
    close(interval(&reaching, above()), (0.0, f64::INFINITY));
    close(interval(&reaching, below()), (0.0, deviation));
    // 0.01 m over it on the mesh is not yet over it on the true surface.
    let barely = with_column([0.0, 3.21]);
    close(interval(&barely, above()), (0.0, f64::INFINITY));
    close(interval(&barely, below()), (0.0, deviation));
    // Well under the slab: certainly below, certainly not above.
    let under = with_column([0.0, 2.5]);
    close(interval(&under, above()), (f64::INFINITY, f64::INFINITY));
    close(
        interval(&under, below()),
        (0.5 - deviation, 0.5 + deviation),
    );
    // Well over it: the reverse.
    let over = with_column([4.0, 5.0]);
    close(interval(&over, above()), (0.8 - deviation, 0.8 + deviation));
    close(interval(&over, below()), (f64::INFINITY, f64::INFINITY));
}

#[test]
fn plan_overlap_needs_positive_area() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("room"), cuboid([0.0, 0.0, 0.0], [4.0, 4.0, 3.0]))
        .with_mesh(id("duct"), cuboid([3.0, 1.0, 5.0], [6.0, 1.5, 5.5]))
        .with_mesh(id("next-room"), cuboid([4.0, 0.0, 0.0], [8.0, 4.0, 3.0]))
        .with_mesh(id("away"), cuboid([9.0, 0.0, 0.0], [10.0, 1.0, 3.0]));
    assert_point(
        &measure(&geometry, "duct", "room", ProximityProjection::PlanOverlap),
        0.0,
    );
    // Rooms sharing a wall line meet in plan without overlapping.
    assert_point(
        &measure(
            &geometry,
            "next-room",
            "room",
            ProximityProjection::PlanOverlap,
        ),
        f64::INFINITY,
    );
    assert_point(
        &measure(&geometry, "away", "room", ProximityProjection::PlanOverlap),
        f64::INFINITY,
    );
}

/// A wall `length` metres long whose front and back faces lean by `lean`
/// metres over its height: their triangles cast slivers in plan, two corners
/// `lean` apart, which the overlay refuses, one of them at the edge of its
/// footprint whichever half of the faces covers it (#573).
fn leaning_wall(length: f64, lean: f64) -> TriMesh {
    let mut mesh = cuboid([0.0, 0.0, 0.0], [length, 0.2, 3.0]);
    for top in 4..8 {
        mesh.positions[top].y += lean;
    }
    mesh
}

/// The slivers are left out of the overlay and their area bounds what they
/// could add: a wall crossing the leaning one overlaps it far beyond that.
#[test]
fn a_sliver_in_plan_leaves_a_clear_overlap_decided() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), leaning_wall(4.0, 1e-10))
        .with_mesh(id("cross-wall"), cuboid([1.0, -1.0, 0.0], [1.2, 1.0, 3.0]))
        .with_mesh(id("away"), cuboid([1.0, 1.0, 0.0], [1.2, 2.0, 3.0]));
    assert_point(
        &measure(
            &geometry,
            "cross-wall",
            "wall",
            ProximityProjection::PlanOverlap,
        ),
        0.0,
    );
    assert_point(
        &measure(&geometry, "away", "wall", ProximityProjection::PlanOverlap),
        f64::INFINITY,
    );
}

/// Slivers whose area could reach the overlap tolerance may hide an
/// overlap: a box against the leaning face is neither related nor denied.
/// An exact pair answers a point, so it is refused with the reason; a
/// tessellated one is left open.
#[test]
fn slivers_that_could_hide_an_overlap_are_not_decided() {
    let before = || cuboid([0.0, -1.0, 0.0], [40.0, 0.0, 3.0]);
    let exact = AxiolidGeometry::new()
        .with_mesh(id("wall"), leaning_wall(40.0, 5e-10))
        .with_mesh(id("before"), before());
    let request =
        ProximityRequest::projected(id("before"), id("wall"), ProximityProjection::PlanOverlap)
            .unwrap();
    let Err(ProximityError::Refused(reason)) =
        AxiolidProximityService::new(exact).measure_distance(&request)
    else {
        panic!("a sliver that could tip the relation refuses an exact pair");
    };
    assert!(reason.contains("slivers"), "{reason}");
    let tessellated = AxiolidGeometry::new()
        .with_tessellated_mesh(id("wall"), leaning_wall(40.0, 5e-10), 0.001)
        .with_mesh(id("before"), before());
    let measured = measure(
        &tessellated,
        "before",
        "wall",
        ProximityProjection::PlanOverlap,
    );
    assert_eq!(measured.interval_metres(), (0.0, f64::INFINITY));
    // A front face leaning alone stands on the bottom, which covers its
    // sliver: the box against it is apart.
    let mut under = cuboid([0.0; 3], [40.0, 0.2, 3.0]);
    for top_front in [4, 5] {
        under.positions[top_front].y = 5e-10;
    }
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), under)
        .with_mesh(id("before"), before());
    assert_point(
        &measure(
            &geometry,
            "before",
            "wall",
            ProximityProjection::PlanOverlap,
        ),
        f64::INFINITY,
    );
}

/// Every projection on a tessellation is an interval, and inexact evidence.
#[test]
fn tessellated_projections_are_intervals() {
    let deviation = 0.002;
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), cuboid([0.0, 0.0, 3.0], [4.0, 4.0, 3.2]))
        .with_mesh(id("wall"), cuboid([3.0, 0.0, 0.0], [3.2, 4.0, 2.5]))
        .with_tessellated_mesh(
            id("column"),
            column([2.0, 2.0], 0.2, [0.0, 2.5], 24),
            deviation,
        );
    let horizontal = measure(&geometry, "column", "wall", ProximityProjection::Horizontal);
    let (lower, upper) = horizontal.interval_metres();
    assert!(!horizontal.evidence().exact);
    assert!(
        (lower - (0.8 - deviation)).abs() < 1e-9 && (upper - (0.8 + deviation)).abs() < 1e-9,
        "{lower}..{upper}"
    );
    let under = measure(&geometry, "column", "slab", vertical(0.0));
    let (lower, upper) = under.interval_metres();
    assert!(
        (lower - (0.5 - deviation)).abs() < 1e-9 && (upper - (0.5 + deviation)).abs() < 1e-9,
        "{lower}..{upper}"
    );
    // The column lies deep inside the slab's footprint: overlap is certain.
    let overlap = measure(
        &geometry,
        "column",
        "slab",
        ProximityProjection::PlanOverlap,
    );
    assert_eq!(overlap.interval_metres(), (0.0, 0.0));
    assert!(!overlap.evidence().exact);
}

/// A sliver of overlap thinner than the deviation may not exist on the true
/// surface; the relation stays open rather than being guessed either way.
#[test]
fn a_tessellated_overlap_within_the_deviation_is_open() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), cuboid([0.0, 0.0, 3.0], [4.0, 4.0, 3.2]))
        .with_tessellated_mesh(
            id("column"),
            column([4.195, 2.0], 0.2, [0.0, 2.5], 24),
            0.02,
        );
    let overlap = measure(
        &geometry,
        "column",
        "slab",
        ProximityProjection::PlanOverlap,
    );
    assert_eq!(overlap.interval_metres(), (0.0, f64::INFINITY));
    let under = measure(&geometry, "column", "slab", vertical(0.0));
    let (lower, upper) = under.interval_metres();
    assert!((lower - 0.48).abs() < 1e-9 && upper.is_infinite());
    // Well clear of the deviation, it is certainly not above.
    let clear = AxiolidGeometry::new()
        .with_mesh(id("slab"), cuboid([0.0, 0.0, 3.0], [4.0, 4.0, 3.2]))
        .with_tessellated_mesh(id("column"), column([4.5, 2.0], 0.2, [0.0, 2.5], 24), 0.02);
    let apart = measure(&clear, "column", "slab", ProximityProjection::PlanOverlap);
    assert_eq!(apart.interval_metres(), (f64::INFINITY, f64::INFINITY));
}

#[test]
fn a_projected_request_is_not_a_clash_measurement() {
    let service = AxiolidProximityService::new(
        AxiolidGeometry::new()
            .with_mesh(id("a"), cuboid([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]))
            .with_mesh(id("b"), cuboid([2.0, 0.0, 0.0], [3.0, 1.0, 1.0])),
    );
    let request =
        ProximityRequest::projected(id("a"), id("b"), ProximityProjection::Horizontal).unwrap();
    assert_eq!(
        service.measure_proximity(&request).unwrap_err(),
        ProximityError::UnsupportedProjection
    );
}

/// A stated plan region, such as a door's swing, measured to a footprint:
/// exact bodies give a point, zero where the region reaches the footprint;
/// a tessellated body widens it by its deviation.
#[test]
fn a_region_is_measured_to_a_footprint_in_plan() {
    use axioval_engine::{ConvexPlanRegion, RegionDistanceRequest};
    // A quarter disc of 0.9 m about the origin.
    let sector = |reach: f64| {
        let mut ring = vec![[0.0, 0.0]];
        for step in 0..=8 {
            let angle = f64::from(step) * std::f64::consts::FRAC_PI_2 / 8.0;
            ring.push([reach * angle.cos(), reach * angle.sin()]);
        }
        ConvexPlanRegion::try_new(ring).unwrap()
    };
    let geometry = AxiolidGeometry::default()
        .with_mesh(id("far"), cuboid([2.0, 0.0, 5.0], [3.0, 1.0, 6.0]))
        .with_mesh(id("under"), cuboid([0.5, 0.5, 0.0], [0.6, 0.6, 0.1]))
        .with_tessellated_mesh(id("round"), column([0.0, 2.0], 0.2, [0.0, 1.0], 24), 0.01);
    let service = AxiolidProximityService::new(geometry);
    let measure = |object: &str| {
        let request = RegionDistanceRequest::new(sector(0.9), id(object));
        let measured = service.measure_region_distance(&request).unwrap();
        assert_eq!(measured.request(), &request);
        measured
    };
    let far = measure("far");
    assert!(far.evidence().exact);
    let (lower, upper) = far.interval_metres();
    assert!(
        (lower - 1.1).abs() < 1e-12 && (upper - lower).abs() < f64::EPSILON,
        "{lower} {upper}"
    );
    let (lower, upper) = measure("under").interval_metres();
    assert!(lower.abs() < f64::EPSILON && upper.abs() < f64::EPSILON);
    let round = measure("round");
    assert!(!round.evidence().exact);
    let (lower, upper) = round.interval_metres();
    // The column's chord polygon lies 0.2 m around (0, 2); the arc's top is
    // at (0, 0.9).
    assert!(lower < 0.9 && upper > 0.9 && upper - lower <= 0.02 + 1e-12);
    assert_eq!(
        service.measure_region_distance(&RegionDistanceRequest::new(sector(0.9), id("none"))),
        Err(ProximityError::Unmeasured(format!(
            "{} has no described geometry",
            id("none")
        )))
    );
}
