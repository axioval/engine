//! Brute force: walls whose scanned surface is known, scanned with a known
//! error, density and holes, turned and far out. Every interval holds the
//! true distance, computed from the surfaces the points were taken of; a
//! side with a hole is never measured whole. `AXIOVAL_SWEEP=<rounds>` runs
//! further.

use std::sync::Arc;

use axioval_engine::{
    BodySurface, GeometryFidelity, PointCloudError, PointCloudService, ScanDistanceRequest,
    ScanSideRequest,
};
use axioval_ir::{ObjectId, SourceId};
use axioval_pointcloud::{Cloud, ScanIndex, ScanIndexBuilder};

type Point = [f64; 3];

/// A generator of numbers, the same every run (`SplitMix64`).
struct Random(u64);

impl Random {
    #[allow(clippy::cast_precision_loss)]
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut bits = self.0;
        bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((bits ^ (bits >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.unit().mul_add(high - low, low)
    }

    /// A vector as long as `most`, the worst an error may be, or shorter.
    fn error(&mut self, most: f64) -> Point {
        let long = if self.unit() < 0.5 {
            most
        } else {
            self.between(0.0, most)
        };
        loop {
            let at = [0; 3].map(|_| self.between(-1.0, 1.0));
            let length = norm(at);
            if (0.1..=1.0).contains(&length) {
                return at.map(|part| part / length * long);
            }
        }
    }
}

fn norm(a: Point) -> f64 {
    a[0].hypot(a[1]).hypot(a[2])
}

/// Where the wall stands: turned in plan, then moved.
#[derive(Clone, Copy, Debug)]
struct Stand {
    turn: [f64; 2],
    to: Point,
}

impl Stand {
    fn place(self, [x, y, z]: Point) -> Point {
        let [cos, sin] = self.turn;
        [
            cos * x - sin * y + self.to[0],
            sin * x + cos * y + self.to[1],
            z + self.to[2],
        ]
    }
    fn turned(self, [x, y, z]: Point) -> Point {
        Self {
            to: [0.0; 3],
            ..self
        }
        .place([x, y, z])
    }
}

/// A box from `low` to `high`, its faces turned outward.
fn body(low: Point, high: Point, stand: Stand) -> Arc<BodySurface> {
    parts(&[(low, high)], [0.0; 2], stand)
}

/// Boxes as one body. At the back each ends farther out than at the front, by
/// `slant` at its low and its high end, as two walls meeting in a mitre do.
fn parts(boxes: &[(Point, Point)], slant: [f64; 2], stand: Stand) -> Arc<BodySurface> {
    let (mut corners, mut triangles) = (Vec::new(), Vec::new());
    for (low, high) in boxes {
        let first = u32::try_from(corners.len()).unwrap();
        corners.extend((0..8).map(|corner| {
            let mut at = [0, 1, 2].map(|axis| {
                if corner >> axis & 1 == 0 {
                    low[axis]
                } else {
                    high[axis]
                }
            });
            if corner & 2 != 0 {
                at[0] += if corner & 1 == 0 { -slant[0] } else { slant[1] };
            }
            stand.place(at)
        }));
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        triangles.extend(
            quads
                .iter()
                .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
                .map(|corners| corners.map(|corner: u32| corner + first)),
        );
    }
    let source = SourceId::new("test", "a").unwrap();
    Arc::new(
        BodySurface::try_new(
            ObjectId::new(source, "wall").unwrap(),
            corners,
            triangles,
            GeometryFidelity::Exact,
        )
        .unwrap(),
    )
}

/// A scanned rectangle over the wall's front: `y = off + slope . (x, z)`
/// from `low` to `high` in x and z.
#[derive(Clone, Copy, Debug)]
struct Patch {
    low: [f64; 2],
    high: [f64; 2],
    off: f64,
    slope: [f64; 2],
}

impl Patch {
    fn at(&self, x: f64, z: f64) -> Point {
        [
            x,
            self.slope[0].mul_add(x, self.slope[1].mul_add(z, self.off)),
            z,
        ]
    }

    /// The distance from `point` to the patch, by projection onto its
    /// plane where that falls on it, else by its border.
    fn distance(&self, point: Point) -> f64 {
        let [a, b] = self.slope;
        let above = point[1] - self.at(point[0], point[2])[1];
        let square = a.mul_add(a, b.mul_add(b, 1.0));
        let foot = [point[0] + a * above / square, point[2] + b * above / square];
        let on = |foot: [f64; 2]| (0..2).all(|i| (self.low[i]..=self.high[i]).contains(&foot[i]));
        if on(foot) {
            return above.abs() / square.sqrt();
        }
        let ends = [
            self.at(self.low[0], self.low[1]),
            self.at(self.high[0], self.low[1]),
            self.at(self.high[0], self.high[1]),
            self.at(self.low[0], self.high[1]),
        ];
        (0..4)
            .map(|i| segment(point, ends[i], ends[(i + 1) % 4]))
            .fold(f64::INFINITY, f64::min)
    }

    /// Points of it on a jittered grid of `step`, each off by at most
    /// `error`, none within `hole`.
    fn scan(
        &self,
        random: &mut Random,
        (step, error): (f64, f64),
        hole: Option<([f64; 2], f64)>,
    ) -> Vec<Point> {
        let mut points = Vec::new();
        let mut z = self.low[1] + step / 2.0;
        while z < self.high[1] + step / 2.0 {
            let mut x = self.low[0] + step / 2.0;
            while x < self.high[0] + step / 2.0 {
                let mut near = |at: f64, low: f64, high: f64| {
                    (at + random.between(-0.3, 0.3) * step).clamp(low, high)
                };
                let at = [
                    near(x, self.low[0], self.high[0]),
                    near(z, self.low[1], self.high[1]),
                ];
                let holed =
                    hole.is_some_and(|(c, radius)| (at[0] - c[0]).hypot(at[1] - c[1]) < radius);
                if !holed {
                    let off = random.error(error);
                    let on = self.at(at[0], at[1]);
                    points.push([0, 1, 2].map(|i| on[i] + off[i]));
                }
                x += step;
            }
            z += step;
        }
        points
    }
}

fn segment(point: Point, a: Point, b: Point) -> f64 {
    let along = [0, 1, 2].map(|i| b[i] - a[i]);
    let from = [0, 1, 2].map(|i| point[i] - a[i]);
    let dot = |a: Point, b: Point| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
    let at = (dot(from, along) / dot(along, along)).clamp(0.0, 1.0);
    norm([0, 1, 2].map(|i| from[i] - at * along[i]))
}

fn index(surface: &BodySurface, points: &[Point], error: f64, reach: f64) -> ScanIndex {
    let mut builder = ScanIndexBuilder::new(reach, None).unwrap();
    builder.near(surface).unwrap();
    for point in points {
        builder.push(*point).unwrap();
    }
    builder
        .finish(&[Cloud {
            sha256: "0".into(),
            error_metres: error,
        }])
        .unwrap()
}

fn stands() -> Vec<Stand> {
    let mut stands = Vec::new();
    for turn in [
        [1.0, 0.0],
        [30.0_f64.to_radians().cos(), 0.5],
        [0.6, 0.8],
        [-0.8, 0.6],
    ] {
        for to in [
            [0.0; 3],
            [3_812.7, -2_044.3, 412.9],
            [691_034.31, 5_334_876.27, 519.4],
        ] {
            stands.push(Stand { turn, to });
        }
    }
    stands
}

fn rounds() -> usize {
    std::env::var("AXIOVAL_SWEEP")
        .ok()
        .and_then(|rounds| rounds.parse().ok())
        .unwrap_or(1)
}

/// The greatest distance from a place of the front to the patches, by
/// places `step` apart, and how much farther any place between may lie.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn farthest(wall: [f64; 2], patches: &[Patch], step: f64) -> (f64, f64) {
    let mut most = 0.0_f64;
    let count = [wall[0], wall[1]].map(|length| (length / step).ceil());
    for i in 0..=count[0] as usize {
        for j in 0..=count[1] as usize {
            let at = [
                i as f64 / count[0] * wall[0],
                0.0,
                j as f64 / count[1] * wall[1],
            ];
            let nearest = patches
                .iter()
                .map(|patch| patch.distance(at))
                .fold(f64::INFINITY, f64::min);
            most = most.max(nearest);
        }
    }
    (most, step * std::f64::consts::FRAC_1_SQRT_2)
}

// One case after another, each judged whole.
#[allow(clippy::too_many_lines)]
#[test]
fn a_sides_interval_holds_its_true_distance_to_the_scanned_surface() {
    let mut random = Random(191);
    let (mut cases, mut above_zero, mut holes) = (0, 0, 0);
    for _ in 0..rounds() {
        for stand in stands() {
            let wall = [random.between(0.8, 2.0), random.between(0.6, 1.5)];
            let thick = random.between(0.25, 0.4);
            let surface = body([0.0, 0.0, 0.0], [wall[0], thick, wall[1]], stand);
            let reach = 0.12;
            let spacing = random.between(0.02, 0.05);
            let step = spacing * random.between(0.3, 0.5);
            let error = random.between(0.0, 0.006);
            let off = random.between(-0.08, 0.08);
            let tilt = if random.unit() < 0.5 { 0.0 } else { 0.015 };
            let slope = [0; 2].map(|_| random.between(-tilt, tilt));
            // The scan ends with the wall, or goes on past it.
            let past = if random.unit() < 0.5 { 0.0 } else { 0.2 };
            let front = Patch {
                low: [-past, -past],
                high: [wall[0] + past, wall[1] + past],
                off,
                slope,
            };
            let mut patches = vec![front];
            let mut points = front.scan(&mut random, (step, error), None);
            if random.unit() < 0.4 {
                // Something standing before the wall, scanned too.
                let low = [random.between(0.0, 0.3), random.between(0.0, 0.3)];
                let before = Patch {
                    low,
                    high: [low[0] + 0.4, low[1] + 0.3],
                    off: random.between(-0.11, 0.0),
                    slope: [0.0; 2],
                };
                points.extend(before.scan(&mut random, (step, error), None));
                patches.push(before);
            }
            let facing = stand.turned([0.0, -1.0, 0.0]);
            let request =
                ScanSideRequest::try_new(surface.clone(), facing, reach, spacing).unwrap();
            let placed: Vec<Point> = points.iter().map(|point| stand.place(*point)).collect();
            let cloud = index(&surface, &placed, error, 0.3);
            let side = cloud.measure_scanned_side(&request).unwrap();
            let case = format!(
                "{stand:?} wall {wall:?} spacing {spacing} step {step} error {error} {patches:?}: \
                 {side:?}"
            );
            assert_eq!(side.share(), (1.0, 1.0), "{case}");
            let (lower, upper) = side.deviation_metres().unwrap();
            let (truth, slack) = farthest(wall, &patches, 0.01);
            assert!(upper >= truth, "{truth} above: {case}");
            assert!(lower <= truth + slack, "{truth} below: {case}");
            if patches.len() == 1 {
                // The distance to a flat patch is greatest at a corner.
                let corners = farthest(wall, &patches, 10.0).0;
                assert!(lower <= corners && corners <= upper, "{corners}: {case}");
                assert!(
                    upper <= corners + 2.0 * error + spacing + 1e-4,
                    "{corners} is loose: {case}"
                );
            }
            above_zero += usize::from(lower > 0.0);
            cases += 1;

            // The other side was not seen.
            let back = ScanSideRequest::try_new(
                surface.clone(),
                stand.turned([0.0, 1.0, 0.0]),
                reach,
                spacing,
            )
            .unwrap();
            let back = cloud.measure_scanned_side(&back).unwrap();
            assert_eq!((back.share(), back.deviation_metres()), ((0.0, 0.0), None));

            // The order of the points changes nothing.
            let mut turned = placed.clone();
            turned.reverse();
            let middle = turned.len() / 3;
            turned.rotate_left(middle);
            assert_eq!(
                index(&surface, &turned, error, 0.3)
                    .measure_scanned_side(&request)
                    .unwrap(),
                side
            );

            // A hole wider than the spacing leaves the side sampled in part.
            let radius = spacing * random.between(1.6, 4.0);
            let hole = [0, 1].map(|axis| random.between(0.2, 0.8) * wall[axis]);
            let points: Vec<Point> = front
                .scan(&mut random, (step, error), Some((hole, radius + error)))
                .into_iter()
                .map(|point| stand.place(point))
                .collect();
            let side = index(&surface, &points, error, 0.3)
                .measure_scanned_side(&request)
                .unwrap();
            let missed = std::f64::consts::PI * (radius - spacing).powi(2) / (wall[0] * wall[1]);
            assert!(
                side.share().0 < 1.0 && side.share().1 <= 1.0,
                "a hole of {radius} read as whole: {side:?}"
            );
            assert!(
                hole.iter()
                    .zip(wall)
                    .any(|(at, wall)| { *at < radius || *at + radius > wall })
                    || side.share().0 <= 1.0 - missed,
                "a hole of {radius} takes {missed}: {side:?}"
            );
            let (lower, _) = side.deviation_metres().unwrap();
            assert!(lower <= farthest(wall, &[front], 10.0).0);
            holes += 1;
        }
    }
    assert!(
        holes == cases && above_zero * 3 > cases,
        "{above_zero} of {cases}"
    );
}

#[test]
fn a_bodys_interval_holds_its_true_distance_to_what_was_scanned() {
    let mut random = Random(192);
    for _ in 0..rounds() {
        for stand in stands() {
            let size = [0; 3].map(|_| random.between(0.3, 1.0));
            let surface = body([0.0; 3], size, stand);
            let step = random.between(0.02, 0.04);
            let error = random.between(0.0, 0.005);
            let patch = Patch {
                low: [random.between(-0.6, 0.2), random.between(-0.6, 0.2)],
                high: [random.between(0.3, 1.2), random.between(0.3, 1.2)],
                off: random.between(-0.4, -0.01),
                slope: [0; 2].map(|_| random.between(-0.3, 0.3)),
            };
            let placed: Vec<Point> = patch
                .scan(&mut random, (step, error), None)
                .into_iter()
                .map(|point| stand.place(point))
                .collect();
            let cloud = index(&surface, &placed, error, 1.0);
            // The patch may pass into the body: by places of it.
            let mut truth = f64::INFINITY;
            let fine = 0.004;
            let mut z = patch.low[1];
            while z <= patch.high[1] {
                let mut x = patch.low[0];
                while x <= patch.high[0] {
                    let at = patch.at(x, z);
                    let out = [0, 1, 2].map(|i| (-at[i]).max(at[i] - size[i]).max(0.0));
                    truth = truth.min(norm(out));
                    x += fine;
                }
                z += fine;
            }
            // Between the places tried it may come nearer.
            let least = truth - fine;
            // The widest gap of the jittered grid along a leaning patch.
            let spacing = 1.6 * step * 1.1;
            let case = format!("{stand:?} {size:?} step {step} error {error} {patch:?} {truth}");
            for claim in [None, Some(spacing)] {
                let request = ScanDistanceRequest::try_new(surface.clone(), 1.0, claim).unwrap();
                match cloud.measure_scanned_distance(&request) {
                    Ok(answer) => {
                        assert!(answer.upper_metres() >= least, "{answer:?}: {case}");
                        assert!(answer.lower_metres() <= truth, "{answer:?}: {case}");
                        assert!(claim.is_some() || answer.lower_metres() <= 0.0);
                    }
                    Err(PointCloudError::NoPoints { .. }) => assert!(truth > 0.9, "{case}"),
                    Err(error) => panic!("{error}: {case}"),
                }
            }
        }
    }
}

/// A scanner that is off by its whole error the same way at every point,
/// as one badly registered is: either bound takes the error in full.
#[test]
fn an_error_the_same_at_every_point_is_held_by_both_bounds() {
    let mut random = Random(193);
    for stand in stands().into_iter().skip(1).step_by(4) {
        let wall = [0.3, 0.3];
        let surface = body([0.0; 3], [wall[0], 0.4, wall[1]], stand);
        let error = 0.02;
        for off in [-0.06, 0.06] {
            for way in [-1.0, 1.0] {
                let front = Patch {
                    low: [-0.2; 2],
                    high: [0.5; 2],
                    off,
                    slope: [0.0; 2],
                };
                let points: Vec<Point> = front
                    .scan(&mut random, (0.002, 0.0), None)
                    .into_iter()
                    .map(|[x, y, z]| stand.place([x, y + way * error, z]))
                    .collect();
                let request = ScanSideRequest::try_new(
                    surface.clone(),
                    stand.turned([0.0, -1.0, 0.0]),
                    0.1,
                    0.006,
                )
                .unwrap();
                let side = index(&surface, &points, error, 0.1)
                    .measure_scanned_side(&request)
                    .unwrap();
                let (lower, upper) = side.deviation_metres().unwrap();
                assert!(
                    lower <= 0.06 && 0.06 <= upper && upper - lower < 0.055,
                    "{off} {way}: {side:?}"
                );
                let distance =
                    ScanDistanceRequest::try_new(surface.clone(), 0.1, Some(0.004)).unwrap();
                let distance = index(&surface, &points, error, 0.1)
                    .measure_scanned_distance(&distance)
                    .unwrap();
                let truth = off.min(0.0).abs();
                assert!(
                    distance.lower_metres() <= truth && truth <= distance.upper_metres(),
                    "{off} {way}: {distance:?}"
                );
            }
        }
    }
}

/// A wall from the front at `y = 0` to `y = 0.3`, scanned on both sides.
fn both_sides(random: &mut Random, off: f64, stand: Stand) -> Vec<Point> {
    let front = Patch {
        low: [-0.4, -0.1],
        high: [2.4, 1.1],
        off,
        slope: [0.0; 2],
    };
    let back = Patch {
        off: 0.3 + off,
        ..front
    };
    [front, back]
        .iter()
        .flat_map(|patch| patch.scan(random, (0.01, 0.001), None))
        .map(|point| stand.place(point))
        .collect()
}

#[test]
fn a_wall_of_touching_layers_is_measured_as_one_piece() {
    let mut random = Random(712);
    for stand in stands() {
        let whole = body([0.0; 3], [2.0, 0.3, 1.0], stand);
        // Plaster, two bricks beside one another, insulation that ends short of
        // a lath, and a board.
        let layers = parts(
            &[
                ([0.0, 0.0, 0.0], [2.0, 0.015, 1.0]),
                ([0.0, 0.015, 0.0], [0.7, 0.19, 1.0]),
                ([0.7, 0.015, 0.0], [2.0, 0.19, 1.0]),
                ([0.0, 0.19, 0.0], [1.9, 0.28, 1.0]),
                ([1.9, 0.19, 0.0], [2.0, 0.28, 1.0]),
                ([0.0, 0.28, 0.0], [2.0, 0.3, 1.0]),
            ],
            [0.0; 2],
            stand,
        );
        let points = both_sides(&mut random, 0.03, stand);
        for facing in [-1.0, 1.0] {
            let measure = |surface: &Arc<BodySurface>| {
                let facing = stand.turned([0.0, facing, 0.0]);
                let request =
                    ScanSideRequest::try_new(surface.clone(), facing, 0.05, 0.03).unwrap();
                let cloud = index(surface, &points, 0.001, 0.3);
                (
                    cloud.measure_scanned_side(&request).unwrap(),
                    cloud.measure_scanned_shape(&request, 1.0).unwrap(),
                )
            };
            let ((one, shape), (many, shapes)) = (measure(&whole), measure(&layers));
            assert!(
                many.share().0 > 0.95 && many.share().1 > 1.0 - 1e-6,
                "{many:?}"
            );
            let (lower, upper) = many.deviation_metres().unwrap();
            assert!(lower <= 0.03 && 0.03 <= upper, "{many:?}");
            let (least, most) = one.deviation_metres().unwrap();
            assert!((lower - least).abs() < 5e-3 && (upper - most).abs() < 5e-3);
            let (lean, leans) = (shape.lean.unwrap(), shapes.lean.unwrap());
            assert!((lean.0 - leans.0).abs() < 2e-3 && (lean.1 - leans.1).abs() < 2e-3);
        }
    }
}

#[test]
fn a_mitred_wall_is_measured_but_for_its_ends() {
    let mut random = Random(713);
    for stand in stands() {
        for (slant, off) in [([0.3, 0.3], 0.03), ([0.3, 0.0], -0.02), ([-0.3, 0.3], 0.0)] {
            let wall = parts(&[([0.0; 3], [2.0, 0.3, 1.0])], slant, stand);
            let points = both_sides(&mut random, off, stand);
            let cloud = index(&wall, &points, 0.001, 0.3);
            for facing in [-1.0, 1.0] {
                let facing = stand.turned([0.0, facing, 0.0]);
                let request = ScanSideRequest::try_new(wall.clone(), facing, 0.05, 0.03).unwrap();
                let side = cloud.measure_scanned_side(&request).unwrap();
                // A slanted end faces both ways and was not scanned.
                let (surely, possibly) = side.share();
                assert!(0.6 < surely && possibly < 1.0 + 1e-9, "{slant:?} {side:?}");
                let (lower, upper) = side.deviation_metres().unwrap();
                assert!(lower <= off.abs() && off.abs() <= upper, "{off} {side:?}");
                let shape = cloud.measure_scanned_shape(&request, 1.0).unwrap();
                let (low, high) = shape.lean.unwrap();
                assert!(low <= 0.0 && 0.0 <= high, "{shape:?}");
            }
        }
    }
}

#[test]
fn a_thin_body_is_refused_and_a_thin_lip_is_not_judged() {
    let stand = stands()[1];
    let points = both_sides(&mut Random(7), 0.0, stand);
    let facing = stand.turned([0.0, -1.0, 0.0]);
    let measure = |surface: Arc<BodySurface>| {
        let request = ScanSideRequest::try_new(surface.clone(), facing, 0.05, 0.03).unwrap();
        index(&surface, &points, 0.001, 0.3).measure_scanned_side(&request)
    };
    let Err(PointCloudError::Unavailable(why)) = measure(body([0.0; 3], [2.0, 0.025, 1.0], stand))
    else {
        panic!("a board's sides were told apart");
    };
    assert!(why.contains("0.0250 m"), "{why}");
    // The layers beside a gap do not touch.
    let gap = [
        ([0.0; 3], [2.0, 0.02, 1.0]),
        ([0.0, 0.03, 0.0], [2.0, 0.3, 1.0]),
    ];
    assert!(measure(parts(&gap, [0.0; 2], stand)).is_err());
    let lip = [
        ([0.0; 3], [1.5, 0.3, 1.0]),
        ([1.5, 0.0, 0.0], [2.0, 0.02, 1.0]),
    ];
    let side = measure(parts(&lip, [0.0; 2], stand)).unwrap();
    let (surely, possibly) = side.share();
    assert!((surely - 0.75).abs() < 0.02 && possibly > 0.999, "{side:?}");
}
