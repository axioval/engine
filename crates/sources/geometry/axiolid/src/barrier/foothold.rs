//! The parts of a run one can stand on.
//!
//! Faces looking up that share edges are one ledge, the whole upper half of a
//! round rail included, so its depth is the rail's. Across the run, at every
//! place where anything begins or ends, the ledge is as deep as its longest
//! part free of what stands on it: solids are looked for just above it, at the
//! top of the room a foot needs and between.

use std::collections::BTreeMap;

use axioval_engine::Foothold;

use super::profile::{distinct, over};
use super::runs::THICK;
use super::{Corners, Scene, Stretch, outward, rise};
use crate::shell::root;

/// The least a face of a ledge rises, for its normal's length one.
const LEAST_RISE: f64 = 0.02;

/// How far above a ledge what stands on it is looked for first, in metres.
const JUST_ABOVE: f64 = 1.0e-3;

/// The length of the pieces of the run triangles are kept by, in metres.
const BUCKET: f64 = 0.05;

struct Ledge {
    faces: Vec<Corners>,
    /// Its flattest face's rise, and how it runs along the barrier.
    flattest: f64,
    slope: f64,
}

/// The barrier's solids, kept by where along the run they lie.
struct Solids {
    from: f64,
    buckets: Vec<Vec<(usize, Corners)>>,
}

impl Solids {
    fn new(scene: &Scene, stretch: &Stretch) -> Self {
        let mut part_of = vec![usize::MAX; scene.barrier.len()];
        for (index, part) in scene.parts.iter().enumerate() {
            for triangle in &part.triangles {
                // An open part holds no inside: it only parts a ledge.
                part_of[*triangle] = if part.closed { index } else { usize::MAX };
            }
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = ((stretch.to - stretch.from) / BUCKET).ceil().max(1.0) as usize;
        let mut solids = Self {
            from: stretch.from,
            buckets: vec![Vec::new(); count],
        };
        for (index, corners) in &stretch.near {
            let along = corners.map(|corner| corner[0]);
            let low = along.into_iter().fold(f64::INFINITY, f64::min);
            let high = along.into_iter().fold(f64::NEG_INFINITY, f64::max);
            if high < stretch.from || low > stretch.to {
                continue;
            }
            for bucket in solids.bucket(low)..=solids.bucket(high) {
                solids.buckets[bucket].push((part_of[*index], *corners));
            }
        }
        solids
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn bucket(&self, s: f64) -> usize {
        (((s - self.from) / BUCKET).max(0.0) as usize).min(self.buckets.len() - 1)
    }

    /// What of the line across the run at `s` and height `z` is taken.
    fn taken(&self, s: f64, z: f64, found: &mut Vec<(f64, f64)>) {
        let mut met: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
        for (part, corners) in &self.buckets[self.bucket(s)] {
            let seen = corners.map(|corner| [corner[0] - s, corner[2] - z]);
            let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
            let shares = [0, 1, 2].map(|index| cross(seen[(index + 1) % 3], seen[(index + 2) % 3]));
            let whole: f64 = shares.iter().sum();
            let one_side = shares.iter().all(|share| *share >= 0.0)
                || shares.iter().all(|share| *share <= 0.0);
            if whole.abs() > 1.0e-14 && one_side {
                let y = shares
                    .iter()
                    .zip(corners)
                    .map(|(share, corner)| share * corner[1])
                    .sum::<f64>()
                    / whole;
                met.entry(*part).or_default().push(y);
            }
        }
        for (part, mut across) in met {
            across.sort_by(f64::total_cmp);
            if part == usize::MAX {
                found.extend(across.into_iter().map(|y| (y, y)));
                continue;
            }
            // Two triangles share the edge the line may pass: one crossing.
            across.dedup_by(|next, held| *next - *held <= 1.0e-9);
            if across.len() % 2 == 1 {
                found.push((across[0], across[across.len() - 1]));
            } else {
                found.extend(across.chunks(2).map(|pair| (pair[0], pair[1])));
            }
        }
    }
}

/// What the line across the run at `s` meets of a ledge: its parts, and its
/// greatest height.
fn across(ledge: &Ledge, s: f64) -> Option<(Vec<(f64, f64)>, f64)> {
    let mut found: Vec<(f64, f64)> = Vec::new();
    let mut crest = f64::NEG_INFINITY;
    for corners in &ledge.faces {
        let mut ends: Option<(f64, f64)> = None;
        for index in 0..3 {
            let (p, q) = (corners[index], corners[(index + 1) % 3]);
            if (p[0] < s) == (q[0] < s) {
                continue;
            }
            let share = (s - p[0]) / (q[0] - p[0]);
            let y = p[1] + (q[1] - p[1]) * share;
            crest = crest.max(p[2] + (q[2] - p[2]) * share);
            ends = Some(ends.map_or((y, y), |(low, high)| (low.min(y), high.max(y))));
        }
        found.extend(ends);
    }
    found.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut whole: Vec<(f64, f64)> = Vec::new();
    for (low, high) in found {
        match whole.last_mut() {
            Some(last) if low - last.1 <= 1.0e-8 => last.1 = last.1.max(high),
            _ => whole.push((low, high)),
        }
    }
    (!whole.is_empty()).then_some((whole, crest))
}

/// The longest part of `parts` clear of `taken`.
fn longest(parts: &[(f64, f64)], mut taken: Vec<(f64, f64)>) -> f64 {
    taken.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut most = 0.0_f64;
    for (low, high) in parts {
        let mut from = *low;
        for (a, b) in &taken {
            if *b <= from {
                continue;
            }
            most = most.max(a.min(*high) - from);
            from = from.max(*b);
        }
        most = most.max(high - from);
    }
    most
}

fn ledges(scene: &Scene, stretch: &Stretch, steepest: f64) -> Vec<Ledge> {
    let mut turned: Vec<Option<f64>> = vec![None; scene.barrier.len()];
    for part in &scene.parts {
        let outward = outward(&scene.barrier, part);
        for index in &part.triangles {
            turned[*index] = Some(rise(&scene.barrier[*index], outward));
        }
    }
    let kept: Vec<(usize, Corners, f64, f64)> = stretch
        .near
        .iter()
        .filter_map(|(index, corners)| {
            let up = turned[*index].filter(|up| *up > LEAST_RISE)?;
            if corners.iter().all(|corner| corner[1] > THICK)
                || corners.iter().all(|corner| corner[1] < -THICK)
            {
                return None;
            }
            let [a, b, c] = corners;
            let [first, second] = [b, c].map(|end| [end[0] - a[0], end[1] - a[1], end[2] - a[2]]);
            let level = first[0] * second[1] - first[1] * second[0];
            let slope = (first[2] * second[1] - first[1] * second[2]) / level;
            (slope.is_finite() && slope.abs() <= steepest.tan())
                .then_some((*index, *corners, up, slope))
        })
        .collect();
    // Joined over the edges two of them share.
    let mut parent: Vec<usize> = (0..kept.len()).collect();
    let mut edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for (slot, (index, ..)) in kept.iter().enumerate() {
        let corners = scene.welded[*index];
        for side in 0..3 {
            let (a, b) = (corners[side], corners[(side + 1) % 3]);
            if let Some(other) = edges.insert((a.min(b), a.max(b)), slot) {
                let (p, q) = (root(&mut parent, other), root(&mut parent, slot));
                parent[q] = p;
            }
        }
    }
    let mut found: BTreeMap<usize, (Ledge, f64)> = BTreeMap::new();
    for (slot, (_, corners, up, slope)) in kept.into_iter().enumerate() {
        let (ledge, area) = found.entry(root(&mut parent, slot)).or_insert((
            Ledge {
                faces: Vec::new(),
                flattest: 0.0,
                slope: 0.0,
            },
            0.0,
        ));
        let [a, b, c] = corners;
        let own = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
        ledge.faces.push(corners);
        ledge.flattest = ledge.flattest.max(up);
        ledge.slope += slope * own;
        *area += own;
    }
    found
        .into_values()
        .filter(|(ledge, _)| ledge.flattest >= steepest.cos() - 1.0e-9)
        .map(|(ledge, area)| Ledge {
            slope: ledge.slope / area,
            ..ledge
        })
        .collect()
}

pub(super) fn footholds(
    scene: &Scene,
    stretch: &Stretch,
    band: (f64, f64),
    (room, depth, steepest): (f64, f64, f64),
) -> Vec<Foothold> {
    let off = scene.off;
    let high_off = off + scene.surface_off;
    let solids = Solids::new(scene, stretch);
    // Within a corner both runs' rails lie across one another.
    let half = stretch.half();
    let from = stretch.from + if stretch.run.corner[0] { half } else { 0.0 };
    let to = stretch.to - if stretch.run.corner[1] { half } else { 0.0 };
    let mut found = Vec::new();
    for ledge in ledges(scene, stretch, steepest) {
        let points = || ledge.faces.iter().flatten();
        let bound = |axis: usize| {
            points().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
                (low.min(p[axis]), high.max(p[axis]))
            })
        };
        let (along, up) = (bound(0), bound(2));
        let (low, high) = (along.0.max(from), along.1.min(to));
        if low >= high {
            continue;
        }
        let mut places: Vec<f64> = points().map(|p| p[0]).collect();
        for bucket in &solids.buckets[solids.bucket(low)..=solids.bucket(high)] {
            for (_, corners) in bucket {
                if corners.iter().any(|corner| corner[2] >= up.0)
                    && corners.iter().any(|corner| corner[2] <= up.1 + room)
                {
                    places.extend(corners.iter().map(|corner| corner[0]));
                }
            }
        }
        places.extend(stretch.floor.iter().flat_map(|line| [line.a, line.b]));
        places.retain(|s| low < *s && *s < high);
        places.extend([low, high]);
        let mut current: Option<(f64, Held)> = None;
        for pair in distinct(places).windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let inside = 1.0e-4 * (b - a);
            let held = [a + inside, f64::midpoint(a, b), b - inside]
                .into_iter()
                .filter_map(|s| {
                    let floor = over(&stretch.floor, s)?.at(s);
                    let (parts, crest) = across(&ledge, s)?;
                    let mut taken = Vec::new();
                    for above in [JUST_ABOVE, room / 2.0, room] {
                        solids.taken(s, crest + above, &mut taken);
                    }
                    let deep = longest(&parts, taken);
                    Some(Held {
                        depth: deep,
                        low: crest - floor,
                        high: crest - floor,
                        at: [s, crest],
                        ends: [[s, crest]; 2],
                        to: b,
                    })
                })
                .reduce(Held::and)
                .map(|held| held.reaching(a, b))
                .filter(|held| held.depth >= depth - 2.0 * off - 1.0e-9);
            match (held, &mut current) {
                (Some(held), Some((_, last))) if a - last.to <= super::profile::ROUNDING => {
                    *last = last.and(held);
                }
                (Some(held), current) => {
                    found.extend(current.take().map(|held| (ledge.slope, held)));
                    *current = Some((a, held));
                }
                (None, current) => {
                    found.extend(current.take().map(|held| (ledge.slope, held)));
                }
            }
        }
        found.extend(current.map(|held| (ledge.slope, held)));
    }
    found.sort_by(|(_, (p, a)), (_, (q, b))| p.total_cmp(q).then(a.low.total_cmp(&b.low)));
    found
        .into_iter()
        .filter(|(_, (_, held))| {
            held.high + high_off > band.0 + 1.0e-6 && held.low - high_off < band.1 - 1.0e-6
        })
        .map(|(slope, (from, held))| {
            let spread = |value: f64, by: f64| ((value - by).max(0.0), value + by);
            Foothold {
                depth: spread(held.depth, 2.0 * off),
                length: spread(held.to - from, 2.0 * off),
                lowest: (held.low - high_off, held.low + high_off),
                highest: (held.high - high_off, held.high + high_off),
                slope: slope.abs().atan(),
                certain: held.depth - 2.0 * off >= depth - 1.0e-9
                    && held.high - high_off > band.0
                    && held.low + high_off < band.1,
                at: scene.place(&stretch.run, [held.at[0], 0.0, held.at[1]]),
                ends: held
                    .ends
                    .map(|[s, z]| scene.place(&stretch.run, [s, 0.0, z])),
            }
        })
        .collect()
}

/// A stretch of a ledge deep enough: its greatest depth and where, its least
/// and greatest height, and how far it goes.
#[derive(Clone, Copy)]
struct Held {
    depth: f64,
    low: f64,
    high: f64,
    at: [f64; 2],
    /// The first and the last place of it.
    ends: [[f64; 2]; 2],
    to: f64,
}

impl Held {
    fn and(self, other: Self) -> Self {
        Self {
            depth: self.depth.max(other.depth),
            low: self.low.min(other.low),
            high: self.high.max(other.high),
            at: if other.depth > self.depth + 1.0e-9 {
                other.at
            } else {
                self.at
            },
            ends: [self.ends[0], other.ends[1]],
            to: other.to,
        }
    }

    /// Its ends carried on from the places just inside `from` and `to`, between
    /// which it goes straight.
    fn reaching(mut self, from: f64, to: f64) -> Self {
        let [[p, low], [q, high]] = self.ends;
        let steep = if q > p { (high - low) / (q - p) } else { 0.0 };
        self.ends = [
            [from, low + steep * (from - p)],
            [to, high + steep * (to - q)],
        ];
        self
    }
}
