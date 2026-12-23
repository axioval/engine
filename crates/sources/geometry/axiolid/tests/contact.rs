//! Contact measurement over real Axiolid geometry.
//!
//! These run the published kernel, not a double: the point is to prove the
//! adapter measures actual meshes rather than that a stub returns a constant.

mod invented;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidContactService, AxiolidGeometry};
use axioval_engine::{ContactError, ContactService, ContactSide, ContactTolerance};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").expect("valid source")
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).expect("valid id")
}

/// An axis-aligned `size` x `size` quad at height `z`.
fn quad(z: f64, size: f64) -> TriMesh {
    TriMesh::new(
        vec![
            Point3::new(0.0, 0.0, z),
            Point3::new(size, 0.0, z),
            Point3::new(size, size, z),
            Point3::new(0.0, size, z),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
}

/// A quad offset in x, used to place a counterpart over part of a face.
fn quad_at(z: f64, size: f64, x_offset: f64) -> TriMesh {
    TriMesh::new(
        vec![
            Point3::new(x_offset, 0.0, z),
            Point3::new(x_offset + size, 0.0, z),
            Point3::new(x_offset + size, size, z),
            Point3::new(x_offset, size, z),
        ],
        vec![0, 1, 2, 0, 2, 3],
    )
}

fn tolerance() -> ContactTolerance {
    ContactTolerance::try_new(0.01, 0.01, 0.0001).expect("valid tolerance")
}

fn request(
    subject: &str,
    candidates: &[&str],
    side: ContactSide,
) -> axioval_engine::ContactRequest {
    axioval_engine::ContactRequest::new(
        id(subject),
        candidates.iter().map(|local| id(local)).collect(),
        side,
        tolerance(),
    )
}

#[test]
fn a_slab_resting_on_a_wall_reports_full_contact() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad(0.005, 2.0));
    let service = AxiolidContactService::new(geometry);

    let evidence = service
        .measure_contact(&request("slab", &["wall"], ContactSide::Above))
        .expect("measurable");

    assert!(
        (evidence.whole_area_square_metres() - 4.0).abs() < 1e-9,
        "whole face area is measured from the mesh: {}",
        evidence.whole_area_square_metres()
    );
    assert!(
        (evidence.contact_ratio() - 1.0).abs() < 1e-9,
        "a fully covered face is fully in contact: {}",
        evidence.contact_ratio()
    );
    assert_eq!(evidence.touching(), &[id("wall")]);
}

#[test]
fn a_counterpart_beyond_the_gap_tolerance_is_not_touching() {
    // 0.5 m away, far outside the 0.01 m gap tolerance.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad(0.5, 2.0));
    let service = AxiolidContactService::new(geometry);

    let evidence = service
        .measure_contact(&request("slab", &["wall"], ContactSide::Above))
        .expect("measurable");

    assert!(evidence.contact_area_square_metres() < 1e-12);
    assert!(evidence.touching().is_empty(), "{:?}", evidence.touching());
    let nearest = evidence.nearest_distance_metres().expect("a distance");
    assert!(
        (nearest - 0.5).abs() < 1e-9,
        "the gap is still measured and reported: {nearest}"
    );
}

#[test]
fn partial_coverage_is_measured_as_a_fraction_not_rounded_to_all_or_nothing() {
    // Counterpart covers the right half of a 2 m face.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad_at(0.005, 1.0, 1.0));
    let service = AxiolidContactService::new(geometry);

    let evidence = service
        .measure_contact(&request("slab", &["wall"], ContactSide::Above))
        .expect("measurable");

    // 1x1 counterpart over a 2x2 face: exactly a quarter, not "some contact".
    // Per-triangle counting reported 1.0 here, which would tell a reviewer a
    // half-supported slab is fully supported.
    let ratio = evidence.contact_ratio();
    assert!(
        (ratio - 0.25).abs() < 1e-9,
        "partial contact is measured, not rounded: got {ratio}"
    );
}

#[test]
fn a_counterpart_on_the_other_side_is_not_contact_for_the_requested_side() {
    // The wall sits BELOW the slab, but contact was requested above.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad(-0.005, 2.0));
    let service = AxiolidContactService::new(geometry);

    let evidence = service
        .measure_contact(&request("slab", &["wall"], ContactSide::Above))
        .expect("measurable");

    assert!(
        evidence.contact_area_square_metres() < 1e-12,
        "side is part of the question, not a detail: {:?}",
        evidence.touching()
    );

    // The same geometry IS contact when asked about below.
    let below = service
        .measure_contact(&request("slab", &["wall"], ContactSide::Below))
        .expect("measurable");
    assert_eq!(below.touching(), &[id("wall")]);
}

#[test]
fn an_unknown_subject_is_unavailable_rather_than_silently_zero() {
    let service = AxiolidContactService::new(AxiolidGeometry::new());
    let outcome = service.measure_contact(&request("absent", &["wall"], ContactSide::Above));
    assert_eq!(
        outcome.unwrap_err(),
        ContactError::Unmeasured(format!("{} has no described geometry", id("absent")))
    );
}

#[test]
fn contact_evidence_is_exact_and_locates_its_subject() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad(0.005, 2.0));
    let service = AxiolidContactService::new(geometry);

    let evidence = service
        .measure_contact(&request("slab", &["wall"], ContactSide::Above))
        .expect("measurable");

    assert!(evidence.evidence().exact, "kernel measurement is exact");
    assert!(
        evidence.evidence().locator.contains("slab"),
        "a reviewer must be able to find what was measured: {}",
        evidence.evidence().locator
    );
}

/// Two counterparts covering overlapping halves must not sum past the face.
///
/// Independent counterparts are measured independently, so their areas can
/// double-count a shared region. A ratio above 1.0 would tell a reviewer a
/// face is more than fully supported, which is not a thing.
#[test]
fn overlapping_counterparts_cannot_report_more_than_the_whole_face() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall-a"), quad(0.005, 2.0))
        .with_mesh(id("wall-b"), quad(0.005, 2.0));
    let service = AxiolidContactService::new(geometry);

    let evidence = service
        .measure_contact(&request("slab", &["wall-a", "wall-b"], ContactSide::Above))
        .expect("measurable");

    assert!(
        evidence.contact_ratio() <= 1.0,
        "a face cannot be more than fully in contact: {}",
        evidence.contact_ratio()
    );
}

/// Two counterparts leaving a gap between them do not support the gap.
///
/// The overlay may return a polygon whose interior boundary is that void.
/// Counting a hole as covered would report an unsupported strip as supported.
#[test]
fn a_void_between_counterparts_is_not_reported_as_contact() {
    // Two 0.5 m strips at x=[0,0.5] and x=[1.5,2.0]: half the 2 m face is void.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("left"), quad_at(0.005, 0.5, 0.0))
        .with_mesh(id("right"), quad_at(0.005, 0.5, 1.5));
    let service = AxiolidContactService::new(geometry);

    let evidence = service
        .measure_contact(&request("slab", &["left", "right"], ContactSide::Above))
        .expect("measurable");

    // Each strip covers 0.5 x 0.5 = 0.25 m2 of a 4 m2 face.
    let ratio = evidence.contact_ratio();
    assert!(
        (ratio - 0.125).abs() < 1e-9,
        "only the covered strips count, not the void between: {ratio}"
    );
}

/// An overlap below the minimum polygon area is numerical dust, not contact.
///
/// The tolerance exists to reject specks: two faces sharing a hairline strip
/// have not been shown to bear on each other. Without the filter the ratio
/// would creep upward from slivers the model never meant as support.
// Exact zero is the contract: the filter discards the polygon entirely rather
// than accumulating a small area.
#[allow(clippy::float_cmp)]
#[test]
fn an_overlap_below_the_minimum_polygon_area_is_discarded() {
    // A 2 m quad offset by 1.999 m overlaps by 0.001 m x 2 m = 0.002 m2.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad_at(0.005, 2.0, 1.999));
    let service = AxiolidContactService::new(geometry);
    // Minimum polygon area 0.01 m2 is five times the sliver.
    let strict = ContactTolerance::try_new(0.01, 0.01, 0.01).expect("valid tolerance");
    let measured = service
        .measure_contact(&axioval_engine::ContactRequest::new(
            id("slab"),
            vec![id("wall")],
            ContactSide::Above,
            strict,
        ))
        .expect("measurable");
    assert_eq!(
        measured.contact_area_square_metres(),
        0.0,
        "a sliver under the minimum polygon area must not count as contact"
    );
    assert!(measured.touching().is_empty(), "nothing bears on the slab");
}

/// A requested candidate whose body could not be measured may be exactly
/// what the subject rests on, so no contact answer is complete.
#[test]
fn an_unmeasured_candidate_makes_contact_unavailable() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad(0.005, 2.0))
        .with_unmeasured(id("beam"), "unsupported representation");
    let service = AxiolidContactService::new(geometry);
    assert_eq!(
        service.measure_contact(&request("slab", &["wall", "beam"], ContactSide::Above)),
        Err(ContactError::Unmeasured(format!(
            "{} has a body that was not measured: unsupported representation",
            id("beam")
        )))
    );
}

/// An unmeasured object the rule did not offer as a candidate cannot change
/// the answer, so it blocks nothing.
#[test]
fn an_unmeasured_object_outside_the_candidates_is_ignored() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad(0.005, 2.0))
        .with_unmeasured(id("beam"), "unsupported representation");
    let service = AxiolidContactService::new(geometry);
    let evidence = service
        .measure_contact(&request("slab", &["wall"], ContactSide::Above))
        .expect("the beam was not asked about");
    assert!((evidence.contact_ratio() - 1.0).abs() < 1e-9);
}

/// A candidate the host never described has an unknown extent too; only a
/// declared bodiless one is skipped.
#[test]
fn an_undescribed_candidate_is_unavailable_but_a_bodiless_one_is_skipped() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad(0.005, 2.0))
        .with_no_body(id("storey"));
    let service = AxiolidContactService::new(geometry);
    assert_eq!(
        service.measure_contact(&request("slab", &["wall", "ghost"], ContactSide::Above)),
        Err(ContactError::Unmeasured(format!(
            "{} has no described geometry",
            id("ghost")
        )))
    );
    let evidence = service
        .measure_contact(&request("slab", &["wall", "storey"], ContactSide::Above))
        .expect("a bodiless candidate supports nothing and blocks nothing");
    assert_eq!(evidence.touching(), &[id("wall")]);
}

/// Only requested candidates are measured: a slab resting on an object the
/// rule did not select is not supported by it.
#[test]
fn only_requested_candidates_count_as_contact() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_mesh(id("wall"), quad_at(0.005, 1.0, 1.0))
        .with_mesh(id("column"), quad(0.005, 2.0));
    let service = AxiolidContactService::new(geometry);

    let walls_only = service
        .measure_contact(&request("slab", &["wall"], ContactSide::Above))
        .expect("measurable");
    assert!((walls_only.contact_ratio() - 0.25).abs() < 1e-9);
    assert_eq!(walls_only.touching(), &[id("wall")]);

    let nothing = service
        .measure_contact(&request("slab", &[], ContactSide::Above))
        .expect("measurable");
    assert!(nothing.contact_area_square_metres() < 1e-12);
    assert_eq!(nothing.nearest_distance_metres(), None);
}

/// Walls on slabs, turned, far out and rounded, against the contact their
/// construction states: 5,650 km out it is held in bounds a micrometre
/// wide, and a turn or the offset changes nothing (#523).
#[test]
fn contact_far_out_holds_that_of_the_construction() {
    use invented::{FAR, Placed, prism, random, rectangle};
    let rounding = 16.0 * f64::EPSILON * 5_653_010.0;
    let half = std::f64::consts::FRAC_1_SQRT_2;
    for case in 0..400_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let (length, thickness) = (within(1.5, 9.0), within(0.05, 0.5));
        // The slab ends under the wall, clear of its corners, or beyond it.
        let end = [within(0.2, 0.8) * length, length + 1.0][usize::try_from(case % 2).unwrap()];
        let gap = [0.0, 0.0, 0.004, 0.02][usize::try_from(case / 2 % 4).unwrap()];
        let placed = Placed {
            turn: [(1.0, 0.0), (0.6, 0.8), (half, -half)][usize::try_from(case % 3).unwrap()],
            at: FAR,
            noise: 0.0,
            seed: case,
        };
        let geometry = AxiolidGeometry::new()
            .with_tessellated_mesh(
                id("wall"),
                placed.place(prism(
                    rectangle([0.0, length], [0.0, thickness]),
                    [0.0, 2.5],
                    false,
                )),
                rounding,
            )
            .with_tessellated_mesh(
                id("slab"),
                placed.place(prism(
                    rectangle([-1.0, end], [-1.0, thickness + 1.0]),
                    [-0.2 - gap, -gap],
                    false,
                )),
                rounding,
            );
        let measured = AxiolidContactService::new(geometry)
            .measure_contact(&request("wall", &["slab"], ContactSide::Below))
            .unwrap_or_else(|error| panic!("{case}: {error}"));
        assert!(!measured.evidence().exact);
        let holds = |(lower, upper): (f64, f64), value: f64, wide: f64| {
            assert!(
                lower <= value + 1e-9 && value - 1e-9 <= upper && upper - lower <= wide,
                "{case} {placed:?}: {value} in {lower}..{upper}"
            );
        };
        holds(measured.nearest_distance_bounds().unwrap(), gap, 1e-6);
        let touches = gap <= measured.request().tolerance().maximum_gap_metres();
        let area = if touches {
            end.min(length) * thickness
        } else {
            0.0
        };
        holds(measured.contact_area_bounds(), area, 2e-5);
        assert_eq!(measured.touching().len(), usize::from(touches), "{case}");
        holds(measured.whole_area_bounds(), length * thickness, 2e-5);
    }
}

/// A counterpart whose gap the rounding leaves open counts for the upper
/// bound alone, and a chord approximation is refused as before.
#[test]
fn a_contact_the_rounding_leaves_open_is_never_decided() {
    use invented::{AS_WRITTEN, prism, rectangle};
    let body = |z: [f64; 2]| AS_WRITTEN.place(prism(rectangle([0.0, 4.0], [0.0, 1.0]), z, false));
    let limit = request("wall", &["slab"], ContactSide::Below)
        .tolerance()
        .maximum_gap_metres();
    let geometry = |deviation: f64| {
        AxiolidGeometry::new()
            .with_mesh(id("wall"), body([limit, 2.0]))
            .with_tessellated_mesh(id("slab"), body([-0.2, 0.0]), deviation)
    };
    let ask = |deviation: f64| {
        AxiolidContactService::new(geometry(deviation)).measure_contact(&request(
            "wall",
            &["slab"],
            ContactSide::Below,
        ))
    };
    let open = ask(5e-8).unwrap();
    let (lower, upper) = open.contact_area_bounds();
    assert!(
        lower == 0.0 && upper >= 4.0 && open.touching().is_empty(),
        "{lower}..{upper}"
    );
    let refused = ask(1e-3).unwrap_err();
    assert!(
        matches!(&refused, ContactError::Approximate(why) if why.contains("slab")),
        "{refused}"
    );
}

/// No gap at all allowed: faces meant to touch do, a micrometre apart they
/// do not, whichever side of the coordinates' rounding decides it.
#[test]
fn faces_that_touch_far_out_touch_without_a_gap_allowed() {
    use invented::{FAR, Placed, prism, rectangle};
    for (gap, touches) in [(0.0, true), (1e-6, false), (0.004, false)] {
        let body = |z: [f64; 2]| {
            let placed = Placed {
                turn: (0.6, 0.8),
                at: FAR,
                noise: 0.0,
                seed: 0,
            };
            placed.place(prism(rectangle([0.0, 4.0], [0.0, 1.0]), z, false))
        };
        let geometry = AxiolidGeometry::new()
            .with_tessellated_mesh(id("wall"), body([gap, 2.0]), 2e-8)
            .with_tessellated_mesh(id("slab"), body([-0.2, 0.0]), 2e-8);
        let measured = AxiolidContactService::new(geometry)
            .measure_contact(&axioval_engine::ContactRequest::new(
                id("wall"),
                vec![id("slab")],
                ContactSide::Below,
                ContactTolerance::try_new(0.0, 0.0, 0.0).unwrap(),
            ))
            .unwrap();
        let (lower, upper) = measured.contact_area_bounds();
        let expected = if touches { 4.0 } else { 0.0 };
        assert!(
            (lower - expected).abs() < 1e-5 && (upper - expected).abs() < 1e-5,
            "{gap}: {lower}..{upper}"
        );
        assert!(
            measured
                .evidence()
                .locator
                .contains("coordinates-rounded-within=2.0e-8m"),
            "{measured:?}"
        );
    }
}

/// An object without any representation is told as the model data it is.
#[test]
fn a_body_the_model_does_not_state_is_named_as_that() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("slab"), quad(0.0, 2.0))
        .with_shapeless(id("cover"), "no shape representation");
    let service = AxiolidContactService::new(geometry);
    for (subject, other) in [("cover", "slab"), ("slab", "cover")] {
        let refused = service
            .measure_contact(&request(subject, &[other], ContactSide::Above))
            .unwrap_err()
            .to_string();
        assert_eq!(
            refused,
            format!(
                "contact measurement is unavailable: the model states no body for {}: no shape \
                 representation",
                id("cover")
            )
        );
    }
}

/// Two walls meeting end to end at x = 1, corners of the shared face moved
/// by a few nanometres (#510): both are measured, in bounds holding zero.
#[test]
fn walls_meeting_at_a_rounded_face_have_a_contact() {
    use invented::{AS_WRITTEN, Placed, prism, rectangle};
    for seed in 0..30 {
        let placed = Placed {
            noise: 4e-9,
            seed,
            ..AS_WRITTEN
        };
        let wall = |x: [f64; 2]| placed.place(prism(rectangle(x, [0.0, 0.2]), [0.0, 2.5], false));
        let service = AxiolidContactService::new(
            AxiolidGeometry::new()
                .with_mesh(id("a"), wall([0.0, 1.0]))
                .with_mesh(id("b"), wall([1.0, 2.0])),
        );
        for (one, other) in [("a", "b"), ("b", "a")] {
            for side in [ContactSide::Below, ContactSide::Above] {
                let measured = service
                    .measure_contact(&request(one, &[other], side))
                    .unwrap();
                let (lower, upper) = measured.nearest_distance_bounds().unwrap();
                assert!(lower == 0.0 && upper < 1e-6, "{seed}: {lower}..{upper}");
            }
        }
    }
}

/// Walls on slabs near the origin with rounded corners, against the contact
/// their construction states: apart, nearly touching or touching.
#[test]
fn contact_of_rounded_corners_holds_that_of_the_construction() {
    use invented::{Placed, prism, random, rectangle};
    let mut bounded = 0;
    for case in 0..400_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let (length, thickness) = (within(1.5, 9.0), within(0.05, 0.5));
        let end = [within(0.2, 0.8) * length, length + 1.0][usize::try_from(case % 2).unwrap()];
        let gap = [0.0, 0.0, 0.004, 0.02][usize::try_from(case / 2 % 4).unwrap()];
        let (sin, cos) = [28.0_f64, 30.0, 0.0, within(0.0, 360.0)]
            [usize::try_from(case / 8 % 4).unwrap()]
        .to_radians()
        .sin_cos();
        let placed = Placed {
            turn: (cos, sin),
            at: [[0.0; 3], [37.0, -12.0, 3.1]][usize::try_from(case / 32 % 2).unwrap()],
            noise: [5e-9, 5e-8][usize::try_from(case / 3 % 2).unwrap()],
            seed: case,
        };
        let geometry = AxiolidGeometry::new()
            .with_mesh(
                id("wall"),
                placed.place(prism(
                    rectangle([0.0, length], [0.0, thickness]),
                    [0.0, 2.5],
                    case % 3 == 0,
                )),
            )
            .with_mesh(
                id("slab"),
                placed.place(prism(
                    rectangle([-1.0, end], [-1.0, thickness + 1.0]),
                    [-0.2 - gap, -gap],
                    false,
                )),
            );
        let measured = AxiolidContactService::new(geometry)
            .measure_contact(&request("wall", &["slab"], ContactSide::Below))
            .unwrap_or_else(|error| panic!("{case}: {error}"));
        // Read as written, a value is the coordinates' own, off by them.
        let slack = if measured.evidence().exact { 1e-6 } else { 0.0 };
        bounded += u32::from(!measured.evidence().exact);
        let holds = |(lower, upper): (f64, f64), value: f64, wide: f64| {
            assert!(
                lower <= value + slack && value - slack <= upper && upper - lower <= wide,
                "{case} {placed:?}: {value} in {lower}..{upper}"
            );
        };
        holds(measured.nearest_distance_bounds().unwrap(), gap, 1e-5);
        let touches = gap <= measured.request().tolerance().maximum_gap_metres();
        let area = if touches {
            end.min(length) * thickness
        } else {
            0.0
        };
        holds(measured.contact_area_bounds(), area, 1e-3);
        holds(measured.whole_area_bounds(), length * thickness, 1e-3);
        assert_eq!(measured.touching().len(), usize::from(touches), "{case}");
    }
    assert!(bounded > 40, "{bounded}");
}

/// A solid slab 5 m by 4 m, lying on supports of the same underside under all
/// or half of it: its share is of its underside, never of its whole surface
/// (#565).
mod solid {
    use super::*;
    use invented::{AS_WRITTEN, FAR, Placed, loft, prism, random, rectangle};

    /// A solid whose section along x is the closed polygon `profile` of
    /// `(x, z)`, counter-clockwise, over the width `[y0, y1]`.
    fn swept(profile: &[[f64; 2]], [y0, y1]: [f64; 2]) -> (Vec<Point3>, Vec<u32>) {
        let (points, indices) = loft(&[(profile.to_vec(), -y1), (profile.to_vec(), -y0)]);
        let points = points
            .into_iter()
            .map(|p| Point3::new(p.x, -p.z, p.y))
            .collect();
        (points, indices)
    }

    /// The undersides the slabs have: level, stepped and sloping, as
    /// `(x, z)` from one end to the other.
    fn undersides() -> [Vec<[f64; 2]>; 3] {
        [
            vec![[0.0, 0.0], [2.5, 0.0], [5.0, 0.0]],
            vec![[0.0, 0.0], [2.0, 0.0], [2.0, 0.1], [2.5, 0.1], [5.0, 0.1]],
            vec![[0.0, 0.0], [2.5, 0.05], [5.0, 0.1]],
        ]
    }

    fn slab(underside: &[[f64; 2]]) -> (Vec<Point3>, Vec<u32>) {
        let mut profile = underside.to_vec();
        profile.extend([[5.0, 0.3], [0.0, 0.3]]);
        swept(&profile, [0.0, 4.0])
    }

    /// What lies beneath the underside up to `x`, 1 m down.
    fn support(underside: &[[f64; 2]], x: f64) -> (Vec<Point3>, Vec<u32>) {
        let mut profile = vec![[0.0, -1.0], [x, -1.0]];
        profile.extend(underside.iter().rev().filter(|[at, _]| *at <= x));
        swept(&profile, [0.0, 4.0])
    }

    fn places() -> [Placed; 5] {
        let place = |turn, at, noise| Placed {
            turn,
            at,
            noise,
            seed: 7,
        };
        [
            place((1.0, 0.0), [0.0; 3], 0.0),
            place((0.6, 0.8), [0.0; 3], 0.0),
            place((0.6, 0.8), [3012.0, -2507.0, 41.0], 0.0),
            place((0.6, 0.8), [37.0, -12.0, 3.1], 5e-9),
            place((0.6, 0.8), FAR, 0.0),
        ]
    }

    fn share(
        placed: Placed,
        slab: (Vec<Point3>, Vec<u32>),
        support: (Vec<Point3>, Vec<u32>),
        side: ContactSide,
    ) -> (f64, f64) {
        let mut geometry = AxiolidGeometry::new();
        for (name, body) in [("slab", slab), ("support", support)] {
            let mesh = placed.place(body);
            geometry = if placed.at == FAR {
                geometry.with_tessellated_mesh(id(name), mesh, invented::FAR_ROUNDING)
            } else {
                geometry.with_mesh(id(name), mesh)
            };
        }
        let measured = AxiolidContactService::new(geometry)
            .measure_contact(&request("slab", &["support"], side))
            .unwrap_or_else(|error| panic!("{placed:?}: {error}"));
        let (contact, whole) = (measured.contact_area_bounds(), measured.whole_area_bounds());
        (contact.0 / whole.1, contact.1 / whole.0)
    }

    fn is(found: (f64, f64), wanted: f64, what: &str) {
        assert!(
            found.0 <= wanted + 1e-6 && wanted - 1e-6 <= found.1 && found.1 - found.0 < 1e-3,
            "{what}: {wanted} not {found:?}"
        );
    }

    #[test]
    fn a_solid_slab_on_its_support_is_wholly_in_contact() {
        for placed in places() {
            for underside in undersides() {
                for (x, wanted) in [(5.0, 1.0), (2.5, 0.5)] {
                    let found = share(
                        placed,
                        slab(&underside),
                        support(&underside, x),
                        ContactSide::Below,
                    );
                    is(found, wanted, &format!("{placed:?} {underside:?}"));
                }
            }
        }
    }

    /// The slab with an opening 1 m square about its middle, and a support
    /// that closes it from below.
    #[test]
    fn an_opening_is_no_part_of_the_side_in_contact() {
        let rings = [
            rectangle([0.0, 5.0], [0.0, 4.0]),
            rectangle([2.0, 3.0], [1.5, 2.5]),
        ];
        let points: Vec<Point3> = [0.0, 0.3]
            .into_iter()
            .flat_map(|z| {
                rings
                    .iter()
                    .flatten()
                    .map(move |[x, y]| Point3::new(*x, *y, z))
            })
            .collect();
        let mut indices = Vec::new();
        for i in 0..4_u32 {
            let next = (i + 1) % 4;
            // The upper ring, the lower one, the outer side and the inner.
            for [a, b, c, d] in [
                [8 + i, 8 + next, 12 + next, 12 + i],
                [i, 4 + i, 4 + next, next],
                [i, next, 8 + next, 8 + i],
                [4 + i, 12 + i, 12 + next, 4 + next],
            ] {
                indices.extend([a, b, c, a, c, d]);
            }
        }
        let level = &undersides()[0];
        for placed in places() {
            for (x, wanted) in [(5.0, 1.0), (2.5, 0.5)] {
                let found = share(
                    placed,
                    (points.clone(), indices.clone()),
                    support(level, x),
                    ContactSide::Below,
                );
                is(found, wanted, &format!("{placed:?}"));
            }
        }
    }

    /// Two undersides over one another count once, and what a body carries is
    /// a share of its upper side alike.
    #[test]
    fn each_side_counts_its_plan_once() {
        let level = &undersides()[0];
        let forked = [
            [0.0, 0.0],
            [5.0, 0.0],
            [5.0, 0.1],
            [1.0, 0.1],
            [1.0, 0.2],
            [5.0, 0.2],
            [5.0, 0.3],
            [0.0, 0.3],
        ];
        for placed in places() {
            let body = swept(&forked, [0.0, 4.0]);
            let found = share(placed, body, support(level, 5.0), ContactSide::Below);
            is(found, 1.0, "forked");
            // The support as the subject, and half of it as what it carries.
            let found = share(
                placed,
                support(level, 5.0),
                prism(rectangle([0.0, 2.5], [0.0, 4.0]), [0.0, 0.3], false),
                ContactSide::Above,
            );
            is(found, 0.5, "carrying");
        }
    }

    /// A sheet standing upright has no side looking up or down.
    #[test]
    fn an_upright_sheet_has_no_share() {
        let sheet = TriMesh::new(
            vec![
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(5.0, 0.0, 0.0),
                Point3::new(5.0, 0.0, 2.0),
                Point3::new(0.0, 0.0, 2.0),
            ],
            vec![0, 1, 2, 0, 2, 3],
        );
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("sheet"), sheet)
            .with_mesh(id("slab"), AS_WRITTEN.place(support(&undersides()[0], 5.0)));
        let refused = AxiolidContactService::new(geometry).measure_contact(&request(
            "sheet",
            &["slab"],
            ContactSide::Below,
        ));
        assert_eq!(
            refused,
            Err(ContactError::Unmeasured(format!(
                "{} has no area in plan, so no face of it looks up or down",
                id("sheet")
            )))
        );
    }

    /// A body 4 m wide from 1 m down up to the line `line`.
    fn beneath(line: &[[f64; 2]]) -> (Vec<Point3>, Vec<u32>) {
        let mut profile = vec![[line[0][0], -1.0], [line[line.len() - 1][0], -1.0]];
        profile.extend(line.iter().rev());
        swept(&profile, [0.0, 4.0])
    }

    /// #567: where the side leaves the support by more than the gap it is no
    /// contact: a slope of 2 % lies within 10 mm of a level support over its
    /// first half metre, a step on its lower part alone, and a support that
    /// slopes away in place of the slab the same.
    #[test]
    fn only_where_the_sides_lie_within_the_gap_is_contact() {
        let [level, stepped, sloping] = undersides();
        let falling = |line: &[[f64; 2]]| line.iter().map(|[x, z]| [*x, -z]).collect::<Vec<_>>();
        for placed in places() {
            for (what, slab_side, support_side, wanted) in [
                ("slope", &sloping, &level, 0.1),
                ("step", &stepped, &level, 0.4),
                ("sloping support", &level, &falling(&sloping), 0.1),
                ("stepped support", &level, &falling(&stepped), 0.4),
            ] {
                let found = share(
                    placed,
                    slab(slab_side),
                    beneath(support_side),
                    ContactSide::Below,
                );
                is(found, wanted, &format!("{what} {placed:?}"));
                // What the support carries is the same area.
                let mut geometry = AxiolidGeometry::new();
                for (name, body) in [
                    ("slab", slab(slab_side)),
                    ("support", beneath(support_side)),
                ] {
                    geometry = geometry.with_mesh(id(name), AS_WRITTEN.place(body));
                }
                let carried = AxiolidContactService::new(geometry)
                    .measure_contact(&request("support", &["slab"], ContactSide::Above))
                    .unwrap();
                is(
                    (carried.contact_ratio(), carried.contact_ratio()),
                    wanted,
                    what,
                );
            }
        }
    }

    /// A counterpart reaching further into the subject than the intersection
    /// allows is no contact where it does.
    #[test]
    fn a_counterpart_reaching_in_too_far_is_no_contact() {
        let level = &undersides()[0];
        for placed in places() {
            for (line, wanted) in [
                (vec![[0.0, 0.005], [5.0, 0.005]], 1.0),
                (vec![[0.0, 0.05], [5.0, 0.05]], 0.0),
                // 5 mm in up to 1.5 m, 50 mm from there.
                (
                    vec![[0.0, 0.005], [1.5, 0.005], [1.5, 0.05], [5.0, 0.05]],
                    0.3,
                ),
                // From 40 mm in to 10 mm short: contact from 10 mm in.
                (vec![[0.0, 0.04], [5.0, -0.01]], 0.4),
            ] {
                let found = share(placed, slab(level), beneath(&line), ContactSide::Below);
                is(found, wanted, &format!("{line:?} {placed:?}"));
            }
        }
    }

    /// A beam in a pocket of a wall lies on the wall though the wall reaches
    /// higher beside it, and the wall on nothing by that.
    #[test]
    fn a_beam_in_a_pocket_is_carried() {
        let pocket = [
            [0.0, 0.3],
            [2.0, 0.3],
            [2.0, 0.0],
            [3.0, 0.0],
            [3.0, 0.3],
            [5.0, 0.3],
        ];
        for placed in places() {
            let beam = || prism(rectangle([2.0, 3.0], [0.0, 4.0]), [0.0, 0.25], false);
            let found = share(placed, beneath(&pocket), beam(), ContactSide::Above);
            is(found, 0.2, &format!("{placed:?}"));
            let found = share(placed, beam(), beneath(&pocket), ContactSide::Below);
            is(found, 1.0, &format!("{placed:?}"));
        }
    }

    /// Two counterparts beneath the same half support that half once.
    #[test]
    fn two_counterparts_beneath_a_spot_count_it_once() {
        for placed in places() {
            let mut geometry = AxiolidGeometry::new();
            for (name, body) in [
                ("slab", slab(&undersides()[0])),
                ("a", beneath(&[[0.0, 0.0], [2.5, 0.0]])),
                ("b", beneath(&[[1.0, 0.0], [3.0, 0.0]])),
                ("c", beneath(&[[4.5, 0.0], [5.0, 0.0]])),
            ] {
                let mesh = placed.place(body);
                geometry = if placed.at == FAR {
                    geometry.with_tessellated_mesh(id(name), mesh, invented::FAR_ROUNDING)
                } else {
                    geometry.with_mesh(id(name), mesh)
                };
            }
            let measured = AxiolidContactService::new(geometry)
                .measure_contact(&request("slab", &["a", "b", "c"], ContactSide::Below))
                .unwrap();
            let (contact, whole) = (measured.contact_area_bounds(), measured.whole_area_bounds());
            is((contact.0 / whole.1, contact.1 / whole.0), 0.7, "twice");
            assert_eq!(measured.touching(), &[id("a"), id("b"), id("c")]);
        }
    }

    /// A line of sloping and level stretches from `x` 0 to 5, some with a
    /// step between them, about the height 0.
    fn line(state: &mut u64) -> Vec<[f64; 2]> {
        let mut within = |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(state));
        let mut line = vec![[0.0, within(-0.02, 0.02)]];
        let mut x = 0.0;
        while x < 5.0 {
            let next = if x > 3.0 { 5.0 } else { x + within(0.8, 1.9) };
            let z = line[line.len() - 1][1];
            let end = match within(0.0, 3.0) {
                kind if kind < 1.0 => [next, z],
                kind if kind < 2.0 || x == 0.0 => [next, within(-0.03, 0.03)],
                _ => {
                    let stepped = within(-0.03, 0.03);
                    line.push([x, stepped]);
                    [next, stepped]
                }
            };
            line.push(end);
            x = next;
        }
        line
    }

    /// The share of the 5 m over which `upper` lies at least `-into` and at
    /// most `gap` above `lower`, by a sum over the stretches between any two
    /// corners of either.
    fn expected(upper: &[[f64; 2]], lower: &[[f64; 2]], (into, gap): (f64, f64)) -> f64 {
        let mut cuts: Vec<f64> = upper.iter().chain(lower).map(|[x, _]| *x).collect();
        cuts.sort_by(f64::total_cmp);
        // The height just inside a stretch, whose ends no step cuts.
        let height = |line: &[[f64; 2]], (from, to): (f64, f64), at: f64| {
            let middle = f64::midpoint(from, to);
            let pair = line
                .windows(2)
                .find(|pair| pair[0][0] < middle && middle < pair[1][0])
                .unwrap();
            let part = (at - pair[0][0]) / (pair[1][0] - pair[0][0]);
            pair[0][1] + (pair[1][1] - pair[0][1]) * part
        };
        cuts.windows(2)
            .filter(|cut| cut[1] - cut[0] > 1e-12)
            .map(|cut| {
                let stretch = (cut[0], cut[1]);
                let clearance = |at| height(upper, stretch, at) - height(lower, stretch, at);
                let (a, b) = (clearance(cut[0]), clearance(cut[1]));
                let part = if (a - b).abs() < 1e-12 {
                    f64::from(u8::from(-into <= a && a <= gap))
                } else {
                    let at = |limit: f64| ((limit - a) / (b - a)).clamp(0.0, 1.0);
                    (at(gap) - at(-into)).abs()
                };
                part * (cut[1] - cut[0]) / 5.0
            })
            .sum()
    }

    const SWEEP: u64 = 600;

    #[test]
    fn slopes_and_steps_hold_the_area_calculated() {
        let (mut partly, mut exact, mut wide) = (0, 0, 0);
        for case in 0..SWEEP {
            let mut state = case.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            let (upper, lower) = (line(&mut state), line(&mut state));
            let limits =
                [(0.01, 0.01), (0.0, 0.02), (0.03, 0.0)][usize::try_from(case % 3).unwrap()];
            let placed = places()[usize::try_from(case / 3 % 5).unwrap()];
            let mut geometry = AxiolidGeometry::new();
            for (name, body) in [("slab", slab(&upper)), ("support", beneath(&lower))] {
                let mesh = placed.place(body);
                geometry = if placed.at == FAR {
                    geometry.with_tessellated_mesh(id(name), mesh, invented::FAR_ROUNDING)
                } else {
                    geometry.with_mesh(id(name), mesh)
                };
            }
            let ask = axioval_engine::ContactRequest::new(
                id("slab"),
                vec![id("support")],
                ContactSide::Below,
                ContactTolerance::try_new(limits.1, limits.0, 0.0).unwrap(),
            );
            let lowest = |line: &[[f64; 2]]| line.iter().map(|[_, z]| *z).fold(f64::MAX, f64::min);
            assert!(lowest(&upper) > -1.0);
            let measured = AxiolidContactService::new(geometry)
                .measure_contact(&ask)
                .unwrap_or_else(|error| panic!("{case}: {error}"));
            let (contact, whole) = (measured.contact_area_bounds(), measured.whole_area_bounds());
            let (low, high) = (contact.0 / whole.1, contact.1 / whole.0);
            let wanted = expected(&upper, &lower, limits);
            assert!(
                low <= wanted + 1e-6 && wanted - 1e-6 <= high,
                "{case} {placed:?} {limits:?}: {wanted} not in {low}..{high}\n{upper:?}\n{lower:?}"
            );
            partly += u32::from(wanted > 0.01 && wanted < 0.99);
            exact += u32::from(measured.evidence().exact);
            // Sides all but level to each other at a limit.
            wide += u32::from(high - low > 5e-3);
        }
        assert!(u64::from(wide) <= SWEEP / 100, "{wide}");
        assert!(partly > 200 && exact > 100, "{partly} {exact}");
    }
}
