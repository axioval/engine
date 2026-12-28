//! Where a handrail ends and what each end meets (#626), on the rail's own
//! body, however it is made of solids and however the model is turned.

use axiolid_core::Point3;
use axiolid_mesh::TriMesh;
use axioval_axiolid::{AxiolidGeometry, AxiolidWalkingSurfaceService};
use axioval_engine::{
    RailEnd, RailEndsRequest, RailGap, RailTarget, RailTargets, WalkingSurfaceError,
    WalkingSurfaceService,
};
use axioval_ir::{ObjectId, SourceId};

const TURNS: [f64; 5] = [0.0, 0.3, 1.0, 2.2, std::f64::consts::FRAC_PI_2];

fn id(local: &str) -> ObjectId {
    ObjectId::new(SourceId::new("cad", "model").unwrap(), local).unwrap()
}

/// Solids, before the model is turned about the origin and moved.
#[derive(Clone, Default)]
struct Solids {
    points: Vec<[f64; 3]>,
    faces: Vec<usize>,
}

impl Solids {
    /// A prism of the rectangle `size` about the line from `from` to `to`,
    /// which is not upright unless `upright` says which way its width lies.
    fn bar(mut self, from: [f64; 3], to: [f64; 3], size: [f64; 2]) -> Self {
        let along = [0, 1, 2].map(|axis| to[axis] - from[axis]);
        let plan = along[0].hypot(along[1]);
        let long = plan.hypot(along[2]);
        let across = if plan > 1e-9 {
            [-along[1] / plan, along[0] / plan, 0.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let unit = along.map(|value| value / long);
        let over = [
            unit[1] * across[2] - unit[2] * across[1],
            unit[2] * across[0] - unit[0] * across[2],
            unit[0] * across[1] - unit[1] * across[0],
        ];
        let ring = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
        let corner = |at: [f64; 3], [u, v]: [f64; 2]| {
            [0, 1, 2].map(|axis| at[axis] + across[axis] * u * size[0] + over[axis] * v * size[1])
        };
        let first = self.points.len();
        self.points.extend(ring.map(|at| corner(from, at)));
        self.points.extend(ring.map(|at| corner(to, at)));
        for face in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ] {
            for corner in [0, 1, 2, 0, 2, 3] {
                self.faces.push(first + face[corner]);
            }
        }
        self
    }

    /// A round bar of 24 sides with a domed end at `to`.
    fn round(mut self, from: [f64; 3], to: [f64; 3], radius: f64) -> Self {
        const SIDES: usize = 24;
        let first = self.points.len();
        let long = to[0] - from[0];
        assert!(near([from[0], to[1], to[2]], from, 0.0));
        let rings = [(0.0, 1.0), (long - radius, 1.0)]
            .into_iter()
            .chain((1..6).map(|step| {
                let angle = f64::from(step) * std::f64::consts::FRAC_PI_2 / 6.0;
                (long - radius + radius * angle.sin(), angle.cos())
            }))
            .collect::<Vec<_>>();
        for (along, share) in &rings {
            for side in 0..SIDES {
                #[allow(clippy::cast_precision_loss)]
                let angle = side as f64 * std::f64::consts::TAU / SIDES as f64;
                self.points.push([
                    from[0] + along,
                    from[1] + radius * share * angle.cos(),
                    from[2] + radius * share * angle.sin(),
                ]);
            }
        }
        for ring in 1..rings.len() {
            for side in 0..SIDES {
                let next = (side + 1) % SIDES;
                let (a, b) = (first + (ring - 1) * SIDES, first + ring * SIDES);
                self.faces
                    .extend([a + side, a + next, b + next, a + side, b + next, b + side]);
            }
        }
        let start = self.points.len();
        self.points.extend([from, to]);
        let last = first + (rings.len() - 1) * SIDES;
        for side in 0..SIDES {
            let next = (side + 1) % SIDES;
            self.faces.extend([
                start,
                first + next,
                first + side,
                start + 1,
                last + side,
                last + next,
            ]);
        }
        self
    }

    fn boxed(self, min: [f64; 3], max: [f64; 3]) -> Self {
        let y = f64::midpoint(min[1], max[1]);
        let z = f64::midpoint(min[2], max[2]);
        self.bar(
            [min[0], y, z],
            [max[0], y, z],
            [max[1] - min[1], max[2] - min[2]],
        )
    }

    fn mesh(&self, turn: f64) -> TriMesh {
        TriMesh::new(
            self.points
                .iter()
                .map(|point| {
                    let [x, y, z] = moved(*point, turn);
                    Point3::new(x, y, z)
                })
                .collect(),
            self.faces
                .iter()
                .map(|&index| u32::try_from(index).unwrap())
                .collect(),
        )
    }
}

fn turned([x, y, z]: [f64; 3], turn: f64) -> [f64; 3] {
    let (sin, cos) = turn.sin_cos();
    [x * cos - y * sin, x * sin + y * cos, z]
}

/// Turned about the origin and, once turned, moved.
fn moved(point: [f64; 3], turn: f64) -> [f64; 3] {
    let [x, y, z] = turned(point, turn);
    if turn == 0.0 {
        [x, y, z]
    } else {
        [x + 13.7, y - 4.1, z + 2.3]
    }
}

fn near(a: [f64; 3], b: [f64; 3], within: f64) -> bool {
    (0..3).all(|axis| (a[axis] - b[axis]).abs() <= within)
}

type Named<'a> = (&'a str, Solids);

/// The ends of `rail` among `walls`, `floors`, `posts` and `pieces`.
fn ends_of(
    rail: &Solids,
    [walls, floors, posts, pieces]: [&[Named<'_>]; 4],
    turn: f64,
) -> Vec<RailEnd> {
    let mut geometry = AxiolidGeometry::new().with_mesh(id("rail"), rail.mesh(turn));
    for (name, solids) in walls.iter().chain(floors).chain(posts).chain(pieces) {
        geometry = geometry.with_mesh(id(name), solids.mesh(turn));
    }
    let ids = |named: &[Named<'_>]| named.iter().map(|(name, _)| id(name)).collect::<Vec<_>>();
    let mut request = request().with_pieces(ids(pieces));
    for (target, named) in [
        (RailTarget::Wall, walls),
        (RailTarget::Floor, floors),
        (RailTarget::Post, posts),
    ] {
        request = request.with_targets(target, RailTargets::new(ids(named), []));
    }
    AxiolidWalkingSurfaceService::new(geometry)
        .measure_rail_ends(&request)
        .unwrap()
        .ends()
        .to_vec()
}

fn request() -> RailEndsRequest {
    RailEndsRequest::try_new(id("rail"), 0.08, 0.02, 1.0).unwrap()
}

/// The end at `at`, which points along `direction`.
fn end_at(ends: &[RailEnd], at: [f64; 3], direction: [f64; 3], turn: f64) -> RailEnd {
    let end = ends
        .iter()
        .find(|end| near(end.position, moved(at, turn), 1e-6))
        .unwrap_or_else(|| panic!("no end at {at:?} turned {turn}: {ends:#?}"));
    let (pointing, off) = end.direction.unwrap();
    assert!(
        near(pointing, turned(direction, turn), 1e-6) && off < 1e-6,
        "{end:?}"
    );
    assert!(end.doubt.is_none(), "{end:?}");
    assert!(end.exact, "{end:?}");
    end.clone()
}

/// Asserts `gap` is `metres` to `object`, a `target`.
fn is(gap: &RailGap, metres: f64, target: RailTarget, object: &str) {
    let RailGap::Within {
        metres: [low, high],
        meets,
        sure,
    } = gap
    else {
        panic!("{gap:?}");
    };
    assert!(*low <= metres + 1e-6 && metres - 1e-6 <= *high, "{gap:?}");
    assert!(high - low < 1e-5 && *sure, "{gap:?}");
    assert_eq!(meets[0], (Some(target), id(object)));
}

const TUBE: [f64; 2] = [0.04, 0.04];

fn floor() -> Solids {
    Solids::default().boxed([-2.0, -2.0, -0.2], [6.0, 0.3, 0.0])
}

fn wall() -> Solids {
    Solids::default().boxed([-2.0, 0.1, 0.0], [6.0, 0.3, 3.0])
}

/// A rail 4 m long in front of the wall, returned to it at its left end and
/// ending in the air at its right.
fn returned() -> Solids {
    Solids::default()
        .bar([0.0, 0.0, 0.9], [4.0, 0.0, 0.9], TUBE)
        .bar([0.02, 0.0, 0.9], [0.02, 0.1, 0.9], TUBE)
}

#[test]
fn an_end_returned_to_the_wall_meets_it_and_one_in_the_air_nothing() {
    for turn in TURNS {
        let ends = ends_of(
            &returned(),
            [&[("wall", wall())], &[("floor", floor())], &[], &[]],
            turn,
        );
        assert_eq!(ends.len(), 2, "{ends:#?}");
        let end = end_at(&ends, [0.02, 0.1, 0.9], [0.0, 1.0, 0.0], turn);
        is(&end.ahead, 0.0, RailTarget::Wall, "wall");
        is(&end.nearest, 0.0, RailTarget::Wall, "wall");
        is(&end.targets[0], 0.0, RailTarget::Wall, "wall");
        is(&end.targets[1], 0.88, RailTarget::Floor, "floor");
        assert_eq!(end.targets[2], RailGap::Nothing);
        // The wall runs on beside the other end, but nothing is before it.
        let end = end_at(&ends, [4.0, 0.0, 0.9], [1.0, 0.0, 0.0], turn);
        assert_eq!(end.ahead, RailGap::Nothing);
        is(&end.nearest, 0.08, RailTarget::Wall, "wall");
        assert_eq!(end.lower, Some(false));
    }
}

#[test]
fn an_end_led_down_meets_the_floor() {
    let rail = Solids::default()
        .bar([0.0, -1.0, 0.9], [4.0, -1.0, 0.9], TUBE)
        .bar([3.98, -1.0, 0.92], [3.98, -1.0, 0.0], TUBE);
    // One that stops short of the floor hangs over it.
    let hanging = Solids::default()
        .bar([0.0, -1.0, 0.9], [4.0, -1.0, 0.9], TUBE)
        .bar([3.98, -1.0, 0.92], [3.98, -1.0, 0.5], TUBE);
    for turn in TURNS {
        for (rail, height) in [(&rail, 0.0), (&hanging, 0.5)] {
            let ends = ends_of(rail, [&[], &[("floor", floor())], &[], &[]], turn);
            assert_eq!(ends.len(), 2, "{ends:#?}");
            let end = end_at(&ends, [3.98, -1.0, height], [0.0, 0.0, -1.0], turn);
            is(&end.ahead, height, RailTarget::Floor, "floor");
            is(&end.nearest, height, RailTarget::Floor, "floor");
            let end = end_at(&ends, [0.0, -1.0, 0.9], [-1.0, 0.0, 0.0], turn);
            assert_eq!(end.ahead, RailGap::Nothing);
            is(&end.nearest, 0.88, RailTarget::Floor, "floor");
        }
    }
}

#[test]
fn an_end_at_a_post_of_its_own_object_meets_it() {
    let rail = Solids::default().bar([0.0, -1.0, 0.9], [4.0, -1.0, 0.9], TUBE);
    let post = |x: f64| Solids::default().bar([x, -1.0, 0.0], [x, -1.0, 1.0], [0.1, 0.1]);
    for turn in TURNS {
        let ends = ends_of(
            &rail,
            [
                &[],
                &[],
                &[("left", post(-0.05)), ("right", post(4.35))],
                &[],
            ],
            turn,
        );
        assert_eq!(ends.len(), 2, "{ends:#?}");
        let end = end_at(&ends, [0.0, -1.0, 0.9], [-1.0, 0.0, 0.0], turn);
        is(&end.ahead, 0.0, RailTarget::Post, "left");
        is(&end.targets[2], 0.0, RailTarget::Post, "left");
        let end = end_at(&ends, [4.0, -1.0, 0.9], [1.0, 0.0, 0.0], turn);
        is(&end.ahead, 0.3, RailTarget::Post, "right");
        is(&end.nearest, 0.3, RailTarget::Post, "right");
    }
}

/// A rail of one object with its posts, running on 0.3 m past the last; its
/// left end stands on its post.
#[test]
fn a_rail_and_its_posts_in_one_body_end_past_the_last_post() {
    let mut rail = Solids::default().bar([0.0, -1.0, 0.9], [4.0, -1.0, 0.9], TUBE);
    for x in [0.02, 1.9, 3.7] {
        rail = rail.bar([x, -1.0, 0.0], [x, -1.0, 0.9], TUBE);
    }
    // Infill hanging between the rail and a lower one.
    rail = rail.bar([0.02, -1.0, 0.1], [3.7, -1.0, 0.1], [0.02, 0.02]);
    for x in [0.5, 1.0, 2.5, 3.0] {
        rail = rail.bar([x, -1.0, 0.1], [x, -1.0, 0.9], [0.02, 0.02]);
    }
    for turn in TURNS {
        let ends = ends_of(&rail, [&[], &[("floor", floor())], &[], &[]], turn);
        assert_eq!(ends.len(), 2, "{ends:#?}");
        let end = end_at(&ends, [4.0, -1.0, 0.9], [1.0, 0.0, 0.0], turn);
        assert_eq!(end.ahead, RailGap::Nothing);
        is(&end.targets[2], 0.28, RailTarget::Post, "rail");
        let end = end_at(&ends, [0.02, -1.0, 0.0], [0.0, 0.0, -1.0], turn);
        is(&end.ahead, 0.0, RailTarget::Floor, "floor");
    }
}

/// What stands or hangs just behind an end hides it as little as a gap no
/// wider than a joint does, and a foot is found under a low rail.
#[test]
fn an_end_is_found_beside_what_branches_off_near_it() {
    let mut rail = Solids::default()
        .bar([0.0, -1.0, 0.9], [4.0, -1.0, 0.9], TUBE)
        .bar([0.0, -1.0, 0.08], [4.0, -1.0, 0.08], TUBE);
    for x in [0.1, 3.9] {
        rail = rail.bar([x, -1.0, 0.0], [x, -1.0, 0.9], TUBE);
    }
    for turn in TURNS {
        let ends = ends_of(&rail, [&[], &[("floor", floor())], &[], &[]], turn);
        assert_eq!(ends.len(), 4, "{ends:#?}");
        for (x, out) in [(0.0, -1.0), (4.0, 1.0)] {
            for (z, lower) in [(0.9, false), (0.08, true)] {
                let end = end_at(&ends, [x, -1.0, z], [out, 0.0, 0.0], turn);
                assert_eq!(end.lower, Some(lower));
                assert_eq!(end.ahead, RailGap::Nothing);
                is(&end.targets[2], 0.08, RailTarget::Post, "rail");
            }
        }
    }
}

/// One closed surface about an L of a rail and its return, not two solids
/// run into one another.
#[test]
fn a_rail_fused_into_one_surface_ends_as_one_of_two_solids() {
    let ring = [
        [0.0, 0.1],
        [0.0, -0.02],
        [4.0, -0.02],
        [4.0, 0.02],
        [0.04, 0.02],
        [0.04, 0.1],
    ];
    let mut rail = Solids::default();
    for z in [0.88, 0.92] {
        rail.points.extend(ring.map(|[x, y]| [x, y, z]));
    }
    for [a, b, c] in [[0, 1, 4], [0, 4, 5], [1, 2, 3], [1, 3, 4]] {
        rail.faces.extend([a, c, b, a + 6, b + 6, c + 6]);
    }
    for a in 0..6 {
        let b = (a + 1) % 6;
        rail.faces.extend([a, b, b + 6, a, b + 6, a + 6]);
    }
    for turn in TURNS {
        let ends = ends_of(&rail, [&[("wall", wall())], &[], &[], &[]], turn);
        assert_eq!(ends.len(), 2, "{ends:#?}");
        let end = end_at(&ends, [0.02, 0.1, 0.9], [0.0, 1.0, 0.0], turn);
        is(&end.ahead, 0.0, RailTarget::Wall, "wall");
        end_at(&ends, [4.0, 0.0, 0.9], [1.0, 0.0, 0.0], turn);
    }
}

#[test]
fn a_rail_of_several_pieces_ends_where_no_piece_goes_on() {
    let piece = |from: f64, to: f64| Solids::default().bar([from, 0.0, 0.9], [to, 0.0, 0.9], TUBE);
    for turn in TURNS {
        // Joined, a third piece returning to the wall.
        let last = Solids::default().bar([4.02, -0.02, 0.9], [4.02, 0.1, 0.9], TUBE);
        let pieces = [("next", piece(2.005, 4.0)), ("last", last)];
        let walls = [("wall", wall())];
        let ends = ends_of(&piece(0.0, 2.0), [&walls, &[], &[], &pieces], turn);
        assert_eq!(ends.len(), 1, "{ends:#?}");
        end_at(&ends, [0.0, 0.0, 0.9], [-1.0, 0.0, 0.0], turn);
        // Two pieces of one object are one rail as well.
        let both = piece(0.0, 2.0).bar([2.005, 0.0, 0.9], [4.0, 0.0, 0.9], TUBE);
        assert_eq!(ends_of(&both, [&walls, &[], &[], &[]], turn).len(), 2);
        // Apart, the rail ends, and says how far the next piece is.
        let ends = ends_of(
            &piece(0.0, 2.0),
            [&walls, &[], &[], &[("next", piece(2.1, 4.0))]],
            turn,
        );
        assert_eq!(ends.len(), 2, "{ends:#?}");
        let end = end_at(&ends, [2.0, 0.0, 0.9], [1.0, 0.0, 0.0], turn);
        let RailGap::Within { metres, meets, .. } = &end.piece else {
            panic!("{end:?}");
        };
        assert!((metres[0] - 0.1).abs() < 1e-5 && (metres[1] - 0.1).abs() < 1e-5);
        assert_eq!(meets, &[(None, id("next"))]);
        // The gap is about as wide as a joint: it may end, or not.
        let ends = ends_of(
            &piece(0.0, 2.0),
            [&walls, &[], &[], &[("next", piece(2.026, 4.0))]],
            turn,
        );
        assert!(
            ends.iter()
                .filter(|end| near(end.position, moved([2.0, 0.0, 0.9], turn), 1e-6))
                .all(|end| end.doubt.is_some()),
            "{ends:#?}"
        );
    }
}

#[test]
fn a_bracket_is_no_end_and_a_knee_rail_lies_lower() {
    let mut rail = Solids::default().bar([0.0, -0.2, 0.9], [4.0, -0.2, 0.9], TUBE);
    // A short bracket and one so long that its tip looks like an end.
    rail = rail
        .bar([1.0, -0.2, 0.9], [1.0, -0.1, 0.9], [0.02, 0.02])
        .bar([3.0, -0.2, 0.9], [3.0, 0.1, 0.9], [0.02, 0.02])
        .bar([2.5, -0.2, 0.9], [2.5, 0.0, 0.9], [0.02, 0.02]);
    let knee = rail
        .clone()
        .bar([0.2, -0.2, 0.4], [3.8, -0.2, 0.4], TUBE)
        .bar([2.0, -0.2, 0.0], [2.0, -0.2, 0.9], TUBE);
    for turn in TURNS {
        let walls = [("wall", wall())];
        let ends = ends_of(&rail, [&walls, &[], &[], &[]], turn);
        assert_eq!(ends.len(), 2, "{ends:#?}");
        let ends = ends_of(&knee, [&walls, &[], &[], &[]], turn);
        assert_eq!(ends.len(), 4, "{ends:#?}");
        let end = end_at(&ends, [0.2, -0.2, 0.4], [-1.0, 0.0, 0.0], turn);
        assert_eq!(end.lower, Some(true));
        let end = end_at(&ends, [0.0, -0.2, 0.9], [-1.0, 0.0, 0.0], turn);
        assert_eq!(end.lower, Some(false));
    }
}

/// A rail falling along a stair, its end cut upright.
#[test]
fn a_sloping_rail_points_along_its_slope() {
    let slope = |x: f64| 1.0 + 0.6 * x;
    let mut rail = Solids::default().bar([0.0, 0.0, slope(0.0)], [4.0, 0.0, slope(4.0)], TUBE);
    for point in &mut rail.points {
        // Upright cuts through the ends' centres.
        let end = if point[0] < 2.0 { 0.0 } else { 4.0 };
        point[2] += 0.6 * (end - point[0]);
        point[0] = end;
    }
    let unit = 1.0 / 1.36_f64.sqrt();
    for turn in TURNS {
        let ends = ends_of(&rail, [&[("wall", wall())], &[], &[], &[]], turn);
        assert_eq!(ends.len(), 2, "{ends:#?}");
        end_at(&ends, [0.0, 0.0, 1.0], [-unit, 0.0, -0.6 * unit], turn);
        end_at(&ends, [4.0, 0.0, 3.4], [unit, 0.0, 0.6 * unit], turn);
    }
}

/// A round rail with a domed end, tessellated.
#[test]
fn a_domed_end_is_bounded_not_exact() {
    let rail = Solids::default().round([0.0, -0.5, 0.9], [2.0, -0.5, 0.9], 0.02);
    let across = Solids::default().boxed([2.2, -2.0, 0.0], [2.4, 0.3, 3.0]);
    for turn in TURNS {
        let geometry = AxiolidGeometry::new()
            .with_tessellated_mesh(id("rail"), rail.mesh(turn), 2e-4)
            .with_mesh(id("wall"), across.mesh(turn));
        let answer = AxiolidWalkingSurfaceService::new(geometry)
            .measure_rail_ends(
                &request().with_targets(RailTarget::Wall, RailTargets::new([id("wall")], [])),
            )
            .unwrap();
        assert!(!answer.evidence().exact);
        assert_eq!(answer.ends().len(), 2, "{answer:#?}");
        let tip = moved([2.0, -0.5, 0.9], turn);
        let end = answer
            .ends()
            .iter()
            .find(|end| near(end.position, tip, end.within))
            .unwrap();
        assert!(end.doubt.is_none() && !end.exact);
        for gap in [&end.ahead, &end.nearest] {
            let RailGap::Within { metres, sure, .. } = gap else {
                panic!("{end:?}");
            };
            assert!(
                metres[0] <= 0.2 && 0.2 <= metres[1] && metres[1] < 0.25,
                "{end:?}"
            );
            assert!(sure);
        }
    }
}

/// A domed end just past a post, a baluster or two, or both, may be hidden by
/// them: it is listed as one that may be none, never left out.
#[test]
fn a_domed_end_beside_a_branch_is_listed_as_possible() {
    let rail = || Solids::default().round([1.2, -0.5, 0.9], [2.0, -0.5, 0.9], 0.02);
    let post =
        |rail: Solids, x: f64, size: [f64; 2]| rail.bar([x, -0.5, 0.4], [x, -0.5, 0.9], size);
    let thin = [0.02, 0.02];
    for turn in TURNS {
        let mut railings = Vec::new();
        for off in [0.05, 0.12, 0.2] {
            railings.push((off, post(rail(), 2.0 - off, TUBE)));
            let two = post(rail(), 2.0 - off, TUBE);
            railings.push((off, post(two, 1.9 - off, thin)));
        }
        for (off, railing) in railings {
            let ends = ends_of(&railing, [&[], &[("floor", floor())], &[], &[]], turn);
            let tip = moved([2.0, -0.5, 0.9], turn);
            let end = ends
                .iter()
                .find(|end| near(end.position, tip, end.within))
                .unwrap_or_else(|| {
                    panic!("no end {off} m past the post, turned {turn}: {ends:#?}")
                });
            assert!(end.doubt.is_some() || off > 0.16, "{off}: {end:?}");
            let hidden = |end: &&RailEnd| {
                let doubt = end.doubt.as_deref().unwrap_or_default();
                doubt.starts_with("something branches off")
            };
            assert!(ends.iter().filter(hidden).count() <= 1, "{ends:#?}");
        }
    }
}

/// Corners, bends and posts of ordinary railings hide no end: every end they
/// have is told.
#[test]
fn an_ordinary_railing_has_no_possible_ends() {
    let infill = |mut rail: Solids, slope: f64| {
        for step in 1..8 {
            let x = 0.12 * f64::from(step);
            rail = rail.bar(
                [x, 0.0, 0.1 + slope * x],
                [x, 0.0, 0.9 + slope * x],
                [0.02, 0.02],
            );
        }
        rail
    };
    for slope in [0.0, 0.4, 0.7] {
        let at = |x: f64, z: f64| [x, 0.0, z + slope * x];
        // Both rails end in the middle of the posts, whose heads close them.
        let mut rail = Solids::default().bar(at(0.0, 0.9), at(1.0, 0.9), TUBE).bar(
            at(0.0, 0.1),
            at(1.0, 0.1),
            TUBE,
        );
        for x in [0.0, 1.0] {
            rail = rail.bar([x, 0.0, slope * x - 0.1], at(x, 0.93), [0.05, 0.05]);
        }
        for turn in TURNS {
            let ends = ends_of(&infill(rail.clone(), slope), [&[], &[], &[], &[]], turn);
            assert!(
                ends.iter().all(|end| end.doubt.is_none()),
                "{slope}, {turn}: {ends:#?}"
            );
        }
    }
}

/// A rail led round in an arc, down to the floor or back below itself, with a
/// post, a bracket or a finial beside the bend.
#[test]
fn a_bend_beside_a_branch_is_no_possible_end() {
    // About a quarter or half of a circle of `radius` below the rail's end.
    let bent = |radius: f64, quarters: u32| {
        let at = |step: u32| {
            let angle = f64::from(step) * std::f64::consts::FRAC_PI_2 / 6.0;
            [
                2.0 + radius * angle.sin(),
                0.0,
                0.9 - radius + radius * angle.cos(),
            ]
        };
        let mut rail = Solids::default().bar([1.2, 0.0, 0.9], [2.0, 0.0, 0.9], TUBE);
        for step in 0..6 * quarters {
            rail = rail.bar(at(step), at(step + 1), TUBE);
        }
        let last = at(6 * quarters);
        if quarters == 1 {
            rail.bar(last, [last[0], 0.0, 0.4], TUBE)
        } else {
            rail.bar(last, [1.2, 0.0, last[2]], TUBE)
        }
    };
    let post = |rail: Solids, x: f64| rail.bar([x, 0.0, 0.4], [x, 0.0, 0.9], TUBE);
    let bracket = |rail: Solids, x: f64| {
        rail.bar([x, 0.0, 0.9], [x, 0.0, 0.8], [0.02, 0.02]).bar(
            [x, -0.01, 0.8],
            [x, 0.1, 0.8],
            [0.02, 0.02],
        )
    };
    let finial =
        |rail: Solids, x: f64| post(rail, x).bar([x, 0.0, 0.9], [x, 0.0, 0.98], [0.07, 0.07]);
    for turn in TURNS {
        for (radius, quarters, off) in [(0.05, 1, 0.15), (0.08, 2, 0.1), (0.15, 2, 0.05)] {
            let rail = || bent(radius, quarters);
            for rail in [
                post(rail(), 2.0 - off),
                bracket(rail(), 2.0 - off),
                finial(rail(), 2.0 - off),
            ] {
                let ends = ends_of(&rail, [&[], &[], &[], &[]], turn);
                assert!(
                    !ends.iter().any(|end| end
                        .doubt
                        .as_deref()
                        .is_some_and(|doubt| doubt.starts_with("something"))),
                    "{radius} {quarters} {off} {turn}: {ends:#?}"
                );
            }
        }
    }
}

/// What is not known to be there leaves a distance open; it is never taken
/// for nothing.
#[test]
fn what_is_not_known_leaves_a_distance_open() {
    let rail = Solids::default().bar([0.0, 0.0, 0.9], [2.0, 0.0, 0.9], TUBE);
    let wall = Solids::default().boxed([2.3, -1.0, 0.0], [2.5, 1.0, 3.0]);
    let geometry = || {
        AxiolidGeometry::new()
            .with_mesh(id("rail"), rail.mesh(0.0))
            .with_mesh(id("wall"), wall.mesh(0.0))
            .with_unmeasured(id("lost"), "no mesh")
    };
    let measured = |sure: &[&str], possible: &[&str], geometry: AxiolidGeometry| {
        let ids = |names: &[&str]| names.iter().map(|name| id(name)).collect::<Vec<_>>();
        AxiolidWalkingSurfaceService::new(geometry)
            .measure_rail_ends(
                &request()
                    .with_targets(RailTarget::Wall, RailTargets::new(ids(sure), ids(possible))),
            )
            .unwrap()
            .ends()
            .to_vec()
    };
    let right = |ends: Vec<RailEnd>| ends.into_iter().find(|end| end.position[0] > 1.0).unwrap();
    // Beside a wall 0.3 m on, a body that may be anywhere may be nearer.
    let end = right(measured(&["wall", "lost"], &[], geometry()));
    let RailGap::Within { metres, sure, .. } = &end.nearest else {
        panic!("{end:?}");
    };
    assert!(metres[0] <= 0.0 && (metres[1] - 0.3).abs() < 1e-5 && !sure && !end.exact);
    // Known to lie far off, it is not.
    let bounded = geometry().with_unmeasured_bound(id("lost"), [9.0; 3], [10.0; 3]);
    let end = right(measured(&["wall", "lost"], &[], bounded));
    is(&end.nearest, 0.3, RailTarget::Wall, "wall");
    // A wall that may be none.
    let end = right(measured(&[], &["wall"], geometry()));
    assert!(matches!(end.nearest, RailGap::Unknown(_)), "{end:?}");
    assert!(matches!(end.ahead, RailGap::Unknown(_)), "{end:?}");
    // Nothing named: never "nothing there".
    assert!(matches!(end.targets[1], RailGap::Unknown(_)), "{end:?}");
    assert!(matches!(end.piece, RailGap::Unknown(_)), "{end:?}");
    // A piece not measured may go on where the rail ends.
    assert!(matches!(
        AxiolidWalkingSurfaceService::new(geometry())
            .measure_rail_ends(&request().with_pieces([id("lost")])),
        Err(WalkingSurfaceError::Unavailable(_))
    ));
}

/// A panel under the rail ends in corners that may be no end of a handrail.
#[test]
fn a_part_wider_than_a_rail_ends_undecided() {
    let rail = Solids::default().bar([0.0, 0.0, 0.5], [2.0, 0.0, 0.5], [0.02, 0.9]);
    for turn in TURNS {
        let ends = ends_of(&rail, [&[("wall", wall())], &[], &[], &[]], turn);
        assert_eq!(ends.len(), 2, "{ends:#?}");
        for end in &ends {
            assert!(end.doubt.is_some() && end.direction.is_none(), "{end:?}");
            assert!(matches!(end.nearest, RailGap::Unknown(_)), "{end:?}");
        }
    }
}
