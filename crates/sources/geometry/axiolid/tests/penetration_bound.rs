//! How deep two bodies reach into one another is bounded from above, against
//! the limit a request states (#572).
#![allow(missing_docs)]

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidProximityService};
use axioval_engine::{ProximityEvidence, ProximityRequest, ProximityService};
use axioval_ir::{ObjectId, SourceId};

const LIMIT: f64 = 0.01;

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "model").unwrap(), local).unwrap()
}

/// A box turned about z, then about its own x, and moved.
#[derive(Clone, Copy)]
struct Block {
    size: [f64; 3],
    turn: [f64; 2],
    at: [f64; 3],
}

impl Block {
    fn at(size: [f64; 3], at: [f64; 3]) -> Self {
        let turn = [0.0; 2];
        Self { size, turn, at }
    }

    /// Its axes, and its middle.
    fn frame(&self) -> ([Point3; 3], Point3) {
        let ((sz, cz), (sx, cx)) = (self.turn[0].sin_cos(), self.turn[1].sin_cos());
        let x = Point3::new(cz, sz, 0.0);
        let y = Point3::new(-sz * cx, cz * cx, sx);
        ([x, y, x.cross(y)], Point3::from(self.at))
    }

    /// Its half-spaces, `normal · x <= offset`.
    fn planes(&self) -> Vec<(Point3, f64)> {
        let (axes, middle) = self.frame();
        (0..6)
            .map(|index| {
                let normal = axes[index / 2] * if index % 2 == 0 { 1.0 } else { -1.0 };
                (normal, normal.dot(middle) + self.size[index / 2] / 2.0)
            })
            .collect()
    }
}

fn mesh(blocks: &[Block]) -> TriMesh {
    let (mut positions, mut indices) = (Vec::new(), Vec::new());
    for block in blocks {
        let (axes, middle) = block.frame();
        let first = u32::try_from(positions.len()).unwrap();
        for corner in 0..8 {
            let side = |axis: usize| {
                axes[axis] * (block.size[axis] * if corner >> axis & 1 == 1 { 0.5 } else { -0.5 })
            };
            positions.push(middle + side(0) + side(1) + side(2));
        }
        for face in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            for triangle in [[0, 1, 2], [0, 2, 3]] {
                indices.extend(triangle.map(|at| first + face[at]));
            }
        }
    }
    TriMesh::new(positions, indices)
}

fn measured(a: TriMesh, b: TriMesh, limit: f64) -> ProximityEvidence {
    let geometry = AxiolidGeometry::new()
        .with_mesh(id("a"), a)
        .with_mesh(id("b"), b);
    let request = ProximityRequest::try_new(id("a"), id("b"))
        .unwrap()
        .with_penetration_limit(limit);
    AxiolidProximityService::new(geometry)
        .measure_proximity(&request)
        .unwrap()
}

/// The ends the pair is known to reach into one another by.
fn depth(a: &[Block], b: &[Block]) -> (f64, f64) {
    let measured = measured(mesh(a), mesh(b), LIMIT);
    (
        measured.penetration_metres().unwrap(),
        measured.penetration_upper_metres().unwrap(),
    )
}

/// A plate no thicker than the limit stands through a wall: the region they
/// share is as thin as the plate and lies deep in the wall.
#[test]
fn a_thin_plate_through_a_wall_is_deep_in_it() {
    let wall = Block::at([4.0, 0.2, 3.0], [0.0; 3]);
    let plate = Block::at([0.008, 1.0, 1.0], [0.3, 0.0, 0.2]);
    for (a, b) in [(wall, plate), (plate, wall)] {
        let (lower, upper) = depth(&[a], &[b]);
        assert!(lower > 0.09 && upper >= 0.1, "{lower} {upper}");
    }
}

/// Bodies meeting end to end overlap as deep as the overlap is thick, up to the
/// limit itself, however wide it is.
#[test]
fn an_end_to_end_overlap_is_as_deep_as_it_is_thick() {
    for overlap in [0.0, 1e-6, 0.004, LIMIT] {
        let wall = Block::at([4.0, 0.2, 3.0], [0.0; 3]);
        let next = Block::at([3.0, 0.24, 2.9], [3.5 - overlap, 0.01, 0.0]);
        let (lower, upper) = depth(&[wall], &[next]);
        assert!((lower - overlap).abs() < 1e-9, "{overlap}: {lower}");
        assert!(upper >= lower && upper <= LIMIT, "{overlap}: {upper}");
    }
    let next = Block::at([3.0, 0.24, 2.9], [3.5 - 0.0101, 0.01, 0.0]);
    let (lower, _) = depth(&[Block::at([4.0, 0.2, 3.0], [0.0; 3])], &[next]);
    assert!(lower > LIMIT, "{lower}");
}

/// A plate with a square hole of half width `half` through it, of four blocks
/// joined at the corners, as one item has them.
fn plate_with_a_hole(half: f64) -> TriMesh {
    // One closed surface: the ring's outline swept, inside and out.
    let ring =
        |r: f64, z: f64| [(-r, -r), (r, -r), (r, r), (-r, r)].map(|(x, y)| Point3::new(x, y, z));
    let positions = [
        ring(1.0, -0.1),
        ring(1.0, 0.1),
        ring(half, -0.1),
        ring(half, 0.1),
    ]
    .concat();
    let mut indices = Vec::new();
    for side in 0..4_u32 {
        let next = (side + 1) % 4;
        let at = |ring: u32, corner: u32| 4 * ring + corner;
        for quad in [
            [at(0, side), at(0, next), at(1, next), at(1, side)],
            [at(2, next), at(2, side), at(3, side), at(3, next)],
            [at(1, side), at(1, next), at(3, next), at(3, side)],
            [at(0, next), at(0, side), at(2, side), at(2, next)],
        ] {
            indices.extend([quad[0], quad[1], quad[2], quad[0], quad[2], quad[3]]);
        }
    }
    TriMesh::new(positions, indices)
}

/// A peg in a hole: its ranges lie wholly in the plate's, and it shares
/// nothing with play, as much as it is too wide otherwise.
#[test]
fn a_peg_is_as_deep_in_its_hole_as_it_is_too_wide() {
    let peg = |width: f64| mesh(&[Block::at([width, width, 1.0], [0.0; 3])]);
    for (width, deep) in [
        (0.196, 0.0),
        (0.2, 0.0),
        (0.206, 0.003),
        (0.22, 0.01),
        (0.23, 0.015),
    ] {
        let measured = measured(peg(width), plate_with_a_hole(0.1), LIMIT);
        let lower = measured.penetration_metres().unwrap();
        let upper = measured.penetration_upper_metres().unwrap();
        // At its corners it reaches into the plate farther than at its sides.
        let most = deep * std::f64::consts::SQRT_2;
        assert!(
            lower <= most + 1e-9 && upper >= most.min(LIMIT) - 1e-9,
            "{width}: {lower} {upper}"
        );
        if most <= LIMIT {
            assert!(upper <= LIMIT + 1e-9, "{width}: {lower} {upper}");
        } else {
            assert!(upper > LIMIT, "{width}: {lower} {upper}");
        }
    }
}

/// Two combs, the teeth of each between the other's: their ranges overlap by
/// the teeth's length. Clear teeth share nothing; teeth too wide reach into
/// one another by as much, one of them by more than the limit alone.
#[test]
fn combs_are_bounded_by_their_teeth_not_by_their_ranges() {
    let comb = |shift: f64, up: f64, wide: f64| -> Vec<Block> {
        let back = Block::at([2.0, 0.1, 0.2], [0.0, 0.0, up * 0.6]);
        (0..5)
            .map(|tooth| {
                let x = -0.8 + 0.4 * f64::from(tooth) + shift;
                Block::at([wide, 0.1, 1.0], [x, 0.0, 0.0])
            })
            .chain([back])
            .collect()
    };
    for deep in [-0.01, 0.0, 0.006, LIMIT, 0.02] {
        let wide = 0.2 + deep;
        let deep = deep.max(0.0);
        // The lower comb's teeth end below the upper's back, and the other way.
        let (lower, upper) = depth(&comb(0.0, -1.0, 0.2), &comb(0.2, 1.0, 2.0 * wide - 0.2));
        assert!(
            lower <= deep + 1e-9 && upper >= deep.min(LIMIT) - 1e-9,
            "{wide}: {lower} {upper}"
        );
        assert_eq!(
            upper <= LIMIT + 1e-9,
            deep <= LIMIT,
            "{wide}: {lower} {upper}"
        );
    }
}

/// Two walls of five layers meet at a corner, each layer running up to its
/// fellow's in steps: they touch along the whole stair of faces and share
/// nothing, however the joints are rounded. Pushed into one another they are as
/// deep as they were pushed.
#[test]
fn layers_meeting_in_steps_at_a_corner_only_touch() {
    let edges = [0.0, 0.0125, 0.025, 0.175, 0.1875, 0.2];
    let joint = |origin: [f64; 3], push: f64| {
        let block = |from: [f64; 2], to: [f64; 2]| Block {
            size: [to[0] - from[0], to[1] - from[1], 2.925],
            turn: [0.0; 2],
            at: [
                origin[0] + f64::midpoint(from[0], to[0]),
                origin[1] + f64::midpoint(from[1], to[1]),
                origin[2],
            ],
        };
        // One runs along x to the corner, the other along y away from it.
        let along: Vec<Block> = (0..5)
            .map(|at| block([-1.5, edges[at]], [edges[5 - at] + push, edges[at + 1]]))
            .collect();
        let away: Vec<Block> = (0..5)
            .map(|at| block([edges[at], edges[5 - at]], [edges[at + 1], 1.4]))
            .collect();
        (along, away)
    };
    for origin in [
        [0.0; 3],
        [6.7551, 2.6496, 1.2875],
        [811.13, -1433.91, 97.45],
    ] {
        for push in [0.0, 0.004, 0.03] {
            let (along, away) = joint(origin, push);
            for (a, b) in [(&along, &away), (&away, &along)] {
                let (lower, upper) = depth(a, b);
                assert!(lower <= push + 2e-9, "{origin:?} {push}: {lower} {upper}");
                if push <= LIMIT {
                    assert!(upper <= LIMIT + 1e-9, "{origin:?} {push}: {lower} {upper}");
                }
            }
        }
    }
}

/// A pipe's end in a wall of layers 6 mm thick is never far from a face between
/// two of them, and as deep in the wall as it reaches: the faces between are no
/// surface of the wall.
#[test]
fn layers_do_not_hide_how_deep_a_body_reaches() {
    let layers: Vec<Block> = (0..20)
        .map(|at| Block::at([2.0, 0.006, 2.0], [0.0, 0.003 + 0.006 * f64::from(at), 0.0]))
        .collect();
    for (reach, deep) in [
        (0.0, false),
        (0.005, false),
        (LIMIT, false),
        (0.012, true),
        (0.04, true),
    ] {
        let pipe = Block::at([0.1, 1.0, 0.1], [0.013, -0.5 + reach, 0.007]);
        let (lower, upper) = depth(&layers, &[pipe]);
        assert!(
            lower <= reach + 1e-9 && reach <= upper + 1e-9,
            "{reach}: {lower} {upper}"
        );
        assert_eq!(lower > LIMIT + 1e-9, deep, "{reach}: {lower} {upper}");
        assert_eq!(upper <= LIMIT + 1e-9, !deep, "{reach}: {lower} {upper}");
    }
}

/// How deep a point both convex blocks share lies in `into`: the greatest
/// `t` for which `into`'s planes moved in by `t` still leave a shared point,
/// told by the vertices three of the planes make.
fn true_depth(body: &Block, into: &Block) -> f64 {
    let shared = |t: f64| {
        let mut planes = body.planes();
        planes.extend(
            into.planes()
                .into_iter()
                .map(|(normal, offset)| (normal, offset - t)),
        );
        (0..12).any(|i| {
            (i + 1..12).any(|j| {
                (j + 1..12).any(|k| {
                    let (a, b, c) = (planes[i], planes[j], planes[k]);
                    let det = a.0.dot(b.0.cross(c.0));
                    if det.abs() < 1e-9 {
                        return false;
                    }
                    let at =
                        (b.0.cross(c.0) * a.1 + c.0.cross(a.0) * b.1 + a.0.cross(b.0) * c.1) / det;
                    planes
                        .iter()
                        .all(|(normal, offset)| normal.dot(at) <= offset + 1e-12)
                })
            })
        })
    };
    if !shared(0.0) {
        return 0.0;
    }
    let (mut low, mut high) = (0.0, 10.0);
    for _ in 0..50 {
        let middle = f64::midpoint(low, high);
        if shared(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

struct Random(u64);

impl Random {
    fn next(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        #[allow(clippy::cast_precision_loss)]
        let share = (self.0 >> 11) as f64 / (1_u64 << 53) as f64;
        low + share * (high - low)
    }
}

/// Blocks turned and moved to reach into one another by about the limit: the
/// ends hold the true depth, and hardly a pair is left between them.
#[test]
fn a_sweep_of_turned_blocks_holds_the_true_depth() {
    let mut random = Random(572);
    let (mut within, mut beyond, mut open, mut found) = (0, 0, 0, 0);
    let rounds = if cfg!(debug_assertions) {
        3_000
    } else {
        60_000
    };
    for round in 0..rounds {
        let mut block = |square: bool| Block {
            size: [0, 1, 2].map(|_| 10_f64.powf(random.next(-1.7, 0.3))),
            turn: if square {
                [0.0; 2]
            } else {
                [random.next(0.0, 3.0), random.next(0.0, 3.0)]
            },
            at: [0.0; 3],
        };
        let square = round % 4 == 0;
        let (a, mut b) = (block(square), block(square));
        // Move the second along a direction until it reaches in by a depth
        // drawn about the limit.
        let direction = Point3::new(
            random.next(-1.0, 1.0),
            random.next(-1.0, 1.0),
            random.next(-1.0, 1.0),
        )
        .normalize();
        let wanted = random.next(0.0, 2.5 * LIMIT);
        let (mut near, mut far) = (0.0, 6.0);
        for _ in 0..24 {
            let middle = f64::midpoint(near, far);
            b.at = (direction * middle).to_array();
            if true_depth(&a, &b).max(true_depth(&b, &a)) > wanted {
                near = middle;
            } else {
                far = middle;
            }
        }
        b.at = (direction * near).to_array();
        let truth = true_depth(&a, &b).max(true_depth(&b, &a));
        let (lower, upper) = depth(&[a], &[b]);
        assert!(
            lower <= truth + 1e-9 && truth <= upper + 2e-9,
            "round {round}: {lower} {truth} {upper}"
        );
        if upper <= LIMIT + 1e-9 {
            within += 1;
        } else if lower > LIMIT {
            beyond += 1;
            // What the points tried alone would have passed.
            let geometry = AxiolidGeometry::new()
                .with_mesh(id("a"), mesh(&[a]))
                .with_mesh(id("b"), mesh(&[b]));
            let plain = AxiolidProximityService::new(geometry)
                .measure_proximity(&ProximityRequest::try_new(id("a"), id("b")).unwrap())
                .unwrap();
            found += u32::from(plain.penetration_metres().unwrap() <= LIMIT);
            // Whoever finds it says where: the two points lie as far apart as
            // the pair is deep.
            let measured = measured(mesh(&[a]), mesh(&[b]), LIMIT);
            let witness = measured.evidence().witness.as_ref();
            let witness = witness.unwrap_or_else(|| panic!("round {round}: no witness"));
            let [from, to] =
                [witness.point_a(), witness.point_b()].map(|point| Point3::from(point.metres()));
            assert!((from.distance(to) - lower).abs() < 1e-9, "round {round}");
        } else {
            open += 1;
        }
    }
    println!(
        "{within} within, {beyond} beyond ({found} of them missed by the points), {open} open"
    );
    assert!(within > rounds / 5 && beyond > rounds / 5 && found > 0);
    assert!(open <= rounds / 100, "{open} open");
}

/// `block` cut into touching items: in two along an axis, each half again, so
/// that joints run through, end at one another or share corners only.
fn cut_up(block: Block, times: usize, random: &mut Random) -> Vec<Block> {
    let mut items = vec![block];
    for _ in 0..times {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let mut pick = |most: usize| {
            #[allow(clippy::cast_precision_loss)]
            let at = random.next(0.0, most as f64);
            (at as usize).min(most - 1)
        };
        let item = items.swap_remove(pick(items.len()));
        let axis = pick(3);
        let share = random.next(0.1, 0.9);
        let (frame, middle) = item.frame();
        for (from, to) in [(0.0, share), (share, 1.0)] {
            let mut part = item;
            part.size[axis] = item.size[axis] * (to - from);
            let shift = item.size[axis] * (f64::midpoint(from, to) - 0.5);
            part.at = (middle + frame[axis] * shift).to_array();
            items.push(part);
        }
    }
    items
}

/// A block cut into items is as deep as the whole one: a joint between two of
/// them is no surface, and never bounds what lies behind it.
#[test]
fn a_sweep_of_blocks_cut_into_items_holds_the_depth_of_the_whole() {
    let mut random = Random(5_721);
    let (mut within, mut beyond, mut open) = (0, 0, 0);
    let rounds = if cfg!(debug_assertions) { 600 } else { 20_000 };
    for round in 0..rounds {
        let square = round % 2 == 0;
        let turn = if square {
            [0.0; 2]
        } else {
            [random.next(0.0, 3.0), random.next(0.0, 3.0)]
        };
        let size = |random: &mut Random, least: f64| {
            [0, 1, 2].map(|_| 10_f64.powf(random.next(least, 0.3)))
        };
        let wall = Block {
            size: size(&mut random, -1.0),
            turn,
            at: [0.0; 3],
        };
        let mut body = Block {
            size: size(&mut random, -1.7),
            turn: if round % 3 == 0 {
                turn
            } else {
                [random.next(0.0, 3.0), 0.0]
            },
            at: [0.0; 3],
        };
        let direction = Point3::new(
            random.next(-1.0, 1.0),
            random.next(-1.0, 1.0),
            random.next(-1.0, 1.0),
        )
        .normalize();
        let wanted = random.next(0.0, 2.5 * LIMIT);
        let truth = |body: &Block| true_depth(body, &wall).max(true_depth(&wall, body));
        let (mut near, mut far) = (0.0, 6.0);
        for _ in 0..24 {
            let middle = f64::midpoint(near, far);
            body.at = (direction * middle).to_array();
            if truth(&body) > wanted {
                near = middle;
            } else {
                far = middle;
            }
        }
        body.at = (direction * near).to_array();
        let truth = truth(&body);
        let times = 1 + round % 12;
        let items = cut_up(wall, times, &mut random);
        let (lower, upper) = depth(&items, &[body]);
        assert!(
            lower <= truth + 3e-6 && truth <= upper + 3e-9,
            "round {round}, {times} cuts: {lower} {truth} {upper}"
        );
        if upper <= LIMIT + 1e-9 {
            within += 1;
        } else if lower > LIMIT {
            beyond += 1;
        } else {
            open += 1;
        }
    }
    println!("{within} within, {beyond} beyond, {open} open");
    assert!(within > rounds / 6 && beyond > rounds / 6);
    assert!(open <= rounds / 20, "{open} open");
}
