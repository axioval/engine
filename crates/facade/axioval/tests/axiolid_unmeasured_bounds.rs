//! Measured values beside a body the host could only bound (engine#507):
//! whatever is decided is what is measured with the body itself, and
//! whatever is not names the body.
#![cfg(feature = "axiolid")]
#![allow(missing_docs)]

use std::sync::Arc;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval::axiolid::{
    AxiolidFacadeAreaService, AxiolidGeometry, AxiolidPlanAreaService, AxiolidProximityService,
    AxiolidSightService, AxiolidVerticalExtentService,
};
use axioval::engine::{
    CapabilityRegistry, FacadeAreaServiceHandle, PlanAreaServiceHandle, PropertyResolution,
    ProximityServiceHandle, ServiceRegistry, SightServiceHandle, VerticalExtentServiceHandle,
    measured_value,
};
use axioval::ir::{Object, ObjectId, Project, PropertyValue, SourceId};

const BODY: &str = "body";

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "model").unwrap(), local).unwrap()
}

fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
    let points = (0..8)
        .map(|corner| {
            let at = |axis: usize| {
                if (corner >> axis) & 1 == 1 {
                    max[axis]
                } else {
                    min[axis]
                }
            };
            Point3::new(at(0), at(1), at(2))
        })
        .collect();
    TriMesh::new(
        points,
        vec![
            0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4,
            6, 1, 3, 5, 3, 7, 5,
        ],
    )
}

/// A deterministic stream of values in `[0, 1)`.
struct Draw(u64);

impl Draw {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let share = f64::from(u32::try_from(self.0 >> 33).unwrap()) / f64::from(1_u32 << 31);
        low + (high - low) * share
    }

    /// One of `count` steps.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn pick(&mut self, count: u32) -> usize {
        self.between(0.0, f64::from(count)) as usize
    }
}

/// The plan turned by a cosine and sine, then moved.
#[derive(Clone, Copy)]
struct Placed {
    cos: f64,
    sin: f64,
    origin: [f64; 2],
}

impl Placed {
    fn of(round: usize) -> Self {
        let (cos, sin) = [(1.0, 0.0), (0.75_f64.sqrt(), 0.5), (0.6, 0.8), (1.0, 0.0)][round % 4];
        let origin = [[0.0, 0.0], [600_000.0, 5_600_000.0], [-40.0, 25.0]][round % 3];
        Self { cos, sin, origin }
    }

    fn place(self, mut mesh: TriMesh) -> TriMesh {
        for point in &mut mesh.positions {
            *point = Point3::new(
                point.x * self.cos - point.y * self.sin + self.origin[0],
                point.x * self.sin + point.y * self.cos + self.origin[1],
                point.z,
            );
        }
        mesh
    }
}

/// The box around `mesh`, grown by `loose` metres.
fn around(mesh: &TriMesh, loose: f64) -> ([f64; 3], [f64; 3]) {
    let extreme = |axis: usize, sign: f64| {
        sign * (mesh
            .positions
            .iter()
            .map(|point| sign * point.to_array()[axis])
            .fold(f64::NEG_INFINITY, f64::max)
            + loose)
    };
    (
        std::array::from_fn(|axis| extreme(axis, -1.0)),
        std::array::from_fn(|axis| extreme(axis, 1.0)),
    )
}

/// `bodies` as `(name, kind, mesh)` in one project, measured by Axiolid,
/// the kind `space` declared as spaces.
fn session(
    bodies: &[(&str, &str, TriMesh)],
    bound: Option<&[([f64; 3], [f64; 3])]>,
) -> (Project, ServiceRegistry) {
    let project = Project::new(
        bodies
            .iter()
            .map(|(name, kind, _)| Object::new(id(name), *kind))
            .collect(),
    )
    .unwrap();
    let mut geometry = AxiolidGeometry::new();
    for (name, _, mesh) in bodies {
        geometry = match bound {
            Some(boxes) if *name == BODY => geometry
                .with_unmeasured(id(name), "refused")
                .with_unmeasured_bounds(id(name), boxes.to_vec()),
            _ => geometry.with_mesh(id(name), mesh.clone()),
        };
    }
    let mut facades = AxiolidFacadeAreaService::new(geometry.clone());
    for (name, _, _) in bodies.iter().filter(|(_, kind, _)| *kind == "space") {
        facades = facades.with_space(id(name));
    }
    let source = SourceId::new("cad", "model").unwrap();
    let mut services = ServiceRegistry::new();
    services
        .register(FacadeAreaServiceHandle::new(Arc::new(facades)))
        .unwrap();
    services
        .register(SightServiceHandle::new(Arc::new(AxiolidSightService::new(
            geometry.clone(),
        ))))
        .unwrap();
    services
        .register(PlanAreaServiceHandle::new(Arc::new(
            AxiolidPlanAreaService::new(geometry.clone(), source),
        )))
        .unwrap();
    services
        .register(ProximityServiceHandle::new(Arc::new(
            AxiolidProximityService::new(geometry.clone()),
        )))
        .unwrap();
    services
        .register(VerticalExtentServiceHandle::new(Arc::new(
            AxiolidVerticalExtentService::new(geometry),
        )))
        .unwrap();
    axioval::rules::register_builtins(CapabilityRegistry::new())
        .unwrap()
        .install_measured(&mut services, &project);
    (project, services)
}

/// A value's bounds, `None` where it is absent, or why it is undecided.
fn value(
    (project, services): &(Project, ServiceRegistry),
    object: &str,
    name: &str,
) -> Result<Option<(f64, f64)>, String> {
    match measured_value(services, project, &id(object), name) {
        Ok(PropertyResolution::Present(resolved)) => match resolved.into_property().value {
            PropertyValue::Quantity { value, .. } => Ok(Some((value, value))),
            PropertyValue::Measured { lower, upper, .. } => Ok(Some((lower, upper))),
            other => panic!("{other:?}"),
        },
        Ok(PropertyResolution::Absent(_)) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

const DISTANCE: &str = "stack_distance;measure=top_to_top;slabs=slab;ratio=0.5";
const PREVAILING: &str = "stack_prevailing;measure=top_to_top;slabs=slab;ratio=0.5";

/// Three slabs 3 m apart, and a bounded one within `min` and `max`.
fn stack_beside(min: [f64; 3], max: [f64; 3]) -> (Project, ServiceRegistry) {
    let slab = |bottom: f64| cuboid([0.0, 0.0, bottom], [10.0, 8.0, bottom + 0.2]);
    session(
        &[
            ("s1", "slab", slab(0.0)),
            ("s2", "slab", slab(3.0)),
            ("s3", "slab", slab(6.0)),
            (BODY, "slab", cuboid(min, max)),
        ],
        Some(&[(min, max)]),
    )
}

#[test]
fn an_unmeasured_slab_leaves_open_only_the_stacks_it_may_belong_to() {
    let near = |found: Result<Option<(f64, f64)>, String>, expected: f64| {
        let (lower, upper) = found.unwrap().unwrap();
        assert!(lower <= expected + 1e-9 && expected <= upper + 1e-9);
    };
    let named = |found: Result<Option<(f64, f64)>, String>| {
        let why = found.unwrap_err();
        assert!(why.contains(&id(BODY).to_string()), "{why}");
    };
    // Beside the stack it changes nothing, whatever its elevation.
    let beside = stack_beside([10.0, 0.0, 2.0], [20.0, 8.0, 7.0]);
    near(value(&beside, "s1", DISTANCE), 3.0);
    near(value(&beside, "s2", DISTANCE), 3.0);
    near(value(&beside, "s1", PREVAILING), 3.0);
    assert_eq!(value(&beside, "s3", DISTANCE), Ok(None));
    named(value(&beside, BODY, DISTANCE));
    // Between the two upper slabs it comes next to the middle one alone,
    // but may share any distance of the stack.
    let between = stack_beside([2.0, 2.0, 4.0], [5.0, 5.0, 4.5]);
    near(value(&between, "s1", DISTANCE), 3.0);
    named(value(&between, "s2", DISTANCE));
    assert_eq!(value(&between, "s3", DISTANCE), Ok(None));
    named(value(&between, "s1", PREVAILING));
    // Above them all it may be next to the topmost.
    let above = stack_beside([2.0, 2.0, 7.0], [5.0, 5.0, 8.0]);
    near(value(&above, "s2", DISTANCE), 3.0);
    named(value(&above, "s3", DISTANCE));
    // Reaching the elevation of a top, it may come before or after it.
    let level = stack_beside([2.0, 2.0, 0.1], [5.0, 5.0, 0.2]);
    named(value(&level, "s1", DISTANCE));
    near(value(&level, "s2", DISTANCE), 3.0);
}

#[test]
fn decided_stacks_agree_with_the_measured_slab() {
    let mut draw = Draw(507);
    let names = ["a", "b", "c", "d", "e"];
    let (mut decided, mut open) = ([0, 0], 0);
    for round in 0..100 {
        let placed = Placed::of(round);
        // Slabs of a grid of plans and elevations, so tops tie and plans
        // abut or coincide often.
        let mut slab = |small: bool| {
            let (x, y) = (
                [0.0, 2.0, 4.0, 9.0][draw.pick(4)],
                [0.0, 3.0, 7.0][draw.pick(3)],
            );
            let size = if small { draw.between(0.05, 3.0) } else { 4.0 };
            #[allow(clippy::cast_precision_loss)]
            let bottom = draw.pick(7) as f64;
            placed.place(cuboid(
                [x, y, bottom],
                [
                    x + size,
                    y + size,
                    bottom + 0.2 + 0.1 * draw.between(0.0, 1.0).round(),
                ],
            ))
        };
        let mut bodies: Vec<(&str, &str, TriMesh)> = names[..3 + round % 3]
            .iter()
            .map(|name| (*name, "slab", slab(false)))
            .collect();
        let mut body = slab(round % 2 == 0);
        let loose = [0.0, 0.0, 0.4][round % 3];
        let mut bound = vec![around(&body, loose)];
        if round % 4 == 1 {
            // A second part, high above the first.
            let mut part = slab(true);
            for point in &mut part.positions {
                point.z += 7.0;
            }
            bound.push(around(&part, loose));
            body.positions.extend(part.positions);
            body.indices
                .extend(part.indices.iter().map(|index| index + 8));
        }
        bodies.push((BODY, "slab", body));
        let truth = session(&bodies, None);
        let bounded = session(&bodies, Some(&bound));
        for (name, _, _) in &bodies[..bodies.len() - 1] {
            for (kind, measure) in [DISTANCE, PREVAILING].into_iter().enumerate() {
                match (value(&bounded, name, measure), value(&truth, name, measure)) {
                    (Err(why), known) => {
                        if why.contains(&id(BODY).to_string()) {
                            open += 1;
                        } else {
                            // Left open by the measured slabs alone.
                            assert!(known.is_err(), "round {round}, {name}: {why}, {known:?}");
                        }
                    }
                    (found, known) => {
                        decided[kind] += 1;
                        assert_eq!(found, known, "round {round}, {name}, {measure}");
                    }
                }
            }
        }
    }
    assert!(
        decided[0] > 100 && decided[1] > 70 && open > 40,
        "{decided:?} {open}"
    );
}

/// The direction a wall faces and the angle of what stands before it, with
/// a body somewhere about it: decided, they hold what is measured with it.
#[test]
fn decided_orientations_agree_with_the_measured_body() {
    let mut draw = Draw(73);
    let (mut decided, mut open) = ([0; 3], [0; 3]);
    for round in 0..140 {
        let placed = Placed::of(round);
        let (w, h) = (draw.between(2.0, 8.0), draw.between(2.2, 3.5));
        let size = [
            draw.between(0.1, 3.0),
            draw.between(0.1, 2.0),
            draw.between(0.1, 8.0),
        ];
        let mut min = [
            draw.between(-4.0, w + 1.0),
            draw.between(-9.0, 3.0),
            draw.between(-1.0, h),
        ];
        match draw.pick(4) {
            // Flush with the outer face, or before a few of its probes.
            0 => min[1] = -0.3 - size[1],
            1 => min[1] = -0.6 - size[1],
            _ => {}
        }
        let far = draw.between(6.0, 25.0);
        let mut bodies: Vec<(&str, &str, TriMesh)> = [
            ("wall", "wall", cuboid([0.0, -0.3, 0.0], [w, 0.0, h])),
            ("room", "space", cuboid([0.0; 3], [w, 3.0, h])),
            (
                "block",
                "obstacle",
                cuboid(
                    [-5.0, -far - 4.0, 0.0],
                    [w + 5.0, -far, draw.between(1.0, 15.0)],
                ),
            ),
        ]
        .into_iter()
        .map(|(name, kind, mesh)| (name, kind, placed.place(mesh)))
        .collect();
        if round % 5 == 0 {
            // Without its room the wall looks out both ways.
            bodies.remove(1);
        }
        let body = placed.place(cuboid(
            min,
            std::array::from_fn(|axis| min[axis] + size[axis]),
        ));
        let bound = around(&body, [0.0, 0.2][round % 2]);
        let kind = if round % 6 == 0 { "space" } else { "obstacle" };
        bodies.push((BODY, kind, body));
        let truth = session(&bodies, None);
        let bounded = session(&bodies, Some(&[bound]));
        for (at, name) in [
            "azimuth;reference=project_north",
            "tilt",
            "obstruction_angle;obstacles=obstacle;sector=90",
        ]
        .into_iter()
        .enumerate()
        {
            match (value(&bounded, "wall", name), value(&truth, "wall", name)) {
                (Ok(found), known) => {
                    decided[at] += 1;
                    let ((low, high), (least, most)) = (found.unwrap(), known.unwrap().unwrap());
                    assert!(
                        low <= least && most <= high && high - low <= most - least + 1e-12,
                        "round {round}, {name}: [{low}, {high}] against [{least}, {most}]"
                    );
                }
                (Err(why), known) => {
                    if why.contains(&id(BODY).to_string()) {
                        open[at] += 1;
                    } else {
                        assert!(known.is_err(), "round {round}: {why}, {known:?}");
                    }
                }
            }
        }
    }
    assert!(
        decided.iter().all(|count| *count > 30) && open.iter().all(|count| *count > 10),
        "{decided:?} {open:?}"
    );
}
