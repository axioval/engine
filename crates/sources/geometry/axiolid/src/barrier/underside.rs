//! The gap between a run's underside and the surface beneath it.
//!
//! The underside is the lowest material at each place along the run. It is
//! told apart where it jumps: a part over no more than the stated width that
//! stands on the surface is a support, and one with lower parts to both sides
//! a break between bars. Both are left out.

use axioval_engine::{BarrierGap, BarrierUnderside};

use super::profile::{Line, distinct, over, range, uncovered};
use super::{Scene, Stretch};

/// How near the surface a support comes, in metres.
const TOUCH: f64 = 0.01;

/// A change of height at one place greater than this is a jump, in metres.
const JUMP: f64 = 1.0e-3;

/// Distances this close to a band's end lie in it: places far from the origin
/// are rounded by nearly as much.
const LEVEL: f64 = 1.0e-8;

/// A part of the underside between two jumps.
#[derive(Clone, Debug)]
struct Part {
    from: f64,
    to: f64,
    /// Empty where nothing of the barrier lies.
    lines: Vec<Line>,
    left_out: bool,
}

impl Part {
    fn ends(&self) -> (f64, f64) {
        match (self.lines.first(), self.lines.last()) {
            (Some(first), Some(last)) => (first.za, last.zb),
            _ => (f64::INFINITY, f64::INFINITY),
        }
    }
}

pub(super) fn underside(
    scene: &Scene,
    stretch: &Stretch,
    band: (f64, f64),
    (supports, bridged): (f64, f64),
    gaps: &mut Vec<BarrierGap>,
) -> Option<BarrierUnderside> {
    let off = scene.off + scene.surface_off;
    let at = |s: f64, z: f64| scene.place(&stretch.run, [s, 0.0, z]);
    let mut parts = parts(stretch);
    let mut open = false;
    for part in &mut parts {
        let low = part.lines.iter().any(|line| {
            let (_, floor) = range(&stretch.floor, line.a, line.b);
            let mut places: Vec<f64> = [line.a, line.b].into();
            places.extend(stretch.floor.iter().flat_map(|held| [held.a, held.b]));
            line.za.min(line.zb) <= floor + TOUCH + off
                && places
                    .into_iter()
                    .filter(|s| line.a <= *s && *s <= line.b)
                    .any(|s| line.at(s) - range(&stretch.floor, s, s).1 <= TOUCH + off)
        });
        let width = part.to - part.from;
        if !low || width - 2.0 * off > supports + 1.0e-9 {
            continue;
        }
        open |= width + 2.0 * off > supports + 1.0e-9;
        part.left_out = true;
    }
    if open {
        gaps.push(BarrierGap {
            why: "whether a support is narrow enough to be left out is not known: the body is \
                  only known within its tessellation"
                .to_owned(),
            at: at(stretch.from, 0.0),
        });
        return None;
    }
    pass_over(&mut parts, bridged + 1.0e-9);
    let measured: Vec<Line> = parts
        .iter()
        .filter(|part| !part.left_out)
        .flat_map(|part| part.lines.iter().copied())
        .collect();
    for part in parts
        .iter()
        .filter(|part| !part.left_out && part.lines.is_empty())
    {
        gaps.push(BarrierGap {
            why: message!(
                "nothing of the barrier lies above {length:.3} m of the surface, more than the \
                 breaks passed over",
                length = part.to - part.from
            ),
            at: at(f64::midpoint(part.from, part.to), 0.0),
        });
    }
    measure(scene, stretch, &measured, (band, off))
}

/// The underside of the stretch, split where it jumps and where nothing is.
fn parts(stretch: &Stretch) -> Vec<Part> {
    let within: Vec<Line> = stretch
        .under
        .iter()
        .filter_map(|line| {
            let (a, b) = (line.a.max(stretch.from), line.b.min(stretch.to));
            (b - a > super::profile::ROUNDING).then(|| line.cut(a, b))
        })
        .collect();
    let mut found: Vec<Part> = Vec::new();
    for line in &within {
        match found.last_mut() {
            Some(part)
                if line.a - part.to <= super::profile::ROUNDING
                    && (part.ends().1 - line.za).abs() <= JUMP =>
            {
                part.to = line.b;
                part.lines.push(*line);
            }
            _ => found.push(Part {
                from: line.a,
                to: line.b,
                lines: vec![*line],
                left_out: false,
            }),
        }
    }
    for (from, to) in uncovered(&within, stretch.from, stretch.to) {
        found.push(Part {
            from,
            to,
            lines: Vec::new(),
            left_out: false,
        });
    }
    found.sort_by(|p, q| p.from.total_cmp(&q.from));
    found
}

/// Leaves out the parts between lower ones that are no wider than `bridged`,
/// narrow ones first; two such beside each other count together.
fn pass_over(parts: &mut [Part], bridged: f64) {
    // Each group of parts as one: its members, its ends' heights.
    let mut groups: Vec<(usize, usize, f64, f64)> = parts
        .iter()
        .enumerate()
        .map(|(index, part)| {
            let (za, zb) = part.ends();
            (index, index, za, zb)
        })
        .collect();
    loop {
        let width = |group: &(usize, usize, f64, f64)| parts[group.1].to - parts[group.0].from;
        let next = (1..groups.len().saturating_sub(1))
            .filter(|index| {
                let (_, _, za, zb) = groups[*index];
                groups[index - 1].3 < za - JUMP
                    && groups[index + 1].2 < zb - JUMP
                    && width(&groups[*index]) <= bridged
            })
            .min_by(|p, q| width(&groups[*p]).total_cmp(&width(&groups[*q])));
        let Some(index) = next else {
            return;
        };
        let (from, to, _, _) = groups[index];
        for part in &mut parts[from..=to] {
            part.left_out = true;
        }
        // It is one with the higher of its neighbours.
        if groups[index - 1].3 >= groups[index + 1].2 {
            groups[index - 1].1 = to;
        } else {
            groups[index + 1].0 = from;
        }
        groups.remove(index);
    }
}

/// The part of a step at whose ends a distance is `ends` and it lies within
/// `band`, as shares of the step.
fn within(ends: [f64; 2], band: (f64, f64)) -> (f64, f64) {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (value, limit) in [
        (ends, band.0 - LEVEL),
        ([-ends[0], -ends[1]], -band.1 - LEVEL),
    ] {
        let (first, last) = (value[0] - limit, value[1] - limit);
        if first < 0.0 && last < 0.0 {
            return (0.0, 0.0);
        }
        if first < 0.0 {
            from = from.max(first / (first - last));
        } else if last < 0.0 {
            to = to.min(first / (first - last));
        }
    }
    (from, to.max(from))
}

fn measure(
    scene: &Scene,
    stretch: &Stretch,
    lines: &[Line],
    (band, off): ((f64, f64), f64),
) -> Option<BarrierUnderside> {
    let mut least = ((f64::INFINITY, f64::INFINITY), [0.0; 3]);
    let mut greatest = ((f64::NEG_INFINITY, f64::NEG_INFINITY), [0.0; 3]);
    let (mut length, mut sure, mut may) = (0.0, 0.0, 0.0);
    let floors: Vec<f64> = stretch
        .floor
        .iter()
        .flat_map(|line| [line.a - off, line.a + off, line.b - off, line.b + off])
        .collect();
    for line in lines {
        let mut places: Vec<f64> = floors
            .iter()
            .copied()
            .filter(|s| line.a < *s && *s < line.b)
            .collect();
        places.extend([line.a, line.b]);
        for pair in distinct(places).windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let middle = f64::midpoint(a, b);
            let Some(floor) = over(&stretch.floor, middle) else {
                continue;
            };
            let mut held = [[0.0; 2]; 2];
            for (index, s) in [a, b].into_iter().enumerate() {
                let (low, high) = if off > 0.0 {
                    range(&stretch.floor, s - off, s + off)
                } else {
                    (floor.at(s), floor.at(s))
                };
                let z = line.at(s);
                // Posts let into the floor stand on it.
                let gap = ((z - off - high).max(0.0), (z + off - low).max(0.0));
                let place = scene.place(&stretch.run, [s, 0.0, z]);
                if gap.0 < least.0.0 {
                    least = ((gap.0, least.0.1), place);
                }
                least.0.1 = least.0.1.min(gap.1);
                if gap.1 > greatest.0.1 {
                    greatest = ((greatest.0.0, gap.1), place);
                }
                greatest.0.0 = greatest.0.0.max(gap.0);
                held[0][index] = gap.0;
                held[1][index] = gap.1;
            }
            let [low, high] = held;
            let spans = |a: (f64, f64), b: (f64, f64)| (a.1.min(b.1) - a.0.max(b.0)).max(0.0);
            length += b - a;
            let all = (f64::NEG_INFINITY, f64::INFINITY);
            sure += (b - a) * spans(within(low, (band.0, all.1)), within(high, (all.0, band.1)));
            may += (b - a) * spans(within(high, (band.0, all.1)), within(low, (all.0, band.1)));
        }
    }
    if length <= 0.0 {
        return None;
    }
    // Every part may be longer or shorter by twice what the body is off.
    #[allow(clippy::cast_precision_loss)]
    let slack = 2.0 * off * lines.len() as f64;
    let whole = stretch.to - stretch.from + 2.0 * off;
    let spread =
        |(low, high): (f64, f64)| ((low - slack).max(0.0), (high + slack).min(whole).max(low));
    Some(BarrierUnderside {
        run: scene.run(stretch),
        least: (least.0.0.min(least.0.1), least.0.1),
        greatest: (greatest.0.0, greatest.0.1.max(greatest.0.0)),
        length: spread((length, length)),
        band_length: spread((sure, may.max(sure))),
        least_at: least.1,
        greatest_at: greatest.1,
    })
}
