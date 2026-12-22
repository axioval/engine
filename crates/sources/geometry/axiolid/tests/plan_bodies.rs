//! Bodies placed in plan alone (#192): a source's height reference is not
//! the others', so only how far such a body stands in plan is measured.
#![allow(missing_docs)]

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidProximityService};
use axioval_engine::{
    ProximityError, ProximityProjection, ProximityRequest, ProximityService, VerticalDirection,
    VerticalSurfaces,
};
use axioval_ir::{ObjectId, SourceId};

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap()
}

/// A closed, outward-wound unit cube from `[x, 0, z]`.
fn cube(x: f64, z: f64) -> TriMesh {
    let positions = [0.0, 1.0]
        .iter()
        .flat_map(|up| {
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
                .map(|[a, b]| Point3::new(x + a, b, z + up))
        })
        .collect();
    let faces: [[u32; 4]; 6] = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let indices = faces
        .iter()
        .flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d])
        .collect();
    TriMesh::new(positions, indices)
}

#[test]
fn a_body_placed_in_plan_alone_answers_plan_distances_only() {
    let why = "its heights are in another system";
    let plan = AxiolidGeometry::new()
        .with_mesh(id("there"), cube(4.0, 100.0))
        .with_void(id("parcel"), cube(6.0, 100.0));
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("here"), cube(0.0, 0.0))
        .with_unmeasured(id("there"), why)
        .with_unmeasured_void(id("parcel"), why)
        .with_plan_bodies(plan);
    let service = AxiolidProximityService::new(geometry);
    let measure = |service: &AxiolidProximityService, to: &str, projection| {
        service
            .measure_distance(&ProximityRequest::projected(id("here"), id(to), projection).unwrap())
            .map(|measured| measured.interval_metres())
    };
    let horizontal = ProximityProjection::Horizontal;
    assert_eq!(measure(&service, "there", horizontal), Ok((3.0, 3.0)));
    for projection in [
        ProximityProjection::Minimum3d,
        ProximityProjection::PlanOverlap,
        ProximityProjection::Vertical {
            footprint_offset_metres: 10.0,
            direction: VerticalDirection::Either,
            surfaces: VerticalSurfaces::Extents,
        },
    ] {
        assert_eq!(
            measure(&service, "there", projection),
            Err(ProximityError::Unavailable),
            "{projection:?}"
        );
    }
    assert_eq!(
        service.bounds(&id("there")).unwrap_err(),
        ProximityError::Unavailable
    );
    let bounds = service.bounds_in_plan(&id("there")).unwrap().bounds();
    assert_eq!((bounds.min()[0], bounds.max()[0]), (4.0, 5.0));
    // A void stays one: material to nobody, measured where voids are.
    assert_eq!(
        measure(&service, "parcel", horizontal),
        Err(ProximityError::NoBody)
    );
    let voids = service.measuring_voids();
    assert_eq!(measure(&voids, "parcel", horizontal), Ok((5.0, 5.0)));
    assert!(measure(&voids, "parcel", ProximityProjection::Minimum3d).is_err());
}
