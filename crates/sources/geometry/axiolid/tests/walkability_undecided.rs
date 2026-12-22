//! Walkable surfaces whose floor is not known exactly (#514): the snapshot
//! is built past them, and every verdict it still gives agrees with the one
//! an exact reading of the same surface gives.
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
    ["a", "b", "t", "u", "z", "c"]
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

/// A slab thinning over a recess lies under `a` and `b`, its flat top on
/// their floor, and carries the terrace beyond `t`. The rooms' routes stay
/// proven. The narrow door onto `z` is still a block, since the slab stops
/// short of it; once the slab reaches under both rooms the door joins, a
/// body could walk round the door on it, and nothing is ruled out.
#[test]
fn a_slab_with_a_stepped_underside_keeps_the_routes_above_it_decided() {
    let mut surfaces = ROOMS.to_vec();
    surfaces.push("slab");
    let on = |x0: f64, obstacles: &[&str]| {
        let geometry = rooms().with_mesh(id("slab"), stepped(x0, 6.0, 8.0, (-0.2, -0.02, 0.0)));
        take(service(geometry), &request(&surfaces, obstacles))
    };
    // Selected as an obstacle too, it lies below the floor, clear of it.
    for obstacles in [&[][..], &["slab"][..]] {
        let snapshot = on(0.5, obstacles);
        let reason = &snapshot.undecided_surfaces()[&id("slab")];
        assert!(reason.contains("is not one horizontal floor"), "{reason}");
        assert!(snapshot.possible_obstacles().is_empty());
        assert_eq!(verdict(&snapshot, "a", "b"), 'r');
        assert_eq!(verdict(&snapshot, "a", "u"), 'r');
        assert_eq!(verdict(&snapshot, "a", "z"), 'u');
        assert_eq!(verdict(&snapshot, "a", "c"), 'u');
        // It can be stood upon, so it is not cut off from the rooms on it.
        assert_eq!(verdict(&snapshot, "a", "slab"), '?');
        assert_eq!(verdict(&snapshot, "c", "slab"), 'u');
    }
    let under_both = on(-1.0, &[]);
    assert_eq!(verdict(&under_both, "a", "b"), 'r');
    assert_eq!(verdict(&under_both, "a", "z"), '?');
}

/// The stepped slab hangs 1.9 m over `b`, inside the 2 m headroom. Selected
/// as an obstacle it leaves `b` open; hanging clear of the band it leaves
/// every route decided. A declared volume obstructs nothing.
#[test]
fn an_undecided_slab_overhead_still_takes_headroom_below() {
    let mut surfaces = ROOMS.to_vec();
    surfaces.push("slab");
    let at = |z: f64, obstacles: &[&str], tessellated: bool| {
        let mesh = stepped(4.2, 6.0, 8.0, (z, z + 0.1, z + 0.3));
        let geometry = if tessellated {
            rooms().with_tessellated_mesh(id("slab"), mesh, 1e-3)
        } else {
            rooms().with_mesh(id("slab"), mesh)
        };
        take(service(geometry), &request(&surfaces, obstacles))
    };
    for tessellated in [false, true] {
        let low = at(1.9, &["slab"], tessellated);
        assert_eq!(low.possible_obstacles(), &[id("slab")]);
        assert_eq!(verdict(&low, "a", "b"), '?', "{tessellated}");
        assert_eq!(verdict(&low, "t", "u"), 'r', "{tessellated}");
        // Not selected as an obstacle, it obstructs nothing.
        assert_eq!(verdict(&at(1.9, &[], tessellated), "a", "b"), 'r');
        // Clear of the band by more than the deviation.
        let high = at(2.002, &["slab"], tessellated);
        assert!(high.possible_obstacles().is_empty());
        assert_eq!(verdict(&high, "a", "b"), 'r', "{tessellated}");
    }
    // Within the deviation of the band it may still reach into it.
    assert_eq!(verdict(&at(2.0005, &["slab"], true), "a", "b"), '?');
    assert_eq!(verdict(&at(2.0005, &["slab"], false), "a", "b"), 'r');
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
            AxiolidWalkabilityService::new(geometry, source()),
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
        };
        let (dx, dy) = (4.0, dice.pick(&[1.2, 3.0]));
        for storey in 0..2 {
            let z = f64::from(storey) * 3.0;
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
        WalkabilityServiceHandle::new(Arc::new(service))
            .snapshot(&request)
            .ok()
    }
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
        let building = Building::new(&mut dice, gaps);
        if building.surfaces.is_empty() {
            continue;
        }
        let hidden: Vec<(usize, u64)> = (0..dice.pick(&[1, 1, 2, 3]))
            .map(|_| {
                let at = dice.next() % building.surfaces.len() as u64;
                (usize::try_from(at).unwrap(), dice.next())
            })
            .collect();
        let volumes = dice.chance(80);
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
    let [reached, cut, open, compared] = sweep(0x5eed, 8, &[0.0]);
    println!("{reached} reached, {cut} cut off, {open} open, {compared} buildings");
    assert!(compared > 4 && reached > 50 && cut > 50 && open > 50);
}

/// The same comparison over many more buildings; run by hand.
#[test]
#[ignore = "minutes long"]
fn undecided_surfaces_never_contradict_the_exact_ones_at_length() {
    let runs: Vec<_> = (1..=8_u64)
        .map(|seed| {
            std::thread::spawn(move || sweep(seed * 0x9e37_79b9, 400, &[0.0, 0.0, 0.0, 0.15, 0.25]))
        })
        .collect();
    for run in runs {
        println!("{:?}", run.join().expect("no contradiction"));
    }
}
