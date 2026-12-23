//! The search over invented scenes: held to what the kernel's
//! `line_of_sight` proves in view or hidden, to sampled rays where it finds a
//! target hidden, and to exact shadows of single boxes.

use std::rc::Rc;

use axiolid_core::Point3;
use axiolid_inspect::{Sight, line_of_sight_within};
use axiolid_mesh::TriMesh;

use axioval_engine::{SightOutcome, SightRequest, SightService};
use axioval_ir::{ObjectId, SourceId};

use super::{Blocker, Seen, Steps, eyes_within, line_of_sight};
use crate::{AxiolidGeometry, AxiolidSightService};

/// A small deterministic generator (splitmix64).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    #[allow(clippy::cast_precision_loss)]
    fn within(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * ((self.next() >> 11) as f64 / (1_u64 << 53) as f64)
    }

    fn below(&mut self, count: usize) -> usize {
        usize::try_from(self.next() % count as u64).unwrap()
    }
}

/// A placement: a turn about z and a shift.
#[derive(Clone, Copy)]
struct Place {
    turn: (f64, f64),
    shift: [f64; 3],
}

impl Place {
    fn at(self, [x, y, z]: [f64; 3]) -> Point3 {
        let (cos, sin) = self.turn;
        Point3::new(
            cos * x - sin * y + self.shift[0],
            sin * x + cos * y + self.shift[1],
            z + self.shift[2],
        )
    }
}

/// An outline extruded in z, capped by a fan from its first corner; several
/// `solids` in one mesh.
fn extrusions(place: Place, solids: &[(Vec<[f64; 2]>, [f64; 2])]) -> TriMesh {
    let (mut positions, mut indices) = (Vec::new(), Vec::new());
    for (outline, [z0, z1]) in solids {
        let first = u32::try_from(positions.len()).unwrap();
        let n = u32::try_from(outline.len()).unwrap();
        for z in [z0, z1] {
            positions.extend(outline.iter().map(|[x, y]| place.at([*x, *y, *z])));
        }
        for i in 1..n - 1 {
            indices.extend([0, i + 1, i].map(|k| first + k));
            indices.extend([n, n + i, n + i + 1].map(|k| first + k));
        }
        for i in 0..n {
            let j = (i + 1) % n;
            indices.extend([i, j, j + n, i, j + n, i + n].map(|k| first + k));
        }
    }
    TriMesh::new(positions, indices)
}

fn rectangle([x0, x1]: [f64; 2], [y0, y1]: [f64; 2]) -> Vec<[f64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// A length on a grid of `step`, so that shapes abut and align.
fn on_grid(random: &mut Random, low: f64, high: f64, step: f64) -> f64 {
    (random.within(low, high) / step).round() * step
}

/// An eye, a target and what may hide it: walls across the view, abutting,
/// overlapping, gapped or layered, with openings, columns and L-shapes.
fn scene(random: &mut Random) -> (Point3, TriMesh, Vec<TriMesh>) {
    let turns = [
        (1.0, 0.0),
        (30.0_f64.to_radians().cos(), 30.0_f64.to_radians().sin()),
        (0.6, 0.8),
        (0.0, 1.0),
    ];
    let far = [0.0, 1000.0, 450_000.0][random.below(3)];
    let place = Place {
        turn: turns[random.below(4)],
        shift: [far, 3.0 * far, 0.0],
    };
    let step = [0.05, 0.25, 1e-9][random.below(3)];
    // An eye off to the side sees the ends of walls, not only their faces.
    let aside = [0.5, 0.5, 4.0][random.below(3)];
    let from = [
        on_grid(random, -0.5, 0.5, step),
        on_grid(random, -aside, aside, step),
        [1.5, 1.6][random.below(2)],
    ];
    let eye = place.at(from);
    let x = on_grid(random, 4.0, 8.0, step);
    let y = on_grid(random, -2.0, 2.0, step);
    let (wide, high) = (random.within(0.1, 3.0), random.within(0.3, 2.5));
    let base = [0.0, 0.9][random.below(2)];
    let mut target = vec![(rectangle([x, x + 0.1], [y, y + wide]), [base, base + high])];
    if random.below(4) == 0 {
        target.push((
            rectangle([x + 0.1, x + 0.2], [y - 0.5, y + wide]),
            [base, base + high],
        ));
    }
    let mut blockers = Vec::new();
    for _ in 0..=random.below(3) {
        // In front of the target, or anywhere up to well behind it.
        let deep = [3.5, 3.5, 10.0][random.below(3)];
        let x = on_grid(random, 1.0, deep, step);
        let z = [0.0, [2.75, 3.0, 1.55][random.below(3)]];
        let split = on_grid(random, -1.5, 1.5, step);
        // How far walls run to either side of the view's middle.
        let end = [6.0, 1.2, 0.8][random.below(3)];
        let mut solids = Vec::new();
        match random.below(12) {
            // A wall past whose end only a sliver of the target shows.
            9.. => {
                let sliver = [0.0, 0.002, 0.02, 0.05][random.below(4)];
                let edge = target[0].0[2][1] - sliver;
                let past =
                    from[1] + (edge - from[1]) * (x - from[0]) / (target[0].0[0][0] - from[0]);
                solids.push((rectangle([x, x + 0.2], [past - 7.0, past]), [0.0, 9.0]));
            }
            // One wall, or layers of one.
            0 | 1 => {
                let layers = random.below(5) + 1;
                for layer in 0..u32::try_from(layers).unwrap() {
                    let at = x + 0.06 * f64::from(layer);
                    solids.push((rectangle([at, at + 0.06], [-end, end]), z));
                }
            }
            // Two walls, abutting, overlapping or gapped, one blocker each.
            2..=4 => {
                let gap = [0.0, 0.0, 0.0, -0.3, -1e-6, 1e-6, 0.02, 0.4][random.below(8)];
                blockers.push(extrusions(
                    place,
                    &[(
                        rectangle([x, x + 0.2], [split + gap, end.max(split + gap + 0.1)]),
                        z,
                    )],
                ));
                solids.push((rectangle([x, x + 0.2], [-end, split.max(0.1 - end)]), z));
            }
            // A wall with a window opening, as pieces of one body.
            5 | 6 => {
                let high = split + random.within(0.1, 1.2);
                solids.push((rectangle([x, x + 0.2], [-end, split.max(0.1 - end)]), z));
                solids.push((rectangle([x, x + 0.2], [high, end + 2.0]), z));
                solids.push((rectangle([x, x + 0.2], [split, high]), [0.0, 0.9]));
                solids.push((rectangle([x, x + 0.2], [split, high]), [2.2, 3.0]));
            }
            // A round column.
            7 => {
                let sides = 5 + u32::try_from(random.below(6)).unwrap();
                let radius = random.within(0.05, 0.8);
                let round = (0..sides)
                    .map(|i| {
                        let angle = std::f64::consts::TAU * f64::from(i) / f64::from(sides);
                        [x + radius * angle.cos(), split + radius * angle.sin()]
                    })
                    .collect();
                solids.push((round, z));
            }
            // An L, fanned from its reflex corner.
            8 => solids.push((
                vec![
                    [x + 0.2, split + 0.2],
                    [x + 0.2, split + 4.0],
                    [x, split + 4.0],
                    [x, split],
                    [x + 1.0, split],
                    [x + 1.0, split + 0.2],
                ],
                z,
            )),
        }
        blockers.push(extrusions(place, &solids));
    }
    (eye, extrusions(place, &target), blockers)
}

fn seen(eye: Point3, target: &TriMesh, blockers: &[TriMesh], steps: &Steps) -> Sight {
    let blockers: Vec<Seen> = blockers
        .iter()
        .map(|mesh| Rc::new(vec![Blocker::new(eye, mesh, steps).unwrap()]))
        .collect();
    line_of_sight(&[eye], target, &blockers, &|_| true, steps).unwrap()
}

/// How many of a grid of rays to each triangle of `target` surely reach it
/// before any blocker, in plain arithmetic with room for its rounding.
fn sampled(eye: Point3, target: &TriMesh, blockers: &[TriMesh]) -> usize {
    let faces = |mesh: &TriMesh| -> Vec<[Point3; 3]> {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|corners| corners.map(|index| mesh.positions[index as usize]))
            .collect()
    };
    // Where the ray to `eye + ray` meets the triangle, one at its end; none
    // surely clear of it by more than the rounding.
    let meets = |ray: axiolid_core::Vec3, [a, b, c]: [Point3; 3]| -> Option<f64> {
        let (u, v) = (b - a, c - a);
        let across = ray.cross(v);
        let size = u.dot(across);
        if size.abs() < 1e-12 {
            // Along the plane: taken as met wherever it runs in it.
            let normal = u.cross(v).normalize();
            return ((eye - a).dot(normal).abs() < 1e-6).then_some(0.0);
        }
        let from = eye - a;
        let s = from.dot(across) / size;
        let over = from.cross(u);
        let t = ray.dot(over) / size;
        let slack = 1e-6;
        (s >= -slack && t >= -slack && s + t <= 1.0 + slack).then(|| v.dot(over) / size)
    };
    let walls: Vec<[Point3; 3]> = blockers.iter().flat_map(faces).collect();
    let mut seen = 0;
    for [a, b, c] in faces(target) {
        for i in 1..12_u32 {
            for j in 1..12 - i {
                let (u, v) = (f64::from(i) / 12.0, f64::from(j) / 12.0);
                let ray = (a + (b - a) * u + (c - a) * v) - eye;
                let clear = walls
                    .iter()
                    .all(|wall| meets(ray, *wall).is_none_or(|at| at > 1.0 + 1e-6 || at < -1e-6));
                seen += usize::from(clear);
            }
        }
    }
    seen
}

/// What a sweep of scenes found.
#[derive(Debug, Default)]
struct Found {
    visible: usize,
    hidden: usize,
    undecided: usize,
    /// Of the undecided, those the kernel hides: a target face lying in a
    /// blocker's own face, which it takes as blocked and this search leaves
    /// open.
    flush: usize,
    /// Those one of the two sees and the other leaves undecided: a sliver
    /// whose middle rounds into it for the one and out of it for the other.
    thin: usize,
    /// Of the targets in view, those a sampled ray reaches too.
    reached: usize,
    /// Wrong answers: a target found hidden that a sampled ray reaches, and
    /// one left undecided that one does.
    hidden_reached: usize,
    undecided_reached: usize,
}

/// Whether some triangle of `target` lies in the plane of a blocker's.
fn flush(target: &TriMesh, blockers: &[TriMesh]) -> bool {
    let faces = |mesh: &TriMesh| -> Vec<[Point3; 3]> {
        mesh.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|corners| corners.map(|index| mesh.positions[index as usize]))
            .collect()
    };
    let walls: Vec<_> = blockers.iter().flat_map(faces).collect();
    faces(target).iter().any(|own| {
        walls.iter().any(|[a, b, c]| {
            let normal = (*b - *a).cross(*c - *a).normalize();
            own.iter().all(|at| (*at - *a).dot(normal).abs() < 1e-6)
        })
    })
}

/// Holds `scenes` scenes to what is known of them without this search:
///
/// - the kernel, which cuts the shadow of every blocker triangle from the
///   target since axiolid-inspect 0.3.11 (axiolid/kernel#516, #518), sees
///   what this search sees and hides what it hides, but for a target flush
///   with a blocker or in view only by a sliver, which one of the two may
///   leave undecided;
/// - no sampled ray reaches a target found hidden or left undecided.
///
/// The kernel may cut the target into `cells` parts.
fn hold(seed: u64, scenes: usize, cells: usize) -> Found {
    let mut random = Random(seed);
    let mut found = Found::default();
    for index in 0..scenes {
        let (eye, target, blockers) = scene(&mut random);
        let ours = seen(eye, &target, &blockers, &Steps::new(u64::MAX));
        let meshes: Vec<&TriMesh> = blockers.iter().collect();
        let kernel = line_of_sight_within(eye, &target, &meshes, cells).unwrap();
        let place = format!("scene {index} of {seed:#x}: {ours:?}, kernel {kernel:?}");
        let rays = usize::from(sampled(eye, &target, &blockers) > 0);
        match &ours {
            Sight::Visible { .. } => {
                assert!(!matches!(kernel, Sight::Hidden { .. }), "{place}");
                found.thin += usize::from(kernel == Sight::Undecided);
                found.visible += 1;
                found.reached += rays;
            }
            Sight::Hidden { occluders } => {
                assert!(!occluders.is_empty(), "{place}");
                assert!(matches!(kernel, Sight::Hidden { .. }), "{place}");
                found.hidden += 1;
                found.hidden_reached += rays;
            }
            _ => {
                found.undecided += 1;
                found.undecided_reached += rays;
                match kernel {
                    Sight::Visible { .. } => found.thin += 1,
                    Sight::Hidden { .. } => {
                        assert!(flush(&target, &blockers), "{place}");
                        found.flush += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    assert_eq!(
        (found.hidden_reached, found.undecided_reached),
        (0, 0),
        "{found:?} of {seed:#x}"
    );
    found
}

#[test]
fn invented_scenes_are_seen_as_they_are() {
    let found = hold(0x515, 300, 3_000);
    assert!(
        found.visible > 20 && found.hidden > 20 && (1..6).contains(&found.undecided),
        "{found:?}"
    );
}

/// The long sweep: 20 runs of 1,000 scenes. Their seeds are drawn, not
/// counted up: the generator's state advances by a constant, so evenly spaced
/// seeds may give one stream, shifted.
#[test]
#[ignore = "takes minutes; run by hand when the search changes"]
fn many_invented_scenes_are_seen_as_they_are() {
    let mut seeds = Random(0x0515_0515);
    let runs: Vec<_> = (0..20)
        .map(|_| seeds.next())
        .map(|seed| std::thread::spawn(move || hold(seed, 1_000, 3_000)))
        .collect();
    for run in runs {
        let found = run.join().expect("no wrong answer");
        println!("{found:?}");
        assert!(
            found.visible > 200 && found.hidden > 200 && found.undecided < 40,
            "{found:?}"
        );
    }
}

/// Where the segment from `eye` to `corner` stands to the box from `low` to
/// `high`, in whole numbers and so exactly: whether it meets its inside
/// (`Some(true)`), misses it altogether (`Some(false)`) or only touches it.
fn shadowed(eye: [i64; 3], corner: [i64; 3], low: [i64; 3], high: [i64; 3]) -> Option<bool> {
    // The stretch `from/by` to `to/by'` of the segment inside every slab, as
    // fractions of positive denominators.
    let (mut from, mut to) = ((0_i64, 1_i64), (1_i64, 1_i64));
    let less = |a: (i64, i64), b: (i64, i64)| a.0 * b.1 < b.0 * a.1;
    let mut along_a_face = false;
    for axis in 0..3 {
        let step = corner[axis] - eye[axis];
        if step == 0 {
            if eye[axis] < low[axis] || eye[axis] > high[axis] {
                return Some(false);
            }
            along_a_face |= eye[axis] == low[axis] || eye[axis] == high[axis];
            continue;
        }
        let (near, far) = if step > 0 {
            (low[axis] - eye[axis], high[axis] - eye[axis])
        } else {
            (eye[axis] - high[axis], eye[axis] - low[axis])
        };
        let (near, far) = ((near, step.abs()), (far, step.abs()));
        from = if less(from, near) { near } else { from };
        to = if less(far, to) { far } else { to };
    }
    if less(to, from) {
        Some(false)
    } else if less(from, to) && !along_a_face {
        Some(true)
    } else {
        None
    }
}

/// One box before, beside, around or behind another, on whole coordinates:
/// what a box shadows is convex, so it hides the other exactly when it
/// shadows all its corners.
#[test]
fn a_box_hides_another_exactly_when_it_shadows_all_its_corners() {
    let place = Place {
        turn: (1.0, 0.0),
        shift: [0.0; 3],
    };
    let mut random = Random(518);
    let mut whole = |low: i64, high: i64| {
        low + i64::try_from(random.below(usize::try_from(high - low + 1).unwrap())).unwrap()
    };
    #[allow(clippy::cast_precision_loss)]
    let solid = |low: [i64; 3], high: [i64; 3]| {
        let [x, y, z] = [0, 1, 2].map(|axis| [low[axis] as f64, high[axis] as f64]);
        extrusions(place, &[(rectangle(x, y), z)])
    };
    let (mut hidden, mut shown, mut before) = (0, 0, 0);
    for _ in 0..4_000 {
        let mut spot = |far: i64, most: i64| {
            let low = [whole(-3, far), whole(-6, 6), whole(-4, 3)];
            (low, low.map(|from| from + whole(1, most)))
        };
        let (target, blocker) = (spot(14, 3), spot(12, 9));
        let eye = [0_i64; 3];
        // An eye in or on the blocker is another question.
        if (0..3).all(|axis| blocker.0[axis] <= 0 && 0 <= blocker.1[axis]) {
            continue;
        }
        let corners: Vec<Option<bool>> = (0..8)
            .map(|corner| {
                let at = [0, 1, 2].map(|axis| {
                    if corner >> axis & 1 == 0 {
                        target.0[axis]
                    } else {
                        target.1[axis]
                    }
                });
                shadowed(eye, at, blocker.0, blocker.1)
            })
            .collect();
        let answer = seen(
            place.at([0.0; 3]),
            &solid(target.0, target.1),
            &[solid(blocker.0, blocker.1)],
            &Steps::new(u64::MAX),
        );
        let is_hidden = matches!(answer, Sight::Hidden { .. });
        if corners.iter().all(|corner| *corner == Some(true)) {
            assert!(is_hidden, "{target:?} behind {blocker:?}: {answer:?}");
            hidden += 1;
        } else if corners.contains(&Some(false)) {
            assert!(!is_hidden, "{target:?} beside {blocker:?}");
            shown += 1;
            before += usize::from(target.1[0] <= blocker.0[0] && target.0[0] > 0);
        }
    }
    assert!(
        hidden > 50 && shown > 1_000 && before > 300,
        "{hidden} {shown} {before}"
    );
}

/// The scene of axiolid/kernel#518: a near wall leaves a strip 0.01 wide of a
/// plate in view, and a column stands behind the plate. 0.3.10 calls the
/// plate hidden by the column. No point spread over the plate finds the
/// strip, nor does a sampled ray; the middle of what the wall's shadow leaves
/// does.
#[test]
fn a_column_behind_a_plate_does_not_hide_the_strip_in_view() {
    let laid = Place {
        turn: (1.0, 0.0),
        shift: [0.0; 3],
    };
    let eye = laid.at([0.0; 3]);
    // The plate at x 2, as thin as nothing, and all of it in the column's
    // view from the eye.
    let plate = TriMesh::new(
        [[1.05, -0.2], [1.25, -0.2], [1.25, 0.2], [1.05, 0.2]]
            .map(|[y, z]| laid.at([2.0, y, z]))
            .to_vec(),
        vec![0, 1, 2, 0, 2, 3],
    );
    let column = extrusions(laid, &[(rectangle([4.0, 6.0], [1.0, 3.0]), [-1.0, 1.0])]);
    for (strip, sampled_too) in [(0.01, false), (0.1, true)] {
        // The wall's front edge, at 0.45 of the plate's distance, hides the
        // plate up to the strip.
        let end = 0.45 * (1.25 - strip);
        let near = extrusions(laid, &[(rectangle([0.9, 1.0], [-1.0, end]), [-1.0, 1.0])]);
        let blockers = [near, column.clone()];
        let answer = seen(eye, &plate, &blockers, &Steps::new(u64::MAX));
        assert!(matches!(answer, Sight::Visible { .. }), "{strip}");
        let rays = sampled(eye, &plate, &blockers);
        assert_eq!(rays > 0, sampled_too, "{strip}");
    }
}

/// A target standing in front of a box, past the plane of its end but not
/// behind its face, is in view: the box behind it hides nothing.
#[test]
fn a_box_behind_the_target_does_not_hide_it() {
    let place = Place {
        turn: (1.0, 0.0),
        shift: [0.0; 3],
    };
    let eye = place.at([-1.0, -5.0, 0.5]);
    let target = extrusions(place, &[(rectangle([0.2, 0.4], [-1.2, -1.0]), [0.4, 0.6])]);
    let behind = extrusions(place, &[(rectangle([0.0, 10.0], [0.0, 0.3]), [0.0, 3.0])]);
    let before = extrusions(place, &[(rectangle([-1.0, 1.0], [-3.0, -2.8]), [0.0, 3.0])]);
    let steps = Steps::new(u64::MAX);
    let look = |blockers: &[TriMesh]| seen(eye, &target, blockers, &steps);
    assert!(matches!(
        look(std::slice::from_ref(&behind)),
        Sight::Visible { .. }
    ));
    assert!(sampled(eye, &target, std::slice::from_ref(&behind)) > 0);
    // All but a sliver of the target hidden by a wall before it: the sliver
    // is in view, for the box behind does not cover it.
    let most = extrusions(
        place,
        &[(rectangle([-1.0, -0.266], [-3.0, -2.8]), [0.0, 3.0])],
    );
    assert!(matches!(
        look(&[behind.clone(), most]),
        Sight::Visible { .. }
    ));
    assert_eq!(
        look(&[behind, before]),
        Sight::Hidden { occluders: vec![1] }
    );
}

/// Two walls end to end hide what stands behind their seam together, both
/// named, at any turn and place; a hair apart they do not, and one that hides
/// it alone is named alone (#555). For an eye known only within a bound one
/// wall has to hide each part from all its positions.
#[test]
fn walls_end_to_end_hide_a_target_together() {
    let steps = Steps::new(u64::MAX);
    for turn in [(1.0, 0.0), (0.6, 0.8), (0.0, 1.0)] {
        for far in [0.0, 1_000.0, 450_000.0] {
            let place = Place {
                turn,
                shift: [far, -far, 0.0],
            };
            let wall = |x: f64, y: [f64; 2]| {
                extrusions(place, &[(rectangle([x, x + 0.25], y), [0.0, 3.0])])
            };
            let eye = place.at([0.0, 0.125, 1.5]);
            let target = extrusions(place, &[(rectangle([6.0, 6.125], [-1.0, 1.0]), [0.0, 2.0])]);
            let hidden = |by: Vec<usize>| Sight::Hidden { occluders: by };
            let pair = [wall(2.0, [-4.0, 0.0]), wall(2.0, [0.0, 4.0])];
            assert_eq!(seen(eye, &target, &pair, &steps), hidden(vec![0, 1]));
            let within = |radius: f64, blockers: &[TriMesh]| {
                let eyes = eyes_within(eye, radius);
                let blockers: Vec<Seen> = blockers
                    .iter()
                    .map(|mesh| {
                        let from = |eye: &Point3| Blocker::new(*eye, mesh, &steps).unwrap();
                        Rc::new(eyes.iter().map(from).collect())
                    })
                    .collect();
                line_of_sight(&eyes, &target, &blockers, &|_| true, &steps).unwrap()
            };
            // Behind the seam no one wall hides it from every eye.
            assert_eq!(within(0.05, &pair), Sight::Undecided);
            assert_eq!(within(0.05, &pair[..1]), within(0.0, &pair[..1]));
            // A slit of 2 mm straight ahead of the eye.
            let apart = [wall(2.0, [-4.0, 0.124]), wall(2.0, [0.126, 4.0])];
            assert!(matches!(
                seen(eye, &target, &apart, &steps),
                Sight::Visible { .. }
            ));
            // Through it, every eye sees some of the target, though none sees
            // what another does.
            assert_ne!(within(0.05, &apart), hidden(vec![0, 1]));
            let [left, right] = pair;
            let three = [wall(4.0, [-4.0, 4.0]), left, right];
            assert_eq!(seen(eye, &target, &three, &steps), hidden(vec![0]));
            assert_eq!(within(0.05, &three), hidden(vec![0]));
        }
    }
}

/// A target whose face lies in a blocker's own face, let into a wall flush
/// with it, is undecided: a ray reaches both at one point, neither before the
/// other, so "in view" and "hidden" would both be a guess about which of two
/// coinciding faces shows. The kernel lets the blocker win such a tie and
/// calls the target hidden, by its stated rule that touching blocks. Standing
/// a hair proud of the wall the target is in view, and a hair behind its face
/// it is hidden.
#[test]
fn a_target_flush_with_a_blockers_face_is_left_undecided() {
    let place = Place {
        turn: (1.0, 0.0),
        shift: [0.0; 3],
    };
    let eye = place.at([-0.25, -0.5, 1.6]);
    let wall = [extrusions(
        place,
        &[(rectangle([7.0, 7.25], [-6.0, 6.0]), [0.0, 3.0])],
    )];
    let at = |x: f64| {
        let target = extrusions(place, &[(rectangle([x, 7.125], [0.25, 2.5]), [1.0, 2.5])]);
        let kernel = line_of_sight_within(eye, &target, &[&wall[0]], 3_000).unwrap();
        (seen(eye, &target, &wall, &Steps::new(u64::MAX)), kernel)
    };
    let hidden = Sight::Hidden { occluders: vec![0] };
    assert_eq!(at(7.0), (Sight::Undecided, hidden.clone()));
    let hair = 1.0 / 1024.0;
    assert_eq!(at(7.0 + hair), (hidden.clone(), hidden));
    let (ours, kernel) = at(7.0 - hair);
    assert!(matches!(ours, Sight::Visible { .. }));
    assert_eq!(ours, kernel);
}

/// The square holds every position within the bound, its rounding too.
#[test]
fn the_corners_hold_every_position_of_the_eye() {
    let eye = Point3::new(450_000.1, -1_350_000.3, 1.6);
    assert_eq!(eyes_within(eye, 0.0), [eye]);
    for within in [1e-12, 3e-9, 0.2] {
        let eyes = eyes_within(eye, within);
        assert_eq!((eyes.len(), eyes[0]), (5, eye));
        for corner in &eyes[1..] {
            assert!((corner.x - eye.x).abs() >= within && (corner.y - eye.y).abs() >= within);
            assert_eq!(corner.z.to_bits(), eye.z.to_bits());
        }
        let turned = |k: usize| (eyes[k + 1] - eye, eyes[(k + 1) % 4 + 1] - eye);
        assert!((0..4).map(turned).all(|(a, b)| a.x * b.y - a.y * b.x > 0.0));
    }
}

/// An answer for an eye known only within a bound holds from every position
/// sampled within it (#544): a target hidden is hidden there by an answer of
/// its own or left undecided, never seen, and no sampled ray reaches it; one
/// in view is in view through the same witness. Scenes are decided both
/// ways, over bounds from nanometres to decimetres, and one decided for a
/// wide bound is decided alike for the exact eye.
#[test]
fn a_view_from_an_eye_within_a_bound_holds_from_every_position() {
    let id = |local: &str| ObjectId::new(SourceId::new("cad", "m").unwrap(), local).unwrap();
    let mut random = Random(0x544);
    let mut found = [[0; 3]; 3];
    for index in 0..240 {
        let (eye, target, blockers) = scene(&mut random);
        let mut geometry = AxiolidGeometry::new().with_mesh(id("target"), target.clone());
        let mut names = Vec::new();
        for (at, blocker) in blockers.iter().enumerate() {
            names.push(id(&format!("b{at}")));
            geometry = geometry.with_mesh(names[at].clone(), blocker.clone());
        }
        let service = AxiolidSightService::new(geometry);
        let look = |eye: Point3, within: f64| {
            let request =
                SightRequest::try_new([eye.x, eye.y, eye.z], id("target"), names.clone(), None)
                    .and_then(|request| request.with_eye_within(within))
                    .unwrap();
            service
                .assess_sight(&request)
                .unwrap()
                .outcome()
                .cloned()
                .unwrap()
        };
        let size = index % 3;
        let within = [3e-9, 1e-3, 0.2][size];
        let answer = look(eye, within);
        let exact = look(eye, 0.0);
        let kind = match (&answer, &exact) {
            (SightOutcome::Visible { .. }, SightOutcome::Visible { .. }) => 0,
            (SightOutcome::Hidden { .. }, SightOutcome::Hidden { .. }) => 1,
            (SightOutcome::Undecided, _) => 2,
            other => panic!("scene {index}: {other:?}"),
        };
        found[size][kind] += 1;
        for _ in 0..6 {
            let angle = random.within(0.0, std::f64::consts::TAU);
            let far = within * [1.0, random.within(0.0, 1.0)][random.below(2)];
            let moved = Point3::new(eye.x + far * angle.cos(), eye.y + far * angle.sin(), eye.z);
            match &answer {
                SightOutcome::Hidden { .. } => {
                    assert!(
                        !matches!(look(moved, 0.0), SightOutcome::Visible { .. }),
                        "scene {index}"
                    );
                    assert_eq!(sampled(moved, &target, &blockers), 0, "scene {index}");
                }
                SightOutcome::Visible { through } => {
                    // A small plate at the witness, seen by the exact search.
                    let ray = Point3::from_array(*through) - moved;
                    let (u, v) = super::super::across(ray.normalize());
                    let at = moved + ray * (1.0 - 1e-7);
                    let plate = TriMesh::new(
                        vec![at + u * 1e-9, at + v * 1e-9, at - (u + v) * 1e-9],
                        vec![0, 1, 2],
                    );
                    let answer = seen(moved, &plate, &blockers, &Steps::new(u64::MAX));
                    // Too small a plate far out rounds to none.
                    assert!(!matches!(answer, Sight::Hidden { .. }), "scene {index}");
                }
                SightOutcome::Undecided => {}
            }
        }
    }
    assert!(
        found[0][0] > 15
            && found[0][1] > 15
            && found[1][0] > 15
            && found[2][0] > 5
            && found[1][1] > 5
            && found[2][1] > 5,
        "{found:?}"
    );
}
