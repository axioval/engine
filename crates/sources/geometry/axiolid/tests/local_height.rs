//! How far one surface lies above another at every place (#623).
#![allow(missing_docs)]

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidProximityService};
use axioval_engine::{
    LocalHeightRequest, LocalHeights, ProximityError, ProximityService, SubjectSurface,
};
use axioval_ir::{ObjectId, SourceId};

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "model").unwrap(), local).unwrap()
}

type Corner = [f64; 3];

/// A quarter's worth of turns no axis lies on, and one far out.
const PLACES: [(f64, Corner); 5] = [
    (0.0, [0.0; 3]),
    (0.37, [2.0, 9.0, -4.0]),
    (std::f64::consts::FRAC_PI_4, [0.0; 3]),
    (2.2, [1500.0, -300.0, 90.0]),
    (1.1, [412_000.0, 5_653_000.0, 240.0]),
];

fn turned([x, y, z]: Corner, (turn, shift): (f64, Corner)) -> Corner {
    [
        x * turn.cos() - y * turn.sin() + shift[0],
        x * turn.sin() + y * turn.cos() + shift[1],
        z + shift[2],
    ]
}

/// The solid between two outlines seen counter-clockwise from above.
fn between(low: &[Corner], high: &[Corner], place: (f64, Corner)) -> TriMesh {
    let count = u32::try_from(low.len()).unwrap();
    let points = low
        .iter()
        .chain(high)
        .map(|p| Point3::from(turned(*p, place)))
        .collect();
    let mut indices = Vec::new();
    for i in 1..count - 1 {
        indices.extend([0, i + 1, i, count, count + i, count + i + 1]);
    }
    for i in 0..count {
        let j = (i + 1) % count;
        indices.extend([i, j, count + j, i, count + j, count + i]);
    }
    TriMesh::new(points, indices)
}

/// The open surface of one plan quadrilateral with its corners' heights.
fn sheet(corners: [Corner; 4], place: (f64, Corner)) -> TriMesh {
    let points = corners.map(|p| Point3::from(turned(p, place))).to_vec();
    TriMesh::new(points, vec![0, 1, 2, 0, 2, 3])
}

fn rect((x0, x1): (f64, f64), (y0, y1): (f64, f64), z: impl Fn(f64) -> f64) -> [Corner; 4] {
    [
        [x0, y0, z(x0)],
        [x1, y0, z(x1)],
        [x1, y1, z(x1)],
        [x0, y1, z(x0)],
    ]
}

fn measure(
    geometry: AxiolidGeometry,
    edge: SubjectSurface,
    surfaces: &[&str],
    band: (f64, f64),
) -> Result<LocalHeights, ProximityError> {
    AxiolidProximityService::new(geometry).measure_local_heights(&LocalHeightRequest {
        subject: id("upper"),
        edge,
        surfaces: surfaces.iter().map(|name| id(name)).collect(),
        band,
    })
}

fn is(bounds: (f64, f64), value: f64) {
    assert!(
        (bounds.0 - value).abs() < 1.0e-6 && (bounds.1 - value).abs() < 1.0e-6,
        "{bounds:?} is not {value}"
    );
    assert!(bounds.0 <= bounds.1);
}

/// The ground falls one way and the trench's floor less, so it is 1.0 m deep
/// at one end and 2.0 m at the other.
fn ground(x: f64) -> f64 {
    10.0 + 0.15 * x
}
fn floor(x: f64) -> f64 {
    9.0 + 0.05 * x
}

#[test]
fn a_trench_with_falling_ground_and_floor_is_measured_at_every_place() {
    for place in PLACES {
        // The ground's surface runs on past the trench on every side.
        let geometry = AxiolidGeometry::new()
            .with_mesh(
                id("upper"),
                sheet(rect((-2.0, 12.0), (-3.0, 4.0), ground), place),
            )
            .with_mesh(
                id("floor"),
                sheet(rect((0.0, 10.0), (0.0, 0.8), floor), place),
            );
        let found = measure(geometry, SubjectSurface::Top, &["floor"], (1.25, 1.75)).unwrap();
        is(found.least, 1.0);
        is(found.greatest, 2.0);
        is(found.area, 8.0);
        is(found.band_area, 4.0);
        is(found.uncovered_area, 14.0 * 7.0 - 8.0);
        let deepest = turned([10.0, 0.0, ground(10.0)], place);
        assert!((found.greatest_at[2] - deepest[2]).abs() < 1.0e-6);

        // The same trench as one solid, down to its own underside.
        let solid = between(
            &rect((0.0, 10.0), (0.0, 0.8), floor),
            &rect((0.0, 10.0), (0.0, 0.8), ground),
            place,
        );
        let geometry = AxiolidGeometry::new().with_mesh(id("upper"), solid);
        let found = measure(geometry, SubjectSurface::Top, &[], (1.75, f64::INFINITY)).unwrap();
        is(found.least, 1.0);
        is(found.greatest, 2.0);
        is(found.band_area, 2.0);
        assert_eq!(found.uncovered_area, (0.0, 0.0));
    }
}

#[test]
fn the_nearest_of_several_surfaces_counts() {
    for place in PLACES {
        let level = |z: f64| move |_: f64| z;
        // A slab over a floor with a step on half of it, and a deeper level
        // beneath both.
        let upper = between(
            &rect((0.0, 4.0), (0.0, 2.0), level(3.0)),
            &rect((0.0, 4.0), (0.0, 2.0), level(3.2)),
            place,
        );
        let step = between(
            &rect((-1.0, 2.0), (-1.0, 1.0), level(0.0)),
            &rect((-1.0, 2.0), (-1.0, 1.0), level(0.5)),
            place,
        );
        let slab = between(
            &rect((-5.0, 5.0), (-5.0, 5.0), level(-0.2)),
            &rect((-5.0, 5.0), (-5.0, 5.0), level(0.0)),
            place,
        );
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("upper"), upper)
            .with_mesh(id("step"), step)
            .with_mesh(id("slab"), slab);
        let found = measure(
            geometry,
            SubjectSurface::Bottom,
            &["slab", "step"],
            (0.0, 2.6),
        )
        .unwrap();
        is(found.least, 2.5);
        is(found.greatest, 3.0);
        is(found.area, 8.0);
        is(found.band_area, 2.0);
        assert_eq!(found.uncovered_area, (0.0, 0.0));
    }
}

#[test]
fn surfaces_crossing_one_another_share_the_place() {
    for place in PLACES {
        let geometry = AxiolidGeometry::new()
            .with_mesh(
                id("upper"),
                sheet(rect((0.0, 4.0), (0.0, 1.0), |_| 2.0), place),
            )
            .with_mesh(
                id("a"),
                sheet(rect((0.0, 4.0), (0.0, 1.0), |x| 0.25 * x), place),
            )
            .with_mesh(
                id("b"),
                sheet(rect((0.0, 4.0), (0.0, 1.0), |x| 1.0 - 0.25 * x), place),
            );
        let found = measure(geometry, SubjectSurface::Top, &["a", "b"], (0.0, 1.25)).unwrap();
        is(found.least, 1.0);
        is(found.greatest, 1.5);
        is(found.area, 4.0);
        is(found.band_area, 2.0);
    }
}

#[test]
fn what_is_not_known_is_refused() {
    let place = PLACES[1];
    let upper = || sheet(rect((0.0, 4.0), (0.0, 1.0), |_| 2.0), place);
    let apart = AxiolidGeometry::new()
        .with_mesh(id("upper"), upper())
        .with_mesh(
            id("far"),
            sheet(rect((9.0, 10.0), (0.0, 1.0), |_| 0.0), place),
        )
        .with_tessellated_mesh(
            id("rough"),
            sheet(rect((0.0, 4.0), (0.0, 1.0), |_| 0.0), place),
            0.01,
        );
    let asked = |surfaces: &[&str]| {
        measure(apart.clone(), SubjectSurface::Top, surfaces, (0.0, 1.0))
            .unwrap_err()
            .to_string()
    };
    assert!(asked(&["far"]).contains("no selected surface"));
    assert!(asked(&["rough"]).contains("tessellated"));
    // An open sheet has no underside of its own.
    assert!(asked(&[]).contains("not a closed solid"));
    assert!(!asked(&["missing"]).is_empty());
}
