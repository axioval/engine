//! Reach discs: how far an object reaches where it states its reach as a
//! length, such as a crane's jib. The disc lies in plan about the object's
//! placement point (the origin its source places it at), never about its
//! footprint: a slewing jib's body says nothing about where it reaches.
//!
//! `effective-coverage` covers by such discs, `distance` measures from and
//! to them, and `reach-overlap` asks which of them overlap; all three read
//! the radius and the placement here, alike:
//!
//! - a radius is a length quantity of at least zero, or a measured interval
//!   of one. One not stated (absent, null or blank) is told apart from one
//!   that cannot be read: a bare number states no unit, so it is no length;
//! - a centre is the placement's origin, read from the object-frame
//!   service, so a turned placement and a body modelled off its origin move
//!   nothing.
//!
//! Two discs need no polygons: they lie `d − (r₁ + r₂)` apart, `d` the
//! distance of their centres, and reach that deep into one another where it
//! is negative. Every step of that is bracketed by its own rounding error,
//! found exactly, so the interval holds the exact result of the coordinates
//! and radii as they are read and is a point wherever nothing rounded.

use axioval_engine::{NotEvaluatedReason, ObjectFrameServiceHandle, RuleContext};
use axioval_ir::{Evidence, ObjectId, PropertyValue, QuantityDimension};

use crate::selection::object_by_id;
use crate::support::{PropertyRef, Unavailable, display, resolve, undefined};

/// An interval `(lower, upper)`.
pub(crate) type Span = (f64, f64);

/// A length an object states.
pub(crate) enum Stated {
    /// The interval it lies in, a point where it is stated exactly.
    Length(Span, Vec<Evidence>),
    /// Not stated: absent, null or blank.
    Missing(Vec<Evidence>),
    /// It cannot be read, or is no length.
    Unknown(Unavailable),
}

/// The length `object` states under `property`.
pub(crate) fn length(
    context: &RuleContext<'_>,
    object: &ObjectId,
    property: PropertyRef<'_>,
) -> Stated {
    stated(context, object, property, QuantityDimension::Length)
}

/// The angle in radians `object` states under `property`, as
/// [`Stated::Length`] is a length.
pub(crate) fn angle(
    context: &RuleContext<'_>,
    object: &ObjectId,
    property: PropertyRef<'_>,
) -> Stated {
    stated(context, object, property, QuantityDimension::PlaneAngle)
}

fn stated(
    context: &RuleContext<'_>,
    object: &ObjectId,
    property: PropertyRef<'_>,
    dimension: QuantityDimension,
) -> Stated {
    let Some(found) = object_by_id(context, object) else {
        return Stated::Unknown((
            NotEvaluatedReason::IncompleteEvidence,
            message!("{object} is not in the project", object),
        ));
    };
    let resolved = match resolve(context, found, property) {
        Ok(resolved) => resolved,
        Err((reason, message)) => {
            return Stated::Unknown((
                reason,
                message!(
                    "{property} of {object}: {message}",
                    property,
                    object,
                    message
                ),
            ));
        }
    };
    let cited = resolved.evidence();
    let value = resolved.value();
    if undefined(value) {
        return Stated::Missing(cited);
    }
    match value.and_then(|value| span(value, dimension)) {
        Some(span) => Stated::Length(span, cited),
        None if dimension == QuantityDimension::PlaneAngle => Stated::Unknown((
            NotEvaluatedReason::InvalidEvidence,
            message!(
                "{property} of {object} is {value}, not an angle",
                property,
                object,
                value = display(value)
            ),
        )),
        None => Stated::Unknown((
            NotEvaluatedReason::InvalidEvidence,
            message!(
                "{property} of {object} is {value}, not a length",
                property,
                object,
                value = display(value)
            ),
        )),
    }
}

/// The radius `object` states under `property`: a length of at least zero.
pub(crate) fn radius(
    context: &RuleContext<'_>,
    object: &ObjectId,
    property: PropertyRef<'_>,
) -> Stated {
    match length(context, object, property) {
        Stated::Length((lower, upper), _) if lower < 0.0 => Stated::Unknown((
            NotEvaluatedReason::InvalidEvidence,
            message!(
                "{property} of {object} is {message}, and a reach is not negative",
                property,
                object,
                message = if lower < upper {
                    message!("between {lower} and {upper} m", lower, upper)
                } else {
                    axioval_ir::wording::quantity(lower, "m")
                }
            ),
        )),
        stated => stated,
    }
}

/// A quantity of `asked` as the interval it lies in, stated or measured.
fn span(value: &PropertyValue, asked: QuantityDimension) -> Option<Span> {
    match value {
        PropertyValue::Quantity { value, dimension } if *dimension == asked => {
            Some((*value, *value))
        }
        PropertyValue::Measured {
            lower,
            upper,
            dimension: Some(dimension),
        } if *dimension == asked => Some((*lower, *upper)),
        _ => None,
    }
    .filter(|(lower, upper)| lower.is_finite() && upper.is_finite() && lower <= upper)
}

/// Where `object` is placed in plan, in the frame the geometry services
/// measure in: every source of a session is measured about one local origin
/// (#372), so the centres of two sources compare as their bodies do.
pub(crate) fn centre(
    context: &RuleContext<'_>,
    object: &ObjectId,
) -> Result<([f64; 2], Evidence), Unavailable> {
    let frames = context
        .services
        .get::<ObjectFrameServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "object-frame service is not registered".to_owned(),
            )
        })?;
    let frame = frames.object_frame(object).map_err(|error| {
        let (reason, _) = crate::body_extent::frame_error(&error);
        (
            reason,
            message!(
                "the placement of {object} cannot be read: {error}",
                object,
                error
            ),
        )
    })?;
    let [x, y, _] = frame.frame().origin().coordinates_metres();
    Ok(([x, y], frame.evidence().clone()))
}

/// The disc an object reaches in plan.
#[derive(Clone, Debug)]
pub(crate) struct Disc {
    pub(crate) centre: [f64; 2],
    pub(crate) radius: Span,
    pub(crate) evidence: Vec<Evidence>,
}

/// Why an object's disc is not known.
pub(crate) enum NoDisc {
    /// It states no radius.
    Missing(Vec<Evidence>),
    Unknown(Unavailable),
}

impl Disc {
    /// The disc of the radius `object` states under `property`, about its
    /// placement point.
    pub(crate) fn of(
        context: &RuleContext<'_>,
        object: &ObjectId,
        property: PropertyRef<'_>,
    ) -> Result<Self, NoDisc> {
        let (radius, mut evidence) = match radius(context, object, property) {
            Stated::Length(radius, evidence) => (radius, evidence),
            Stated::Missing(evidence) => return Err(NoDisc::Missing(evidence)),
            Stated::Unknown(unavailable) => return Err(NoDisc::Unknown(unavailable)),
        };
        let (centre, placed) = centre(context, object).map_err(NoDisc::Unknown)?;
        evidence.push(placed);
        Ok(Self {
            centre,
            radius,
            evidence,
        })
    }

    /// The plan box holding the disc at its largest.
    pub(crate) fn plan_box(&self) -> ([f64; 2], [f64; 2]) {
        let reach = self.radius.1;
        (
            self.centre.map(|metres| (metres - reach).next_down()),
            self.centre.map(|metres| (metres + reach).next_up()),
        )
    }

    /// How far apart the two discs lie in plan: the distance of their
    /// centres less both radii, negative by how deep they overlap.
    pub(crate) fn gap(&self, other: &Self) -> Span {
        let reach = (
            sum(self.radius.0, other.radius.0).0,
            sum(self.radius.1, other.radius.1).1,
        );
        beyond(distance(self.centre, other.centre), reach)
    }

    /// The rounding a gap between the two discs may carry from the decimals
    /// their coordinates and radii were stated in: eight units in the last
    /// place of the largest of them. Two discs overlapping by no more touch.
    pub(crate) fn rounding(&self, other: &Self) -> f64 {
        let largest = [self, other]
            .into_iter()
            .flat_map(|disc| [disc.centre[0], disc.centre[1], disc.radius.1])
            .fold(0.0_f64, |most, metres| most.max(metres.abs()));
        rounding(largest)
    }
}

/// Eight units in the last place of `magnitude` metres, at least of one: the
/// binary rounding of decimal lengths, as the templates allow it.
pub(crate) fn rounding(magnitude: f64) -> f64 {
    8.0 * f64::EPSILON * magnitude.abs().max(1.0)
}

/// A distance from a centre less a radius: how far beyond the disc it is.
pub(crate) fn beyond(distance: Span, radius: Span) -> Span {
    (sum(distance.0, -radius.1).0, sum(distance.1, -radius.0).1)
}

/// The absolute difference of two intervals.
pub(crate) fn difference(a: Span, b: Span) -> Span {
    let (rise, fall) = (sum(a.0, -b.1).0, sum(a.1, -b.0).1);
    absolute((rise, fall))
}

fn absolute((lower, upper): Span) -> Span {
    if lower >= 0.0 {
        (lower, upper)
    } else if upper <= 0.0 {
        (-upper, -lower)
    } else {
        (0.0, upper.max(-lower))
    }
}

/// The distance of two plan points.
fn distance(a: [f64; 2], b: [f64; 2]) -> Span {
    let along = |axis: usize| absolute(sum(a[axis], -b[axis]));
    let (dx, dy) = (along(0), along(1));
    let squared = |end: fn(Span) -> f64| {
        let (x, y) = (square(end(dx)), square(end(dy)));
        (sum(x.0, y.0).0, sum(x.1, y.1).1)
    };
    (
        root(squared(|span| span.0).0).0,
        root(squared(|span| span.1).1).1,
    )
}

/// `rounded`, or the step beside it on the side the exact result lies:
/// `error` is the exact result less `rounded`, of the right sign.
fn bracket(rounded: f64, error: f64) -> Span {
    if error > 0.0 {
        (rounded, rounded.next_up())
    } else if error < 0.0 {
        (rounded.next_down(), rounded)
    } else {
        (rounded, rounded)
    }
}

/// `a + b`, its error by two-sum.
fn sum(a: f64, b: f64) -> Span {
    let rounded = a + b;
    let back = rounded - a;
    bracket(rounded, (a - (rounded - back)) + (b - back))
}

/// `a²`, its error by a fused product; below the range where that error is
/// itself exact, a step either way.
fn square(a: f64) -> Span {
    let rounded = a * a;
    if a != 0.0 && rounded < 1.0e-280 {
        return (rounded.next_down().max(0.0), rounded.next_up());
    }
    bracket(rounded, a.mul_add(a, -rounded))
}

/// `√a` of a number of at least zero; its error has the sign of `a − √a²`.
fn root(a: f64) -> Span {
    let rounded = a.max(0.0).sqrt();
    if a > 0.0 && a < 1.0e-280 {
        return (rounded.next_down().max(0.0), rounded.next_up());
    }
    bracket(rounded, (-rounded).mul_add(rounded, a))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A length as a whole number of steps of the grid, exactly.
    #[derive(Clone, Copy)]
    struct Exact(i128);

    /// Coordinates on the grid of 2⁻³⁰ m, below 2²⁴ m: their squares and
    /// the squares' sums fit an `i128` exactly.
    const GRID: i32 = 30;

    impl Exact {
        fn of(metres: f64) -> Self {
            let scaled = metres * f64::from(GRID).exp2();
            assert!(scaled.fract() == 0.0 && scaled.abs() < 2.0_f64.powi(60));
            #[allow(clippy::cast_possible_truncation)]
            Self(scaled as i128)
        }
    }

    struct Random(u64);

    impl Random {
        /// A number of the grid in `[low, high)`.
        fn on_grid(&mut self, low: f64, high: f64) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            #[allow(clippy::cast_precision_loss)]
            let unit = (self.0 >> 11) as f64 / (1_u64 << 53) as f64;
            let grid = f64::from(GRID).exp2();
            ((low + unit * (high - low)) * grid).round() / grid
        }
    }

    fn disc(centre: [f64; 2], radius: Span) -> Disc {
        Disc {
            centre,
            radius,
            evidence: Vec::new(),
        }
    }

    /// The sign of `d − (r₁ + r₂)` in exact arithmetic: that of
    /// `d² − (r₁ + r₂)²`.
    fn exact_sign(a: [f64; 2], b: [f64; 2], reach: f64) -> i128 {
        let along = |axis: usize| Exact::of(a[axis]).0 - Exact::of(b[axis]).0;
        let (dx, dy, r) = (along(0), along(1), Exact::of(reach).0);
        (dx * dx + dy * dy - r * r).signum()
    }

    /// Random pairs, far from the origin too, and pairs placed to touch
    /// within a few steps of the grid: the gap's interval always holds the
    /// exact gap, and what it decides is what exact arithmetic decides.
    #[test]
    fn a_gap_holds_the_exact_gap_of_random_and_nearly_touching_discs() {
        let mut random = Random(11);
        let (mut apart, mut overlapping, mut open) = (0, 0, 0);
        for index in 0..60_000 {
            let offset = [0.0, 1.0e3, 4.5e5, 5.6e6][index % 4];
            let place = random.on_grid(-30.0, 30.0) + offset;
            let a = [place, random.on_grid(-30.0, 30.0) + offset];
            let b = [
                random.on_grid(-30.0, 30.0) + offset,
                random.on_grid(-30.0, 30.0) + offset,
            ];
            let first = random.on_grid(0.0, 20.0);
            let second = if index % 3 == 0 {
                random.on_grid(0.0, 20.0)
            } else {
                // Touching within a few steps of the grid.
                let between = distance(a, b).0;
                let grid = f64::from(GRID).exp2();
                let nudge = random.on_grid(-4.0, 4.0).round() / grid;
                (((between - first) * grid).round() / grid + nudge).max(0.0)
            };
            let gap = disc(a, (first, first)).gap(&disc(b, (second, second)));
            assert!(gap.0 <= gap.1);
            let sign = exact_sign(a, b, first + second);
            if gap.0 > 0.0 {
                apart += 1;
                assert_eq!(sign, 1, "{a:?} {b:?} {first} {second}: {gap:?}");
            } else if gap.1 < 0.0 {
                overlapping += 1;
                assert_eq!(sign, -1, "{a:?} {b:?} {first} {second}: {gap:?}");
            } else {
                open += 1;
            }
            // Never wider than the rounding declared.
            assert!(gap.1 - gap.0 <= rounding(offset + 60.0));
        }
        assert!(
            apart > 20_000 && overlapping > 20_000,
            "{apart} {overlapping}"
        );
        assert!(open < 600, "{open}");
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn exact_lengths_give_exact_gaps() {
        // 3-4-5: nothing rounds.
        let gap = disc([0.0, 0.0], (2.0, 2.0)).gap(&disc([3.0, 4.0], (3.0, 3.0)));
        assert_eq!(gap, (0.0, 0.0));
        let far = [5.0e6, 4.0e6];
        let gap = disc(far, (1.5, 1.5)).gap(&disc([far[0] + 6.0, far[1] - 8.0], (0.5, 0.5)));
        assert_eq!(gap, (8.0, 8.0));
        // Radii known to an interval widen it by theirs.
        let gap = disc([0.0, 0.0], (2.0, 2.5)).gap(&disc([3.0, 4.0], (1.0, 1.25)));
        assert_eq!(gap, (1.25, 2.0));
    }

    #[test]
    #[allow(clippy::float_cmp)]
    fn an_elevation_difference_holds_every_difference() {
        assert_eq!(difference((10.0, 10.0), (7.5, 7.5)), (2.5, 2.5));
        assert_eq!(difference((7.5, 7.5), (10.0, 10.0)), (2.5, 2.5));
        assert_eq!(difference((7.0, 8.0), (10.0, 11.0)), (2.0, 4.0));
        assert_eq!(difference((7.0, 10.5), (10.0, 11.0)), (0.0, 4.0));
        let (lower, upper) = difference((5.1, 5.1), (3.1, 3.1));
        assert!(lower <= 2.0 && 2.0 <= upper + rounding(5.1));
    }
}
