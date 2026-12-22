//! Footprints of bodies whose corners rounded by nanometres (#540).

mod invented;

use axioval_axiolid::{AxiolidGeometry, AxiolidPlanAreaService, AxiolidPlanSpanService};
use axioval_engine::{DerivationStore, PlanAreaService, PlanSpan, PlanSpanService};
use axioval_ir::{ObjectId, SourceId};
use invented::{AS_WRITTEN, FAR, Placed, loft, prism, random, rectangle};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

fn turned(degrees: f64) -> (f64, f64) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (cos, sin)
}

/// Sixteen machine epsilons of the largest coordinate at [`FAR`]: what a
/// host declares of a body placed there.
const FAR_ROUNDING: f64 = 16.0 * f64::EPSILON * 5_653_010.0;

fn areas(bodies: Vec<(&str, axiolid_mesh::TriMesh)>, far: bool) -> AxiolidPlanAreaService {
    let geometry = bodies
        .into_iter()
        .fold(AxiolidGeometry::new(), |geometry, (name, mesh)| {
            if far {
                geometry.with_tessellated_mesh(id(name), mesh, FAR_ROUNDING)
            } else {
                geometry.with_mesh(id(name), mesh)
            }
        });
    AxiolidPlanAreaService::new(geometry, source())
}

/// The wall of #524, 4.00 m by 0.20 m, turned by 28 degrees with 5 nm of
/// noise: whichever way the noise falls, its area and its perimeter hold the
/// exact ones, and neither is stated as exact.
#[test]
fn a_turned_wall_with_rounded_corners_has_its_area_and_perimeter() {
    for seed in 0..40 {
        for pierced in [false, true] {
            let placed = Placed {
                turn: turned(28.0),
                noise: 5e-9,
                seed,
                ..AS_WRITTEN
            };
            let mesh = placed.place(prism(
                rectangle([0.0, 4.0], [3.0, 3.2]),
                [0.0, 2.5],
                pierced,
            ));
            let areas = areas(vec![("w", mesh)], false);
            let area = areas.measure_footprint(&id("w")).unwrap();
            let perimeter = areas.measure_footprint_perimeter(&id("w")).unwrap();
            assert!(!area.is_exact());
            assert!(!perimeter.evidence().exact);
            holds(
                (area.lower_square_metres(), area.upper_square_metres()),
                0.8,
                3e-5,
                "area",
            );
            holds(
                (perimeter.lower_metres(), perimeter.upper_metres()),
                8.4,
                1e-4,
                "perimeter",
            );
        }
    }
}

/// `value` lies in the interval, which is no wider than `within`.
fn holds((lower, upper): (f64, f64), value: f64, within: f64, what: &str) {
    assert!(
        lower <= value && value <= upper && upper - lower <= within,
        "{what} {value}: {:e} {:e}",
        lower - value,
        upper - value
    );
}

/// Corners as they were written, though turned, keep the footprint exact.
#[test]
fn a_turned_wall_with_corners_as_written_stays_exact() {
    for degrees in [0.0, 28.0, 45.0] {
        let placed = Placed {
            turn: turned(degrees),
            at: [12.0, -3.0, 1.0],
            ..AS_WRITTEN
        };
        let mesh = placed.place(prism(rectangle([0.0, 4.0], [3.0, 3.2]), [0.0, 2.5], true));
        let areas = areas(vec![("w", mesh)], false);
        assert!(areas.measure_footprint(&id("w")).unwrap().is_exact());
    }
}

/// The area and the perimeter of a plan ring.
fn measures(ring: &[[f64; 2]]) -> (f64, f64) {
    let (mut area, mut perimeter) = (0.0, 0.0);
    for (index, a) in ring.iter().enumerate() {
        let b = ring[(index + 1) % ring.len()];
        area += 0.5 * (a[0] * b[1] - b[0] * a[1]);
        perimeter += (b[0] - a[0]).hypot(b[1] - a[1]);
    }
    (area, perimeter)
}

/// Plans of invented bodies, some with corners in the middle of a side and
/// some widening upwards, so that their rings differ by elevation.
fn shape(case: u64, state: &mut u64) -> Vec<(Vec<[f64; 2]>, f64)> {
    let mut within = |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(state));
    let (l, t) = (within(1.5, 9.0), within(0.05, 0.6));
    let height = within(0.5, 4.0);
    let mid = within(0.2, 0.8) * l;
    let plan = match case % 6 {
        0 => rectangle([0.0, l], [0.0, t]),
        1 => vec![[0.0, 0.0], [l, 0.0], [l - t, t], [t, t]],
        // A corner of a neighbour's in the middle of either long side.
        2 => vec![[0.0, 0.0], [mid, 0.0], [l, 0.0], [l, t], [mid, t], [0.0, t]],
        3 => vec![[0.0, 0.0], [l, 0.0], [l, t], [t, t], [t, l], [0.0, l]],
        // A slit two millimetres wide.
        4 => vec![
            [0.0, 0.0],
            [l, 0.0],
            [l, 1.0],
            [mid + 0.002, 1.0],
            [mid + 0.002, 0.1],
            [mid, 0.1],
            [mid, 1.0],
            [0.0, 1.0],
        ],
        _ => (0..9)
            .map(|k| (std::f64::consts::TAU * f64::from(k) / 9.0).sin_cos())
            .map(|(y, x)| [l * x, l * y])
            .collect(),
    };
    let mut rings = vec![(plan.clone(), 0.0)];
    for share in [0.3, 0.7] {
        if case % 4 > 1 {
            rings.push((plan.clone(), share * height));
        }
    }
    rings.push((plan, height));
    rings
}

/// Bodies of invented shapes, turns, places and noise: every area and
/// perimeter measured holds the construction's.
#[test]
fn a_sweep_of_rounded_bodies_holds_their_areas_and_perimeters() {
    let mut measured = 0;
    for case in 0..3000_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let rings = shape(case, &mut state);
        let (area, perimeter) = measures(&rings[0].0);
        let placed = Placed {
            turn: [
                turned(28.0),
                (0.6, 0.8),
                turned(30.0),
                turned(180.0 * random(&mut state)),
            ][usize::try_from(case / 6 % 4).unwrap()],
            at: [[0.0; 3], [37.0, -12.0, 3.1], FAR][usize::try_from(case / 24 % 3).unwrap()],
            noise: [1e-10, 5e-9, 5e-8, 2e-8][usize::try_from(case / 72 % 4).unwrap()],
            seed: case,
        };
        let areas = areas(vec![("w", placed.place(loft(&rings)))], placed.at == FAR);
        for (value, read) in [
            (
                area,
                areas
                    .measure_footprint(&id("w"))
                    .map(|a| (a.lower_square_metres(), a.upper_square_metres())),
            ),
            (
                perimeter,
                areas
                    .measure_footprint_perimeter(&id("w"))
                    .map(|p| (p.lower_metres(), p.upper_metres())),
            ),
        ] {
            let read = read.unwrap_or_else(|error| panic!("{case} {placed:?}: {error}"));
            holds(read, value, 2e-3, &format!("{case} {placed:?}"));
            measured += 1;
        }
    }
    assert_eq!(measured, 6000);
}

/// A chamber open to the outside by a slit hardly wider than the rounding of
/// the coordinates may be closed off or not: the outline's length is then
/// unknown, or that of the open one, while the area is known either way.
#[test]
fn a_slit_as_narrow_as_the_rounding_leaves_the_perimeter_open() {
    let slit = 1.9e-6;
    let plan = || {
        vec![
            [0.0, 0.0],
            [4.0, 0.0],
            [4.0, 1.0],
            [2.0 + slit, 1.0],
            [2.0 + slit, 0.5],
            [2.3, 0.5],
            [2.3, 0.1],
            [1.7, 0.1],
            [1.7, 0.5],
            [2.0, 0.5],
            [2.0, 1.0],
            [0.0, 1.0],
        ]
    };
    let mut open = 0;
    for seed in 0..40 {
        let placed = Placed {
            turn: turned(28.0),
            noise: 2e-7,
            seed,
            ..AS_WRITTEN
        };
        let mesh = placed.place(prism(plan(), [0.0, 2.5], false));
        let areas = areas(vec![("w", mesh)], false);
        let area = areas.measure_footprint(&id("w")).unwrap();
        holds(
            (area.lower_square_metres(), area.upper_square_metres()),
            3.76,
            1e-4,
            "area",
        );
        match areas.measure_footprint_perimeter(&id("w")) {
            Ok(perimeter) => holds(
                (perimeter.lower_metres(), perimeter.upper_metres()),
                13.0,
                1e-3,
                "perimeter",
            ),
            Err(refused) => {
                let refused = refused.to_string();
                assert!(refused.contains("within the rounding"), "{refused}");
                open += 1;
            }
        }
    }
    assert!(open > 5, "{open}");
}

/// The overlap of two rounded bodies holds the construction's, whether they
/// share a strip, a face or nothing.
#[test]
fn rounded_bodies_overlap_by_what_they_share() {
    for seed in 0..60 {
        for (offset, shared) in [(3.0, 0.2), (4.0, 0.0), (5.0, 0.0), (0.0, 0.8)] {
            let placed = Placed {
                turn: turned(28.0),
                noise: 2e-8,
                seed,
                ..AS_WRITTEN
            };
            let wall = |x: f64| {
                placed.place(prism(
                    rectangle([x, x + 4.0], [3.0, 3.2]),
                    [0.0, 2.5],
                    seed % 2 == 0,
                ))
            };
            let areas = areas(vec![("a", wall(0.0)), ("b", wall(offset))], false);
            let overlap = areas.measure_plan_overlap(&id("a"), &id("b")).unwrap();
            let (lower, upper) = (overlap.lower_square_metres(), overlap.upper_square_metres());
            assert!(
                lower <= shared + 1e-6 && shared <= upper + 1e-6 && upper - lower <= 1e-4,
                "{seed} {offset}: {lower} {upper}"
            );
        }
    }
}

/// Spans between walls whose corners rounded hold the ones meant, kept in a
/// check's store as measured afresh: what settling the corners leaves open
/// is in the kept shape (#515).
#[test]
fn spans_between_rounded_walls_hold_the_ones_meant_kept_or_not() {
    let mut rounded = 0;
    for seed in 0..40 {
        let wall = |x: f64, more: u64| {
            Placed {
                turn: turned(28.0),
                noise: 5e-9,
                seed: seed + more,
                ..AS_WRITTEN
            }
            .place(prism(rectangle([x, x + 4.0], [3.0, 3.2]), [0.0, 2.5], true))
        };
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("a"), wall(0.0, 0))
            .with_mesh(id("b"), wall(10.0, 100));
        let service = AxiolidPlanSpanService::new(geometry, source());
        let measure = || {
            [PlanSpan::Centres, PlanSpan::Farthest]
                .map(|between| service.measure_span(&id("a"), &id("b"), between).unwrap())
        };
        let fresh = measure();
        for (length, meant) in fresh.iter().zip([10.0, 14.0_f64.hypot(0.2)]) {
            holds(
                (length.lower_metres() - 1e-7, length.upper_metres() + 1e-7),
                meant,
                1e-3,
                "span",
            );
            rounded += usize::from(!length.is_exact());
        }
        let store = DerivationStore::new();
        let _entered = store.enter();
        assert_eq!(measure(), fresh);
        assert_eq!(measure(), fresh);
    }
    assert!(rounded > 0, "no footprint was settled");
}
