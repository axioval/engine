//! A body's sections all along an alignment (#642).
//!
//! Each corner of the body's mesh is given the plan distance of its foot on the
//! centreline. Between two neighbouring such distances every section cuts the
//! same edges of the mesh, and the cut through an edge moves along it one way
//! only. So over a stretch `[a, b]` between them it lies between where it is at
//! `a` and at `b`; seen from the section's own frame, which turns by no more
//! than `κ h` over a stretch of length `h`, it is off that by no more than
//! `κ h²`. The greatest offset is at most the greatest of all edges at either
//! end, and at least that of the one edge that is far out at both.
//!
//! The area is that of a polygon whose corners move evenly but for the same
//! turn: it leaves the even way between its ends by a quarter of the area the
//! moves themselves span. Stretches that may hold the least or the greatest are
//! halved until they are told closely enough. Nothing is sampled: a notch
//! between two places is a corner of the mesh, and so an end of a stretch.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use axiolid_evaluate::bound::curve_derivative_bounds3;
use axioval_engine::{
    AlignmentBody, AlignmentBodyRequest, AlignmentError, AlongExtremes, BodyStretch,
};

use super::section::{Frame, Solid, solid};
use super::{Centreline, IfcAlignmentService, evidence, slack, stations};

/// How closely an extreme is found, in metres and square metres.
const CLOSE: f64 = 1.0e-5;

/// Corners whose feet lie closer than this are one end of a stretch.
const ONE_PLACE: f64 = 1.0e-7;

/// How little a section may move on a body's far side for a step along the
/// alignment before the body reaches the centre of the bend.
const SPREAD: f64 = 0.05;

/// The most stretches looked at for one extreme, and the most cuts kept.
const MOST: usize = 100_000;
const MOST_CUTS: usize = 50_000_000;

/// The most samples of a line the feet are looked for from.
const MOST_SAMPLES: f64 = 200_000.0;

/// How many samples lie in one block.
const BLOCK: usize = 64;

/// The values measured: width, height, area, underside.
const VALUES: usize = 4;

type P2 = [f64; 2];
type P3 = [f64; 3];

/// A corner of the mesh and its foot.
#[derive(Clone, Copy)]
struct Corner {
    at: P3,
    /// Its plan distance, below zero or beyond the length past an end.
    foot: f64,
    /// How far a section moves there for one metre along the alignment.
    spread: f64,
}

/// The line's samples in plan, in blocks with a ring round each.
struct Samples {
    step: f64,
    places: Vec<P2>,
    rings: Vec<(P2, f64)>,
}

fn apart(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Samples {
    fn of(line: &Centreline) -> Result<Self, String> {
        let count = (line.length / 2.0).ceil().clamp(8.0, MOST_SAMPLES);
        let step = line.length / count;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let last = count as u32;
        let places = (0..=last)
            .map(|index| {
                let frame = line.frame_at((f64::from(index) * step).min(line.length))?;
                Ok([frame.origin[0], frame.origin[1]])
            })
            .collect::<Result<Vec<P2>, String>>()?;
        let rings = places
            .chunks(BLOCK)
            .map(|block| {
                let centre = block[block.len() / 2];
                let round = block.iter().map(|place| apart(*place, centre));
                (centre, round.fold(0.0, f64::max))
            })
            .collect();
        Ok(Self {
            step,
            places,
            rings,
        })
    }

    /// The plan distance of the sample nearest to a place.
    fn nearest(&self, place: P2) -> f64 {
        let mut best = (f64::INFINITY, 0);
        let mut blocks: Vec<(f64, usize)> = self
            .rings
            .iter()
            .enumerate()
            .map(|(index, (centre, round))| (apart(place, *centre) - round, index))
            .collect();
        blocks.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (least, block) in blocks {
            if least > best.0 {
                break;
            }
            let first = block * BLOCK;
            for (index, sample) in self.places.iter().enumerate().skip(first).take(BLOCK) {
                let off = apart(place, *sample);
                if off < best.0 {
                    best = (off, index);
                }
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let index = best.1 as f64;
        index * self.step
    }
}

/// The foot of a corner: where the section through it stands.
fn foot(line: &Centreline, samples: &Samples, at: P3) -> Result<Corner, String> {
    let ahead = |place: f64| -> Result<f64, String> {
        let end = place.clamp(0.0, line.length);
        // Past an end the line goes on straight.
        Ok(line.frame_at(end)?.coordinates(at)[0] - (place - end))
    };
    let by = 1.0e-4 * line.length.min(1.0);
    let mut place = samples.nearest([at[0], at[1]]);
    for _ in 0..60 {
        let from = if place + by > line.length {
            place - by
        } else {
            place
        };
        let spread = (ahead(from)? - ahead(from + by)?) / by;
        if spread < SPREAD {
            break;
        }
        let move_by = (ahead(place)? / spread).clamp(-2.0 * samples.step, 2.0 * samples.step);
        place += move_by;
        if move_by.abs() <= 1.0e-10 * line.length.max(1.0) {
            return Ok(Corner {
                at,
                foot: place,
                spread,
            });
        }
    }
    Err(message!(
        "a corner of the body reaches as far as the centre of the alignment's bend, so no one section cuts it"
    ))
}

/// Where one triangle is cut: one edge it is cut in, and the other, so that the
/// body lies to the left.
type Cut = [[usize; 2]; 2];

fn cut(corners: &[Corner], triangle: [usize; 3], at: f64) -> Option<Cut> {
    let before = triangle.map(|corner| corners[corner].foot <= at);
    let alone = (0..3).find(|&index| {
        before[index] != before[(index + 1) % 3] && before[index] != before[(index + 2) % 3]
    })?;
    let [one, next, last] = [0, 1, 2].map(|by| triangle[(alone + by) % 3]);
    Some(if before[alone] {
        [[one, next], [one, last]]
    } else {
        [[one, last], [one, next]]
    })
}

/// Everything between two values, over a stretch.
type Bounds = [(f64, f64); VALUES];

/// One end of a stretch: where each triangle is cut, by its offset and its
/// height in the model.
struct End {
    cuts: Vec<[P2; 2]>,
    /// How high the line lies.
    line: f64,
}

impl End {
    fn values(&self) -> [f64; VALUES] {
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        for place in self.cuts.iter().flatten() {
            for axis in 0..2 {
                low[axis] = low[axis].min(place[axis]);
                high[axis] = high[axis].max(place[axis]);
            }
        }
        [
            high[0] - low[0],
            high[1] - low[1],
            self.area(),
            low[1] - self.line,
        ]
    }

    fn area(&self) -> f64 {
        // From one of its own corners, so that nothing is lost in rounding.
        let [x, y] = self.cuts.first().map_or([0.0; 2], |cut| cut[0]);
        let doubled: f64 = self
            .cuts
            .iter()
            .map(|[a, b]| (a[0] - x) * (b[1] - y) - (a[1] - y) * (b[0] - x))
            .sum();
        0.5 * doubled.abs()
    }
}

/// A body beside a line.
struct Beside<'c> {
    line: &'c Centreline,
    corners: Vec<Corner>,
    triangles: Vec<[usize; 3]>,
}

/// A stretch no corner's foot lies in.
#[derive(Clone)]
struct Stretch {
    from: f64,
    to: f64,
    /// Which of the kept lists of cut triangles is its.
    cuts: usize,
    ends: [[f64; VALUES]; 2],
    bounds: Bounds,
}

impl<'c> Beside<'c> {
    fn new(line: &'c Centreline, solid: &Solid) -> Result<Self, String> {
        let samples = Samples::of(line)?;
        let mut known: HashMap<[u64; 3], usize> = HashMap::new();
        let mut corners = Vec::new();
        let mut triangles = Vec::with_capacity(solid.triangles.len());
        for triangle in &solid.triangles {
            let mut its = [0; 3];
            for (its, at) in its.iter_mut().zip(triangle) {
                let key = at.map(f64::to_bits);
                *its = if let Some(index) = known.get(&key) {
                    *index
                } else {
                    corners.push(foot(line, &samples, *at)?);
                    known.insert(key, corners.len() - 1);
                    corners.len() - 1
                };
            }
            triangles.push(its);
        }
        Ok(Self {
            line,
            corners,
            triangles,
        })
    }

    /// The section where `cuts` are cut, in the frame at `at`.
    fn end(&self, cuts: &[Cut], at: f64) -> Result<End, String> {
        let frame: Frame = self.line.frame_at(at)?;
        let through = |[one, other]: [usize; 2]| {
            let (p, q) = (self.corners[one].at, self.corners[other].at);
            let (before, after) = (frame.coordinates(p), frame.coordinates(q));
            let whole = before[0] - after[0];
            let share = if whole == 0.0 {
                0.5
            } else {
                (before[0] / whole).clamp(0.0, 1.0)
            };
            let [across, up] =
                [1, 2].map(|axis| (after[axis] - before[axis]).mul_add(share, before[axis]));
            [across, up + frame.origin[2]]
        };
        Ok(End {
            cuts: cuts
                .iter()
                .map(|[a, b]| [through(*a), through(*b)])
                .collect(),
            line: frame.origin[2],
        })
    }

    fn stretch(
        &self,
        (from, to): (f64, f64),
        cuts: &[Cut],
        kept: usize,
    ) -> Result<Stretch, String> {
        let length = to - from;
        let ends = [self.end(cuts, from)?, self.end(cuts, to)?];
        let second = curve_derivative_bounds3(&self.line.curve, from, to)
            .ok_or_else(|| {
                message!(
                    "the centreline has no certified derivative bound over [{pair}, {pair_2}] m",
                    pair = from,
                    pair_2 = to
                )
            })?
            .second
            * 1.1;
        let reach = ends
            .iter()
            .flat_map(|end| end.cuts.iter().flatten())
            .fold(0.0_f64, |reach, place| reach.max(place[0].abs()));
        let rounding = slack(self.line.length.max(reach)) * (1.0 + second);
        let turn = 1.5 * second * length * length * (1.0 + second * reach) + rounding;
        // How much farther along than evenly a cut may be: sections stand
        // closer together inside a bend than outside.
        let uneven = |across: f64| second * (across / SPREAD.max(1.0 - second * reach) + length);

        // Of every cut the least and greatest, and what is surely reached.
        let mut most = [f64::NEG_INFINITY; 2];
        let mut surely_most = [f64::NEG_INFINITY; 2];
        let mut least = [f64::INFINITY; 2];
        let mut surely_least = [f64::INFINITY; 2];
        let mut under = (f64::INFINITY, f64::INFINITY);
        let mut leaves = 0.0;
        let [near, far] = &ends;
        for (one, other) in near.cuts.iter().zip(&far.cuts) {
            let moves = [0, 1].map(|end| [0, 1].map(|axis| other[end][axis] - one[end][axis]));
            for end in 0..2 {
                for axis in 0..2 {
                    let (a, b) = (one[end][axis], other[end][axis]);
                    most[axis] = most[axis].max(a.max(b));
                    surely_most[axis] = surely_most[axis].max(a.min(b));
                    least[axis] = least[axis].min(a.min(b));
                    surely_least[axis] = surely_least[axis].min(a.max(b));
                }
                let (a, b) = (one[end][1] - near.line, other[end][1] - far.line);
                let off = second * length * length / 8.0
                    + moves[end][1].abs() * uneven(moves[end][0].abs())
                    + rounding;
                under.0 = under.0.min(a.min(b) - off);
                under.1 = under.1.min(a.max(b) + off);
            }
            let size = apart(one[0], one[1]).max(apart(other[0], other[1]));
            leaves += (moves[0][0] * moves[1][1] - moves[0][1] * moves[1][0]).abs() / 8.0
                + size
                    * moves
                        .iter()
                        .map(|by| by[0].hypot(by[1]) * uneven(by[0].abs()) + turn)
                        .fold(0.0, f64::max);
        }
        let [before, after] = [near.values(), far.values()];
        let bounds = [
            (
                (surely_most[0] - surely_least[0] - 2.0 * turn).max(0.0),
                most[0] - least[0] + 2.0 * turn,
            ),
            (
                (surely_most[1] - surely_least[1] - rounding).max(0.0),
                most[1] - least[1] + rounding,
            ),
            (
                (before[2].min(after[2]) - leaves).max(0.0),
                before[2].max(after[2]) + leaves,
            ),
            under,
        ];
        Ok(Stretch {
            from,
            to,
            cuts: kept,
            ends: [before, after],
            bounds,
        })
    }
}

/// A stretch by how much it may still tell.
struct Hopeful(f64, Stretch);

impl PartialEq for Hopeful {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Hopeful {}

impl PartialOrd for Hopeful {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Hopeful {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0
            .total_cmp(&other.0)
            .then(other.1.from.total_cmp(&self.1.from))
    }
}

/// The greatest of a value over stretches, or with `sign` of -1 the least
/// turned round: what it is between, and where.
fn greatest(
    body: &Beside<'_>,
    stretches: &[Stretch],
    lists: &[Vec<Cut>],
    (value, sign): (usize, f64),
) -> Result<((f64, f64), f64), String> {
    let hope = |stretch: &Stretch| {
        let (low, high) = stretch.bounds[value];
        if sign > 0.0 { high } else { -low }
    };
    let mut best = (f64::NEG_INFINITY, stretches[0].from);
    let mut see = |stretch: &Stretch| {
        for (at, end) in [stretch.from, stretch.to].into_iter().zip(&stretch.ends) {
            if sign * end[value] > best.0 {
                best = (sign * end[value], at);
            }
        }
        best
    };
    let mut pending = BinaryHeap::new();
    for stretch in stretches {
        see(stretch);
        pending.push(Hopeful(hope(stretch), stretch.clone()));
    }
    let mut looked = 0;
    let mut told = f64::NEG_INFINITY;
    while let Some(Hopeful(high, stretch)) = pending.pop() {
        looked += 1;
        let known = see(&stretch).0;
        if high <= known + CLOSE || looked > MOST {
            told = told.max(high);
            break;
        }
        if stretch.to - stretch.from <= ONE_PLACE {
            told = told.max(high);
            continue;
        }
        let middle = f64::midpoint(stretch.from, stretch.to);
        for part in [(stretch.from, middle), (middle, stretch.to)] {
            let part = body.stretch(part, &lists[stretch.cuts], stretch.cuts)?;
            see(&part);
            pending.push(Hopeful(hope(&part), part));
        }
    }
    Ok(((best.0, told.max(best.0)), best.1))
}

/// One stretch of the line beside the body, its values by their number.
struct Run {
    start: f64,
    end: f64,
    values: [Extremes; VALUES],
}

#[derive(Clone, Copy)]
struct Extremes {
    least: ((f64, f64), f64),
    greatest: ((f64, f64), f64),
}

impl Beside<'_> {
    /// Refuses a line that turns on the spot between `from` and `to`, where no
    /// one section stands, and a body two stretches of the line lie beside.
    fn sound(&self, from: f64, to: f64) -> Result<(), String> {
        for at in self
            .line
            .breaks
            .iter()
            .filter(|at| **at > from && **at < to)
        {
            let by = 1.0e-7;
            let before = self.line.frame_at(at - by)?.tangent;
            let after = self.line.frame_at(at + by)?.tangent;
            if (before[0] * after[1] - before[1] * after[0]).abs() > 1.0e-5 {
                return Err(message!(
                    "the alignment turns on the spot {at} m along it, where no one section stands",
                    at
                ));
            }
        }
        for triangle in &self.triangles {
            let its = triangle.map(|corner| self.corners[corner]);
            let low = its.iter().map(|c| c.foot).fold(f64::INFINITY, f64::min);
            let high = its.iter().map(|c| c.foot).fold(f64::NEG_INFINITY, f64::max);
            if high < from || low > to {
                continue;
            }
            for (one, other) in [(0, 1), (1, 2), (2, 0)] {
                let (one, other) = (its[one], its[other]);
                let far = apart([one.at[0], one.at[1]], [other.at[0], other.at[1]]);
                let room = 2.0 * far / one.spread.min(other.spread).min(1.0) + ONE_PLACE;
                if (one.foot - other.foot).abs() > room {
                    return Err(message!(
                        "part of the body lies as near to one stretch of the alignment as to another, so no one section cuts it"
                    ));
                }
            }
        }
        Ok(())
    }

    fn runs(&self, (from, to): (f64, f64), inset: f64) -> Result<Vec<Run>, String> {
        self.sound(from, to)?;
        let mut places: Vec<f64> = self
            .corners
            .iter()
            .map(|corner| corner.foot)
            .chain(self.line.breaks.iter().copied())
            .filter(|at| *at > from && *at < to)
            .collect();
        places.extend([from, to]);
        places.sort_by(f64::total_cmp);
        let mut ends: Vec<(f64, f64)> = Vec::new();
        for place in places {
            match ends.last_mut() {
                Some(last) if place - last.1 <= ONE_PLACE => last.1 = place,
                _ => ends.push((place, place)),
            }
        }
        let between: Vec<(f64, f64)> = ends.windows(2).map(|two| (two[0].1, two[1].0)).collect();
        let mut order: Vec<(f64, f64, usize)> = self
            .triangles
            .iter()
            .enumerate()
            .map(|(index, triangle)| {
                let feet = triangle.map(|corner| self.corners[corner].foot);
                (
                    feet.iter().copied().fold(f64::INFINITY, f64::min),
                    feet.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    index,
                )
            })
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut coming = order.into_iter().peekable();
        let mut here: Vec<(f64, usize)> = Vec::new();
        let mut kept = 0;
        // The stretches the body lies beside, those side by side together.
        let mut lists: Vec<Vec<Cut>> = Vec::new();
        let mut runs: Vec<Vec<(f64, f64, usize)>> = Vec::new();
        for (low, high) in between {
            let middle = f64::midpoint(low, high);
            while let Some((_, last, index)) = coming.next_if(|next| next.0 < middle) {
                here.push((last, index));
            }
            here.retain(|(last, _)| *last > middle);
            if here.is_empty() {
                continue;
            }
            kept += here.len();
            if kept > MOST_CUTS {
                return Err(message!(
                    "the body has too many faces to follow along the alignment; a shorter range takes fewer"
                ));
            }
            lists.push(
                here.iter()
                    .filter_map(|(_, index)| cut(&self.corners, self.triangles[*index], middle))
                    .collect(),
            );
            let stretch = (low, high, lists.len() - 1);
            match runs.last_mut() {
                Some(run)
                    if run
                        .last()
                        .is_some_and(|last| low - last.1 <= 10.0 * ONE_PLACE) =>
                {
                    run.push(stretch);
                }
                _ => runs.push(vec![stretch]),
            }
        }
        let mut found = Vec::new();
        for run in runs {
            let (start, end) = (run[0].0, run[run.len() - 1].1);
            let left = inset.min(0.25 * (end - start));
            let (low, high) = (start + left, end - left);
            let stretches = run
                .iter()
                .filter(|(a, b, _)| *b > low && *a < high)
                .map(|&(a, b, cuts)| self.stretch((a.max(low), b.min(high)), &lists[cuts], cuts))
                .collect::<Result<Vec<_>, String>>()?;
            if stretches.is_empty() {
                continue;
            }
            let of = |value: usize| -> Result<Extremes, String> {
                let ((low, high), at) = greatest(self, &stretches, &lists, (value, -1.0))?;
                Ok(Extremes {
                    least: ((-high, -low), at),
                    greatest: greatest(self, &stretches, &lists, (value, 1.0))?,
                })
            };
            found.push(Run {
                start,
                end,
                values: [of(0)?, of(1)?, of(2)?, of(3)?],
            });
        }
        Ok(found)
    }
}

impl IfcAlignmentService {
    /// A body's sections all along an alignment.
    pub(super) fn body_along(
        &self,
        request: &AlignmentBodyRequest,
    ) -> Result<AlignmentBody, AlignmentError> {
        let unavailable = AlignmentError::Unavailable;
        let line = self.centreline(&request.alignment)?;
        let end = |station: Option<f64>, without: f64| {
            station.map_or(Ok(without), |station| line.distance_of(station))
        };
        let (from, to) = (end(request.from, 0.0)?, end(request.to, line.length)?);
        if from >= to {
            return Err(AlignmentError::InvalidMeasurement);
        }
        let solid = solid(&self.geometry, line, &request.object)
            .map_err(unavailable)?
            .ok_or_else(|| {
                AlignmentError::Unavailable(message!(
                    "{object} has no body",
                    object = request.object
                ))
            })?;
        let label = |at: f64| -> Result<(f64, f64), AlignmentError> {
            let by = slack(line.length);
            stations(
                line.stationing
                    .as_ref()
                    .map_err(|why| AlignmentError::Unavailable(why.clone()))?
                    .as_ref(),
                (
                    (at - by).clamp(0.0, line.length),
                    (at + by).clamp(0.0, line.length),
                ),
            )
            .map_err(unavailable)
        };
        let off = solid.deviation;
        let mut stretches = Vec::new();
        let body = Beside::new(line, &solid).map_err(unavailable)?;
        for run in body.runs((from, to), request.inset).map_err(unavailable)? {
            let told = |value: usize, by: f64| -> Result<AlongExtremes, AlignmentError> {
                let found = run.values[value];
                let widen = |(low, high): (f64, f64)| {
                    let low = if value < 3 {
                        (low - by).max(0.0)
                    } else {
                        low - by
                    };
                    (low, high + by)
                };
                Ok(AlongExtremes {
                    least: widen(found.least.0),
                    least_station: label(found.least.1)?,
                    greatest: widen(found.greatest.0),
                    greatest_station: label(found.greatest.1)?,
                })
            };
            let round = 2.0 * (run.values[0].greatest.0.1 + run.values[1].greatest.0.1);
            stretches.push(BodyStretch {
                start: label(run.start)?,
                end: label(run.end)?,
                width: told(0, 2.0 * off)?,
                height: told(1, 2.0 * off)?,
                area: told(2, off * (round + 4.0 * off))?,
                underside: told(3, off)?,
            });
        }
        Ok(AlignmentBody {
            request: request.clone(),
            stretches,
            evidence: evidence(
                &request.object.source,
                message!(
                    "sections of {object} along {locator}",
                    object = request.object,
                    locator = line.locator
                ),
                off <= 0.0,
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::section::tests::{cuboid, curved, id, on_arc, service, straight};
    use super::*;
    use axiolid_core::Vec3;
    use axiolid_mesh::TriMesh;
    use axioval_engine::AlignmentService as _;

    fn ask(
        line: Centreline,
        body: TriMesh,
        range: (Option<f64>, Option<f64>),
    ) -> Result<Vec<BodyStretch>, AlignmentError> {
        service(line, &[("body", body)])
            .measure_alignment_body(&AlignmentBodyRequest {
                alignment: id("axis"),
                object: id("body"),
                from: range.0,
                to: range.1,
                inset: 0.01,
            })
            .map(|body| body.stretches)
    }

    fn is((low, high): (f64, f64), value: f64) -> bool {
        low <= value + 1.0e-7 && value <= high + 1.0e-7 && high - low < 1.0e-4
    }

    /// A body swept through sections: each a plan distance, how far it reaches
    /// to either side, and its underside and top.
    fn swept(place: impl Fn(f64, f64) -> P2, sections: &[(f64, [f64; 2], [f64; 2])]) -> TriMesh {
        let mut points = Vec::new();
        for (at, sides, heights) in sections {
            for (side, height) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let [x, y] = place(*at, sides[side]);
                points.push(Vec3::new(x, y, heights[height]));
            }
        }
        let last = u32::try_from(sections.len() - 1).unwrap() * 4;
        let mut faces = vec![0, 2, 1, 0, 3, 2];
        faces.extend([0, 1, 2, 0, 2, 3].map(|corner| last + corner));
        for section in 0..last / 4 {
            for side in 0..4 {
                let (a, b) = (4 * section + side, 4 * section + (side + 1) % 4);
                faces.extend([a, b, b + 4, a, b + 4, a + 4]);
            }
        }
        TriMesh::new(points, faces)
    }

    #[test]
    fn a_lane_narrowing_between_two_stations_is_told_where() {
        let lane = swept(
            |at, side| [at, side],
            &[
                (10.0, [0.0, 3.5], [9.8, 10.0]),
                (40.0, [0.0, 3.5], [9.8, 10.0]),
                (47.0, [0.0, 2.75], [9.8, 10.0]),
                (60.0, [0.0, 4.0], [9.8, 10.0]),
            ],
        );
        let found = ask(straight(), lane.clone(), (None, None)).unwrap();
        let [one] = &found[..] else {
            panic!("{found:?}")
        };
        assert!(is(one.start, 10.0) && is(one.end, 60.0), "{one:?}");
        assert!(
            is(one.width.least, 2.75) && is(one.width.least_station, 47.0),
            "{one:?}"
        );
        assert!(one.width.greatest.0 > 3.99 && one.width.greatest.1 < 4.0 + 1.0e-6);
        assert!(
            is(one.height.least, 0.2) && is(one.area.least, 0.55),
            "{one:?}"
        );
        let part = ask(straight(), lane, (Some(15.0), Some(35.0))).unwrap();
        assert!(is(part[0].width.least, 3.5) && is(part[0].start, 15.0));
    }

    #[test]
    fn a_haunched_deck_and_a_sagging_wire_have_their_least_and_greatest() {
        let deck = swept(
            |at, side| [at, side],
            &[
                (0.0, [-5.0, 5.0], [7.0, 10.0]),
                (50.0, [-5.0, 5.0], [8.8, 10.0]),
                (100.0, [-5.0, 5.0], [7.0, 10.0]),
            ],
        );
        let deck = ask(straight(), deck, (None, None)).unwrap()[0];
        assert!(is(deck.height.least, 1.2) && is(deck.height.least_station, 50.0));
        assert!(
            is(deck.area.least, 12.0) && is(deck.underside.greatest, -1.2),
            "{deck:?}"
        );
        assert!((deck.underside.least.0 + 3.0).abs() < 0.001, "{deck:?}");
        let wire = swept(
            |at, side| [at, side],
            &[
                (0.0, [-0.01, 0.01], [15.5, 15.52]),
                (30.0, [-0.01, 0.01], [15.35, 15.37]),
                (60.0, [-0.01, 0.01], [15.5, 15.52]),
            ],
        );
        let wire = ask(straight(), wire, (None, None)).unwrap()[0];
        assert!(is(wire.underside.least, 5.35) && is(wire.underside.least_station, 30.0));
    }

    /// A slot 2 mm long is no thinner a place for being short.
    #[test]
    fn a_notch_between_two_places_is_found() {
        let notched = swept(
            |at, side| [at, side],
            &[
                (10.0, [0.0, 3.0], [9.0, 10.0]),
                (33.333, [0.0, 3.0], [9.0, 10.0]),
                (33.334, [0.0, 1.0], [9.0, 10.0]),
                (33.335, [0.0, 3.0], [9.0, 10.0]),
                (90.0, [0.0, 3.0], [9.0, 10.0]),
            ],
        );
        let found = ask(straight(), notched, (None, None)).unwrap()[0];
        assert!(
            is(found.width.least, 1.0) && is(found.width.least_station, 33.334),
            "{found:?}"
        );
        assert!(is(found.width.greatest, 3.0) && is(found.area.least, 1.0));
    }

    /// Along a bend of 50 m the lane is as wide as it is drawn, square to it.
    #[test]
    fn a_lane_along_a_bend_keeps_its_width() {
        let sections: Vec<_> = (0..=100)
            .map(|index| (5.0 + 0.5 * f64::from(index), [1.0, 4.0], [9.8, 10.0]))
            .collect();
        let found = ask(curved(), swept(on_arc, &sections), (None, None)).unwrap();
        let [one] = &found[..] else {
            panic!("{found:?}")
        };
        // Drawn in chords, each side lies up to 0.6 mm nearer to the centre.
        for (low, high) in [one.width.least, one.width.greatest] {
            assert!(low > 2.9995 && high < 3.0005, "{one:?}");
        }
        assert!((one.area.least.0 - 0.6).abs() < 0.001, "{one:?}");
        assert!((one.start.0 - 5.0).abs() < 1.0e-5 && (one.end.1 - 55.0).abs() < 1.0e-5);
    }

    #[test]
    fn a_body_in_two_parts_has_two_stretches_and_one_beyond_the_bend_none() {
        let mut two = cuboid([10.0, 0.0, 9.0], [20.0, 1.0, 10.0]);
        let other = cuboid([30.0, 0.0, 9.0], [40.0, 2.0, 10.0]);
        two.positions.extend(other.positions);
        two.indices
            .extend(other.indices.iter().map(|index| index + 8));
        let found = ask(straight(), two, (None, None)).unwrap();
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(is(found[1].width.greatest, 2.0) && is(found[1].start, 30.0));
        let round = cuboid([-5.0, 40.0, 9.0], [5.0, 60.0, 10.0]);
        assert!(ask(curved(), round, (None, None)).is_err());
    }
}
