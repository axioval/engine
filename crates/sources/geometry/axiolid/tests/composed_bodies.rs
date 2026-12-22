//! Wholes with no body of their own, measured as the union of their parts.
#![allow(missing_docs, clippy::float_cmp)]

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidProximityService, AxiolidTriangleCountService};
use axioval_engine::{GeometryFidelity, ProximityRequest, ProximityService, TriangleCountService};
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

/// A stair of a flight (`x` 0..2) and a landing (`x` 2..3) meeting face
/// to face, both 1 m deep and 1 m high.
fn stair_parts() -> AxiolidGeometry {
    AxiolidGeometry::new()
        .with_mesh(id("flight"), cuboid([0.0, 0.0, 0.0], [2.0, 1.0, 1.0]))
        .with_mesh(id("landing"), cuboid([2.0, 0.0, 0.0], [3.0, 1.0, 1.0]))
}

fn stair() -> AxiolidGeometry {
    let geometry = stair_parts();
    let body = geometry
        .compose(&[id("landing"), id("flight")])
        .expect("both parts are measured");
    geometry.with_composed_body(id("stair"), body)
}

#[test]
fn a_whole_of_exact_parts_is_their_exact_union() {
    let geometry = stair_parts();
    let body = geometry.compose(&[id("landing"), id("flight")]).unwrap();
    assert!(body.is_exact());
    assert_eq!(body.deviation_metres(), 0.0);
    assert_eq!(body.parts(), [id("flight"), id("landing")]);
    assert!(!body.has_exact_body(), "no part has an exact body");
    let geometry = geometry.with_composed_body(id("stair"), body);

    assert_eq!(
        geometry.fidelity(&id("stair")).unwrap(),
        GeometryFidelity::Exact
    );
    assert_eq!(
        geometry.parts_of(&id("stair")),
        Some([id("flight"), id("landing")].as_slice())
    );
    assert_eq!(geometry.parts_of(&id("flight")), None);
    let count = AxiolidTriangleCountService::new(geometry.clone())
        .count_triangles(&id("stair"))
        .unwrap();
    assert_eq!(count.triangles(), 24);
    assert!(
        count
            .evidence()
            .locator
            .ends_with(";union:cad:model/stair=2-parts"),
        "{}",
        count.evidence().locator
    );

    // The whole's identity is its own: it shares material with its parts,
    // and only with them.
    assert!(geometry.shares_body(&id("stair"), &id("flight")));
    assert!(geometry.shares_body(&id("landing"), &id("stair")));
    assert!(!geometry.shares_body(&id("flight"), &id("landing")));
    assert!(!geometry.shares_body(&id("stair"), &id("stair")));
    let service = AxiolidProximityService::new(geometry);
    assert!(service.shares_body(&id("stair"), &id("flight")));
    assert!(!service.shares_body(&id("stair"), &id("wall")));
}

#[test]
fn a_tessellated_part_makes_the_whole_tessellated_within_its_largest_deviation() {
    let geometry = AxiolidGeometry::new()
        .with_tessellated_mesh(id("a"), cuboid([0.0; 3], [1.0; 3]), 1e-3)
        .with_tessellated_mesh(id("b"), cuboid([2.0, 0.0, 0.0], [3.0, 1.0, 1.0]), 4e-4)
        .with_mesh(id("c"), cuboid([4.0, 0.0, 0.0], [5.0, 1.0, 1.0]));
    let body = geometry.compose(&[id("a"), id("b"), id("c")]).unwrap();
    assert!(!body.is_exact());
    assert_eq!(body.deviation_metres(), 1e-3);
    let geometry = geometry.with_composed_body(id("whole"), body);
    assert_eq!(
        geometry.fidelity(&id("whole")).unwrap().deviation_metres(),
        1e-3
    );
}

#[test]
fn a_whole_with_an_unmeasured_part_stays_unmeasured_naming_the_first() {
    let geometry = stair_parts()
        .with_unmeasured(id("rail"), "mesh compilation refused: no triangles")
        .with_unmeasured(id("post"), "no body representation");
    let error = geometry
        .compose(&[id("rail"), id("flight"), id("post"), id("landing")])
        .unwrap_err();
    assert_eq!(
        error,
        "its body is the union of its 4 parts, and part cad:model/post is unmeasured: \
         no body representation"
    );

    // A part with no state at all is not taken as bodiless.
    let error = stair_parts()
        .compose(&[id("flight"), id("ghost")])
        .unwrap_err();
    assert_eq!(
        error,
        "its body is the union of its 2 parts, and part cad:model/ghost has no measured body"
    );
}

#[test]
fn a_bodiless_part_adds_nothing_and_bodiless_parts_alone_are_no_body() {
    let geometry = stair_parts().with_no_body(id("opening"));
    let body = geometry.compose(&[id("flight"), id("opening")]).unwrap();
    assert_eq!(body.parts().len(), 2);
    assert_eq!(body.mesh().triangle_count(), 12);

    let error = geometry.compose(&[id("opening")]).unwrap_err();
    assert_eq!(
        error,
        "its body is the union of its 1 part, and none of them occupies material"
    );
    assert!(geometry.compose(&[]).is_err());
}

#[test]
fn an_inner_whole_shares_material_with_the_outer_one() {
    let geometry = stair();
    let geometry = geometry
        .clone()
        .with_mesh(id("rail"), cuboid([0.0, -0.1, 0.0], [3.0, 0.0, 2.0]));
    let outer = geometry.compose(&[id("stair"), id("rail")]).unwrap();
    assert_eq!(outer.mesh().triangle_count(), 36);
    let geometry = geometry.with_composed_body(id("stairway"), outer);
    for part in ["stair", "flight", "landing", "rail"] {
        assert!(geometry.shares_body(&id("stairway"), &id(part)), "{part}");
    }
    assert!(!geometry.shares_body(&id("stair"), &id("rail")));
}

#[test]
fn a_whole_measures_against_others_as_the_union_of_its_parts() {
    let geometry = stair().with_mesh(id("column"), cuboid([2.5, 2.0, 0.0], [2.7, 2.2, 3.0]));
    let service = AxiolidProximityService::new(geometry);
    let request = ProximityRequest::try_new(id("stair"), id("column")).unwrap();
    let measured = service.measure_proximity(&request).unwrap();
    // The column stands 1 m beyond the landing.
    assert!((measured.separation_metres() - 1.0).abs() < 1e-9);
    assert!(
        measured
            .evidence()
            .locator
            .ends_with(";union:cad:model/stair=2-parts"),
        "{}",
        measured.evidence().locator
    );

    // Touching parts share nothing: the union encloses their sum.
    let volume = service.measure_body_volume(&id("stair")).unwrap();
    assert!((volume.volume().lower_cubic_metres() - 3.0).abs() < 1e-9);
    assert!((volume.volume().upper_cubic_metres() - 3.0).abs() < 1e-9);
}

#[test]
fn overlapping_parts_bound_the_union_volume_and_a_shared_volume() {
    // Two unit cubes overlapping by half: the union encloses 1.5 m³, and a
    // probe covering the overlap shares 0.5 m³ with it, not 1.0.
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("a"), cuboid([0.0; 3], [1.0; 3]))
        .with_mesh(id("b"), cuboid([0.5, 0.0, 0.0], [1.5, 1.0, 1.0]))
        .with_mesh(id("probe"), cuboid([0.5, 0.0, 0.0], [1.0, 1.0, 1.0]));
    let body = geometry.compose(&[id("a"), id("b")]).unwrap();
    let geometry = geometry.with_composed_body(id("whole"), body);
    let service = AxiolidProximityService::new(geometry);

    let volume = service.measure_body_volume(&id("whole")).unwrap().volume();
    assert!(volume.lower_cubic_metres() <= 1.5 + 1e-9, "{volume:?}");
    assert!(volume.upper_cubic_metres() >= 1.5 - 1e-9, "{volume:?}");
    assert!(volume.upper_cubic_metres() <= 2.0 + 1e-9, "{volume:?}");

    let request = ProximityRequest::try_new(id("whole"), id("probe")).unwrap();
    let shared = service
        .measure_proximity(&request)
        .unwrap()
        .intersection_volume()
        .expect("closed solids share a measured volume")
        .shared();
    assert!(shared.lower_cubic_metres() <= 0.5 + 1e-9, "{shared:?}");
    assert!(shared.upper_cubic_metres() >= 0.5 - 1e-9, "{shared:?}");
}

type Box3 = ([f64; 3], [f64; 3]);

/// `boxes` turned by `(cos, sin)` about z, moved by `shift`, each closed on
/// its own, side by side in one mesh; inward where `inward` says so.
fn items(boxes: &[Box3], (cos, sin): (f64, f64), shift: [f64; 3], inward: &[usize]) -> TriMesh {
    let (mut positions, mut indices) = (Vec::new(), Vec::new());
    for (item, (min, max)) in boxes.iter().enumerate() {
        let mesh = cuboid(*min, *max);
        let first = u32::try_from(positions.len()).unwrap();
        positions.extend(mesh.positions.iter().map(|point| {
            Point3::new(
                point.x * cos - point.y * sin + shift[0],
                point.x * sin + point.y * cos + shift[1],
                point.z + shift[2],
            )
        }));
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = triangle.map(|index| index + first);
            indices.extend(if inward.contains(&item) {
                [a, c, b]
            } else {
                [a, b, c]
            });
        }
    }
    TriMesh::new(positions, indices)
}

/// The volume of the union of axis-aligned `boxes`, counted over the cells
/// their faces' planes cut space into: independent of any mesh.
fn united(boxes: &[Box3]) -> f64 {
    let cuts = [0, 1, 2].map(|axis| {
        let mut cuts: Vec<f64> = boxes
            .iter()
            .flat_map(|(min, max)| [min[axis], max[axis]])
            .collect();
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        cuts
    });
    let mut volume = 0.0;
    for x in cuts[0].windows(2) {
        for y in cuts[1].windows(2) {
            for z in cuts[2].windows(2) {
                let (low, high) = ([x[0], y[0], z[0]], [x[1], y[1], z[1]]);
                if boxes.iter().any(|(min, max)| {
                    (0..3).all(|axis| min[axis] <= low[axis] && high[axis] <= max[axis])
                }) {
                    volume += (high[0] - low[0]) * (high[1] - low[1]) * (high[2] - low[2]);
                }
            }
        }
    }
    volume
}

fn volume_of(geometry: AxiolidGeometry, object: &str) -> Result<(f64, f64), String> {
    AxiolidProximityService::new(geometry)
        .measure_body_volume(&id(object))
        .map(|volume| {
            let volume = volume.volume();
            (volume.lower_cubic_metres(), volume.upper_cubic_metres())
        })
        .map_err(|error| error.to_string())
}

/// #525: a wall of two closed items that touch or overlap encloses their
/// union, not nothing and not their sum; an item inside another adds
/// nothing, and one that crosses itself still leaves the body refused.
#[test]
fn a_body_of_several_closed_items_encloses_their_union() {
    let wall = |x: f64, to: f64| ([x, 3.0, 0.0], [to, 3.2, 2.5]);
    for (label, boxes, volume) in [
        ("one", vec![wall(0.0, 4.0)], 2.0),
        ("touching", vec![wall(0.0, 2.0), wall(2.0, 4.0)], 2.0),
        ("overlapping", vec![wall(0.0, 2.0), wall(1.9, 4.0)], 2.0),
        (
            "nested",
            vec![wall(0.0, 4.0), ([1.0, 3.05, 1.0], [2.0, 3.15, 2.0])],
            2.0,
        ),
        ("twice", vec![wall(0.0, 4.0), wall(0.0, 4.0)], 2.0),
        ("apart", vec![wall(0.0, 1.0), wall(3.0, 4.0)], 1.0),
    ] {
        let mesh = items(&boxes, (1.0, 0.0), [0.0; 3], &[]);
        let (lower, upper) =
            volume_of(AxiolidGeometry::new().with_mesh(id("wall"), mesh), "wall").unwrap();
        assert!(
            lower <= volume && volume <= upper,
            "{label}: [{lower}, {upper}]"
        );
        assert!(upper - lower < 1e-9, "{label}: [{lower}, {upper}]");
    }
    // A shell wound against the others may be a cavity: touching the outer
    // one, the body is no union of the two.
    let cavity = items(
        &[wall(0.0, 4.0), ([1.0, 3.0, 1.0], [2.0, 3.1, 2.0])],
        (1.0, 0.0),
        [0.0; 3],
        &[1],
    );
    let refused =
        volume_of(AxiolidGeometry::new().with_mesh(id("wall"), cavity), "wall").unwrap_err();
    assert!(refused.contains("SelfIntersecting"), "{refused}");
}

/// #525: over boxes sharing faces, overlapping, nested and apart, turned
/// and far from the origin, as items of one body, as parts of a whole and
/// as parts of several items each, the interval holds the union's volume
/// counted cell by cell; two items leave it as narrow as one body's.
#[test]
fn the_volume_of_several_items_holds_their_union_over_a_sweep() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) % below
    };
    let turns = [(1.0, 0.0), (0.6, 0.8), (0.75_f64.sqrt(), 0.5)];
    let shifts = [[0.0; 3], [-37.3, 812.7, 4.1], [3500.0, -2900.0, 12.0]];
    let mut wide = 0;
    for round in 0..600_usize {
        let count = 2 + usize::try_from(next(3)).unwrap();
        // On a coarse grid items often share whole planes; off it they
        // cross at any depth.
        let boxes: Vec<Box3> = (0..count)
            .map(|_| {
                let mut side = |scale: f64| {
                    let from = next(4);
                    #[allow(clippy::cast_precision_loss)]
                    let (from, size) = (from as f64, (1 + next(3)) as f64);
                    let nudge = if round % 3 == 0 { 0.137 } else { 0.0 };
                    (from * scale, (from + size) * scale + nudge)
                };
                let (x, y, z) = (side(0.7), side(0.2), side(0.9));
                ([x.0, y.0, z.0], [x.1, y.1, z.1])
            })
            .collect();
        let expected = united(&boxes);
        let (turn, shift) = (turns[round % 3], shifts[round / 3 % 3]);
        let one = AxiolidGeometry::new().with_mesh(id("body"), items(&boxes, turn, shift, &[]));
        // The first part holds all items but the last, which is another.
        let (last, rest) = boxes.split_last().unwrap();
        let parts = AxiolidGeometry::new()
            .with_mesh(id("rest"), items(rest, turn, shift, &[]))
            .with_mesh(id("last"), items(&[*last], turn, shift, &[]));
        let whole = parts.compose(&[id("rest"), id("last")]).unwrap();
        let parts = parts.with_composed_body(id("body"), whole);
        for (label, geometry) in [("items", one), ("parts", parts)] {
            let (lower, upper) = volume_of(geometry, "body")
                .unwrap_or_else(|error| panic!("{round} {label}: {error}: {boxes:?}"));
            let slack = 1e-13 * expected;
            assert!(
                lower <= expected + slack && expected <= upper + slack,
                "{round} {label}: {expected} not in [{lower}, {upper}] of {boxes:?}"
            );
            if count == 2 {
                assert!(
                    upper - lower < 1e-6,
                    "{round} {label}: [{lower}, {upper}] of {boxes:?}"
                );
            } else if upper - lower >= 1e-6 {
                wide += 1;
            }
        }
    }
    // Some are only bounded: three items sharing one region.
    assert!(wide > 0);
}

/// What of space `body` and `other` both hold, counted over the cells the
/// faces of all their boxes cut it into.
fn in_both(body: &[Box3], other: &[Box3]) -> f64 {
    // What two unions share is what they hold together, counted twice, less
    // what either holds.
    let all: Vec<Box3> = body.iter().chain(other).copied().collect();
    united(body) + united(other) - united(&all)
}

/// The volumes `one` and `other` share and each has, as the pair's.
type Pair = [(f64, f64); 3];

fn pair_of(geometry: AxiolidGeometry) -> Option<Pair> {
    let service = AxiolidProximityService::new(geometry);
    let request = ProximityRequest::try_new(id("one"), id("other")).unwrap();
    let measured = service.measure_proximity(&request).unwrap();
    let volume = measured.intersection_volume()?;
    Some(
        [volume.shared(), volume.subject(), volume.counterpart()]
            .map(|volume| (volume.lower_cubic_metres(), volume.upper_cubic_metres())),
    )
}

/// #536: an item lying in another of its body, or running into it, shares
/// nothing a second time with another body.
#[test]
fn items_of_one_body_share_a_volume_with_another_once() {
    let block = ([0.0; 3], [2.0, 1.0, 1.0]);
    let room = ([0.5, -1.0, -1.0], [5.0, 2.0, 2.0]);
    let bar = ([0.9, -1.0, 0.4], [1.5, 2.0, 0.6]);
    for (label, items_of, other, shared) in [
        ("alone", vec![block], room, 1.5),
        (
            "nested",
            vec![block, ([1.0, 0.2, 0.2], [1.5, 0.8, 0.8])],
            room,
            1.5,
        ),
        (
            "lapped",
            vec![
                ([0.0; 3], [1.2, 1.0, 1.0]),
                ([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]),
            ],
            room,
            1.5,
        ),
        // Across the lap: neither item holds the bar's part, nor it theirs.
        (
            "crossed",
            vec![
                ([0.0; 3], [1.2, 1.0, 1.0]),
                ([1.0, 0.0, 0.0], [2.0, 1.0, 1.0]),
            ],
            bar,
            0.12,
        ),
    ] {
        for (cos, sin) in [(1.0, 0.0), (0.6, 0.8)] {
            for swapped in [false, true] {
                let one = items(&items_of, (cos, sin), [0.0; 3], &[]);
                let other = items(&[other], (cos, sin), [0.0; 3], &[]);
                let (one, other) = if swapped { (other, one) } else { (one, other) };
                let geometry = AxiolidGeometry::new()
                    .with_mesh(id("one"), one)
                    .with_mesh(id("other"), other);
                let [(lower, upper), ..] = pair_of(geometry).unwrap();
                assert!(
                    lower <= shared + 1e-12 && shared <= upper + 1e-12 && upper - lower < 1e-6,
                    "{label}: [{lower}, {upper}] for {shared}"
                );
            }
        }
    }
}

/// #536: over items touching, overlapping, nested and apart in either body,
/// turned and far from the origin, exact and tessellated, as items and as
/// parts, the volume two bodies share holds what they share counted cell by
/// cell, and each body's own volume its union's.
#[test]
fn the_volume_two_bodies_of_several_items_share_holds_over_a_sweep() {
    let mut state = 0xd1b5_4a32_d192_ed03_u64;
    let mut next = |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) % below
    };
    let rounds = std::env::var("AXIOVAL_SWEEP")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(150_usize);
    let turns = [(1.0, 0.0), (0.6, 0.8), (0.75_f64.sqrt(), 0.5)];
    let shifts = [[0.0; 3], [-37.3, 812.7, 4.1], [3500.0, -2900.0, 12.0]];
    let (mut chains, mut wide) = (0, 0);
    for round in 0..rounds {
        let mut body = |count: u64| -> Vec<Box3> {
            (0..count)
                .map(|_| {
                    let mut side = |scale: f64| {
                        #[allow(clippy::cast_precision_loss)]
                        let (from, size) = (next(4) as f64, (1 + next(3)) as f64);
                        let nudge = if round % 3 == 0 { 0.137 } else { 0.0 };
                        (from * scale, (from + size) * scale + nudge)
                    };
                    let (x, y, z) = (side(0.7), side(0.4), side(0.9));
                    ([x.0, y.0, z.0], [x.1, y.1, z.1])
                })
                .collect()
        };
        let one = body(2 + (round as u64) % 2);
        let other = body(1 + (round as u64 / 2) % 3);
        let expected = [in_both(&one, &other), united(&one), united(&other)];
        let (turn, shift) = (turns[round % 3], shifts[round / 3 % 3]);
        let mesh = |boxes: &[Box3]| items(boxes, turn, shift, &[]);
        let exact = AxiolidGeometry::new()
            .with_mesh(id("one"), mesh(&one))
            .with_mesh(id("other"), mesh(&other));
        let near = AxiolidGeometry::new()
            .with_tessellated_mesh(id("one"), mesh(&one), 1e-5)
            .with_mesh(id("other"), mesh(&other));
        let (last, rest) = one.split_last().unwrap();
        let parts = AxiolidGeometry::new()
            .with_mesh(id("rest"), mesh(rest))
            .with_mesh(id("last"), mesh(&[*last]))
            .with_mesh(id("other"), mesh(&other));
        let whole = parts.compose(&[id("rest"), id("last")]).unwrap();
        let parts = parts.with_composed_body(id("one"), whole);
        for (label, geometry) in [("exact", exact), ("tessellated", near), ("parts", parts)] {
            let measured =
                pair_of(geometry).unwrap_or_else(|| panic!("{round} {label}: {one:?} {other:?}"));
            for ((lower, upper), expected) in measured.into_iter().zip(expected) {
                assert!(
                    lower <= expected + 1e-12 && expected <= upper + 1e-12,
                    "{round} {label}: {expected} not in [{lower}, {upper}] of {one:?} {other:?}"
                );
            }
            let width = measured[0].1 - measured[0].0;
            if one.len() == 2 && other.len() == 1 && label != "tessellated" {
                chains += 1;
                assert!(
                    width < 1e-6,
                    "{round} {label}: {measured:?} of {one:?} {other:?}"
                );
            } else if label == "exact" && width >= 1e-6 {
                wide += 1;
            }
        }
    }
    assert!(chains > 10 && wide > 0, "{chains} {wide}");
}
