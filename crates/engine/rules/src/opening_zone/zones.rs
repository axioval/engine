//! Allowed zones: rows of insets from a host's ends and edges, each the
//! larger of a fraction of the host's span or depth and a minimum length.
//! An opening must lie within one of them.

use axioval_engine::{ColumnKind, Deviation, NotEvaluatedReason, TableColumn};
use axioval_ir::QuantityDimension;
use axioval_ir::wording::Listed as _;

use super::face::{Host, Span};
use super::{Judge, Placed, Section, misses, reaches, stated};
use crate::level_spacing::metres;
use crate::support::table::Row;
use crate::support::{Parameters, Unavailable, invalid, si_quantity};

/// The columns of `zones`: a name, and per side (`end`, `top`, `bottom`) a
/// fraction, what it is a fraction of, and a minimum length.
pub(super) const COLUMNS: &[TableColumn] = &[
    TableColumn::optional("name", ColumnKind::String),
    TableColumn::optional("end_fraction", ColumnKind::Number),
    TableColumn::optional("end_of", ColumnKind::String),
    TableColumn::optional("end_minimum", ColumnKind::Quantity),
    TableColumn::optional("top_fraction", ColumnKind::Number),
    TableColumn::optional("top_of", ColumnKind::String),
    TableColumn::optional("top_minimum", ColumnKind::Quantity),
    TableColumn::optional("bottom_fraction", ColumnKind::Number),
    TableColumn::optional("bottom_of", ColumnKind::String),
    TableColumn::optional("bottom_minimum", ColumnKind::Quantity),
];

/// What an inset's fraction is taken of.
#[derive(Clone, Copy)]
enum Reference {
    /// The host's length along `length_axis`.
    Span,
    /// The host's height along `height_axis`.
    Depth,
}

/// How far a zone keeps from one side: the larger of `fraction` of the
/// reference and `minimum`.
#[derive(Clone, Copy)]
struct Inset {
    fraction: f64,
    of: Reference,
    minimum: f64,
}

impl Inset {
    /// How far the inset may be off where the host's span and depth may be
    /// by `off`.
    fn doubt(self, off: f64) -> f64 {
        self.fraction * off
    }

    fn length(self, span: f64, depth: f64) -> f64 {
        let reference = match self.of {
            Reference::Span => span,
            Reference::Depth => depth,
        };
        (self.fraction * reference).max(self.minimum)
    }
}

/// One allowed zone.
pub(super) struct Zone {
    label: String,
    /// From both ends, the bottom and the top.
    end: Inset,
    bottom: Inset,
    top: Inset,
}

/// Reads `zones`; none when it is absent.
pub(super) fn parse(parameters: &Parameters<'_>) -> Result<Vec<Zone>, Unavailable> {
    let Some(rows) = parameters.table("zones")? else {
        return Ok(Vec::new());
    };
    if rows.is_empty() {
        return Err(invalid(
            "`zones` has no rows; leave it out to allow the whole host",
        ));
    }
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let number = index + 1;
            Ok(Zone {
                label: match row.text("name")? {
                    Some(name) if !name.trim().is_empty() => {
                        message!("zone `{trim}`", trim = name.trim())
                    }
                    _ => message!("zone {number}", number),
                },
                end: inset(*row, number, "end", Reference::Span)?,
                bottom: inset(*row, number, "bottom", Reference::Depth)?,
                top: inset(*row, number, "top", Reference::Depth)?,
            })
        })
        .collect()
}

fn inset(
    row: Row<'_>,
    number: usize,
    side: &str,
    default: Reference,
) -> Result<Inset, Unavailable> {
    let fraction = match row.number(&format!("{side}_fraction"))? {
        None => 0.0,
        Some(fraction) if fraction >= 0.0 => fraction,
        Some(_) => {
            return Err(invalid(message!(
                "`zones` row {number}'s `{side}_fraction` is negative",
                number,
                side
            )));
        }
    };
    let of = match row.text(&format!("{side}_of"))? {
        None => default,
        Some("span") => Reference::Span,
        Some("depth") => Reference::Depth,
        Some(other) => {
            return Err(invalid(message!(
                "`zones` row {number}'s `{side}_of` `{other}` is unsupported; use `span` or `depth`",
                number,
                side,
                other
            )));
        }
    };
    let minimum = match row.quantity(&format!("{side}_minimum"))? {
        None => 0.0,
        Some((value, unit)) => match si_quantity(value, unit)? {
            (value, QuantityDimension::Length) if value >= 0.0 => value,
            _ => {
                return Err(invalid(message!(
                    "`zones` row {number}'s `{side}_minimum` is not a non-negative length",
                    number,
                    side
                )));
            }
        },
    };
    Ok(Inset {
        fraction,
        of,
        minimum,
    })
}

/// A side's clear distance from an opening, least and most (negative when
/// the opening reaches into a flange), and the side's name.
struct Side {
    clear: Span,
    name: &'static str,
}

/// A side an opening is too near: its index in the sides, the clear
/// distance and the inset needed.
type Miss = (usize, Span, f64);

/// How one zone holds an opening.
enum Held {
    Inside,
    /// Surely outside, too near each of these sides.
    Outside(Vec<Miss>, Deviation),
    /// Its distance from a side is known only as a lower bound under the
    /// inset.
    Undecided,
}

impl Zone {
    /// Where the opening lies against this zone.
    fn holds(&self, sides: &[Side; 4], span: f64, depth: f64, off: f64) -> Held {
        let insets = [self.end, self.end, self.bottom, self.top];
        let mut missed = Vec::new();
        let mut open = false;
        for (index, (side, inset)) in sides.iter().zip(insets).enumerate() {
            let needed = inset.length(span, depth);
            let doubt = inset.doubt(off);
            let clear = (side.clear.0 - doubt, side.clear.1 + doubt);
            if reaches(clear, needed) {
                continue;
            }
            if misses(clear, needed) {
                missed.push((index, clear, needed));
            } else {
                open = true;
            }
        }
        let deviation = missed
            .iter()
            .map(|(_, clear, needed)| Deviation::below(*needed, clear.0, clear.1))
            .reduce(Deviation::worst);
        match deviation {
            Some(deviation) => Held::Outside(missed, deviation),
            None if open => Held::Undecided,
            None => Held::Inside,
        }
    }
}

fn describe(clear: Span, side: &str) -> String {
    if clear.1 < 0.0 {
        message!(
            "reaches {clear} into {side}",
            clear = stated((-clear.1, -clear.0)),
            side
        )
    } else {
        message!("is {clear} from {side}", clear = stated(clear), side)
    }
}

impl Judge<'_, '_> {
    /// The opening's clear distances from both ends, the bottom and the
    /// top (or the flanges, with `zone` `web`); `None` where the host's
    /// outline passes through it, which is found apart.
    fn sides(
        &self,
        host: &Host,
        placed: &Placed,
        section: Section,
    ) -> Result<Option<[Side; 4]>, Unavailable> {
        let Some(ends) = Self::clearance(host, self.config.axes.length, placed.length, section)
        else {
            return Ok(None);
        };
        let Some(edges) = self.far_clearance(host, placed, section)? else {
            return Ok(None);
        };
        let names = if self.config.web {
            ["the lower flange", "the upper flange"]
        } else {
            ["the bottom edge", "the top edge"]
        };
        let side = |clear, name| Side { clear, name };
        Ok(Some([
            side(ends[0], "an end"),
            side(ends[1], "an end"),
            side(edges[0], names[0]),
            side(edges[1], names[1]),
        ]))
    }

    /// Where the opening lies against the allowed zones: inside one is
    /// none, surely outside every one the miss of the zone it misses least,
    /// and an error where it may lie in one.
    pub(super) fn zone_miss(
        &self,
        host: &Host,
        placed: &Placed,
        section: Section,
    ) -> Result<Option<ZoneMiss>, Unavailable> {
        let zones = &self.config.zones;
        if zones.is_empty() {
            return Ok(None);
        }
        let Some(sides) = self.sides(host, placed, section)? else {
            return Ok(None);
        };
        let (_, length_bounds) = host.axis(self.config.axes.length);
        let (_, height_bounds) = host.axis(self.config.axes.height);
        let (span, depth) = (
            length_bounds.1 - length_bounds.0,
            height_bounds.1 - height_bounds.0,
        );
        let mut nearest: Option<(&Zone, Vec<Miss>, Deviation)> = None;
        let mut undecided = Vec::new();
        for zone in zones {
            match zone.holds(&sides, span, depth, 2.0 * host.doubt()) {
                Held::Inside => return Ok(None),
                Held::Undecided => undecided.push(zone.label.as_str()),
                Held::Outside(misses, deviation) => {
                    nearest = Some(match nearest {
                        Some((least, kept, graded)) if graded.lower() <= deviation.lower() => {
                            (least, kept, graded.least(deviation))
                        }
                        Some((_, _, graded)) => (zone, misses, graded.least(deviation)),
                        None => (zone, misses, deviation),
                    });
                }
            }
        }
        if !undecided.is_empty() {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "it may lie in {undecided} of its host {host}: {bounds}",
                    undecided = undecided.listed(" or "),
                    host = placed.host.local_id,
                    bounds = placed.bounds()
                ),
            ));
        }
        let Some((zone, misses, deviation)) = nearest else {
            return Ok(None);
        };
        // Only the parity reference grades by how far the zone is missed.
        #[cfg(not(feature = "parity-reference"))]
        let _ = deviation;
        // The side it misses most decides how far it misses the zone.
        let below =
            |(clear, needed): (Span, f64)| Deviation::below(needed, clear.0, clear.1).lower();
        let (clear, needed) = misses
            .iter()
            .map(|(_, clear, needed)| (*clear, *needed))
            .reduce(|most, miss| {
                if below(miss) > below(most) {
                    miss
                } else {
                    most
                }
            })
            .expect("a zone missed is missed at a side");
        let described = misses
            .iter()
            .map(|(index, clear, needed)| {
                message!(
                    "{index} ({needed} required)",
                    index = describe(*clear, sides[*index].name),
                    needed = metres(*needed)
                )
            })
            .collect::<Vec<_>>()
            .listed(" and ");
        let within = if zones.len() == 1 {
            message!(
                "its host {host}'s allowed zone",
                host = placed.host.local_id
            )
        } else {
            message!(
                "any of the {zones} allowed zones of its host {host}",
                zones = zones.len(),
                host = placed.host.local_id
            )
        };
        Ok(Some(ZoneMiss {
            message: message!(
                "opening lies outside {within}: nearest is {label}, where it {described}",
                within,
                label = zone.label,
                described
            ),
            clear,
            needed,
            #[cfg(feature = "parity-reference")]
            deviation,
        }))
    }
}

/// An opening surely outside every allowed zone: the finding's message,
/// the clear distance and inset of the side it misses most in the zone it
/// misses least, and how far it misses that zone.
pub(super) struct ZoneMiss {
    pub(super) message: String,
    pub(super) clear: Span,
    pub(super) needed: f64,
    #[cfg(feature = "parity-reference")]
    pub(super) deviation: Deviation,
}
