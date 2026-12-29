//! What a barrier leaves open (#628, #623): one body or many, straight,
//! round a corner and up a stair, however the building is turned.
#![allow(missing_docs)]

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidGuardService};
use axioval_engine::{
    BarrierError, BarrierEvidence, BarrierFindings, BarrierOpening, BarrierQuestion,
    BarrierRequest, BarrierUnderside, Foothold, GuardService,
};
use axioval_ir::{ObjectId, SourceId};

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "model").unwrap(), local).unwrap()
}

type Map = Box<dyn Fn([f64; 3]) -> [f64; 3]>;

/// Solids drawn along x, each point put through a map.
struct Drawn {
    points: Vec<Point3>,
    indices: Vec<u32>,
    map: Map,
}

impl Drawn {
    fn new() -> Self {
        Self {
            points: Vec::new(),
            indices: Vec::new(),
            map: Box::new(|p| p),
        }
    }

    /// Draws on along the direction `turn` from `at`.
    fn leg(&mut self, at: [f64; 2], turn: f64) {
        self.map = Box::new(move |[x, y, z]| {
            [
                at[0] + x * turn.cos() - y * turn.sin(),
                at[1] + x * turn.sin() + y * turn.cos(),
                z,
            ]
        });
    }

    /// The solid between two outlines of as many points, each seen from
    /// above or outside counter-clockwise, `low` below or behind `high`.
    fn between(&mut self, low: &[[f64; 3]], high: &[[f64; 3]]) {
        let base = u32::try_from(self.points.len()).unwrap();
        let count = u32::try_from(low.len()).unwrap();
        for point in low.iter().chain(high) {
            self.points.push(Point3::from((self.map)(*point)));
        }
        for i in 1..count - 1 {
            self.indices.extend([base, base + i + 1, base + i]);
            self.indices
                .extend([base + count, base + count + i, base + count + i + 1]);
        }
        for i in 0..count {
            let j = (i + 1) % count;
            self.indices.extend([base + i, base + j, base + count + j]);
            self.indices
                .extend([base + i, base + count + j, base + count + i]);
        }
    }

    /// A box whose ends lie at the heights `z` at `x.0` and rise by `rise`
    /// per metre.
    fn sloped(&mut self, x: (f64, f64), y: (f64, f64), z: (f64, f64), rise: f64) {
        let plan = [(x.0, y.0), (x.1, y.0), (x.1, y.1), (x.0, y.1)];
        let at = |level: f64| plan.map(|(a, b)| [a, b, level + rise * (a - x.0)]).to_vec();
        self.between(&at(z.0), &at(z.1));
    }

    fn block(&mut self, x: (f64, f64), y: (f64, f64), z: (f64, f64)) {
        self.sloped(x, y, z, 0.0);
    }

    /// An upright round bar.
    fn bar(&mut self, at: (f64, f64), radius: f64, z: (f64, f64)) {
        let ring = |level: f64| -> Vec<[f64; 3]> {
            (0..16)
                .map(|step| {
                    let angle = f64::from(step) / 16.0 * TAU;
                    [
                        at.0 + radius * angle.cos(),
                        at.1 + radius * angle.sin(),
                        level,
                    ]
                })
                .collect()
        };
        self.between(&ring(z.0), &ring(z.1));
    }

    /// A level round rail along x.
    fn rail(&mut self, x: (f64, f64), (y, z): (f64, f64), radius: f64) {
        let ring = |at: f64| -> Vec<[f64; 3]> {
            (0..16)
                .map(|step| {
                    let angle = f64::from(step) / 16.0 * TAU;
                    [at, y + radius * angle.cos(), z + radius * angle.sin()]
                })
                .collect()
        };
        self.between(&ring(x.0), &ring(x.1));
    }

    fn mesh(&self, (turn, shift): (f64, [f64; 3])) -> TriMesh {
        let points = self
            .points
            .iter()
            .map(|p| {
                Point3::new(
                    p.x * turn.cos() - p.y * turn.sin() + shift[0],
                    p.x * turn.sin() + p.y * turn.cos() + shift[1],
                    p.z + shift[2],
                )
            })
            .collect();
        TriMesh::new(points, self.indices.clone())
    }
}

const PLACES: [(f64, [f64; 3]); 6] = [
    (0.0, [0.0; 3]),
    (0.31, [3.0, -7.0, 2.8]),
    (FRAC_PI_4, [0.0; 3]),
    (1.234, [1200.5, 830.25, 112.0]),
    (FRAC_PI_2, [0.0; 3]),
    (2.9, [412_000.0, 5_653_000.0, 240.0]),
];

fn ask(
    barrier: &Drawn,
    surfaces: &Drawn,
    place: (f64, [f64; 3]),
    band: (f64, f64),
    question: BarrierQuestion,
) -> Result<BarrierEvidence, BarrierError> {
    let mut geometry = AxiolidGeometry::new().with_mesh(id("barrier"), barrier.mesh(place));
    if !surfaces.points.is_empty() {
        geometry = geometry.with_mesh(id("slab"), surfaces.mesh(place));
    }
    asked(geometry, band, question)
}

fn asked(
    geometry: AxiolidGeometry,
    band: (f64, f64),
    question: BarrierQuestion,
) -> Result<BarrierEvidence, BarrierError> {
    AxiolidGuardService::new(geometry, SourceId::new("cad", "model").unwrap()).measure_barrier(
        &BarrierRequest {
            barrier: id("barrier"),
            surfaces: vec![id("slab")],
            band,
            reach: 0.3,
            overhang: 0.3,
            question,
        },
    )
}

fn openings(
    barrier: &Drawn,
    surfaces: &Drawn,
    place: (f64, [f64; 3]),
    band: (f64, f64),
) -> Vec<BarrierOpening> {
    let found = ask(barrier, surfaces, place, band, BarrierQuestion::Openings).unwrap();
    assert!(found.gaps.is_empty(), "{:?}", found.gaps);
    match found.found {
        BarrierFindings::Openings(found) => found,
        other => panic!("{other:?}"),
    }
}

fn is(bounds: (f64, f64), value: f64) {
    assert!(
        bounds.0 <= value + 1.0e-8
            && value - 1.0e-8 <= bounds.1
            && bounds.1 - bounds.0 < 1.0e-7
            && (bounds.0 - value).abs() < 1.0e-7,
        "{bounds:?} is not {value}"
    );
}

/// How far apart a place told and one drawn lie, along the drawing.
fn drawn(at: [f64; 3], (turn, shift): (f64, [f64; 3])) -> [f64; 3] {
    let (x, y) = (at[0] - shift[0], at[1] - shift[1]);
    [
        x * turn.cos() + y * turn.sin(),
        y * turn.cos() - x * turn.sin(),
        at[2] - shift[2],
    ]
}

/// A slab under and beside a barrier drawn along x.
fn slab(x: (f64, f64)) -> Drawn {
    let mut slab = Drawn::new();
    slab.block(x, (-3.0, 0.5), (-0.2, 0.0));
    slab
}

/// A railing from `from` for `gaps` gaps between square bars 20 mm wide, all
/// `gap` wide but the fourth, on posts at its ends.
fn railing(drawn: &mut Drawn, gaps: u32, gap: f64, fourth: f64, bottom: f64) -> f64 {
    drawn.block((0.0, 0.04), (-0.02, 0.02), (0.0, 1.0));
    let mut x = 0.04;
    for index in 0..gaps {
        x += if index == 3 { fourth } else { gap };
        if index + 1 < gaps {
            drawn.block((x, x + 0.02), (-0.01, 0.01), (bottom + 0.03, 1.0));
            x += 0.02;
        }
    }
    drawn.block((x, x + 0.04), (-0.02, 0.02), (0.0, 1.0));
    let end = x + 0.04;
    drawn.block((0.0, end), (-0.015, 0.015), (bottom, bottom + 0.03));
    drawn.block((0.0, end), (-0.025, 0.025), (1.0, 1.04));
    end
}

#[test]
fn the_widest_gap_between_bars_is_told_with_its_place() {
    let mut barrier = Drawn::new();
    railing(&mut barrier, 12, 0.11, 0.17, 0.08);
    for place in PLACES {
        let found = openings(&barrier, &slab((-1.0, 3.0)), place, (0.0, 0.9));
        let [opening] = found[..] else {
            panic!("{found:?}")
        };
        is(opening.sphere, 0.17);
        is(opening.width, 0.17);
        // From the bottom rail to the handrail.
        is(opening.height, 0.89);
        let at = drawn(opening.at, place);
        // Posts and bars before it: 0.04 + 3 · 0.13, and half its width.
        assert!((at[0] - 0.515).abs() < 1.0e-6, "{at:?}");
        assert!(at[1].abs() < 1.0e-6 && at[2] > 0.1 && at[2] < 1.0, "{at:?}");
    }
}

#[test]
fn round_bars_of_one_body_are_measured_between_their_flanks() {
    let mut barrier = Drawn::new();
    for index in 0..10 {
        barrier.bar((f64::from(index) * 0.13, 0.0), 0.01, (0.0, 0.98));
    }
    barrier.rail((0.0, 1.17), (0.0, 0.99), 0.02);
    for place in PLACES {
        let found = openings(&barrier, &slab((-1.0, 3.0)), place, (0.0, 0.9));
        let [opening] = found[..] else {
            panic!("{found:?}")
        };
        is(opening.sphere, 0.11);
        is(opening.width, 0.11);
    }
}

#[test]
fn the_gap_below_and_the_height_band_count() {
    let mut barrier = Drawn::new();
    railing(&mut barrier, 12, 0.10, 0.10, 0.14);
    for place in PLACES {
        let all = openings(&barrier, &slab((-1.0, 3.0)), place, (0.0, 0.9));
        is(all[0].sphere, 0.14);
        is(all[0].height, 0.14);
        // Between the posts.
        assert!(all[0].width.0 > 1.0);
        // Above the bottom rail only the bars count.
        let above = openings(&barrier, &slab((-1.0, 3.0)), place, (0.15, 0.9));
        is(above[0].sphere, 0.10);
    }
}

#[test]
fn level_bars_are_told_by_the_clear_height_between_them() {
    let mut barrier = Drawn::new();
    barrier.block((0.0, 0.04), (-0.02, 0.02), (0.0, 1.0));
    barrier.block((1.5, 1.54), (-0.02, 0.02), (0.0, 1.0));
    // 30 mm wide, 60 mm apart, the uppermost 90 mm below the handrail.
    let mut z = 0.06;
    while z < 0.85 {
        barrier.block((0.0, 1.54), (-0.01, 0.01), (z, z + 0.03));
        z += 0.09;
    }
    barrier.block((0.0, 1.54), (-0.025, 0.025), (z, z + 0.05));
    for place in PLACES {
        let found = openings(&barrier, &slab((-1.0, 3.0)), place, (0.0, 0.7));
        is(found[0].sphere, 0.06);
        is(found[0].height, 0.06);
        is(found[0].width, 1.46);
    }
}

/// Both legs of a corner are runs of their own, the wider gap in the second.
fn cornered(turn: f64) -> Drawn {
    let mut barrier = Drawn::new();
    let end = railing(&mut barrier, 10, 0.11, 0.11, 0.08) - 0.02;
    // The corner post stands on both legs.
    barrier.leg([end, 0.0], turn);
    barrier.leg([end - 0.02 * turn.cos(), -0.02 * turn.sin()], turn);
    railing(&mut barrier, 10, 0.11, 0.15, 0.08);
    barrier
}

#[test]
fn a_corner_joins_two_runs_and_hides_no_opening() {
    for turn in [FRAC_PI_2, -FRAC_PI_4, 1.1] {
        let mut ground = Drawn::new();
        ground.block((-4.0, 5.0), (-4.0, 4.0), (-0.2, 0.0));
        for place in PLACES {
            let found = openings(&cornered(turn), &ground, place, (0.0, 0.9));
            assert_eq!(found.len(), 2, "{found:?}");
            let mut spheres: Vec<(f64, f64)> = found.iter().map(|opening| opening.sphere).collect();
            spheres.sort_by(|a, b| a.0.total_cmp(&b.0));
            is(spheres[0], 0.11);
            is(spheres[1], 0.15);
        }
    }
}

/// The last bar of one leg and the first of the other with nothing at the
/// corner between them.
#[test]
fn an_open_corner_is_never_told_as_closed() {
    let mut barrier = Drawn::new();
    let leg = |barrier: &mut Drawn| {
        barrier.block((-0.02, 1.5), (-0.02, 0.02), (1.0, 1.04));
        for index in 0..12 {
            let x = 0.15 + 0.1 * f64::from(index);
            barrier.block((x, x + 0.02), (-0.01, 0.01), (0.0, 1.0));
        }
    };
    leg(&mut barrier);
    barrier.leg([0.0, 0.0], FRAC_PI_2);
    leg(&mut barrier);
    let mut ground = Drawn::new();
    ground.block((-4.0, 5.0), (-4.0, 4.0), (-0.2, 0.0));
    for place in PLACES {
        let found = openings(&barrier, &ground, place, (0.0, 0.9));
        let most = found.iter().map(|o| o.sphere.1).fold(0.0, f64::max);
        // Diagonally past both bars, about 0.14 · √2.
        assert!(most > 0.19, "{found:?}");
    }
}

/// Eight steps of 0.28 m by 0.175 m along x from the origin.
fn stair() -> Drawn {
    let mut stair = Drawn::new();
    for step in 0..8 {
        let x = f64::from(step) * 0.28;
        let z = f64::from(step + 1) * 0.175;
        stair.block((x, x + 0.28), (-1.0, 0.1), (z - 0.175, z));
    }
    stair
}

const PITCH: f64 = 0.175 / 0.28;

/// A railing rising with the stair: bars on the treads' line, a handrail and
/// a bottom rail parallel to the pitch `above` it.
fn rising(gap: f64, above: f64) -> Drawn {
    let mut barrier = Drawn::new();
    let line = |x: f64| 0.175 + PITCH * x;
    let long = 0.02 + 16.0 * (gap + 0.02);
    for index in 0..=16 {
        let x = f64::from(index) * (gap + 0.02);
        barrier.sloped(
            (x, x + 0.02),
            (-0.01, 0.01),
            (line(x) + above + 0.01, line(x) + 0.9),
            PITCH,
        );
    }
    let mut rail = |low: f64, high: f64| {
        barrier.sloped(
            (0.0, long),
            (-0.02, 0.02),
            (line(0.0) + low, line(0.0) + high),
            PITCH,
        );
    };
    rail(above, above + 0.03);
    rail(0.88, 0.93);
    barrier
}

#[test]
fn a_railing_rising_with_a_stair_is_measured_above_its_steps() {
    for place in PLACES {
        // Above the bottom rail, the bars alone.
        let found = openings(&rising(0.11, 0.05), &stair(), place, (0.3, 0.7));
        assert_eq!(found.len(), 1);
        is(found[0].sphere, 0.11);
        is(found[0].width, 0.11);
        // The triangle between tread, riser and bottom rail: the rail runs
        // 5 cm above the steps' edges.
        let found = openings(&rising(0.08, 0.05), &stair(), place, (0.0, 0.7));
        let up = 0.175 + 0.05;
        // A right angle with the rail across it, its sides `up / PITCH`
        // along the tread and `up` up the riser.
        let (a, b) = (up, up / PITCH);
        let inscribed = a + b - a.hypot(b);
        is(found[0].sphere, inscribed);
    }
}

#[test]
fn closed_panels_have_no_opening_and_perforated_ones_their_own() {
    let posts = |barrier: &mut Drawn| {
        for x in [0.0, 1.5, 3.0] {
            barrier.block((x, x + 0.04), (-0.02, 0.02), (0.0, 1.0));
        }
    };
    let mut glass = Drawn::new();
    posts(&mut glass);
    glass.block((0.04, 1.5), (-0.008, 0.008), (0.0, 0.95));
    glass.block((1.54, 3.0), (-0.008, 0.008), (0.0, 0.95));
    let mut wall = Drawn::new();
    wall.block((0.0, 3.0), (-0.12, 0.12), (0.0, 0.9));
    // Glass held 30 mm clear of the posts and 50 mm above the slab.
    let mut held = Drawn::new();
    posts(&mut held);
    held.block((0.07, 1.47), (-0.008, 0.008), (0.05, 0.95));
    held.block((1.57, 2.97), (-0.008, 0.008), (0.05, 0.95));
    held.block((0.0, 3.04), (-0.02, 0.02), (1.0, 1.04));
    for place in PLACES {
        for closed in [&glass, &wall] {
            let found = openings(closed, &slab((-1.0, 4.0)), place, (0.0, 0.8));
            assert_eq!(found.len(), 1);
            is(found[0].sphere, 0.0);
            is(found[0].width, 0.0);
        }
        let found = openings(&held, &slab((-1.0, 4.0)), place, (0.0, 0.8));
        // Where the gaps meet at the corner a little more passes.
        assert!(found[0].sphere.0 > 0.05 - 1.0e-8, "{found:?}");
        assert!(found[0].sphere.1 < 0.056, "{found:?}");
        let found = openings(&held, &slab((-1.0, 4.0)), place, (0.2, 0.8));
        is(found[0].sphere, 0.03);
    }
    // A mesh of wires 4 mm thick, 50 mm by 100 mm.
    let mut mesh = Drawn::new();
    posts(&mut mesh);
    for index in 0..60 {
        let x = 0.04 + f64::from(index) * 0.05;
        mesh.block((x, x + 0.004), (-0.002, 0.002), (0.0, 1.0));
    }
    for index in 0..10 {
        let z = f64::from(index) * 0.1;
        mesh.block((0.0, 3.0), (0.002, 0.006), (z, z + 0.004));
    }
    for place in &PLACES[1..3] {
        let found = openings(&mesh, &slab((-1.0, 4.0)), *place, (0.0, 0.8));
        is(found[0].sphere, 0.046);
        is(found[0].width, 0.046);
    }
}

/// Bars set off from one another by turns let a ball wind through.
#[test]
fn bars_off_one_another_give_bounds_not_a_value() {
    let mut barrier = Drawn::new();
    barrier.block((0.0, 0.04), (-0.02, 0.02), (0.0, 1.0));
    barrier.block((2.0, 2.04), (-0.02, 0.02), (0.0, 1.0));
    barrier.block((0.0, 2.04), (-0.1, 0.1), (1.0, 1.04));
    for index in 1..20 {
        let x = f64::from(index) * 0.1;
        let y = if index % 2 == 0 { 0.07 } else { -0.07 };
        barrier.block((x, x + 0.02), (y - 0.01, y + 0.01), (0.0, 1.0));
    }
    for place in PLACES {
        let found = openings(&barrier, &slab((-1.0, 3.0)), place, (0.0, 0.8));
        let (low, high) = found[0].sphere;
        assert!(low <= 0.08 + 1.0e-8 && low > 0.07, "{found:?}");
        assert!(high > 0.13 && high < 0.2, "{found:?}");
    }
}

#[test]
fn a_missing_panel_and_a_hand_rail_alone_are_open() {
    // Two closed panels half a metre apart on a kerb.
    let mut gap = Drawn::new();
    gap.block((0.0, 2.5), (-0.03, 0.03), (0.0, 0.05));
    gap.block((0.0, 1.0), (-0.01, 0.01), (0.05, 1.0));
    gap.block((1.5, 2.5), (-0.01, 0.01), (0.05, 1.0));
    // A handrail with nothing under it but its posts, reaching past them.
    let mut bare = Drawn::new();
    bare.block((0.0, 2.6), (-0.02, 0.02), (0.9, 0.95));
    bare.block((0.3, 0.34), (-0.02, 0.02), (0.0, 0.9));
    bare.block((2.26, 2.3), (-0.02, 0.02), (0.0, 0.9));
    for place in PLACES {
        let found = openings(&gap, &slab((-1.0, 4.0)), place, (0.0, 0.9));
        is(found[0].sphere, 0.5);
        is(found[0].width, 0.5);
        let found = openings(&bare, &slab((-1.0, 4.0)), place, (0.0, 0.8));
        is(found[0].sphere, 0.9);
        is(found[0].width, 1.92);
        // The handrail's ends past the posts are no part of it.
        assert!((found[0].run.length - 2.0).abs() < 1.0e-8, "{found:?}");
    }
}

#[test]
fn what_is_not_known_exactly_gives_bounds() {
    let mut barrier = Drawn::new();
    railing(&mut barrier, 12, 0.11, 0.17, 0.08);
    let place = PLACES[1];
    let geometry = AxiolidGeometry::new()
        .with_tessellated_mesh(id("barrier"), barrier.mesh(place), 0.001)
        .with_mesh(id("slab"), slab((-1.0, 3.0)).mesh(place));
    let found = asked(geometry, (0.0, 0.9), BarrierQuestion::Openings).unwrap();
    assert!(!found.evidence.exact);
    let BarrierFindings::Openings(found) = found.found else {
        panic!()
    };
    let (low, high) = found[0].sphere;
    assert!((low - 0.168).abs() < 1.0e-7 && (high - 0.172).abs() < 1.0e-7);
    assert!(found[0].width.0 <= 0.168 + 1.0e-7 && found[0].width.1 >= 0.172 - 1.0e-7);
}

#[test]
fn a_part_with_no_surface_is_told_as_open() {
    let mut barrier = Drawn::new();
    railing(&mut barrier, 24, 0.11, 0.17, 0.08);
    for place in PLACES {
        // The slab ends in the middle of the barrier.
        let found = ask(
            &barrier,
            &slab((-1.0, 1.5)),
            place,
            (0.0, 0.9),
            BarrierQuestion::Openings,
        )
        .unwrap();
        assert_eq!(found.gaps.len(), 1);
        assert!(found.gaps[0].why.contains("no selected surface"));
        // What lies over the slab is still measured.
        let BarrierFindings::Openings(found) = found.found else {
            panic!()
        };
        is(found[0].sphere, 0.17);
        // Nothing beneath any of it: no run, only the gap.
        let found = ask(
            &barrier,
            &slab((20.0, 21.0)),
            place,
            (0.0, 0.9),
            BarrierQuestion::Openings,
        )
        .unwrap();
        assert_eq!(found.found, BarrierFindings::Openings(vec![]));
        assert_eq!(found.gaps.len(), 1);
    }
    let missing = ask(
        &barrier,
        &Drawn::new(),
        PLACES[0],
        (0.0, 0.9),
        BarrierQuestion::Openings,
    );
    assert!(matches!(missing, Err(BarrierError::Unavailable(why)) if why.contains("slab")));
}

fn footholds(
    barrier: &Drawn,
    surfaces: &Drawn,
    place: (f64, [f64; 3]),
    band: (f64, f64),
    depth: f64,
) -> Vec<Foothold> {
    let question = BarrierQuestion::Footholds {
        room: 0.05,
        depth,
        steepest: FRAC_PI_4,
    };
    let found = ask(barrier, surfaces, place, band, question).unwrap();
    assert!(found.gaps.is_empty(), "{:?}", found.gaps);
    match found.found {
        BarrierFindings::Footholds(found) => found,
        other => panic!("{other:?}"),
    }
}

#[test]
fn rails_and_ledges_are_footholds_by_height_and_depth() {
    let mut barrier = Drawn::new();
    let end = railing(&mut barrier, 12, 0.11, 0.11, 0.08);
    barrier.rail((0.0, end), (0.05, 0.4), 0.02);
    for place in PLACES {
        let found = footholds(&barrier, &slab((-1.0, 3.0)), place, (0.0, 0.7), 0.02);
        // The bottom rail, 30 mm deep between the 20 mm bars, whose sides leave
        // 5 mm; and the round rail along all of it.
        let (rails, round): (Vec<_>, Vec<_>) = found
            .iter()
            .partition::<Vec<&Foothold>, _>(|held| held.lowest.0 < 0.2);
        assert_eq!(rails.len(), 12, "{found:?}");
        for held in rails {
            is(held.depth, 0.03);
            is(held.length, 0.11);
            is(held.lowest, 0.11);
            is(held.highest, 0.11);
            assert!(held.certain && held.slope < 1.0e-9);
        }
        assert_eq!(round.len(), 1, "{found:?}");
        is(round[0].depth, 0.04);
        is(round[0].length, end);
        is(round[0].highest, 0.42);
        let at = drawn(round[0].at, place);
        assert!((at[2] - 0.42).abs() < 1.0e-6);
        // Shallower ones asked for, the bottom rail is one along the bars.
        let found = footholds(&barrier, &slab((-1.0, 3.0)), place, (0.0, 0.2), 0.004);
        assert_eq!(found.len(), 1, "{found:?}");
        is(found[0].depth, 0.03);
    }
}

#[test]
fn plain_panels_offer_no_foothold_and_corners_no_deeper_one() {
    let mut glass = Drawn::new();
    glass.block((0.0, 3.0), (-0.008, 0.008), (0.0, 0.95));
    for place in PLACES {
        assert_eq!(
            footholds(&glass, &slab((-1.0, 4.0)), place, (0.0, 0.8), 0.005),
            []
        );
        let mut ground = Drawn::new();
        ground.block((-4.0, 5.0), (-4.0, 4.0), (-0.2, 0.0));
        let found = footholds(&cornered(FRAC_PI_2), &ground, place, (0.0, 0.8), 0.02);
        assert!(found.len() >= 20, "{found:?}");
        for held in &found {
            is(held.depth, 0.03);
        }
    }
}

#[test]
fn rails_rising_with_a_stair_are_footholds_on_their_slope() {
    for place in PLACES {
        let found = footholds(&rising(0.11, 0.05), &stair(), place, (0.0, 0.7), 0.03);
        assert!(!found.is_empty());
        for held in &found {
            is(held.depth, 0.04);
            assert!((held.slope - PITCH.atan()).abs() < 1.0e-9);
            // Over a tread's back it is higher than over its edge.
            assert!(held.lowest.0 > 0.079 && held.highest.1 < 0.256, "{held:?}");
        }
    }
}

fn underside(
    barrier: &Drawn,
    surfaces: &Drawn,
    place: (f64, [f64; 3]),
    band: (f64, f64),
    (supports, bridged): (f64, f64),
) -> (Vec<BarrierUnderside>, Vec<String>) {
    let question = BarrierQuestion::Underside { supports, bridged };
    let found = ask(barrier, surfaces, place, band, question).unwrap();
    let gaps = found.gaps.into_iter().map(|gap| gap.why).collect();
    match found.found {
        BarrierFindings::Underside(found) => (found, gaps),
        other => panic!("{other:?}"),
    }
}

/// #623: one body, its posts on the floor and its infill 0.25 m above it.
fn raised(drawn: &mut Drawn) -> f64 {
    for x in [0.0, 1.0, 2.0] {
        drawn.block((x, x + 0.05), (-0.025, 0.025), (0.0, 1.0));
    }
    drawn.block((0.0, 2.05), (-0.01, 0.01), (0.25, 0.9));
    2.05
}

#[test]
fn the_gap_beneath_the_infill_is_told_without_the_posts() {
    let mut straight = Drawn::new();
    raised(&mut straight);
    for place in PLACES {
        let ground = slab((-1.0, 4.0));
        let (with, _) = underside(&straight, &ground, place, (0.0, 0.12), (0.0, 0.0));
        is(with[0].least, 0.0);
        is(with[0].greatest, 0.25);
        is(with[0].band_length, 0.15);
        let (without, gaps) = underside(&straight, &ground, place, (0.0, 0.12), (0.06, 0.0));
        assert_eq!(gaps, Vec::<String>::new());
        is(without[0].least, 0.25);
        is(without[0].greatest, 0.25);
        is(without[0].length, 1.9);
        is(without[0].band_length, 0.0);
        // Held to a quarter of a metre, all of it lies within.
        let (all, _) = underside(&straight, &ground, place, (0.0, 0.25), (0.06, 0.0));
        is(all[0].band_length, 1.9);
        // Around a corner, both legs.
        for turn in [FRAC_PI_2, 0.8] {
            let mut barrier = Drawn::new();
            raised(&mut barrier);
            barrier.leg([2.025, 0.0], turn);
            barrier.leg([2.025 - 0.025 * turn.cos(), -0.025 * turn.sin()], turn);
            raised(&mut barrier);
            let mut ground = Drawn::new();
            ground.block((-4.0, 5.0), (-4.0, 4.0), (-0.2, 0.0));
            let (found, _) = underside(&barrier, &ground, place, (0.0, 0.12), (0.06, 0.0));
            assert_eq!(found.len(), 2);
            for leg in found {
                is(leg.least, 0.25);
                is(leg.greatest, 0.25);
                is(leg.band_length, 0.0);
            }
        }
    }
}

#[test]
fn breaks_between_hanging_bars_are_passed_over_as_far_as_stated() {
    let mut barrier = Drawn::new();
    barrier.block((0.0, 0.05), (-0.025, 0.025), (0.0, 1.0));
    barrier.block((2.05, 2.1), (-0.025, 0.025), (0.0, 1.0));
    barrier.block((0.0, 2.1), (-0.025, 0.025), (0.95, 1.0));
    for index in 0..16 {
        let x = 0.15 + 0.12 * f64::from(index);
        barrier.block((x, x + 0.02), (-0.01, 0.01), (0.1, 0.95));
    }
    for place in PLACES {
        let ground = slab((-1.0, 4.0));
        let (found, _) = underside(&barrier, &ground, place, (0.0, 0.12), (0.06, 0.0));
        is(found[0].greatest, 0.95);
        let (found, _) = underside(&barrier, &ground, place, (0.0, 0.12), (0.06, 0.12));
        is(found[0].least, 0.1);
        is(found[0].greatest, 0.1);
    }
}

#[test]
fn the_gap_beneath_a_rail_on_a_stair_swings_with_the_steps() {
    for place in PLACES {
        let (found, _) = underside(&rising(0.11, 0.05), &stair(), place, (0.0, 0.1), (0.0, 0.0));
        is(found[0].least, 0.05);
        // Just before a riser it is a riser more.
        is(found[0].greatest, 0.225);
    }
}

/// The same body as another export writes it: its triangles in another order,
/// each begun from another corner.
fn exported_again(body: &Drawn, seed: usize) -> Drawn {
    let count = body.indices.len() / 3;
    let mut order: Vec<usize> = (0..count).collect();
    let mut state = seed.wrapping_mul(0x9e37_79b9).max(1);
    for index in (1..count).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        order.swap(index, state % (index + 1));
    }
    Drawn {
        points: body.points.clone(),
        indices: order
            .into_iter()
            .enumerate()
            .flat_map(|(at, triangle)| {
                [0, 1, 2].map(|corner| body.indices[3 * triangle + (corner + at + seed) % 3])
            })
            .collect(),
        map: Box::new(|p| p),
    }
}

/// Places in an order of their own, along the drawing.
fn sorted(mut ends: Vec<[[f64; 3]; 2]>, place: (f64, [f64; 3])) -> Vec<[[f64; 3]; 2]> {
    let order = |a: &[f64; 3], b: &[f64; 3]| {
        [0, 1, 2]
            .into_iter()
            .map(|axis| (a[axis] - b[axis], axis))
            .find(|(off, _)| off.abs() > 1.0e-6)
            .map_or(std::cmp::Ordering::Equal, |(off, _)| off.total_cmp(&0.0))
    };
    for pair in &mut ends {
        *pair = pair.map(|end| drawn(end, place));
        pair.sort_by(order);
    }
    ends.sort_by(|a, b| order(&a[0], &b[0]).then(order(&a[1], &b[1])));
    ends
}

fn alike(found: &[[[f64; 3]; 2]], expected: &[[[f64; 3]; 2]]) {
    assert_eq!(found.len(), expected.len(), "{found:?}\n{expected:?}");
    for (one, other) in found.iter().flatten().zip(expected.iter().flatten()) {
        for axis in 0..3 {
            assert!(
                (one[axis] - other[axis]).abs() < 1.0e-6,
                "{found:?}\n{expected:?}"
            );
        }
    }
}

/// Where the runs of a barrier begin and end, in plan.
fn run_ends(barrier: &Drawn, ground: &Drawn, place: (f64, [f64; 3])) -> Vec<[[f64; 3]; 2]> {
    let runs = openings(barrier, ground, place, (0.0, 0.9));
    let ends = runs
        .iter()
        .map(|opening| opening.run.ends.map(|[x, y]| [x, y, place.1[2]]))
        .collect();
    sorted(ends, place)
}

fn foothold_ends(barrier: &Drawn, ground: &Drawn, place: (f64, [f64; 3])) -> Vec<[[f64; 3]; 2]> {
    let held = footholds(barrier, ground, place, (0.0, 0.7), 0.02);
    sorted(held.iter().map(|held| held.ends).collect(), place)
}

#[test]
fn runs_and_footholds_begin_and_end_where_drawn() {
    let mut straight = Drawn::new();
    let end = railing(&mut straight, 12, 0.11, 0.11, 0.08);
    let mut ground = Drawn::new();
    ground.block((-4.0, 5.0), (-4.0, 4.0), (-0.2, 0.0));
    for place in PLACES {
        alike(
            &run_ends(&straight, &ground, place),
            &[[[0.0, 0.0, 0.0], [end, 0.0, 0.0]]],
        );
        // Between the posts and bars, on the bottom rail.
        let expected: Vec<[[f64; 3]; 2]> = (0..12)
            .map(|index| {
                let x = 0.04 + 0.13 * f64::from(index);
                [[x, 0.0, 0.11], [x + 0.11, 0.0, 0.11]]
            })
            .collect();
        alike(&foothold_ends(&straight, &ground, place), &expected);
    }
}

/// #621: a key made of these places lasts only if they do not depend on the
/// order the body's faces are listed in.
#[test]
fn a_body_exported_again_has_its_runs_and_footholds_at_the_same_places() {
    let mut ground = Drawn::new();
    ground.block((-6.0, 6.0), (-6.0, 6.0), (-0.2, 0.0));
    let mut straight = Drawn::new();
    let end = railing(&mut straight, 12, 0.11, 0.11, 0.08);
    straight.rail((0.0, end), (0.05, 0.4), 0.02);
    let mut parapet = Drawn::new();
    parapet.block((0.0, 3.0), (-0.1, 0.1), (0.0, 0.9));
    parapet.leg([2.9, 0.1], FRAC_PI_2);
    parapet.block((0.0, 2.0), (-0.1, 0.1), (0.0, 0.9));
    let mut round = Drawn::new();
    for index in 0..14 {
        round.bar((0.05 + 0.12 * f64::from(index), 0.0), 0.008, (0.1, 1.0));
    }
    round.rail((0.0, 1.7), (0.0, 0.1), 0.02);
    round.rail((-0.2, 1.9), (0.0, 1.0), 0.02);
    for (name, body, ground) in [
        ("straight", straight, &ground),
        ("right angle", cornered(FRAC_PI_2), &ground),
        ("angle", cornered(1.1), &ground),
        ("parapet", parapet, &ground),
        ("round bars", round, &ground),
        ("rising", rising(0.11, 0.05), &stair()),
    ] {
        for place in [PLACES[1], PLACES[5]] {
            let runs = run_ends(&body, ground, place);
            let held = foothold_ends(&body, ground, place);
            for seed in 1..3 {
                println!("{name} at {place:?}, export {seed}");
                let again = exported_again(&body, seed);
                alike(&run_ends(&again, ground, place), &runs);
                alike(&foothold_ends(&again, ground, place), &held);
            }
        }
    }
}
