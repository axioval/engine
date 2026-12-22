//! Walkable surfaces whose floor is not known exactly (#514): the snapshot
//! is built past them, and every verdict it still gives agrees with the one
//! an exact reading of the same surface gives. The exact reading, slabs
//! included (#530), is held against a walk on a grid.
use std::sync::Arc;

use axiolid_core::Point3;
use axiolid_mesh::{TriMesh, TriangleMeshView};
use axioval_axiolid::{AxiolidGeometry, AxiolidWalkabilityService};
use axioval_engine::{
    LengthInterval, PassageAdmission, VerticalConnector, VerticalConnectorKind, WalkabilityRequest,
    WalkabilityRouteOutcome, WalkabilityServiceHandle, WalkabilitySnapshot,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").expect("valid source")
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).expect("valid id")
}

/// A closed prism over a counter-clockwise convex outline.
fn prism(outline: &[[f64; 2]], z0: f64, z1: f64) -> TriMesh {
    let n = u32::try_from(outline.len()).unwrap();
    let points = [z0, z1]
        .into_iter()
        .flat_map(|z| outline.iter().map(move |p| Point3::new(p[0], p[1], z)))
        .collect();
    let mut indices = Vec::new();
    for i in 1..n - 1 {
        indices.extend([0, i + 1, i, n, n + i, n + i + 1]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        indices.extend([i, j, j + n, i, j + n, i + n]);
    }
    TriMesh::new(points, indices)
}

fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
    prism(
        &[
            [min[0], min[1]],
            [max[0], min[1]],
            [max[0], max[1]],
            [min[0], max[1]],
        ],
        min[2],
        max[2],
    )
}

/// A slab from x `x0` to `x2` and y 0..4 with a flat top at `top`, whose
/// underside lies at `low` up to `x1` and at `high` beyond it.
fn stepped(x0: f64, x1: f64, x2: f64, (low, high, top): (f64, f64, f64)) -> TriMesh {
    // Counter-clockwise in the x-z plane, seen from -y.
    let profile = [
        [x0, low],
        [x1, low],
        [x1, high],
        [x2, high],
        [x2, top],
        [x1, top],
        [x0, top],
    ];
    let caps = [[0, 1, 2], [0, 2, 6], [2, 5, 6], [2, 3, 4], [2, 4, 5]];
    let n = 7;
    let points = [0.0, 4.0]
        .into_iter()
        .flat_map(|y| profile.iter().map(move |p| Point3::new(p[0], y, p[1])))
        .collect();
    let mut indices = Vec::new();
    for [a, b, c] in caps {
        indices.extend([a, b, c, a + n, c + n, b + n]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        indices.extend([i, j + n, j, i, i + n, j + n]);
    }
    TriMesh::new(points, indices)
}

/// Rooms `a` (x 0..4) and `b` (x 4.2..8) joined by `door`; `t` (x
/// 8.2..12) beyond `b` through `out`, and `u` (x 12.2..16) beyond `t`
/// through `far`; `c` on the next storey over `a`, joined to nothing. Every
/// door states 0.85 m; `near` (x -0.2..0) onto `z` states 0.7 m.
fn rooms() -> AxiolidGeometry {
    let mut geometry = AxiolidGeometry::new()
        .with_mesh(id("a"), cuboid([0.0, 0.0, 0.0], [4.0, 4.0, 3.0]))
        .with_mesh(id("b"), cuboid([4.2, 0.0, 0.0], [8.0, 4.0, 3.0]))
        .with_mesh(id("t"), cuboid([8.2, 0.0, 0.0], [12.0, 4.0, 3.0]))
        .with_mesh(id("u"), cuboid([12.2, 0.0, 0.0], [16.0, 4.0, 3.0]))
        .with_mesh(id("z"), cuboid([-4.0, 0.0, 0.0], [-0.2, 4.0, 3.0]))
        .with_mesh(id("c"), cuboid([0.0, 0.0, 3.3], [4.0, 4.0, 6.3]));
    for (door, x) in [("door", 4.0), ("out", 8.0), ("far", 12.0), ("near", -0.2)] {
        geometry = geometry.with_mesh(
            id(door),
            cuboid([x + 0.05, 1.0, 0.0], [x + 0.15, 1.9, 1.85]),
        );
    }
    geometry
}

fn service(geometry: AxiolidGeometry) -> AxiolidWalkabilityService {
    let service = AxiolidWalkabilityService::new(geometry, source())
        .with_clear_width(id("door"), 0.85)
        .with_clear_width(id("out"), 0.85)
        .with_clear_width(id("far"), 0.85)
        .with_clear_width(id("near"), 0.7);
    ["a", "b", "t", "u", "z", "c", "deck"]
        .into_iter()
        .fold(service, |service, room| service.with_volume(id(room)))
}

fn request(surfaces: &[&str], obstacles: &[&str]) -> WalkabilityRequest {
    WalkabilityRequest::try_new(
        surfaces.iter().map(|local| id(local)).collect(),
        ["door", "out", "far", "near"].map(id).to_vec(),
        obstacles.iter().map(|local| id(local)).collect(),
        0.8,
        Some(LengthInterval::try_new(0.0, 2.0).unwrap()),
        true,
        false,
    )
    .unwrap()
}

const ROOMS: &[&str] = &["a", "b", "t", "u", "z", "c"];

fn take(service: AxiolidWalkabilityService, request: &WalkabilityRequest) -> WalkabilitySnapshot {
    WalkabilityServiceHandle::new(Arc::new(service))
        .snapshot(request)
        .unwrap()
}

fn verdict(snapshot: &WalkabilitySnapshot, from: &str, to: &str) -> char {
    match snapshot.route_between(&id(from), &id(to)).unwrap() {
        WalkabilityRouteOutcome::Reachable(_) => 'r',
        WalkabilityRouteOutcome::Unreachable => 'u',
        WalkabilityRouteOutcome::Indeterminate => '?',
    }
}

fn admitted(_: &axioval_engine::VerifiedWalkablePassage) -> PassageAdmission {
    PassageAdmission::Admitted
}

/// Room `t` is a tessellation. Only what needs it is undecided: `b` is
/// reached, `u` beyond `t` is open, `z` behind the narrow door and the
/// storey above stay cut off.
#[test]
fn a_tessellated_surface_leaves_only_the_routes_that_need_it_open() {
    let exact = take(service(rooms()), &request(ROOMS, &[]));
    assert!(exact.undecided_surfaces().is_empty());
    assert_eq!(verdict(&exact, "a", "u"), 'r');
    let geometry =
        rooms().with_tessellated_mesh(id("t"), cuboid([8.2, 0.0, 0.0], [12.0, 4.0, 3.0]), 1e-3);
    let open = take(service(geometry), &request(ROOMS, &[]));
    assert_eq!(verdict(&open, "a", "b"), 'r');
    assert_eq!(verdict(&open, "a", "t"), '?');
    assert_eq!(verdict(&open, "a", "u"), '?');
    assert_eq!(verdict(&open, "a", "z"), 'u');
    assert_eq!(verdict(&open, "a", "c"), 'u');
    let (surface, reason) = open.undecided_surfaces().first_key_value().unwrap();
    assert_eq!(surface, &id("t"));
    assert!(reason.contains("is a tessellation"), "{reason}");
    assert!(
        open.evidence()
            .locator
            .ends_with(":undecided-surfaces=cad:model/t")
    );
    // Named between the ends it could join, not where it could not help.
    let between = |from: &str, to: &str| {
        open.undecided_surfaces_between(&id(from), &id(to), admitted)
            .unwrap()
    };
    assert_eq!(between("a", "u"), vec![&id("t")]);
    assert!(between("a", "z").is_empty());
}

/// A tessellated slab hangs 1.9 m over `b`, inside the 2 m headroom.
/// Selected as an obstacle it leaves `b` open; hanging clear of the band by
/// more than its deviation it leaves every route decided.
#[test]
fn an_undecided_slab_overhead_still_takes_headroom_below() {
    let mut surfaces = ROOMS.to_vec();
    surfaces.push("slab");
    let at = |z: f64, obstacles: &[&str]| {
        let mesh = stepped(4.2, 6.0, 8.0, (z, z + 0.1, z + 0.3));
        let geometry = rooms().with_tessellated_mesh(id("slab"), mesh, 1e-3);
        take(service(geometry), &request(&surfaces, obstacles))
    };
    let low = at(1.9, &["slab"]);
    assert_eq!(low.possible_obstacles(), &[id("slab")]);
    assert_eq!(verdict(&low, "a", "b"), '?');
    assert_eq!(verdict(&low, "t", "u"), 'r');
    // Not selected as an obstacle, it obstructs nothing.
    assert_eq!(verdict(&at(1.9, &[]), "a", "b"), 'r');
    let high = at(2.002, &["slab"]);
    assert!(high.possible_obstacles().is_empty());
    assert_eq!(verdict(&high, "a", "b"), 'r');
    // Within the deviation of the band it may still reach into it.
    assert_eq!(verdict(&at(2.0005, &["slab"]), "a", "b"), '?');
}

/// An unmeasured surface the host bounds is undecided inside its bound.
#[test]
fn an_unmeasured_surface_within_its_bound_is_undecided() {
    let geometry = rooms()
        .with_unmeasured(id("deck"), "profile outer ring intersects itself")
        .with_unmeasured_bound(id("deck"), [16.0, 0.0, 0.0], [20.0, 4.0, 3.0]);
    let mut surfaces = ROOMS.to_vec();
    surfaces.push("deck");
    let snapshot = take(service(geometry), &request(&surfaces, &[]));
    assert_eq!(verdict(&snapshot, "a", "u"), 'r');
    assert_eq!(verdict(&snapshot, "a", "deck"), '?');
    assert_eq!(verdict(&snapshot, "a", "z"), 'u');
}

/// The verdicts with `surface` exact and with it tessellated.
fn both(geometry: &AxiolidGeometry, mesh: &TriMesh, obstacles: &[&str], pair: [&str; 2]) -> String {
    let mut surfaces = ROOMS.to_vec();
    surfaces.push("deck");
    let request = request(&surfaces, obstacles);
    [
        geometry.clone().with_mesh(id("deck"), mesh.clone()),
        geometry
            .clone()
            .with_tessellated_mesh(id("deck"), mesh.clone(), 1e-3),
    ]
    .map(|geometry| verdict(&take(service(geometry), &request), pair[0], pair[1]))
    .iter()
    .collect()
}

/// `far` opens onto a strip lying before `u`, 0.3 m short of it: the strip
/// is the door's side, so `u` is cut off. While the strip is undecided the
/// door does not open onto `u` instead.
#[test]
fn an_undecided_surface_before_a_side_contests_the_portal() {
    let geometry = rooms().with_mesh(id("u"), cuboid([12.9, 0.0, 0.0], [16.0, 4.0, 3.0]));
    let strip = cuboid([12.2, 0.0, 0.0], [12.6, 4.0, 3.0]);
    assert_eq!(both(&geometry, &strip, &[], ["a", "u"]), "u?");
    // Behind the side it takes nobody's place.
    let behind = cuboid([15.0, 4.5, 0.0], [16.0, 6.0, 3.0]);
    assert_eq!(both(&geometry, &behind, &[], ["a", "u"]), "rr");
}

/// A bar across `b` cuts `t` off, unless a deck along `b`'s side may lead
/// round it.
#[test]
fn a_surface_beside_an_undecided_one_is_not_split() {
    let geometry = rooms().with_mesh(id("bar"), cuboid([5.9, 0.0, 0.0], [6.1, 4.0, 1.0]));
    let deck = cuboid([4.2, 4.0, 0.0], [8.0, 6.0, 3.0]);
    let round = both(&geometry, &deck, &["bar"], ["a", "t"]);
    assert!(round.ends_with('?') && !round.starts_with('u'), "{round}");
    let apart = cuboid([4.2, 4.01, 0.0], [8.0, 6.0, 3.0]);
    assert_eq!(both(&geometry, &apart, &["bar"], ["a", "t"]), "uu");
}

/// An undecided surface over a portal's mid-line may widen the chord that
/// bounds its crossing.
#[test]
fn an_undecided_surface_beside_a_portal_widens_its_bound() {
    let upper = |x: f64| {
        let geometry = rooms().with_tessellated_mesh(
            id("deck"),
            cuboid([x, 1.9, 0.0], [x + 0.2, 3.0, 3.0]),
            1e-3,
        );
        let mut surfaces = ROOMS.to_vec();
        surfaces.push("deck");
        let snapshot = take(
            AxiolidWalkabilityService::new(geometry, source()).with_volume(id("deck")),
            &request(&surfaces, &[]),
        );
        snapshot
            .passages()
            .iter()
            .find(|passage| passage.portal() == Some(&id("door")))
            .unwrap()
            .clear_width()
            .upper_metres()
    };
    assert!((upper(4.0) - 2.0).abs() < 0.01, "{}", upper(4.0));
    assert!((upper(5.0) - 0.9).abs() < 0.01, "{}", upper(5.0));
}

/// A small deterministic generator.
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[usize::try_from(self.next() % from.len() as u64).unwrap()]
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    /// A number in `-1.0..=1.0`.
    fn signed(&mut self) -> f64 {
        f64::from(u32::try_from(self.next() % 2001).unwrap()) / 1000.0 - 1.0
    }
}

/// A box in the building's own axes.
type Box3 = ([f64; 3], [f64; 3]);

/// Two storeys of three by two rooms, invented by `seed`, turned and moved.
struct Building {
    turn: (f64, f64),
    origin: [f64; 2],
    surfaces: Vec<(String, Box3, bool)>,
    portals: Vec<(String, Box3, Option<f64>)>,
    solids: Vec<(String, Box3)>,
    connectors: Vec<(String, Box3, VerticalConnectorKind)>,
    slabs_obstruct: bool,
    walls_obstruct: bool,
    request: (f64, Option<f64>, f64, f64),
    step: Option<f64>,
}

impl Building {
    #[allow(clippy::too_many_lines)]
    fn new(dice: &mut Dice, gaps: &[f64]) -> Self {
        let turn = dice.pick(&[(1.0, 0.0), (0.75_f64.sqrt(), 0.5), (0.6, 0.8), (0.0, 1.0)]);
        let origin = dice.pick(&[[0.0, 0.0], [-310.25, 87.5], [30_000.0, 52_000.0]]);
        let wall = dice.pick(&[0.0, 0.1, 0.2]);
        let mut building = Self {
            turn,
            origin,
            surfaces: Vec::new(),
            portals: Vec::new(),
            solids: Vec::new(),
            connectors: Vec::new(),
            slabs_obstruct: dice.chance(50),
            walls_obstruct: dice.chance(60),
            request: (
                dice.pick(&[0.6, 0.8, 1.0]),
                dice.pick(&[None, Some(2.0), Some(2.0)]),
                dice.pick(&[0.0, 0.0, 0.08]),
                dice.pick(gaps),
            ),
            step: dice.pick(&[None, None, Some(0.02), Some(0.1), Some(0.5)]),
        };
        let (dx, dy) = (4.0, dice.pick(&[1.2, 3.0]));
        for storey in 0..2 {
            let z = f64::from(storey) * 3.0;
            if dice.chance(40) {
                // One slab under the whole storey, or most of it.
                let top = dice.pick(&[0.0, 0.0, 0.0, -0.1]);
                let from = dice.pick(&[0.0, 0.0, dx + wall]);
                building.surfaces.push((
                    format!("deck{storey}"),
                    (
                        [from, 0.0, z + top - 0.25],
                        [3.0 * (dx + wall), 2.0 * dy + wall, z + top],
                    ),
                    false,
                ));
            }
            for column in 0..3 {
                for row in 0..2 {
                    let x0 = f64::from(column) * (dx + wall);
                    let y0 = f64::from(row) * (dy + wall);
                    let name = format!("{storey}{column}{row}");
                    if dice.chance(85) {
                        let room = ([x0, y0, z], [x0 + dx, y0 + dy, z + 2.7]);
                        building.surfaces.push((format!("room{name}"), room, true));
                        if dice.chance(25) {
                            let u = dx * (0.5 + 0.35 * dice.signed());
                            let h = dice.pick(&[0.5, 1.0, dy]);
                            let base = dice.pick(&[0.0, 0.0, 1.9, 2.1]);
                            building.solids.push((
                                format!("thing{name}"),
                                (
                                    [x0 + u - 0.2, y0, z + base],
                                    [x0 + u + 0.2, y0 + h, z + base + 0.5],
                                ),
                            ));
                        }
                    }
                    if dice.chance(35) {
                        // A slab under the room, or a deck beside it.
                        let grow = dice.pick(&[0.0, 0.05, 0.5, -0.4]);
                        let top = dice.pick(&[0.0, 0.0, -0.05, 0.02]);
                        building.surfaces.push((
                            format!("slab{name}"),
                            (
                                [x0 - grow, y0 - grow, z + top - 0.2],
                                [x0 + dx + grow, y0 + dy + grow, z + top],
                            ),
                            false,
                        ));
                    }
                    if dice.chance(15) {
                        // A gallery across part of the room, low or not.
                        let base = z + dice.pick(&[0.3, 1.75, 1.9, 1.98, 2.0, 2.1]);
                        let thick = dice.pick(&[0.05, 0.2]);
                        let end = x0 + dx * dice.pick(&[0.3, 1.0]);
                        building.surfaces.push((
                            format!("gallery{name}"),
                            ([x0, y0, base], [end, y0 + dy, base + thick]),
                            false,
                        ));
                    }
                    if wall > 0.0 && dice.chance(75) {
                        // A door in the wall towards the next column.
                        let width = dice.pick(&[0.5, 0.7, 0.9, 1.1]);
                        let v = y0 + dy * 0.5 + (dy - width) * 0.4 * dice.signed();
                        let inset = wall * dice.pick(&[0.0, 0.25]);
                        let sill = dice.pick(&[0.0, 0.0, 0.02]);
                        let clear = dice.pick(&[None, Some(width), Some(width - 0.05)]);
                        let x1 = x0 + dx;
                        building.portals.push((
                            format!("door{name}"),
                            (
                                [x1 + inset, v - width / 2.0, z + sill],
                                [x1 + wall - inset, v + width / 2.0, z + 2.1],
                            ),
                            clear,
                        ));
                        for (part, low, high) in
                            [("s", y0, v - width / 2.0), ("n", v + width / 2.0, y0 + dy)]
                        {
                            building.solids.push((
                                format!("wall{name}{part}"),
                                ([x1, low, z], [x1 + wall, high, z + 2.7]),
                            ));
                        }
                    }
                }
            }
        }
        if dice.chance(60) {
            let kind = dice.pick(&[VerticalConnectorKind::Lift, VerticalConnectorKind::Ramp]);
            let x = dice.pick(&[0.0, 4.5, 8.8]);
            let shaft = ([x, 0.0, 0.0], [x + 1.6, 1.2, 5.7]);
            building.connectors.push(("shaft".into(), shaft, kind));
        }
        building
    }

    /// A box placed, its sides moved out by `by`.
    fn mesh(&self, (min, max): &Box3, by: [f64; 3]) -> TriMesh {
        let (cos, sin) = self.turn;
        let corners = [
            [min[0] - by[0], min[1] - by[1]],
            [max[0] + by[0], min[1] - by[1]],
            [max[0] + by[0], max[1] + by[1]],
            [min[0] - by[0], max[1] + by[1]],
        ];
        let outline = corners.map(|[x, y]| {
            [
                self.origin[0] + cos * x - sin * y,
                self.origin[1] + sin * x + cos * y,
            ]
        });
        prism(&outline, min[2] - by[2], max[2] + by[2])
    }

    /// The snapshot with every surface `hidden` names read as undecided:
    /// tessellated within 1 to 20 mm by a mesh off by up to that much, or
    /// unmeasured within a box. `None` when the backend refuses.
    fn snapshot(&self, hidden: &[(usize, u64)], volumes: bool) -> Option<WalkabilitySnapshot> {
        let mut geometry = AxiolidGeometry::new();
        for (index, (name, shape, _)) in self.surfaces.iter().enumerate() {
            let exact = self.mesh(shape, [0.0; 3]);
            geometry = match hidden.iter().find(|(at, _)| *at == index) {
                None => geometry.with_mesh(id(name), exact),
                Some((_, how)) if how % 4 == 3 => {
                    let mut low = [f64::MAX; 3];
                    let mut high = [f64::MIN; 3];
                    for at in 0..exact.position_count() {
                        let point = exact.position(at).to_array();
                        for axis in 0..3 {
                            low[axis] = low[axis].min(point[axis]);
                            high[axis] = high[axis].max(point[axis]);
                        }
                    }
                    geometry
                        .with_unmeasured(id(name), "not meshed")
                        .with_unmeasured_bound(id(name), low, high)
                }
                Some((_, how)) => {
                    let mut dice = Dice(how | 1);
                    let deviation = dice.pick(&[1e-3, 5e-3, 2e-2]);
                    // Each corner moves by less than the deviation.
                    let by = [0; 3].map(|_| dice.signed() * deviation / 1.8);
                    geometry.with_tessellated_mesh(id(name), self.mesh(shape, by), deviation)
                }
            };
        }
        let boxes = self
            .portals
            .iter()
            .map(|(name, shape, _)| (name, shape))
            .chain(self.solids.iter().map(|(name, shape)| (name, shape)))
            .chain(self.connectors.iter().map(|(name, shape, _)| (name, shape)));
        for (name, shape) in boxes {
            geometry = geometry.with_mesh(id(name), self.mesh(shape, [0.0; 3]));
        }
        let mut service = AxiolidWalkabilityService::new(geometry, source());
        for (name, _, clear) in &self.portals {
            if let Some(clear) = clear {
                service = service.with_clear_width(id(name), *clear);
            }
        }
        for (name, _, volume) in &self.surfaces {
            if *volume && volumes {
                service = service.with_volume(id(name));
            }
        }
        let obstacles = self
            .solids
            .iter()
            .filter(|(name, _)| self.walls_obstruct || !name.starts_with("wall"))
            .map(|(name, _)| id(name))
            .chain(
                self.surfaces
                    .iter()
                    .filter(|_| self.slabs_obstruct)
                    .map(|(name, ..)| id(name)),
            )
            .collect();
        let (width, height, depth, gap) = self.request;
        let request = WalkabilityRequest::try_new(
            self.surfaces.iter().map(|(name, ..)| id(name)).collect(),
            self.portals.iter().map(|(name, ..)| id(name)).collect(),
            obstacles,
            width,
            height.map(|height| LengthInterval::try_new(0.0, height).unwrap()),
            true,
            false,
        )
        .unwrap()
        .with_connectors(
            self.connectors
                .iter()
                .map(|(name, _, kind)| VerticalConnector::new(id(name), *kind))
                .collect(),
        )
        .unwrap()
        .with_obstruction_depth(depth)
        .unwrap()
        .with_surface_gap(gap)
        .unwrap();
        let request = match self.step {
            Some(step) => request.with_surface_step(step).unwrap(),
            None => request,
        };
        WalkabilityServiceHandle::new(Arc::new(service))
            .snapshot(&request)
            .ok()
    }
}

/// Which surfaces a body can walk between, searched on a grid in the
/// building's own axes without the backend: a second opinion on the exact
/// verdicts.
///
/// The body's centre moves between neighbouring grid points of one surface,
/// or from one surface to another joined to it at or beside the same point, while
/// its disc stays over joined surfaces and it hits no
/// obstacle in its headroom; through a portal it also stands over the
/// portal's own floor.
struct Grid<'b> {
    building: &'b Building,
    radius: f64,
    /// Whether a door stating no clear width lets the body pass.
    lenient_doors: bool,
}

const STEP: f64 = 0.1;

impl Grid<'_> {
    /// A surface's floor and the end of the heights it joins.
    fn heights(&self, at: usize) -> (f64, f64) {
        let (_, (min, max), volume) = &self.building.surfaces[at];
        if *volume {
            (min[2], max[2])
        } else {
            (max[2], max[2] + self.building.request.1.unwrap_or(1.0))
        }
    }

    fn joined(&self, (low, high): (f64, f64), other: usize) -> bool {
        let (z, top) = self.heights(other);
        let near = |step: f64| (z - low).abs() <= step + 1e-9;
        z < high - 1e-9 && low < top - 1e-9 && self.building.step.is_none_or(near)
    }

    /// Whether two surfaces meet in plan.
    fn touch(&self, one: usize, other: usize) -> bool {
        let (_, one, _) = &self.building.surfaces[one];
        let (_, other, _) = &self.building.surfaces[other];
        (0..2)
            .all(|axis| one.0[axis] <= other.1[axis] + 1e-9 && other.0[axis] <= one.1[axis] + 1e-9)
    }

    /// Whether the disc about `at` hits `shape` in plan.
    fn hits(&self, at: [f64; 2], (min, max): &Box3) -> bool {
        let off = [0, 1].map(|axis| (min[axis] - at[axis]).max(at[axis] - max[axis]).max(0.0));
        off[0].hypot(off[1]) < self.radius - 1e-9
    }

    /// Whether a body standing at `at` is clear between `low` and `high`,
    /// a slab obstructing where it reaches up through the headroom.
    fn clear(&self, at: [f64; 2], (low, high): (f64, f64)) -> bool {
        let slabs = self
            .building
            .surfaces
            .iter()
            .filter(|(_, shape, volume)| {
                // One ending inside the headroom is a step up, not a block.
                let reach = self.building.step.map_or(high, |step| low + step + 2e-9);
                self.building.slabs_obstruct && !volume && shape.1[2] >= high.min(reach) - 1e-9
            })
            .map(|(_, shape, _)| shape);
        self.building
            .solids
            .iter()
            .filter(|(name, _)| self.building.walls_obstruct || !name.starts_with("wall"))
            .map(|(_, shape)| shape)
            .chain(slabs)
            .all(|shape| {
                shape.1[2] <= low + 1e-9 || shape.0[2] >= high - 1e-9 || !self.hits(at, shape)
            })
    }

    /// Whether the disc about `at` lies over surfaces joined to `range`,
    /// or over `more`.
    fn carried(&self, at: [f64; 2], range: (f64, f64), more: Option<&Box3>) -> bool {
        let over = |point: [f64; 2], shape: &Box3| {
            (0..2).all(|axis| {
                shape.0[axis] - 1e-9 <= point[axis] && point[axis] <= shape.1[axis] + 1e-9
            })
        };
        let joined: Vec<&Box3> = (0..self.building.surfaces.len())
            .filter(|other| self.joined(range, *other))
            .map(|other| &self.building.surfaces[other].1)
            .chain(more)
            .filter(|shape| self.hits(at, shape))
            .collect();
        // The boxes' edges cut the plan into cells, each covered or not; the
        // disc is carried when every cell it meets is.
        let cuts = [0, 1].map(|axis| {
            let (low, high) = (at[axis] - self.radius, at[axis] + self.radius);
            let mut cuts: Vec<f64> = joined
                .iter()
                .flat_map(|shape| [shape.0[axis], shape.1[axis]])
                .filter(|cut| (low..=high).contains(cut))
                .chain([low, high])
                .collect();
            cuts.sort_by(f64::total_cmp);
            cuts
        });
        cuts[0].windows(2).all(|x| {
            cuts[1].windows(2).all(|y| {
                let near = |low: f64, high: f64, value: f64| value.clamp(low, high) - value;
                let off = near(x[0], x[1], at[0]).hypot(near(y[0], y[1], at[1]));
                let middle = [f64::midpoint(x[0], x[1]), f64::midpoint(y[0], y[1])];
                x[1] - x[0] < 1e-9
                    || y[1] - y[0] < 1e-9
                    || off >= self.radius - 1e-9
                    || joined.iter().any(|shape| over(middle, shape))
            })
        })
    }

    /// Per surface, the group of surfaces and grid points walked between:
    /// two surfaces are connected when they share one.
    #[allow(clippy::too_many_lines)]
    fn groups(&self) -> Vec<std::collections::BTreeSet<usize>> {
        use std::collections::BTreeMap;
        let building = self.building;
        let count = building.surfaces.len();
        let index = |value: f64| (value / STEP).round();
        #[allow(clippy::cast_possible_truncation)]
        let cells = |(min, max): &Box3, by: f64| {
            let low = [0, 1].map(|axis| index(min[axis] - by).floor() as i32);
            let high = [0, 1].map(|axis| index(max[axis] + by).ceil() as i32);
            (low[0]..=high[0])
                .flat_map(move |x| (low[1]..=high[1]).map(move |y| (x, y)))
                .collect::<Vec<_>>()
        };
        let place = |(x, y): (i32, i32)| [f64::from(x) * STEP, f64::from(y) * STEP];
        let mut states: BTreeMap<(usize, (i32, i32)), usize> = BTreeMap::new();
        for (at, (_, shape, _)) in building.surfaces.iter().enumerate() {
            let (z, top) = self.heights(at);
            let high = building.request.1.map_or(top, |height| z + height);
            for cell in cells(shape, 0.0) {
                let point = place(cell);
                let inside = (0..2).all(|axis| {
                    shape.0[axis] - 1e-9 <= point[axis] && point[axis] <= shape.1[axis] + 1e-9
                });
                let passes = building.portals.iter().all(|(_, portal, _)| {
                    portal.0[2] >= top || portal.1[2] <= z || !self.hits(point, portal)
                });
                if inside
                    && passes
                    && self.clear(point, (z, high))
                    && self.carried(point, (z, top), None)
                {
                    let next = states.len();
                    states.insert((at, cell), next);
                }
            }
        }
        for (portal, (_, shape, stated)) in building.portals.iter().enumerate() {
            let width = building.request.0;
            if !stated.map_or(self.lenient_doors, |stated| stated >= width) {
                continue;
            }
            let (z, top) = (shape.0[2], shape.1[2]);
            // Past a raised sill the body already stands on the floor below.
            let sunk = if self.lenient_doors { 0.0 } else { 0.02 };
            let high = building.request.1.map_or(top, |height| z + height - sunk);
            let mut floor = *shape;
            floor.0[0] -= 0.06;
            floor.1[0] += 0.06;
            for cell in cells(shape, self.radius + 0.3) {
                let point = place(cell);
                if self.hits(point, &floor)
                    && self.clear(point, (z, high))
                    && self.carried(point, (z, top), Some(&floor))
                {
                    let next = states.len();
                    states.insert((count + portal, cell), next);
                }
            }
        }
        let mut root: Vec<usize> = (0..states.len()).collect();
        let find = |root: &mut Vec<usize>, mut at: usize| {
            while root[at] != at {
                root[at] = root[root[at]];
                at = root[at];
            }
            at
        };
        for (&(at, (x, y)), &state) in &states {
            let mut near: Vec<usize> = [(x + 1, y), (x, y + 1)]
                .iter()
                .filter_map(|cell| states.get(&(at, *cell)).copied())
                .collect();
            let range = if at < count {
                self.heights(at)
            } else {
                let shape = &building.portals[at - count].1;
                (shape.0[2], shape.1[2])
            };
            near.extend(
                (0..count)
                    .filter(|other| *other != at && self.joined(range, *other))
                    .filter(|other| {
                        if at < count {
                            return self.touch(at, *other);
                        }
                        // A portal opens onto the slab at its sill, not onto
                        // a gallery beside its head.
                        building.surfaces[*other].2
                            || (self.heights(*other).0 - range.0).abs() < 1.0
                    })
                    .flat_map(|other| {
                        // Their shared edge may lie between two grid points.
                        [(x, y), (x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]
                            .map(|cell| (other, cell))
                    })
                    .filter_map(|state| states.get(&state).copied()),
            );
            for other in near {
                let (a, b) = (find(&mut root, state), find(&mut root, other));
                root[a] = b;
            }
        }
        let mut found = vec![std::collections::BTreeSet::new(); count];
        for (&(at, _), &state) in &states {
            if at < count {
                let group = find(&mut root, state);
                found[at].insert(group);
            }
        }
        found
    }
}

/// Holds the exact snapshot of `cases` buildings against [`Grid`]: what it
/// proves a slightly slimmer body walks on the grid, and where it proves no
/// route a slightly wider one finds none. Returns how many pairs were
/// proven, cut off and open.
fn against_grid(seed: u64, cases: usize) -> [usize; 3] {
    let mut dice = Dice(seed);
    let mut counts = [0; 3];
    for case in 0..cases {
        let mut building = Building::new(&mut dice, &[0.0]);
        building.connectors.clear();
        building.request.2 = 0.0;
        let Some(exact) = building.snapshot(&[], true) else {
            continue;
        };
        let grid = |by: f64, lenient_doors: bool| {
            Grid {
                building: &building,
                radius: building.request.0 / 2.0 + by,
                lenient_doors,
            }
            .groups()
        };
        let (slim, wide) = (grid(-0.06, false), grid(0.03, true));
        for a in 0..building.surfaces.len() {
            for b in a + 1..building.surfaces.len() {
                let names = [a, b].map(|at| building.surfaces[at].0.as_str());
                let found = verdict(&exact, names[0], names[1]);
                let walks = |groups: &[std::collections::BTreeSet<usize>]| {
                    !groups[a].is_disjoint(&groups[b])
                };
                assert!(
                    match found {
                        'r' => walks(&slim),
                        'u' => !walks(&wide),
                        _ => true,
                    },
                    "seed {seed} case {case}: {names:?} is {found}; {:?} {} {}",
                    building.request,
                    building.walls_obstruct,
                    building.slabs_obstruct,
                );
                counts[match found {
                    'r' => 0,
                    'u' => 1,
                    _ => 2,
                }] += 1;
            }
        }
    }
    counts
}

#[test]
fn exact_verdicts_agree_with_a_walk_on_a_grid() {
    let [reached, cut, open] = against_grid(0x9_1d, 3);
    println!("{reached} reached, {cut} cut off, {open} open");
    assert!(reached > 20 && cut > 50);
}

#[test]
#[ignore = "minutes long"]
fn exact_verdicts_agree_with_a_walk_on_a_grid_at_length() {
    let runs: Vec<_> = (1..=8_u64)
        .map(|seed| std::thread::spawn(move || against_grid(seed * 0x51_7cc1, 400)))
        .collect();
    let ended: Vec<_> = runs
        .into_iter()
        .map(std::thread::JoinHandle::join)
        .collect();
    for run in ended {
        println!("{:?}", run.expect("no contradiction"));
    }
}

/// The surfaces hidden in a building, and how each is.
type Hidden = Vec<(usize, u64)>;

/// A building, the surfaces hidden in it and whether its rooms are declared
/// volumes; `None` for one without a surface.
fn drawn(dice: &mut Dice, gaps: &[f64]) -> Option<(Building, Hidden, bool)> {
    let building = Building::new(dice, gaps);
    if building.surfaces.is_empty() {
        return None;
    }
    let hidden = (0..dice.pick(&[1, 1, 2, 3]))
        .map(|_| {
            let at = dice.next() % building.surfaces.len() as u64;
            (usize::try_from(at).unwrap(), dice.next())
        })
        .collect();
    let volumes = dice.chance(80);
    Some((building, hidden, volumes))
}

/// The gaps the long comparison draws from.
const GAPS: &[f64] = &[0.0, 0.0, 0.0, 0.15, 0.25];

/// A building of the long comparison in which the overlay refuses the proof
/// of one walk: it stays open, and the snapshot stands.
#[test]
fn a_walk_whose_proof_the_overlay_refuses_takes_no_other_with_it() {
    let mut dice = Dice(5 * 0x9e37_79b9);
    let (building, hidden, volumes) = (0..=156)
        .map(|_| drawn(&mut dice, GAPS))
        .last()
        .flatten()
        .unwrap();
    assert!(building.snapshot(&hidden, volumes).is_some());
}

/// Compares every pair of objects in `cases` buildings: what is cut off with
/// some surfaces undecided is cut off with all exact, and what is reached is
/// never cut off with all exact. Returns
/// how many pairs were decided to be reachable, decided to be cut off, left
/// open though the exact scene decides them, and buildings compared. Rooms
/// are joined across one of the surface gaps `gaps`.
fn sweep(seed: u64, cases: usize, gaps: &[f64]) -> [usize; 4] {
    let mut dice = Dice(seed);
    let mut counts = [0; 4];
    for case in 0..cases {
        let Some((building, hidden, volumes)) = drawn(&mut dice, gaps) else {
            continue;
        };
        let Some(exact) = building.snapshot(&[], volumes) else {
            continue;
        };
        let open = building
            .snapshot(&hidden, volumes)
            .expect("undecided surfaces never refuse what the exact ones do not");
        counts[3] += 1;
        let objects: Vec<ObjectId> = building
            .surfaces
            .iter()
            .map(|(name, ..)| id(name))
            .chain(building.portals.iter().map(|(name, ..)| id(name)))
            .collect();
        for (at, from) in objects.iter().enumerate() {
            for to in &objects[at + 1..] {
                for forbidden in [&[][..], &[VerticalConnectorKind::Ramp][..]] {
                    let of = |snapshot: &WalkabilitySnapshot| match snapshot
                        .route_between_avoiding(from, to, forbidden)
                        .unwrap()
                    {
                        WalkabilityRouteOutcome::Reachable(_) => 'r',
                        WalkabilityRouteOutcome::Unreachable => 'u',
                        WalkabilityRouteOutcome::Indeterminate => '?',
                    };
                    let (truth, found) = (of(&exact), of(&open));
                    // Cut off only where the exact surfaces prove it too. A
                    // proven route may take a hub the exact scene did not
                    // try, but never contradicts it.
                    assert!(
                        found == '?' || found == truth || (found, truth) == ('r', '?'),
                        "seed {seed} case {case}: {from} to {to} is {found}, exactly {truth}; \
                         hidden {:?}",
                        hidden
                            .iter()
                            .map(|(at, how)| (&building.surfaces[*at].0, how))
                            .collect::<Vec<_>>()
                    );
                    match (found, truth) {
                        ('r', _) => counts[0] += 1,
                        ('u', _) => counts[1] += 1,
                        ('?', 'r' | 'u') => counts[2] += 1,
                        _ => {}
                    }
                }
            }
        }
        // A portal's width is bounded no tighter than exactly.
        for (name, ..) in &building.portals {
            let bound = |snapshot: &WalkabilitySnapshot| {
                snapshot
                    .passages()
                    .iter()
                    .find(|passage| passage.portal() == Some(&id(name)))
                    .map(axioval_engine::VerifiedWalkablePassage::clear_width)
                    .unwrap()
            };
            let (truth, found) = (bound(&exact), bound(&open));
            assert!(
                found.lower_metres() <= truth.lower_metres()
                    && found.upper_metres() >= truth.upper_metres() - 1e-6,
                "seed {seed} case {case}: {name} is {found:?}, exactly {truth:?}"
            );
        }
    }
    counts
}

#[test]
fn undecided_surfaces_never_contradict_the_exact_ones() {
    // Joining rooms across a gap takes seconds a building unoptimised; the
    // long run does.
    let [reached, cut, open, compared] = sweep(0x5eed, 4, &[0.0]);
    println!("{reached} reached, {cut} cut off, {open} open, {compared} buildings");
    assert!(compared > 2 && reached > 50 && cut > 50 && open > 0);
}

/// The same comparison over many more buildings; run by hand.
#[test]
#[ignore = "minutes long"]
fn undecided_surfaces_never_contradict_the_exact_ones_at_length() {
    let runs: Vec<_> = (1..=8_u64)
        .map(|seed| std::thread::spawn(move || sweep(seed * 0x9e37_79b9, 400, GAPS)))
        .collect();
    let ended: Vec<_> = runs
        .into_iter()
        .map(std::thread::JoinHandle::join)
        .collect();
    for run in ended {
        println!("{:?}", run.expect("no contradiction"));
    }
}
