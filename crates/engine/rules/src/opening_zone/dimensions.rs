//! The dimensioning table: rows bounding the distance from an opening to
//! the nearest other opening of its host, or to one of the host's edges,
//! along one of the face's axes.

#[cfg(feature = "parity-reference")]
use axioval_engine::Deviation;
use axioval_engine::{ColumnKind, NotEvaluatedReason, RuleContext, TableColumn};
use axioval_ir::contract::Selector;
use axioval_ir::{Object, ObjectId, QuantityDimension};

use super::face::{Extent, FaceAxes, Host, ROUNDING, Span, gap};
use super::{Judge, Placed, Section, least, list, stated, stated_clear};
#[cfg(feature = "parity-reference")]
use super::{exceeds, keeps, misses, reaches};
use crate::counts::Population;
use crate::level_spacing::metres;
use crate::support::table::Row;
use crate::support::{Parameters, Unavailable, invalid, si_quantity};

/// The columns of `dimensions`.
pub(super) const COLUMNS: &[TableColumn] = &[
    TableColumn::optional("name", ColumnKind::String),
    TableColumn::required("source", ColumnKind::Selector),
    TableColumn::optional("target", ColumnKind::Selector),
    TableColumn::optional("edge", ColumnKind::String),
    TableColumn::optional("direction", ColumnKind::String),
    TableColumn::optional("minimum", ColumnKind::Quantity),
    TableColumn::optional("maximum", ColumnKind::Quantity),
    TableColumn::optional("fixed", ColumnKind::Quantity),
    TableColumn::optional("tolerance", ColumnKind::Quantity),
    TableColumn::optional("overlap", ColumnKind::Boolean),
];

/// A face axis a distance runs along.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Along {
    Length,
    Height,
}

impl Along {
    fn name(self) -> &'static str {
        match self {
            Self::Length => "length",
            Self::Height => "height",
        }
    }
}

/// One of the host's edges.
#[derive(Clone, Copy)]
enum Edge {
    /// The high end of the height axis.
    Top,
    /// The low end of the height axis.
    Bottom,
    /// The nearer end along the length axis.
    Side,
}

impl Edge {
    fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Side => "side",
        }
    }
}

/// What a row measures to.
enum To<'a> {
    Openings {
        selector: &'a Selector,
        /// Only openings overlapping the measured one across the direction.
        overlap: bool,
    },
    Edge(Edge),
}

/// The bound a row puts on a distance.
#[derive(Clone, Copy)]
pub(super) enum Bound {
    Range {
        minimum: Option<f64>,
        maximum: Option<f64>,
    },
    Fixed(f64),
}

/// One row of `dimensions`.
pub(super) struct Dimension<'a> {
    pub(super) label: String,
    source: &'a Selector,
    to: To<'a>,
    along: Along,
    pub(super) bound: Bound,
    pub(super) tolerance: f64,
}

fn length_cell(row: Row<'_>, column: &str, number: usize) -> Result<Option<f64>, Unavailable> {
    match row.quantity(column)? {
        None => Ok(None),
        Some((value, unit)) => match si_quantity(value, unit)? {
            (value, QuantityDimension::Length) if value >= 0.0 => Ok(Some(value)),
            _ => Err(invalid(message!(
                "`dimensions` row {number}'s `{column}` is not a non-negative length",
                number,
                column
            ))),
        },
    }
}

/// Reads `dimensions`; none when it is absent.
pub(super) fn parse<'a>(parameters: &Parameters<'a>) -> Result<Vec<Dimension<'a>>, Unavailable> {
    let Some(rows) = parameters.table("dimensions")? else {
        return Ok(Vec::new());
    };
    rows.into_iter()
        .enumerate()
        .map(|(index, row)| parse_row(row, index + 1))
        .collect()
}

fn parse_row(row: Row<'_>, number: usize) -> Result<Dimension<'_>, Unavailable> {
    let row_invalid = |message: &str| {
        invalid(message!(
            "`dimensions` row {number}: {message}",
            number,
            message
        ))
    };
    let source = row
        .selector("source")?
        .ok_or_else(|| row_invalid("`source` is required"))?;
    let direction = match row.text("direction")? {
        None => None,
        Some("length") => Some(Along::Length),
        Some("height") => Some(Along::Height),
        Some(other) => {
            return Err(row_invalid(&message!(
                "`direction` `{other}` is unsupported; use `length` or `height`",
                other
            )));
        }
    };
    let overlap = row.boolean("overlap")?;
    let (to, along) = match (row.selector("target")?, row.text("edge")?) {
        (Some(selector), None) => (
            To::Openings {
                selector,
                overlap: overlap.unwrap_or(false),
            },
            direction.ok_or_else(|| {
                row_invalid("a `target` needs a `direction`, `length` or `height`")
            })?,
        ),
        (None, Some(edge)) => {
            if overlap.is_some() {
                return Err(row_invalid(
                    "`overlap` applies to a `target`, not an `edge`",
                ));
            }
            let (edge, along) = match edge {
                "top" => (Edge::Top, Along::Height),
                "bottom" => (Edge::Bottom, Along::Height),
                "side" => (Edge::Side, Along::Length),
                other => {
                    return Err(row_invalid(&message!(
                        "`edge` `{other}` is unsupported; use `top`, `bottom` or `side`",
                        other
                    )));
                }
            };
            if direction.is_some_and(|direction| direction != along) {
                return Err(row_invalid(&message!(
                    "the `{edge}` edge is measured along the `{along}`",
                    edge = edge.name(),
                    along = along.name()
                )));
            }
            (To::Edge(edge), along)
        }
        _ => return Err(row_invalid("state exactly one of `target` and `edge`")),
    };
    let bound = match (
        length_cell(row, "minimum", number)?,
        length_cell(row, "maximum", number)?,
        length_cell(row, "fixed", number)?,
    ) {
        (None, None, None) => {
            return Err(row_invalid(
                "state a `minimum`, a `maximum` or a `fixed` distance",
            ));
        }
        (None, None, Some(fixed)) => Bound::Fixed(fixed),
        (_, _, Some(_)) => {
            return Err(row_invalid(
                "a `fixed` distance excludes `minimum` and `maximum`",
            ));
        }
        (Some(minimum), Some(maximum), None) if minimum > maximum => {
            return Err(row_invalid("`minimum` exceeds `maximum`"));
        }
        (minimum, maximum, None) => Bound::Range { minimum, maximum },
    };
    Ok(Dimension {
        label: match row.text("name")? {
            Some(name) if !name.trim().is_empty() => {
                message!("dimension `{trim}`", trim = name.trim())
            }
            _ => message!("dimension row {number}", number),
        },
        source,
        to,
        along,
        bound,
        tolerance: length_cell(row, "tolerance", number)?.unwrap_or(0.0),
    })
}

/// The selections a table needs, per row: the openings it measures from,
/// and those it measures to.
pub(super) struct Selections(Vec<(Population, Option<Population>)>);

impl Selections {
    pub(super) fn of(context: &RuleContext<'_>, dimensions: &[Dimension<'_>]) -> Self {
        Self(
            dimensions
                .iter()
                .map(|dimension| {
                    (
                        Population::of(context, dimension.source),
                        match dimension.to {
                            To::Openings { selector, .. } => {
                                Some(Population::of(context, selector))
                            }
                            To::Edge(_) => None,
                        },
                    )
                })
                .collect(),
        )
    }
}

/// How a distance meets a row's bound.
#[cfg(feature = "parity-reference")]
pub(super) enum Verdict {
    Holds,
    /// A finding: what is required, and how far it misses.
    Misses(String, Deviation),
    Undecided,
}

impl Bound {
    /// The least and the greatest distance the row allows.
    pub(super) fn limits(self) -> (Option<f64>, Option<f64>) {
        match self {
            Self::Range { minimum, maximum } => (minimum, maximum),
            Self::Fixed(fixed) => (Some(fixed), Some(fixed)),
        }
    }

    /// What the row requires, as a finding words it.
    pub(super) fn required(self, tolerance: f64) -> String {
        let required = match self {
            Self::Fixed(fixed) => message!("{fixed} required", fixed = metres(fixed)),
            Self::Range {
                minimum: Some(minimum),
                maximum: Some(maximum),
            } => message!(
                "{minimum} to {maximum} allowed",
                minimum = metres(minimum),
                maximum = metres(maximum)
            ),
            Self::Range {
                minimum: Some(minimum),
                maximum: None,
            } => message!("at least {minimum} required", minimum = metres(minimum)),
            Self::Range { maximum, .. } => {
                message!(
                    "at most {maximum} allowed",
                    maximum = metres(maximum.unwrap_or(0.0))
                )
            }
        };
        if tolerance > 0.0 {
            message!(
                "{required} within {tolerance}",
                required,
                tolerance = metres(tolerance)
            )
        } else {
            required
        }
    }

    /// Judges a distance known to lie in `[lower, upper]`: it holds or
    /// misses only when every value there does. The tolerance widens the
    /// bound; the deviation is measured from the bound as declared.
    #[cfg(feature = "parity-reference")]
    pub(super) fn judge(self, (lower, upper): Span, tolerance: f64) -> Verdict {
        let (minimum, maximum) = self.limits();
        let required = self.required(tolerance);
        if let Some(minimum) = minimum
            && misses((lower, upper), minimum - tolerance)
        {
            return Verdict::Misses(required, Deviation::below(minimum, lower, upper));
        }
        if let Some(maximum) = maximum
            && exceeds((lower, upper), maximum + tolerance)
        {
            return Verdict::Misses(required, Deviation::above(maximum, lower, upper));
        }
        let above_minimum =
            minimum.is_none_or(|minimum| reaches((lower, upper), minimum - tolerance));
        let below_maximum =
            maximum.is_none_or(|maximum| keeps((lower, upper), maximum + tolerance));
        if above_minimum && below_maximum {
            Verdict::Holds
        } else {
            Verdict::Undecided
        }
    }
}

/// How far an opening is from its host's `edge`, least and most. `None`
/// where the outline passes through the opening, which is found apart.
fn edge_distance(
    host: &Host,
    placed: &Placed,
    section: Section,
    edge: Edge,
    axes: FaceAxes,
) -> Option<Span> {
    let (measured, extent) = match edge {
        Edge::Top | Edge::Bottom => (axes.height, placed.height),
        Edge::Side => (axes.length, placed.length),
    };
    let [low, high] = Judge::clearance(host, measured, extent, section)?;
    Some(match edge {
        Edge::Top => high,
        Edge::Bottom => low,
        Edge::Side => least(low, high),
    })
}

/// A row's distance as measured: an interval sure to hold it, how a
/// finding words it, the opening it is measured to, and how an outcome
/// left open words it.
pub(super) struct Measure<'p> {
    pub(super) distance: Span,
    pub(super) words: String,
    pub(super) target: Option<(&'p ObjectId, &'p Placed)>,
    pub(super) open: String,
}

/// A row of the table whose `source` selects the opening, or may.
pub(super) enum Applied<'p> {
    /// Whether the row applies is undecided.
    Undecided(String),
    /// The row by its index, and its distance; an error where the opening
    /// it is measured to is undecided.
    Measured(usize, Result<Measure<'p>, Unavailable>),
}

impl Judge<'_, '_> {
    /// The rows of the dimensioning table whose `source` selects the
    /// opening or may, each measured; a row with nothing to measure to is
    /// left out.
    pub(super) fn applied<'p>(
        &'p self,
        opening: &Object,
        placed: &Placed,
        host: &Host,
        section: Section,
    ) -> Vec<Applied<'p>> {
        let mut applied = Vec::new();
        for (index, (dimension, (sources, targets))) in self
            .config
            .dimensions
            .iter()
            .zip(&self.dimensions.0)
            .enumerate()
        {
            if sources.undecided.contains(&opening.id) {
                applied.push(Applied::Undecided(message!(
                    "whether {label} applies to it is undecided",
                    label = dimension.label
                )));
                continue;
            }
            if !sources.matched.contains(&opening.id) {
                continue;
            }
            let measured = match (&dimension.to, targets) {
                (To::Edge(edge), _) => Ok(Self::edge_measure(
                    placed,
                    host,
                    section,
                    dimension,
                    *edge,
                    self.config.axes,
                )),
                (To::Openings { overlap, .. }, Some(targets)) => {
                    self.target_measure(opening, placed, dimension, *overlap, targets)
                }
                (To::Openings { .. }, None) => Ok(None),
            };
            match measured {
                Ok(None) => {}
                Ok(Some(measure)) => applied.push(Applied::Measured(index, Ok(measure))),
                Err(error) => applied.push(Applied::Measured(index, Err(error))),
            }
        }
        applied
    }

    /// The distance from the host's `edge`; none where the outline passes
    /// through the opening, which is found apart.
    fn edge_measure<'p>(
        placed: &Placed,
        host: &Host,
        section: Section,
        dimension: &Dimension<'_>,
        edge: Edge,
        axes: FaceAxes,
    ) -> Option<Measure<'p>> {
        let distance = edge_distance(host, placed, section, edge, axes)?;
        let exact = distance.1.is_finite();
        Some(Measure {
            distance,
            words: message!(
                "opening is {exact}{distance} from the {edge} of its host {host} along its {along}",
                exact = if exact { "" } else { "at least " },
                distance = stated_clear(distance),
                edge = edge.name(),
                host = placed.host.local_id,
                along = dimension.along.name()
            ),
            target: None,
            open: message!(
                "its distance from the {edge} of its host {host} may miss {label}: {bounds}",
                edge = edge.name(),
                host = placed.host.local_id,
                label = dimension.label,
                bounds = placed.bounds()
            ),
        })
    }

    /// The distance to the nearest target opening of the host. The nearest
    /// sure target bounds it from above, and every undecided one below it;
    /// an opening whose place is unknown may be nearer still. A host with
    /// no target measures none; one with no sure target is undecided. The
    /// openings' extents are attained, so the gap between two is theirs, as
    /// near as each is known.
    fn target_measure<'p>(
        &'p self,
        opening: &Object,
        placed: &Placed,
        dimension: &Dimension<'_>,
        overlap: bool,
        targets: &Population,
    ) -> Result<Option<Measure<'p>>, Unavailable> {
        let (own, own_across) = split(placed, dimension.along);
        let mut sure: Vec<(Span, &ObjectId, &Placed)> = Vec::new();
        let mut possible: Vec<(f64, &ObjectId)> = Vec::new();
        let mut unknown: Vec<ObjectId> = Vec::new();
        for (other, neighbour) in self.neighbours(opening, placed) {
            if !targets.contains(other) {
                continue;
            }
            let Some(neighbour) = neighbour else {
                unknown.push(other.clone());
                continue;
            };
            let (theirs, their_across) = split(neighbour, dimension.along);
            if overlap && overlap_of(own_across.outer, their_across.outer) <= ROUNDING {
                continue;
            }
            // One that may lie beside it may not count.
            let counts = !overlap || overlap_of(own_across.inner, their_across.inner) > ROUNDING;
            let nearest = gap(own.outer, theirs.outer);
            if counts && targets.matched.contains(other) {
                let distance = (nearest, gap(own.inner, theirs.inner).max(nearest));
                sure.push((distance, other, neighbour));
            } else {
                possible.push((nearest, other));
            }
        }
        sure.sort_by(|a, b| a.0.1.total_cmp(&b.0.1).then_with(|| a.1.cmp(b.1)));
        let Some(&(nearest, target, neighbour)) = sure.first() else {
            if possible.is_empty() && unknown.is_empty() {
                return Ok(None);
            }
            unknown.extend(possible.into_iter().map(|(_, other)| other.clone()));
            return Err(undecided(dimension, &unknown));
        };
        let lower = if unknown.is_empty() {
            sure.iter()
                .map(|(distance, _, _)| distance.0)
                .chain(possible.iter().map(|(distance, _)| *distance))
                .fold(nearest.0, f64::min)
        } else {
            0.0
        };
        unknown.extend(
            possible
                .into_iter()
                .filter(|(distance, _)| *distance < nearest.1)
                .map(|(_, other)| other.clone()),
        );
        Ok(Some(Measure {
            distance: (lower, nearest.1),
            words: message!(
                "opening is {nearest} from opening {target} along the {along} of its host {host}",
                nearest = stated(nearest),
                target = target.local_id,
                along = dimension.along.name(),
                host = placed.host.local_id
            ),
            target: Some((target, neighbour)),
            open: if unknown.is_empty() {
                message!(
                    "its distance from opening {target} may miss {label}: the openings' extents are known only within bounds",
                    target = target.local_id,
                    label = dimension.label
                )
            } else {
                undecided(dimension, &unknown).1
            },
        }))
    }
}

/// An opening's extent along the row's direction and across it.
fn split(placed: &Placed, along: Along) -> (Extent, Extent) {
    match along {
        Along::Length => (placed.length, placed.height),
        Along::Height => (placed.height, placed.length),
    }
}

fn overlap_of(a: Span, b: Span) -> f64 {
    a.1.min(b.1) - a.0.max(b.0)
}

fn undecided(dimension: &Dimension<'_>, unknown: &[ObjectId]) -> Unavailable {
    (
        NotEvaluatedReason::IncompleteEvidence,
        message!(
            "{label} may be measured to {unknown}, whose place or selection is undecided",
            label = dimension.label,
            unknown = list(unknown)
        ),
    )
}
