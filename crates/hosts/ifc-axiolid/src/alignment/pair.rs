//! Where two centrelines cross and how far apart they run in plan (#653).
//!
//! Over a stretch of half-length `h` about its middle, a line lies within
//! `κ h² / 2` of the straight piece through the middle along its tangent, `κ`
//! the certified bound on its second derivative there. Two such pieces apart
//! by more than both sags do not meet; two whose directions cannot be parallel
//! anywhere on them meet once at most, and where is found by Newton's method,
//! the miss that is left over the sine of their angle bounding how far off it
//! is. Stretches neither tells apart are halved.
//!
//! The least distance is that of the nearest two pieces less their sags. The
//! greatest is found from the distances at the ends of stretches: between them
//! the way from one line to the other is, but for the sags, no longer than at
//! the longer end.

use axiolid_evaluate::bound::curve_derivative_bounds3;
use axiolid_evaluate::{elevated_derivative, elevated_point};
use axioval_engine::{
    AlignmentCrossing, AlignmentError, AlignmentGap, AlignmentPair, AlignmentPairRequest,
};

use super::{Centreline, IfcAlignmentService, evidence, slack, stations};
use crate::library::Worded as _;

/// How closely distances are found, in metres.
const CLOSE: f64 = 1.0e-4;

/// Stretches shorter than this are not halved for a crossing.
const SHORTEST: f64 = 1.0e-3;

/// How far past its end a line still meets another there.
const TOUCHING: f64 = 1.0e-6;

/// The most pairs of stretches looked at.
const MOST: usize = 2_000_000;

type P2 = [f64; 2];

fn less(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// A line's place, direction and height at one plan distance.
#[derive(Clone, Copy)]
pub(super) struct Seen {
    pub(super) at: P2,
    way: P2,
    pub(super) height: f64,
}

/// One centreline in the model's plan.
pub(super) struct Line<'c> {
    line: &'c Centreline,
    slack: f64,
}

/// A stretch of a line, straightened.
#[derive(Clone, Copy)]
pub(super) struct Stretch {
    from: f64,
    to: f64,
    middle: Seen,
    /// How far the line leaves the straight piece, and by how much its
    /// direction leaves the middle one's.
    sag: f64,
    turn: f64,
}

impl Stretch {
    pub(super) fn sag(&self) -> f64 {
        self.sag
    }

    pub(super) fn end(&self) -> f64 {
        self.to
    }

    fn half(&self) -> f64 {
        0.5 * (self.to - self.from)
    }

    fn ends(&self) -> [P2; 2] {
        [-self.half(), self.half()]
            .map(|by| [0, 1].map(|axis| by.mul_add(self.middle.way[axis], self.middle.at[axis])))
    }
}

fn point_to(p: P2, [a, b]: [P2; 2]) -> f64 {
    let along = less(b, a);
    let square = dot(along, along);
    let share = if square > 0.0 {
        (dot(less(p, a), along) / square).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let off = less(p, a);
    (off[0] - share * along[0]).hypot(off[1] - share * along[1])
}

/// The distance between two straight pieces.
fn between(a: [P2; 2], b: [P2; 2]) -> f64 {
    let side = |[p, q]: [P2; 2], r: P2| cross(less(q, p), less(r, p));
    let straddles = |a: [P2; 2], b: [P2; 2]| side(a, b[0]) * side(a, b[1]) < 0.0;
    if straddles(a, b) && straddles(b, a) {
        return 0.0;
    }
    [
        point_to(a[0], b),
        point_to(a[1], b),
        point_to(b[0], a),
        point_to(b[1], a),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

impl<'c> Line<'c> {
    fn new(line: &'c Centreline) -> Self {
        let far = line
            .frame
            .as_ref()
            .map_or(0.0, |frame| frame.origin[0].hypot(frame.origin[1]));
        Self {
            line,
            slack: slack(line.length + far),
        }
    }

    pub(super) fn slack(&self) -> f64 {
        self.slack
    }

    pub(super) fn see(&self, at: f64) -> Result<Seen, String> {
        let at = at.clamp(0.0, self.line.length);
        let failed = |error: axiolid_contracts::GeomError| {
            message!(
                "the centreline cannot be evaluated at {at} m ({error})",
                at,
                error = error.worded()
            )
        };
        let curve = self.line.elevated();
        let point = elevated_point(curve, at).map_err(failed)?;
        let way = elevated_derivative(curve, at).map_err(failed)?;
        let (point, way) = ([point.x, point.y, point.z], [way.x, way.y, 0.0]);
        let turned = |v: [f64; 3]| -> [f64; 3] {
            self.line.frame.as_ref().map_or(v, |frame| {
                std::array::from_fn(|axis| (0..3).map(|i| frame.basis[i][axis] * v[i]).sum::<f64>())
            })
        };
        let moved = self
            .line
            .frame
            .as_ref()
            .map_or([0.0; 3], |frame| frame.origin);
        let (point, way) = (turned(point), turned(way));
        let speed = way[0].hypot(way[1]);
        Ok(Seen {
            at: [point[0] + moved[0], point[1] + moved[1]],
            way: [way[0] / speed, way[1] / speed],
            height: point[2] + moved[2],
        })
    }

    fn stretch(&self, from: f64, to: f64) -> Result<Stretch, String> {
        let bounds = curve_derivative_bounds3(&self.line.curve, from, to).ok_or_else(|| {
            message!(
                "the centreline has no certified derivative bound over [{pair}, {pair_2}] m",
                pair = from,
                pair_2 = to
            )
        })?;
        let half = 0.5 * (to - from);
        Ok(Stretch {
            from,
            to,
            middle: self.see(f64::midpoint(from, to))?,
            sag: 0.5 * bounds.second * half * half + self.slack,
            turn: bounds.second * half + self.slack,
        })
    }

    /// The line from `from` to `to`, cut where it may turn on the spot.
    pub(super) fn whole(&self, from: f64, to: f64) -> Result<Vec<Stretch>, String> {
        let mut cuts = vec![from];
        cuts.extend(
            self.line
                .breaks
                .iter()
                .copied()
                .filter(|at| *at > from && *at < to),
        );
        cuts.push(to);
        cuts.windows(2)
            .map(|pair| self.stretch(pair[0], pair[1]))
            .collect()
    }

    pub(super) fn halves(&self, stretch: &Stretch) -> Result<[Stretch; 2], String> {
        let middle = f64::midpoint(stretch.from, stretch.to);
        Ok([
            self.stretch(stretch.from, middle)?,
            self.stretch(middle, stretch.to)?,
        ])
    }
}

/// A crossing by the plan distances along both lines.
pub(super) struct Met {
    pub(super) certain: bool,
    pub(super) own: (f64, f64),
    pub(super) other: (f64, f64),
}

/// The two lines, and how many pairs of stretches were looked at.
pub(super) struct Pair<'c> {
    pub(super) own: Line<'c>,
    pub(super) other: Line<'c>,
    looked: usize,
}

impl<'c> Pair<'c> {
    pub(super) fn new(own: &'c Centreline, other: &'c Centreline) -> Self {
        Self {
            own: Line::new(own),
            other: Line::new(other),
            looked: 0,
        }
    }
}

impl Pair<'_> {
    fn look(&mut self) -> Result<(), String> {
        self.looked += 1;
        if self.looked > MOST {
            return Err(message!(
                "comparing the two centrelines takes more than {MOST} steps; a shorter range takes fewer",
                MOST
            ));
        }
        Ok(())
    }

    /// Halves the longer of two stretches.
    fn halved(&self, a: Stretch, b: Stretch) -> Result<[(Stretch, Stretch); 2], String> {
        Ok(if a.half() >= b.half() {
            self.own.halves(&a)?.map(|half| (half, b))
        } else {
            self.other.halves(&b)?.map(|half| (a, half))
        })
    }

    /// Where the two stretches, never parallel, meet if they do: how far
    /// along both, and the most either is off.
    fn solve(&self, a: &Stretch, b: &Stretch) -> Result<Option<(f64, f64, f64)>, String> {
        let (mut s, mut t) = (f64::midpoint(a.from, a.to), f64::midpoint(b.from, b.to));
        let lengths = (self.own.line.length, self.other.line.length);
        for _ in 0..40 {
            let (one, other) = (self.own.see(s)?, self.other.see(t)?);
            // Past an end the line goes on straight.
            let past = |at: f64, length: f64| at - at.clamp(0.0, length);
            let gap: P2 = [0, 1].map(|axis| {
                past(t, lengths.1).mul_add(other.way[axis], other.at[axis])
                    - past(s, lengths.0).mul_add(one.way[axis], one.at[axis])
            });
            let sine = cross(one.way, other.way);
            if sine == 0.0 {
                return Ok(None);
            }
            let (by, its) = (cross(gap, other.way) / sine, cross(gap, one.way) / sine);
            let off = by.abs().max(its.abs());
            s += by;
            t += its;
            if off <= self.own.slack + self.other.slack {
                let least = sine.abs().max(f64::MIN_POSITIVE);
                let miss = 4.0 * (self.own.slack + self.other.slack) / least + off;
                return Ok(Some((s, t, miss)));
            }
        }
        Ok(None)
    }

    pub(super) fn crossings(&mut self, from: f64, to: f64) -> Result<Vec<Met>, String> {
        let mut pending: Vec<(Stretch, Stretch)> = Vec::new();
        let others = self.other.whole(0.0, self.other.line.length)?;
        for own in self.own.whole(from, to)? {
            pending.extend(others.iter().map(|other| (own, *other)));
        }
        let mut found: Vec<Met> = Vec::new();
        while let Some((a, b)) = pending.pop() {
            self.look()?;
            if between(a.ends(), b.ends()) > a.sag + b.sag + TOUCHING {
                continue;
            }
            let angle = cross(a.middle.way, b.middle.way)
                .abs()
                .atan2(dot(a.middle.way, b.middle.way).abs());
            // Room for the solution to lie past either end.
            if angle > 2.0 * (a.turn + b.turn)
                && let Some((s, t, miss)) = self.solve(&a, &b)?
            {
                let past =
                    |at: f64, stretch: &Stretch| (stretch.from - at).max(at - stretch.to).max(0.0);
                let (by, its) = (past(s, &a), past(t, &b));
                if by <= a.half() && its <= b.half() {
                    if by <= miss + TOUCHING && its <= miss + TOUCHING {
                        found.push(Met {
                            certain: true,
                            own: (s - miss, s + miss),
                            other: (t - miss, t + miss),
                        });
                    }
                    continue;
                }
            }
            if a.half().max(b.half()) <= SHORTEST {
                found.push(Met {
                    certain: false,
                    own: (a.from, a.to),
                    other: (b.from, b.to),
                });
                continue;
            }
            pending.extend(self.halved(a, b)?);
        }
        found.sort_by(|a, b| a.own.0.total_cmp(&b.own.0));
        // Stretches side by side find one crossing twice, and lines running
        // along one another one place after another.
        let mut told: Vec<Met> = Vec::new();
        for met in found {
            match told.last_mut() {
                Some(last)
                    if met.own.0 <= last.own.1 + 2.0 * TOUCHING
                        && met.other.0 <= last.other.1 + 2.0 * TOUCHING
                        && met.other.1 >= last.other.0 - 2.0 * TOUCHING =>
                {
                    last.certain |= met.certain;
                    last.own.1 = last.own.1.max(met.own.1);
                    last.other = (last.other.0.min(met.other.0), last.other.1.max(met.other.1));
                }
                _ => told.push(met),
            }
        }
        Ok(told)
    }

    /// The least distance between the own line from `from` to `to` and all of
    /// the other, and where along the own one.
    fn least(&mut self, from: f64, to: f64) -> Result<((f64, f64), f64), String> {
        let others = self.other.whole(0.0, self.other.line.length)?;
        let mut pending = Vec::new();
        for own in self.own.whole(from, to)? {
            for other in &others {
                pending.push((between(own.ends(), other.ends()), own, *other));
            }
        }
        let (mut most, mut at) = (f64::INFINITY, from);
        let mut least = f64::INFINITY;
        while !pending.is_empty() {
            // The nearest pieces first, so that the rest fall away.
            pending.sort_by(|a, b| b.0.total_cmp(&a.0));
            let batch = pending.split_off(pending.len().saturating_sub(64));
            for (apart, a, b) in batch.into_iter().rev() {
                self.look()?;
                let sags = a.sag + b.sag;
                if apart + sags < most {
                    most = apart + sags;
                    at = nearest_along(&a, &b);
                }
                if apart - sags >= most - CLOSE || sags <= CLOSE / 4.0 {
                    least = least.min(apart - sags);
                    continue;
                }
                for (a, b) in self.halved(a, b)? {
                    let apart = between(a.ends(), b.ends());
                    if apart - a.sag - b.sag >= most - CLOSE {
                        least = least.min(apart - a.sag - b.sag);
                    } else {
                        pending.push((apart, a, b));
                    }
                }
            }
        }
        Ok(((least.max(0.0).min(most), most), at.clamp(from, to)))
    }

    /// The nearest place of the other line to one of the own: how far, and
    /// where along the other.
    fn nearest(&mut self, at: P2) -> Result<(f64, f64), String> {
        let mut pending = self.other.whole(0.0, self.other.line.length)?;
        let (mut most, mut along) = (f64::INFINITY, 0.0);
        while let Some(stretch) = pending.pop() {
            self.look()?;
            let apart = point_to(at, stretch.ends());
            if apart + stretch.sag < most {
                most = apart + stretch.sag;
                along = (f64::midpoint(stretch.from, stretch.to)
                    + dot(less(at, stretch.middle.at), stretch.middle.way))
                .clamp(stretch.from, stretch.to);
            }
            if apart - stretch.sag >= most || stretch.sag <= CLOSE / 16.0 {
                continue;
            }
            let halves = self.other.halves(&stretch)?;
            pending.extend(halves);
        }
        Ok((most, along))
    }

    /// The greatest distance from a place of the own line to the nearest of the
    /// other, and where.
    fn greatest(&mut self, from: f64, to: f64) -> Result<((f64, f64), f64), String> {
        let (mut least, mut at) = (0.0_f64, from);
        let mut most = 0.0_f64;
        let mut pending = Vec::new();
        for stretch in self.own.whole(from, to)? {
            let ends = [stretch.from, stretch.to].map(|end| self.own.see(end));
            let [first, second] = ends;
            let first = self.nearest(first?.at)?;
            let second = self.nearest(second?.at)?;
            pending.push((stretch, first, second));
        }
        while let Some((stretch, first, second)) = pending.pop() {
            for (end, (apart, _)) in [(stretch.from, first), (stretch.to, second)] {
                if apart - CLOSE / 16.0 > least {
                    least = apart - CLOSE / 16.0;
                    at = end;
                }
            }
            // The other line between the two nearest places leaves the
            // straight way by as much as its bend there allows.
            let (low, high) = (first.1.min(second.1), first.1.max(second.1));
            let sag = if high > low {
                self.other
                    .whole(low, high)?
                    .iter()
                    .map(|part| part.turn * 0.5 * (high - low))
                    .fold(0.0, f64::max)
            } else {
                0.0
            };
            // Where the nearest place leaps, no line leads between the two; but
            // no place is farther than the way to it is longer.
            let bound = first.0.max(second.0)
                + (stretch.sag + 0.5 * sag).min(stretch.half())
                + self.other.slack;
            if bound <= least + CLOSE {
                most = most.max(bound);
                continue;
            }
            let [one, other] = self.own.halves(&stretch)?;
            let middle = self.nearest(self.own.see(one.to)?.at)?;
            pending.push((one, first, middle));
            pending.push((other, middle, second));
        }
        Ok(((least, most.max(least)), at))
    }
}

/// How far along the own line the place of `a` nearest to `b` lies.
fn nearest_along(a: &Stretch, b: &Stretch) -> f64 {
    let ends = b.ends();
    let own = a.ends();
    let (mut best, mut at) = (f64::INFINITY, f64::midpoint(a.from, a.to));
    let mut consider = |share: f64| {
        let share = share.clamp(0.0, 1.0);
        let p = [0, 1].map(|axis| (own[1][axis] - own[0][axis]).mul_add(share, own[0][axis]));
        let apart = point_to(p, ends);
        if apart < best {
            best = apart;
            at = (a.to - a.from).mul_add(share, a.from);
        }
    };
    let along = less(own[1], own[0]);
    let square = dot(along, along);
    for share in [0.5, 0.0, 1.0] {
        consider(share);
    }
    if square > 0.0 {
        for end in ends {
            consider(dot(less(end, own[0]), along) / square);
        }
        let its = less(ends[1], ends[0]);
        let across = cross(along, its);
        if across != 0.0 {
            consider(cross(less(ends[0], own[0]), its) / across);
        }
    }
    at
}

impl IfcAlignmentService {
    /// How two alignments lie to one another in plan.
    pub(super) fn pair(
        &self,
        request: &AlignmentPairRequest,
    ) -> Result<AlignmentPair, AlignmentError> {
        let unavailable = AlignmentError::Unavailable;
        let own = self.centreline(&request.alignment)?;
        let other = self.centreline(&request.other)?;
        let end = |station: Option<f64>, without: f64| {
            station.map_or(Ok(without), |station| own.distance_of(station))
        };
        let (from, to) = (end(request.from, 0.0)?, end(request.to, own.length)?);
        if from > to {
            return Err(AlignmentError::InvalidMeasurement);
        }
        let mut pair = Pair::new(own, other);
        let label = |line: &Centreline, (low, high): (f64, f64)| {
            let within = (low.clamp(0.0, line.length), high.clamp(0.0, line.length));
            stations(
                line.stationing.as_ref().map_err(Clone::clone)?.as_ref(),
                within,
            )
        };
        let mut crossings = Vec::new();
        for met in pair.crossings(from, to).map_err(unavailable)? {
            let (s, t) = (
                f64::midpoint(met.own.0, met.own.1),
                f64::midpoint(met.other.0, met.other.1),
            );
            let (one, its) = (
                pair.own.see(s).map_err(unavailable)?,
                pair.other.see(t).map_err(unavailable)?,
            );
            let (by, over) = (
                0.5 * (met.own.1 - met.own.0),
                0.5 * (met.other.1 - met.other.0),
            );
            let spread = |line: &Line<'_>, at: f64, half: f64| -> Result<(f64, f64), String> {
                let (low, high) = ((at - half).max(0.0), (at + half).min(line.line.length));
                let bounds = curve_derivative_bounds3(&line.line.curve, low, high.max(low))
                    .ok_or_else(|| {
                        message!(
                            "the centreline has no certified derivative bound at {at} m",
                            at
                        )
                    })?;
                Ok((
                    bounds.first * half + line.slack,
                    bounds.second * half + line.slack,
                ))
            };
            let (rise, turn) = spread(&pair.own, s, by).map_err(unavailable)?;
            let (its_rise, its_turn) = spread(&pair.other, t, over).map_err(unavailable)?;
            let angle = cross(one.way, its.way)
                .abs()
                .atan2(dot(one.way, its.way).abs());
            let off = turn + its_turn;
            crossings.push(AlignmentCrossing {
                certain: met.certain,
                station: label(own, met.own).map_err(unavailable)?,
                other_station: label(other, met.other).map_err(unavailable)?,
                angle: (
                    (angle - off).max(0.0),
                    (angle + off).min(std::f64::consts::FRAC_PI_2),
                ),
                height: (
                    its.height - one.height - rise - its_rise,
                    its.height - one.height + rise + its_rise,
                ),
                at: one.at,
                within: by + pair.own.slack,
            });
        }
        let (least, nearest) = pair.least(from, to).map_err(unavailable)?;
        let (greatest, farthest) = pair.greatest(from, to).map_err(unavailable)?;
        let gap = |distance, at: f64| -> Result<AlignmentGap, AlignmentError> {
            Ok(AlignmentGap {
                distance,
                station: label(own, (at, at)).map_err(unavailable)?,
            })
        };
        let locator = [
            own.locator.clone(),
            other.locator.clone(),
            format!("{from:.3}..{to:.3}"),
        ]
        .join(":beside:");
        Ok(AlignmentPair {
            request: request.clone(),
            crossings,
            least: gap(least, nearest)?,
            greatest: gap(greatest, farthest)?,
            evidence: evidence(&request.alignment.source, locator, true),
        })
    }
}
