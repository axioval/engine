//! Invented buildings: the derivation held to the whole plan region's and to
//! an answer counted on a lattice, and what an unmeasured body leaves open.

use std::collections::HashSet;
use std::sync::Arc;

use axiolid_core::Point3;
use axiolid_mesh::{MeshView as _, TriMesh};
use axioval_engine::MemoryBudget;
use axioval_ir::{ObjectId, SourceId};

use crate::geometry::AxiolidGeometry;

use super::*;

fn source() -> SourceId {
    SourceId::new("cad", "model").unwrap()
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).unwrap()
}

/// The objects on the envelope as the definition states it, read against
/// the whole region at once: every footprint and the region built in full.
/// `None` where an overlay is refused. Only for a scene measured exactly.
fn whole(geometry: &AxiolidGeometry, bounding: &[ObjectId]) -> Option<BTreeSet<ObjectId>> {
    let tolerance = Tolerance::new(1.0e-9, 1.0e-9).unwrap();
    let input = |triangles: &[Triangle]| OverlayInput {
        frame: plan_frame(),
        polygons: projected_polygons(triangles),
    };
    let covered: Vec<Triangle> = bounding
        .iter()
        .flat_map(|space| triangles(geometry.mesh(space).unwrap()))
        .collect();
    let region = OverlayInput {
        frame: plan_frame(),
        polygons: united(input(&covered).polygons, tolerance).ok()?,
    };
    let outline: Vec<_> = region
        .polygons
        .iter()
        .flat_map(|polygon| std::iter::once(&polygon.outer).chain(&polygon.holes))
        .flat_map(ring_segments)
        .collect();
    let mut on = BTreeSet::new();
    for (object, mesh) in geometry.objects() {
        if bounding.contains(object) {
            continue;
        }
        let body = triangles(mesh);
        let footprint = input(&body);
        let more = |operation| {
            overlap_area(&footprint, &region, operation, tolerance)
                .map(|area| area > HULL_TOLERANCE_METRES)
                .ok()
        };
        if more(OverlayOperation::Intersection)?
            && (more(OverlayOperation::Difference)?
                || body.iter().any(|triangle| {
                    edges(&shadow(triangle)).any(|edge| {
                        outline
                            .iter()
                            .any(|&other| segment_distance(edge, other).0 <= HULL_TOLERANCE_METRES)
                    })
                }))
        {
            on.insert(object.clone());
        }
    }
    Some(on)
}

/// The derivation's answer around `bounding`.
fn derive(geometry: &AxiolidGeometry, bounding: &[ObjectId]) -> EnvelopeMembershipEvidence {
    AxiolidEnvelopeMembershipService::new(geometry.clone(), source())
        .measure_envelope_membership(&EnvelopeMembershipRequest::new(
            EnvelopeDerivation::AllSpaces,
            bounding.to_vec(),
        ))
        .unwrap()
}

/// Whether `object` is on the envelope, or why that is open.
fn answer(measured: &EnvelopeMembershipEvidence, object: &str) -> Result<bool, String> {
    match measured.undecided_membership(&id(object)) {
        Some(open) => Err(open.reason.clone()),
        None => Ok(measured.on_envelope().contains(&id(object))),
    }
}

/// Where a scene is placed in the world.
#[derive(Clone, Copy)]
struct Placed {
    turn: (f64, f64),
    origin: (f64, f64),
}

impl Placed {
    fn at(self, x: f64, y: f64, z: f64) -> Point3 {
        let (c, s) = self.turn;
        Point3::new(
            self.origin.0 + c * x - s * y,
            self.origin.1 + s * x + c * y,
            z,
        )
    }

    /// A closed box over the plan rectangle `x × y`, from `z.0` to `z.1`.
    fn solid(self, x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> TriMesh {
        let mut points = Vec::new();
        for z in [z.0, z.1] {
            for (x, y) in [(x.0, y.0), (x.1, y.0), (x.1, y.1), (x.0, y.1)] {
                points.push(self.at(x, y, z));
            }
        }
        TriMesh::new(
            points,
            vec![
                0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0,
                7, 3, 1, 2, 6, 1, 6, 5,
            ],
        )
    }

    /// A grating: `n` slats along x on its front and `n` along y on its
    /// back, a gap beside each. In plan every edge of one face crosses
    /// every edge of the other, and `n²` holes stay open between them.
    fn covering(self, x: (f64, f64), y: (f64, f64), z: f64, n: u32) -> TriMesh {
        let mut points = Vec::new();
        let mut faces = Vec::new();
        for i in 0..2 * n {
            let t = f64::from(i) / f64::from(2 * n - 1);
            let crest = 0.01 * f64::from(i % 2);
            let (u, v) = (x.0 + (x.1 - x.0) * t, y.0 + (y.1 - y.0) * t);
            points.extend([
                self.at(x.0, v, z + 0.05 + crest),
                self.at(x.1, v, z + 0.05 + crest),
                self.at(u, y.0, z - crest),
                self.at(u, y.1, z - crest),
            ]);
        }
        for i in (0..n).map(|i| 2 * i) {
            let (a, b) = (4 * i, 4 * i + 4);
            faces.extend([a, a + 1, b + 1, a, b + 1, b]);
            faces.extend([a + 2, b + 3, b + 2, a + 2, a + 3, b + 3]);
        }
        TriMesh::new(points, faces)
    }
}

/// The issue's building: five storeys of `nx × 3` rooms (24 for `nx = 8`,
/// with 80 walls a storey), five layers to a wall beside its whole, and a
/// grating of `slats` a side, tessellated or exact, under each ceiling.
fn residential(placed: Placed, nx: i32, slats: u32) -> (AxiolidGeometry, Vec<ObjectId>) {
    let mut geometry = AxiolidGeometry::new();
    let mut rooms = Vec::new();
    let (ny, w, d) = (3, 4.0, 5.0);
    for storey in 0..5 {
        let z = (3.0 * f64::from(storey), 3.0 * f64::from(storey) + 2.8);
        for i in 0..nx {
            for j in 0..ny {
                let room = id(&format!("room-{storey}-{i}-{j}"));
                let (x, y) = (w * f64::from(i), d * f64::from(j));
                geometry =
                    geometry.with_mesh(room.clone(), placed.solid((x, x + w), (y, y + d), z));
                rooms.push(room);
            }
        }
        let mut walls = Vec::new();
        for i in 0..=nx {
            for j in 0..ny {
                let (x, y) = (w * f64::from(i), d * f64::from(j));
                let x = x.clamp(0.15, w * f64::from(nx) - 0.15);
                walls.push(((x - 0.15, x + 0.15), (y, y + d), true));
            }
        }
        for j in 0..=ny {
            for i in 0..nx {
                let (x, y) = (w * f64::from(i), d * f64::from(j));
                let y = y.clamp(0.15, d * f64::from(ny) - 0.15);
                walls.push(((x, x + w), (y - 0.15, y + 0.15), false));
            }
        }
        for k in 0..(ny * nx - 3) {
            let (i, j) = (k % nx, k / nx);
            let (x, y) = (w * f64::from(i), d * f64::from(j));
            walls.push(((x + 1.9, x + 2.0), (y + 1.0, y + 3.0), true));
        }
        for (n, (x, y, along_y)) in walls.into_iter().enumerate() {
            let wall = format!("wall-{storey}-{n:03}");
            geometry = geometry.with_mesh(id(&wall), placed.solid(x, y, z));
            for layer in 0..5 {
                let cut = |(low, high): (f64, f64)| {
                    let step = (high - low) / 5.0;
                    (
                        low + step * f64::from(layer),
                        low + step * f64::from(layer + 1),
                    )
                };
                let (x, y) = if along_y { (cut(x), y) } else { (x, cut(y)) };
                geometry =
                    geometry.with_mesh(id(&format!("{wall}-{layer}")), placed.solid(x, y, z));
            }
        }
        geometry = geometry.with_mesh(
            id(&format!("slab-{storey}")),
            placed.solid((0.0, w * f64::from(nx)), (0.0, 15.0), (z.0 - 0.2, z.0)),
        );
        let covering = id(&format!("covering-{storey}"));
        let grating = placed.covering((0.5, 31.0), (0.5, 14.0), z.0, slats);
        geometry = if storey % 2 == 0 {
            geometry.with_mesh(covering, grating)
        } else {
            geometry.with_tessellated_mesh(covering, grating, 1.0e-3)
        };
    }
    (geometry, rooms)
}

/// The issue's building, small: every body is decided, the gratings, exact
/// or tessellated, off the envelope although no overlay is handed them.
#[test]
fn a_residential_building_is_decided_whole() {
    let placed = Placed {
        turn: (0.6, 0.8),
        origin: (100.0, 200.0),
    };
    let (geometry, rooms) = residential(placed, 8, 100);
    let measured = derive(&geometry, &rooms);
    assert_eq!(measured.undecided(), &[]);
    assert_eq!(answer(&measured, "covering-0"), Ok(false));
    assert_eq!(answer(&measured, "covering-1"), Ok(false));
    assert_eq!(answer(&measured, "slab-3"), Ok(true));
    // The first wall of a storey stands in the west front, the fourth
    // between two rooms.
    assert_eq!(answer(&measured, "wall-2-000"), Ok(true));
    assert_eq!(answer(&measured, "wall-2-001-4"), Ok(false));
    assert_eq!(answer(&measured, "wall-2-004"), Ok(false));
}

/// The issue's building, timed as its coverings and its length grow.
#[test]
#[ignore = "timing of whole buildings"]
fn a_five_storey_building_is_derived() {
    let placed = Placed {
        turn: (0.6, 0.8),
        origin: (100.0, 200.0),
    };
    for (nx, slats) in [
        (8, 1),
        (8, 100),
        (8, 200),
        (8, 400),
        (8, 4000),
        (32, 1),
        (128, 1),
    ] {
        let (geometry, rooms) = residential(placed, nx, slats);
        let start = std::time::Instant::now();
        let measured = derive(&geometry, &rooms);
        eprintln!(
            "{} rooms, {slats} slats: {} on, {} open of {} in {:.2?}",
            rooms.len(),
            measured.on_envelope().len(),
            measured.undecided().len(),
            measured.evaluated_objects(),
            start.elapsed()
        );
    }
}

/// Lattice units a metre: every invented rectangle has whole coordinates.
const UNIT: f64 = 0.25;

/// A rectangle of the lattice, `[x0, x1, y0, y1]`.
type Tile = [i32; 4];

fn lattice(range: (i32, i32)) -> (f64, f64) {
    (UNIT * f64::from(range.0), UNIT * f64::from(range.1))
}

/// A body over the union of `tiles`, one box each.
fn body(placed: Placed, tiles: &[Tile], z: f64) -> TriMesh {
    let (mut points, mut faces) = (Vec::new(), Vec::new());
    for &[x0, x1, y0, y1] in tiles {
        let part = placed.solid(lattice((x0, x1)), lattice((y0, y1)), (z, z + 2.8));
        let base = u32::try_from(points.len()).unwrap();
        points.extend_from_slice(part.positions());
        faces.extend(
            part.triangles()
                .flat_map(|corners| corners.map(|v| v + base)),
        );
    }
    TriMesh::new(points, faces)
}

/// An invented building on the lattice: what each bounding space and each
/// object covers, and the storey it stands on.
struct Building {
    spaces: Vec<(Vec<Tile>, i32)>,
    objects: Vec<(Tile, i32)>,
}

/// A small deterministic generator (SplitMix64).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A whole number in `low..high`.
    fn within(&mut self, low: i32, high: i32) -> i32 {
        low + i32::try_from(self.next() % u64::try_from(high - low).unwrap()).unwrap()
    }

    fn one_in(&mut self, count: i32) -> bool {
        self.within(0, count) == 0
    }
}

impl Building {
    /// Rooms on a grid, some left out (courts, wells, setbacks, separate
    /// parts), differently on every storey; some span two cells or storeys.
    /// Walls lie on, across and inside the grid lines, slabs over it all.
    fn invented(random: &mut Random) -> Self {
        let (storeys, nx, ny) = (
            random.within(1, 4),
            random.within(2, 5),
            random.within(2, 5),
        );
        let (w, d) = (random.within(4, 9), random.within(4, 9));
        let apart = if random.one_in(3) { 6 } else { 0 };
        let missing = random.within(2, 6);
        let mut spaces = Vec::new();
        for storey in 0..storeys {
            for i in 0..nx {
                for j in 0..ny {
                    if random.one_in(missing) {
                        continue;
                    }
                    // The last column may be a building of its own.
                    let x = i * w + if i == nx - 1 { apart } else { 0 };
                    let mut tiles = vec![[x, x + w, j * d, (j + 1) * d]];
                    if random.one_in(6) {
                        let reach = random.within(1, w);
                        tiles.push([x, x + w + reach, j * d, j * d + 1]);
                    }
                    spaces.push((tiles, storey));
                }
            }
        }
        if spaces.is_empty() {
            spaces.push((vec![[0, w, 0, d]], 0));
        }
        let (width, depth) = (nx * w + apart, ny * d);
        let mut objects = Vec::new();
        for _ in 0..40 {
            let storey = random.within(0, storeys);
            let (x, y) = (random.within(-2, width + 2), random.within(-2, depth + 2));
            let (long, thick) = (random.within(1, 3 * w), random.within(1, 3));
            objects.push((
                match random.within(0, 6) {
                    0 | 1 => [x, x + long, y, y + thick],
                    2 | 3 => [x, x + thick, y, y + long],
                    4 => [x, x + long, y / d * d, y / d * d + thick],
                    _ => [x, x + long, y, y + random.within(1, 2 * d)],
                },
                storey,
            ));
        }
        objects.push(([0, width, 0, depth], 0));
        Self { spaces, objects }
    }

    fn space(index: usize) -> ObjectId {
        id(&format!("space-{index:03}"))
    }

    fn object(index: usize) -> ObjectId {
        id(&format!("wall-{index:03}"))
    }

    fn bounding(&self) -> Vec<ObjectId> {
        (0..self.spaces.len()).map(Self::space).collect()
    }

    fn measured(&self, placed: Placed) -> AxiolidGeometry {
        let mut geometry = AxiolidGeometry::new();
        for (index, (tiles, storey)) in self.spaces.iter().enumerate() {
            let mesh = body(placed, tiles, 3.0 * f64::from(*storey));
            geometry = geometry.with_mesh(Self::space(index), mesh);
        }
        for (index, (tile, storey)) in self.objects.iter().enumerate() {
            let mesh = body(placed, &[*tile], 3.0 * f64::from(*storey));
            geometry = geometry.with_mesh(Self::object(index), mesh);
        }
        geometry
    }

    /// The objects on the envelope, counted in lattice cells: no overlay,
    /// no distance and no rounding takes part.
    fn counted(&self) -> BTreeSet<ObjectId> {
        let covered: HashSet<(i32, i32)> = self
            .spaces
            .iter()
            .flat_map(|(tiles, _)| tiles)
            .flat_map(|&[x0, x1, y0, y1]| (x0..x1).flat_map(move |x| (y0..y1).map(move |y| (x, y))))
            .collect();
        let on = |&[x0, x1, y0, y1]: &Tile| {
            let cells = || (x0..x1).flat_map(move |x| (y0..y1).map(move |y| (x, y)));
            let inside = cells().filter(|cell| covered.contains(cell)).count();
            // Wholly covered, it reaches the outline where a corner of a
            // cell on it touches a cell not covered.
            inside > 0
                && (inside < cells().count()
                    || (x0..=x1).any(|x| {
                        (y0..=y1).any(|y| {
                            [(x - 1, y - 1), (x - 1, y), (x, y - 1), (x, y)]
                                .iter()
                                .any(|cell| !covered.contains(cell))
                        })
                    }))
        };
        self.objects
            .iter()
            .enumerate()
            .filter(|(_, (tile, _))| on(tile))
            .map(|(index, _)| Self::object(index))
            .collect()
    }
}

const TURNS: [(f64, f64); 4] = [
    (1.0, 0.0),
    (0.866_025_403_784_438_6, 0.5),
    (0.6, 0.8),
    (-0.923_879_532_511_286_7, 0.382_683_432_365_089_8),
];

const ORIGINS: [(f64, f64); 3] = [(0.0, 0.0), (137.31, -52.77), (456_789.123, 5_432_198.765)];

fn placements() -> impl Iterator<Item = Placed> + Clone {
    ORIGINS
        .into_iter()
        .flat_map(|origin| TURNS.map(|turn| Placed { turn, origin }))
}

/// The objects on the envelope where no part's union can be built, each read
/// against its own neighbourhood only.
fn by_neighbourhood(geometry: &AxiolidGeometry, building: &Building) -> BTreeSet<ObjectId> {
    let tolerance = Tolerance::new(1.0e-9, 1.0e-9).unwrap();
    let bounding: Vec<Bounding> = building
        .bounding()
        .iter()
        .map(|space| Bounding::of(geometry, space, tolerance).unwrap())
        .collect();
    let mut derivation = Derivation::of_parts(&bounding, tolerance, |_| {
        Err(PlanarRefusal::Overlay(
            axiolid_overlay::OverlayError::ZeroArea,
        ))
    });
    (0..building.objects.len())
        .map(Building::object)
        .filter(|object| derivation.membership(geometry, object).unwrap())
        .collect()
}

/// Every object of `cases` invented buildings, at every placement, is
/// decided as counted on the lattice and as the whole region decides it.
fn agrees_with_the_whole_plan(cases: u64) {
    let mut placements = placements().cycle();
    let (mut on, mut all) = (0, 0);
    for case in 0..cases {
        let building = Building::invented(&mut Random(case));
        let placed = placements.next().unwrap();
        let geometry = building.measured(placed);
        let measured = derive(&geometry, &building.bounding());
        assert_eq!(measured.undecided(), &[], "case {case}");
        let derived: BTreeSet<ObjectId> = measured.on_envelope().iter().cloned().collect();
        assert_eq!(derived, building.counted(), "case {case}, counted");
        // Far from the origin the coordinates' own rounding (a nanometre)
        // makes the whole overlay refuse some scenes.
        if let Some(whole) = whole(&geometry, &building.bounding()) {
            assert_eq!(derived, whole, "case {case}, whole");
        } else {
            assert!(placed.origin.0 > 1e5, "case {case}");
        }
        assert_eq!(
            derived,
            by_neighbourhood(&geometry, &building),
            "case {case}, local"
        );
        on += derived.len();
        all += building.objects.len();
    }
    assert!(
        on * 4 > all && on * 4 < all * 3,
        "{on} on the envelope of {all}"
    );
}

#[test]
fn invented_buildings_are_derived_as_the_whole_plan_is() {
    agrees_with_the_whole_plan(36);
}

#[test]
#[ignore = "the long sweep"]
fn many_invented_buildings_are_derived_as_the_whole_plan_is() {
    agrees_with_the_whole_plan(3000);
}

/// Declares random bodies of invented buildings unmeasured within a bound,
/// or known within a deviation only, and compares every answer still given
/// with the lattice's.
fn agrees_where_bodies_are_not_known(cases: u64) {
    let mut placements = placements().cycle();
    let (mut decided, mut on, mut open, mut beside) = (0, 0, 0, 0);
    for case in 0..cases {
        let mut random = Random(case ^ 0x5EED);
        let building = Building::invented(&mut random);
        let placed = placements.next().unwrap();
        let truth = building.counted();
        let mut geometry = building.measured(placed);
        let bodies = building
            .spaces
            .iter()
            .enumerate()
            .map(|(index, (tiles, storey))| (Building::space(index), tiles.clone(), *storey))
            .chain(
                building
                    .objects
                    .iter()
                    .enumerate()
                    .map(|(index, (tile, storey))| (Building::object(index), vec![*tile], *storey)),
            )
            .collect::<Vec<_>>();
        let mut unknown = BTreeSet::new();
        for (object, tiles, storey) in bodies {
            if !random.one_in(12) {
                continue;
            }
            let z = 3.0 * f64::from(storey);
            unknown.insert(object.clone());
            // A registration replaces a body only in a set without it.
            geometry = without(&geometry, &object);
            geometry = if random.one_in(2) {
                let boxes = tiles
                    .iter()
                    .map(|&[x0, x1, y0, y1]| {
                        let more = random.within(0, 3);
                        let tile = [x0 - more, x1 + random.within(0, 2), y0, y1 + more];
                        let (min, max) = mesh_box(&body(placed, &[tile], z));
                        (min, max)
                    })
                    .collect();
                geometry
                    .with_unmeasured(object.clone(), "not meshed")
                    .with_unmeasured_bounds(object, boxes)
            } else {
                // A mesh every corner of which lies within the deviation of
                // the body's.
                let deviation = UNIT * f64::from(random.within(1, 5)) * 0.25;
                let mut moved = || deviation * f64::from(random.within(-7, 8)) / 10.0;
                let mut mesh: Option<TriMesh> = None;
                for &[x0, x1, y0, y1] in &tiles {
                    let (x, y) = (lattice((x0, x1)), lattice((y0, y1)));
                    let (dx, dy) = (moved(), moved());
                    let (x, y) = ((x.0 + dx, x.1 + dx), (y.0 + dy, y.1 + dy));
                    let part = placed.solid(x, y, (z, z + 2.8));
                    mesh = Some(match mesh {
                        None => part,
                        Some(mesh) => joined(&mesh, &part),
                    });
                }
                geometry.with_tessellated_mesh(object, mesh.unwrap(), deviation)
            };
        }
        let measured = derive(&geometry, &building.bounding());
        for index in 0..building.objects.len() {
            let object = Building::object(index);
            if let Some(why) = measured.undecided_membership(&object) {
                open += 1;
                assert!(!unknown.is_empty(), "case {case}: {why:?}");
                continue;
            }
            let derived = measured.on_envelope().contains(&object);
            assert_eq!(derived, truth.contains(&object), "case {case}: {object}");
            decided += 1;
            on += usize::from(derived);
            beside += usize::from(unknown.contains(&object));
        }
    }
    eprintln!("{decided} decided, {on} on the envelope, {beside} of unknown bodies, {open} open");
    assert!(decided > open, "{decided} decided, {open} open");
    assert!(on * 10 > decided && beside > 0, "{on} on, {beside} bounded");
}

/// `geometry` without anything registered for `object`.
fn without(geometry: &AxiolidGeometry, object: &ObjectId) -> AxiolidGeometry {
    let mut left = AxiolidGeometry::new();
    for (other, mesh) in geometry.objects().filter(|(other, _)| *other != object) {
        left = match geometry.fidelity(other).unwrap().deviation_metres() {
            exact if exact <= 0.0 => left.with_mesh(other.clone(), mesh.clone()),
            deviation => left.with_tessellated_mesh(other.clone(), mesh.clone(), deviation),
        };
    }
    for (other, reason) in geometry.unmeasured().filter(|(other, _)| *other != object) {
        left = left.with_unmeasured(other.clone(), reason);
        if let Some(boxes) = geometry.unmeasured_bound(other) {
            left = left.with_unmeasured_bounds(other.clone(), boxes.to_vec());
        }
    }
    left
}

fn mesh_box(mesh: &TriMesh) -> Extent {
    crate::geometry::mesh_extent(mesh).unwrap()
}

fn joined(first: &TriMesh, second: &TriMesh) -> TriMesh {
    let base = u32::try_from(first.positions().len()).unwrap();
    let moved = second
        .triangles()
        .flat_map(|corners| corners.map(|v| v + base));
    TriMesh::new(
        [first.positions(), second.positions()].concat(),
        first.triangles().flatten().chain(moved).collect(),
    )
}
#[test]
fn unknown_bodies_leave_every_answer_given_right() {
    agrees_where_bodies_are_not_known(60);
}

#[test]
#[ignore = "the long sweep"]
fn many_unknown_bodies_leave_every_answer_given_right() {
    agrees_where_bodies_are_not_known(6000);
}

const PLAIN: Placed = Placed {
    turn: (0.866_025_403_784_438_6, 0.5),
    origin: (137.31, -52.77),
};

/// A scene of rooms and walls, each a lattice rectangle on a storey.
fn scene(spaces: &[(Tile, i32)], walls: &[(Tile, i32)]) -> Building {
    Building {
        spaces: spaces
            .iter()
            .map(|&(tile, storey)| (vec![tile], storey))
            .collect(),
        objects: walls.to_vec(),
    }
}

/// The walls of `building` on the envelope, by their place in the list, as
/// derived and as counted on the lattice.
fn walls_on(building: &Building) -> Vec<usize> {
    let measured = derive(&building.measured(PLAIN), &building.bounding());
    assert_eq!(measured.undecided(), &[]);
    let on: BTreeSet<ObjectId> = measured.on_envelope().iter().cloned().collect();
    assert_eq!(on, building.counted());
    (0..building.objects.len())
        .filter(|&wall| on.contains(&Building::object(wall)))
        .collect()
}

/// Eight rooms around a court: walls on it are on the envelope, unless a
/// storey covers it, which leaves no court in plan. A space spanning
/// storeys covers its plan as any other.
#[test]
fn a_wall_on_a_court_is_on_the_envelope_while_the_court_is_open() {
    let around = [
        (0, 0),
        (1, 0),
        (2, 0),
        (0, 1),
        (2, 1),
        (0, 2),
        (1, 2),
        (2, 2),
    ];
    let rooms = |storey| around.map(|(i, j)| ([8 * i, 8 * i + 8, 8 * j, 8 * j + 8], storey));
    let walls = [
        ([7, 8, 8, 16], 0),  // on the court
        ([7, 8, 1, 7], 0),   // between two rooms, clear of the court
        ([7, 8, 8, 16], 1),  // on the court, a storey up
        ([0, 1, 0, 24], 1),  // in the outer front
        ([9, 15, 9, 15], 0), // standing in the court
    ];
    let open = [rooms(0), rooms(1)].concat();
    assert_eq!(walls_on(&scene(&open, &walls)), [0, 2, 3]);
    let covered = [open.as_slice(), &[([8, 16, 8, 16], 0)]].concat();
    assert_eq!(walls_on(&scene(&covered, &walls)), [3]);
}

/// The region is every storey's together: a front set back over a wider
/// storey lies inside it, one that overhangs a narrower storey bounds it.
#[test]
fn storeys_of_different_outline_are_read_in_one_plan() {
    let walls = [
        ([10, 11, 0, 8], 0),
        ([19, 20, 0, 8], 1),
        ([19, 20, 0, 8], 0),
    ];
    let above = |width| scene(&[([0, width, 0, 8], 1), ([0, 20, 0, 8], 0)], &walls);
    assert_eq!(walls_on(&above(11)), [0, 1, 2]);
    // Clear of both sides, the set-back wall reaches no outline.
    let clear = [([10, 11, 1, 7], 1), ([19, 20, 1, 7], 0)];
    let set_back = scene(&[([0, 11, 0, 8], 1), ([0, 20, 0, 8], 0)], &clear);
    assert_eq!(walls_on(&set_back), [1]);
    let overhanging = scene(&[([0, 20, 0, 8], 1), ([0, 11, 0, 8], 0)], &clear);
    assert_eq!(walls_on(&overhanging), [1]);
}

const FLAT: Placed = Placed {
    turn: (1.0, 0.0),
    origin: (0.0, 0.0),
};

/// An unmeasured room leaves open the walls its bound reaches and no
/// others, and names itself; a wall it reaches is still decided by what
/// lies clear of it.
#[test]
fn an_unmeasured_room_leaves_only_the_walls_it_reaches_open() {
    let building = scene(
        &[
            ([0, 20, 0, 20], 0),
            ([24, 44, 0, 20], 0),
            ([200, 220, 0, 20], 0),
        ],
        &[
            ([0, 1, 0, 20], 0),     // the known room's far front
            ([30, 31, 0, 20], 0),   // in the unknown room
            ([200, 201, 0, 20], 0), // another building
            ([8, 30, 0, 1], 0),     // along both, reaching the known front
            ([5, 6, 5, 6], 0),      // deep in the known room
            ([60, 61, 0, 20], 0),   // beside nothing
            ([21, 23, 0, 20], 0),   // between the two, reached by neither
        ],
    );
    let rooms = building.bounding();
    let geometry = |bound: Option<Tile>| {
        let hidden = without(&building.measured(FLAT), &rooms[1])
            .with_unmeasured(rooms[1].clone(), "an open shell");
        match bound {
            None => hidden,
            Some(tile) => {
                let (min, max) = mesh_box(&body(FLAT, &[tile], 0.0));
                hidden.with_unmeasured_bound(rooms[1].clone(), min, max)
            }
        }
    };
    let measured = derive(&geometry(Some([24, 44, 0, 20])), &rooms);
    let wall = |index: usize| answer(&measured, &format!("wall-{index:03}"));
    for (index, on) in [
        (0, true),
        (2, true),
        (3, true),
        (4, false),
        (5, false),
        (6, false),
    ] {
        assert_eq!(wall(index), Ok(on), "wall {index}");
    }
    let why = wall(1).unwrap_err();
    assert!(
        why.contains("space-001") && why.contains("an open shell"),
        "{why}"
    );
    // A bound a lattice step wider reaches the wall between.
    let measured = derive(&geometry(Some([22, 44, 0, 20])), &rooms);
    assert!(answer(&measured, "wall-006").is_err());
    assert_eq!(answer(&measured, "wall-000"), Ok(true));

    // Nothing says where it lies: the derivation is refused, naming it.
    let refused = AxiolidEnvelopeMembershipService::new(geometry(None), source())
        .measure_envelope_membership(&EnvelopeMembershipRequest::new(
            EnvelopeDerivation::AllSpaces,
            rooms,
        ))
        .unwrap_err();
    let EnvelopeMembershipError::Unbounded(why) = refused else {
        panic!("{refused:?}");
    };
    assert!(
        why.contains("space-001") && why.contains("an open shell"),
        "{why}"
    );
}

/// A tessellated body is off the envelope where it lies farther than its
/// deviation from the outline, on either side, and open nearer.
#[test]
fn a_tessellated_body_is_decided_clear_of_the_outline() {
    let at = |x: f64| {
        let geometry = AxiolidGeometry::new()
            .with_mesh(
                id("space"),
                PLAIN.solid((0.0, 10.0), (0.0, 10.0), (0.0, 3.0)),
            )
            .with_tessellated_mesh(
                id("column"),
                PLAIN.solid((x, x + 0.5), (5.0, 5.5), (0.0, 3.0)),
                0.1,
            );
        answer(&derive(&geometry, &[id("space")]), "column")
    };
    assert_eq!(at(0.101), Ok(false));
    assert_eq!(at(-0.601), Ok(false));
    for x in [0.099, -0.2, -0.599] {
        let why = at(x).unwrap_err();
        assert!(why.contains("0.1 m"), "{why}");
    }
}

/// An unmeasured wall within a bound is off the envelope where the bound is
/// clear of the outline, else open for its own cause.
#[test]
fn an_unmeasured_wall_is_decided_by_its_bound() {
    let at = |x: f64| {
        let geometry = AxiolidGeometry::new()
            .with_mesh(
                id("space"),
                FLAT.solid((0.0, 10.0), (0.0, 10.0), (0.0, 3.0)),
            )
            .with_unmeasured(id("wall"), "a self-crossing profile")
            .with_unmeasured_bound(id("wall"), [x, 4.0, 0.0], [x + 1.0, 5.0, 3.0]);
        let measured = derive(&geometry, &[id("space")]);
        assert_eq!(measured.undeclared(), &[id("wall")]);
        answer(&measured, "wall")
    };
    assert_eq!(at(3.0), Ok(false));
    assert_eq!(at(12.0), Ok(false));
    for x in [-0.5, 0.0, 10.0] {
        assert!(at(x).unwrap_err().contains("a self-crossing profile"));
    }
    // One box inside and one outside: it may fill both, and cross.
    let geometry = AxiolidGeometry::new()
        .with_mesh(
            id("space"),
            FLAT.solid((0.0, 10.0), (0.0, 10.0), (0.0, 3.0)),
        )
        .with_unmeasured(id("wall"), "a self-crossing profile")
        .with_unmeasured_bounds(
            id("wall"),
            vec![
                ([3.0, 4.0, 0.0], [4.0, 5.0, 3.0]),
                ([12.0, 4.0, 0.0], [13.0, 5.0, 3.0]),
            ],
        );
    assert!(answer(&derive(&geometry, &[id("space")]), "wall").is_err());
}

/// A part whose plan union is past the memory budget leaves open only the
/// walls that need it: another part, and walls beside one of its spaces
/// alone, are decided.
#[test]
fn a_part_past_the_overlay_budget_leaves_the_others_decided() {
    let comb = |along: bool| {
        (0..60).fold(TriMesh::new(Vec::new(), Vec::new()), |mesh, slat| {
            let across = (0.5 * f64::from(slat), 0.5 * f64::from(slat) + 0.2);
            let length = (-5.0, 35.0);
            let (x, y) = if along {
                (length, across)
            } else {
                (across, length)
            };
            joined(&mesh, &PLAIN.solid(x, y, (0.0, 3.0)))
        })
    };
    let solid = |x, y| PLAIN.solid(x, y, (0.0, 3.0));
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("comb-x"), comb(true))
        .with_mesh(id("comb-y"), comb(false))
        .with_mesh(id("room"), solid((100.0, 110.0), (0.0, 10.0)))
        .with_mesh(id("wall-room"), solid((100.0, 100.3), (0.0, 10.0)))
        .with_mesh(id("wall-tooth"), solid((-4.0, -3.0), (10.1, 10.4)))
        .with_mesh(id("wall-all"), solid((-5.0, 35.0), (-5.0, 35.0)));
    let rooms = [id("comb-x"), id("comb-y"), id("room")];
    let budget = Arc::new(MemoryBudget::new(24 << 20));
    let measured = {
        let _entered = budget.enter();
        derive(&geometry, &rooms)
    };
    assert_eq!(answer(&measured, "wall-room"), Ok(true));
    assert_eq!(answer(&measured, "wall-tooth"), Ok(true));
    let open = measured.undecided_membership(&id("wall-all")).unwrap();
    assert_eq!(open.cause, EnvelopeUndecidedCause::OverBudget);
    assert!(open.reason.contains("budget"), "{}", open.reason);
    // With room for the union it is decided, and the others as before.
    let measured = derive(&geometry, &rooms);
    assert_eq!(measured.undecided(), &[]);
    assert_eq!(answer(&measured, "wall-all"), Ok(true));
}

/// Side faces a rounding out of plumb cast shadows without width, which the
/// overlay refuses: they run along the outline and leave nothing open.
#[test]
fn a_room_a_rounding_out_of_plumb_leaves_nothing_open() {
    let plumb = PLAIN.solid((0.0, 10.0), (0.0, 10.0), (0.0, 3.0));
    let positions = plumb
        .positions()
        .iter()
        .enumerate()
        .map(|(corner, p)| {
            let off = if corner < 4 { 0.0 } else { 3.0e-10 };
            Point3::new(p.x + off, p.y - 2.0 * off, p.z)
        })
        .collect();
    let leaning = TriMesh::new(positions, plumb.triangles().flatten().collect());
    let tolerance = Tolerance::new(1.0e-9, 1.0e-9).unwrap();
    let (_, slivers) = footprint_and_slivers(&triangles(&leaning), tolerance).unwrap();
    assert!(!slivers.is_empty(), "the scene has no sliver to leave out");
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("space"), leaning)
        .with_mesh(
            id("front"),
            PLAIN.solid((0.0, 0.3), (0.0, 10.0), (0.0, 3.0)),
        )
        .with_mesh(id("inner"), PLAIN.solid((4.0, 4.3), (0.5, 9.0), (0.0, 3.0)));
    let measured = derive(&geometry, &[id("space")]);
    assert_eq!(answer(&measured, "front"), Ok(true));
    assert_eq!(answer(&measured, "inner"), Ok(false));
}
