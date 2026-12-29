//! The straight runs of a barrier, found in its plan.
//!
//! A run is a strip of plan along one of the barrier's own edges, so its
//! direction is the modelled one whatever way the building is turned. The
//! strip holding most of the barrier comes first, then the one holding most
//! of what is left. Runs meeting at an angle are carried on to the corner
//! their middles meet in.

use axiolid_core::Point3;

use crate::geometry::Triangle;

/// Half of how thick a barrier may be about its middle, in metres.
pub(super) const THICK: f64 = 0.3;

/// Half the width of the strip a run is first looked for in.
const STRIP: f64 = 0.06;

/// How far apart points of its edges are looked at.
const SPACING: f64 = 0.04;

/// Points closer than this are one.
const NEAR: f64 = 0.02;

/// Parts of a run farther apart than this are two runs.
pub(super) const BREAK: f64 = 0.5;

/// What is shorter than this is no run.
const SHORTEST: f64 = 0.3;

/// The most directions tried, and the most runs told.
const MOST_LINES: usize = 160;
const MOST_RUNS: usize = 64;

type Plan = [f64; 2];

/// One straight run: `u` along it, `n` across it, both level unit vectors.
#[derive(Clone, Debug)]
pub(super) struct Run {
    pub(super) origin: Plan,
    pub(super) u: Plan,
    pub(super) n: Plan,
    pub(super) from: f64,
    pub(super) to: f64,
    /// Whether each end meets another run.
    pub(super) corner: [bool; 2],
    /// How much farther than its body each end may lie off: where two runs
    /// meet at a flat angle, far.
    pub(super) spread: [f64; 2],
}

fn dot(a: Plan, b: Plan) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn less(a: Plan, b: Plan) -> Plan {
    [a[0] - b[0], a[1] - b[1]]
}

impl Run {
    /// Along the run, across it, and the height.
    pub(super) fn local(&self, point: &Point3) -> [f64; 3] {
        let [s, y] = self.plan([point.x, point.y]);
        [s, y, point.z]
    }

    fn plan(&self, point: Plan) -> Plan {
        let off = less(point, self.origin);
        [dot(off, self.u), dot(off, self.n)]
    }

    pub(super) fn world(&self, [s, y, z]: [f64; 3]) -> [f64; 3] {
        [
            self.origin[0] + self.u[0] * s + self.n[0] * y,
            self.origin[1] + self.u[1] * s + self.n[1] * y,
            z,
        ]
    }

    /// How far a plan point lies from the run.
    pub(super) fn off(&self, point: Plan) -> f64 {
        let [s, y] = self.plan(point);
        (self.from - s).max(s - self.to).max(0.0).hypot(y)
    }

    fn shift(&mut self, y: f64) {
        self.origin = [
            self.origin[0] + self.n[0] * y,
            self.origin[1] + self.n[1] * y,
        ];
    }
}

/// The runs of a barrier, and the points of it in none.
pub(super) struct Runs {
    pub(super) runs: Vec<Run>,
    pub(super) left: Vec<Plan>,
}

/// Points of `triangles`' edges in plan, none nearer to another than
/// [`NEAR`].
fn points(triangles: &[Triangle]) -> Vec<Plan> {
    let mut found: Vec<Plan> = Vec::new();
    let mut held: std::collections::HashMap<(i64, i64), Vec<usize>> =
        std::collections::HashMap::new();
    #[allow(clippy::cast_possible_truncation)]
    let cell = |point: Plan| {
        (
            (point[0] / NEAR).floor() as i64,
            (point[1] / NEAR).floor() as i64,
        )
    };
    let mut add = |point: Plan| {
        let (x, y) = cell(point);
        let near = (-1..=1).any(|i| {
            (-1..=1).any(|j| {
                held.get(&(x + i, y + j)).is_some_and(|within| {
                    within.iter().any(|index| {
                        let off = less(found[*index], point);
                        dot(off, off) < NEAR * NEAR
                    })
                })
            })
        });
        if !near {
            held.entry((x, y)).or_default().push(found.len());
            found.push(point);
        }
    };
    for triangle in triangles {
        for index in 0..3 {
            let (a, b) = (triangle[index], triangle[(index + 1) % 3]);
            let count = ((b.x - a.x).hypot(b.y - a.y) / SPACING).ceil().max(1.0);
            let mut step = 0.0;
            while step < count {
                let share = step / count;
                add([a.x + (b.x - a.x) * share, a.y + (b.y - a.y) * share]);
                step += 1.0;
            }
        }
    }
    found
}

/// A line a run may follow, and how much edge lies on it.
struct Guide {
    origin: Plan,
    u: Plan,
    weight: f64,
}

/// The lines of the longest edges, then those of the hull.
fn guides(triangles: &[Triangle], points: &[Plan]) -> Vec<Guide> {
    let mut edges: Vec<(f64, Plan, Plan)> = triangles
        .iter()
        .flat_map(|triangle| {
            (0..3).map(|index| {
                let (a, b) = (triangle[index], triangle[(index + 1) % 3]);
                ([a.x, a.y], [b.x, b.y])
            })
        })
        .chain({
            let hull = crate::planar::hull_of(points.iter().map(|p| (p[0], p[1])).collect());
            let next = hull.clone().into_iter().cycle().skip(1);
            hull.into_iter()
                .zip(next)
                .map(|(a, b)| ([a.0, a.1], [b.0, b.1]))
                .collect::<Vec<_>>()
        })
        .map(|(a, b)| {
            let off = less(b, a);
            (off[0].hypot(off[1]), a, b)
        })
        .filter(|edge| edge.0 >= NEAR)
        .collect();
    edges.sort_by(|p, q| q.0.total_cmp(&p.0));
    let mut found: Vec<Guide> = Vec::new();
    for (long, a, b) in edges {
        let u = [(b[0] - a[0]) / long, (b[1] - a[1]) / long];
        let middle = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])];
        let same = found.iter_mut().find(|guide| {
            (guide.u[0] * u[1] - guide.u[1] * u[0]).abs() <= 3.0e-3 && {
                let off = less(middle, guide.origin);
                (guide.u[0] * off[1] - guide.u[1] * off[0]).abs() <= 0.01
            }
        });
        if let Some(guide) = same {
            guide.weight += long;
        } else if found.len() < MOST_LINES {
            found.push(Guide {
                origin: middle,
                u,
                weight: long,
            });
        }
    }
    found
}

/// The longest part of `along` without a break: how much of it is occupied,
/// and where it begins and ends.
fn longest(mut along: Vec<f64>) -> Option<(f64, f64, f64)> {
    along.sort_by(f64::total_cmp);
    let mut best: Option<(f64, f64, f64)> = None;
    let (mut from, mut last, mut held) = (*along.first()?, *along.first()?, 0.0);
    for s in along.into_iter().chain([f64::INFINITY]) {
        if s - last > BREAK {
            if best.is_none_or(|best| held > best.0) {
                best = Some((held, from, last));
            }
            (from, held) = (s, 0.0);
        } else {
            held += (s - last).min(2.0 * SPACING);
        }
        last = s;
    }
    best
}

/// The runs of the body of `triangles`.
pub(super) fn runs(triangles: &[Triangle]) -> Runs {
    let mut left = points(triangles);
    let guides = guides(triangles, &left);
    let mut found: Vec<Run> = Vec::new();
    while found.len() < MOST_RUNS {
        let mut best: Option<(f64, f64, Run)> = None;
        for guide in &guides {
            let mut run = Run {
                origin: guide.origin,
                u: guide.u,
                n: [-guide.u[1], guide.u[0]],
                from: 0.0,
                to: 0.0,
                corner: [false; 2],
                spread: [1.0; 2],
            };
            let along = left
                .iter()
                .map(|point| run.plan(*point))
                .filter(|[_, y]| y.abs() <= STRIP)
                .map(|[s, _]| s)
                .collect();
            let Some((held, from, to)) = longest(along) else {
                continue;
            };
            (run.from, run.to) = (from, to);
            if to - from >= SHORTEST
                && best.as_ref().is_none_or(|(most, weight, _)| {
                    held > most + SPACING || (held > most - SPACING && guide.weight > *weight)
                })
            {
                best = Some((held, guide.weight, run));
            }
        }
        let Some((_, _, run)) = best else {
            break;
        };
        let before = left.len();
        left.retain(|point| {
            let [s, y] = run.plan(*point);
            y.abs() > STRIP || s < run.from - NEAR || s > run.to + NEAR
        });
        if left.len() == before {
            break;
        }
        found.push(run);
    }
    let mut found = joined(found);
    for run in &mut found {
        straighten(run, triangles);
    }
    let every: Vec<Plan> = triangles
        .iter()
        .flatten()
        .map(|point| [point.x, point.y])
        .collect();
    for index in 0..found.len() {
        centre(&mut found, index, &every);
    }
    corners(&mut found);
    left.retain(|point| found.iter().all(|run| run.off(*point) > THICK));
    Runs { runs: found, left }
}

/// Runs lying beside one another, the two faces of a wall, as one.
fn joined(runs: Vec<Run>) -> Vec<Run> {
    let mut found: Vec<Run> = Vec::new();
    for run in runs {
        let ends = [run.from, run.to].map(|s| {
            let [x, y, _] = run.world([s, 0.0, 0.0]);
            [x, y]
        });
        let host = found.iter_mut().find(|held| {
            let [[a, ya], [b, yb]] = ends.map(|end| held.plan(end));
            let shared = a.max(b).min(held.to) - a.min(b).max(held.from);
            ya.abs().max(yb.abs()) <= 2.0 * THICK - STRIP && shared >= 0.5 * (b - a).abs()
        });
        match host {
            Some(held) => {
                let along = ends.map(|end| held.plan(end)[0]);
                held.from = held.from.min(along[0]).min(along[1]);
                held.to = held.to.max(along[0]).max(along[1]);
            }
            None => found.push(run),
        }
    }
    found
}

/// Turns a run the way most of the edges along it go exactly: the edges it
/// was found by may be the diagonals of a rail's faces.
fn straighten(run: &mut Run, triangles: &[Triangle]) {
    let mut ways: Vec<(Plan, f64, f64)> = Vec::new();
    for triangle in triangles {
        for index in 0..3 {
            let (a, b) = (triangle[index], triangle[(index + 1) % 3]);
            let (p, q) = (run.plan([a.x, a.y]), run.plan([b.x, b.y]));
            let (p, q) = if p[0] <= q[0] { (p, q) } else { (q, p) };
            let off = less(q, p);
            if off[0] < 2.0 * NEAR
                || off[1].abs() > 0.05 * off[0]
                || p[1].abs().max(q[1].abs()) > THICK
                || q[0] < run.from
                || p[0] > run.to
            {
                continue;
            }
            let slope = off[1] / off[0];
            let full = ways.len() >= 512;
            match ways.iter_mut().find(|(way, _, _)| {
                (way[1] / way[0] - slope).abs() <= 1.0e-6 + 1.0e-8 / off[0].min(way[0])
            }) {
                Some((way, weight, longest)) => {
                    *weight += off[0];
                    if off[0] > *longest {
                        (*way, *longest) = (off, off[0]);
                    }
                }
                None if full => {}
                None => ways.push((off, off[0], off[0])),
            }
        }
    }
    let Some((way, _, _)) = ways.into_iter().max_by(|p, q| p.1.total_cmp(&q.1)) else {
        return;
    };
    let long = way[0].hypot(way[1]);
    let (along, across) = (way[0] / long, way[1] / long);
    let u = [0, 1].map(|axis| run.u[axis] * along + run.n[axis] * across);
    // About its middle, so that it still lies over what it holds.
    let middle = f64::midpoint(run.from, run.to);
    let [x, y, _] = run.world([middle, 0.0, 0.0]);
    let half = f64::midpoint(run.to, -run.from);
    (run.origin, run.u, run.n) = ([x, y], u, [-u[1], u[0]]);
    (run.from, run.to) = (-half, half);
}

/// Moves a run to the middle of what lies about it.
fn centre(runs: &mut [Run], index: usize, every: &[Plan]) {
    let run = &runs[index];
    let mut across = (f64::INFINITY, f64::NEG_INFINITY);
    for point in every {
        let [s, y] = run.plan(*point);
        if s < run.from - NEAR || s > run.to + NEAR || y.abs() > 2.0 * THICK {
            continue;
        }
        // What another run holds is that one's.
        if runs
            .iter()
            .enumerate()
            .any(|(other, run)| other != index && run.off(*point) < 2.0 * STRIP)
        {
            continue;
        }
        across = (across.0.min(y), across.1.max(y));
    }
    if across.0 <= across.1 {
        runs[index].shift(f64::midpoint(across.0, across.1));
    }
    // To its very ends, which the points looked at only come near.
    let run = &mut runs[index];
    let (from, to) = (run.from - 2.0 * NEAR, run.to + 2.0 * NEAR);
    for point in every {
        let [s, y] = run.plan(*point);
        if from <= s && s <= to && y.abs() <= THICK {
            run.from = run.from.min(s);
            run.to = run.to.max(s);
        }
    }
}

/// Carries runs meeting at an angle on to where they meet.
fn corners(runs: &mut [Run]) {
    let mut ends: Vec<(usize, usize, f64, f64)> = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        for (end, at) in [run.from, run.to].into_iter().enumerate() {
            let mut nearest: Option<(f64, f64, f64)> = None;
            for (_, held) in runs.iter().enumerate().filter(|(other, _)| *other != index) {
                let turned = run.u[0] * held.u[1] - run.u[1] * held.u[0];
                if turned.abs() < 0.05 {
                    continue;
                }
                let off = less(held.origin, run.origin);
                let s = (off[0] * held.u[1] - off[1] * held.u[0]) / turned;
                let [x, y, _] = run.world([s, 0.0, 0.0]);
                let far = (s - at).abs().max(held.off([x, y]));
                if far <= THICK && nearest.is_none_or(|(least, ..)| far < least) {
                    nearest = Some((far, s, turned.abs()));
                }
            }
            if let Some((_, s, turned)) = nearest {
                ends.push((index, end, s, turned));
            }
        }
    }
    for (index, end, s, turned) in ends {
        let run = &mut runs[index];
        run.corner[end] = true;
        run.spread[end] = 2.0 / turned;
        if end == 0 {
            run.from = s;
        } else {
            run.to = s;
        }
    }
    // Along the barrier rather than by how much of it each holds.
    for run in runs.iter_mut().filter(|run| run.from > run.to) {
        (run.from, run.to) = (run.to, run.from);
    }
}
