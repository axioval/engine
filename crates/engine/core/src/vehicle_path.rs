//! Finding a way for a vehicle over a plan region (#597).
//!
//! The vehicle is a rectangle steered by its front axle. Its reference is the
//! middle of the rear axle, which moves along lines and arcs no tighter than
//! the vehicle turns ([`Vehicle::rear_radius`]); the rectangle follows.
//!
//! What is found is proven: a stretch of the way is taken only when the
//! rectangle, at its middle, keeps farther from every barrier than any of its
//! points moves until either end, and is halved until it does. So the whole
//! area the vehicle sweeps is clear, not the positions tried alone.
//!
//! What is not found is not disproven. The search tries a grid of positions,
//! headings and steering angles, and ends at a budget, so a way it misses may
//! exist: only the caller can show there is none.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::f64::consts::TAU;

type Point = [f64; 2];

/// Whatever is computed of coordinates is taken as rounded by this much.
const ROUNDING: f64 = 1.0e-6;

/// How closely a search looks.
#[derive(Clone, Copy)]
struct Grain {
    /// How far the vehicle drives between two decisions, in metres.
    stride: f64,
    /// The positions told apart, in metres.
    cell: f64,
    /// The headings told apart in a full turn.
    headings: u32,
}

/// The searches made, one after the other until one finds a way: a quick one,
/// and one for ways with little to spare.
const GRAINS: [Grain; 2] = [
    Grain {
        stride: 0.6,
        cell: 0.25,
        headings: 72,
    },
    Grain {
        stride: 0.4,
        cell: 0.1,
        headings: 180,
    },
];

/// The shortest stretch tried before one is taken as blocked, in metres.
const FINEST: f64 = 0.001;

/// The cells of the map of distances to a goal, in metres.
const MAP_CELL: f64 = 0.5;

/// The most cells such a map holds.
const MAP_CELLS: usize = 4_000_000;

/// The most starting positions tried.
const STARTS: f64 = 1500.0;

/// The most positions one search takes up.
pub const SEARCH_BUDGET: usize = 150_000;

/// The dimensions of a vehicle, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vehicle {
    length: f64,
    width: f64,
    wheelbase: f64,
    front: f64,
    turning: f64,
}

impl Vehicle {
    /// A vehicle `length` long and `width` wide, its axles `wheelbase`
    /// apart, reaching `front` past the front one. `turning` is the radius of
    /// the least circle its outer front wheel runs on.
    ///
    /// # Errors
    ///
    /// Says which dimension contradicts another.
    pub fn try_new(
        length: f64,
        width: f64,
        wheelbase: f64,
        front: f64,
        turning: f64,
    ) -> Result<Self, String> {
        let positive = [length, width, wheelbase, turning]
            .iter()
            .all(|value| value.is_finite() && *value > 0.0);
        if !positive || !front.is_finite() || front < 0.0 {
            return Err("a vehicle's dimensions are greater than zero".to_owned());
        }
        if wheelbase + front > length {
            return Err(
                "the vehicle's wheelbase and front overhang are longer than the vehicle".to_owned(),
            );
        }
        let vehicle = Self {
            length,
            width,
            wheelbase,
            front,
            turning,
        };
        if turning <= wheelbase || vehicle.rear_radius() <= 0.0 {
            return Err(
                "the vehicle's turning radius is too small for its wheelbase and width".to_owned(),
            );
        }
        Ok(vehicle)
    }

    /// The width, in metres.
    #[must_use]
    pub fn width(&self) -> f64 {
        self.width
    }

    /// The width of the disc it contains about its middle, in metres.
    #[must_use]
    pub fn disc(&self) -> f64 {
        self.width.min(self.length)
    }

    /// The least radius the middle of the rear axle runs on.
    #[must_use]
    pub fn rear_radius(&self) -> f64 {
        (self.turning * self.turning - self.wheelbase * self.wheelbase)
            .max(0.0)
            .sqrt()
            - self.width / 2.0
    }

    /// How far the body reaches in front of and behind the rear axle.
    fn reaches(&self) -> (f64, f64) {
        let ahead = self.wheelbase + self.front;
        (ahead, self.length - ahead)
    }

    /// The farthest point of the body from the middle of the rear axle.
    fn arm(&self) -> f64 {
        let (ahead, behind) = self.reaches();
        ahead.max(behind).hypot(self.width / 2.0)
    }
}

/// Where the vehicle stands: the middle of its rear axle, and its heading in
/// radians, counter-clockwise from the x axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: Point,
    pub heading: f64,
}

impl Pose {
    /// Where it stands after driving `by` metres (backwards if negative) with
    /// the curvature `bend`, to the left positive.
    fn driven(self, bend: f64, by: f64) -> Self {
        let turned = bend * by;
        // The chord of the arc: straight for no bend.
        let half = turned / 2.0;
        let chord = if half.abs() < 1.0e-9 {
            by
        } else {
            by * half.sin() / half
        };
        let direction = self.heading + half;
        Self {
            at: [
                self.at[0] + chord * direction.cos(),
                self.at[1] + chord * direction.sin(),
            ],
            heading: self.heading + turned,
        }
    }

    /// The middle of the vehicle's body.
    #[must_use]
    pub fn middle(&self, vehicle: &Vehicle) -> Point {
        let (ahead, behind) = vehicle.reaches();
        let off = (ahead - behind) / 2.0;
        [
            self.at[0] + off * self.heading.cos(),
            self.at[1] + off * self.heading.sin(),
        ]
    }

    /// The corners of the body: front left, front right, rear right, rear left.
    #[must_use]
    pub fn corners(&self, vehicle: &Vehicle) -> [Point; 4] {
        let (ahead, behind) = vehicle.reaches();
        let (sin, cos) = self.heading.sin_cos();
        let half = vehicle.width / 2.0;
        [
            (ahead, half),
            (ahead, -half),
            (-behind, -half),
            (-behind, half),
        ]
        .map(|(x, y)| {
            [
                self.at[0] + x * cos - y * sin,
                self.at[1] + x * sin + y * cos,
            ]
        })
    }
}

/// Where a vehicle may drive.
pub struct Ground {
    /// Closed rings, the region between them by the even-odd rule.
    rings: Vec<Vec<Point>>,
    /// Short pieces of the barriers, by the square metre they reach into.
    pieces: Vec<[Point; 2]>,
    index: HashMap<(i64, i64), Vec<u32>>,
}

#[allow(clippy::cast_possible_truncation)] // Metres.
fn cell(value: f64, size: f64) -> i64 {
    (value / size).floor() as i64
}

fn inside(rings: &[Vec<Point>], [x, y]: Point) -> bool {
    let mut odd = false;
    for ring in rings {
        for (index, a) in ring.iter().enumerate() {
            let b = ring[(index + 1) % ring.len()];
            if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                odd = !odd;
            }
        }
    }
    odd
}

fn between(a: Point, b: Point, t: f64) -> Point {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

impl Ground {
    /// The region between `rings`, whose edges and the `walls` within it are
    /// not to be driven across.
    #[must_use]
    pub fn new(rings: Vec<Vec<Point>>, walls: &[[Point; 2]]) -> Self {
        let mut pieces = Vec::new();
        let mut index: HashMap<(i64, i64), Vec<u32>> = HashMap::new();
        let edges = rings.iter().flat_map(|ring| {
            (0..ring.len()).map(move |place| [ring[place], ring[(place + 1) % ring.len()]])
        });
        for [a, b] in edges.chain(walls.iter().copied()) {
            let long = (b[0] - a[0]).hypot(b[1] - a[1]);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let count = long.ceil().max(1.0) as u32;
            for step in 0..count {
                let ends = [step, step + 1]
                    .map(|place| between(a, b, f64::from(place) / f64::from(count)));
                #[allow(clippy::cast_possible_truncation)] // Millions at most.
                let name = pieces.len() as u32;
                pieces.push(ends);
                let span = |axis: usize| {
                    let (low, high) = (
                        ends[0][axis].min(ends[1][axis]),
                        ends[0][axis].max(ends[1][axis]),
                    );
                    cell(low, 1.0)..=cell(high, 1.0)
                };
                for x in span(0) {
                    for y in span(1) {
                        index.entry((x, y)).or_default().push(name);
                    }
                }
            }
        }
        Self {
            rings,
            pieces,
            index,
        }
    }

    /// Whether the box reaching `ahead`, `behind` and `half` to either side
    /// of `pose` meets no barrier.
    fn clear(&self, pose: Pose, (ahead, behind, half): (f64, f64, f64)) -> bool {
        let (sin, cos) = pose.heading.sin_cos();
        let reach = |axis: [f64; 2]| {
            let along = [ahead * axis[0], -behind * axis[0]];
            let across = half * axis[1].abs();
            (
                along[0].min(along[1]) - across,
                along[0].max(along[1]) + across,
            )
        };
        let (x, y) = (reach([cos, sin]), reach([sin, cos]));
        for column in cell(pose.at[0] + x.0, 1.0)..=cell(pose.at[0] + x.1, 1.0) {
            for row in cell(pose.at[1] + y.0, 1.0)..=cell(pose.at[1] + y.1, 1.0) {
                let Some(names) = self.index.get(&(column, row)) else {
                    continue;
                };
                for &name in names {
                    let [a, b] = self.pieces[name as usize].map(|point| {
                        let d = [point[0] - pose.at[0], point[1] - pose.at[1]];
                        [d[0] * cos + d[1] * sin, d[1] * cos - d[0] * sin]
                    });
                    if meets([a, b], [[-behind, -half], [ahead, half]]) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Whether `vehicle` may stand at `pose`.
    #[must_use]
    pub fn holds(&self, vehicle: &Vehicle, pose: Pose) -> bool {
        let (ahead, behind) = vehicle.reaches();
        inside(&self.rings, pose.middle(vehicle))
            && self.clear(
                pose,
                (
                    ahead + ROUNDING,
                    behind + ROUNDING,
                    vehicle.width / 2.0 + ROUNDING,
                ),
            )
    }

    /// Whether everything `vehicle` sweeps driving `by` metres from `pose`
    /// with the curvature `bend` is clear.
    #[must_use]
    pub fn sweeps(&self, vehicle: &Vehicle, pose: Pose, bend: f64, by: f64) -> bool {
        let half = by / 2.0;
        // No point of the body moves farther than this until either end.
        let moved = half.abs() * (1.0 + bend.abs() * vehicle.arm()) + ROUNDING;
        let (ahead, behind) = vehicle.reaches();
        let middle = pose.driven(bend, half);
        if self.clear(
            middle,
            (ahead + moved, behind + moved, vehicle.width / 2.0 + moved),
        ) {
            return true;
        }
        by.abs() > FINEST
            && self.holds(vehicle, middle)
            && self.sweeps(vehicle, pose, bend, half)
            && self.sweeps(vehicle, middle, bend, half)
    }
}

/// Whether a segment meets an upright box.
fn meets([a, b]: [Point; 2], [low, high]: [Point; 2]) -> bool {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for axis in 0..2 {
        let along = b[axis] - a[axis];
        if along == 0.0 {
            if a[axis] < low[axis] || a[axis] > high[axis] {
                return false;
            }
            continue;
        }
        let (s, t) = (
            (low[axis] - a[axis]) / along,
            (high[axis] - a[axis]) / along,
        );
        from = from.max(s.min(t));
        to = to.min(s.max(t));
        if from > to {
            return false;
        }
    }
    true
}

/// A way found: where the vehicle stands along it, a tenth of a metre apart
/// at most, and how far it drives.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub poses: Vec<Pose>,
    pub length: f64,
}

struct Taken {
    pose: Pose,
    driven: f64,
    from: Option<usize>,
    /// The curvature and the signed length driven to get here.
    by: (f64, f64),
}

#[derive(PartialEq)]
struct Next {
    cost: f64,
    index: usize,
}

impl Eq for Next {}
impl PartialOrd for Next {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Next {
    // The least cost first, then the earliest taken up.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then(other.index.cmp(&self.index))
    }
}

type Key = (i64, i64, i64, bool);

fn key(pose: Pose, backwards: bool, grain: Grain) -> Key {
    let turn = pose.heading.rem_euclid(TAU) / TAU * f64::from(grain.headings);
    #[allow(clippy::cast_possible_truncation)] // Below `headings`.
    let heading = (turn.round() as i64) % i64::from(grain.headings);
    (
        cell(pose.at[0], grain.cell),
        cell(pose.at[1], grain.cell),
        heading,
        backwards,
    )
}

fn extent(rings: &[Vec<Point>]) -> Option<[Point; 2]> {
    rings.iter().flatten().fold(None, |held, point| {
        let [low, high] = held.unwrap_or([*point, *point]);
        Some([
            [low[0].min(point[0]), low[1].min(point[1])],
            [high[0].max(point[0]), high[1].max(point[1])],
        ])
    })
}

/// The points of a square grid inside `rings`, no more than about `most`.
fn spread(rings: &[Vec<Point>], step: f64, most: f64) -> Vec<Point> {
    let Some([low, high]) = extent(rings) else {
        return Vec::new();
    };
    let (wide, high) = (high[0] - low[0], high[1] - low[1]);
    let step = step.max((wide * high / most).sqrt());
    let steps = |span: f64| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = (span / step).ceil().max(1.0) as u32;
        (0..count).map(move |index| (f64::from(index) + 0.5) * span / f64::from(count))
    };
    steps(wide)
        .flat_map(|x| steps(high).map(move |y| [low[0] + x, low[1] + y]))
        .filter(|point| inside(rings, *point))
        .collect()
}

/// How far each cell of the ground lies from a goal, for a disc somewhat
/// narrower than the vehicle: what the search is led by, never a proof.
fn map(ground: &Ground, vehicle: &Vehicle, goal: &[Vec<Point>]) -> HashMap<(i64, i64), f64> {
    let half = 0.4 * vehicle.width;
    let free = |at: (i64, i64)| {
        #[allow(clippy::cast_precision_loss)] // Metres.
        let point = [at.0, at.1].map(|value| (value as f64 + 0.5) * MAP_CELL);
        let pose = Pose {
            at: point,
            heading: 0.0,
        };
        ground.clear(pose, (half, half, half)) && inside(&ground.rings, point)
    };
    let mut reached: HashMap<(i64, i64), f64> = HashMap::new();
    let mut open = BinaryHeap::new();
    let mut names: Vec<(i64, i64)> = Vec::new();
    for point in spread(goal, MAP_CELL / 2.0, 10_000.0) {
        let at = (cell(point[0], MAP_CELL), cell(point[1], MAP_CELL));
        if reached.insert(at, 0.0).is_none() {
            open.push(Next {
                cost: 0.0,
                index: names.len(),
            });
            names.push(at);
        }
    }
    while let Some(Next { cost, index }) = open.pop() {
        let at = names[index];
        if cost > reached[&at] || names.len() > MAP_CELLS {
            continue;
        }
        for (dx, dy) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ] {
            let to = (at.0 + dx, at.1 + dy);
            let step = if dx != 0 && dy != 0 {
                std::f64::consts::SQRT_2
            } else {
                1.0
            };
            let far = cost + step * MAP_CELL;
            if reached.get(&to).is_none_or(|held| far < *held) && free(to) {
                reached.insert(to, far);
                open.push(Next {
                    cost: far,
                    index: names.len(),
                });
                names.push(to);
            }
        }
    }
    reached
}

/// A way for `vehicle` over `ground` from where its middle lies in `start` to
/// where it lies in `goal`, facing any way at either, and driving forwards
/// only unless `reversing`; `None` where neither of two searches, of at most
/// `budget` positions each, finds one.
#[must_use]
pub fn find_way(
    vehicle: &Vehicle,
    ground: &Ground,
    start: &[Vec<Point>],
    goal: &[Vec<Point>],
    reversing: bool,
    budget: usize,
) -> Option<Way> {
    let far = map(ground, vehicle, goal);
    GRAINS.into_iter().find_map(|grain| {
        search(
            vehicle,
            ground,
            (start, goal),
            &far,
            reversing,
            budget,
            grain,
        )
    })
}

/// [`find_way`] looking as closely as `grain`, led by the distances `far`.
fn search(
    vehicle: &Vehicle,
    ground: &Ground,
    (start, goal): (&[Vec<Point>], &[Vec<Point>]),
    far: &HashMap<(i64, i64), f64>,
    reversing: bool,
    budget: usize,
    grain: Grain,
) -> Option<Way> {
    let ahead = |pose: Pose| {
        let middle = pose.middle(vehicle);
        far.get(&(cell(middle[0], MAP_CELL), cell(middle[1], MAP_CELL)))
            .copied()
    };
    let mut taken: Vec<Taken> = Vec::new();
    let mut open = BinaryHeap::new();
    let mut closed: HashSet<Key> = HashSet::new();
    let (front, behind) = vehicle.reaches();
    let off = (front - behind) / 2.0;
    for point in spread(start, 0.25, STARTS) {
        for step in 0..72_u32 {
            let heading = f64::from(step) * TAU / 72.0;
            let pose = Pose {
                at: [
                    point[0] - off * heading.cos(),
                    point[1] - off * heading.sin(),
                ],
                heading,
            };
            if !ground.holds(vehicle, pose) {
                continue;
            }
            if inside(goal, point) {
                return Some(Way {
                    poses: vec![pose],
                    length: 0.0,
                });
            }
            let Some(left) = ahead(pose) else { continue };
            open.push(Next {
                cost: 1.5 * left,
                index: taken.len(),
            });
            taken.push(Taken {
                pose,
                driven: 0.0,
                from: None,
                by: (0.0, 0.0),
            });
        }
    }
    let tightest = 1.0 / vehicle.rear_radius();
    let bends = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0].map(|share| share / 3.0 * tightest);
    let ways: &[f64] = if reversing { &[1.0, -1.0] } else { &[1.0] };
    while let Some(Next { index, .. }) = open.pop() {
        let (pose, driven, back) = {
            let held = &taken[index];
            (held.pose, held.driven, held.by.1 < 0.0)
        };
        if !closed.insert(key(pose, back, grain)) {
            continue;
        }
        if closed.len() > budget {
            return None;
        }
        for way in ways {
            for bend in bends {
                let by = way * grain.stride;
                let to = pose.driven(bend, by);
                if closed.contains(&key(to, by < 0.0, grain))
                    || !ground.sweeps(vehicle, pose, bend, by)
                {
                    continue;
                }
                // The middle may pass the goal on the way.
                let arrived = (1..=6)
                    .map(|part| by * f64::from(part) / 6.0)
                    .find(|part| inside(goal, pose.driven(bend, *part).middle(vehicle)));
                let by = arrived.unwrap_or(by);
                let to = pose.driven(bend, by);
                let driven = driven + by.abs();
                let next = Taken {
                    pose: to,
                    driven,
                    from: Some(index),
                    by: (bend, by),
                };
                if arrived.is_some() {
                    taken.push(next);
                    return Some(traced(&taken));
                }
                let Some(left) = ahead(to) else { continue };
                // Turning back and steering hard cost a little extra.
                let extra = 0.05 * (bend / tightest).abs() + if by < 0.0 { 0.5 } else { 0.0 };
                open.push(Next {
                    cost: driven + extra + 1.5 * left,
                    index: taken.len(),
                });
                taken.push(next);
            }
        }
    }
    None
}

/// The way to the last position taken up.
fn traced(taken: &[Taken]) -> Way {
    let mut stretches = Vec::new();
    let mut at = taken.len() - 1;
    while let Some(from) = taken[at].from {
        stretches.push((taken[from].pose, taken[at].by));
        at = from;
    }
    let mut poses = vec![taken[at].pose];
    for (pose, (bend, by)) in stretches.into_iter().rev() {
        poses.extend((1..=6).map(|part| pose.driven(bend, by * f64::from(part) / 6.0)));
    }
    Way {
        poses,
        length: taken[taken.len() - 1].driven,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// A car of the size bays are drawn for.
    fn car() -> Vehicle {
        Vehicle::try_new(4.74, 1.76, 2.7, 0.94, 5.85).unwrap()
    }

    fn rectangle(x: [f64; 2], y: [f64; 2]) -> Vec<Point> {
        vec![[x[0], y[0]], [x[1], y[0]], [x[1], y[1]], [x[0], y[1]]]
    }

    /// A lane from `[-30, 0]` along x round a left bend of `angle` between
    /// the radii `inner` and `outer`, and on straight for 30 m; with where it
    /// begins and ends.
    fn bend([inner, outer]: [f64; 2], angle: f64) -> (Vec<Point>, Vec<Point>, Vec<Point>) {
        let edge = |r: f64| {
            let mut points = vec![[-30.0, -r]];
            points.extend((0..=180).map(|step| {
                let a = angle * f64::from(step) / 180.0;
                [r * a.sin(), -r * a.cos()]
            }));
            let (sin, cos) = angle.sin_cos();
            points.push([r * sin + 30.0 * cos, -r * cos + 30.0 * sin]);
            points
        };
        let (near, far) = (edge(inner), edge(outer));
        let start = vec![near[0], far[0], [-20.0, -outer], [-20.0, -inner]];
        let (a, b) = (near[near.len() - 1], far[far.len() - 1]);
        let back = [10.0 * angle.cos(), 10.0 * angle.sin()];
        let end = vec![
            a,
            b,
            [b[0] - back[0], b[1] - back[1]],
            [a[0] - back[0], a[1] - back[1]],
        ];
        let mut ring = far;
        ring.extend(near.into_iter().rev());
        (ring, start, end)
    }

    /// Whether every pose of `way` lies on `ground` and follows the last one
    /// as the vehicle steers.
    fn check(vehicle: &Vehicle, ground: &Ground, way: &Way) {
        for pose in &way.poses {
            assert!(ground.holds(vehicle, *pose), "{pose:?}");
            for corner in pose.corners(vehicle) {
                assert!(inside(&ground.rings, corner), "{corner:?}");
            }
        }
        for pair in way.poses.windows(2) {
            let [a, b] = [pair[0], pair[1]];
            let far = (b.at[0] - a.at[0]).hypot(b.at[1] - a.at[1]);
            let turned = (b.heading - a.heading).abs();
            assert!(far <= 0.1001 && turned <= far * 1.0001 / vehicle.rear_radius() + 1e-9);
        }
    }

    /// Against the closed form: driving round at a constant radius `r` of the
    /// rear axle, the vehicle sweeps the ring from `r - width / 2` to the
    /// outer front corner's `hypot(r + width / 2, wheelbase + front)`; and no
    /// rectangle stands in a ring whose outer circle its outer corners pass.
    #[test]
    fn bends_are_passed_as_the_swept_widths_of_circles_say() {
        let vehicles = [
            car(),
            // A fire engine: 10 m long, 2.5 m wide, turning in 10.5 m.
            Vehicle::try_new(10.0, 2.5, 5.0, 1.5, 10.5).unwrap(),
        ];
        let (mut passed, mut stopped) = (0, 0);
        for vehicle in vehicles {
            let (ahead, _) = vehicle.reaches();
            for (inner, angles) in [
                (4.0, &[PI / 2.0][..]),
                (8.5, &[PI / 2.0, 0.9 * PI]),
                (20.0, &[PI / 2.0]),
            ] {
                // The radius that keeps to the inner edge, with 0.2 m to spare.
                let r = (inner + 0.2 + vehicle.width / 2.0).max(vehicle.rear_radius());
                let swept = (r + vehicle.width / 2.0).hypot(ahead) - inner;
                let fits = (inner + vehicle.width).hypot(vehicle.length / 2.0) - inner;
                for &angle in angles {
                    for wide in [
                        vehicle.width - 0.1,
                        f64::midpoint(vehicle.width, fits),
                        fits - 0.02,
                        swept + 0.6,
                        swept + 2.0,
                    ] {
                        let (ring, start, end) = bend([inner, inner + wide], angle);
                        let ground = Ground::new(vec![ring], &[]);
                        let way =
                            find_way(&vehicle, &ground, &[start], &[end], false, SEARCH_BUDGET);
                        let what = format!("{vehicle:?} {inner} {wide} {angle}");
                        if wide >= swept + 0.6 {
                            let way = way.unwrap_or_else(|| panic!("no way: {what}"));
                            check(&vehicle, &ground, &way);
                            passed += 1;
                        } else if wide < fits {
                            assert!(way.is_none(), "{what}");
                            stopped += 1;
                        }
                    }
                }
            }
        }
        assert!(passed == 16 && stopped >= 16, "{passed} {stopped}");
    }

    /// Into a bay beside an aisle: straight in from a wide one, only by
    /// backing up from a narrow one, and across no kerb.
    #[test]
    fn a_bay_is_reached_as_the_aisle_allows() {
        let lot = |aisle: f64| {
            // The aisle along x, one bay 2.5 m wide and 5 m deep above it.
            vec![
                [0.0, 0.0],
                [40.0, 0.0],
                [40.0, aisle],
                [21.25, aisle],
                [21.25, aisle + 5.0],
                [18.75, aisle + 5.0],
                [18.75, aisle],
                [0.0, aisle],
            ]
        };
        let find = |aisle: f64, reversing: bool, walls: &[[Point; 2]]| {
            let ground = Ground::new(vec![lot(aisle)], walls);
            let bay = rectangle([19.5, 20.5], [aisle + 2.3, aisle + 2.7]);
            let way = find_way(
                &car(),
                &ground,
                &[rectangle([2.5, 5.0], [0.0, aisle])],
                &[bay],
                reversing,
                SEARCH_BUDGET,
            );
            if let Some(way) = &way {
                check(&car(), &ground, way);
            }
            way.is_some()
        };
        assert!(find(8.0, false, &[]));
        assert!(!find(3.0, false, &[]));
        assert!(find(6.0, true, &[]));
        let kerb = [[18.75, 8.0], [21.25, 8.0]];
        assert!(!find(8.0, true, &[kerb]));
    }

    #[test]
    fn dimensions_that_contradict_each_other_are_refused() {
        assert!(Vehicle::try_new(4.0, 1.8, 3.0, 1.2, 6.0).is_err());
        assert!(Vehicle::try_new(4.7, 1.8, 2.7, 0.9, 2.8).is_err());
        assert!(Vehicle::try_new(4.7, 0.0, 2.7, 0.9, 6.0).is_err());
        assert!(Vehicle::try_new(4.7, 1.8, 2.7, -0.1, 6.0).is_err());
        assert!(Vehicle::try_new(f64::NAN, 1.8, 2.7, 0.9, 6.0).is_err());
    }
}
