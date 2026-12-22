//! Slabs as walkable surfaces: walked on top, beside and below rooms (#530).
//!
//! Slab `slab` (x -4..8.2, y 0..4, top at 0) carries room `a` (x 0..4) and
//! room `b` (x 4.2..8), and a terrace west of `a` that is in no room. A 0.2 m
//! wall stands between the rooms and one between `a` and the terrace, each
//! with a doorway `door` or `west` at y 1..1.9.
use std::sync::Arc;

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidWalkabilityService};
use axioval_engine::{
    LengthInterval, WalkabilityRequest, WalkabilityRouteOutcome, WalkabilityServiceHandle,
    WalkabilitySnapshot,
};
use axioval_ir::{ObjectId, SourceId};

fn source() -> SourceId {
    SourceId::new("cad", "model").expect("valid source")
}

fn id(local: &str) -> ObjectId {
    ObjectId::new(source(), local).expect("valid id")
}

/// A closed prism over the x-z `profile` (counter-clockwise seen from -y,
/// cut into the convex `caps`), from y `y0` to `y1`.
fn extruded(profile: &[[f64; 2]], caps: &[[u32; 3]], y0: f64, y1: f64) -> TriMesh {
    let n = u32::try_from(profile.len()).unwrap();
    let points = [y0, y1]
        .into_iter()
        .flat_map(|y| profile.iter().map(move |p| Point3::new(p[0], y, p[1])))
        .collect();
    let mut indices = Vec::new();
    for [a, b, c] in caps {
        indices.extend([*a, *b, *c, a + n, c + n, b + n]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        indices.extend([i, j + n, j, i, i + n, j + n]);
    }
    TriMesh::new(points, indices)
}

fn cuboid(min: [f64; 3], max: [f64; 3]) -> TriMesh {
    let ([x0, y0, z0], [x1, y1, z1]) = (min, max);
    extruded(
        &[[x0, z0], [x1, z0], [x1, z1], [x0, z1]],
        &[[0, 1, 2], [0, 2, 3]],
        y0,
        y1,
    )
}

/// The scene with a slab whose top lies at `top`.
struct Scene {
    geometry: AxiolidGeometry,
    walls: Vec<ObjectId>,
    doors: Vec<(ObjectId, f64)>,
    surfaces: Vec<ObjectId>,
    height: Option<f64>,
    gap: f64,
    step: Option<f64>,
}

impl Scene {
    fn new() -> Self {
        Self {
            geometry: AxiolidGeometry::new()
                .with_mesh(id("a"), cuboid([0.0, 0.0, 0.0], [4.0, 4.0, 2.7]))
                .with_mesh(id("b"), cuboid([4.2, 0.0, 0.0], [8.0, 4.0, 2.7]))
                .with_mesh(id("slab"), cuboid([-4.0, 0.0, -0.2], [8.2, 4.0, 0.0])),
            walls: Vec::new(),
            doors: Vec::new(),
            surfaces: ["a", "b", "slab"].map(id).to_vec(),
            height: Some(2.0),
            gap: 0.0,
            step: None,
        }
        .wall("west", -0.2, Some(0.85))
        .wall("door", 4.0, Some(0.85))
    }

    fn body(mut self, local: &str, mesh: TriMesh) -> Self {
        self.geometry = self.geometry.with_mesh(id(local), mesh);
        self
    }

    /// A wall from x `x` on, 0.2 m thick, with a doorway for `door` stating
    /// the clear width `clear`, or closed without one.
    fn wall(mut self, door: &str, x: f64, clear: Option<f64>) -> Self {
        let parts = [(0.0, 1.0), (1.0, 1.9), (1.9, 4.0)];
        for (part, (from, to)) in parts.into_iter().enumerate() {
            let name = format!("{door}-wall-{part}");
            self.walls.retain(|wall| *wall != id(&name));
            let bottom = if part == 1 && clear.is_some() {
                2.1
            } else {
                0.0
            };
            self.walls.push(id(&name));
            self = self.body(&name, cuboid([x, from, bottom], [x + 0.2, to, 2.7]));
        }
        self.doors.retain(|(name, _)| *name != id(door));
        if let Some(clear) = clear {
            self.doors.push((id(door), clear));
            self = self.body(door, cuboid([x + 0.05, 1.0, 0.0], [x + 0.15, 1.9, 2.1]));
        }
        self
    }

    fn snapshot(&self) -> WalkabilitySnapshot {
        let mut service = AxiolidWalkabilityService::new(self.geometry.clone(), source())
            .with_volume(id("a"))
            .with_volume(id("b"));
        for (door, clear) in &self.doors {
            service = service.with_clear_width(door.clone(), *clear);
        }
        let request = WalkabilityRequest::try_new(
            self.surfaces.clone(),
            self.doors.iter().map(|(door, _)| door.clone()).collect(),
            self.walls.clone(),
            0.8,
            self.height
                .map(|height| LengthInterval::try_new(0.0, height).unwrap()),
            true,
            false,
        )
        .unwrap()
        .with_surface_gap(self.gap)
        .unwrap();
        let request = match self.step {
            Some(step) => request.with_surface_step(step).unwrap(),
            None => request,
        };
        WalkabilityServiceHandle::new(Arc::new(service))
            .snapshot(&request)
            .unwrap()
    }

    fn verdict(&self, from: &str, to: &str) -> char {
        verdict(&self.snapshot(), from, to)
    }
}

fn verdict(snapshot: &WalkabilitySnapshot, from: &str, to: &str) -> char {
    match snapshot.route_between(&id(from), &id(to)).unwrap() {
        WalkabilityRouteOutcome::Reachable(_) => 'r',
        WalkabilityRouteOutcome::Unreachable => 'u',
        WalkabilityRouteOutcome::Indeterminate => '?',
    }
}

#[test]
fn rooms_on_one_slab_are_connected_by_a_door_and_only_by_one() {
    assert_eq!(Scene::new().verdict("a", "b"), 'r');
    // The slab runs through under the closed wall, and under a door too
    // narrow, which the walk may not pass as slab.
    assert_eq!(Scene::new().wall("door", 4.0, None).verdict("a", "b"), 'u');
    assert_eq!(
        Scene::new().wall("door", 4.0, Some(0.7)).verdict("a", "b"),
        'u'
    );
    // Were the walls not selected, a body could walk round the door.
    let mut open = Scene::new().wall("door", 4.0, Some(0.7));
    open.walls.clear();
    assert_eq!(open.verdict("a", "b"), '?');
}

/// The terrace is no room: `west` opens onto the slab itself.
#[test]
fn a_door_standing_on_a_slab_opens_onto_it() {
    let snapshot = Scene::new().snapshot();
    assert!(snapshot.undecided_surfaces().is_empty());
    assert_eq!(verdict(&snapshot, "slab", "a"), 'r');
    assert_eq!(verdict(&snapshot, "slab", "b"), 'r');
    let closed = Scene::new()
        .wall("west", -0.2, None)
        .wall("door", 4.0, None);
    assert_eq!(closed.verdict("a", "b"), 'u');
}

/// A slab beginning 0.3 m from a door's face carries nobody up to it, unless
/// the rule joins surfaces that far apart; a sill above the slab is named.
#[test]
fn a_door_off_its_slab_is_open_and_says_why() {
    let doubts = |scene: &Scene| {
        let snapshot = scene.snapshot();
        assert_eq!(verdict(&snapshot, "slab", "a"), '?');
        snapshot
            .doubts_between(&id("slab"), &id("a"), |_| {
                axioval_engine::PassageAdmission::Admitted
            })
            .unwrap()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .join("; ")
    };
    let mut short = Scene::new().body("slab", cuboid([-4.0, 0.0, -0.2], [-0.45, 4.0, 0.0]));
    assert!(doubts(&short).contains("slab begins 0.300000 m from the face of cad:model/west"));
    short.gap = 0.3;
    assert_eq!(short.verdict("slab", "a"), 'r');
    // A gallery at the door's head is not what the door opens onto.
    let head = Scene::new().body("slab", cuboid([-4.0, 0.0, 1.9], [-0.2, 4.0, 2.0]));
    assert!(doubts(&head).contains("the sill of cad:model/west lies 2.000000 m off the floor of"));
    let sunk = Scene::new().body("slab", cuboid([-4.0, 0.0, -0.3], [8.2, 4.0, -0.1]));
    assert!(doubts(&sunk).contains("the sill of cad:model/west lies 0.100000 m off the floor of"));
}

/// Two slabs of different thickness whose tops lie level are one floor; the
/// same with their undersides level, their tops 0.15 m apart, are joined
/// only as far as their bodies overlap in height.
#[test]
fn slabs_join_by_their_tops() {
    let beside = |low: f64, top: f64| {
        let mut scene = Scene::new().body("next", cuboid([-8.0, 0.0, low], [-4.0, 4.0, top]));
        scene.surfaces.push(id("next"));
        scene.verdict("next", "a")
    };
    assert_eq!(beside(-0.5, 0.0), 'r');
    assert_eq!(beside(-0.2, -0.05), 'r');
    // Off the slab's own height: a ledge, possible and never proven.
    assert_eq!(beside(0.3, 0.5), '?');
    // Out of its headroom.
    assert_eq!(beside(2.5, 2.7), 'u');
}

/// The step between two slabs, `next` 0.3 m below `slab` (#532): a limit
/// below it parts them, naming the step; one reaching it joins them for
/// certain, though without a limit their bodies do not meet.
#[test]
fn a_step_limit_decides_whether_two_slabs_are_joined() {
    let stepped = |step: Option<f64>| {
        let mut scene = Scene::new().body("next", cuboid([-8.0, 0.0, -0.5], [-4.0, 4.0, -0.3]));
        scene.surfaces.push(id("next"));
        scene.step = step;
        scene.snapshot()
    };
    let step = |snapshot: &WalkabilitySnapshot| {
        let passage = snapshot
            .passages()
            .iter()
            .find(|passage| {
                passage
                    .step()
                    .is_some_and(|step| step.surfaces() == &[id("next"), id("slab")])
            })
            .unwrap();
        let locator = &passage.evidence().locator;
        assert!(locator.contains(":step=0.300000"), "{locator}");
        let step = passage.step().unwrap();
        assert!((step.height_metres() - 0.3).abs() < 1e-9);
        passage.clear_width().upper_metres()
    };
    let parted = stepped(Some(0.02));
    assert_eq!(verdict(&parted, "next", "a"), 'u');
    assert!(step(&parted) <= 0.0);
    // The door's own level floors stay joined.
    assert_eq!(verdict(&parted, "slab", "b"), 'r');
    let joined = stepped(Some(0.3));
    assert_eq!(verdict(&joined, "next", "a"), 'r');
    assert!(step(&joined) > 1.0);
    let unlimited = stepped(None);
    assert_eq!(verdict(&unlimited, "next", "a"), '?');
    assert!(step(&unlimited) > 1.0);
}

/// Rooms touching at different levels, and a door between floors that lie
/// 0.1 m apart: joined without a limit, as ever, and by one of 0.1 m, parted
/// by a lower one unless the sill halves the step.
#[test]
fn a_step_limit_parts_rooms_at_different_levels() {
    let across = |sill: f64, step: Option<f64>| {
        let mut scene = Scene::new()
            .body("a", cuboid([0.0, 0.0, -0.1], [4.0, 4.0, 2.7]))
            .body("door", cuboid([4.05, 1.0, sill], [4.15, 1.9, 2.1]));
        scene.surfaces.retain(|surface| *surface != id("slab"));
        scene.step = step;
        scene.verdict("a", "b")
    };
    assert_eq!(across(0.0, None), 'r');
    assert_eq!(across(0.0, Some(0.1)), 'r');
    assert_eq!(across(0.0, Some(0.05)), 'u');
    assert_eq!(across(-0.05, Some(0.05)), 'r');
    // A threshold higher than the step above one of them is not proven.
    assert_eq!(across(0.1, Some(0.1)), '?');

    let beside = |step: Option<f64>| {
        let mut scene = Scene::new().body("b", cuboid([4.0, 0.0, 0.1], [8.0, 4.0, 2.7]));
        scene.surfaces.retain(|surface| *surface != id("slab"));
        scene.walls.clear();
        scene.doors.clear();
        scene.step = step;
        scene.verdict("a", "b")
    };
    assert_eq!(beside(None), 'r');
    assert_eq!(beside(Some(0.1)), 'r');
    assert_eq!(beside(Some(0.09)), 'u');
}

/// A slab thinning over a recess has one flat top, so it is decided (#514's
/// second case); one whose top steps is not.
#[test]
fn a_slab_is_decided_by_its_top_alone() {
    let caps = [[0, 1, 2], [0, 2, 6], [2, 5, 6], [2, 3, 4], [2, 4, 5]];
    let recess = [
        [-4.0, -0.2],
        [2.0, -0.2],
        [2.0, -0.02],
        [8.2, -0.02],
        [8.2, 0.0],
        [2.0, 0.0],
        [-4.0, 0.0],
    ];
    let scene = Scene::new().body("slab", extruded(&recess, &caps, 0.0, 4.0));
    let snapshot = scene.snapshot();
    assert!(snapshot.undecided_surfaces().is_empty());
    assert_eq!(verdict(&snapshot, "slab", "b"), 'r');

    let caps = [[0, 1, 2], [0, 2, 3], [0, 3, 5], [3, 4, 5]];
    let stepped = [
        [-4.0, -0.2],
        [8.2, -0.2],
        [8.2, 0.0],
        [-1.0, 0.0],
        [-1.0, -0.1],
        [-4.0, -0.1],
    ];
    let scene = Scene::new().body("slab", extruded(&stepped, &caps, 0.0, 4.0));
    let snapshot = scene.snapshot();
    let reason = &snapshot.undecided_surfaces()[&id("slab")];
    assert!(reason.contains("the top of"), "{reason}");
    assert_eq!(verdict(&snapshot, "a", "b"), 'r');
    assert_eq!(verdict(&snapshot, "slab", "a"), '?');
}

/// A slab has no height of its own: without a stated clear height nothing is
/// proven on it, and the rooms keep theirs.
#[test]
fn without_a_clear_height_a_slab_is_undecided() {
    let mut scene = Scene::new();
    scene.height = None;
    let snapshot = scene.snapshot();
    let reason = &snapshot.undecided_surfaces()[&id("slab")];
    assert!(reason.contains("no clear height is stated"), "{reason}");
    assert_eq!(verdict(&snapshot, "a", "b"), 'r');
    assert_eq!(verdict(&snapshot, "slab", "a"), '?');
}

/// A gallery selected as a route surface and an obstacle (#531): 1.8 m up it
/// takes the 2 m headroom from what lies below, 2 m up it does not, and the
/// slab the rooms stand on obstructs neither them nor its own top.
#[test]
fn a_slab_takes_headroom_from_what_lies_below_it_alone() {
    let under = |[x0, x1]: [f64; 2], [base, top]: [f64; 2], obstructs: bool| {
        let mut scene = Scene::new()
            .body("next", cuboid([-8.0, 0.0, -0.2], [-4.0, 4.0, 0.0]))
            .body("gallery", cuboid([x0, 0.0, base], [x1, 4.0, top]));
        scene.surfaces.extend([id("gallery"), id("next")]);
        if obstructs {
            scene.walls.extend([id("gallery"), id("slab"), id("next")]);
        }
        scene.snapshot()
    };
    // Across the terrace: nobody passes below it.
    let terrace = [-1.2, -0.7];
    let low = under(terrace, [1.8, 2.0], true);
    assert_eq!(verdict(&low, "next", "a"), 'u');
    assert_eq!(verdict(&low, "a", "b"), 'r');
    assert!(low.possible_obstacles().is_empty());
    // One that ends inside the headroom might be climbed onto instead.
    let thin = under(terrace, [1.8, 1.9], true);
    assert_eq!(verdict(&thin, "next", "a"), '?');
    for clear in [
        under(terrace, [2.0, 2.2], true),
        under(terrace, [1.8, 2.0], false),
    ] {
        assert_eq!(verdict(&clear, "next", "a"), 'r');
    }
    // Inside a room it is part of the room, reached or not.
    let inside = [4.2, 8.0];
    assert_eq!(verdict(&under(inside, [1.8, 2.0], true), "a", "b"), '?');
    assert_eq!(verdict(&under(inside, [2.0, 2.2], true), "a", "b"), 'r');
}

/// What stands or hangs on or above a slab counts from its top: a duct
/// 1.95 m above it, 2.15 m above its underside, is too low across the
/// terrace, and one 2.05 m above it is clear.
#[test]
fn headroom_counts_from_the_top() {
    let under = |z: f64| {
        let mut scene = Scene::new().body("duct", cuboid([-1.2, 0.0, z], [-0.7, 4.0, z + 0.3]));
        scene = scene.body("next", cuboid([-8.0, 0.0, -0.2], [-4.0, 4.0, 0.0]));
        scene.surfaces.push(id("next"));
        scene.walls.push(id("duct"));
        scene.verdict("next", "a")
    };
    assert_eq!(under(2.05), 'r');
    assert_eq!(under(1.95), 'u');
}
