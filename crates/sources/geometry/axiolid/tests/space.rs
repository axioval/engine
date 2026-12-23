//! Space validation measured from real geometry, one aspect at a time.

use std::f64::consts::FRAC_PI_2;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidSpaceService};
use axioval_engine::{
    BoundaryRequest, Cap, CapRequest, Containment, OverlapReading, OverlapRequest, SpaceAspect,
    SpaceError, SpaceOverlap, SpaceService,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").expect("valid source")
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).expect("valid id")
}

/// A box spanning `x0..x1`, `y0..y1`, `z0..z1`.
fn body(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> TriMesh {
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
        vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
    )
}

/// Clear height comes from the space's own vertical extent.
#[test]
fn clear_height_is_measured_from_the_body() {
    let geometry =
        AxiolidGeometry::new().with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 2.7));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    let measured = service
        .measure_clear_height(&id("space"))
        .expect("measurable");
    assert!(
        (measured.metres() - 2.7).abs() < 1e-9,
        "{}",
        measured.metres()
    );
}

/// A space stacked directly above another is not a duplicate of it.
///
/// Plan footprint alone cannot tell them apart; the vertical extent can.
#[test]
fn a_stacked_space_is_not_a_duplicate() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("lower"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("upper"), body(0.0, 4.0, 0.0, 4.0, 3.0, 6.0));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("lower"))
        .with_space(id("upper"));
    assert!(
        service
            .measure_duplicates(&id("lower"))
            .expect("measurable")
            .is_empty(),
        "a space on the storey above is a different space"
    );
}

/// Two spaces modelled over the same body are duplicates.
#[test]
fn a_coincident_space_is_a_duplicate() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("copy"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_space(id("copy"));
    assert_eq!(
        service
            .measure_duplicates(&id("space"))
            .expect("measurable"),
        vec![id("copy")]
    );
}

/// Bodies sharing plan area on different storeys do not intersect.
#[test]
fn plan_overlap_without_vertical_overlap_is_not_an_intersection() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("above"), body(0.0, 4.0, 0.0, 4.0, 5.0, 8.0));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    assert!(
        service
            .measure_overlaps(&id("space"), &OverlapRequest::new())
            .expect("measurable")
            .is_empty(),
        "a body on another storey is not an intersection"
    );
}

/// A body inside the space is reported as containment, not partial overlap.
#[test]
fn a_body_inside_the_space_is_contained() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 10.0, 0.0, 10.0, 0.0, 3.0))
        .with_mesh(id("column"), body(4.0, 5.0, 4.0, 5.0, 0.0, 3.0));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    let overlaps = service
        .measure_overlaps(&id("space"), &OverlapRequest::new())
        .expect("measurable");
    assert_eq!(overlaps.len(), 1);
    assert_eq!(overlaps[0].containment(), Containment::OtherInsideSubject);
    assert!(!overlaps[0].other_is_space(), "a column is not a space");
}

/// A partially overlapping body is a partial overlap, and its measured area
/// and height are the shared ones.
#[test]
fn a_partial_intersection_reports_its_shared_extent() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("wall"), body(3.0, 6.0, 0.0, 4.0, 1.0, 3.0));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    let overlaps = service
        .measure_overlaps(&id("space"), &OverlapRequest::new())
        .expect("measurable");
    assert_eq!(overlaps.len(), 1);
    assert_eq!(overlaps[0].containment(), Containment::Partial);
    // 1 m x 4 m of shared plan, 2 m of shared height.
    assert!((overlaps[0].area_square_metres() - 4.0).abs() < 1e-6);
    assert!(overlaps[0].depth().expect("measured").deeper());
    assert!((overlaps[0].height_metres() - 2.0).abs() < 1e-9);
}

/// A slab over half the space covers half the cap.
#[test]
fn cap_coverage_is_measured_as_a_fraction() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("slab"), body(0.0, 2.0, 0.0, 4.0, 3.0, 3.2));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_slab(id("slab"));
    let coverage = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measurable");
    assert!(
        (coverage.covered_ratio() - 0.5).abs() < 1e-6,
        "half-covered cap, got {}",
        coverage.covered_ratio()
    );
    assert_eq!(coverage.elements(), &[id("slab")]);
}

/// Two overlapping slabs cannot cover more than the cap's own area.
#[test]
fn overlapping_cap_elements_do_not_exceed_the_cap() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("slab-a"), body(0.0, 4.0, 0.0, 4.0, 3.0, 3.2))
        .with_mesh(id("slab-b"), body(0.0, 4.0, 0.0, 4.0, 3.0, 3.2));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_slab(id("slab-a"))
        .with_slab(id("slab-b"));
    let coverage = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measurable");
    assert!(
        coverage.covered_ratio() <= 1.0,
        "a cap cannot be more than fully covered: {}",
        coverage.covered_ratio()
    );
}

/// A wall crossing the ceiling plane is not a cap element.
#[test]
fn only_declared_cap_elements_cover_a_cap() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("wall"), body(0.0, 4.0, 0.0, 4.0, 0.0, 4.0));
    // The wall is not declared a slab or roof.
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    let coverage = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measurable");
    assert!(
        coverage.elements().is_empty(),
        "a wall does not cap a space"
    );
}

/// Floor a space does not account for is reported as an unallocated region.
#[test]
fn unallocated_floor_area_is_reported_per_storey() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("floor"), body(0.0, 10.0, 0.0, 10.0, 0.0, 0.2))
        .with_mesh(id("space"), body(0.0, 5.0, 0.0, 10.0, 0.2, 3.0));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_slab(id("floor"))
        .with_storey(id("floor"), id("level-0"))
        .with_storey(id("space"), id("level-0"));
    let residuals = service.measure_unallocated_regions().expect("measurable");
    assert_eq!(residuals.len(), 1);
    // 100 m2 of floor, 50 m2 covered by the space.
    assert!(
        (residuals[0].area_square_metres() - 50.0).abs() < 1e-6,
        "got {}",
        residuals[0].area_square_metres()
    );
    assert_eq!(residuals[0].storey(), &id("level-0"));
    // The gross floor area the region is a share of.
    let gross = residuals[0].floor_area_square_metres().expect("stated");
    assert!((gross - 100.0).abs() < 1e-6, "got {gross}");
}

/// A storey body declared within a deviation, even one a warped face makes
/// a tessellation within 0.34 µm (engine#454), can join or part regions,
/// which a region's point area cannot hold: the regions are refused by
/// name, as incomplete evidence, never read off the mesh.
#[test]
fn unallocated_regions_beside_a_tessellated_storey_body_are_refused_by_name() {
    let geometry = AxiolidGeometry::new()
        .with_tessellated_mesh(id("floor"), body(0.0, 10.0, 0.0, 10.0, 0.0, 0.2), 3.4e-7)
        .with_mesh(id("space"), body(0.0, 5.0, 0.0, 10.0, 0.2, 3.0));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_slab(id("floor"))
        .with_storey(id("floor"), id("level-0"))
        .with_storey(id("space"), id("level-0"));
    assert!(matches!(
        service.measure_unallocated_regions(),
        Err(SpaceError::Refused(reason)) if reason.contains("join or part regions")
    ));
}

/// Support counts report what the model has, not a decision about it.
#[test]
fn support_counts_report_declared_cap_elements() {
    let service = AxiolidSpaceService::new(AxiolidGeometry::new(), source())
        .with_slab(id("s1"))
        .with_slab(id("s2"))
        .with_roof(id("r1"))
        .with_space(id("space"))
        .with_building(id("b1"));
    let counts = service.measure_support_counts().expect("measurable");
    assert_eq!((counts.slabs(), counts.roofs()), (2, 1));
    assert_eq!(counts.buildings(), &[id("b1")]);
}

/// One unmeasurable aspect does not suppress the others.
///
/// This is the whole point of the per-aspect split: the bundled predecessor
/// failed every aspect together, so a model missing boundary segments lost
/// its clear height too.
#[test]
fn an_unavailable_aspect_does_not_suppress_the_rest() {
    let geometry =
        AxiolidGeometry::new().with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 2.5));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));

    // An undeclared space has no geometry, so that aspect cannot be measured.
    assert_eq!(
        service.measure_clear_height(&id("absent")),
        Err(SpaceError::Unavailable),
        "an unsupplied input must be reported, not guessed"
    );
    // Every aspect of the space that IS present still answers.
    assert!(
        service
            .measure_boundary_gaps(&id("space"), &BoundaryRequest::new())
            .is_ok()
    );
    assert!(service.measure_clear_height(&id("space")).is_ok());
    assert!(service.measure_duplicates(&id("space")).is_ok());
    assert!(
        service
            .measure_overlaps(&id("space"), &OverlapRequest::new())
            .is_ok()
    );
    assert!(
        service
            .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
            .is_ok()
    );
}

/// A space with no geometry is unavailable rather than silently zero.
#[test]
fn a_space_without_geometry_is_unavailable() {
    let service =
        AxiolidSpaceService::new(AxiolidGeometry::new(), source()).with_space(id("ghost"));
    assert_eq!(
        service.measure_clear_height(&id("ghost")),
        Err(SpaceError::Unavailable)
    );
    assert_eq!(
        service.measure_duplicates(&id("ghost")),
        Err(SpaceError::Unavailable)
    );
}

/// A body touching the space only along a face is not an intersection.
///
/// Abutting bodies share a boundary, not a volume. Without the area floor,
/// projection noise on that shared face reads as a real clash and every
/// adjacent room reports overlapping its neighbour.
#[test]
fn an_abutting_body_is_not_an_intersection() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        // Shares the x = 4 face exactly: zero plan area in common.
        .with_mesh(id("neighbour"), body(4.0, 8.0, 0.0, 4.0, 0.0, 3.0));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_space(id("neighbour"));
    assert!(
        service
            .measure_overlaps(&id("space"), &OverlapRequest::new())
            .expect("measurable")
            .is_empty(),
        "sharing a face is adjacency, not intersection"
    );
}

/// A space inside a larger body reports that IT is the contained one.
///
/// The direction matters to a reviewer: "this space sits inside another body"
/// is a different defect from "something is inside this space".
#[test]
fn a_space_inside_another_body_reports_subject_containment() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(2.0, 4.0, 2.0, 4.0, 0.0, 3.0))
        .with_mesh(id("shell"), body(0.0, 10.0, 0.0, 10.0, 0.0, 3.0));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    let overlaps = service
        .measure_overlaps(&id("space"), &OverlapRequest::new())
        .expect("measurable");
    assert_eq!(overlaps.len(), 1);
    assert_eq!(overlaps[0].containment(), Containment::SubjectInsideOther);
}

/// A slab on a different storey does not cap this space.
///
/// Being a slab is not enough: the element must sit at the cap plane. Without
/// that check a floor two storeys up is credited as this space's ceiling.
#[test]
fn a_slab_away_from_the_cap_plane_does_not_cover_it() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        // Same plan footprint, but 5 m above the space's ceiling.
        .with_mesh(id("slab-above"), body(0.0, 4.0, 0.0, 4.0, 8.0, 8.2));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_slab(id("slab-above"));
    let coverage = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measurable");
    assert!(
        coverage.elements().is_empty(),
        "a slab on another storey does not cap this space: {:?}",
        coverage.elements()
    );
    assert!(coverage.covered_area_square_metres() < 1e-12);
}

/// A slab overhanging the space covers only the part above it.
///
/// The clamp is what keeps coverage a fraction of THIS cap: an element
/// larger than the space must not report more coverage than the cap has area.
#[test]
fn an_overhanging_slab_covers_only_the_cap() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        // Four times the space's footprint, resting on its ceiling.
        .with_mesh(id("slab"), body(-4.0, 8.0, -4.0, 8.0, 3.0, 3.2));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_slab(id("slab"));
    let coverage = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measurable");
    assert!(
        (coverage.covered_ratio() - 1.0).abs() < 1e-9,
        "a fully covered cap is exactly full, got {}",
        coverage.covered_ratio()
    );
}

/// A space walled on one side reports the rest of its perimeter as gaps.
///
/// The measurement walks the real perimeter: unioning the triangle soup first
/// collapses the interior edge between the two triangles of the floor, which
/// would otherwise be reported as a phantom uncovered run.
#[test]
fn an_unwalled_boundary_is_reported_as_a_gap() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        // A wall along the whole south edge only.
        .with_mesh(id("wall"), body(-0.1, 4.1, -0.1, 0.1, 0.0, 3.0));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    let gaps = service
        .measure_boundary_gaps(&id("space"), &BoundaryRequest::new())
        .expect("measurable");

    let uncovered: f64 = gaps
        .iter()
        .map(axioval_engine::BoundaryGap::length_metres)
        .sum();
    assert!(
        uncovered > 0.0,
        "three unwalled sides must be reported as gaps"
    );
    assert!(
        uncovered < 16.0,
        "the walled side must not count as a gap, got {uncovered} of 16 m"
    );
}

/// A fully enclosed space has no boundary gaps.
#[test]
fn a_fully_walled_space_has_no_gaps() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        // A slab covering the whole footprint sits on every boundary point.
        .with_mesh(id("enclosure"), body(-0.5, 4.5, -0.5, 4.5, 0.0, 3.0));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    let gaps = service
        .measure_boundary_gaps(&id("space"), &BoundaryRequest::new())
        .expect("measurable");
    assert!(
        gaps.is_empty(),
        "an enclosed boundary has no gaps: {gaps:?}"
    );
}

/// A closed, outward-oriented box, as real exports produce: its bottom face
/// winds opposite to its top when seen from above.
fn closed_box(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> TriMesh {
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
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    )
}

/// A wall standing elsewhere in line with an open side of a space covers
/// none of it (#559), and one along part of it covers that part.
#[test]
fn a_distant_wall_in_line_with_a_boundary_leaves_its_gap() {
    let gaps = |walls: &[(&str, TriMesh)]| -> Vec<(f64, Vec<ObjectId>)> {
        let mut geometry =
            AxiolidGeometry::new().with_mesh(id("space"), closed_box(0.0, 4.0, 0.0, 4.0, 0.0, 3.0));
        for (name, mesh) in walls {
            geometry = geometry.with_mesh(id(name), mesh.clone());
        }
        AxiolidSpaceService::new(geometry, source())
            .with_space(id("space"))
            .measure_boundary_gaps(&id("space"), &BoundaryRequest::new())
            .expect("measurable")
            .iter()
            .map(|gap| (gap.length_metres(), gap.elements().to_vec()))
            .collect()
    };
    let west = ("west", closed_box(-0.2, 0.0, -0.2, 4.2, 0.0, 3.0));
    let north = ("north", closed_box(-0.2, 4.2, 4.0, 4.2, 0.0, 3.0));
    let east = ("east", closed_box(4.0, 4.2, -0.2, 4.2, 0.0, 3.0));
    let open = gaps(&[west.clone(), north.clone(), east.clone()]);
    assert_eq!(open.iter().map(|gap| gap.0).sum::<f64>(), 4.0, "{open:?}");
    // Its north face lies in the plane of the open south side, 50 m off.
    let distant = ("distant", closed_box(54.0, 58.0, -0.2, 0.0, 0.0, 3.0));
    assert_eq!(
        gaps(&[west.clone(), north.clone(), east.clone(), distant]),
        open
    );
    let south = ("south", closed_box(-0.2, 4.2, -0.2, 0.0, 0.0, 3.0));
    assert_eq!(gaps(&[west, north, east, south]), Vec::new());
}

/// Walls flush with a space's sides cover them however the building is
/// turned and wherever it stands.
#[test]
fn flush_walls_cover_a_turned_space() {
    for degrees in 0..90_u32 {
        let (sin, cos) = f64::from(degrees).to_radians().sin_cos();
        for origin in [0.0, 5.6e6] {
            let turned = |mesh: TriMesh| {
                TriMesh::new(
                    mesh.positions
                        .iter()
                        .map(|p| {
                            Point3::new(
                                origin + p.x * cos - p.y * sin,
                                origin + p.x * sin + p.y * cos,
                                p.z,
                            )
                        })
                        .collect(),
                    mesh.indices.clone(),
                )
            };
            let mut geometry = AxiolidGeometry::new().with_mesh(
                id("space"),
                turned(closed_box(0.0, 4.0, 0.0, 4.0, 0.0, 3.0)),
            );
            for (name, [x0, x1, y0, y1]) in [
                ("west", [-0.2, 0.0, -0.2, 4.2]),
                ("east", [4.0, 4.2, -0.2, 4.2]),
                ("south", [-0.2, 4.2, -0.2, 0.0]),
                ("north", [-0.2, 4.2, 4.0, 4.2]),
            ] {
                geometry =
                    geometry.with_mesh(id(name), turned(closed_box(x0, x1, y0, y1, 0.0, 3.0)));
            }
            let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
            let gaps = service
                .measure_boundary_gaps(&id("space"), &BoundaryRequest::new())
                .expect("measurable");
            assert!(gaps.is_empty(), "{degrees} {origin}: {gaps:?}");
        }
    }
}

/// Closed, outward-oriented bodies must be measured by their footprint too;
/// opposite cap windings cancelling would erase every space.
#[test]
fn closed_coincident_spaces_are_duplicates() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), closed_box(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("copy"), closed_box(0.0, 4.0, 0.0, 4.0, 0.0, 3.0));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_space(id("copy"));
    assert_eq!(
        service
            .measure_duplicates(&id("space"))
            .expect("measurable"),
        vec![id("copy")]
    );
}

/// The refusal for `aspect` naming `objects`.
fn blocked(aspect: SpaceAspect, objects: &[&str]) -> SpaceError {
    SpaceError::unmeasured(aspect, objects.iter().map(|local| id(local)).collect())
}

/// A declared slab that could not be measured would silently drop out of
/// every scan, so every measurement it could change refuses, naming it.
/// Without a bound it may be anywhere, so it refuses every space.
#[test]
fn an_unmeasured_declared_object_refuses_what_it_could_change() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 2.7))
        .with_mesh(id("far"), body(50.0, 54.0, 0.0, 4.0, 0.0, 2.7))
        .with_unmeasured(id("slab"), "unsupported representation");
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_space(id("far"))
        .with_slab(id("slab"));
    let top = CapRequest::new(Cap::Top);
    for space in ["space", "far"] {
        assert_eq!(
            service.measure_cap_coverage(&id(space), &top),
            Err(blocked(SpaceAspect::CapCoverage(Cap::Top), &["slab"]))
        );
        assert_eq!(
            service.measure_overlaps(&id(space), &OverlapRequest::new()),
            Err(blocked(SpaceAspect::Overlaps, &["slab"]))
        );
        assert_eq!(
            service.measure_boundary_gaps(&id(space), &BoundaryRequest::new()),
            Err(blocked(SpaceAspect::BoundaryGaps, &["slab"]))
        );
        // Only another space can duplicate a space, and the clear height
        // is the space's own: an unmeasured slab changes neither.
        assert!(service.measure_duplicates(&id(space)).is_ok());
        assert!(service.measure_clear_height(&id(space)).is_ok());
    }
    let refusal = service
        .measure_overlaps(&id("space"), &OverlapRequest::new())
        .expect_err("refused");
    assert!(refusal.to_string().contains("cad:model/slab"), "{refusal}");
    // Storey residuals scan every storey member, so they stay refused.
    assert_eq!(
        service.measure_unallocated_regions(),
        Err(blocked(SpaceAspect::UnallocatedRegions, &["slab"]))
    );
    // The slab is still a declared slab: the counts read no body.
    assert_eq!(service.measure_support_counts().map(|c| c.slabs()), Ok(1));
    // An unmeasured object with no role or storey does not concern spaces.
    let unrelated = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 2.7))
        .with_unmeasured(id("railing"), "unsupported representation");
    let service = AxiolidSpaceService::new(unrelated, source()).with_space(id("space"));
    assert!(
        service
            .measure_overlaps(&id("space"), &OverlapRequest::new())
            .is_ok()
    );
}

/// An unmeasured slab whose declared bound lies on another storey refuses
/// only the spaces it can reach: the space below it, whose ceiling it may
/// cap and whose volume it may enter. A space on the storey below that one
/// is measured.
#[test]
fn an_unmeasured_object_with_a_bound_refuses_only_the_spaces_it_reaches() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("ground"), body(0.0, 4.0, 0.0, 4.0, 0.0, 2.7))
        .with_mesh(id("ground-slab"), body(0.0, 4.0, 0.0, 4.0, 2.7, 3.0))
        .with_mesh(id("upper"), body(0.0, 4.0, 0.0, 4.0, 3.0, 5.7))
        .with_unmeasured(id("roof-slab"), "unsupported representation")
        .with_unmeasured_bound(id("roof-slab"), [0.0, 0.0, 5.7], [4.0, 4.0, 6.0]);
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("ground"))
        .with_space(id("upper"))
        .with_slab(id("ground-slab"))
        .with_slab(id("roof-slab"))
        .with_storey(id("ground"), id("level-0"))
        .with_storey(id("ground-slab"), id("level-0"))
        .with_storey(id("upper"), id("level-1"))
        .with_storey(id("roof-slab"), id("level-1"));
    let top = CapRequest::new(Cap::Top);

    // The ground floor space lies 2.7 m below the bound: measured.
    let covered = service
        .measure_cap_coverage(&id("ground"), &top)
        .expect("the unmeasured slab cannot reach the ground floor");
    assert_eq!(covered.elements(), &[id("ground-slab")]);
    assert!(
        service
            .measure_overlaps(&id("ground"), &OverlapRequest::new())
            .is_ok()
    );
    // The upper space's ceiling meets the bound: refused, naming the slab.
    assert_eq!(
        service.measure_cap_coverage(&id("upper"), &top),
        Err(blocked(SpaceAspect::CapCoverage(Cap::Top), &["roof-slab"]))
    );
    assert_eq!(
        service.measure_overlaps(&id("upper"), &OverlapRequest::new()),
        Err(blocked(SpaceAspect::Overlaps, &["roof-slab"]))
    );
    // Its floor is the measured slab below, which the bound cannot reach.
    assert!(
        service
            .measure_cap_coverage(&id("upper"), &CapRequest::new(Cap::Bottom))
            .is_ok()
    );
    // Boundary coverage is judged in plan, where the bound covers both.
    for space in ["ground", "upper"] {
        assert_eq!(
            service.measure_boundary_gaps(&id(space), &BoundaryRequest::new()),
            Err(blocked(SpaceAspect::BoundaryGaps, &["roof-slab"]))
        );
    }
}

/// Two spaces side by side on one storey: an unmeasured wall bounded far
/// from one of them refuses only the other, even in plan.
#[test]
fn a_bound_far_away_in_plan_leaves_the_space_measured() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("near"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("far"), body(20.0, 24.0, 0.0, 4.0, 0.0, 3.0))
        .with_unmeasured(id("wall"), "unsupported representation")
        .with_unmeasured_bound(id("wall"), [4.0, 0.0, 0.0], [4.2, 4.0, 3.0])
        .with_unmeasured(id("pillar"), "unsupported representation");
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("near"))
        .with_space(id("far"))
        .with_storey(id("near"), id("level"))
        .with_storey(id("far"), id("level"))
        .with_storey(id("wall"), id("level"));
    let gaps = |space: &str| service.measure_boundary_gaps(&id(space), &BoundaryRequest::new());
    assert!(gaps("far").is_ok());
    assert_eq!(
        gaps("near"),
        Err(blocked(SpaceAspect::BoundaryGaps, &["wall"]))
    );

    // A second unmeasured object without a bound refuses both, and the
    // refusal of the near space names both.
    let service = service.with_storey(id("pillar"), id("level"));
    let gaps = |space: &str| service.measure_boundary_gaps(&id(space), &BoundaryRequest::new());
    assert_eq!(
        gaps("far"),
        Err(blocked(SpaceAspect::BoundaryGaps, &["pillar"]))
    );
    assert_eq!(
        gaps("near"),
        Err(blocked(SpaceAspect::BoundaryGaps, &["pillar", "wall"]))
    );
}

/// A whole whose parts could not be composed is bounded by them: the
/// measured parts' boxes and the unmeasured parts' bounds, a bodiless part
/// adding nothing. One unbounded part leaves the whole unbounded. Bounded,
/// it refuses only the space it reaches.
#[test]
fn a_whole_is_bounded_by_its_parts() {
    let base = || {
        AxiolidGeometry::new()
            .with_mesh(id("near"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
            .with_mesh(id("far"), body(20.0, 24.0, 0.0, 4.0, 0.0, 3.0))
            .with_mesh(id("layer"), body(0.0, 4.0, 0.0, 4.0, 3.0, 3.1))
            .with_unmeasured(id("finish"), "unsupported representation")
            .with_no_body(id("opening"))
    };
    let parts = [id("layer"), id("finish"), id("opening")];
    assert_eq!(base().parts_bound(&parts), None, "an unbounded part");
    let geometry = base().with_unmeasured_bound(id("finish"), [0.0, 0.0, 3.1], [4.0, 4.5, 3.2]);
    let bound = geometry.parts_bound(&parts).expect("every part is bounded");
    assert_eq!(bound, ([0.0, 0.0, 3.0], [4.0, 4.5, 3.2]));
    assert_eq!(geometry.parts_bound(&[id("unknown")]), None);

    let geometry = geometry
        .with_unmeasured(id("roof"), "a part is unmeasured")
        .with_unmeasured_bound(id("roof"), bound.0, bound.1);
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("near"))
        .with_space(id("far"))
        .with_roof(id("roof"));
    let top = CapRequest::new(Cap::Top);
    assert!(service.measure_cap_coverage(&id("far"), &top).is_ok());
    assert_eq!(
        service.measure_cap_coverage(&id("near"), &top),
        Err(blocked(SpaceAspect::CapCoverage(Cap::Top), &["roof"]))
    );
}

/// A bound that cannot hold a body (not finite, or inverted) is no bound:
/// the object may be anywhere.
#[test]
fn an_invalid_bound_places_nothing() {
    for (min, max) in [
        ([10.0, 10.0, 10.0], [f64::NAN, 11.0, 11.0]),
        ([11.0, 10.0, 10.0], [10.0, 11.0, 11.0]),
    ] {
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
            .with_unmeasured(id("slab"), "unsupported representation")
            .with_unmeasured_bound(id("slab"), min, max);
        let service = AxiolidSpaceService::new(geometry, source())
            .with_space(id("space"))
            .with_slab(id("slab"));
        assert_eq!(
            service.measure_overlaps(&id("space"), &OverlapRequest::new()),
            Err(blocked(SpaceAspect::Overlaps, &["slab"]))
        );
    }
}

/// A space whose own body could not be measured refuses every aspect by
/// its own name.
#[test]
fn an_unmeasured_space_names_itself() {
    let geometry =
        AxiolidGeometry::new().with_unmeasured(id("space"), "unsupported representation");
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    assert_eq!(
        service.measure_clear_height(&id("space")),
        Err(blocked(SpaceAspect::ClearHeight, &["space"]))
    );
    assert_eq!(
        service.measure_duplicates(&id("space")),
        Err(blocked(SpaceAspect::Duplicates, &["space"]))
    );
}

/// A request naming its cap elements replaces the host's declared slabs and
/// roofs: an undeclared element the rule selects covers the cap, and a
/// declared slab the rule leaves out does not.
#[test]
fn a_request_naming_cap_elements_replaces_the_declared_ones() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        // A covering the host did not declare, over the west half.
        .with_mesh(id("ceiling"), body(0.0, 2.0, 0.0, 4.0, 3.0, 3.1))
        // A declared slab over the east half.
        .with_mesh(id("slab"), body(2.0, 4.0, 0.0, 4.0, 3.0, 3.2));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_slab(id("slab"));

    let declared = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measurable");
    assert_eq!(declared.elements(), &[id("slab")]);

    let chosen = service
        .measure_cap_coverage(
            &id("space"),
            &CapRequest::new(Cap::Top).with_elements(vec![id("ceiling")]),
        )
        .expect("measurable");
    assert_eq!(chosen.elements(), &[id("ceiling")]);
    assert!((chosen.covered_ratio() - 0.5).abs() < 1e-6);

    // An empty choice covers nothing, even where slabs are declared.
    let none = service
        .measure_cap_coverage(
            &id("space"),
            &CapRequest::new(Cap::Top).with_elements(Vec::new()),
        )
        .expect("measurable");
    assert!(none.elements().is_empty());
}

/// A requested cap element that could not be measured may be the one that
/// covers the cap, so the coverage refuses rather than under-report.
#[test]
fn an_unmeasured_requested_cap_element_makes_the_cap_unavailable() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_unmeasured(id("ceiling"), "unsupported representation");
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    assert_eq!(
        service.measure_cap_coverage(
            &id("space"),
            &CapRequest::new(Cap::Top).with_elements(vec![id("ceiling")]),
        ),
        Err(blocked(SpaceAspect::CapCoverage(Cap::Top), &["ceiling"]))
    );
    // Not requested, it concerns no space measurement.
    assert!(
        service
            .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
            .is_ok()
    );
}

/// Each connected region of floor no space covers is its own entry: two
/// 0.5 m² shafts and a 20 m² hole on one storey are three regions, each
/// naming the bodies around it.
#[test]
fn each_unallocated_region_is_measured_apart() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("floor"), body(0.0, 10.0, 0.0, 10.0, 0.0, 0.2))
        // Leaves a 0.5 m x 1 m shaft at its east end.
        .with_mesh(id("a"), body(0.0, 9.5, 0.0, 1.0, 0.2, 3.0))
        .with_mesh(id("b"), body(0.0, 10.0, 1.0, 2.0, 0.2, 3.0))
        // Leaves a second shaft.
        .with_mesh(id("c"), body(0.0, 9.5, 2.0, 3.0, 0.2, 3.0))
        .with_mesh(id("d"), body(0.0, 10.0, 3.0, 6.0, 0.2, 3.0))
        // Leaves a 5 m x 4 m hole.
        .with_mesh(id("e"), body(0.0, 5.0, 6.0, 10.0, 0.2, 3.0));
    let mut service = AxiolidSpaceService::new(geometry, source())
        .with_slab(id("floor"))
        .with_storey(id("floor"), id("level-0"));
    for space in ["a", "b", "c", "d", "e"] {
        service = service
            .with_space(id(space))
            .with_storey(id(space), id("level-0"));
    }
    let mut regions = service.measure_unallocated_regions().expect("measurable");
    regions.sort_by(|x, y| x.area_square_metres().total_cmp(&y.area_square_metres()));
    let areas: Vec<f64> = regions
        .iter()
        .map(axioval_engine::UnallocatedRegion::area_square_metres)
        .collect();
    assert_eq!(areas.len(), 3, "{areas:?}");
    for (area, expected) in areas.iter().zip([0.5, 0.5, 20.0]) {
        assert!((area - expected).abs() < 1e-6, "{areas:?}");
    }
    assert!(
        regions
            .iter()
            .all(|region| region.storey() == &id("level-0"))
    );
    let hole = &regions[2];
    assert_eq!(hole.elements(), &[id("d"), id("e"), id("floor")]);
}

/// A boundary request naming its elements replaces the default: a space
/// bounded only by furniture is covered by default, uncovered when only
/// walls bound it, and covered again once furniture is selected.
#[test]
fn a_boundary_request_chooses_the_bounding_elements() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("furniture"), body(-0.5, 4.5, -0.5, 4.5, 0.0, 1.0))
        .with_mesh(id("wall"), body(20.0, 24.0, 0.0, 0.2, 0.0, 3.0));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    let uncovered = |request: &BoundaryRequest| -> f64 {
        service
            .measure_boundary_gaps(&id("space"), request)
            .expect("measurable")
            .iter()
            .map(axioval_engine::BoundaryGap::length_metres)
            .sum()
    };
    assert!(uncovered(&BoundaryRequest::new()) < 1e-9);
    let walls = BoundaryRequest::new().with_elements(vec![id("wall")]);
    assert!((uncovered(&walls) - 16.0).abs() < 1e-6);
    let furniture = BoundaryRequest::new().with_elements(vec![id("wall"), id("furniture")]);
    assert!(uncovered(&furniture) < 1e-9);
}

/// An overlap request naming its elements measures only those.
#[test]
fn an_overlap_request_chooses_the_intersecting_elements() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("column"), body(1.0, 2.0, 1.0, 2.0, 0.0, 3.0))
        .with_mesh(id("duct"), body(3.0, 6.0, 0.0, 4.0, 2.0, 2.5));
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    let others = |request: &OverlapRequest| -> Vec<ObjectId> {
        service
            .measure_overlaps(&id("space"), request)
            .expect("measurable")
            .iter()
            .map(|overlap| overlap.other().clone())
            .collect()
    };
    assert_eq!(
        others(&OverlapRequest::new()),
        vec![id("column"), id("duct")]
    );
    assert_eq!(
        others(&OverlapRequest::new().with_elements(vec![id("duct")])),
        vec![id("duct")]
    );
}

/// A requested element that could not be measured may be the one covering
/// or intersecting, so the measurement refuses.
#[test]
fn an_unmeasured_requested_element_makes_boundary_and_overlaps_unavailable() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_unmeasured(id("wall"), "unsupported representation");
    let service = AxiolidSpaceService::new(geometry, source()).with_space(id("space"));
    assert_eq!(
        service.measure_boundary_gaps(
            &id("space"),
            &BoundaryRequest::new().with_elements(vec![id("wall")])
        ),
        Err(blocked(SpaceAspect::BoundaryGaps, &["wall"]))
    );
    assert_eq!(
        service.measure_overlaps(
            &id("space"),
            &OverlapRequest::new().with_elements(vec![id("wall")])
        ),
        Err(blocked(SpaceAspect::Overlaps, &["wall"]))
    );
}

/// Two rooms meeting at one corner leave floor whose two pieces touch at
/// that corner (axiolid/kernel#253, #262): it is measured, never refused.
#[test]
fn unallocated_floor_pinched_at_a_corner_is_measured() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("floor"), body(0.0, 10.0, 0.0, 10.0, 0.0, 0.2))
        .with_mesh(id("a"), body(0.0, 5.0, 0.0, 5.0, 0.2, 3.0))
        .with_mesh(id("b"), body(5.0, 10.0, 5.0, 10.0, 0.2, 3.0));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_slab(id("floor"))
        .with_storey(id("floor"), id("level-0"))
        .with_space(id("a"))
        .with_storey(id("a"), id("level-0"))
        .with_space(id("b"))
        .with_storey(id("b"), id("level-0"));
    let regions = service.measure_unallocated_regions().expect("measurable");
    let areas: Vec<f64> = regions
        .iter()
        .map(axioval_engine::UnallocatedRegion::area_square_metres)
        .collect();
    // The two pieces are two regions: a point joins nothing.
    assert_eq!(areas.len(), 2, "{areas:?}");
    assert!(
        areas.iter().all(|area| (area - 25.0).abs() < 1e-6),
        "{areas:?}"
    );
}

/// A closed room whose front and back faces lean by `lean` metres over its
/// height: their triangles cast slivers in plan, two corners `lean` apart, as
/// the near-vertical faces of a modelled room do after rounding, one of them
/// at the edge of its footprint whichever half of the faces covers it (#573).
/// The plan overlay refuses a ring with two corners within its tolerance
/// (`RepeatedVertex`).
fn leaning_room(lean: f64) -> TriMesh {
    let mut mesh = closed_box(0.0, 4.0, 0.0, 4.0, 0.0, 3.0);
    for top in 4..8 {
        mesh.positions[top].y += lean;
    }
    mesh
}

/// The slivers of a leaning face are left out of the overlay and their
/// area bounds what they could add: every aspect resting on plan area is
/// measured, far from any decision they could tip (#217).
#[test]
fn a_space_casting_slivers_in_plan_is_measured() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), leaning_room(1e-10))
        .with_mesh(id("copy"), closed_box(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("wall"), closed_box(3.0, 6.0, 0.0, 4.0, 1.0, 3.0))
        .with_mesh(id("slab"), closed_box(0.0, 2.0, 0.0, 4.0, 3.0, 3.2));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_space(id("copy"))
        .with_slab(id("slab"));
    assert_eq!(
        service.measure_duplicates(&id("space")).expect("measured"),
        vec![id("copy")]
    );
    let overlaps = service
        .measure_overlaps(
            &id("space"),
            &OverlapRequest::new().with_elements(vec![id("wall")]),
        )
        .expect("measured");
    assert_eq!(overlaps.len(), 1);
    assert_eq!(overlaps[0].containment(), Containment::Partial);
    assert!((overlaps[0].area_square_metres() - 4.0).abs() < 1e-6);
    assert!(overlaps[0].depth().expect("measured").deeper());
    let coverage = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measured");
    assert!((coverage.covered_ratio() - 0.5).abs() < 1e-6);
    assert!((coverage.whole_area_square_metres() - 16.0).abs() < 1e-6);
    assert_eq!(coverage.elements(), &[id("slab")]);
}

/// Two coincident spaces whose plan the overlay refuses unfiltered are
/// duplicates: a refused plan area is never read as zero, which would
/// pass the pair as "not mutually contained" (#217).
#[test]
fn coincident_spaces_casting_slivers_are_duplicates() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), leaning_room(1e-10))
        .with_mesh(id("copy"), leaning_room(1e-10));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_space(id("copy"));
    assert_eq!(
        service.measure_duplicates(&id("space")).expect("measured"),
        vec![id("copy")]
    );
    assert_eq!(
        service.measure_duplicates(&id("copy")).expect("measured"),
        vec![id("space")]
    );
}

/// A body abutting the leaning face shares at most the slivers' area,
/// dust that can never be an intersection: it is left out, not refused,
/// and a slab abutting the space there neither covers its cap nor is cited.
#[test]
fn a_body_abutting_a_sliver_face_shares_nothing() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), leaning_room(9e-10))
        .with_mesh(id("wall"), closed_box(0.0, 4.0, -1.0, 0.0, 0.0, 3.0))
        .with_mesh(id("slab"), closed_box(0.0, 4.0, -2.0, 0.0, 3.0, 3.2));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_slab(id("slab"));
    let overlaps = service
        .measure_overlaps(
            &id("space"),
            &OverlapRequest::new().with_elements(vec![id("wall")]),
        )
        .expect("measured");
    assert!(overlaps.is_empty(), "{overlaps:?}");
    let coverage = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measured");
    assert!(
        coverage.covered_ratio() < 1e-6,
        "{}",
        coverage.covered_ratio()
    );
    assert!(coverage.elements().is_empty());
}

/// Two plan triangles sharing an edge some 10⁶ m from the origin, as a
/// fan of a round corner's chords lies in a georeferenced model, at two
/// heights; the first is thin and wound clockwise. A shoelace sum over
/// the coordinates rounds its area (about 7.7e-5 m²) to the wrong sign
/// there, which left it clockwise in the plan soup and made the overlay
/// refuse the footprint as self-intersecting.
fn far_fan(z0: f64, z1: f64) -> TriMesh {
    let corners = [
        (600_026.029_859_079, 5_599_990.725_323_705),
        (600_026.142_665_062_9, 5_599_990.741_066_861),
        (600_026.086_448_961, 5_599_990.731_856_141),
        (600_026.253_470_314_9, 5_599_990.767_434_134),
    ];
    let mut positions = Vec::new();
    for z in [z0, z1] {
        positions.extend(corners.iter().map(|&(x, y)| Point3::new(x, y, z)));
    }
    TriMesh::new(positions, vec![0, 1, 2, 0, 1, 3, 4, 5, 6, 4, 5, 7])
}

/// A space whose plan holds a thin triangle far from the origin is
/// measured: its footprint keeps every triangle's winding.
#[test]
fn a_thin_triangle_far_from_the_origin_keeps_its_winding() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), far_fan(0.0, 3.0))
        .with_mesh(id("copy"), far_fan(0.0, 3.0))
        .with_mesh(id("slab"), far_fan(3.0, 3.2));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_space(id("copy"))
        .with_slab(id("slab"));
    assert_eq!(
        service.measure_duplicates(&id("space")).expect("measured"),
        vec![id("copy")]
    );
    let coverage = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measured");
    assert!(
        (coverage.covered_ratio() - 1.0).abs() < 1e-6,
        "{}",
        coverage.covered_ratio()
    );
}

/// A prism over a 1e-4 m² triangle at georeferenced coordinates. The
/// overlay refused its plan (`ZeroArea`) while it took a ring's area from a
/// shoelace over the coordinates, which rounds this one to zero; since
/// axiolid-overlay 0.3.11 it decides it relative to a vertex
/// (axiolid/kernel#274).
fn far_sliver(z0: f64, z1: f64) -> TriMesh {
    let corners = [
        (600_000.0, 5_600_000.0),
        (600_000.02, 5_600_000.0),
        (600_000.0, 5_600_000.01),
    ];
    let mut positions = Vec::new();
    for z in [z0, z1] {
        positions.extend(corners.iter().map(|&(x, y)| Point3::new(x, y, z)));
    }
    TriMesh::new(positions, vec![0, 1, 2, 3, 4, 5])
}

/// A space is measured against the bodies that can reach it in plan only:
/// a space, wall or slab elsewhere at its height neither duplicates,
/// overlaps nor caps it, and a footprint the overlay refused there could
/// not refuse it. The far sliver itself, refused until the overlay decided
/// orientation and `ZeroArea` relative to a vertex (axiolid/kernel#274),
/// is measured: its cap is the far slab.
#[test]
fn a_footprint_elsewhere_leaves_the_space_measured() {
    let space = closed_box(0.0, 4.0, 0.0, 4.0, 0.0, 3.0);
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), space.clone())
        .with_mesh(id("copy"), space)
        .with_mesh(id("far space"), far_sliver(0.0, 3.0))
        .with_mesh(id("far slab"), far_sliver(3.0, 3.2))
        .with_mesh(id("slab"), closed_box(0.0, 4.0, 0.0, 4.0, 3.0, 3.2));
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .with_space(id("copy"))
        .with_space(id("far space"))
        .with_slab(id("far slab"))
        .with_slab(id("slab"));
    assert_eq!(
        service.measure_duplicates(&id("space")).expect("measured"),
        vec![id("copy")]
    );
    let overlaps = service
        .measure_overlaps(&id("space"), &OverlapRequest::new())
        .expect("measured");
    let others: Vec<_> = overlaps
        .iter()
        .map(|overlap| overlap.other().clone())
        .collect();
    assert_eq!(others, vec![id("copy")], "{overlaps:?}");
    let coverage = service
        .measure_cap_coverage(&id("space"), &CapRequest::new(Cap::Top))
        .expect("measured");
    assert_eq!(coverage.elements(), &[id("slab")]);
    let far_cap = service
        .measure_cap_coverage(&id("far space"), &CapRequest::new(Cap::Top))
        .expect("measured");
    assert_eq!(far_cap.elements(), &[id("far slab")]);
    assert!((far_cap.covered_ratio() - 1.0).abs() < 1e-6, "{far_cap:?}");
}

/// The site of a georeferenced model: about 600 km east and 5600 km north
/// of the origin, turned 2.3 degrees from grid north.
fn georeferenced(x: f64, y: f64) -> (f64, f64) {
    let (sin, cos) = 2.3_f64.to_radians().sin_cos();
    (
        600_000.0 + x * cos - y * sin,
        5_600_000.0 + x * sin + y * cos,
    )
}

/// A closed, outward-wound upright prism over the convex plan `ring`
/// (counter-clockwise, local coordinates), placed at the georeferenced
/// site, its caps fanned from the first corner as a tessellated round
/// body's are: thin chord triangles along each arc.
fn far_prism(ring: &[Xy], z0: f64, z1: f64) -> TriMesh {
    let n = u32::try_from(ring.len()).unwrap();
    let mut positions = Vec::new();
    for z in [z0, z1] {
        for &(x, y) in ring {
            let (x, y) = georeferenced(x, y);
            positions.push(Point3::new(x, y, z));
        }
    }
    let mut indices = Vec::new();
    for i in 1..n - 1 {
        indices.extend([0, i + 1, i]);
        indices.extend([n, n + i, n + i + 1]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        indices.extend([i, j, n + j, i, n + j, n + i]);
    }
    TriMesh::new(positions, indices)
}

/// A rectangle `x0..x1` by `y0..y1` with its corners rounded to `radius`,
/// each quarter turn tessellated by `steps` chords, counter-clockwise.
fn rounded_ring(x0: f64, x1: f64, y0: f64, y1: f64, radius: f64, steps: u32) -> Vec<Xy> {
    let centres = [
        (x1 - radius, y0 + radius),
        (x1 - radius, y1 - radius),
        (x0 + radius, y1 - radius),
        (x0 + radius, y0 + radius),
    ];
    let mut ring = Vec::new();
    for (quarter, (cx, cy)) in centres.into_iter().enumerate() {
        let start = (f64::from(u32::try_from(quarter).unwrap()) - 1.0) * FRAC_PI_2;
        for step in 0..=steps {
            let angle = start + FRAC_PI_2 * f64::from(step) / f64::from(steps);
            ring.push((cx + radius * angle.cos(), cy + radius * angle.sin()));
        }
    }
    ring
}

/// engine#304: a room at georeferenced coordinates beside a round-cornered
/// stair hall of the same height, tessellated with thin chord triangles,
/// under one slab. Every space measurement of both is decided: neither
/// duplicates nor overlaps the other, and the slab caps each whole. A
/// shoelace over the coordinates (some 10¹² m² a term there) wound the
/// hall's thin triangles either way, and the overlay refused its footprint
/// (`SelfIntersection`, then `ZeroArea`), which refused the room too.
#[test]
fn spaces_far_from_the_origin_beside_a_curved_one_are_measured() {
    let room = far_prism(&[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)], 0.0, 3.0);
    let hall = far_prism(&rounded_ring(4.0, 8.0, 0.0, 4.0, 1.5, 64), 0.0, 3.0);
    let slab = far_prism(&[(0.0, 0.0), (8.0, 0.0), (8.0, 4.0), (0.0, 4.0)], 3.0, 3.2);
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("room"), room)
        .with_mesh(id("hall"), hall)
        .with_mesh(id("slab"), slab);
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("room"))
        .with_space(id("hall"))
        .with_slab(id("slab"));
    for space in ["room", "hall"] {
        assert_eq!(
            service.measure_duplicates(&id(space)).expect(space),
            Vec::<ObjectId>::new(),
            "{space}"
        );
        let overlaps = service
            .measure_overlaps(&id(space), &OverlapRequest::new())
            .expect(space);
        assert!(
            overlaps
                .iter()
                .all(|overlap| overlap.area_square_metres() < 1e-6),
            "{space}: {overlaps:?}"
        );
        let coverage = service
            .measure_cap_coverage(&id(space), &CapRequest::new(Cap::Top))
            .expect(space);
        assert_eq!(coverage.elements(), &[id("slab")], "{space}");
        assert!(
            (coverage.covered_ratio() - 1.0).abs() < 1e-6,
            "{space}: {}",
            coverage.covered_ratio()
        );
    }
}

// Space measurements next to tessellated bodies, bracketed by their chord
// deviation (#305).

/// A plan point.
type Xy = (f64, f64);

/// Closed, outward-wound upright prisms over plan quads (counter-clockwise
/// corners), as one mesh of separate shells.
fn quad_prisms(quads: &[[Xy; 4]], z0: f64, z1: f64) -> TriMesh {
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

fn quad(x0: f64, x1: f64, y0: f64, y1: f64) -> [Xy; 4] {
    [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// Sides of the polygon a full circle is tessellated with.
const SIDES: u32 = 16;

fn sagitta(radius: f64) -> f64 {
    radius * (1.0 - (std::f64::consts::PI / f64::from(SIDES)).cos())
}

/// A point at `k` sixteenths of a turn and `radius` from `centre`.
fn on_circle(centre: Xy, radius: f64, k: u32) -> Xy {
    let angle = 2.0 * std::f64::consts::PI * f64::from(k) / f64::from(SIDES);
    let (s, c) = angle.sin_cos();
    (centre.0 + radius * c, centre.1 + radius * s)
}

/// A unit cell centred on `centre` less a round hole of `radius`, as quads
/// from the hole's polygon out along its rays to the cell's sides.
fn holed_cell(centre: Xy, radius: f64) -> Vec<[Xy; 4]> {
    let at = |k: u32| {
        let angle = 2.0 * std::f64::consts::PI * f64::from(k) / f64::from(SIDES);
        let (s, c) = angle.sin_cos();
        let reach = 0.5 / c.abs().max(s.abs());
        (
            on_circle(centre, radius, k),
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

/// The room of #302 and #305: a 12 x 8 slab with a round hole of radius
/// 0.3 m under space `a`, walls, a ceiling slab and spaces `a` and `b`. The
/// floor slab is tessellated; `certified` registers the extent its
/// construction gives, as a host with its exact boundary does.
fn holed_room(certified: bool) -> AxiolidSpaceService {
    let mut slab = vec![
        quad(0.0, 12.0, 1.5, 8.0),
        quad(0.0, 12.0, 0.0, 0.5),
        quad(0.0, 0.5, 0.5, 1.5),
        quad(1.5, 12.0, 0.5, 1.5),
    ];
    slab.extend(holed_cell((1.0, 1.0), 0.3));
    let walls = [
        quad(0.0, 12.0, 0.0, 0.2),
        quad(0.0, 12.0, 7.8, 8.0),
        quad(0.0, 0.2, 0.2, 7.8),
        quad(11.8, 12.0, 0.2, 7.8),
        quad(5.9, 6.1, 0.2, 7.8),
    ];
    let mut geometry = AxiolidGeometry::new()
        .with_tessellated_mesh(id("slab"), quad_prisms(&slab, -0.25, 0.0), sagitta(0.3))
        .with_mesh(id("walls"), quad_prisms(&walls, 0.0, 2.8))
        .with_mesh(
            id("ceiling"),
            quad_prisms(&[quad(0.0, 12.0, 0.0, 8.0)], 2.8, 3.05),
        )
        .with_mesh(id("a"), quad_prisms(&[quad(0.2, 5.9, 0.2, 7.8)], 0.0, 2.8))
        .with_mesh(id("b"), quad_prisms(&[quad(6.1, 11.8, 0.2, 7.8)], 0.0, 2.8));
    if certified {
        let extent = ([0.0, 0.0, -0.25], [12.0, 8.0, 0.0]);
        geometry = geometry.with_extent_bounds(id("slab"), extent, Some(extent));
    }
    AxiolidSpaceService::new(geometry, source())
        .with_space(id("a"))
        .with_space(id("b"))
        .with_slab(id("slab"))
        .with_slab(id("ceiling"))
}

/// Every aspect of both spaces over the slab with a round hole is decided:
/// the slab's certified extent ends at the floor, so it overlaps neither in
/// height and sits at the bottom cap, and the hole's chords move the
/// covered area by a band far below any grade. Space `a`, over the hole,
/// is 99.4 % covered whatever the true hole's outline.
#[test]
fn a_slab_with_a_round_hole_leaves_every_aspect_decided() {
    let service = holed_room(true);
    for space in ["a", "b"] {
        let space = id(space);
        assert!(service.measure_duplicates(&space).unwrap().is_empty());
        let height = service.measure_clear_height(&space).unwrap();
        assert_eq!(height.bounds_metres(), (2.8, 2.8));
        assert!(
            service
                .measure_overlaps(&space, &OverlapRequest::new())
                .unwrap()
                .is_empty()
        );
        assert!(
            service
                .measure_boundary_gaps(&space, &BoundaryRequest::new())
                .unwrap()
                .is_empty()
        );
        let top = service
            .measure_cap_coverage(&space, &CapRequest::new(Cap::Top))
            .unwrap();
        assert!((top.covered_ratio() - 1.0).abs() < 1e-9);
    }
    let bottom = service
        .measure_cap_coverage(&id("a"), &CapRequest::new(Cap::Bottom))
        .unwrap();
    let (lower, upper) = bottom.covered_ratio_bounds();
    assert!(
        lower > 0.99 && upper < 0.997 && lower < upper,
        "{lower} {upper}"
    );
    assert_eq!(bottom.elements(), &[id("slab")]);
    let bottom = service
        .measure_cap_coverage(&id("b"), &CapRequest::new(Cap::Bottom))
        .unwrap();
    let (lower, upper) = bottom.covered_ratio_bounds();
    assert!(lower > 0.999 && upper <= 1.0, "{lower} {upper}");
}

/// Without a certified extent the slab's top may rise its deviation into
/// the spaces or sink as far below their floor: an overlap with it is
/// refused, and its bottom cap coverage spans none to nearly all.
#[test]
fn a_slab_that_may_rise_into_the_space_is_refused_where_it_could_tip() {
    let service = holed_room(false);
    assert_eq!(
        service.measure_overlaps(&id("a"), &OverlapRequest::new()),
        Err(SpaceError::Approximate("whether cad:model/a and cad:model/slab overlap or only touch is open: cad:model/slab is known within 5.76 mm".into()))
    );
    let bottom = service
        .measure_cap_coverage(&id("a"), &CapRequest::new(Cap::Bottom))
        .unwrap();
    let (lower, upper) = bottom.covered_ratio_bounds();
    assert!(lower == 0.0 && upper > 0.99, "{lower} {upper}");
    // What the slab cannot reach is still decided.
    assert!(service.measure_duplicates(&id("a")).unwrap().is_empty());
}

/// A rectangle `x0..x1` by `y0..y1` with corners rounded by `radius`, as
/// quads: a cross and a fan in each corner.
fn rounded(x0: f64, x1: f64, y0: f64, y1: f64, radius: f64) -> Vec<[Xy; 4]> {
    let r = radius;
    let mut quads = vec![
        quad(x0 + r, x1 - r, y0, y1),
        quad(x0, x0 + r, y0 + r, y1 - r),
        quad(x1 - r, x1, y0 + r, y1 - r),
    ];
    // Corners anticlockwise from the east one, each a quarter turn.
    let corners = [
        (x1 - r, y1 - r),
        (x0 + r, y1 - r),
        (x0 + r, y0 + r),
        (x1 - r, y0 + r),
    ];
    for (index, centre) in corners.into_iter().enumerate() {
        let first = u32::try_from(index).unwrap() * SIDES / 4;
        for k in (first..first + SIDES / 4).step_by(2) {
            quads.push([
                centre,
                on_circle(centre, r, k),
                on_circle(centre, r, k + 1),
                on_circle(centre, r, k + 2),
            ]);
        }
    }
    quads
}

/// A round-cornered hall (tessellated) beside a room, `gap` apart, both
/// floor to ceiling on one storey; `twin` adds a second hall over the
/// first's body.
fn hall_beside_room(gap: f64, twin: bool) -> AxiolidSpaceService {
    let hall = || quad_prisms(&rounded(0.0, 4.0, 0.0, 3.0, 0.5), 0.0, 2.8);
    let deviation = sagitta(0.5);
    let mut geometry = AxiolidGeometry::new()
        .with_tessellated_mesh(id("hall"), hall(), deviation)
        .with_mesh(
            id("room"),
            quad_prisms(&[quad(4.0 + gap, 8.0, 0.0, 3.0)], 0.0, 2.8),
        );
    if twin {
        geometry = geometry.with_tessellated_mesh(id("twin"), hall(), deviation);
    }
    let service = AxiolidSpaceService::new(geometry, source())
        .with_space(id("hall"))
        .with_space(id("room"));
    if twin {
        service.with_space(id("twin"))
    } else {
        service
    }
}

/// Duplicates and overlaps next to a round-cornered hall a wall's width
/// away are decided both ways round, and the hall's clear height is the
/// interval its deviation leaves.
#[test]
fn a_round_cornered_space_beside_a_room_is_decided() {
    let service = hall_beside_room(0.2, false);
    for space in ["hall", "room"] {
        assert!(service.measure_duplicates(&id(space)).unwrap().is_empty());
        assert!(
            service
                .measure_overlaps(&id(space), &OverlapRequest::new())
                .unwrap()
                .is_empty()
        );
    }
    let (lower, upper) = service
        .measure_clear_height(&id("hall"))
        .unwrap()
        .bounds_metres();
    assert!(
        lower < 2.8 && upper > 2.8 && (upper - lower - 4.0 * sagitta(0.5)).abs() < 1e-12,
        "{lower} {upper}"
    );
}

/// Inside the deviation band nothing is decided: a room touching the hall
/// may share a sliver with its true outline, and a second hall over the
/// first's body may or may not span the same height to the micrometre.
#[test]
fn a_round_cornered_space_within_its_deviation_is_refused() {
    let touching = hall_beside_room(0.0, false);
    assert_eq!(
        touching.measure_overlaps(&id("room"), &OverlapRequest::new()),
        Err(SpaceError::Approximate("whether cad:model/room and cad:model/hall overlap or only touch is open: cad:model/hall is known within 9.61 mm".into()))
    );
    // Duplicates only compare spaces of one span and coincident plan: the
    // room is surely not one.
    assert!(touching.measure_duplicates(&id("room")).unwrap().is_empty());
    let twins = hall_beside_room(0.2, true);
    assert_eq!(
        twins.measure_duplicates(&id("hall")),
        Err(SpaceError::Approximate("whether cad:model/hall and cad:model/twin are one space twice is open: cad:model/hall is known within 9.61 mm, cad:model/twin is known within 9.61 mm".into()))
    );
}

/// What of box `at` and box `from` overlap along each axis, `low..high`.
type Spans = [[f64; 2]; 3];

/// A closed box, each corner moved by up to `moved` in a direction of its
/// own, turned and placed.
fn moved_box(
    spans: Spans,
    moved: f64,
    random: &mut impl FnMut() -> f64,
    (turn, place): (f64, [f64; 3]),
) -> TriMesh {
    let (sin, cos) = turn.sin_cos();
    let positions = (0..8_usize)
        .map(|corner| {
            let at: [f64; 3] = std::array::from_fn(|axis| spans[axis][corner >> axis & 1]);
            // On the sphere, so as far as allowed.
            let direction: [f64; 3] = std::array::from_fn(|_| 2.0 * random() - 1.0);
            let length = direction.iter().map(|v| v * v).sum::<f64>().sqrt();
            let [x, y, z]: [f64; 3] =
                std::array::from_fn(|axis| at[axis] + 0.999 * moved * direction[axis] / length);
            Point3::new(
                x * cos - y * sin + place[0],
                x * sin + y * cos + place[1],
                z + place[2],
            )
        })
        .collect();
    let quads: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    TriMesh::new(
        positions,
        quads
            .iter()
            .flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d])
            .collect(),
    )
}

/// How many overlaps of a space and an element, each a box lying within
/// `deviations` of its mesh, read as intersections at 5 mm.
fn intersecting(
    (space, element): (Spans, Spans),
    deviations: [f64; 2],
    random: &mut impl FnMut() -> f64,
    frame: (f64, [f64; 3]),
) -> Result<usize, SpaceError> {
    let mut geometry = AxiolidGeometry::new();
    for (name, spans, deviation) in [
        ("space", space, deviations[0]),
        ("element", element, deviations[1]),
    ] {
        let mesh = moved_box(spans, deviation, random, frame);
        geometry = if deviation > 0.0 {
            geometry.with_tessellated_mesh(id(name), mesh, deviation)
        } else {
            geometry.with_mesh(id(name), mesh)
        };
    }
    AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .measure_overlaps(
            &id("space"),
            &OverlapRequest::new().with_contact_width(CONTACT),
        )
        .and_then(|overlaps| SpaceOverlap::intersections(overlaps, CONTACT))
        .map(|overlaps| overlaps.len())
}

/// The contact width `space-validation` takes when a rule states none.
const CONTACT: f64 = 0.005;

const ROOM: Spans = [[0.0, 4.0], [0.0, 3.0], [0.0, 2.8]];

const FRAMES: [(f64, [f64; 3]); 3] = [
    (0.0, [0.0; 3]),
    (0.4, [31.7, -12.9, 3.3]),
    (1.1, [2911.0, -1873.0, 207.0]),
];

/// A wall flush with a space and a slab flush with its floor, under all of it
/// or a part, are contact although they are known only within 0.1 mm; one
/// reaching in by clearly more than the tolerance is an intersection; one
/// within the deviation of it stays open, naming both (#564). Turned and at
/// a site's coordinates.
#[test]
fn a_neighbour_known_within_a_bound_touches_or_reaches_in() {
    let wall = |reach: f64| [[-0.2, reach], [-1.0, 5.0], [-0.1, 3.0]];
    let slab = |reach: f64| [[-1.0, 5.0], [-1.0, 5.0], [-0.2, reach]];
    let under_half = |reach: f64| [[-1.0, 2.0], [-1.0, 5.0], [-0.2, reach]];
    let post = |reach: f64| [[1.0, 1.3], [1.0, 1.3], [-0.2, reach]];
    let d = 1e-4;
    let mut state = 564_u64;
    let mut random = move || unit(&mut state);
    for frame in FRAMES {
        for (name, element) in [
            ("wall", &wall as &dyn Fn(f64) -> Spans),
            ("slab", &slab),
            ("half", &under_half),
            ("post", &post),
        ] {
            for deviations in [[0.0, d], [d, d], [0.0, 1e-9]] {
                for reach in [-1e-5, 0.0, 1e-5, 0.004] {
                    assert_eq!(
                        intersecting((ROOM, element(reach)), deviations, &mut random, frame),
                        Ok(0),
                        "{name} {reach} {deviations:?} {frame:?}"
                    );
                }
                for reach in [0.006, 0.05, 0.4] {
                    assert_eq!(
                        intersecting((ROOM, element(reach)), deviations, &mut random, frame),
                        Ok(1),
                        "{name} {reach} {deviations:?} {frame:?}"
                    );
                }
            }
            let open = intersecting((ROOM, element(CONTACT)), [0.0, d], &mut random, frame);
            assert_eq!(
                open,
                Err(SpaceError::Approximate(
                    "whether cad:model/space and cad:model/element overlap or only touch is \
                     open: cad:model/element is known within 100 µm"
                        .into()
                )),
                "{name} {frame:?}"
            );
        }
    }
}

/// A thin body is contact only where it lies at the space's floor or
/// ceiling: a carpet on the floor and a plate under the ceiling are, a plate
/// in mid-air touches nothing and lies in the space, or crosses into it
/// (#564). Exact, and known within 0.1 mm; turned and at a site's coordinates.
#[test]
fn a_thin_body_is_contact_only_at_the_floor_or_the_ceiling() {
    let whole = |low: f64, high: f64| -> Spans { [[1.0, 2.0], [1.0, 2.0], [low, high]] };
    let shelf = |low: f64, high: f64| -> Spans { [[-0.2, 0.5], [1.0, 2.0], [low, high]] };
    let over_all = |low: f64, high: f64| -> Spans { [[-1.0, 5.0], [-1.0, 5.0], [low, high]] };
    let mut state = 5640_u64;
    let mut random = move || unit(&mut state);
    for frame in FRAMES {
        for deviations in [[0.0, 0.0], [0.0, 1e-4], [1e-4, 1e-4]] {
            for plan in [&whole as &dyn Fn(f64, f64) -> Spans, &shelf, &over_all] {
                for ((low, high), expected) in [
                    // A carpet, and one a hair above the floor.
                    ((0.0, 0.003), 0),
                    ((0.002, 0.004), 0),
                    // A plate under the ceiling, one through it.
                    ((2.797, 2.8), 0),
                    ((2.796, 2.9), 0),
                    // The same in mid-air, and a centimetre off either.
                    ((1.4, 1.403), 1),
                    ((0.01, 0.013), 1),
                    ((2.787, 2.79), 1),
                    // Thicker than the tolerance, wherever it lies.
                    ((0.0, 0.02), 1),
                    ((1.4, 1.42), 1),
                ] {
                    assert_eq!(
                        intersecting((ROOM, plan(low, high)), deviations, &mut random, frame),
                        Ok(expected),
                        "{low}..{high} {:?} {deviations:?} {frame:?}",
                        plan(low, high)
                    );
                }
            }
        }
    }
}

/// The next number of a hashed sequence (splitmix64), in `0..1`.
#[allow(clippy::cast_precision_loss)]
fn unit(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
}

/// Boxes whose overlap is known in closed form, their meshes moved within the
/// stated deviations: what is answered is what the true boxes answer, in
/// either direction, and what is left open lies near the tolerance or a
/// containment's share. `AXIOVAL_SWEEP` names more rounds.
#[test]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Small choices.
#[allow(clippy::too_many_lines)] // One generated scene, its truth and its answer.
fn an_overlap_known_within_bounds_is_read_as_the_true_bodies_is() {
    let rounds = std::env::var("AXIOVAL_SWEEP")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(500_u64);
    let (mut contact, mut crossing, mut open) = (0, 0, 0);
    for round in 0..rounds {
        let mut state = round.wrapping_mul(0xd134_2543_de82_ef95);
        let mut random = move || unit(&mut state);
        let mut deviation = || 10.0_f64.powf(-9.0 + 6.0 * random());
        let mut deviations = [deviation(), deviation()];
        if random() < 0.6 {
            deviations[0] = 0.0;
        }
        let d = deviations[0].max(deviations[1]);
        // How far the element reaches into the room at an end: often flush,
        // or a few deviations about the tolerance.
        let reach = |random: &mut dyn FnMut() -> f64| match (6.0 * random()) as u32 {
            0 => 0.0,
            1 => 4.0 * d * (2.0 * random() - 1.0),
            2 => CONTACT + 8.0 * d * (2.0 * random() - 1.0),
            3 => 0.02 * random(),
            4 => 1.5 * random(),
            _ => -0.1 * random(),
        };
        // Along each axis over one end of the room, over both, or within it.
        let element: Spans = std::array::from_fn(|axis| {
            let [low, high] = ROOM[axis];
            let (first, second) = (reach(&mut random), reach(&mut random));
            let kind = (5.0 * random()) as u32;
            match kind {
                0 => [low - 0.3, low + first],
                1 => [high - first, high + 0.3],
                2 => [low - first.max(0.0), high + second.max(0.0)],
                3 => [low + 0.8, low + 0.8 + first.abs().max(1e-3)],
                // From a little off one end.
                _ => [
                    low + second.abs(),
                    low + second.abs() + first.abs().max(1e-3),
                ],
            }
        });
        let frame = FRAMES[(3.0 * random()) as usize];

        // The true answer.
        let shared: [f64; 3] = std::array::from_fn(|axis| {
            (ROOM[axis][1].min(element[axis][1]) - ROOM[axis][0].max(element[axis][0])).max(0.0)
        });
        let plan = |spans: Spans| (spans[0][1] - spans[0][0]) * (spans[1][1] - spans[1][0]);
        let share = shared[0] * shared[1] / plan(ROOM).min(plan(element));
        let deep = shared[0].min(shared[1]);
        // A thin body is contact only at the floor or the ceiling.
        let clear = (element[2][0] - ROOM[2][0])
            .min(ROOM[2][1] - element[2][1])
            .max(0.0);
        let reaches_in = shared[2] > CONTACT || (shared[2] > 0.0 && clear > CONTACT);
        let truth = reaches_in && (share >= 0.999 || deep > CONTACT);

        match intersecting((ROOM, element), deviations, &mut random, frame) {
            Ok(found) => {
                assert_eq!(
                    found,
                    usize::from(truth),
                    "round {round}: {element:?} within {deviations:?}, sharing {shared:?}"
                );
                if truth {
                    crossing += 1;
                } else {
                    contact += 1;
                }
            }
            Err(error) => {
                assert!(
                    matches!(error, SpaceError::Approximate(_) | SpaceError::Refused(_)),
                    "round {round}: {error}"
                );
                open += 1;
                // Slivers metres long and a nanometre wide leave it open a tenth
                // of a millimetre farther.
                let left_out = if matches!(error, SpaceError::Refused(_)) {
                    2e-4
                } else {
                    1e-6
                };
                let near = |value: f64| (value - CONTACT).abs() <= 12.0 * d + left_out;
                // Whether one holds the other is open where the deviation
                // along the outlines could make up the share left out.
                let outline =
                    |spans: Spans| 2.0 * (spans[0][1] - spans[0][0] + spans[1][1] - spans[1][0]);
                let least = plan(element).min(plan(ROOM));
                let moved =
                    6.0 * d * outline(element).max(outline(ROOM).min(4.0 * outline(element)));
                let class = share + moved / least >= 0.999;
                assert!(
                    near(shared[2]) || near(clear) || near(deep) || class,
                    "round {round}: open at {shared:?}, share {share}, {deviations:?}: {error}"
                );
            }
        }
    }
    println!("{contact} contact, {crossing} intersections, {open} open");
    assert!(
        contact > rounds / 4 && crossing > rounds / 20 && open < rounds / 3,
        "{contact} {crossing} {open}"
    );
}

/// A whole whose parts stand either side of a space lies within the union
/// of their boxes (#358), so it refuses neither that space nor one apart
/// from both, only the space a part reaches; the box around the parts
/// (`parts_bound`) would refuse the space between them too.
#[test]
fn a_whole_is_bounded_by_the_union_of_its_parts() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("between"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("beside"), body(8.0, 12.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("far"), body(30.0, 34.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("west"), body(-6.0, -5.0, 0.0, 4.0, 0.0, 1.0))
        .with_unmeasured(id("east"), "unsupported representation")
        .with_unmeasured_bound(id("east"), [9.0, 1.0, 0.0], [10.0, 2.0, 1.0])
        .with_no_body(id("opening"));
    let parts = [id("west"), id("east"), id("opening")];
    let boxes = geometry
        .parts_bounds(&parts)
        .expect("every part is bounded");
    assert_eq!(
        boxes,
        [
            ([-6.0, 0.0, 0.0], [-5.0, 4.0, 1.0]),
            ([9.0, 1.0, 0.0], [10.0, 2.0, 1.0])
        ]
    );
    assert_eq!(
        geometry.parts_bound(&parts),
        Some(([-6.0, 0.0, 0.0], [10.0, 4.0, 1.0]))
    );
    assert_eq!(geometry.parts_bounds(&[id("opening")]), None);
    assert_eq!(geometry.parts_bounds(&[id("unknown")]), None);

    let storeyed = |geometry: AxiolidGeometry| {
        AxiolidSpaceService::new(geometry, source())
            .with_space(id("between"))
            .with_space(id("beside"))
            .with_space(id("far"))
            .with_storey(id("between"), id("level"))
            .with_storey(id("beside"), id("level"))
            .with_storey(id("far"), id("level"))
            .with_storey(id("railing"), id("level"))
    };
    let whole = geometry.with_unmeasured(id("railing"), "a part is unmeasured");
    let service = storeyed(
        whole
            .clone()
            .with_unmeasured_bounds(id("railing"), boxes.clone()),
    );
    let gaps = |space: &str| service.measure_boundary_gaps(&id(space), &BoundaryRequest::new());
    assert!(gaps("between").is_ok());
    assert!(gaps("far").is_ok());
    assert_eq!(
        gaps("beside"),
        Err(blocked(SpaceAspect::BoundaryGaps, &["railing"]))
    );
    let (min, max) = geometry_hull(&boxes);
    let joined = storeyed(whole.with_unmeasured_bound(id("railing"), min, max));
    assert_eq!(
        joined.measure_boundary_gaps(&id("between"), &BoundaryRequest::new()),
        Err(blocked(SpaceAspect::BoundaryGaps, &["railing"]))
    );
}

fn geometry_hull(boxes: &[([f64; 3], [f64; 3])]) -> ([f64; 3], [f64; 3]) {
    boxes.iter().fold(boxes[0], |(min, max), (low, high)| {
        (
            std::array::from_fn(|axis| min[axis].min(low[axis])),
            std::array::from_fn(|axis| max[axis].max(high[axis])),
        )
    })
}

/// Reads the overlaps of `space` with `wall` at `width`.
fn overlaps_at(space: TriMesh, wall: TriMesh, width: f64) -> Result<Vec<SpaceOverlap>, SpaceError> {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), space)
        .with_mesh(id("wall"), wall);
    AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .measure_overlaps(
            &id("space"),
            &OverlapRequest::new().with_contact_width(width),
        )
}

/// A space whose wall overlaps it by a hair, however tall, is contact (#425).
#[test]
fn a_space_touching_a_wall_within_the_tolerance_is_contact() {
    let overlaps = overlaps_at(
        body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0),
        body(3.99999, 4.2, 0.0, 4.0, 0.0, 3.0),
        0.005,
    )
    .expect("measured");
    assert_eq!(overlaps.len(), 1);
    let depth = overlaps[0].depth().expect("measured");
    assert!(!depth.deeper());
    assert!((overlaps[0].area_square_metres() - 4.0e-5).abs() < 1e-9);
    assert_eq!(overlaps[0].reading(0.005), OverlapReading::Contact);
    assert_eq!(SpaceOverlap::intersections(overlaps, 0.005), Ok(Vec::new()));
}

/// A 10 mm overlap along a 4 m wall holds area but no wide disc: contact at
/// 25 mm, an intersection at 5 mm.
#[test]
fn a_thin_long_overlap_reads_by_its_depth() {
    let (space, wall) = (
        || body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0),
        || body(3.99, 4.2, 0.0, 4.0, 0.0, 3.0),
    );
    let wide = overlaps_at(space(), wall(), 0.025).expect("measured");
    assert!(!wide[0].depth().expect("measured").deeper());
    assert_eq!(SpaceOverlap::intersections(wide, 0.025), Ok(Vec::new()));
    let narrow = overlaps_at(space(), wall(), 0.005).expect("measured");
    assert!(narrow[0].depth().expect("measured").deeper());
    assert!((narrow[0].area_square_metres() - 0.04).abs() < 1e-6);
    assert_eq!(
        SpaceOverlap::intersections(narrow, 0.005)
            .expect("decided")
            .len(),
        1
    );
}

/// Without a width every overlap region is deeper, as before (#425).
#[test]
#[allow(clippy::float_cmp)]
fn a_request_without_a_width_reads_any_overlap_deeper() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0))
        .with_mesh(id("wall"), body(3.99999, 4.2, 0.0, 4.0, 0.0, 3.0));
    let overlaps = AxiolidSpaceService::new(geometry, source())
        .with_space(id("space"))
        .measure_overlaps(&id("space"), &OverlapRequest::new())
        .expect("measured");
    let depth = overlaps[0].depth().expect("measured");
    assert!(depth.deeper());
    assert_eq!(depth.width_metres(), 0.0);
}

/// A negative or non-finite width is refused, never read as zero.
#[test]
fn a_contact_width_that_is_not_a_length_is_refused() {
    for width in [-0.1, f64::NAN, f64::INFINITY] {
        assert_eq!(
            overlaps_at(
                body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0),
                body(3.0, 6.0, 0.0, 4.0, 0.0, 3.0),
                width
            ),
            Err(SpaceError::InvalidQuantity)
        );
    }
}

/// Slivers change whether a region holds a wide disc only by their area
/// (#564): a strip 0.1 mm wide holds none of 5 mm with them either, one a
/// tenth of a micrometre short of 5 mm may, and is refused.
#[test]
fn a_depth_the_slivers_could_change_is_refused() {
    let strip = |from: f64| {
        overlaps_at(
            leaning_room(1e-10),
            closed_box(from, 4.2, 0.0, 4.0, 0.0, 3.0),
            0.005,
        )
    };
    let shallow = strip(3.9999).expect("decided by the slivers' area");
    assert!(!shallow[0].depth().expect("measured").deeper());
    assert_eq!(shallow[0].reading(0.005), OverlapReading::Contact);
    let Err(SpaceError::Refused(reason)) = strip(3.995_000_1) else {
        panic!("a refusal");
    };
    assert!(
        reason.contains("could change the plan area this decision rests on"),
        "{reason}"
    );
}

/// A shared region smaller than a disc of the width holds none, so its
/// depth is decided without the overlay, slivers or not.
#[test]
fn a_region_smaller_than_the_disc_is_never_deeper() {
    let overlaps = overlaps_at(
        leaning_room(1e-10),
        closed_box(3.9999, 4.2, 0.0, 4.0, 0.0, 3.0),
        0.025,
    )
    .expect("decided by its area");
    assert!(!overlaps[0].depth().expect("measured").deeper());
    assert_eq!(overlaps[0].reading(0.025), OverlapReading::Contact);
}

/// A strip exactly as wide as the tolerance holds no disc wider than it:
/// never deeper, or refused where the erosions cannot tell.
#[test]
fn a_strip_as_wide_as_the_tolerance_is_never_deeper() {
    match overlaps_at(
        body(0.0, 4.0, 0.0, 4.0, 0.0, 3.0),
        body(3.995, 4.2, 0.0, 4.0, 0.0, 3.0),
        0.005,
    ) {
        Ok(overlaps) => assert!(overlaps.iter().all(|o| !o.depth().unwrap().deeper())),
        Err(SpaceError::Refused(reason)) => {
            assert!(reason.contains("disc erosions leave undecided"), "{reason}");
        }
        Err(other) => panic!("unexpected {other:?}"),
    }
}
