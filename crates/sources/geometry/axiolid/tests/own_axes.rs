//! `thickness` and `length` along a body's own axes and its placement's,
//! over real Axiolid geometry (#522).

mod invented;

use std::collections::BTreeMap;
use std::sync::Arc;

use axioval_axiolid::{AxiolidGeometry, AxiolidPlanSpanService, AxiolidVerticalExtentService};
use axioval_engine::{
    MetricDirection, MetricFrame, MetricPoint, ObjectFrame, ObjectFrameError, ObjectFrameService,
    ObjectFrameServiceHandle, ObjectFront, PlanSpanServiceHandle, PropertyResolution,
    ServiceRegistry, SourceSnapshot, VerticalExtentServiceHandle, measured_value,
};
use axioval_ir::{Evidence, ObjectId, Project, PropertyValue, SourceId};
use invented::{AS_WRITTEN, FAR, Placed, Rings, loft, random, rectangle};

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// Placements turned in plan by a unit direction each.
struct Frames(Vec<SourceSnapshot>, BTreeMap<ObjectId, (f64, f64)>);

impl ObjectFrameService for Frames {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.0
    }

    fn object_frame(&self, object: &ObjectId) -> Result<ObjectFrame, ObjectFrameError> {
        let (c, s) = self.1[object];
        let axis = |vector| MetricDirection::try_new(vector).unwrap();
        ObjectFrame::try_new(
            object.clone(),
            MetricFrame::try_new(
                MetricPoint::try_new(object.clone(), [0.0; 3]).unwrap(),
                axis([c, s, 0.0]),
                axis([-s, c, 0.0]),
                axis([0.0, 0.0, 1.0]),
            )
            .unwrap(),
            ObjectFront::NotStated,
            Evidence::exact(source(), format!("placement:{}", object.local_id)),
        )
    }
}

/// A wall over `plan`, 2.5 m high, its coordinates `placed` and its
/// placement turned by `frame`.
fn wall(plan: Vec<[f64; 2]>, placed: Placed, frame: (f64, f64)) -> ServiceRegistry {
    body(&[(plan.clone(), 0.0), (plan, 2.5)], placed, frame)
}

/// A wall through plan `rings` at their elevations, as [`wall`].
fn body(rings: &[(Vec<[f64; 2]>, f64)], placed: Placed, frame: (f64, f64)) -> ServiceRegistry {
    let mesh = placed.place(loft(rings));
    // A host declares a mesh far out within the rounding of its placement.
    let geometry = if placed.at == FAR {
        AxiolidGeometry::new().with_tessellated_mesh(id("w"), mesh, FAR_ROUNDING)
    } else {
        AxiolidGeometry::new().with_mesh(id("w"), mesh)
    };
    let snapshots = vec![SourceSnapshot::try_new(source(), "r1", "sha256:1").unwrap()];
    let mut services = ServiceRegistry::new();
    services
        .register(ObjectFrameServiceHandle::new(Arc::new(Frames(
            snapshots,
            BTreeMap::from([(id("w"), frame)]),
        ))))
        .unwrap();
    services
        .register(VerticalExtentServiceHandle::new(Arc::new(
            AxiolidVerticalExtentService::new(geometry.clone()),
        )))
        .unwrap();
    services
        .register(PlanSpanServiceHandle::new(Arc::new(
            AxiolidPlanSpanService::new(geometry, source()),
        )))
        .unwrap();
    services
}

/// The value `name` of the wall as `(lower, upper)` metres.
fn read(services: &ServiceRegistry, name: &str) -> Result<(f64, f64), String> {
    let project = Project::default();
    match measured_value(services, &project, &id("w"), name).map_err(|error| error.to_string())? {
        PropertyResolution::Present(resolved) => match resolved.property().value() {
            PropertyValue::Quantity { value, .. } => Ok((*value, *value)),
            PropertyValue::Measured { lower, upper, .. } => Ok((*lower, *upper)),
            other => panic!("{other:?}"),
        },
        other @ PropertyResolution::Absent(_) => panic!("{other:?}"),
    }
}

/// `value` lies in the interval, which is no wider than `within`.
fn holds(read: Result<(f64, f64), String>, value: f64, within: f64) {
    let (lower, upper) = read.unwrap();
    assert!(
        lower <= value + 1e-12 && value - 1e-12 <= upper && upper - lower <= within,
        "{value}: {lower}..{upper}"
    );
}

fn turned(degrees: f64) -> (f64, f64) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    (cos, sin)
}

#[test]
fn a_wall_written_turned_has_its_thickness_across_itself_only() {
    let plan = || rectangle([0.0, 4.0], [3.0, 3.2]);
    let written = |turn, frame| wall(plan(), Placed { turn, ..AS_WRITTEN }, frame);
    let straight = (1.0, 0.0);
    // Square, and turned with its placement: every choice agrees.
    for turn in [straight, turned(28.0)] {
        let services = written(turn, turn);
        for name in ["thickness;direction=own_y", "thickness;direction=across"] {
            holds(read(&services, name), 0.2, 1e-7);
        }
        for name in ["length", "length;axis=along", "thickness;direction=along"] {
            holds(read(&services, name), 4.0, 1e-7);
        }
        holds(read(&services, "length;axis=across"), 0.2, 1e-7);
    }
    // Turned in its coordinates alone.
    let services = written(turned(28.0), straight);
    holds(read(&services, "thickness;direction=across"), 0.2, 1e-7);
    holds(read(&services, "length;axis=along"), 4.0, 1e-7);
    for (name, instead) in [
        ("thickness;direction=own_y", "`direction=across`"),
        ("thickness;direction=own_x", "`direction=across`"),
        ("length", "`axis=along`"),
        ("length;axis=own_y", "`axis=along`"),
    ] {
        let refused = read(&services, name).unwrap_err();
        assert!(
            refused.contains("28.00°") && refused.contains(instead) && refused.contains("model/w"),
            "{name}: {refused}"
        );
    }
    // What states no claim on the wall's own axes is measured as asked.
    holds(
        read(&services, "extent;axis=own_y"),
        4.0 * turned(28.0).1 + 0.2 * turned(28.0).0,
        1e-7,
    );
    holds(
        read(&services, "thickness;direction=y"),
        0.2 / turned(28.0).0,
        1e-7,
    );
    holds(read(&services, "thickness;direction=own_z"), 2.5, 1e-7);
}

/// A body drawn along its placement keeps its values though its least
/// rectangle lies along a slanted face.
#[test]
fn a_tapered_wall_keeps_the_axes_it_was_drawn_in() {
    for taper in [0.05, 0.15, 0.3] {
        let plan = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 0.2 + taper], [0.0, 0.2]];
        let services = wall(plan, AS_WRITTEN, (1.0, 0.0));
        holds(read(&services, "length"), 4.0, 1e-7);
        let (lower, upper) = read(&services, "thickness;direction=own_y").unwrap();
        assert!(
            (lower - 0.2).abs() < 1e-7 && (upper - 0.2 - taper).abs() < 1e-7,
            "{taper}: {lower}..{upper}"
        );
    }
}

/// A square pier has no one axis across it, and keeps its own axes'.
#[test]
fn a_square_pier_is_refused_across_and_read_along_its_placement() {
    let services = wall(rectangle([0.0, 0.4], [0.0, 0.4]), AS_WRITTEN, (1.0, 0.0));
    let refused = read(&services, "thickness;direction=across").unwrap_err();
    assert!(refused.contains("too close to equal"), "{refused}");
    holds(read(&services, "thickness;direction=own_y"), 0.4, 1e-7);
}

const PLACES: [[f64; 3]; 3] = [[0.0; 3], [37.0, -12.0, 3.1], FAR];

/// Sixteen machine epsilons of the largest coordinate at [`FAR`].
const FAR_ROUNDING: f64 = 16.0 * f64::EPSILON * 5_653_010.0;

/// 5,650 km from the origin a wall is as thick and as long as at it, to the
/// rounding of its coordinates (#523).
#[test]
fn a_wall_far_out_is_as_thick_as_at_the_origin() {
    for turn in [(1.0, 0.0), turned(28.0)] {
        let placed = Placed {
            turn,
            at: FAR,
            ..AS_WRITTEN
        };
        let services = wall(rectangle([0.0, 4.0], [3.0, 3.2]), placed, turn);
        for (name, value) in [
            ("thickness;direction=own_y", 0.2),
            ("thickness;direction=across", 0.2),
            ("thickness;direction=own_z", 2.5),
            ("length", 4.0),
            ("length;axis=along", 4.0),
        ] {
            holds(read(&services, name), value, 1e-6);
        }
        // The rounding is declared, never presented as exact.
        let (lower, upper) = read(&services, "thickness;direction=across").unwrap();
        assert!(upper - lower >= 2.0 * FAR_ROUNDING);
    }
}

/// Walls of invented sizes, end cuts, turns and rounding under placements
/// turned by another angle: across and along are the construction's, and an
/// own axis is the construction's or refused, never another number.
#[test]
fn a_sweep_of_turned_walls_is_measured_along_its_own_axes() {
    let mut refusals = 0;
    for case in 0..1500_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let (length, thickness) = (within(1.5, 9.0), within(0.05, 0.5));
        // A cut steeper than 60 degrees off the faces is no face along them.
        let cut = if case % 2 == 0 {
            0.0
        } else {
            within(0.0, 0.5) * thickness
        };
        let plan = vec![
            [0.0, 0.0],
            [length, 0.0],
            [length - cut, thickness],
            [0.0, thickness],
        ];
        let turn = [0.0, 28.0, 45.0, 90.0, within(0.0, 360.0)][usize::try_from(case % 5).unwrap()];
        let off =
            [0.0, 0.0, 90.0, 0.01, within(-90.0, 90.0)][usize::try_from(case / 5 % 5).unwrap()];
        let placed = Placed {
            turn: turned(turn),
            at: PLACES[usize::try_from(case / 25).unwrap() % PLACES.len()],
            noise: [0.0, 5e-9, 5e-8][usize::try_from(case / 50 % 3).unwrap()],
            seed: case,
        };
        let services = wall(plan, placed, turned(turn + off));
        // Rounded corners leave the axes open, and with them each extent.
        let near = if placed.noise > 0.0 {
            5e-5
        } else if placed.at == FAR {
            1e-6
        } else {
            1e-7
        };
        holds_near(
            read(&services, "thickness;direction=across"),
            thickness,
            near,
        );
        holds_near(read(&services, "length;axis=along"), length, near);
        // Within a hundredth of a degree or a quarter turn it is the body's.
        let rest = f64::abs(off % 90.0);
        let (own, length_name) = if (off.abs() - 90.0).abs() < 0.05 {
            ("thickness;direction=own_x", "length;axis=own_y")
        } else {
            ("thickness;direction=own_y", "length;axis=own_x")
        };
        if rest.min(90.0 - rest) <= 0.011 {
            let lean = 0.011_f64.to_radians();
            holds_near(read(&services, own), thickness, near + lean * lean);
            holds_near(
                read(&services, length_name),
                length,
                near + lean * thickness,
            );
        } else {
            assert!(read(&services, own).is_err(), "{case} {off}");
            assert!(read(&services, length_name).is_err(), "{case} {off}");
            refusals += 1;
        }
    }
    assert!(refusals > 200, "{refusals}");
}

/// Both ends of the interval lie within `near` of `value`.
fn holds_near(read: Result<(f64, f64), String>, value: f64, near: f64) {
    let (lower, upper) = read.unwrap();
    assert!(
        (lower - value).abs() <= near && (upper - value).abs() <= near,
        "{value}: {lower}..{upper}"
    );
}

/// A wall is as thick as between its two long faces, whatever its ends are
/// cut to (#540).
#[test]
fn a_mitred_wall_is_as_thick_as_between_its_long_faces() {
    for (degrees, noise, at) in [
        (0.0, 0.0, [0.0; 3]),
        (28.0, 0.0, [0.0; 3]),
        (28.0, 5e-9, [37.0, -12.0, 3.1]),
        (28.0, 5e-9, FAR),
    ] {
        let placed = Placed {
            turn: turned(degrees),
            at,
            noise,
            seed: 5,
        };
        for (left, right) in [
            (0.0, 0.2),
            (0.2, 0.2),
            (-0.2, 0.2),
            (0.0, 0.1),
            (0.35, -0.5),
        ] {
            let plan = vec![[0.0, 0.0], [4.0, 0.0], [4.0 - right, 0.2], [left, 0.2]];
            let services = wall(plan, placed, turned(degrees));
            for direction in ["across", "own_y"] {
                holds_near(
                    read(&services, &format!("thickness;direction={direction}")),
                    0.2,
                    1e-6,
                );
            }
        }
        // An end cut to a point.
        let plan = vec![[0.0, 0.0], [4.0, 0.0], [4.15, 0.1], [4.0, 0.2], [0.0, 0.2]];
        let services = wall(plan, placed, turned(degrees));
        holds_near(read(&services, "thickness;direction=across"), 0.2, 1e-6);
    }
}

/// A mitred wall over a plan with `niche` cut 0.05 m into its `+` face, from
/// `low` to `high` along it, over the height between `z0` and `z1`.
fn niched([low, high]: [f64; 2], [z0, z1]: [f64; 2]) -> Rings {
    let ring = |depth: f64| {
        vec![
            [0.0, 0.0],
            [4.0, 0.0],
            [3.8, 0.2],
            [high, 0.2],
            [high, 0.2 - depth],
            [low, 0.2 - depth],
            [low, 0.2],
            [0.0, 0.2],
        ]
    };
    let lean = 1e-4;
    vec![
        (ring(1e-3), 0.0),
        (ring(1e-3), z0),
        (ring(0.05), z0 + lean),
        (ring(0.05), z1 - lean),
        (ring(1e-3), z1),
        (ring(1e-3), 2.5),
    ]
}

/// Where a mitred wall is thinner along its length it says so: a taper, a
/// niche in its middle, and one that reaches to where its end cut begins.
#[test]
fn a_mitred_wall_thinner_somewhere_is_not_read_as_equally_thick() {
    for degrees in [0.0, 28.0] {
        let placed = Placed {
            turn: turned(degrees),
            ..AS_WRITTEN
        };
        let taper = vec![[0.0, 0.0], [4.0, 0.0], [3.8, 0.19], [0.0, 0.2]];
        let (lower, _) = read(
            &wall(taper, placed, turned(degrees)),
            "thickness;direction=across",
        )
        .unwrap();
        assert!(lower < 0.191, "{lower}");
        for along in [[1.0, 2.0], [3.0, 3.7999]] {
            let services = body(&niched(along, [0.8, 1.6]), placed, turned(degrees));
            let (lower, upper) = read(&services, "thickness;direction=across").unwrap();
            assert!(
                lower < 0.1501 && (upper - 0.2).abs() < 1e-6,
                "{along:?}: {lower}..{upper}"
            );
        }
    }
}

/// Walls of invented sizes with invented end cuts, turns and rounding: a
/// wall equally thick reads its thickness, and one with a step in its face,
/// however near its end, never reads that alone.
#[test]
fn a_sweep_of_mitred_walls_reads_their_thickness() {
    let (mut whole, mut stepped) = (0, 0);
    for case in 0..900_u64 {
        let mut state = case.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let mut within =
            |low: f64, high: f64| low + (high - low) * 0.5 * (1.0 + random(&mut state));
        let (length, thickness) = (within(2.5, 9.0), within(0.05, 0.4));
        let (left, right) = (within(-1.5, 1.5), within(-1.5, 1.5));
        let degrees = within(0.0, 360.0);
        let noise = [0.0, 5e-9, 2e-8][usize::try_from(case % 3).unwrap()];
        let placed = Placed {
            turn: turned(degrees),
            at: PLACES[usize::try_from(case / 3).unwrap() % PLACES.len()],
            noise,
            seed: case,
        };
        let (start, end) = (left * thickness, length - right * thickness);
        let depth = within(0.02, 0.5) * thickness;
        let from = start.max(0.0) + within(0.01, 0.6) * (end - start.max(0.0));
        let step = case % 2 == 1;
        let plan = if step {
            vec![
                [0.0, 0.0],
                [length, 0.0],
                [end, thickness],
                [from, thickness],
                [from, thickness - depth],
                [start, thickness - depth],
            ]
        } else {
            vec![
                [0.0, 0.0],
                [length, 0.0],
                [end, thickness],
                [start, thickness],
            ]
        };
        let read = read(
            &wall(plan, placed, turned(degrees)),
            "thickness;direction=across",
        );
        if step {
            let (lower, _) = read.unwrap();
            assert!(
                lower <= thickness - depth + 1e-5,
                "{case}: {lower} {thickness} {depth}"
            );
            stepped += 1;
        } else {
            holds_near(read, thickness, if noise > 0.0 { 1e-4 } else { 5e-6 });
            whole += 1;
        }
    }
    assert!(whole == 450 && stepped == 450);
}
