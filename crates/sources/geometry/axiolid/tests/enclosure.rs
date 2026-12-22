//! Whether one body lies inside another, beside the distance between their
//! surfaces (#542): against the construction, over turned and far bodies,
//! exact, tessellated and built of parts, with cavities and several items.
#![allow(missing_docs, clippy::float_cmp, clippy::many_single_char_names)]

use std::f64::consts::{PI, TAU};

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidProximityService};
use axioval_engine::{
    BodyContainment, Enclosure, ProjectedDistanceEvidence, ProximityEvidence, ProximityRequest,
    ProximityService,
};
use axioval_ir::{ObjectId, SourceId};

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "model").unwrap(), local).unwrap()
}

/// A box by its least and greatest corner.
type Cuboid = ([f64; 3], [f64; 3]);

/// Turned by a cosine and sine about z and about x, then moved.
#[derive(Clone, Copy)]
struct Placement {
    z: (f64, f64),
    x: (f64, f64),
    origin: [f64; 3],
}

const HERE: Placement = Placement {
    z: (1.0, 0.0),
    x: (1.0, 0.0),
    origin: [0.0; 3],
};

fn placements() -> Vec<Placement> {
    let turns = [(1.0, 0.0), (0.6, 0.8), ((PI / 6.0).cos(), 0.5)];
    let origins = [
        [0.0; 3],
        [512.3, -77.7, 12.1],
        [3_512_345.678, 5_412_987.654, 118.4],
    ];
    let mut all = Vec::new();
    for z in turns {
        for x in [(1.0, 0.0), (0.8, -0.6)] {
            all.extend(origins.map(|origin| Placement { z, x, origin }));
        }
    }
    all
}

impl Placement {
    fn put(self, [x, y, z]: [f64; 3]) -> Point3 {
        let (y, z) = (y * self.x.0 - z * self.x.1, y * self.x.1 + z * self.x.0);
        let (x, y) = (x * self.z.0 - y * self.z.1, x * self.z.1 + y * self.z.0);
        Point3::new(x + self.origin[0], y + self.origin[1], z + self.origin[2])
    }
}

/// The items of a body side by side in one mesh.
#[derive(Default)]
struct Items {
    corners: Vec<[f64; 3]>,
    indices: Vec<u32>,
}

impl Items {
    fn base(&self) -> u32 {
        u32::try_from(self.corners.len()).unwrap()
    }

    /// A closed box, wound outward, or inward as a cavity.
    fn cuboid(mut self, (min, max): Cuboid, outward: bool) -> Self {
        let base = self.base();
        for corner in 0..8_usize {
            self.corners.push([0, 1, 2].map(|axis| {
                if corner >> axis & 1 == 0 {
                    min[axis]
                } else {
                    max[axis]
                }
            }));
        }
        for [a, b, c, d] in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            for [p, q, r] in [[a, b, c], [a, c, d]] {
                let face = if outward { [p, q, r] } else { [p, r, q] };
                self.indices.extend(face.map(|corner| corner + base));
            }
        }
        self
    }

    /// A round rod of `radius` along x in `sides` chords.
    fn rod(mut self, (from, to): (f64, f64), [y, z]: [f64; 2], radius: f64, sides: u32) -> Self {
        let base = self.base();
        for x in [from, to] {
            for side in 0..sides {
                let (sin, cos) = (TAU * f64::from(side) / f64::from(sides)).sin_cos();
                self.corners.push([x, y + radius * cos, z + radius * sin]);
            }
        }
        self.corners.extend([[from, y, z], [to, y, z]]);
        let (near, far) = (base + 2 * sides, base + 2 * sides + 1);
        for side in 0..sides {
            let next = (side + 1) % sides;
            let (a, b) = (base + side, base + next);
            let (c, d) = (a + sides, b + sides);
            self.indices
                .extend([a, b, d, a, d, c, near, b, a, far, c, d]);
        }
        self
    }

    fn mesh(self, placement: Placement) -> TriMesh {
        TriMesh::new(
            self.corners
                .into_iter()
                .map(|corner| placement.put(corner))
                .collect(),
            self.indices,
        )
    }
}

fn boxes(items: &[Cuboid]) -> Items {
    items
        .iter()
        .fold(Items::default(), |items, item| items.cuboid(*item, true))
}

fn distance(geometry: &AxiolidGeometry, a: &str, b: &str) -> ProjectedDistanceEvidence {
    AxiolidProximityService::new(geometry.clone())
        .measure_distance(&ProximityRequest::try_new(id(a), id(b)).unwrap())
        .unwrap()
}

fn proximity(geometry: &AxiolidGeometry, a: &str, b: &str) -> ProximityEvidence {
    AxiolidProximityService::new(geometry.clone())
        .measure_proximity(&ProximityRequest::try_new(id(a), id(b)).unwrap())
        .unwrap()
}

const WALL: Cuboid = ([-2.0, -0.25, 0.0], [2.0, 0.25, 3.0]);
/// 0.2 m of wall around it.
const PIPE: Cuboid = ([-1.0, -0.05, 1.0], [1.0, 0.05, 1.1]);

/// #542: the pipe in the middle of a wall is 0.2 m from its surface and
/// inside it, whichever way round it is asked.
#[test]
fn a_pipe_in_a_wall_is_inside_it_and_as_far_from_its_surface() {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("wall"), boxes(&[WALL]).mesh(HERE))
        .with_mesh(id("pipe"), boxes(&[PIPE]).mesh(HERE));
    for (a, b, held) in [
        ("pipe", "wall", BodyContainment::SubjectInsideCounterpart),
        ("wall", "pipe", BodyContainment::CounterpartInsideSubject),
    ] {
        let measured = distance(&geometry, a, b);
        assert!((measured.interval_metres().0 - 0.2).abs() < 1e-12);
        assert_eq!(measured.enclosure(), Enclosure::Inside(held));
        assert!(measured.evidence().exact);
        assert!(
            measured
                .evidence()
                .locator
                .ends_with(&format!(":contained={held:?}")),
            "{}",
            measured.evidence().locator
        );
        assert_eq!(proximity(&geometry, a, b).containment(), Some(held));
    }
}

/// A body in a cavity, or in the room walls enclose, is not in the
/// material; one in the shell round the cavity is.
#[test]
fn a_cavity_is_not_inside() {
    let hollow = |placement| {
        boxes(&[([-2.0, -2.0, 0.0], [2.0, 2.0, 3.0])])
            .cuboid(([-1.5, -1.5, 0.5], [1.5, 1.5, 2.5]), false)
            .mesh(placement)
    };
    let ring = [
        ([-2.0, -2.0, 0.0], [2.0, -1.5, 3.0]),
        ([-2.0, 1.5, 0.0], [2.0, 2.0, 3.0]),
        ([-2.0, -1.5, 0.0], [-1.5, 1.5, 3.0]),
        ([1.5, -1.5, 0.0], [2.0, 1.5, 3.0]),
    ];
    let inside = Enclosure::Inside(BodyContainment::SubjectInsideCounterpart);
    for placement in placements() {
        let geometry = AxiolidGeometry::new()
            .with_mesh(id("hollow"), hollow(placement))
            .with_mesh(id("ring"), boxes(&ring).mesh(placement))
            .with_mesh(
                id("room"),
                boxes(&[([-0.5, -0.5, 1.0], [0.5, 0.5, 2.0])]).mesh(placement),
            )
            .with_mesh(
                id("shell"),
                boxes(&[([-0.5, -1.9, 1.0], [0.5, -1.6, 2.0])]).mesh(placement),
            )
            // One item in the cavity, one in the material.
            .with_mesh(
                id("both"),
                boxes(&[
                    ([-0.5, -0.5, 1.0], [0.5, 0.5, 2.0]),
                    ([-0.5, -1.9, 1.0], [0.5, -1.6, 2.0]),
                ])
                .mesh(placement),
            );
        for outer in ["hollow", "ring"] {
            let apart = distance(&geometry, "room", outer);
            assert_eq!(apart.enclosure(), Enclosure::Outside, "{outer}");
            assert!((apart.interval_metres().0 - 1.0).abs() < 0.5 + 1e-6);
            assert_eq!(proximity(&geometry, "room", outer).containment(), None);
            assert_eq!(distance(&geometry, "shell", outer).enclosure(), inside);
            let part = BodyContainment::SubjectPartInsideCounterpart;
            assert_eq!(
                distance(&geometry, "both", outer).enclosure(),
                Enclosure::Inside(part)
            );
            let full = proximity(&geometry, "both", outer);
            assert_eq!(full.containment(), Some(part));
            assert!(full.penetration_metres().unwrap() > 0.09);
            // The item in the material shares its volume, the other none.
            let volume = full.intersection_volume().expect("closed items").shared();
            assert!(
                volume.lower_cubic_metres() <= 0.3 + 1e-9
                    && volume.upper_cubic_metres() >= 0.3 - 1e-9,
                "{volume:?}"
            );
        }
        // The hollow body's cavity holds the box, not the box the hollow.
        assert_eq!(
            distance(&geometry, "hollow", "room").enclosure(),
            Enclosure::Outside
        );
    }
}

/// An open surface has no inside, and does not show that there is none.
#[test]
fn an_open_surface_around_a_body_leaves_it_undecided() {
    let mut open = boxes(&[WALL]);
    // Without its last face.
    open.indices.truncate(30);
    let mut beside = boxes(&[([10.0, 0.0, 0.0], [11.0, 1.0, 1.0])]);
    beside.indices.truncate(30);
    let base = beside.base();
    let solid = boxes(&[WALL]);
    beside.corners.extend(solid.corners);
    beside
        .indices
        .extend(solid.indices.iter().map(|corner| corner + base));
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("open"), open.mesh(HERE))
        .with_mesh(id("with-open-item"), beside.mesh(HERE))
        .with_mesh(id("pipe"), boxes(&[PIPE]).mesh(HERE))
        .with_mesh(
            id("beside"),
            boxes(&[([-1.0, 0.5, 1.0], [1.0, 0.6, 1.1])]).mesh(HERE),
        );
    let held = distance(&geometry, "pipe", "open");
    assert!((held.interval_metres().0 - 0.2).abs() < 1e-12);
    assert!(
        matches!(held.enclosure(), Enclosure::Undecided(why) if why.contains("open surface")),
        "{:?}",
        held.enclosure()
    );
    assert_eq!(
        distance(&geometry, "beside", "open").enclosure(),
        Enclosure::Outside
    );
    // An open item elsewhere takes nothing from a closed one.
    assert_eq!(
        distance(&geometry, "pipe", "with-open-item").enclosure(),
        Enclosure::Inside(BodyContainment::SubjectInsideCounterpart)
    );
    // An open sheet inside a solid is inside it.
    let sheet = Items {
        corners: vec![[-1.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 0.0, 2.0]],
        indices: vec![0, 1, 2],
    };
    let geometry = geometry
        .with_mesh(id("wall"), boxes(&[WALL]).mesh(HERE))
        .with_mesh(id("sheet"), sheet.mesh(HERE));
    assert_eq!(
        distance(&geometry, "wall", "sheet").enclosure(),
        Enclosure::Inside(BodyContainment::CounterpartInsideSubject)
    );
}

/// The gap between two spans, negative where they overlap.
fn gap(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.1).max(b.0 - a.1)
}

/// How a box lies against the box `outer`, from their corners alone.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Truth {
    /// Inside, this far from the surface (zero: touching from inside).
    Inside(f64),
    Crossing,
    /// Outside, this far away.
    Outside(f64),
}

fn truth(inner: Cuboid, outer: Cuboid) -> Truth {
    let clear = (0..3)
        .map(|axis| (inner.0[axis] - outer.0[axis]).min(outer.1[axis] - inner.1[axis]))
        .fold(f64::INFINITY, f64::min);
    if clear >= -1e-12 {
        return Truth::Inside(clear.max(0.0));
    }
    let gaps = [0, 1, 2].map(|axis| {
        gap(
            (inner.0[axis], inner.1[axis]),
            (outer.0[axis], outer.1[axis]),
        )
    });
    if gaps.iter().all(|gap| *gap < 0.0) {
        Truth::Crossing
    } else {
        Truth::Outside(
            gaps.iter()
                .map(|gap| gap.max(0.0).powi(2))
                .sum::<f64>()
                .sqrt(),
        )
    }
}

/// How the outer body of a sweep is built: one box, two layers in one mesh,
/// two parts, two parts of which one is wound the other way round.
#[derive(Clone, Copy, Debug)]
enum Built {
    Whole,
    Parts,
    Mirrored,
}

fn wall(built: Built, placement: Placement) -> AxiolidGeometry {
    let geometry = AxiolidGeometry::new();
    if matches!(built, Built::Whole) {
        return geometry.with_mesh(id("wall"), boxes(&[WALL]).mesh(placement));
    }
    // The second part runs beside the wall, and a third fills some of it.
    let fill = ([-1.9, -0.2, 0.1], [1.9, 0.2, 2.9]);
    let parts = geometry
        .with_mesh(id("core"), boxes(&[WALL]).mesh(placement))
        .with_mesh(
            id("fill"),
            Items::default()
                .cuboid(fill, !matches!(built, Built::Mirrored))
                .mesh(placement),
        )
        .with_mesh(
            id("far"),
            boxes(&[([20.0, 0.0, 0.0], [21.0, 1.0, 1.0])]).mesh(placement),
        );
    let body = parts.compose(&[id("core"), id("fill"), id("far")]).unwrap();
    parts.with_composed_body(id("wall"), body)
}

/// Whether a face of the two boxes lies in one plane. The kernel's triangle
/// distance may take such faces for crossing once a turn has rounded them,
/// however far apart they are in the plane.
fn flush(inner: Cuboid, outer: Cuboid) -> bool {
    (0..3).any(|axis| {
        [inner.0[axis], inner.1[axis]]
            .iter()
            .any(|face| (face - outer.0[axis]).abs() < 1e-9 || (face - outer.1[axis]).abs() < 1e-9)
    })
}

/// Every contained, touching, crossing and separate box of a sweep over
/// sizes and offsets, turned and far from the origin, reads as it was
/// placed, whole and built of parts.
#[test]
fn boxes_read_as_they_were_placed() {
    let mut seen = [0_usize; 5];
    for placement in placements() {
        for built in [Built::Whole, Built::Parts, Built::Mirrored] {
            let around = wall(built, placement);
            for half in [0.02, 0.05, 0.1] {
                for y in [
                    -0.6, -0.27, -0.2, -0.13, 0.0, 0.07, 0.15, 0.23, 0.25, 0.35, 0.9,
                ] {
                    for x in [0.0, 1.7, 1.95, 2.4] {
                        let inner = (
                            [x - 0.3, y - half, 1.0],
                            [x + 0.3, y + half, 1.0 + 2.0 * half],
                        );
                        let geometry = around
                            .clone()
                            .with_mesh(id("pipe"), boxes(&[inner]).mesh(placement));
                        let measured = distance(&geometry, "pipe", "wall");
                        let what = format!("{built:?} {half} {y} {x} at {:?}", placement.origin);
                        let (lower, upper) = measured.interval_metres();
                        // Coordinates round to nanometres far from the origin.
                        let near = |value: f64| (lower - value).abs() < 2e-8 && lower == upper;
                        let held = Enclosure::Inside(BodyContainment::SubjectInsideCounterpart);
                        // The fill inside the core is a surface of its own to
                        // cross and to be near to.
                        let whole = matches!(built, Built::Whole);
                        match truth(inner, WALL) {
                            Truth::Inside(clear) if clear > 1e-6 => {
                                if whole {
                                    assert!(near(clear), "{what}: {lower}");
                                }
                                if lower > 1e-6 {
                                    assert_eq!(measured.enclosure(), held, "{what}");
                                    seen[0] += 1;
                                } else {
                                    seen[4] += 1;
                                }
                            }
                            Truth::Inside(_) => {
                                assert!(near(0.0), "{what}: {lower}");
                                seen[1] += 1;
                            }
                            Truth::Crossing => {
                                assert!(near(0.0), "{what}: {lower}");
                                seen[2] += 1;
                            }
                            Truth::Outside(_) if flush(inner, WALL) => {}
                            Truth::Outside(apart) => {
                                assert!(near(apart), "{what}: {lower}");
                                assert_eq!(measured.enclosure(), Enclosure::Outside, "{what}");
                                seen[3] += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(seen.iter().all(|count| *count > 50), "{seen:?}");
}

/// Round rods in a wall, tessellated in few chords: what is decided is as
/// the true rod was placed, a rod clear of the wall's surface by more than
/// the tessellation may be off is decided, and one the chords leave open is
/// undecided or as close as its interval says.
#[test]
fn tessellated_rods_read_as_the_true_ones() {
    let radius = 0.1;
    let mut seen = [0_usize; 3];
    for sides in [5, 8, 24] {
        let deviation = radius * (1.0 - (PI / f64::from(sides)).cos()) * 1.0001;
        for placement in placements() {
            for built in [Built::Whole, Built::Parts] {
                let around = wall(built, placement);
                for step in 0..30 {
                    // Clear of the surface inside, touching, crossing, out.
                    let y = 0.005 + 0.015 * f64::from(step);
                    let rod = Items::default().rod((-1.0, 1.0), [y, 1.5], radius, sides);
                    let geometry = around.clone().with_tessellated_mesh(
                        id("rod"),
                        rod.mesh(placement),
                        deviation,
                    );
                    let measured = distance(&geometry, "rod", "wall");
                    let (lower, upper) = measured.interval_metres();
                    let what = format!("{sides} {built:?} {y}: {measured:?}");
                    let slack = 2e-8;
                    match measured.enclosure() {
                        Enclosure::Inside(held) => {
                            assert_eq!(held, BodyContainment::SubjectInsideCounterpart, "{what}");
                            // The true rod shares material with the wall.
                            assert!(y - radius < 0.25, "{what}");
                            seen[0] += 1;
                        }
                        Enclosure::Outside if lower > 0.0 => {
                            assert!(y - radius >= 0.25 + lower - slack, "{what}");
                            seen[1] += 1;
                        }
                        // The surfaces meet, as far as is known.
                        Enclosure::Outside => {}
                        Enclosure::Undecided(why) => {
                            assert!(why.contains("tessellations"), "{what}");
                            seen[2] += 1;
                        }
                    }
                    if matches!(built, Built::Whole) {
                        let clear = 0.25 - y - radius;
                        let surfaces = clear.max(-clear - 2.0 * radius).max(0.0);
                        assert!(
                            lower - slack <= surfaces && surfaces <= upper + slack,
                            "{what}"
                        );
                        if clear > 2.0 * deviation + slack {
                            assert!(
                                matches!(measured.enclosure(), Enclosure::Inside(_)),
                                "{what}"
                            );
                        }
                        if -clear > 2.0 * radius + deviation + slack {
                            assert_eq!(measured.enclosure(), Enclosure::Outside, "{what}");
                        }
                    }
                }
            }
        }
    }
    assert!(seen[0] > 100 && seen[1] > 100, "{seen:?}");
}

/// Within its deviation of the surface everywhere, a flat rod has no vertex
/// that tells: undecided, not guessed.
#[test]
fn a_body_no_deeper_than_its_deviation_is_undecided() {
    let thin = ([-1.0, -0.05, 1.0], [1.0, 0.05, 1.1]);
    let geometry = |deviation: f64| {
        AxiolidGeometry::new()
            .with_mesh(id("wall"), boxes(&[WALL]).mesh(HERE))
            .with_tessellated_mesh(id("pipe"), boxes(&[thin]).mesh(HERE), deviation)
    };
    let inside = Enclosure::Inside(BodyContainment::SubjectInsideCounterpart);
    assert_eq!(
        distance(&geometry(0.19), "pipe", "wall").enclosure(),
        inside
    );
    // 0.2 m to the near face; the far side of the pipe is no deeper.
    assert!(matches!(
        distance(&geometry(0.21), "pipe", "wall").enclosure(),
        Enclosure::Undecided(why) if why.contains("tessellations")
    ));
}
