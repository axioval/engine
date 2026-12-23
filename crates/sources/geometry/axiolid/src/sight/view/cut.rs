//! What is left of a target triangle once every blocker piece's shadow is cut
//! from it (#555): blockers hide a target together.
//!
//! A piece hides the points where every one of its rows is positive or zero:
//! at zero the ray only touches it, which blocks a view as crossing does. That
//! is a closed convex polygon of the triangle, its **shadow**. The shadows are
//! cut away one after another, each part left staying convex. The points no
//! shadow holds are open in the triangle, so there are none unless a part with
//! area is left: two walls standing end to end hide what lies behind their
//! seam, and two a hair apart do not.
//!
//! What is left is in view, all of it, from an eye known exactly; the middle
//! of a part is where a ray through it is tried.
//!
//! A part's sides lie on the triangle's own or on some row's zero line, and
//! its corners where two of those meet. However many cuts are made, a corner
//! is one cross product of two rows' values, so its sign against a third stays
//! as cheap as at first.

use std::cell::OnceCell;

use axiolid_core::Point3;
use axiolid_exact::{Arith, Dyadic, Interval};
use axiolid_guarantees::Sign;

use super::{Refusal, Region, Row, Steps, Vector, cross, dot, sign};

/// The parts one target may be cut into: past them it is undecided. They bound
/// the memory; the work is bounded by its steps.
const PARTS: usize = 20_000;

/// A line on the triangle: one of its sides, or where a row is zero. Its
/// values at the triangle's corners give its value anywhere on it.
#[derive(Clone, Copy)]
enum Line<'r> {
    /// Where the weight of this corner is zero.
    Side(usize),
    Zero(&'r Row<'r>),
}

impl Line<'_> {
    fn near(&self) -> Vector<Interval> {
        match self {
            Self::Side(corner) => unit(*corner).map(Interval::point),
            Self::Zero(row) => row.near,
        }
    }

    fn exact(&self) -> Vector<Dyadic> {
        match self {
            Self::Side(corner) => unit(*corner).map(Dyadic::from_f64),
            Self::Zero(row) => [0, 1, 2].map(|corner| row.exact(corner).clone()),
        }
    }
}

fn unit(corner: usize) -> [f64; 3] {
    [0, 1, 2].map(|k| if k == corner { 1.0 } else { 0.0 })
}

/// A corner of a part: where two lines meet, by its weights at the
/// triangle's corners up to a positive factor.
struct Meeting<'r> {
    of: [Line<'r>; 2],
    /// Whether the lines' product has to be turned for its weights to be
    /// positive.
    turned: bool,
    near: Vector<Interval>,
    exact: OnceCell<Vector<Dyadic>>,
}

impl<'r> Meeting<'r> {
    /// Where two lines meet that are known to at one point of the triangle.
    fn new(of: [Line<'r>; 2], steps: &Steps) -> Self {
        let mut found = Self {
            near: cross(&of[0].near(), &of[1].near()),
            of,
            turned: false,
            exact: OnceCell::new(),
        };
        let sum = |weights: &Vector<Interval>| weights[0].add(&weights[1]).add(&weights[2]);
        let total = sign(
            steps,
            || sum(&found.near),
            || {
                let [a, b, c] = found.exact();
                a.add(b).add(c)
            },
        );
        if total == Sign::Negative {
            found.turned = true;
            found.near = [0, 1, 2].map(|k| found.near[k].neg());
            found.exact = OnceCell::new();
        }
        found
    }

    fn exact(&self) -> &Vector<Dyadic> {
        self.exact.get_or_init(|| {
            let weights = cross(&self.of[0].exact(), &self.of[1].exact());
            if self.turned {
                weights.map(|weight| weight.neg())
            } else {
                weights
            }
        })
    }

    fn side(&self, row: &Row<'_>, steps: &Steps) -> Sign {
        sign(
            steps,
            || dot(&self.near, &row.near),
            || dot(self.exact(), &Line::Zero(row).exact()),
        )
    }
}

/// A convex polygon with area on the triangle: its corners in order, each
/// with the line its next side lies on.
type Part<'r> = Vec<(std::rc::Rc<Meeting<'r>>, Line<'r>)>;

/// The whole triangle as a part.
fn whole<'r>(steps: &Steps) -> Part<'r> {
    // The side after corner `k` is where the weight of `k + 2` is zero; the
    // corner is where the weights of the two others are.
    (0..3)
        .map(|k| {
            let of = [Line::Side((k + 1) % 3), Line::Side((k + 2) % 3)];
            (
                std::rc::Rc::new(Meeting::new(of, steps)),
                Line::Side((k + 2) % 3),
            )
        })
        .collect()
}

/// The part on the `keep` side of a row that is zero across it.
fn clip<'r>(
    part: &Part<'r>,
    row: &'r Row<'r>,
    sides: &[Sign],
    keep: Sign,
    steps: &Steps,
) -> Part<'r> {
    let line = Line::Zero(row);
    let mut out = Vec::with_capacity(part.len() + 1);
    let meet = |side: Line<'r>| std::rc::Rc::new(Meeting::new([side, line], steps));
    for (index, (corner, side)) in part.iter().enumerate() {
        let (here, next) = (sides[index], sides[(index + 1) % part.len()]);
        if here == keep {
            out.push((corner.clone(), *side));
            if next != keep && next != Sign::Zero {
                out.push((meet(*side), line));
            }
        } else if here == Sign::Zero {
            out.push((corner.clone(), if next == keep { *side } else { line }));
        } else if next == keep {
            out.push((meet(*side), *side));
        }
    }
    out
}

/// What is left of `part` outside a region's shadow, or `None` where the
/// shadow takes no area from it.
fn outside<'r>(part: &Part<'r>, region: &'r Region<'r>, steps: &Steps) -> Option<Vec<Part<'r>>> {
    // A row the whole part lies beyond leaves it as it is, whatever the
    // others cut.
    let all: Vec<Vec<Sign>> = region
        .rows
        .iter()
        .map(|row| {
            part.iter()
                .map(|(corner, _)| corner.side(row, steps))
                .collect()
        })
        .collect();
    if all.iter().any(|sides| !sides.contains(&Sign::Positive)) {
        return None;
    }
    let mut left = Vec::new();
    let mut inside: Option<Part<'r>> = None;
    for (row, sides) in region.rows.iter().zip(all) {
        if !sides.contains(&Sign::Negative) {
            continue;
        }
        let (current, sides) = match &inside {
            None => (part, sides),
            Some(inside) => (
                inside,
                inside
                    .iter()
                    .map(|(corner, _)| corner.side(row, steps))
                    .collect(),
            ),
        };
        if !sides.contains(&Sign::Negative) {
            continue;
        }
        if !sides.contains(&Sign::Positive) {
            return None;
        }
        left.push(clip(current, row, &sides, Sign::Negative, steps));
        inside = Some(clip(current, row, &sides, Sign::Positive, steps));
    }
    Some(left)
}

/// What the regions leave of the triangle.
pub(super) struct Cut<'r> {
    left: Vec<Part<'r>>,
    /// The blockers whose shadows took something, in order.
    pub(super) used: Vec<usize>,
}

impl Cut<'_> {
    /// Whether nothing is left: the blockers used hide the triangle.
    pub(super) fn hides(&self) -> bool {
        self.left.is_empty()
    }

    /// The middle of each part left, on the triangle, rounded.
    pub(super) fn middles(&self, [a, b, c]: [Point3; 3]) -> Vec<Point3> {
        self.left
            .iter()
            .map(|part| {
                let sum = part.iter().fold(Point3::ZERO, |sum, (corner, _)| {
                    let weights = corner.exact();
                    let total = weights[0].add(&weights[1]).add(&weights[2]);
                    let (whole, scale) = total.approx_parts();
                    let share = |k: usize| {
                        let (part, power) = weights[k].approx_parts();
                        // Neither power alone need be in range; their gap is.
                        part / whole * 2_f64.powi(i32::try_from(power - scale).unwrap_or(i32::MIN))
                    };
                    sum + a * share(0) + b * share(1) + c * share(2)
                });
                #[allow(clippy::cast_precision_loss)]
                let count = part.len() as f64;
                sum / count
            })
            .collect()
    }
}

/// Cuts the shadows of the regions of `among` from the triangle; `None` past
/// [`PARTS`], counted in `parts` over the whole target.
pub(super) fn cut<'r>(
    regions: impl Iterator<Item = &'r Region<'r>>,
    parts: &mut usize,
    steps: &Steps,
) -> Result<Option<Cut<'r>>, Refusal> {
    let mut found = Cut {
        left: vec![whole(steps)],
        used: Vec::new(),
    };
    for region in regions {
        let mut next = Vec::with_capacity(found.left.len());
        for part in std::mem::take(&mut found.left) {
            if steps.exhausted() {
                return Err(Refusal::Exhausted);
            }
            match outside(&part, region, steps) {
                None => next.push(part),
                Some(rest) => {
                    *parts += rest.len();
                    if *parts > PARTS {
                        return Ok(None);
                    }
                    if !found.used.contains(&region.blocker) {
                        found.used.push(region.blocker);
                    }
                    next.extend(rest);
                }
            }
        }
        found.left = next;
        if found.hides() {
            break;
        }
    }
    Ok(Some(found))
}
