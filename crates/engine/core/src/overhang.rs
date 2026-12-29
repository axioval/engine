//! How far an outline reaches beyond the sides of another in plan, or stays
//! behind them (#651).
//!
//! Along a side of the other outline, the depth at each place is where the
//! object ends on the way straight out from there. Between two corners either
//! outline has, that end lies on one edge, so the depth changes evenly and two
//! looks tell it everywhere.

type P2 = [f64; 2];

/// Nearer than this two lines are one, in metres.
const FLUSH: f64 = 1.0e-6;

/// What reaches beyond one straight side of an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Overhang {
    /// The side's ends, the outside to the right on the way.
    pub side: [P2; 2],
    /// The least depth along it, `(lower, upper)` in metres: how far the
    /// object reaches beyond it, negative where it stays behind.
    pub least: (f64, f64),
    /// The greatest.
    pub greatest: (f64, f64),
    /// How much of the side the object stands at, in metres.
    pub along: f64,
    /// How much of it the object reaches beyond, in metres.
    pub beyond: (f64, f64),
    /// A place of the side where it reaches farthest.
    pub at: P2,
}

fn less(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn edges(rings: &[Vec<P2>]) -> impl Iterator<Item = [P2; 2]> + '_ {
    rings.iter().flat_map(|ring| {
        (0..ring.len()).map(move |index| [ring[index], ring[(index + 1) % ring.len()]])
    })
}

/// The straight sides of a ring: its edges, those carrying on straight as one.
fn sides(ring: &[P2]) -> Vec<[P2; 2]> {
    let count = ring.len();
    let bends = |index: usize| {
        let (before, at, after) = (
            ring[(index + count - 1) % count],
            ring[index],
            ring[(index + 1) % count],
        );
        let (come, go) = (less(at, before), less(after, at));
        let across = come[0] * go[1] - come[1] * go[0];
        let (long, next) = (come[0].hypot(come[1]), go[0].hypot(go[1]));
        // How far the corner lies off the way straight past it.
        across.abs() > FLUSH * (long + next) * 0.5 || dot(come, go) < 0.0
    };
    let corners: Vec<P2> = (0..count)
        .filter(|&index| bends(index))
        .map(|index| ring[index])
        .collect();
    (0..corners.len())
        .map(|index| [corners[index], corners[(index + 1) % corners.len()]])
        .collect()
}

/// A side as axes: how far along it, and how far out from it.
struct Axes {
    from: P2,
    along: P2,
    out: P2,
}

/// How far out a side's `edges`, as it places them, are met `at` so far along
/// it, in order.
fn met(edges: &[[P2; 2]], at: f64) -> Vec<f64> {
    let mut met: Vec<f64> = edges
        .iter()
        .filter(|[a, b]| (a[0] > at) != (b[0] > at))
        .map(|[a, b]| (b[1] - a[1]).mul_add((at - a[0]) / (b[0] - a[0]), a[1]))
        .collect();
    met.sort_by(f64::total_cmp);
    met
}

impl Axes {
    fn of([from, to]: [P2; 2]) -> (Self, f64) {
        let way = less(to, from);
        let length = way[0].hypot(way[1]);
        let along = way.map(|part| part / length);
        let out = [along[1], -along[0]];
        (Self { from, along, out }, length)
    }

    fn place(&self, point: P2) -> P2 {
        let off = less(point, self.from);
        [dot(off, self.along), dot(off, self.out)]
    }

    /// How far beyond the side the object ends `at` so far along it; `None`
    /// where it does not stand there.
    fn depth(object: &[[P2; 2]], other: &[[P2; 2]], at: f64) -> Option<f64> {
        let ends = met(object, at);
        let parts = ends.as_chunks::<2>().0;
        if let Some([_, end]) = parts
            .iter()
            .find(|[start, end]| *start <= FLUSH && *end >= -FLUSH)
        {
            return Some(*end);
        }
        // Behind it, but not behind the other's far side.
        let behind = met(other, at)
            .into_iter()
            .rfind(|out| *out < -FLUSH)
            .unwrap_or(f64::NEG_INFINITY);
        parts
            .iter()
            .map(|[_, end]| *end)
            .rfind(|end| *end < 0.0)
            .filter(|end| *end > behind + FLUSH)
    }
}

/// How far `object` reaches beyond every side of `other` it stands at. Both
/// are rings, those round an area anticlockwise and those round a hole in it
/// clockwise, known within `deviation` metres together. Stretches of a side no
/// longer than four times that are not told.
#[must_use]
pub fn overhangs(object: &[Vec<P2>], other: &[Vec<P2>], deviation: f64) -> Vec<Overhang> {
    let mut found = Vec::new();
    for side in other.iter().flat_map(|ring| sides(ring)) {
        let (axes, length) = Axes::of(side);
        let placed = |rings| -> Vec<[P2; 2]> {
            edges(rings)
                .map(|edge| edge.map(|point| axes.place(point)))
                .collect()
        };
        let (own, others) = (placed(object), placed(other));
        // Where either has a corner, or the object crosses the side.
        let mut cuts = vec![0.0, length];
        for [a, b] in own.iter().chain(&others) {
            cuts.push(a[0]);
            if (a[1] > 0.0) != (b[1] > 0.0) {
                cuts.push((b[0] - a[0]).mul_add(a[1] / (a[1] - b[1]), a[0]));
            }
        }
        cuts.retain(|cut| (0.0..=length).contains(cut));
        cuts.sort_by(f64::total_cmp);
        let mut told: Option<Overhang> = None;
        for pair in cuts.windows(2) {
            let (from, wide) = (pair[0], pair[1] - pair[0]);
            if wide <= 4.0 * deviation + FLUSH {
                continue;
            }
            let look = |share: f64| Axes::depth(&own, &others, share.mul_add(wide, from));
            let (Some(first), Some(second)) = (look(0.25), look(0.75)) else {
                continue;
            };
            let slope = (second - first) / (0.5 * wide);
            let off = deviation * slope.hypot(1.0);
            let ends = [first - 0.25 * slope * wide, second + 0.25 * slope * wide];
            let (low, high) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
            // The part of the stretch it is deeper than `limit` along.
            let deeper = |limit: f64| {
                if low > limit {
                    wide
                } else if high <= limit {
                    0.0
                } else {
                    wide * (high - limit) / (high - low)
                }
            };
            let peak = if ends[1] > ends[0] { pair[1] } else { pair[0] };
            let next = Overhang {
                side,
                least: (low - off, low + off),
                greatest: (high - off, high + off),
                along: wide,
                beyond: (deeper(off + FLUSH), deeper(FLUSH - off)),
                at: [0, 1].map(|axis| peak.mul_add(axes.along[axis], axes.from[axis])),
            };
            told = Some(match told {
                None => next,
                Some(last) => {
                    let lower = |a: (f64, f64), b: (f64, f64)| (a.0.min(b.0), a.1.min(b.1));
                    let upper = |a: (f64, f64), b: (f64, f64)| (a.0.max(b.0), a.1.max(b.1));
                    Overhang {
                        side,
                        least: lower(last.least, next.least),
                        greatest: upper(last.greatest, next.greatest),
                        along: last.along + next.along,
                        beyond: (last.beyond.0 + next.beyond.0, last.beyond.1 + next.beyond.1),
                        at: if next.greatest.1 > last.greatest.1 {
                            next.at
                        } else {
                            last.at
                        },
                    }
                }
            });
        }
        found.extend(told);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block([x0, x1]: P2, [y0, y1]: P2) -> Vec<P2> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    fn turned(ring: &[P2], degrees: f64) -> Vec<P2> {
        let (sin, cos) = degrees.to_radians().sin_cos();
        ring.iter()
            .map(|[x, y]| [x * cos - y * sin + 300.0, x * sin + y * cos - 70.0])
            .collect()
    }

    /// Depths and lengths of each side, to the micrometre.
    fn told(object: &[Vec<P2>], other: &[Vec<P2>], degrees: f64) -> Vec<[f64; 4]> {
        let turn = |rings: &[Vec<P2>]| -> Vec<Vec<P2>> {
            rings.iter().map(|ring| turned(ring, degrees)).collect()
        };
        let round = |value: f64| (value * 1.0e6).round() / 1.0e6 + 0.0;
        overhangs(&turn(object), &turn(other), 0.0)
            .iter()
            .map(|side| [side.least.0, side.greatest.0, side.along, side.beyond.0].map(round))
            .collect()
    }

    #[test]
    fn eaves_reach_out_on_the_sides_they_have() {
        let house = [block([0.0, 10.0], [0.0, 8.0])];
        let roof = [block([0.0, 10.5], [-0.8, 8.0])];
        for degrees in [0.0, 33.0, 90.0, 217.0] {
            assert_eq!(
                told(&roof, &house, degrees),
                [
                    [0.8, 0.8, 10.0, 10.0],
                    [0.5, 0.5, 8.0, 8.0],
                    [0.0, 0.0, 10.0, 0.0],
                    [0.0, 0.0, 8.0, 0.0]
                ]
            );
        }
    }

    #[test]
    fn a_storey_stepping_back_stays_behind() {
        let house = [block([0.0, 10.0], [0.0, 8.0])];
        // Behind on one side, askew to another.
        let storey = [vec![[2.0, 0.0], [10.0, 1.0], [10.0, 8.0], [2.0, 8.0]]];
        assert_eq!(
            told(&storey, &house, 33.0),
            [
                [-1.0, 0.0, 8.0, 0.0],
                // Square to it the askew front lies up to 8 m behind.
                [-8.0, 0.0, 8.0, 0.0],
                [0.0, 0.0, 8.0, 0.0],
                [-2.0, -2.0, 8.0, 0.0]
            ]
        );
    }

    #[test]
    fn a_bay_across_a_line_is_told_where_it_is() {
        let zone = [block([0.0, 20.0], [0.0, 10.0])];
        let bay = [block([4.0, 7.0], [-1.5, 3.0])];
        assert_eq!(told(&bay, &zone, 12.0)[0], [1.5, 1.5, 3.0, 3.0]);
        // Standing wholly outside, against the line.
        let outside = [block([4.0, 7.0], [-1.5, 0.0])];
        assert_eq!(told(&outside, &zone, 12.0), [[1.5, 1.5, 3.0, 3.0]]);
        // A gable reaching over by up to a metre.
        let gable = [vec![
            [4.0, 0.0],
            [6.0, -1.0],
            [8.0, 0.0],
            [8.0, 5.0],
            [4.0, 5.0],
        ]];
        assert_eq!(told(&gable, &zone, 12.0)[0], [0.0, 1.0, 4.0, 3.999_996]);
        // Clear of it.
        let clear = [block([4.0, 7.0], [-3.0, -1.0])];
        assert!(told(&clear, &zone, 12.0).is_empty());
    }

    #[test]
    fn a_deviation_widens_what_is_told() {
        let house = [block([0.0, 10.0], [0.0, 8.0])];
        let roof = [block([0.0, 10.0], [-0.8, 8.0])];
        let sides = overhangs(&roof, &house, 0.01);
        let near = |(low, high): (f64, f64), a: f64, b: f64| {
            (low - a).abs() < 1.0e-9 && (high - b).abs() < 1.0e-9
        };
        assert!(near(sides[0].least, 0.79, 0.81));
        assert!(near(sides[0].beyond, 10.0, 10.0));
        // Flush, it may be beyond all along or not at all.
        assert!(near(sides[1].greatest, -0.01, 0.01));
        assert!(near(sides[1].beyond, 0.0, 8.0));
    }
}
