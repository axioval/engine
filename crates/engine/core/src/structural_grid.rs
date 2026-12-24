//! Structural grids: the axes a source states to set out a building by, and
//! where a plan point lies against them.
//!
//! A source lists its grids, each with its axes in two or three families (the
//! lettered and the numbered ones, say). An axis is a straight or circular line
//! in plan, in the source's model coordinates in metres, as long as it is
//! drawn: beyond its ends there is no axis. Where two axes of different
//! families of one grid meet is a crossing, named after both (`B/3`).
//!
//! **Bounds.** Plan geometry here is computed about an origin near the building
//! ([`StructuralGrid::seen_from`]), so what it rounds is that of the source's
//! coordinates: [`StructuralGrid::off`] bounds how far any computed point of an
//! axis may lie from the one stated. The distance to an axis changes by no more
//! than the point moves, so a distance is known to within it and the point's own
//! bound. A crossing moves by that divided by the sine of the angle the axes
//! meet at, which each carries ([`Crossing::off`]); axes that touch without
//! crossing have no such bound and are refused.

use std::f64::consts::TAU;
use std::sync::Arc;

use axioval_ir::{Evidence, SourceId};
use thiserror::Error;

use crate::comparison::SURFACE_ROUNDING;
use crate::services::reviewable_exact_evidence;
use crate::{SnapshotBoundService, SourceSnapshot};

/// A plan point in metres.
type P2 = [f64; 2];

/// Why a source's grids cannot be read.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum GridError {
    /// The service does not cover the source.
    #[error("{}", message!("structural-grid service does not cover source `{value}`", value = _0))]
    UncoveredSource(SourceId),
    /// A grid or an axis is malformed.
    #[error("{}", message!("the grids cannot be read: {value}", value = _0))]
    Unreadable(String),
    /// An axis states a length, a radius or a point that is none.
    #[error("{}", message!("axis {value} is no line in plan", value = _0))]
    Invalid(String),
    /// Two axes touch without crossing, or nearly do, so where they meet
    /// cannot be told.
    #[error("{}", message!("axes {first} and {second} touch without crossing, so where they meet is not known", first, second))]
    Touching {
        /// One axis, as findings name it.
        first: String,
        /// The other.
        second: String,
    },
    /// An axis follows a curve that is neither straight nor circular.
    #[error("{}", message!("axis {axis} follows a {curve}, neither a straight line nor an arc", axis, curve))]
    Unsupported {
        /// The axis, as findings name it.
        axis: String,
        /// What it follows.
        curve: String,
    },
    /// The evidence is not exact, not reviewable, or from another source.
    #[error("structural-grid evidence is not exact and reviewable")]
    InexactEvidence,
}

/// The line an axis follows in plan.
#[derive(Clone, Debug, PartialEq)]
pub enum GridCurve {
    /// Straight from one point to another; `endless` where the source states
    /// a line without ends through both.
    Straight {
        /// Where it begins.
        from: P2,
        /// Where it ends.
        to: P2,
        /// Whether it runs on beyond both.
        endless: bool,
    },
    /// Along a circle, counter-clockwise from the angle `start` by `sweep`
    /// radians; a whole circle sweeps `2π`.
    Circular {
        /// The centre.
        centre: P2,
        /// The radius, above zero.
        radius: f64,
        /// The angle it begins at, counter-clockwise from the plan x axis.
        start: f64,
        /// How far round it runs, above zero and at most `2π`.
        sweep: f64,
    },
    /// Any other curve, named by the source's own term.
    Other(String),
}

/// One axis of a grid.
#[derive(Clone, Debug, PartialEq)]
pub struct GridAxis {
    /// Its identity in the source (`#32`).
    pub locator: String,
    /// Its tag, such as `B` or `3`.
    pub tag: Option<String>,
    /// The number of its family in the grid, from 0.
    pub family: usize,
    /// The line it follows.
    pub curve: GridCurve,
}

impl GridAxis {
    /// How findings name it: its tag, else its identity.
    #[must_use]
    pub fn called(&self) -> &str {
        self.tag.as_deref().unwrap_or(&self.locator)
    }
}

/// Where a point lies against an axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AgainstAxis {
    /// The plan distance to the axis as far as it is drawn.
    pub distance: f64,
    /// The distance to the line it follows, positive to the left of its
    /// direction, or outside a circle.
    pub offset: f64,
    /// The axis's direction where it is nearest, a unit vector.
    pub direction: P2,
}

/// Where two axes of different families cross.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    /// The axis of the earlier family, by its place in the grid.
    pub first: usize,
    /// The other.
    pub second: usize,
    /// Where they cross.
    pub point: P2,
    /// How far from there they may truly cross.
    pub off: f64,
}

/// A grid of axes.
#[derive(Clone, Debug, PartialEq)]
pub struct StructuralGrid {
    source: SourceId,
    name: Option<String>,
    axes: Vec<GridAxis>,
    off: f64,
    evidence: Evidence,
}

fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn less(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn along(from: P2, by: f64, direction: P2) -> P2 {
    [from[0] + by * direction[0], from[1] + by * direction[1]]
}

/// The unit vector from one point to another, and how far apart they lie.
fn towards(from: P2, to: P2) -> (P2, f64) {
    let by = less(to, from);
    let length = by[0].hypot(by[1]);
    ([by[0] / length, by[1] / length], length)
}

impl GridCurve {
    fn is_sound(&self) -> bool {
        let finite = |point: &P2| point.iter().all(|value| value.is_finite());
        match self {
            Self::Straight { from, to, .. } => {
                finite(from) && finite(to) && towards(*from, *to).1 > SURFACE_ROUNDING
            }
            Self::Circular {
                centre,
                radius,
                start,
                sweep,
            } => {
                finite(centre)
                    && radius.is_finite()
                    && *radius > SURFACE_ROUNDING
                    && start.is_finite()
                    && *sweep > 0.0
                    && *sweep <= TAU * (1.0 + 1e-12)
            }
            Self::Other(_) => true,
        }
    }

    /// The greatest size of a coordinate it is computed from.
    fn reach(&self) -> f64 {
        let size = |point: &P2| point[0].abs().max(point[1].abs());
        match self {
            Self::Straight { from, to, .. } => size(from).max(size(to)),
            Self::Circular { centre, radius, .. } => size(centre) + radius,
            Self::Other(_) => 0.0,
        }
    }

    fn moved(&self, by: P2) -> Self {
        match self {
            Self::Straight { from, to, endless } => Self::Straight {
                from: less(*from, by),
                to: less(*to, by),
                endless: *endless,
            },
            Self::Circular {
                centre,
                radius,
                start,
                sweep,
            } => Self::Circular {
                centre: less(*centre, by),
                radius: *radius,
                start: *start,
                sweep: *sweep,
            },
            Self::Other(kind) => Self::Other(kind.clone()),
        }
    }

    /// Whether the line, passing through `point`, is drawn there, its ends
    /// taken `slack` longer.
    fn holds(&self, point: P2, slack: f64) -> bool {
        match self {
            Self::Straight { endless: true, .. } => true,
            Self::Straight { from, to, .. } => {
                let (direction, length) = towards(*from, *to);
                let at = dot(less(point, *from), direction);
                -slack <= at && at <= length + slack
            }
            Self::Circular {
                centre,
                radius,
                start,
                sweep,
            } => {
                let by = less(point, *centre);
                let turned = (by[1].atan2(by[0]) - start).rem_euclid(TAU);
                let slack = slack / radius;
                turned <= sweep + slack || turned >= TAU - slack
            }
            Self::Other(_) => false,
        }
    }

    /// Where `point` lies against it; `None` for another curve.
    fn against(&self, point: P2) -> Option<AgainstAxis> {
        Some(match self {
            Self::Straight { from, to, endless } => {
                let (direction, length) = towards(*from, *to);
                let by = less(point, *from);
                let offset = cross(direction, by);
                let at = dot(by, direction);
                let beyond = if *endless {
                    0.0
                } else {
                    (-at).max(at - length).max(0.0)
                };
                AgainstAxis {
                    distance: offset.hypot(beyond),
                    offset,
                    direction,
                }
            }
            Self::Circular {
                centre,
                radius,
                start,
                sweep,
            } => {
                let by = less(point, *centre);
                let out = by[0].hypot(by[1]);
                let end = |angle: f64| {
                    let nearest = along(*centre, *radius, [angle.cos(), angle.sin()]);
                    let apart = less(point, nearest);
                    (apart[0].hypot(apart[1]), angle)
                };
                let (distance, angle) = if out > 0.0 && self.holds(point, 0.0) {
                    ((out - radius).abs(), by[1].atan2(by[0]))
                } else if out > 0.0 || *sweep < TAU {
                    let (first, last) = (end(*start), end(start + sweep));
                    if first.0 <= last.0 { first } else { last }
                } else {
                    (*radius, *start)
                };
                AgainstAxis {
                    distance,
                    offset: out - radius,
                    direction: [-angle.sin(), angle.cos()],
                }
            }
            Self::Other(_) => return None,
        })
    }
}

/// Where two lines without ends cross, each with the sine of the angle
/// between them there; `None` where two circles or a line and a circle touch,
/// or nearly do.
fn meetings(first: &GridCurve, second: &GridCurve) -> Option<Vec<(P2, f64)>> {
    use GridCurve::{Circular, Other, Straight};
    match (first, second) {
        (Straight { from, to, .. }, Straight { from: a, to: b, .. }) => {
            let ((u, _), (v, _)) = (towards(*from, *to), towards(*a, *b));
            let sine = cross(u, v);
            if sine.abs() < PARALLEL {
                return Some(Vec::new());
            }
            let at = cross(less(*a, *from), v) / sine;
            Some(vec![(along(*from, at, u), sine.abs())])
        }
        (Straight { from, to, .. }, Circular { centre, radius, .. })
        | (Circular { centre, radius, .. }, Straight { from, to, .. }) => {
            let (u, _) = towards(*from, *to);
            let foot = along(*from, dot(less(*centre, *from), u), u);
            let apart = cross(u, less(*centre, *from)).abs();
            chord(foot, u, apart, *radius)
        }
        (
            Circular { centre, radius, .. },
            Circular {
                centre: other,
                radius: wide,
                ..
            },
        ) => {
            let (u, apart) = towards(*centre, *other);
            if apart <= SURFACE_ROUNDING {
                // One about the other: they never cross, unless they are one.
                return ((radius - wide).abs() > SURFACE_ROUNDING).then(Vec::new);
            }
            // The line through both crossings stands square to the centres'.
            let at = (apart * apart + radius * radius - wide * wide) / (2.0 * apart);
            let found = chord(along(*centre, at, u), [-u[1], u[0]], at.abs(), *radius)?;
            // The angle the circles cross at is that between their radii.
            Some(
                found
                    .into_iter()
                    .map(|(point, _)| {
                        let (a, b) = (less(point, *centre), less(point, *other));
                        (point, (cross(a, b) / (radius * wide)).abs())
                    })
                    .collect(),
            )
        }
        (Other(_), _) | (_, Other(_)) => Some(Vec::new()),
    }
}

/// The sine below which two directions are one: a thousandth of a degree is
/// 1.7e-5.
const PARALLEL: f64 = 1e-6;

/// The points of a circle on the line through `foot`, the point of it nearest
/// to the centre and `apart` from it, along `u`.
fn chord(foot: P2, u: P2, apart: f64, radius: f64) -> Option<Vec<(P2, f64)>> {
    let share = (radius - apart) / radius;
    // Half the chord is, as a share of the radius, the sine of the angle at
    // which the line crosses the circle. A line reaching no deeper than 5e-7
    // of the radius crosses at a sine of less than 1e-3: it touches.
    if share.abs() <= 5e-7 {
        return None;
    }
    if share < 0.0 {
        return Some(Vec::new());
    }
    let sine = (share * (2.0 - share)).sqrt();
    let half = sine * radius;
    Some(vec![
        (along(foot, -half, u), sine),
        (along(foot, half, u), sine),
    ])
}

impl StructuralGrid {
    /// A grid of `source` by its name and axes, in model coordinates in
    /// metres, and the exact, reviewable evidence of it.
    ///
    /// # Errors
    ///
    /// [`GridError::Invalid`] for a straight axis without length, a circle
    /// without radius or a value that is not finite,
    /// [`GridError::InexactEvidence`] for evidence that is not exact,
    /// reviewable or of `source`: axes are stated, never estimated.
    pub fn try_new(
        source: SourceId,
        name: Option<String>,
        axes: Vec<GridAxis>,
        evidence: Evidence,
    ) -> Result<Self, GridError> {
        if !reviewable_exact_evidence(&evidence) || evidence.source != source {
            return Err(GridError::InexactEvidence);
        }
        if let Some(axis) = axes.iter().find(|axis| !axis.curve.is_sound()) {
            return Err(GridError::Invalid(axis.called().to_owned()));
        }
        let reach = axes
            .iter()
            .map(|axis| axis.curve.reach())
            .fold(0.0, f64::max);
        Ok(Self {
            source,
            name,
            axes,
            // A stated point is read, scaled and placed: a few operations on
            // coordinates of this size.
            off: 32.0 * f64::EPSILON * reach,
            evidence,
        })
    }

    /// The grid about `origin`, a plan point in model coordinates: what is
    /// near the origin is then computed with small numbers.
    #[must_use]
    pub fn seen_from(&self, origin: P2) -> Self {
        let size = origin[0].abs().max(origin[1].abs());
        Self {
            axes: self
                .axes
                .iter()
                .map(|axis| GridAxis {
                    curve: axis.curve.moved(origin),
                    ..axis.clone()
                })
                .collect(),
            off: self.off + 2.0 * f64::EPSILON * size,
            ..self.clone()
        }
    }

    /// The source stating it.
    #[must_use]
    pub fn source(&self) -> &SourceId {
        &self.source
    }

    /// Its name, where the source states one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Its axes, in the source's order, family by family.
    #[must_use]
    pub fn axes(&self) -> &[GridAxis] {
        &self.axes
    }

    /// How far any point of an axis may lie from where it is computed.
    #[must_use]
    pub fn off(&self) -> f64 {
        self.off
    }

    /// Where the statement comes from.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }

    /// Where `point` lies against each axis, in their order.
    ///
    /// # Errors
    ///
    /// [`GridError::Unsupported`] where an axis follows another curve than a
    /// straight line or an arc: it might be the nearest.
    pub fn against(&self, point: P2) -> Result<Vec<AgainstAxis>, GridError> {
        self.axes
            .iter()
            .map(|axis| axis.curve.against(point).ok_or_else(|| unsupported(axis)))
            .collect()
    }

    /// Every crossing of two axes of different families as far as they are
    /// drawn, ends that only just meet included, in the order of the axes.
    ///
    /// # Errors
    ///
    /// [`GridError::Unsupported`] as [`Self::against`], and
    /// [`GridError::Touching`] for two axes that touch where both are drawn.
    pub fn crossings(&self) -> Result<Vec<Crossing>, GridError> {
        if let Some(axis) = self
            .axes
            .iter()
            .find(|axis| matches!(axis.curve, GridCurve::Other(_)))
        {
            return Err(unsupported(axis));
        }
        let mut found = Vec::new();
        for (first, one) in self.axes.iter().enumerate() {
            for (second, other) in self.axes.iter().enumerate() {
                if one.family >= other.family {
                    continue;
                }
                let Some(points) = meetings(&one.curve, &other.curve) else {
                    if self.may_touch(one, other) {
                        return Err(GridError::Touching {
                            first: one.called().to_owned(),
                            second: other.called().to_owned(),
                        });
                    }
                    continue;
                };
                for (point, sine) in points {
                    let off = 4.0 * self.off / sine;
                    let slack = SURFACE_ROUNDING + off;
                    if one.curve.holds(point, slack) && other.curve.holds(point, slack) {
                        found.push(Crossing {
                            first,
                            second,
                            point,
                            off,
                        });
                    }
                }
            }
        }
        Ok(found)
    }

    /// Whether two lines that touch do so where both are drawn: a circle is
    /// touched near the point of it nearest to the other line or centre.
    fn may_touch(&self, one: &GridAxis, other: &GridAxis) -> bool {
        let near = |circle: &GridCurve, touched: &GridCurve| {
            let GridCurve::Circular { centre, radius, .. } = circle else {
                return true;
            };
            let direction = match touched {
                GridCurve::Straight { from, to, .. } => {
                    let (u, _) = towards(*from, *to);
                    towards(*centre, along(*from, dot(less(*centre, *from), u), u)).0
                }
                GridCurve::Circular { centre: other, .. } => {
                    let (u, apart) = towards(*centre, *other);
                    if apart <= SURFACE_ROUNDING {
                        // One circle twice: they touch all along.
                        return true;
                    }
                    u
                }
                GridCurve::Other(_) => return true,
            };
            // Within the chord a touch may be deep: a thousandth and a half
            // of the radius to either side.
            let slack = 2e-3 * radius + self.off + SURFACE_ROUNDING;
            [1.0, -1.0].into_iter().any(|side| {
                let point = along(*centre, side * radius, direction);
                circle.holds(point, slack)
                    && touched
                        .against(point)
                        .is_some_and(|against| against.distance <= slack)
            })
        };
        near(&one.curve, &other.curve) && near(&other.curve, &one.curve)
    }

    /// How findings name a crossing: `B/3`.
    #[must_use]
    pub fn called(&self, crossing: &Crossing) -> String {
        format!(
            "{}/{}",
            self.axes[crossing.first].called(),
            self.axes[crossing.second].called()
        )
    }
}

fn unsupported(axis: &GridAxis) -> GridError {
    let GridCurve::Other(curve) = &axis.curve else {
        return GridError::Invalid(axis.called().to_owned());
    };
    GridError::Unsupported {
        axis: axis.called().to_owned(),
        curve: curve.clone(),
    }
}

/// Lists the structural grids a source states.
pub trait StructuralGridService: Send + Sync + 'static {
    /// Exact source snapshots this service answers for.
    // gate: reads
    fn source_snapshots(&self) -> &[SourceSnapshot];
    /// Every grid of `source`, in its order; none where it states none.
    // gate: reads
    fn grids(&self, source: &SourceId) -> Result<Vec<StructuralGrid>, GridError>;
}

/// Cloneable, type-erased structural-grid service.
#[derive(Clone)]
pub struct StructuralGridServiceHandle(Arc<dyn StructuralGridService>);

impl StructuralGridServiceHandle {
    /// Wraps a trusted structural-grid service.
    #[must_use]
    pub fn new(service: Arc<dyn StructuralGridService>) -> Self {
        Self(service)
    }

    /// The grids of `source`; an uncovered source is refused, and so is a
    /// grid of another one.
    pub fn grids(&self, source: &SourceId) -> Result<Vec<StructuralGrid>, GridError> {
        if !self
            .0
            .source_snapshots()
            .iter()
            .any(|snapshot| snapshot.source() == source)
        {
            return Err(GridError::UncoveredSource(source.clone()));
        }
        let grids = crate::timing::host("structural-grids", || self.0.grids(source))?;
        if grids.iter().any(|grid| grid.source() != source) {
            return Err(GridError::InexactEvidence);
        }
        Ok(grids)
    }
}

impl SnapshotBoundService for StructuralGridServiceHandle {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        self.0.source_snapshots()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source() -> SourceId {
        SourceId::new("cad", "m").unwrap()
    }

    fn axis(tag: &str, family: usize, curve: GridCurve) -> GridAxis {
        GridAxis {
            locator: format!("#{tag}"),
            tag: Some(tag.into()),
            family,
            curve,
        }
    }

    fn straight(from: P2, to: P2) -> GridCurve {
        GridCurve::Straight {
            from,
            to,
            endless: false,
        }
    }

    fn grid(axes: Vec<GridAxis>) -> StructuralGrid {
        let evidence = Evidence::exact(source(), "grid:g");
        StructuralGrid::try_new(source(), Some("G".into()), axes, evidence).unwrap()
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// Axes 1 to 3 along y at x 0, 6 and 12, axes A and B along x at y 0
    /// and 5, all drawn 1 m beyond the outer ones.
    fn square() -> StructuralGrid {
        let mut axes = Vec::new();
        for (tag, y) in [("A", 0.0), ("B", 5.0)] {
            axes.push(axis(tag, 0, straight([-1.0, y], [13.0, y])));
        }
        for (tag, x) in [("1", 0.0), ("2", 6.0), ("3", 12.0)] {
            axes.push(axis(tag, 1, straight([x, -1.0], [x, 6.0])));
        }
        grid(axes)
    }

    #[test]
    fn straight_axes_cross_where_they_are_drawn() {
        let grid = square();
        let crossings = grid.crossings().unwrap();
        let names: Vec<String> = crossings.iter().map(|c| grid.called(c)).collect();
        assert_eq!(names, ["A/1", "A/2", "A/3", "B/1", "B/2", "B/3"]);
        assert_eq!(crossings[4].point, [6.0, 5.0]);
        assert!(crossings[4].off < 1e-12);
        // One that ends before the other has no crossing with it.
        let short = grid_of_short();
        assert_eq!(short.crossings().unwrap().len(), 1);
    }

    fn grid_of_short() -> StructuralGrid {
        grid(vec![
            axis("A", 0, straight([0.0, 0.0], [5.0, 0.0])),
            // Its end just meets A.
            axis("1", 1, straight([5.0, 0.0], [5.0, 4.0])),
            axis("2", 1, straight([6.0, -1.0], [6.0, 4.0])),
            axis("3", 1, straight([2.0, 0.5], [2.0, 4.0])),
        ])
    }

    #[test]
    fn a_point_lies_against_an_axis_as_far_as_it_is_drawn() {
        let grid = square();
        let against = grid.against([7.0, 2.0]).unwrap();
        assert!(near(against[0].distance, 2.0) && near(against[0].offset, 2.0));
        assert!(near(against[1].distance, 3.0) && near(against[1].offset, -3.0));
        assert!(near(against[3].distance, 1.0) && near(against[3].offset, -1.0));
        // 3 m beside and 4 m beyond the end of B.
        let beyond = grid.against([17.0, 8.0]).unwrap()[1];
        assert!(near(beyond.distance, 5.0) && near(beyond.offset, 3.0));
    }

    #[test]
    fn a_radial_grid_crosses_circles_with_rays() {
        let ray = |tag: &str, angle: f64| {
            let (s, c) = angle.sin_cos();
            axis(tag, 1, straight([2.0 * c, 2.0 * s], [12.0 * c, 12.0 * s]))
        };
        let ring = |tag: &str, radius: f64, sweep: f64| {
            let centre = [0.0, 0.0];
            axis(
                tag,
                0,
                GridCurve::Circular {
                    centre,
                    radius,
                    start: 0.0,
                    sweep,
                },
            )
        };
        let grid = grid(vec![
            ring("A", 5.0, TAU),
            ring("B", 10.0, TAU / 4.0),
            ray("1", 0.0),
            ray("2", TAU / 8.0),
            ray("3", TAU / 2.0),
        ]);
        let crossings = grid.crossings().unwrap();
        let names: Vec<String> = crossings.iter().map(|c| grid.called(c)).collect();
        // Ray 3 leaves the quarter circle B aside.
        assert_eq!(names, ["A/1", "A/2", "A/3", "B/1", "B/2"]);
        let diagonal = crossings[4].point;
        assert!(near(diagonal[0], 50.0_f64.sqrt()) && near(diagonal[1], 50.0_f64.sqrt()));
        let against = grid.against([0.0, -8.0]).unwrap();
        assert!(near(against[0].distance, 3.0) && near(against[0].offset, 3.0));
        // The quarter circle is nearest at its beginning.
        assert!(near(against[1].distance, 164.0_f64.sqrt()));
        let centre = grid.against([0.0, 0.0]).unwrap();
        assert!(near(centre[0].distance, 5.0) && near(centre[1].distance, 10.0));
    }

    #[test]
    fn what_only_touches_is_refused_where_both_are_drawn() {
        let circle = |start: f64, sweep: f64| GridCurve::Circular {
            centre: [0.0, 0.0],
            radius: 5.0,
            start,
            sweep,
        };
        let tangent = || axis("1", 1, straight([-3.0, 5.0], [3.0, 5.0]));
        let touching = grid(vec![axis("A", 0, circle(0.0, TAU)), tangent()]);
        assert!(matches!(
            touching.crossings(),
            Err(GridError::Touching { .. })
        ));
        // The lower half does not reach the tangent.
        let lower = grid(vec![axis("A", 0, circle(TAU / 2.0, TAU / 2.0)), tangent()]);
        assert_eq!(lower.crossings(), Ok(Vec::new()));
        // Two circles crossing square to one another.
        let other = GridCurve::Circular {
            centre: [50.0_f64.sqrt(), 0.0],
            radius: 5.0,
            start: 0.0,
            sweep: TAU,
        };
        let two = grid(vec![axis("A", 0, circle(0.0, TAU)), axis("1", 1, other)]);
        let crossings = two.crossings().unwrap();
        assert_eq!(crossings.len(), 2);
        for crossing in &crossings {
            assert!(near(crossing.point[0], 12.5_f64.sqrt()), "{crossing:?}");
            assert!(near(crossing.point[1].abs(), 12.5_f64.sqrt()));
        }
        let spline = grid(vec![
            axis("A", 0, GridCurve::Other("spline".into())),
            tangent(),
        ]);
        assert!(matches!(
            spline.against([0.0, 0.0]),
            Err(GridError::Unsupported { .. })
        ));
        assert!(matches!(
            spline.crossings(),
            Err(GridError::Unsupported { .. })
        ));
    }

    #[test]
    fn only_lines_in_plan_with_exact_evidence_are_axes() {
        let evidence = Evidence::exact(source(), "grid:g");
        for curve in [
            straight([1.0, 1.0], [1.0, 1.0]),
            straight([f64::NAN, 1.0], [1.0, 1.0]),
            GridCurve::Circular {
                centre: [0.0, 0.0],
                radius: 0.0,
                start: 0.0,
                sweep: 1.0,
            },
        ] {
            assert_eq!(
                StructuralGrid::try_new(
                    source(),
                    None,
                    vec![axis("A", 0, curve)],
                    evidence.clone()
                ),
                Err(GridError::Invalid("A".into()))
            );
        }
        let mut approximate = evidence;
        approximate.exact = false;
        assert_eq!(
            StructuralGrid::try_new(source(), None, Vec::new(), approximate),
            Err(GridError::InexactEvidence)
        );
    }

    /// Turned and far from the origin, seen from nearby, distances and
    /// crossings are those of the grid itself.
    #[test]
    fn a_grid_far_away_is_measured_as_one_at_the_origin() {
        let plain = square();
        let (turn, by) = ([0.6, 0.8], [350_000.0, 5_600_000.0]);
        let place = |[x, y]: P2| {
            [
                turn[0] * x - turn[1] * y + by[0],
                turn[1] * x + turn[0] * y + by[1],
            ]
        };
        let axes = plain
            .axes()
            .iter()
            .map(|axis| {
                let GridCurve::Straight { from, to, .. } = axis.curve else {
                    unreachable!()
                };
                GridAxis {
                    curve: straight(place(from), place(to)),
                    ..axis.clone()
                }
            })
            .collect();
        let far = grid(axes).seen_from([350_003.0, 5_600_002.0]);
        assert!(far.off() > 1e-9 && far.off() < 1e-7);
        for point in [[7.0, 2.0], [17.0, 8.0], [-3.0, -3.0]] {
            let there = less(place(point), [350_003.0, 5_600_002.0]);
            for (here, there) in plain
                .against(point)
                .unwrap()
                .iter()
                .zip(far.against(there).unwrap())
            {
                assert!((here.distance - there.distance).abs() < far.off());
            }
        }
        for (here, there) in plain
            .crossings()
            .unwrap()
            .iter()
            .zip(far.crossings().unwrap())
        {
            let moved = less(place(here.point), [350_003.0, 5_600_002.0]);
            let apart = less(moved, there.point);
            assert!(apart[0].hypot(apart[1]) <= there.off, "{there:?}");
        }
    }
}
