//! Heights along a run: lines over a length, and the highest of many.

/// Lengths along a run closer than this are one, in metres.
pub(super) const ROUNDING: f64 = 1.0e-8;

/// A straight line from `(a, za)` to `(b, zb)`, `a < b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Line {
    pub(super) a: f64,
    pub(super) b: f64,
    pub(super) za: f64,
    pub(super) zb: f64,
}

impl Line {
    /// The line between two points, `None` where they stand over each other.
    pub(super) fn between(p: [f64; 2], q: [f64; 2]) -> Option<Self> {
        let (p, q) = if p[0] <= q[0] { (p, q) } else { (q, p) };
        (q[0] - p[0] > ROUNDING).then_some(Self {
            a: p[0],
            b: q[0],
            za: p[1],
            zb: q[1],
        })
    }

    pub(super) fn at(&self, s: f64) -> f64 {
        let share = (s - self.a) / (self.b - self.a);
        self.za + (self.zb - self.za) * share
    }

    /// The part from `a` to `b`.
    pub(super) fn cut(&self, a: f64, b: f64) -> Self {
        Self {
            a,
            b,
            za: self.at(a),
            zb: self.at(b),
        }
    }

    fn flipped(&self) -> Self {
        Self {
            za: -self.za,
            zb: -self.zb,
            ..*self
        }
    }
}

/// Lines beside one another in order, none over another.
pub(super) type Profile = Vec<Line>;

/// The places where one of `lines` begins or ends, in order.
pub(super) fn places<'l>(lines: impl IntoIterator<Item = &'l Line>) -> Vec<f64> {
    distinct(
        lines
            .into_iter()
            .flat_map(|line| [line.a, line.b])
            .collect(),
    )
}

/// `places` in order, each once.
pub(super) fn distinct(mut places: Vec<f64>) -> Vec<f64> {
    places.sort_by(f64::total_cmp);
    places.dedup_by(|next, held| *next - *held <= ROUNDING);
    places
}

/// The highest of `lines` everywhere.
pub(super) fn highest(lines: Vec<Line>) -> Profile {
    highest_below(lines, &[], |_| f64::INFINITY)
}

/// The highest of `lines` everywhere, of those no higher in the middle of a
/// part than `below` allows there. Parts end at `cuts` too.
pub(super) fn highest_below(
    mut lines: Vec<Line>,
    cuts: &[f64],
    below: impl Fn(f64) -> f64,
) -> Profile {
    let ends = lines.iter().flat_map(|line| [line.a, line.b]);
    let cuts = distinct(ends.chain(cuts.iter().copied()).collect());
    lines.sort_by(|p, q| p.a.total_cmp(&q.a));
    let mut found = Profile::new();
    let mut waiting = lines.into_iter().peekable();
    let mut open: Vec<Line> = Vec::new();
    for pair in cuts.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        while let Some(line) = waiting.next_if(|line| line.a <= from + ROUNDING) {
            open.push(line);
        }
        open.retain(|line| line.b >= to - ROUNDING);
        let middle = f64::midpoint(from, to);
        let most = below(middle);
        let admitted: Vec<Line> = open
            .iter()
            .filter(|line| line.at(middle) <= most)
            .map(|line| line.cut(from, to))
            .collect();
        split(&admitted, from, to, 0, &mut found);
    }
    found
}

/// The lowest of `lines` everywhere.
pub(super) fn lowest(lines: &[Line]) -> Profile {
    highest(lines.iter().map(Line::flipped).collect())
        .iter()
        .map(Line::flipped)
        .collect()
}

/// The highest of `lines`, all of which span from `from` to `to`, split where
/// another takes over.
fn split(lines: &[Line], from: f64, to: f64, depth: usize, found: &mut Profile) {
    let best = |at: f64, other: f64| {
        lines.iter().max_by(|p, q| {
            (p.at(at).total_cmp(&q.at(at))).then(p.at(other).total_cmp(&q.at(other)))
        })
    };
    let (Some(first), Some(last)) = (best(from, to), best(to, from)) else {
        return;
    };
    let (rise, fall) = (first.at(from) - last.at(from), last.at(to) - first.at(to));
    let at = from + (to - from) * rise / (rise + fall);
    if depth > 24
        || rise + fall <= 1.0e-12
        || at - from <= ROUNDING
        || to - at <= ROUNDING
        || !at.is_finite()
    {
        let top = Line {
            a: from,
            b: to,
            za: first.at(from),
            zb: last.at(to),
        };
        push(found, top);
        return;
    }
    split(lines, from, at, depth + 1, found);
    split(lines, at, to, depth + 1, found);
}

/// Adds `line`, joined to the last one where they are one straight line.
fn push(found: &mut Profile, line: Line) {
    if let Some(last) = found.last_mut()
        && line.a - last.b <= ROUNDING
        && (last.zb - line.za).abs() <= 1.0e-10
    {
        let joined = Line {
            a: last.a,
            b: line.b,
            za: last.za,
            zb: line.zb,
        };
        if (joined.at(line.a) - line.za).abs() <= 1.0e-10 {
            *last = joined;
            return;
        }
    }
    found.push(line);
}

/// The line of `profile` over `s`.
pub(super) fn over(profile: &[Line], s: f64) -> Option<&Line> {
    let next = profile.partition_point(|line| line.b < s);
    profile.get(next).filter(|line| line.a <= s)
}

/// The least and greatest height of `profile` between `a` and `b`; infinite
/// and turned about where nothing lies there.
pub(super) fn range(profile: &[Line], a: f64, b: f64) -> (f64, f64) {
    let from = profile.partition_point(|line| line.b < a);
    let mut found = (f64::INFINITY, f64::NEG_INFINITY);
    for line in profile[from..].iter().take_while(|line| line.a <= b) {
        for z in [
            line.at(a.clamp(line.a, line.b)),
            line.at(b.clamp(line.a, line.b)),
        ] {
            found = (found.0.min(z), found.1.max(z));
        }
    }
    found
}

/// The parts of `from..to` no line of `profile` lies over.
pub(super) fn uncovered(profile: &[Line], from: f64, to: f64) -> Vec<(f64, f64)> {
    let mut found = Vec::new();
    let mut reached = from;
    for line in profile {
        if line.a - reached > ROUNDING && reached < to {
            found.push((reached, line.a.min(to)));
        }
        reached = reached.max(line.b);
    }
    if to - reached > ROUNDING {
        found.push((reached, to));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: f64, b: f64, za: f64, zb: f64) -> Line {
        Line { a, b, za, zb }
    }

    #[test]
    fn the_highest_changes_where_lines_cross() {
        let found = highest(vec![line(0.0, 2.0, 0.0, 2.0), line(0.0, 2.0, 1.0, 1.0)]);
        assert_eq!(found, [line(0.0, 1.0, 1.0, 1.0), line(1.0, 2.0, 1.0, 2.0)]);
        let found = lowest(&[line(0.0, 2.0, 0.0, 2.0), line(1.0, 3.0, 0.5, 0.5)]);
        assert_eq!(found, [line(0.0, 1.0, 0.0, 1.0), line(1.0, 3.0, 0.5, 0.5)]);
        assert_eq!(uncovered(&found, -1.0, 4.0), [(-1.0, 0.0), (3.0, 4.0)]);
    }
}
