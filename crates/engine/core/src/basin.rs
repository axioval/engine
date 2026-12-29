//! The water a surface holds with what stands round it and on it (#641).
//!
//! Over each place of the plan water comes to rest on the lowest surface that
//! looks up and has nothing standing on it: the floor of a bund, the sill of an
//! opening in its wall, the top of the wall. Whether something stands there is
//! told by the faces above: a place just over a surface lies in a body where the
//! tops above it outnumber the undersides, an underside resting on the surface
//! not counted. The surfaces are cut into convex pieces along each other's
//! edges, so nothing is sampled.
//!
//! Between two pieces that share an edge water passes at the higher of the two
//! where that is lowest, and off the plan over its edge. The level it stands at
//! over a piece is the lowest of all ways out, each as high as its highest
//! passage. What stands or hangs in the water takes its own volume of it.

use crate::facing::{self, NO_AREA, P2, P3, area, edges, middle, turned};

type Face = [P3; 3];

/// Heights and lengths below this are rounding, in metres.
const NOTHING: f64 = 1.0e-9;

/// The most cuts of one piece by another.
const MOST: usize = 5_000_000;

/// Water standing at one level.
#[derive(Clone, Debug, PartialEq)]
pub struct Basin {
    /// How high its surface lies.
    pub level: f64,
    /// How much it is, in cubic metres.
    pub volume: f64,
    /// The greatest depth, and the area it covers.
    pub depth: f64,
    pub area: f64,
    /// Where it runs over, `None` where a level was asked for and it does not.
    pub overflow: Option<P2>,
    /// How far round it is, by which its volume may be off where the bodies
    /// are.
    pub round: f64,
}

/// A face in plan, anticlockwise, and its height as an even function of the
/// place.
#[derive(Clone)]
struct Sheet {
    ring: Vec<P2>,
    height: [f64; 3],
    up: bool,
}

impl Sheet {
    fn of(face @ [first, second, third]: &Face) -> Option<Self> {
        let less = |p: &P3, q: &P3| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
        let (one, other) = (less(second, first), less(third, first));
        let normal = [
            one[1] * other[2] - one[2] * other[1],
            one[2] * other[0] - one[0] * other[2],
            one[0] * other[1] - one[1] * other[0],
        ];
        let size = (normal[0].powi(2) + normal[1].powi(2) + normal[2].powi(2)).sqrt();
        if normal[2].abs() <= 1.0e-9 * size || normal[2].abs() <= NO_AREA {
            return None;
        }
        let (x, y) = (-normal[0] / normal[2], -normal[1] / normal[2]);
        let ring = tidy(turned(face.map(|p| [p[0], p[1]]).to_vec()));
        if ring.is_empty() {
            return None;
        }
        Some(Self {
            ring,
            height: [x, y, first[2] - x * first[0] - y * first[1]],
            up: normal[2] > 0.0,
        })
    }

    fn at(&self, [x, y]: P2) -> f64 {
        self.height[0] * x + self.height[1] * y + self.height[2]
    }
}

fn bounds(ring: &[P2]) -> [P2; 2] {
    ring.iter().fold(
        [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]],
        |[low, high], p| {
            [
                [low[0].min(p[0]), low[1].min(p[1])],
                [high[0].max(p[0]), high[1].max(p[1])],
            ]
        },
    )
}

fn apart([low, high]: [P2; 2], [its_low, its_high]: [P2; 2], by: f64) -> bool {
    (0..2).any(|axis| low[axis] > its_high[axis] + by || its_low[axis] > high[axis] + by)
}

/// Corners nearer to one another than this are one, and a piece narrower is
/// none: the way between two such corners is rounding, and cutting along it
/// would leave splinters.
const ONE_PLACE: f64 = 1.0e-7;

/// A ring without corners that lie at one place, empty where it has no width.
fn tidy(ring: Vec<P2>) -> Vec<P2> {
    let near = |a: P2, b: P2| (a[0] - b[0]).hypot(a[1] - b[1]) <= ONE_PLACE;
    let mut kept: Vec<P2> = Vec::with_capacity(ring.len());
    for corner in ring {
        if kept.last().is_none_or(|last| !near(*last, corner)) {
            kept.push(corner);
        }
    }
    while kept.len() > 1 && near(kept[0], kept[kept.len() - 1]) {
        kept.pop();
    }
    let round: f64 = edges(&kept)
        .map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1]))
        .sum();
    if kept.len() < 3 || area(&kept) <= NO_AREA.max(0.5 * ONE_PLACE * round) {
        Vec::new()
    } else {
        kept
    }
}

fn clip(ring: &[P2], height: impl Fn(&P2) -> f64) -> Vec<P2> {
    tidy(facing::clip(ring, height))
}

fn both(one: &[P2], other: &[P2]) -> Vec<P2> {
    tidy(facing::both(one, other))
}

fn without(ring: &[P2], other: &[P2]) -> Vec<Vec<P2>> {
    facing::without(ring, other)
        .into_iter()
        .map(tidy)
        .filter(|part| !part.is_empty())
        .collect()
}

/// Counts cuts against [`MOST`].
struct Budget(usize);

impl Budget {
    fn take(&mut self) -> Option<()> {
        self.0 += 1;
        (self.0 <= MOST).then_some(())
    }
}

/// Where water may rest: the pieces of the surfaces looking up that nothing
/// stands on, the lowest over each place.
fn floors(sheets: &[Sheet], joint: f64) -> Option<Vec<Sheet>> {
    let mut budget = Budget(0);
    let boxes: Vec<[P2; 2]> = sheets.iter().map(|sheet| bounds(&sheet.ring)).collect();
    let mut free: Vec<Sheet> = Vec::new();
    for (index, sheet) in sheets.iter().enumerate().filter(|(_, sheet)| sheet.up) {
        let mut pieces: Vec<(Vec<P2>, i32)> = vec![(sheet.ring.clone(), 0)];
        for (other, over) in sheets.iter().enumerate() {
            if other == index || apart(boxes[index], boxes[other], 0.0) {
                continue;
            }
            let mut cut = Vec::new();
            for (piece, count) in pieces {
                budget.take()?;
                let shared = both(&piece, &over.ring);
                let above = clip(&shared, |p| over.at(*p) - sheet.at(*p) - joint);
                if area(&above) <= NO_AREA {
                    cut.push((piece, count));
                    continue;
                }
                cut.extend(
                    without(&piece, &above)
                        .into_iter()
                        .map(|part| (part, count)),
                );
                cut.push((above, count + if over.up { 1 } else { -1 }));
            }
            pieces = cut;
        }
        free.extend(
            pieces
                .into_iter()
                .filter(|(ring, count)| *count <= 0 && area(ring) > NO_AREA)
                .map(|(ring, _)| Sheet {
                    ring,
                    ..sheet.clone()
                }),
        );
    }
    let boxes: Vec<[P2; 2]> = free.iter().map(|sheet| bounds(&sheet.ring)).collect();
    let mut lowest = Vec::new();
    for (index, sheet) in free.iter().enumerate() {
        let mut pieces = vec![sheet.ring.clone()];
        for (other, under) in free.iter().enumerate() {
            if other == index || apart(boxes[index], boxes[other], 0.0) {
                continue;
            }
            let mut left = Vec::new();
            for piece in pieces {
                budget.take()?;
                let shared = both(&piece, &under.ring);
                // Of two in one place the first is kept.
                let by = if other < index { NOTHING } else { -NOTHING };
                let hidden = clip(&shared, |p| sheet.at(*p) - under.at(*p) + by);
                if area(&hidden) <= NO_AREA {
                    left.push(piece);
                } else {
                    left.extend(without(&piece, &hidden));
                }
            }
            pieces = left;
        }
        lowest.extend(
            pieces
                .into_iter()
                .filter(|ring| area(ring) > NO_AREA)
                .map(|ring| Sheet {
                    ring,
                    ..sheet.clone()
                }),
        );
    }
    Some(lowest)
}

/// A way for water from one piece to another, or off the plan: how high it must
/// stand to take it, and where that is.
struct Passage {
    from: usize,
    to: Option<usize>,
    height: f64,
    at: P2,
}

/// The lowest of the higher of two even heights between two places.
fn lowest(ends: [P2; 2], heights: impl Fn(P2) -> [f64; 2]) -> (f64, P2) {
    let [first, last] = ends.map(&heights);
    let higher = |[one, other]: [f64; 2]| one.max(other);
    let mut best = if higher(first) <= higher(last) {
        (higher(first), ends[0])
    } else {
        (higher(last), ends[1])
    };
    let (from, to) = (first[0] - first[1], last[0] - last[1]);
    if (from > 0.0) != (to > 0.0) {
        let share = from / (from - to);
        let at = [0, 1].map(|axis| (ends[1][axis] - ends[0][axis]).mul_add(share, ends[0][axis]));
        let height = heights(at)[0];
        if height < best.0 {
            best = (height, at);
        }
    }
    best
}

/// The stretch of an edge another runs along within `joint`, by how far along
/// it.
fn beside([a, b]: [P2; 2], other: [P2; 2], joint: f64) -> Option<(f64, f64)> {
    let way = [b[0] - a[0], b[1] - a[1]];
    let length = way[0].hypot(way[1]);
    let along = way.map(|part| part / length);
    let place = |p: P2| {
        let off = [p[0] - a[0], p[1] - a[1]];
        (
            off[0] * along[0] + off[1] * along[1],
            along[0] * off[1] - along[1] * off[0],
        )
    };
    let [(s, out), (t, off)] = other.map(place);
    let (from, to) = (s.min(t).max(0.0), s.max(t).min(length));
    if to - from <= joint.max(NOTHING) || s >= t {
        return None;
    }
    // How far off the other lies over the stretch both have.
    let at = |along: f64| (along - s).mul_add((off - out) / (t - s), out);
    let near = |along: f64| at(along).abs() <= joint + 1.0e-6;
    (near(from) && near(to)).then_some((from, to))
}

fn passages(floors: &[Sheet], joint: f64) -> Vec<Passage> {
    let boxes: Vec<[P2; 2]> = floors.iter().map(|sheet| bounds(&sheet.ring)).collect();
    let mut found = Vec::new();
    for (index, floor) in floors.iter().enumerate() {
        for edge in edges(&floor.ring) {
            let [a, b] = edge;
            let length = (b[0] - a[0]).hypot(b[1] - a[1]);
            let at = |along: f64| {
                [0, 1].map(|axis| (b[axis] - a[axis]).mul_add(along / length, a[axis]))
            };
            let mut met: Vec<(f64, f64)> = Vec::new();
            for (other, its) in floors.iter().enumerate() {
                if other == index || apart(boxes[index], boxes[other], joint + 1.0e-6) {
                    continue;
                }
                for [c, d] in edges(&its.ring) {
                    // Rings run the same way round, so a shared edge is run
                    // against.
                    if let Some((from, to)) = beside(edge, [d, c], joint) {
                        met.push((from, to));
                        let (height, at) = lowest([at(from), at(to)], |p| [floor.at(p), its.at(p)]);
                        found.push(Passage {
                            from: index,
                            to: Some(other),
                            height,
                            at,
                        });
                    }
                }
            }
            met.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut reached = 0.0;
            for (from, to) in met.into_iter().chain([(length, length)]) {
                if from - reached > joint.max(1.0e-6) {
                    let (height, at) = lowest([at(reached), at(from)], |p| [floor.at(p); 2]);
                    found.push(Passage {
                        from: index,
                        to: None,
                        height,
                        at,
                    });
                }
                reached = f64::max(reached, to);
            }
        }
    }
    found
}

/// The level water stands at over each piece before it runs off the plan, and
/// where the way out is highest.
fn levels(count: usize, passages: &[Passage]) -> Vec<(f64, P2)> {
    let mut level = vec![(f64::INFINITY, [0.0; 2]); count];
    let mut settled = vec![false; count];
    for passage in passages.iter().filter(|passage| passage.to.is_none()) {
        if passage.height < level[passage.from].0 {
            level[passage.from] = (passage.height, passage.at);
        }
    }
    while let Some(next) = (0..count)
        .filter(|&index| !settled[index] && level[index].0.is_finite())
        .min_by(|&a, &b| level[a].0.total_cmp(&level[b].0))
    {
        settled[next] = true;
        for passage in passages.iter().filter(|passage| passage.to == Some(next)) {
            let through = if passage.height > level[next].0 {
                (passage.height, passage.at)
            } else {
                level[next]
            };
            if through.0 < level[passage.from].0 {
                level[passage.from] = through;
            }
        }
    }
    level
}

/// The integral over a convex piece of an even function.
fn sum(ring: &[P2], value: impl Fn(P2) -> f64) -> f64 {
    (1..ring.len().saturating_sub(1))
        .map(|index| {
            let part = [ring[0], ring[index], ring[index + 1]];
            area(&part) * value(middle(&part))
        })
        .sum()
}

/// The water `faces` hold, the closed bodies' of a surface and of all that
/// stands round it and on it, turned outwards. It rises to where it runs over
/// or, with a `level`, no higher than that. Gaps in plan no wider than `joint`
/// are tight. `None` where there are too many faces to cut along one another.
#[must_use]
pub fn basins(faces: &[Face], level: Option<f64>, joint: f64) -> Option<Vec<Basin>> {
    // Areas far from the origin would be lost in rounding.
    let origin = faces
        .first()
        .map_or([0.0; 2], |face| [face[0][0], face[0][1]]);
    let sheets: Vec<Sheet> = faces
        .iter()
        .filter_map(|face| Sheet::of(&face.map(|[x, y, z]| [x - origin[0], y - origin[1], z])))
        .collect();
    let floors = floors(&sheets, joint.max(1.0e-6))?;
    let passages = passages(&floors, joint);
    let mut stands = levels(floors.len(), &passages);
    let mut over = vec![true; floors.len()];
    if let Some(most) = level {
        for (stand, over) in stands.iter_mut().zip(&mut over) {
            *over = stand.0 <= most;
            stand.0 = stand.0.min(most);
        }
    }
    // The part of each piece under water.
    let wet: Vec<Vec<P2>> = floors
        .iter()
        .zip(&stands)
        .map(|(floor, (level, _))| {
            let ring = clip(&floor.ring, |p| level - floor.at(*p) - NOTHING);
            if level.is_finite() && area(&ring) > NO_AREA {
                ring
            } else {
                Vec::new()
            }
        })
        .collect();
    let mut part: Vec<usize> = (0..floors.len()).collect();
    for passage in &passages {
        let Some(to) = passage.to else { continue };
        let (a, b) = (passage.from, to);
        let one = !wet[a].is_empty()
            && !wet[b].is_empty()
            && passage.height < stands[a].0 - NOTHING
            && passage.height < stands[b].0 - NOTHING;
        if one && part[a] != part[b] {
            let (kept, gone) = (part[a], part[b]);
            for owner in &mut part {
                if *owner == gone {
                    *owner = kept;
                }
            }
        }
    }
    let mut found = Vec::new();
    for owner in 0..floors.len() {
        let pieces: Vec<usize> = (0..floors.len())
            .filter(|&index| part[index] == owner && !wet[index].is_empty())
            .collect();
        let Some(&first) = pieces.first() else {
            continue;
        };
        let (level, at) = stands[first];
        let mut basin = Basin {
            level,
            volume: 0.0,
            depth: 0.0,
            area: 0.0,
            overflow: over[first].then(|| [at[0] + origin[0], at[1] + origin[1]]),
            round: 0.0,
        };
        for index in pieces {
            let (floor, ring) = (&floors[index], &wet[index]);
            basin.area += area(ring);
            basin.volume += sum(ring, |p| level - floor.at(p));
            for p in ring {
                basin.depth = basin.depth.max(level - floor.at(*p));
            }
            basin.round += edges(ring)
                .map(|[a, b]| (b[0] - a[0]).hypot(b[1] - a[1]))
                .sum::<f64>();
            // What stands above the floor there and below the level.
            for sheet in &sheets {
                let shared = both(ring, &sheet.ring);
                let above = clip(&shared, |p| sheet.at(*p) - floor.at(*p) - NOTHING);
                let within = clip(&above, |p| level - sheet.at(*p));
                if area(&within) > NO_AREA {
                    let way = if sheet.up { 1.0 } else { -1.0 };
                    basin.volume += way * sum(&within, |p| level - sheet.at(p));
                }
            }
        }
        found.push(basin);
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: P2, y: P2, z: P2) -> Vec<Face> {
        let c = |index: usize| {
            let at = |bit: usize, [low, high]: P2| if index & bit == 0 { low } else { high };
            [at(1, x), at(2, y), at(4, z)]
        };
        [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ]
        .iter()
        .flat_map(|&[a, b, d, e]| [[c(a), c(b), c(d)], [c(a), c(d), c(e)]])
        .collect()
    }

    /// A slab 10 m by 6 m with walls 0.2 m thick on its rim, 0.5 m high, but for
    /// a gap in one of them from `gap` on for a metre, its sill at `sill`.
    fn bund(gap: Option<f64>, sill: f64) -> Vec<Face> {
        let mut faces = block([0.0, 10.0], [0.0, 6.0], [-0.2, 0.0]);
        for [x, y] in [
            [[0.0, 10.0], [5.8, 6.0]],
            [[0.0, 0.2], [0.2, 5.8]],
            [[9.8, 10.0], [0.2, 5.8]],
        ] {
            faces.extend(block(x, y, [0.0, 0.5]));
        }
        let front = [0.0, 0.2];
        match gap {
            None => faces.extend(block([0.0, 10.0], front, [0.0, 0.5])),
            Some(from) => {
                faces.extend(block([0.0, from], front, [0.0, 0.5]));
                faces.extend(block([from + 1.0, 10.0], front, [0.0, 0.5]));
                if sill > 0.0 {
                    faces.extend(block([from, from + 1.0], front, [0.0, sill]));
                }
            }
        }
        faces
    }

    fn one(faces: &[Face], level: Option<f64>) -> Basin {
        let found = basins(faces, level, 0.001).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        found[0].clone()
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1.0e-6
    }

    #[test]
    fn a_bund_holds_what_its_walls_do_less_the_tank_in_it() {
        let floor = 9.6 * 5.6;
        let empty = one(&bund(None, 0.0), None);
        assert!(
            close(empty.volume, floor * 0.5) && close(empty.depth, 0.5),
            "{empty:?}"
        );
        let mut faces = bund(None, 0.0);
        faces.extend(block([3.0, 5.0], [2.0, 4.0], [0.0, 3.0]));
        assert!(close(one(&faces, None).volume, (floor - 4.0) * 0.5));
        // On feet 0.3 m high, all but 0.2 m of it stands clear.
        let mut faces = bund(None, 0.0);
        faces.extend(block([3.0, 5.0], [2.0, 4.0], [0.3, 3.0]));
        assert!(close(one(&faces, None).volume, floor * 0.5 - 4.0 * 0.2));
        // Up to 0.1 m it does not run over.
        let low = one(&bund(None, 0.0), Some(0.1));
        assert!(close(low.volume, floor * 0.1) && low.overflow.is_none());
    }

    /// Turned and far from the origin, corners only nearly meet.
    #[test]
    fn a_bund_holds_as_much_however_it_stands() {
        for degrees in [0.0_f64, 36.87, 77.0, 191.0] {
            let (sin, cos) = degrees.to_radians().sin_cos();
            let mut faces = bund(None, 0.0);
            faces.extend(block([3.0, 5.0], [2.0, 4.0], [0.0, 3.0]));
            for corner in faces.iter_mut().flatten() {
                let [x, y, z] = *corner;
                *corner = [
                    x * cos - y * sin + 731.3,
                    x * sin + y * cos - 517.9,
                    z + 240.0,
                ];
            }
            let found = one(&faces, None);
            assert!(
                (found.volume - (9.6 * 5.6 - 4.0) * 0.5).abs() < 1.0e-4,
                "{degrees}: {found:?}"
            );
        }
    }

    #[test]
    fn a_gap_in_the_rim_lets_the_water_out() {
        assert!(
            basins(&bund(Some(4.0), 0.0), None, 0.001)
                .unwrap()
                .is_empty()
        );
        let sill = one(&bund(Some(4.0), 0.15), None);
        assert!(
            close(sill.level, 0.15) && close(sill.volume, 9.6 * 5.6 * 0.15),
            "{sill:?}"
        );
        let [x, y] = sill.overflow.unwrap();
        assert!((4.0..=5.0).contains(&x) && y < 0.3, "{sill:?}");
    }

    /// An opening through the wall, its head above the water.
    #[test]
    fn an_opening_through_a_wall_is_seen_from_its_sill() {
        let mut faces = bund(Some(4.0), 0.15);
        faces.extend(block([4.0, 5.0], [0.0, 0.2], [0.35, 0.5]));
        assert!(close(one(&faces, None).level, 0.15));
    }

    #[test]
    fn a_floor_sloping_to_a_corner_holds_a_wedge() {
        // Falls 0.2 m along x to a wall at its low end, sills at the sides.
        let mut faces = block([0.0, 10.0], [0.0, 6.0], [-1.0, 0.0]);
        for corner in faces.iter_mut().flatten() {
            if corner[2] > -0.5 {
                corner[2] = 0.2 - 0.02 * corner[0];
            }
        }
        for y in [[-0.2, 0.0], [6.0, 6.2]] {
            faces.extend(block([0.0, 10.2], y, [-1.0, 1.0]));
        }
        faces.extend(block([10.0, 10.2], [0.0, 6.0], [-1.0, 0.1]));
        let found = one(&faces, None);
        // Over the wall at 0.1 m: 5 m long, 0.1 m deep at the end.
        assert!(
            close(found.level, 0.1) && close(found.volume, 0.5 * 5.0 * 0.1 * 6.0),
            "{found:?}"
        );
    }
}
