//! The clear width of a flight or a ramp's run: the narrowest free width
//! across it that the `clear_width_obstacles` (handrails, walls, anything
//! beside or over it) leave between two heights above its pitch line, as
//! the walking-surface service measures it.
//!
//! A stair's landings are measured the same way above their level, across
//! the direction leaving the flight, between the obstacles bounding them
//! (`landing_clear_width_minimum`); a landing a side of which no
//! selected obstacle reaches is not evaluated. The least of a flight's and
//! its landings' clear widths, or in whole-stair mode of every flight and
//! landing between flights of the stair, is judged against
//! `total_clear_width_minimum`.

#[cfg(feature = "parity-reference")]
use axioval_engine::Deviation;
use axioval_engine::{
    ClearWidthRequest, LandingClearWidthRequest, LandingRequest, MeasuredInterval, NarrowestPlace,
    ParameterDescriptor, ParameterType, WalkingEnd, WalkingStretch, WalkingSurfaceServiceHandle,
};
use axioval_ir::contract::Selector;
use axioval_ir::wording::Listed as _;
use axioval_ir::{Evidence, ObjectId};

#[cfg(feature = "parity-reference")]
use super::{Check, Checks, length, slack};
use super::{Selected, service_error};
#[cfg(feature = "parity-reference")]
use crate::level_spacing::{metres, shown};
#[cfg(feature = "parity-reference")]
use crate::plan_area::{Verdict, judge_length as judge};
#[cfg(feature = "parity-reference")]
use crate::support::{Parameters, Unavailable, invalid};

/// The clear-width checks of one rule.
pub(super) struct ClearWidthCheck<'a> {
    #[cfg(feature = "parity-reference")]
    pub(super) obstacles: &'a Selector,
    #[cfg(feature = "parity-reference")]
    minimum: Option<f64>,
    #[cfg(feature = "parity-reference")]
    landing: Option<f64>,
    #[cfg(feature = "parity-reference")]
    total: Option<f64>,
    band: (f64, f64),
    // The selector's lifetime, which only the parity reference reads.
    marker: std::marker::PhantomData<&'a Selector>,
}

#[cfg(feature = "parity-reference")]
impl ClearWidthCheck<'_> {
    /// Whether landings are measured: for their own minimum or the total.
    pub(super) fn landings(&self) -> bool {
        self.landing.is_some() || self.total.is_some()
    }

    /// Whether the flight or run itself is measured.
    fn stretches(&self) -> bool {
        self.minimum.is_some() || self.total.is_some()
    }

    /// The least of all flight and landing clear widths, when declared.
    pub(super) fn total(&self) -> Option<f64> {
        self.total
    }
}

pub(super) fn descriptors() -> Vec<ParameterDescriptor> {
    vec![
        ParameterDescriptor::optional("clear_width_minimum", ParameterType::Quantity),
        ParameterDescriptor::optional("clear_width_obstacles", ParameterType::Selector),
        ParameterDescriptor::optional("clear_width_band_from", ParameterType::Quantity),
        ParameterDescriptor::optional("clear_width_band_to", ParameterType::Quantity),
    ]
}

/// The landing and total clear widths, which only stairs take.
pub(super) fn stair_descriptors() -> Vec<ParameterDescriptor> {
    vec![
        ParameterDescriptor::optional("landing_clear_width_minimum", ParameterType::Quantity),
        ParameterDescriptor::optional("total_clear_width_minimum", ParameterType::Quantity),
    ]
}

#[cfg(feature = "parity-reference")]
pub(super) fn parse<'a>(
    parameters: &Parameters<'a>,
) -> Result<Option<ClearWidthCheck<'a>>, Unavailable> {
    let minimum = length(parameters, "clear_width_minimum")?;
    let landing = length(parameters, "landing_clear_width_minimum")?;
    let total = length(parameters, "total_clear_width_minimum")?;
    let obstacles = parameters.selector("clear_width_obstacles")?;
    let from = length(parameters, "clear_width_band_from")?;
    let to = length(parameters, "clear_width_band_to")?;
    let declared = minimum.is_some() || landing.is_some() || total.is_some();
    match (declared, obstacles, from, to) {
        (true, Some(obstacles), Some(from), Some(to)) if from < to => Ok(Some(ClearWidthCheck {
            obstacles,
            minimum,
            landing,
            total,
            band: (from, to),
            marker: std::marker::PhantomData,
        })),
        (false, None, None, None) => Ok(None),
        _ => Err(invalid(
            "a clear-width minimum (`clear_width_minimum`, \
             `landing_clear_width_minimum` or `total_clear_width_minimum`), \
             `clear_width_obstacles`, `clear_width_band_from` and `clear_width_band_to` are \
             declared together, the band's bottom below its top",
        )),
    }
}

impl<'a> ClearWidthCheck<'a> {
    /// A check measuring only, over `obstacles` between the heights `band`.
    pub(super) fn measuring(obstacles: &'a Selector, band: (f64, f64)) -> Self {
        #[cfg(not(feature = "parity-reference"))]
        let _ = obstacles;
        Self {
            #[cfg(feature = "parity-reference")]
            obstacles,
            #[cfg(feature = "parity-reference")]
            minimum: None,
            #[cfg(feature = "parity-reference")]
            landing: None,
            #[cfg(feature = "parity-reference")]
            total: None,
            band,
            marker: std::marker::PhantomData,
        }
    }
}

impl Width {
    /// The measured width and whether its evidence is exact, or why it is
    /// not known.
    pub(super) fn interval(&self) -> Result<(MeasuredInterval, bool), String> {
        self.measured
            .as_ref()
            .map(|measured| (measured.width, measured.evidence.exact))
            .map_err(Clone::clone)
    }
}

/// What a clear width was measured over.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// The flight or run itself.
    Stretch,
    /// The landing at the bottom (`false`) or top (`true`) of a flight.
    Landing(bool),
}

/// One measured clear width, or why it is not known.
#[derive(Clone)]
pub(super) struct Width {
    place: Place,
    /// The flight or ramp it belongs to.
    pub(super) owner: ObjectId,
    /// The stretch or landing in a message: `the flight`, `run 1 of 2`.
    label: String,
    /// What the band stands on in a message: `its pitch line`, `its level`.
    above: &'static str,
    measured: Result<Measured, String>,
}

/// A measured clear width: its interval, the obstacles bounding its
/// narrowest place and the measurement.
#[derive(Clone)]
struct Measured {
    width: MeasuredInterval,
    governing: Vec<ObjectId>,
    narrowest: Option<NarrowestPlace>,
    evidence: Evidence,
}

impl Width {
    /// The stretch or landing in a message: `the flight`, `run 1 of 2`.
    pub(super) fn label(&self) -> &str {
        &self.label
    }

    /// What the band stands on in a message: `its pitch line`, `its level`.
    pub(super) fn above(&self) -> &'static str {
        self.above
    }

    /// How a stair's total names it: by its flight.
    pub(super) fn owned(&self) -> String {
        self.named(true)
    }

    /// Whether it is a landing's.
    pub(super) fn is_landing(&self) -> bool {
        matches!(self.place, Place::Landing(_))
    }

    /// Where it is narrowest, where the service tells.
    pub(super) fn narrowest(&self) -> Option<NarrowestPlace> {
        self.measured.as_ref().ok()?.narrowest
    }

    /// The obstacles bounding its narrowest place, where measured.
    pub(super) fn governing(&self) -> &[ObjectId] {
        self.measured
            .as_ref()
            .map_or(&[], |measured| measured.governing.as_slice())
    }

    #[cfg(feature = "parity-reference")]
    fn evidence(&self) -> Vec<Evidence> {
        self.measured
            .as_ref()
            .map(|measured| vec![measured.evidence.clone()])
            .unwrap_or_default()
    }

    /// The width named in a stair's total: the flight's own label replaced
    /// by the flight's identity.
    fn named(&self, owned: bool) -> String {
        if !owned {
            return self.label.clone();
        }
        match self.place {
            Place::Stretch => message!("flight {owner}", owner = self.owner),
            Place::Landing(top) => message!(
                "the landing at the {top} of flight {owner}",
                top = if top { "top" } else { "bottom" },
                owner = self.owner
            ),
        }
    }
}

/// The clear width along one stretch, `label` naming it.
pub(super) fn stretch_width(
    stairs: &WalkingSurfaceServiceHandle,
    check: &ClearWidthCheck<'_>,
    candidates: &[ObjectId],
    (object, stretch): (&ObjectId, WalkingStretch),
    label: &str,
) -> Width {
    let measured = ClearWidthRequest::try_new(
        object.clone(),
        stretch,
        candidates.iter().cloned(),
        check.band,
    )
    .and_then(|request| stairs.measure_clear_width(&request))
    .map(|measured| Measured {
        width: measured.width(),
        governing: measured.governing().to_vec(),
        narrowest: measured.narrowest(),
        evidence: measured.evidence().clone(),
    })
    .map_err(|error| {
        message!(
            "the clear width of {label}: {error}",
            label,
            error = service_error(&error).1
        )
    });
    Width {
        place: Place::Stretch,
        owner: object.clone(),
        label: label.to_owned(),
        above: "its pitch line",
        measured,
    }
}

/// The clear width of the landing at one end of a flight: `None` when no
/// selected object carries one there and the landing selection is decided.
pub(super) fn landing_width(
    stairs: &WalkingSurfaceServiceHandle,
    check: &ClearWidthCheck<'_>,
    candidates: &[ObjectId],
    landings: &Selected,
    (object, top): (&ObjectId, bool),
) -> Option<Width> {
    let end = if top {
        WalkingEnd::FlightTop
    } else {
        WalkingEnd::FlightBottom
    };
    let label = message!(
        "the landing at the {top} of the flight",
        top = if top { "top" } else { "bottom" }
    );
    let width = |measured: Result<Measured, String>| Width {
        place: Place::Landing(top),
        owner: object.clone(),
        label: label.clone(),
        above: "its level",
        measured,
    };
    let (carriers, undecided) = match landings {
        Ok(landings) => landings,
        Err((_, message)) => return Some(width(Err(message.clone()))),
    };
    let request = LandingClearWidthRequest::try_new(
        LandingRequest::new(object.clone(), end, carriers.iter().cloned()),
        candidates.iter().cloned(),
        check.band,
    );
    let measured = match request.and_then(|request| stairs.measure_landing_clear_width(&request)) {
        Ok(measured) => measured,
        Err(error) => {
            return Some(width(Err(message!(
                "the clear width of {label}: {error}",
                label,
                error = service_error(&error).1
            ))));
        }
    };
    let Some(landing) = measured.landing() else {
        return undecided.then(|| {
            width(Err(message!("no selected slab or landing meets {trim_start_matches}, but an object the selection could not decide may carry one", trim_start_matches = label.trim_start_matches("the landing at "))))
        });
    };
    let (low, high) = landing.bounds();
    let unbounded: Vec<&str> = [(low, "right"), (high, "left")]
        .iter()
        .filter(|(bounds, _)| bounds.is_empty())
        .map(|(_, side)| *side)
        .collect();
    if !unbounded.is_empty() {
        return Some(width(Err(message!(
            "no selected obstacle bounds the {unbounded} side of {label} ({carrier}), so its clear width is not measured",
            unbounded = unbounded.listed(" and the "),
            label,
            carrier = landing.carrier()
        ))));
    }
    Some(width(Ok(Measured {
        width: landing.width(),
        governing: landing.governing().to_vec(),
        narrowest: landing.narrowest(),
        evidence: measured.evidence().clone(),
    })))
}

/// The clear widths one flight's checks measure: the flight's own when
/// `clear_width_minimum` or the total asks for it, and its landings at
/// `ends` when the landing minimum or the total does.
#[cfg(feature = "parity-reference")]
pub(super) fn flight_widths(
    stairs: &WalkingSurfaceServiceHandle,
    check: &ClearWidthCheck<'_>,
    (obstacles, landings): (&Selected, Option<&Selected>),
    object: &ObjectId,
    ends: [bool; 2],
) -> Result<Vec<Width>, String> {
    let (candidates, _) = obstacles.as_ref().map_err(|(_, message)| message.clone())?;
    let mut widths = Vec::new();
    if check.stretches() {
        widths.push(stretch_width(
            stairs,
            check,
            candidates,
            (object, WalkingStretch::Flight),
            "the flight",
        ));
    }
    if check.landings()
        && let Some(landings) = landings
    {
        for (top, measured) in [(false, ends[0]), (true, ends[1])] {
            if measured {
                widths.extend(landing_width(
                    stairs,
                    check,
                    candidates,
                    landings,
                    (object, top),
                ));
            }
        }
    }
    Ok(widths)
}

/// Each width against its own minimum: a flight's or run's against
/// `clear_width_minimum`, a landing's against the landing minimum. An
/// obstacle the selection could not decide can only narrow it: too narrow
/// stands, wide enough is not evaluated.
#[cfg(feature = "parity-reference")]
pub(super) fn judge_each(check: &ClearWidthCheck<'_>, widths: &[Width], undecided: bool) -> Checks {
    let mut checks = Vec::new();
    for width in widths {
        let minimum = match width.place {
            Place::Stretch => check.minimum,
            Place::Landing(_) => check.landing,
        };
        let Some(minimum) = minimum else {
            continue;
        };
        let measured = match &width.measured {
            Ok(measured) => measured,
            Err(message) => {
                checks.push((Check::Undecided(message.clone()), vec![], vec![]));
                continue;
            }
        };
        let between = if measured.governing.is_empty() {
            "between its own sides".to_owned()
        } else {
            format!("beside {}", joined(&measured.governing))
        };
        let words = format!(
            "the clear width of {} {} to {} above {} is {} {between}",
            width.label,
            metres(check.band.0),
            metres(check.band.1),
            width.above,
            shown(measured.width.lower(), measured.width.upper())
        );
        let found = against(minimum, measured.width, undecided, &words, |pending| {
            format!("{words}; {pending}")
        });
        checks.push((found, width.evidence(), measured.governing.clone()));
    }
    checks
}

/// The least of `widths` against `minimum`, the total over `what` (`the
/// flight and its landings`); `owned` names each width's flight, and
/// `missing` says why widths may be missing. A width not measured can only
/// lower the least: too narrow stands, wide enough is not evaluated.
#[cfg(feature = "parity-reference")]
pub(super) fn judge_total(
    minimum: f64,
    widths: &[Width],
    undecided: bool,
    (what, owned): (&str, bool),
    missing: &[String],
) -> (Check, Vec<Evidence>, Vec<ObjectId>) {
    let mut unknown: Vec<String> = missing.to_vec();
    let mut known: Vec<(&Width, &Measured)> = Vec::new();
    for width in widths {
        match &width.measured {
            Ok(measured) => known.push((width, measured)),
            Err(message) => unknown.push(message.clone()),
        }
    }
    let evidence: Vec<Evidence> = widths.iter().flat_map(Width::evidence).collect();
    // The narrowest is the width of least upper bound; the least lies
    // between the least lower and the least upper bound.
    let Some((narrowest, measured)) = known
        .iter()
        .min_by(|a, b| a.1.width.upper().total_cmp(&b.1.width.upper()))
        .copied()
    else {
        return (
            Check::Undecided(format!(
                "the least clear width of {what} is not measured: {}",
                unknown.join("; ")
            )),
            evidence,
            vec![],
        );
    };
    let lower = known
        .iter()
        .map(|(_, measured)| measured.width.lower())
        .fold(f64::INFINITY, f64::min);
    let interval = MeasuredInterval::try_new(lower, measured.width.upper().max(lower))
        .unwrap_or(measured.width);
    let mut related = measured.governing.clone();
    if owned && !related.contains(&narrowest.owner) {
        related.push(narrowest.owner.clone());
    }
    let words = format!(
        "the least clear width of {what} is {}, at {}",
        shown(interval.lower(), interval.upper()),
        narrowest.named(owned)
    );
    let found = against(minimum, interval, undecided, &words, |pending| {
        format!("{words}; {pending}")
    });
    let found = match found {
        Check::Pass if !unknown.is_empty() => Check::Undecided(format!(
            "{words}, but {} may be narrower: {}",
            if unknown.len() == 1 {
                "a width"
            } else {
                "widths"
            },
            unknown.join("; ")
        )),
        other => other,
    };
    (found, evidence, related)
}

/// A width against a minimum, worded by `words`; `pending` words a pass an
/// undecided obstacle may narrow.
#[cfg(feature = "parity-reference")]
fn against(
    minimum: f64,
    width: MeasuredInterval,
    undecided: bool,
    words: &str,
    pending: impl Fn(&str) -> String,
) -> Check {
    let required = format!("at least {} required", metres(minimum));
    let slack = slack(width.upper());
    match judge(width.lower(), width.upper(), Some(minimum - slack), None) {
        Verdict::Fail(_) => Check::failed(
            format!("{words}; {required}"),
            Some(Deviation::below(minimum, width.lower(), width.upper())),
        ),
        Verdict::Pass if !undecided => Check::Pass,
        Verdict::Pass => Check::Undecided(pending(
            "an obstacle the selection could not decide may narrow it",
        )),
        Verdict::Undecided(_) => Check::Undecided(format!("{words}, which straddles {required}")),
    }
}

#[cfg(feature = "parity-reference")]
fn joined(objects: &[ObjectId]) -> String {
    objects
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(" and ")
}
