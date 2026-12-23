//! The implementations `stair-geometry` and `ramp-geometry` ran before
//! they became templates, kept behind `parity-reference` as the references
//! the templates are held to: each declared check judged here from the
//! walking-surface service's measurements.

#![allow(clippy::wildcard_imports)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::clear_width::Width;
use super::handrails::HandrailCheck;
use super::whole::{Across, Rise, meets, ordered, rise};
use super::*;
use crate::counts::{Population, real};
use crate::level_spacing::{metres, shown};
use crate::plan_area::{Verdict, deviation, judge_length as judge, judge_measured};
use crate::selection::select_objects;
use crate::support::table::Row;
use crate::support::{Traversal, defined_for, finding, si_quantity};
use axioval_engine::{
    ClearanceBelowRequest, FreeSpaceServiceHandle, HeadroomRequest, LandingRequest,
    ProximityServiceHandle, RiserClosure, Tread, TreadFlightRequest, WalkingStretch,
    WalkingSurfaceServiceHandle,
};
use axioval_ir::Object;
use axioval_ir::contract::Selector;

/// The replaced `stair-geometry`.
pub struct StairGeometryReference;

/// The replaced `ramp-geometry`.
pub struct RampGeometryReference;

fn angle(parameters: &Parameters<'_>, name: &str) -> Result<Option<f64>, Unavailable> {
    match parameters.quantity(name)? {
        None => Ok(None),
        Some((value, QuantityDimension::PlaneAngle)) if value >= 0.0 => Ok(Some(value)),
        Some((_, QuantityDimension::PlaneAngle)) => Err(invalid(format!("`{name}` is negative"))),
        Some(_) => Err(invalid(format!("`{name}` is not a plane angle"))),
    }
}

fn count(parameters: &Parameters<'_>, name: &str) -> Result<Option<usize>, Unavailable> {
    parameters
        .integer(name)?
        .map(|value| usize::try_from(value).map_err(|_| invalid(format!("`{name}` is negative"))))
        .transpose()
}

/// The headroom check both capabilities share.
struct HeadroomCheck<'a> {
    minimum: f64,
    obstacles: &'a Selector,
}

fn headroom_check<'a>(
    parameters: &Parameters<'a>,
) -> Result<Option<HeadroomCheck<'a>>, Unavailable> {
    let minimum = length(parameters, "minimum_headroom")?;
    let obstacles = parameters.selector("headroom_obstacles")?;
    match (minimum, obstacles) {
        (Some(minimum), Some(obstacles)) => Ok(Some(HeadroomCheck { minimum, obstacles })),
        (None, None) => Ok(None),
        _ => Err(invalid(
            "`minimum_headroom` and `headroom_obstacles` are declared together",
        )),
    }
}

/// The clearance-below check both capabilities share.
struct BelowCheck<'a> {
    minimum: f64,
    spaces: &'a Selector,
}

fn below_check<'a>(parameters: &Parameters<'a>) -> Result<Option<BelowCheck<'a>>, Unavailable> {
    let minimum = length(parameters, "minimum_headroom_below")?;
    let spaces = parameters.selector("headroom_below_spaces")?;
    match (minimum, spaces) {
        (Some(minimum), Some(spaces)) => Ok(Some(BelowCheck { minimum, spaces })),
        (None, None) => Ok(None),
        _ => Err(invalid(
            "`minimum_headroom_below` and `headroom_below_spaces` are declared together",
        )),
    }
}

/// The landing checks both capabilities share; `required` is the stair's,
/// `end_depth` and `end_width` the ramp's own minimums at its two ends.
struct LandingCheck<'a> {
    objects: &'a Selector,
    depth: Option<f64>,
    width: Option<f64>,
    end_depth: Option<f64>,
    end_width: Option<f64>,
    at_least_walking_width: bool,
    required: bool,
    /// Whether a landing door check asks for each landing; without it and
    /// without a size or presence check, the landings are selected only for
    /// their clear widths.
    doors: bool,
}

impl LandingCheck<'_> {
    fn sizes(&self) -> bool {
        self.depth.is_some()
            || self.width.is_some()
            || self.end_depth.is_some()
            || self.end_width.is_some()
            || self.at_least_walking_width
    }

    /// Whether each landing is measured for its size, presence or doors.
    fn measured(&self) -> bool {
        self.sizes() || self.required || self.doors
    }

    /// The depth and width minimums at a landing: a ramp's end landing takes
    /// its own where declared.
    fn minimums(&self, end: bool) -> (Option<f64>, Option<f64>) {
        if end {
            (self.end_depth.or(self.depth), self.end_width.or(self.width))
        } else {
            (self.depth, self.width)
        }
    }
}

fn landing_check<'a>(
    parameters: &Parameters<'a>,
    doors: bool,
    clear: bool,
) -> Result<Option<LandingCheck<'a>>, Unavailable> {
    let objects = parameters.selector("landing_objects")?;
    let depth = length(parameters, "landing_depth_minimum")?;
    let width = length(parameters, "landing_width_minimum")?;
    let end_depth = length(parameters, "end_landing_depth_minimum")?;
    let end_width = length(parameters, "end_landing_width_minimum")?;
    let at_least_walking_width = parameters
        .boolean("landing_at_least_walking_width")?
        .unwrap_or(false);
    let required = parameters.boolean("landings_required")?.unwrap_or(false);
    let declared = depth.is_some()
        || width.is_some()
        || end_depth.is_some()
        || end_width.is_some()
        || at_least_walking_width
        || required
        || doors
        || clear;
    match (objects, declared) {
        (Some(objects), true) => Ok(Some(LandingCheck {
            objects,
            depth,
            width,
            end_depth,
            end_width,
            at_least_walking_width,
            required,
            doors,
        })),
        (None, false) => Ok(None),
        (None, true) => Err(invalid("a landing check needs `landing_objects`")),
        (Some(_), false) => Err(invalid(
            "`landing_objects` is declared without a landing check",
        )),
    }
}

/// The width, landing, landing-door, clearance-below, handrail and
/// end-space checks both capabilities share.
struct WalkingConfig<'a> {
    width: Range,
    landing: Option<LandingCheck<'a>>,
    below: Option<BelowCheck<'a>>,
    handrail: Option<handrails::HandrailCheck<'a>>,
    end_space: Option<ramp_ends::EndSpaceCheck<'a>>,
    doors: Option<ramp_ends::DoorCheck<'a>>,
    clear: Option<clear_width::ClearWidthCheck<'a>>,
}

impl<'a> WalkingConfig<'a> {
    fn parse(parameters: &Parameters<'a>, ramp: bool) -> Result<Self, Unavailable> {
        let end_space = ramp_ends::parse_end_space(parameters)?;
        let break_doors = parameters.selector("handrail_break_doors")?.is_some();
        let doors = ramp_ends::parse_doors(parameters, break_doors)?;
        let clear = clear_width::parse(parameters)?;
        let landings = clear
            .as_ref()
            .is_some_and(clear_width::ClearWidthCheck::landings);
        Ok(Self {
            width: range(parameters, "width")?,
            landing: landing_check(parameters, doors.is_some() || break_doors, landings)?,
            below: below_check(parameters)?,
            handrail: handrails::parse(parameters, ramp)?,
            end_space,
            doors,
            clear,
        })
    }

    fn declared(&self) -> bool {
        self.width != (None, None)
            || self.landing.is_some()
            || self.below.is_some()
            || self.handrail.is_some()
            || self.end_space.is_some()
            || self.clear.is_some()
    }
}

/// The selections the checks of one rule send with their requests: decided
/// objects and whether the selector left any undecided.
struct Selections {
    headroom: Option<Selected>,
    landings: Option<Selected>,
    below: Option<Selected>,
    rails: Option<Selected>,
    ends: Option<Selected>,
    doors: Option<Selected>,
    clear: Option<Selected>,
    /// The selected landing doors' swings, with `landing_door_swing`.
    swings: Option<Vec<ramp_ends::DoorSwing>>,
}

impl Selections {
    fn select(
        context: &RuleContext<'_>,
        headroom: Option<&HeadroomCheck<'_>>,
        walking: &WalkingConfig<'_>,
    ) -> Self {
        let doors = walking
            .doors
            .as_ref()
            .map(|check| selected(context, check.doors, "door selection"));
        let swings = match (&walking.doors, &doors) {
            (Some(check), Some(Ok((doors, _)))) if check.swing => {
                Some(ramp_ends::door_swings(context, doors))
            }
            _ => None,
        };
        Self {
            headroom: headroom
                .map(|check| selected(context, check.obstacles, "headroom obstacle selection")),
            landings: walking
                .landing
                .as_ref()
                .map(|check| selected(context, check.objects, "landing selection")),
            below: walking
                .below
                .as_ref()
                .map(|check| selected(context, check.spaces, "space selection")),
            rails: walking
                .handrail
                .as_ref()
                .map(|check| selected(context, check.rails, "handrail selection")),
            ends: walking
                .end_space
                .as_ref()
                .map(|check| selected(context, check.obstacles, "end-space obstacle selection")),
            doors,
            clear: walking
                .clear
                .as_ref()
                .map(|check| selected(context, check.obstacles, "clear-width obstacle selection")),
            swings,
        }
    }
}

fn degrees(value: f64) -> String {
    format!("{}°", (value.to_degrees() * 1e4).round() / 1e4)
}

fn ratio(value: f64) -> String {
    format!("{}", (value * 1e6).round() / 1e6)
}

fn shown_ratio(interval: MeasuredInterval) -> String {
    let (low, high) = (ratio(interval.lower()), ratio(interval.upper()));
    if low == high {
        low
    } else {
        format!("between {low} and {high}")
    }
}

/// The worse of two optional deviations.
fn worse(one: Option<Deviation>, other: Option<Deviation>) -> Option<Deviation> {
    match (one, other) {
        (Some(one), Some(other)) => Some(one.worst(other)),
        (one, other) => one.or(other),
    }
}

/// Every `values` interval against `range`, each named `label n of N`.
fn every(label: &str, values: &[MeasuredInterval], range: Range, slack: f64) -> Check {
    let values: Vec<Option<MeasuredInterval>> = values.iter().copied().map(Some).collect();
    every_measured(label, &values, range, &|_| slack, (metres, judge))
}

/// Judges a value within the slack of its bounds alone: the rounding of the
/// lengths it was computed from (#560), in place of the one its dimension
/// allows.
fn judge_carried(lower: f64, upper: f64, minimum: Option<f64>, maximum: Option<f64>) -> Verdict {
    judge_measured(
        lower,
        upper,
        minimum,
        maximum,
        &axioval_engine::comparison::Tolerance::EXACT,
    )
}

/// How a kind of value is worded, and how it is judged beside its slack.
type Measure = (
    fn(f64) -> String,
    fn(f64, f64, Option<f64>, Option<f64>) -> Verdict,
);

/// Every value against `range`, each named `label n of N`, in `unit`; a
/// value not measured leaves the check undecided.
fn every_measured(
    label: &str,
    values: &[Option<MeasuredInterval>],
    (minimum, maximum): Range,
    slack: &dyn Fn(usize) -> f64,
    (unit, judge): Measure,
) -> Check {
    let total = values.len();
    let mut failing = Vec::new();
    let mut missed = None;
    let mut undecided = Vec::new();
    let mut unmeasured = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let Some(value) = value else {
            unmeasured.push(format!("{label} {} of {total}", index + 1));
            continue;
        };
        let (lower, upper) = (unit(value.lower()), unit(value.upper()));
        let measured = if lower == upper {
            lower
        } else {
            format!("between {lower} and {upper}")
        };
        let named = format!("{label} {} of {total} is {measured}", index + 1);
        let slack = slack(index);
        let (low, high) = (minimum.map(|m| m - slack), maximum.map(|m| m + slack));
        match judge(value.lower(), value.upper(), low, high) {
            Verdict::Pass => {}
            Verdict::Fail(_) => {
                failing.push(named);
                missed = worse(
                    missed,
                    deviation(value.lower(), value.upper(), minimum, maximum),
                );
            }
            Verdict::Undecided(_) => undecided.push(named),
        }
    }
    let bound = bound_words(minimum, maximum, unit);
    if !failing.is_empty() {
        Check::failed(format!("{}; {bound} required", failing.join(", ")), missed)
    } else if !undecided.is_empty() || !unmeasured.is_empty() {
        let mut message = Vec::new();
        if !undecided.is_empty() {
            message.push(format!("{}, which straddles {bound}", undecided.join(", ")));
        }
        if !unmeasured.is_empty() {
            message.push(format!("{} not measured", unmeasured.join(", ")));
        }
        Check::Undecided(message.join("; "))
    } else {
        Check::Pass
    }
}

/// `check` of a flight's measured risers, where a further one may follow the
/// last tread: what the measured ones miss stands, a pass does not, and an
/// open check gains `more`.
fn with_further(check: Check, more: Option<String>, joiner: &str) -> Check {
    match (check, more) {
        (Check::Undecided(message), Some(more)) if !joiner.is_empty() => {
            Check::Undecided(format!("{message}{joiner}{more}"))
        }
        (Check::Pass | Check::Undecided(_), Some(more)) => Check::Undecided(more),
        (check, _) => check,
    }
}

/// Every riser's closure: an open one fails, one not measured is
/// undecided.
fn closed(closures: &[RiserClosure]) -> Check {
    let total = closures.len();
    let named = |wanted: RiserClosure| -> Vec<String> {
        closures
            .iter()
            .enumerate()
            .filter(|(_, closure)| **closure == wanted)
            .map(|(index, _)| format!("riser {} of {total}", index + 1))
            .collect()
    };
    let (open, unknown) = (named(RiserClosure::Open), named(RiserClosure::NotMeasured));
    if !open.is_empty() {
        let open: Vec<String> = open
            .iter()
            .map(|riser| format!("{riser} is open"))
            .collect();
        Check::Fail(format!("{}; closed risers required", open.join(", ")))
    } else if !unknown.is_empty() {
        Check::Undecided(format!(
            "whether {} is closed is not measured",
            unknown.join(" or ")
        ))
    } else {
        Check::Pass
    }
}

/// The difference between the largest and smallest of `values`, as an
/// interval sure to hold it.
fn spread(values: &[MeasuredInterval]) -> Option<(f64, f64)> {
    let most_low = values
        .iter()
        .map(MeasuredInterval::lower)
        .reduce(f64::max)?;
    let most_high = values
        .iter()
        .map(MeasuredInterval::upper)
        .reduce(f64::max)?;
    let least_low = values
        .iter()
        .map(MeasuredInterval::lower)
        .reduce(f64::min)?;
    let least_high = values
        .iter()
        .map(MeasuredInterval::upper)
        .reduce(f64::min)?;
    let lower = (most_low - least_high).next_down().max(0.0);
    let upper = (most_high - least_low).next_up().max(lower);
    Some((lower, upper))
}

/// The spread of `values` against `tolerance`.
fn uniform(
    label: &str,
    values: &[MeasuredInterval],
    tolerance: f64,
    slack: f64,
    (unit, judge): Measure,
) -> Check {
    let Some((lower, upper)) = spread(values) else {
        return Check::Pass;
    };
    let listed = values
        .iter()
        .map(|value| {
            if unit(value.lower()) == unit(value.upper()) {
                unit(value.lower())
            } else {
                format!("{}..{}", unit(value.lower()), unit(value.upper()))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let measured = format!(
        "{label}s differ by {} ({listed})",
        if unit(lower) == unit(upper) {
            unit(lower)
        } else {
            format!("between {} and {}", unit(lower), unit(upper))
        }
    );
    match judge(lower, upper, None, Some(tolerance + slack)) {
        Verdict::Pass => Check::Pass,
        Verdict::Fail(_) => Check::Graded(
            format!("{measured}; at most {} allowed", unit(tolerance)),
            Deviation::above(tolerance, lower, upper),
        ),
        Verdict::Undecided(_) => Check::Undecided(format!(
            "{measured}, which straddles the tolerance {}",
            unit(tolerance)
        )),
    }
}

/// Reports `checks` for `object`: each failure a finding, each undecided
/// check a not-evaluated outcome.
pub(super) fn report(
    evaluation: &mut CapabilityEvaluation,
    rule: &CompiledRule,
    object: &ObjectId,
    checks: Vec<(Check, Vec<Evidence>, Vec<ObjectId>)>,
) {
    for (check, evidence, related) in checks {
        match check {
            Check::Pass => {}
            Check::Fail(message) => {
                evaluation.push_finding(finding(rule, object, message, evidence, related));
            }
            Check::Graded(message, deviation) => evaluation
                .push_graded_finding(finding(rule, object, message, evidence, related), deviation),
            Check::Undecided(message) => evaluation.push_object_not_evaluated(
                object.clone(),
                NotEvaluatedReason::IncompleteEvidence,
                message,
            ),
        }
    }
}

/// The decided objects and whether the selector left any undecided.
pub(super) fn selected(
    context: &RuleContext<'_>,
    selector: &Selector,
    what: &str,
) -> Result<(Vec<ObjectId>, bool), Unavailable> {
    let (objects, outcomes) = select_objects(context, selector);
    let mut undecided = BTreeSet::new();
    for outcome in outcomes.not_evaluated_outcomes() {
        match outcome.object_id() {
            Some(object) => {
                undecided.insert(object.clone());
            }
            None => {
                return Err((
                    outcome.reason().clone(),
                    format!("{what} is undecided: {}", outcome.message()),
                ));
            }
        }
    }
    Ok((
        objects.iter().map(|object| object.id.clone()).collect(),
        !undecided.is_empty(),
    ))
}

/// A least clearance against a minimum: `what` names it (`headroom above
/// the walking surface`), `relation` how it stands to the governing objects
/// (`under`, `over`) and `nothing` what an absent clearance means.
///
/// An object the selector could not decide (`undecided`, named `noun`) can
/// only lower the clearance: too little stands, enough is not evaluated.
struct Clearance<'a> {
    what: &'a str,
    relation: &'a str,
    nothing: &'a str,
    noun: &'a str,
}

impl Clearance<'_> {
    fn judge(
        &self,
        minimum: f64,
        clearance: Option<MeasuredInterval>,
        governing: &[ObjectId],
        undecided: bool,
    ) -> Check {
        let required = format!("at least {} required", metres(minimum));
        let pending = if undecided {
            format!(
                "; {} the selection could not decide may lower it",
                self.noun
            )
        } else {
            String::new()
        };
        let Some(clearance) = clearance else {
            return if undecided {
                Check::Undecided(format!("{}{pending}", self.nothing))
            } else {
                Check::Pass
            };
        };
        let named = governing
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let measured = format!(
            "{} is {} {} {named}",
            self.what,
            shown(clearance.lower(), clearance.upper()),
            self.relation,
        );
        match judge(clearance.lower(), clearance.upper(), Some(minimum), None) {
            Verdict::Fail(_) => Check::Graded(
                format!("{measured}; {required}"),
                Deviation::below(minimum, clearance.lower(), clearance.upper()),
            ),
            Verdict::Pass if !undecided => Check::Pass,
            Verdict::Pass => Check::Undecided(format!("{measured}{pending}")),
            Verdict::Undecided(_) => {
                Check::Undecided(format!("{measured}, which straddles {required}"))
            }
        }
    }
}

/// The headroom above `object` against the rule's minimum.
fn headroom(
    stairs: &WalkingSurfaceServiceHandle,
    check: &HeadroomCheck<'_>,
    obstacles: &Result<(Vec<ObjectId>, bool), Unavailable>,
    object: &ObjectId,
) -> (Check, Vec<Evidence>, Vec<ObjectId>) {
    let (candidates, undecided) = match obstacles {
        Ok(obstacles) => obstacles,
        Err((_, message)) => return (Check::Undecided(message.clone()), vec![], vec![]),
    };
    let request = HeadroomRequest::new(object.clone(), candidates.iter().cloned());
    let measured = match stairs.measure_headroom(&request) {
        Ok(measured) => measured,
        Err(error) => {
            return (
                Check::Undecided(format!("headroom: {}", service_error(&error).1)),
                vec![],
                vec![],
            );
        }
    };
    let clearance = Clearance {
        what: "headroom above the walking surface",
        relation: "under",
        nothing: "nothing selected stands above the walking surface",
        noun: "an obstacle",
    };
    let governing = measured.governing().to_vec();
    let check = clearance.judge(check.minimum, measured.clearance(), &governing, *undecided);
    (check, vec![measured.evidence().clone()], governing)
}

/// The clearance below `object` over the selected spaces' floors against
/// the rule's minimum; `noun` names the object (`flight`, `ramp`).
fn below(
    stairs: &WalkingSurfaceServiceHandle,
    check: &BelowCheck<'_>,
    spaces: &Result<(Vec<ObjectId>, bool), Unavailable>,
    object: &ObjectId,
    noun: &str,
) -> (Check, Vec<Evidence>, Vec<ObjectId>) {
    let (candidates, undecided) = match spaces {
        Ok(spaces) => spaces,
        Err((_, message)) => return (Check::Undecided(message.clone()), vec![], vec![]),
    };
    let request = ClearanceBelowRequest::new(object.clone(), candidates.iter().cloned());
    let measured = match stairs.measure_clearance_below(&request) {
        Ok(measured) => measured,
        Err(error) => {
            return (
                Check::Undecided(format!("headroom below: {}", service_error(&error).1)),
                vec![],
                vec![],
            );
        }
    };
    let what = format!("headroom below the {noun}");
    let nothing = format!("the {noun} stands above no selected space's floor");
    let clearance = Clearance {
        what: &what,
        relation: "over the floor of",
        nothing: &nothing,
        noun: "a space",
    };
    let governing = measured.governing().to_vec();
    let check = clearance.judge(check.minimum, measured.clearance(), &governing, *undecided);
    (check, vec![measured.evidence().clone()], governing)
}

/// The flight's width against the rule's range.
fn flight_width(width: MeasuredInterval, (minimum, maximum): Range, slack: f64) -> Check {
    let measured = format!("the flight is {} wide", shown(width.lower(), width.upper()));
    let bound = bound_words(minimum, maximum, metres);
    match judge(
        width.lower(),
        width.upper(),
        minimum.map(|m| m - slack),
        maximum.map(|m| m + slack),
    ) {
        Verdict::Pass => Check::Pass,
        Verdict::Fail(_) => Check::failed(
            format!("{measured}; {bound} required"),
            deviation(width.lower(), width.upper(), minimum, maximum),
        ),
        Verdict::Undecided(_) => Check::Undecided(format!("{measured}, which straddles {bound}")),
    }
}

/// One end of a flight or run whose landing is checked.
struct End<'a> {
    object: &'a ObjectId,
    which: WalkingEnd,
    /// The end in a message: `the top of the flight`.
    label: &'a str,
    /// The width of the flight or run, when measured.
    width: Option<MeasuredInterval>,
    /// `flight` or `run`.
    noun: &'a str,
    /// Whether this is one of a ramp's two outermost ends, where its
    /// end-landing minimums apply.
    outermost: bool,
}

/// A landing dimension against the declared minimum and, when the rule asks
/// for it, the width of the flight or run: the requirement is the larger,
/// an interval when that width is one.
fn landing_dimension(
    value: MeasuredInterval,
    stated: Option<f64>,
    walking: Option<MeasuredInterval>,
    slack: f64,
) -> Verdict {
    let stated = stated.unwrap_or(0.0);
    let (low, high) = walking.map_or((stated, stated), |walking| {
        (stated.max(walking.lower()), stated.max(walking.upper()))
    });
    match judge(value.lower(), value.upper(), Some(low - slack), None) {
        Verdict::Fail(message) => Verdict::Fail(message),
        _ => match judge(value.lower(), value.upper(), Some(high - slack), None) {
            Verdict::Pass => Verdict::Pass,
            _ => Verdict::Undecided(String::new()),
        },
    }
}

/// The landing at one end against the rule's landing checks.
fn landing(
    stairs: &WalkingSurfaceServiceHandle,
    check: &LandingCheck<'_>,
    candidates: &Selected,
    at: &End<'_>,
) -> (Checks, Option<LandingEvidence>) {
    let (candidates, undecided) = match candidates {
        Ok(candidates) => candidates,
        Err((_, message)) => {
            return (
                vec![(Check::Undecided(message.clone()), vec![], vec![])],
                None,
            );
        }
    };
    let request = LandingRequest::new(at.object.clone(), at.which, candidates.iter().cloned());
    let measured = match stairs.measure_landing(&request) {
        Ok(measured) => measured,
        Err(error) => {
            return (
                vec![(
                    Check::Undecided(format!(
                        "landing at {}: {}",
                        at.label,
                        service_error(&error).1
                    )),
                    vec![],
                    vec![],
                )],
                None,
            );
        }
    };
    let checks = landing_sizes(check, &measured, *undecided, at);
    (checks, Some(measured))
}

/// A measured landing against the rule's landing checks.
fn landing_sizes(
    check: &LandingCheck<'_>,
    measured: &LandingEvidence,
    undecided: bool,
    at: &End<'_>,
) -> Checks {
    let undecided = &undecided;
    let evidence = vec![measured.evidence().clone()];
    let pending = if *undecided {
        "; an object the selection could not decide may carry it"
    } else {
        ""
    };
    let Some(landing) = measured.landing() else {
        if !check.required {
            return vec![];
        }
        let message = format!("no selected slab or landing meets {}", at.label);
        let check = if *undecided {
            Check::Undecided(format!("{message}{pending}"))
        } else {
            Check::Fail(message)
        };
        return vec![(check, evidence, vec![])];
    };
    if !check.sizes() {
        return vec![];
    }
    let carrier = landing.carrier();
    let related = if carrier == at.object {
        vec![]
    } else {
        vec![carrier.clone()]
    };
    let (Some(depth), Some(width)) = (measured.depth(), measured.width()) else {
        return vec![(
            Check::Undecided(format!(
                "the landing {carrier} at {} fills no rectangle along the walking direction, so \
                 its size is not measured",
                at.label
            )),
            evidence,
            related,
        )];
    };
    let walking = if check.at_least_walking_width {
        match at.width {
            Some(width) => Some(width),
            None => {
                return vec![(
                    Check::Undecided(format!(
                        "the {}'s width is not measured, so the landing at {} is not compared \
                         with it",
                        at.noun, at.label
                    )),
                    evidence,
                    related,
                )];
            }
        }
    } else {
        None
    };
    let slack = 2.0 * slack(landing_scale(measured));
    let mut checks = Vec::new();
    let (depth_minimum, width_minimum) = check.minimums(at.outermost);
    for (value, stated, words) in [
        (depth, depth_minimum, "deep"),
        (width, width_minimum, "wide"),
    ] {
        if stated.is_none() && walking.is_none() {
            continue;
        }
        let dimension = Dimension {
            value,
            stated,
            walking,
            words,
        };
        let check = dimension.judge(at, slack, (*undecided).then_some(pending));
        checks.push((check, evidence.clone(), related.clone()));
    }
    checks
}

/// One dimension of a landing and what it must reach.
struct Dimension<'a> {
    value: MeasuredInterval,
    stated: Option<f64>,
    walking: Option<MeasuredInterval>,
    /// `deep` or `wide`.
    words: &'a str,
}

impl Dimension<'_> {
    /// How far the dimension falls short of its requirement, the larger of
    /// the stated minimum and the walking width, relative to it.
    fn shortfall(&self) -> Option<Deviation> {
        let stated = self.stated.unwrap_or(0.0);
        let (low, high) = self.walking.map_or((stated, stated), |walking| {
            (stated.max(walking.lower()), stated.max(walking.upper()))
        });
        let (lower, upper) = (self.value.lower(), self.value.upper());
        // A shortfall relative to the requirement grows with it.
        Deviation::try_new(
            Deviation::below(low, lower, upper).lower(),
            Deviation::below(high, lower, upper).upper(),
        )
    }

    /// The dimension against its requirement; with `pending`, an object the
    /// selection could not decide might carry a larger landing, so a
    /// shortfall is not evaluated.
    fn judge(&self, at: &End<'_>, slack: f64, pending: Option<&str>) -> Check {
        let mut required = Vec::new();
        if let Some(stated) = self.stated {
            required.push(metres(stated));
        }
        if let Some(walking) = self.walking {
            required.push(format!(
                "the {}'s width ({})",
                at.noun,
                shown(walking.lower(), walking.upper())
            ));
        }
        let required = format!("at least {} required", required.join(" and "));
        let measured = format!(
            "the landing at {} is {} {}",
            at.label,
            shown(self.value.lower(), self.value.upper()),
            self.words
        );
        match landing_dimension(self.value, self.stated, self.walking, slack) {
            Verdict::Pass => Check::Pass,
            Verdict::Fail(_) => match pending {
                Some(pending) => Check::Undecided(format!("{measured}; {required}{pending}")),
                None => Check::failed(format!("{measured}; {required}"), self.shortfall()),
            },
            Verdict::Undecided(_) => {
                Check::Undecided(format!("{measured}, which straddles {required}"))
            }
        }
    }
}

struct StairConfig<'a> {
    walking_line_offset: Option<f64>,
    winder_angle_maximum: Option<f64>,
    winder_angle_minimum: Option<f64>,
    forbid_open_risers: bool,
    riser: Range,
    going: Range,
    step_length: Range,
    nosing: Range,
    risers: (Option<usize>, Option<usize>),
    maximum_rise: Option<f64>,
    riser_tolerance: Option<f64>,
    going_tolerance: Option<f64>,
    headroom: Option<HeadroomCheck<'a>>,
    walking: WalkingConfig<'a>,
    /// With `stair_path`, the rule selects whole stairs.
    stair: Option<StairMode<'a>>,
    tactile: Option<tactile::TactileCheck<'a>>,
}

impl<'a> StairConfig<'a> {
    fn parse(rule: &'a CompiledRule) -> Result<Self, Unavailable> {
        let parameters = Parameters(rule);
        let walking_line_offset = length(&parameters, "walking_line_offset")?;
        if walking_line_offset == Some(0.0) {
            return Err(invalid("`walking_line_offset` is zero"));
        }
        let config = Self {
            walking_line_offset,
            winder_angle_maximum: angle(&parameters, "winder_angle_maximum")?,
            winder_angle_minimum: angle(&parameters, "winder_angle_minimum")?,
            forbid_open_risers: parameters.boolean("forbid_open_risers")?.unwrap_or(false),
            riser: range(&parameters, "riser")?,
            going: range(&parameters, "going")?,
            step_length: range(&parameters, "step_length")?,
            nosing: range(&parameters, "nosing")?,
            risers: (
                count(&parameters, "minimum_risers")?,
                count(&parameters, "maximum_risers")?,
            ),
            maximum_rise: length(&parameters, "maximum_rise")?,
            riser_tolerance: length(&parameters, "riser_tolerance")?,
            going_tolerance: length(&parameters, "going_tolerance")?,
            headroom: headroom_check(&parameters)?,
            walking: WalkingConfig::parse(&parameters, false)?,
            stair: None,
            tactile: tactile::parse(&parameters)?,
        };
        let stair = parse(
            &parameters,
            config.walking.handrail.as_ref(),
            parameters.selector("landing_objects")?.is_some(),
        )?;
        let config = Self { stair, ..config };
        if let (Some(minimum), Some(maximum)) = config.risers
            && minimum > maximum
        {
            return Err(invalid("`minimum_risers` exceeds `maximum_risers`"));
        }
        if let (Some(minimum), Some(maximum)) =
            (config.winder_angle_minimum, config.winder_angle_maximum)
            && minimum > maximum
        {
            return Err(invalid(
                "`winder_angle_minimum` exceeds `winder_angle_maximum`",
            ));
        }
        let none = |range: Range| range == (None, None);
        if none(config.riser)
            && none(config.going)
            && none(config.step_length)
            && none(config.nosing)
            && config.risers == (None, None)
            && config.maximum_rise.is_none()
            && config.riser_tolerance.is_none()
            && config.going_tolerance.is_none()
            && config.winder_angle_maximum.is_none()
            && config.winder_angle_minimum.is_none()
            && !config.forbid_open_risers
            && config.headroom.is_none()
            && !config.walking.declared()
            && !config.stair.as_ref().is_some_and(StairMode::declared)
            && config.tactile.is_none()
        {
            return Err(invalid("declare at least one stair check"));
        }
        Ok(config)
    }
}

impl RuleCapability for StairGeometryReference {
    fn id(&self) -> &'static str {
        "axioval:capability.stair-geometry"
    }

    fn grades_deviation(&self) -> bool {
        true
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        super::stair_parameters()
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        if crate::object_parameters::has_object_parameters(rule) {
            return crate::object_parameters::per_object(self, context, rule);
        }
        let config = match StairConfig::parse(rule) {
            Ok(config) => config,
            Err((reason, message)) => {
                return CapabilityEvaluation::not_evaluated(
                    reason,
                    format!("stair-geometry: {message}"),
                );
            }
        };
        let Some(stairs) = context.services.get::<WalkingSurfaceServiceHandle>() else {
            return CapabilityEvaluation::not_evaluated(
                NotEvaluatedReason::MissingService,
                "walking-surface service is not registered",
            );
        };
        let (selected, mut evaluation) = select_objects(context, &rule.selector);
        let selections = Selections::select(context, config.headroom.as_ref(), &config.walking);
        let free = context.services.get::<FreeSpaceServiceHandle>();
        let tactiles = config
            .tactile
            .as_ref()
            .map(|check| tactile::read(context, check));
        let flights = Flights {
            stairs,
            free,
            config: &config,
            selections: &selections,
            tactiles: tactiles.as_deref(),
        };
        if let Some(mode) = &config.stair {
            evaluate(context, rule, mode, &flights, &selected, &mut evaluation);
            return evaluation;
        }
        for object in selected {
            let flight = match defined_for(context, object, "flight_rise")
                .and_then(|()| flights.measure(&object.id))
            {
                Ok(flight) => flight,
                Err((reason, message)) => {
                    evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                    continue;
                }
            };
            report(
                &mut evaluation,
                rule,
                &object.id,
                flights.checks(&flight, Intermediate::default()).0,
            );
        }
        evaluation
    }
}

/// One rule's flights: how each is measured and checked.
pub(super) struct Flights<'s, 'a> {
    stairs: &'s WalkingSurfaceServiceHandle,
    free: Option<&'s FreeSpaceServiceHandle>,
    config: &'s StairConfig<'a>,
    selections: &'s Selections,
    /// The objects that may be tactile surfaces, with a tactile check.
    tactiles: Option<&'s [tactile::Tactile]>,
}

/// Which ends of a flight lie on a landing between two flights of a stair.
#[derive(Clone, Copy, Default)]
pub(super) struct Intermediate {
    bottom: bool,
    top: bool,
}

impl Flights<'_, '_> {
    /// The flight `object`, walked where the rule places its line.
    fn measure(&self, object: &ObjectId) -> Result<TreadFlight, Unavailable> {
        let request = match self.config.walking_line_offset {
            None => Ok(TreadFlightRequest::new(object.clone())),
            Some(offset) => TreadFlightRequest::from_inner_side(object.clone(), offset),
        };
        request
            .and_then(|request| self.stairs.measure_tread_flight(&request))
            .map_err(|error| service_error(&error))
    }

    /// Every check the rule declares on one flight, each citing it; the
    /// tactile strips on `intermediate` ends only where the rule asks for
    /// them. In whole-stair mode the landings' clear widths are measured on
    /// `intermediate` ends only, and returned with the flight's own for the
    /// stair's total.
    fn checks(
        &self,
        flight: &TreadFlight,
        intermediate: Intermediate,
    ) -> (Checks, Vec<clear_width::Width>) {
        let (stairs, config, selections) = (self.stairs, self.config, self.selections);
        let object = flight.object();
        let mut checks = stair_checks(config, flight);
        if let (Some(check), Some(obstacles)) = (&config.headroom, &selections.headroom) {
            checks.push(headroom(stairs, check, obstacles, object));
        }
        let width = flight.width();
        if config.walking.width != (None, None) {
            checks.push(match width {
                Some(width) => {
                    let slack = slack(flight_scale(flight));
                    (
                        flight_width(width, config.walking.width, slack),
                        vec![],
                        vec![],
                    )
                }
                None => (
                    Check::Undecided(
                        "the flight's width is not measured: a tread fills no rectangle along \
                         the direction it climbs, as a winder never does"
                            .into(),
                    ),
                    vec![],
                    vec![],
                ),
            });
        }
        let door = LandingDoors {
            free: self.free,
            walking: &config.walking,
            selections,
        };
        checks.extend(flight_landings(stairs, &door, flight));
        if let (Some(check), Some(obstacles)) = (&config.walking.end_space, &selections.ends) {
            for (end, top) in [
                (WalkingEnd::FlightBottom, false),
                (WalkingEnd::FlightTop, true),
            ] {
                checks.push(ramp_ends::flight_end_space(
                    stairs,
                    self.free,
                    check,
                    obstacles,
                    flight,
                    top,
                    landing_level(flight, end),
                ));
            }
        }
        if let (Some(check), Some(tactiles)) = (&config.tactile, self.tactiles) {
            for (end, top, between) in [
                (WalkingEnd::FlightBottom, false, intermediate.bottom),
                (WalkingEnd::FlightTop, true, intermediate.top),
            ] {
                if between && !check.intermediate {
                    continue;
                }
                checks.push(tactile::strip(
                    stairs,
                    check,
                    tactiles,
                    flight,
                    top,
                    landing_level(flight, end),
                ));
            }
        }
        if let (Some(check), Some(spaces)) = (&config.walking.below, &selections.below) {
            checks.push(below(stairs, check, spaces, object, "flight"));
        }
        let (found, widths) = self.clear_widths(object, intermediate);
        checks.extend(found);
        if let (Some(check), Some(rails)) = (&config.walking.handrail, &selections.rails) {
            let along = handrails::Along {
                object,
                stretch: WalkingStretch::Flight,
                label: "the flight",
                width,
                risers: Some(handrails::RiserOffsets::of(flight)),
            };
            checks.extend(handrails::handrails(stairs, check, rails, &along));
        }
        let checks = checks
            .into_iter()
            .map(|(check, mut evidence, related)| {
                // Cited as the flight's rise, which an open end leaves open.
                let mut cited = flight.evidence().clone();
                cited.exact = flight.rise_is_exact();
                evidence.insert(0, cited);
                (check, evidence, related)
            })
            .collect();
        (checks, widths)
    }

    /// The clear widths of a flight and its landings against the rule's
    /// minimums, and the widths measured.
    fn clear_widths(
        &self,
        object: &ObjectId,
        intermediate: Intermediate,
    ) -> (Checks, Vec<clear_width::Width>) {
        let (stairs, config, selections) = (self.stairs, self.config, self.selections);
        let mut checks = Vec::new();
        let mut widths = Vec::new();
        if let (Some(check), Some(obstacles)) = (&config.walking.clear, &selections.clear) {
            let whole = config.stair.is_some();
            let ends = if whole {
                [intermediate.bottom, intermediate.top]
            } else {
                [true, true]
            };
            match clear_width::flight_widths(
                stairs,
                check,
                (obstacles, selections.landings.as_ref()),
                object,
                ends,
            ) {
                Ok(measured) => widths = measured,
                Err(message) => checks.push((Check::Undecided(message), vec![], vec![])),
            }
            let undecided = matches!(obstacles, Ok((_, true)));
            checks.extend(clear_width::judge_each(check, &widths, undecided));
            if let (Some(total), false, Ok(_)) = (check.total(), whole, obstacles) {
                checks.push(clear_width::judge_total(
                    total,
                    &widths,
                    undecided,
                    ("the flight and its landings", false),
                    &[],
                ));
            }
        }
        (checks, widths)
    }
}

/// The landing at each end of a flight against the rule's landing checks,
/// and the doors on it; nothing without a landing check.
fn flight_landings(
    stairs: &WalkingSurfaceServiceHandle,
    door: &LandingDoors<'_, '_>,
    flight: &TreadFlight,
) -> Checks {
    let (Some(check), Some(candidates)) = (&door.walking.landing, &door.selections.landings) else {
        return Vec::new();
    };
    if !check.measured() {
        return Vec::new();
    }
    let mut checks = Vec::new();
    for (end, label) in [
        (WalkingEnd::FlightBottom, "the bottom of the flight"),
        (WalkingEnd::FlightTop, "the top of the flight"),
    ] {
        // A turning flight's winders have no width: its landing is compared
        // with the tread that meets it.
        let width = if flight.walking_line().is_turning() {
            let tread = match end {
                WalkingEnd::FlightBottom => flight.treads().first(),
                _ => flight.treads().last(),
            };
            tread.and_then(Tread::width)
        } else {
            flight.width()
        };
        let at = End {
            object: flight.object(),
            which: end,
            label,
            width,
            noun: "flight",
            outermost: false,
        };
        let (found, measured) = landing(stairs, check, candidates, &at);
        checks.extend(found);
        if let Some(measured) = &measured {
            checks.extend(door.check(measured, landing_level(flight, end), label));
        }
    }
    checks
}

#[allow(clippy::too_many_lines)]
fn stair_checks(
    config: &StairConfig<'_>,
    flight: &TreadFlight,
) -> Vec<(Check, Vec<Evidence>, Vec<ObjectId>)> {
    let slack = slack(flight_scale(flight));
    let risers = flight.risers();
    let goings = flight.goings();
    let mut checks = Vec::new();
    let mut push = |check: Check| checks.push((check, Vec::new(), Vec::new()));
    let declared = |range: Range| range != (None, None);
    if declared(config.riser) {
        let further = super::further_riser(flight)
            .map(|why| format!("riser {} ({why}) not measured", risers.len() + 1));
        push(with_further(
            every("riser", &risers, config.riser, slack),
            further,
            "; ",
        ));
    }
    if declared(config.going) {
        push(every("going", &goings, config.going, slack));
    }
    if declared(config.nosing) {
        push(every("nosing", &flight.nosings(), config.nosing, slack));
    }
    if declared(config.step_length) {
        // Riser `i + 1` climbs onto tread `i`, whose going `i` leaves it.
        let steps: Vec<MeasuredInterval> = goings
            .iter()
            .zip(risers.iter().skip(1))
            .filter_map(|(going, riser)| step_length(*riser, *going))
            .collect();
        let steps: Vec<_> = steps.into_iter().map(Some).collect();
        push(every_measured(
            "step length (2r + g)",
            &steps,
            config.step_length,
            // Two risers and a going.
            &|_| 3.0 * rounding::LENGTH,
            (metres, judge_carried),
        ));
    }
    let (minimum, maximum) = config.risers;
    if minimum.is_some() || maximum.is_some() {
        let number = risers.len();
        let most = number + usize::from(flight.open_end().is_some());
        let too_few = minimum.is_some_and(|minimum| most < minimum);
        let too_many = maximum.is_some_and(|maximum| number > maximum);
        let may_miss = !too_few
            && !too_many
            && (minimum.is_some_and(|minimum| number < minimum)
                || maximum.is_some_and(|maximum| most > maximum));
        if too_few || too_many || may_miss {
            let words = match (minimum, maximum) {
                (Some(minimum), Some(maximum)) => format!("{minimum} to {maximum}"),
                (Some(minimum), None) => format!("at least {minimum}"),
                (_, Some(maximum)) => format!("at most {maximum}"),
                (None, None) => String::new(),
            };
            if let Some(why) = super::further_riser(flight).filter(|_| may_miss) {
                push(Check::Undecided(format!(
                    "the flight has {number} or {most} risers ({why}); {words} allowed"
                )));
            }
            let count = |value: usize| real(i64::try_from(value).unwrap_or(i64::MAX));
            let missed = match (minimum.filter(|_| too_few), maximum.filter(|_| too_many)) {
                (Some(minimum), _) => {
                    Some(Deviation::below(count(minimum), count(number), count(most)))
                }
                (None, Some(maximum)) => {
                    Some(Deviation::above(count(maximum), count(number), count(most)))
                }
                (None, None) => None,
            };
            if let Some(missed) = missed {
                push(Check::Graded(
                    format!("the flight has {number} risers; {words} allowed"),
                    missed,
                ));
            }
        }
    }
    if let Some(maximum) = config.maximum_rise {
        let rise = flight.rise();
        let measured = format!("the flight rises {}", shown(rise.lower(), rise.upper()));
        push(
            match judge(rise.lower(), rise.upper(), None, Some(maximum + slack)) {
                Verdict::Pass => Check::Pass,
                Verdict::Fail(_) => Check::Graded(
                    format!("{measured}; at most {} allowed", metres(maximum)),
                    Deviation::above(maximum, rise.lower(), rise.upper()),
                ),
                Verdict::Undecided(_) => Check::Undecided(format!(
                    "{measured}, which straddles at most {}{}",
                    metres(maximum),
                    super::further_riser(flight).map_or_else(String::new, |why| format!(": {why}"))
                )),
            },
        );
    }
    if let Some(tolerance) = config.riser_tolerance {
        push(with_further(
            uniform(
                "riser",
                &risers,
                tolerance,
                2.0 * rounding::LENGTH,
                (metres, judge_carried),
            ),
            super::further_riser(flight),
            "",
        ));
    }
    if let Some(tolerance) = config.going_tolerance {
        push(uniform(
            "going",
            &goings,
            tolerance,
            2.0 * rounding::LENGTH,
            (metres, judge_carried),
        ));
    }
    checks.extend(
        turning_checks(config, flight)
            .into_iter()
            .map(|check| (check, Vec::new(), Vec::new())),
    );
    checks
}

/// The checks a turning or open flight adds: winder angles and open
/// risers.
fn turning_checks(config: &StairConfig<'_>, flight: &TreadFlight) -> Vec<Check> {
    let mut checks = Vec::new();
    let winders = judged_winders(flight);
    if let Some(maximum) = config.winder_angle_maximum {
        let angles: Vec<_> = winders
            .iter()
            .map(|winder| winder.map(|(angle, _)| angle))
            .collect();
        checks.push(every_measured(
            "winder angle",
            &angles,
            (None, Some(maximum)),
            &|index| winders[index].map_or(0.0, |(_, rounding)| rounding),
            (degrees, judge_carried),
        ));
    }
    // A straight flight has no winder to judge.
    if let Some(minimum) = config.winder_angle_minimum
        && flight.walking_line().is_turning()
    {
        checks.push(winders_at_least(&winders, minimum));
    }
    if config.forbid_open_risers {
        let closures = flight.riser_closures();
        let check = closed(&closures);
        checks.push(match (check, super::further_riser(flight)) {
            (Check::Undecided(message), Some(why)) => Check::Undecided(message.replace(
                " is closed is not measured",
                &format!(
                    " or riser {} ({why}) is closed is not measured",
                    closures.len() + 1
                ),
            )),
            (check, why) => with_further(
                check,
                why.map(|why| {
                    format!(
                        "whether riser {} ({why}) is closed is not measured",
                        closures.len() + 1
                    )
                }),
                "",
            ),
        });
    }
    checks
}

/// Every winder's angle against a minimum: a straight tread (an angle surely
/// zero) is no winder and is skipped; an angle that may be zero or a
/// winder's too small one, or one not measured, is undecided.
fn winders_at_least(angles: &[Option<(MeasuredInterval, f64)>], minimum: f64) -> Check {
    let total = angles.len();
    let mut failing = Vec::new();
    let mut worst = None;
    let mut undecided = Vec::new();
    for (index, angle) in angles.iter().enumerate() {
        let named = |angle: MeasuredInterval| {
            let (lower, upper) = (degrees(angle.lower()), degrees(angle.upper()));
            let measured = if lower == upper {
                lower
            } else {
                format!("between {lower} and {upper}")
            };
            format!("winder angle {} of {total} is {measured}", index + 1)
        };
        let Some((angle, rounding)) = angle else {
            undecided.push(format!(
                "winder angle {} of {total} not measured",
                index + 1
            ));
            continue;
        };
        let verdict = judge_carried(angle.lower(), angle.upper(), Some(minimum - rounding), None);
        // A nosing turned by no more is turned by rounding alone.
        if angle.upper() <= *rounding || matches!(verdict, Verdict::Pass) {
            continue;
        }
        if angle.lower() > *rounding && matches!(verdict, Verdict::Fail(_)) {
            failing.push(named(*angle));
            worst = worse(
                worst,
                Some(Deviation::below(minimum, angle.lower(), angle.upper())),
            );
        } else {
            undecided.push(format!(
                "{}, which may be a straight tread or straddles at least {}",
                named(*angle),
                degrees(minimum)
            ));
        }
    }
    if !failing.is_empty() {
        Check::failed(
            format!(
                "{}; at least {} required for a winder",
                failing.join(", "),
                degrees(minimum)
            ),
            worst,
        )
    } else if !undecided.is_empty() {
        Check::Undecided(undecided.join("; "))
    } else {
        Check::Pass
    }
}

/// One row of `slope_limits`, in canonical units.
struct SlopeLimit {
    slope: f64,
    length: Option<f64>,
    rise: Option<f64>,
}

impl SlopeLimit {
    fn read(row: Row<'_>) -> Result<Self, Unavailable> {
        let slope = row
            .number("maximum_slope")?
            .ok_or_else(|| invalid("a `slope_limits` row needs `maximum_slope`"))?;
        if slope < 0.0 {
            return Err(invalid("`maximum_slope` is negative"));
        }
        let cell = |column: &str| -> Result<Option<f64>, Unavailable> {
            match row.quantity(column)? {
                None => Ok(None),
                Some((value, unit)) => match si_quantity(value, unit)? {
                    (value, QuantityDimension::Length) if value >= 0.0 => Ok(Some(value)),
                    _ => Err(invalid(format!("`{column}` is not a non-negative length"))),
                },
            }
        };
        Ok(Self {
            slope,
            length: cell("maximum_length")?,
            rise: cell("maximum_rise")?,
        })
    }

    fn describe(&self) -> String {
        let mut words = format!("slope at most {}", ratio(self.slope));
        if let Some(length) = self.length {
            let _ = write!(words, " over at most {}", metres(length));
        }
        if let Some(rise) = self.rise {
            let _ = write!(words, " rising at most {}", metres(rise));
        }
        words
    }
}

struct RampConfig<'a> {
    limits: Vec<SlopeLimit>,
    slope_tolerance: Option<f64>,
    headroom: Option<HeadroomCheck<'a>>,
    walking: WalkingConfig<'a>,
    obstruction: Option<obstruction::ObstructionCheck<'a>>,
}

impl<'a> RampConfig<'a> {
    fn parse(rule: &'a CompiledRule) -> Result<Self, Unavailable> {
        let parameters = Parameters(rule);
        let limits = parameters
            .table("slope_limits")?
            .unwrap_or_default()
            .into_iter()
            .map(SlopeLimit::read)
            .collect::<Result<Vec<_>, _>>()?;
        let slope_tolerance = parameters.number("slope_tolerance")?;
        if slope_tolerance.is_some_and(|tolerance| tolerance < 0.0) {
            return Err(invalid("`slope_tolerance` is negative"));
        }
        let headroom = headroom_check(&parameters)?;
        let walking = WalkingConfig::parse(&parameters, true)?;
        let obstruction = obstruction::parse(&parameters, walking.handrail.as_ref())?;
        if limits.is_empty()
            && slope_tolerance.is_none()
            && headroom.is_none()
            && !walking.declared()
        {
            return Err(invalid("declare at least one ramp check"));
        }
        Ok(Self {
            limits,
            slope_tolerance,
            headroom,
            walking,
            obstruction,
        })
    }
}

impl RuleCapability for RampGeometryReference {
    fn id(&self) -> &'static str {
        "axioval:capability.ramp-geometry"
    }

    fn grades_deviation(&self) -> bool {
        true
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        super::ramp_parameters()
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        let config = match RampConfig::parse(rule) {
            Ok(config) => config,
            Err((reason, message)) => {
                return CapabilityEvaluation::not_evaluated(
                    reason,
                    format!("ramp-geometry: {message}"),
                );
            }
        };
        let Some(stairs) = context.services.get::<WalkingSurfaceServiceHandle>() else {
            return CapabilityEvaluation::not_evaluated(
                NotEvaluatedReason::MissingService,
                "walking-surface service is not registered",
            );
        };
        let (selected, mut evaluation) = select_objects(context, &rule.selector);
        let selections = Selections::select(context, config.headroom.as_ref(), &config.walking);
        let free = context.services.get::<FreeSpaceServiceHandle>();
        let proximity = context.services.get::<ProximityServiceHandle>();
        let surfaces = config
            .obstruction
            .as_ref()
            .map(|check| self::selected(context, check.surfaces, "accessible surface selection"));
        for object in selected {
            let checks = defined_for(context, object, "run_count").and_then(|()| {
                ramp(
                    (stairs, free, proximity),
                    &config,
                    (&selections, surfaces.as_ref()),
                    object,
                )
            });
            match checks {
                Ok(checks) => report(&mut evaluation, rule, &object.id, checks),
                Err((reason, message)) => {
                    evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                }
            }
        }
        evaluation
    }
}

/// The services a ramp's checks ask: walking surfaces, free space and
/// proximity.
type Services<'s> = (
    &'s WalkingSurfaceServiceHandle,
    Option<&'s FreeSpaceServiceHandle>,
    Option<&'s ProximityServiceHandle>,
);

fn ramp(
    (stairs, free, proximity): Services<'_>,
    config: &RampConfig<'_>,
    (selections, surfaces): (&Selections, Option<&Selected>),
    object: &Object,
) -> Result<Checks, Unavailable> {
    let measured = stairs
        .measure_sloped_runs(&object.id)
        .map_err(|error| service_error(&error))?;
    let evidence = measured.evidence().clone();
    let runs = measured.runs();
    let mut checks: Checks = Vec::new();
    if !config.limits.is_empty() {
        for (index, run) in runs.iter().enumerate() {
            let check = slope_limits(&config.limits, run, index, runs.len());
            checks.push((check, vec![evidence.clone()], vec![]));
        }
    }
    if let Some(tolerance) = config.slope_tolerance {
        let slopes: Vec<MeasuredInterval> = runs.iter().map(|run| judged_slope(run).0).collect();
        let slack = runs
            .iter()
            .map(|run| judged_slope(run).1)
            .fold(0.0_f64, f64::max);
        let measure: Measure = (ratio, judge_carried);
        let check = uniform("run slope", &slopes, tolerance, 2.0 * slack, measure);
        checks.push((check, vec![evidence.clone()], vec![]));
    }
    if let (Some(check), Some(obstacles)) = (&config.headroom, &selections.headroom) {
        let (check, mut cited, related) = headroom(stairs, check, obstacles, &object.id);
        cited.insert(0, evidence.clone());
        checks.push((check, cited, related));
    }
    if config.walking.width != (None, None) {
        let widths: Option<Vec<MeasuredInterval>> = runs.iter().map(SlopedRun::width).collect();
        let check = match widths {
            Some(widths) => {
                let scale = runs.iter().map(run_scale).fold(0.0_f64, f64::max);
                every("run width", &widths, config.walking.width, slack(scale))
            }
            None => Check::Undecided(
                "a run's width is not measured: it fills no rectangle along its slope".into(),
            ),
        };
        checks.push((check, vec![evidence.clone()], vec![]));
    }
    if let (Some(check), Some(candidates)) = (&config.walking.landing, &selections.landings)
        && check.measured()
    {
        let total = runs.len();
        for (index, run) in runs.iter().enumerate() {
            for (end, place) in [
                (WalkingEnd::RunBottom(index), "bottom"),
                (WalkingEnd::RunTop(index), "top"),
            ] {
                let label = format!("the {place} of run {} of {total}", index + 1);
                let at = End {
                    object: &object.id,
                    which: end,
                    label: &label,
                    width: run.width(),
                    noun: "run",
                    outermost: (index == 0 && place == "bottom")
                        || (index + 1 == total && place == "top"),
                };
                let (mut found, measured) = landing(stairs, check, candidates, &at);
                if let Some(measured) = &measured {
                    let elevation = if place == "top" {
                        run.top()
                    } else {
                        run.bottom()
                    };
                    let door = LandingDoors {
                        free,
                        walking: &config.walking,
                        selections,
                    };
                    found.extend(door.check(measured, elevation, &label));
                }
                for (check, mut cited, related) in found {
                    cited.insert(0, evidence.clone());
                    checks.push((check, cited, related));
                }
            }
        }
    }
    if let (Some(check), Some(spaces)) = (&config.walking.below, &selections.below) {
        let (check, mut cited, related) = below(stairs, check, spaces, &object.id, "ramp");
        cited.insert(0, evidence.clone());
        checks.push((check, cited, related));
    }
    for (check, mut cited, related) in rails_and_ends(
        (stairs, free, proximity),
        config,
        (selections, surfaces),
        object,
        runs,
    ) {
        cited.insert(0, evidence.clone());
        checks.push((check, cited, related));
    }
    Ok(checks)
}

/// The landing-door checks of one rule, asked at each measured landing.
struct LandingDoors<'s, 'a> {
    free: Option<&'s FreeSpaceServiceHandle>,
    walking: &'s WalkingConfig<'a>,
    selections: &'s Selections,
}

impl LandingDoors<'_, '_> {
    /// No selected door standing on the landing `measured` at `elevation`,
    /// and with `landing_door_swing` none swinging over it; nothing when
    /// the rule declares no landing doors.
    fn check(
        &self,
        measured: &LandingEvidence,
        elevation: ElevationInterval,
        label: &str,
    ) -> Checks {
        let (Some(doors), Some(selected)) = (&self.walking.doors, &self.selections.doors) else {
            return Vec::new();
        };
        let mut checks = vec![ramp_ends::doors(
            self.free, doors, selected, measured, elevation, label,
        )];
        if doors.swing {
            checks.push(match (selected, &self.selections.swings) {
                (Ok((_, undecided)), Some(swings)) => ramp_ends::door_swings_over(
                    doors, swings, *undecided, measured, elevation, label,
                ),
                (Err((_, message)), _) => (Check::Undecided(message.clone()), vec![], vec![]),
                (Ok(_), None) => unreachable!("swings are read with the selection"),
            });
        }
        checks
    }
}

/// The handrails along each run of a ramp and the free space at its ends.
fn rails_and_ends(
    (stairs, free, proximity): Services<'_>,
    config: &RampConfig<'_>,
    (selections, surfaces): (&Selections, Option<&Selected>),
    object: &Object,
    runs: &[SlopedRun],
) -> Checks {
    let mut checks: Checks = Vec::new();
    if let (Some(check), Some(rails)) = (&config.walking.handrail, &selections.rails) {
        let total = runs.len();
        for (index, run) in runs.iter().enumerate() {
            let label = format!("run {} of {total}", index + 1);
            let along = handrails::Along {
                object: &object.id,
                stretch: WalkingStretch::Run(index),
                label: &label,
                width: run.width(),
                risers: None,
            };
            checks.extend(handrails::handrails(stairs, check, rails, &along));
        }
        if let Some(gap) = check.ramp_continuity {
            checks.extend(continuity::across_runs(
                (stairs, proximity),
                check,
                rails,
                &object.id,
                (runs, gap),
            ));
        }
    }
    if let (Some(check), Some(obstacles)) = (&config.walking.clear, &selections.clear) {
        match obstacles {
            Ok((candidates, undecided)) => {
                let total = runs.len();
                let widths: Vec<clear_width::Width> = (0..total)
                    .map(|index| {
                        clear_width::stretch_width(
                            stairs,
                            check,
                            candidates,
                            (&object.id, WalkingStretch::Run(index)),
                            &format!("run {} of {total}", index + 1),
                        )
                    })
                    .collect();
                checks.extend(clear_width::judge_each(check, &widths, *undecided));
            }
            Err((_, message)) => checks.push((Check::Undecided(message.clone()), vec![], vec![])),
        }
    }
    if let (Some(check), Some(obstacles)) = (&config.walking.end_space, &selections.ends) {
        let ends = [(runs.first(), false), (runs.last(), true)];
        for (run, top) in ends {
            let Some(run) = run else { continue };
            checks.push(ramp_ends::end_space(
                free, check, obstacles, &object.id, run, top,
            ));
        }
    }
    if let (Some(check), Some(rails), Some(surfaces)) =
        (&config.walking.handrail, &selections.rails, surfaces)
    {
        checks.extend(obstruction::obstruction(
            (stairs, proximity),
            check,
            (rails, surfaces),
            &object.id,
            runs,
        ));
    }
    checks
}

/// How far a run violating `limit` misses it: the worst of its failing
/// quantities, each relative to its bound.
fn missed(limit: &SlopeLimit, run: &SlopedRun) -> Option<Deviation> {
    let (slope, length, rise) = (judged_slope(run).0, run.length(), run.rise());
    let over = |value: MeasuredInterval, maximum: Option<f64>| {
        deviation(value.lower(), value.upper(), None, maximum)
    };
    worse(
        over(slope, Some(limit.slope)),
        worse(over(length, limit.length), over(rise, limit.rise)),
    )
}

/// Whether one row holds for a run: `Some(true)` holds, `Some(false)`
/// violated, `None` undecided.
///
/// The slope is the run's (`SlopedRun::slope`, rise over length between
/// landings), the one the row's length and rise bound with it; the
/// face-normal `slope` of `axioval:measured` is a different reading, of any
/// face's pieces (the book's "Which slope a value reads").
fn holds(limit: &SlopeLimit, run: &SlopedRun) -> Option<bool> {
    let slack = slack(run_scale(run));
    let (slope, rounding) = judged_slope(run);
    let mut verdicts = vec![judge_carried(
        slope.lower(),
        slope.upper(),
        None,
        Some(limit.slope + rounding),
    )];
    if let Some(maximum) = limit.length {
        let length = run.length();
        verdicts.push(judge(
            length.lower(),
            length.upper(),
            None,
            Some(maximum + slack),
        ));
    }
    if let Some(maximum) = limit.rise {
        let rise = run.rise();
        verdicts.push(judge(
            rise.lower(),
            rise.upper(),
            None,
            Some(maximum + slack),
        ));
    }
    if verdicts
        .iter()
        .any(|verdict| matches!(verdict, Verdict::Fail(_)))
    {
        Some(false)
    } else if verdicts
        .iter()
        .all(|verdict| matches!(verdict, Verdict::Pass))
    {
        Some(true)
    } else {
        None
    }
}

fn slope_limits(limits: &[SlopeLimit], run: &SlopedRun, index: usize, total: usize) -> Check {
    let (rise, length, slope) = (run.rise(), run.length(), judged_slope(run).0);
    let measured = format!(
        "run {} of {total} rises {} over {}, a slope of {}",
        index + 1,
        shown(rise.lower(), rise.upper()),
        shown(length.lower(), length.upper()),
        shown_ratio(slope),
    );
    let verdicts: Vec<Option<bool>> = limits.iter().map(|limit| holds(limit, run)).collect();
    if verdicts.contains(&Some(true)) {
        return Check::Pass;
    }
    let rows = limits
        .iter()
        .map(SlopeLimit::describe)
        .collect::<Vec<_>>()
        .join("; or ");
    if verdicts.iter().all(|verdict| *verdict == Some(false)) {
        // Any row would do, so the run misses by as little as the nearest
        // row; a row failing only within the rounding slack grades nothing.
        let nearest = limits
            .iter()
            .map(|limit| missed(limit, run))
            .try_fold(None, |nearest: Option<Deviation>, missed| {
                let missed = missed?;
                Some(Some(
                    nearest.map_or(missed, |nearest| nearest.least(missed)),
                ))
            })
            .flatten();
        Check::failed(format!("{measured}; required {rows}"), nearest)
    } else {
        Check::Undecided(format!(
            "{measured}, which straddles a slope limit ({rows})"
        ))
    }
}

// The whole-stair mode.

/// The whole-stair mode's declaration.
pub(super) struct StairMode<'a> {
    path: Traversal,
    flights: &'a Selector,
    maximum_total_rise: Option<f64>,
    /// The doors that break the handrail's continuity where they stand, and
    /// the height of the column over a landing they must reach into.
    break_doors: Option<(&'a Selector, f64)>,
}

impl StairMode<'_> {
    /// Whether the mode declares a check of its own.
    pub(super) fn declared(&self) -> bool {
        self.maximum_total_rise.is_some()
    }
}

/// The whole-stair mode the rule declares, `None` without `stair_path`.
/// `handrail` is the rule's handrail check, `landings` whether it declares
/// `landing_objects`.
pub(super) fn parse<'a>(
    parameters: &Parameters<'a>,
    handrail: Option<&HandrailCheck<'_>>,
    landings: bool,
) -> Result<Option<StairMode<'a>>, Unavailable> {
    let path = parameters.strings("stair_path")?;
    let flights = parameters.selector("stair_flights")?;
    let maximum_total_rise = length(parameters, "maximum_total_rise")?;
    let continuous = handrail.is_some_and(|handrail| handrail.continuous);
    let doors = parameters.selector("handrail_break_doors")?;
    let Some(path) = path else {
        if flights.is_some() || maximum_total_rise.is_some() || continuous || doors.is_some() {
            return Err(invalid(
                "`stair_flights`, `maximum_total_rise`, `handrail_continuous_across_landings` \
                 and `handrail_break_doors` need `stair_path`",
            ));
        }
        return Ok(None);
    };
    let flights = flights.ok_or_else(|| invalid("`stair_path` needs `stair_flights`"))?;
    let break_doors = match doors {
        None => None,
        Some(_) if !continuous => {
            return Err(invalid(
                "`handrail_break_doors` needs `handrail_continuous_across_landings`",
            ));
        }
        Some(_) if !landings => {
            return Err(invalid("`handrail_break_doors` needs `landing_objects`"));
        }
        Some(doors) => {
            let height = length(parameters, "landing_door_height")?
                .filter(|height| *height > 0.0)
                .ok_or_else(|| {
                    invalid("`handrail_break_doors` needs a positive `landing_door_height`")
                })?;
            Some((doors, height))
        }
    };
    Ok(Some(StairMode {
        path: Traversal::path(path)?,
        flights,
        maximum_total_rise,
        break_doors,
    }))
}

/// Checks every selected stair and, once each, the flights it reaches.
#[allow(clippy::too_many_lines)]
pub(super) fn evaluate(
    context: &RuleContext<'_>,
    rule: &CompiledRule,
    mode: &StairMode<'_>,
    flights: &Flights<'_, '_>,
    stairs: &[&Object],
    evaluation: &mut CapabilityEvaluation,
) {
    let population = Population::of(context, mode.flights);
    let everything: Vec<&Object> = context.project.objects().collect();
    let doors = mode
        .break_doors
        .map(|(doors, _)| selected(context, doors, "break door selection"));
    let mut measured: BTreeMap<ObjectId, Result<TreadFlight, Unavailable>> = BTreeMap::new();
    let mut reported = BTreeSet::new();
    let mut widths: BTreeMap<ObjectId, Vec<Width>> = BTreeMap::new();
    for stair in stairs {
        let (parts, cited) = match mode.path.related(context, &stair.id, &everything) {
            Ok(reached) => reached,
            Err((reason, message)) => {
                evaluation.push_object_not_evaluated(stair.id.clone(), reason, message);
                continue;
            }
        };
        let undecided: Vec<&ObjectId> = parts
            .iter()
            .filter(|part| population.undecided.contains(*part))
            .collect();
        let ids: Vec<&ObjectId> = parts
            .iter()
            .filter(|part| population.matched.contains(*part))
            .collect();
        for id in &ids {
            measured
                .entry((*id).clone())
                .or_insert_with(|| flights.measure(id));
        }
        let measured_ok: Vec<&TreadFlight> = ids
            .iter()
            .filter_map(|id| measured[*id].as_ref().ok())
            .collect();
        let mut between: BTreeMap<&ObjectId, Intermediate> = BTreeMap::new();
        for pair in ordered(&measured_ok).windows(2) {
            if meets(pair[0], pair[1]) {
                between.entry(pair[0].object()).or_default().top = true;
                between.entry(pair[1].object()).or_default().bottom = true;
            }
        }
        for id in &ids {
            if reported.insert((*id).clone()) {
                match &measured[*id] {
                    Ok(flight) => {
                        let ends = between.get(*id).copied().unwrap_or_default();
                        let (checks, measured) = flights.checks(flight, ends);
                        widths.insert((*id).clone(), measured);
                        report(evaluation, rule, id, checks);
                    }
                    Err((reason, message)) => evaluation.push_object_not_evaluated(
                        (*id).clone(),
                        reason.clone(),
                        message.clone(),
                    ),
                }
            }
        }
        // The whole is refused for what is no stair, its flights above are not:
        // by the value and by the member list the template reads.
        if defined_for(context, stair, "stair_continuity").is_err() {
            for value in ["stair_continuity", "stairs"] {
                if let Err((reason, message)) = defined_for(context, stair, value) {
                    evaluation.push_object_not_evaluated(stair.id.clone(), reason, message);
                }
            }
            continue;
        }
        let mut missing: Vec<String> = undecided
            .iter()
            .map(|part| format!("whether {part} is one of its flights is undecided"))
            .collect();
        let mut ok = Vec::new();
        for id in &ids {
            match &measured[*id] {
                Ok(flight) => ok.push(flight),
                Err((_, message)) => {
                    missing.push(format!("flight {id} is not measured: {message}"));
                }
            }
        }
        if ok.is_empty() && missing.is_empty() {
            missing.push(format!(
                "{} reaches no selected flight",
                mode.path.relationship
            ));
        }
        let stair_widths: Vec<Width> = ok
            .iter()
            .flat_map(|flight| widths.get(flight.object()).into_iter().flatten().cloned())
            .collect();
        let whole = Whole {
            context,
            mode,
            flights,
            ok: &ok,
            missing: &missing,
            doors: doors.as_ref(),
            widths: &stair_widths,
        };
        let mut checks = whole.checks();
        for (_, evidence, _) in &mut checks {
            evidence.extend(cited.iter().cloned());
            evidence.extend(ok.iter().map(|flight| flight.evidence().clone()));
        }
        // The total rise is as exact as each flight's.
        if mode.maximum_total_rise.is_some()
            && ok.iter().any(|flight| !flight.rise_is_exact())
            && let Some((_, evidence, _)) = checks.first_mut()
        {
            for cited in evidence {
                cited.exact = false;
            }
        }
        report(evaluation, rule, &stair.id, checks);
    }
}

/// One stair's flights and how the rule judges them together.
struct Whole<'w, 's, 'a> {
    context: &'w RuleContext<'w>,
    mode: &'w StairMode<'a>,
    flights: &'w Flights<'s, 'a>,
    /// The flights measured.
    ok: &'w [&'w TreadFlight],
    /// Why flights may be missing: undecided or unmeasured ones.
    missing: &'w [String],
    doors: Option<&'w Selected>,
    /// The clear widths of the measured flights and of the landings
    /// between them.
    widths: &'w [Width],
}

impl Whole<'_, '_, '_> {
    fn checks(&self) -> Checks {
        let mut checks = Vec::new();
        if let Some(maximum) = self.mode.maximum_total_rise {
            checks.push((self.total_rise(maximum), vec![], vec![]));
        }
        if let Some(check) = &self.flights.config.walking.handrail
            && check.continuous
        {
            checks.extend(self.continuity(check));
        }
        if let Some(check) = &self.flights.config.walking.clear
            && let Some(total) = check.total()
        {
            checks.push(match &self.flights.selections.clear {
                Some(Ok((_, undecided))) => clear_width::judge_total(
                    total,
                    self.widths,
                    *undecided,
                    ("the stair's flights and the landings between them", true),
                    self.missing,
                ),
                Some(Err((_, message))) => (Check::Undecided(message.clone()), vec![], vec![]),
                None => unreachable!("a clear-width check selects its obstacles"),
            });
        }
        checks
    }

    /// The stair's rise, from its lowest flight's base to its highest
    /// flight's top, against the maximum. A flight that may be missing can
    /// only raise it: too high stands, a pass does not.
    fn total_rise(&self, maximum: f64) -> Check {
        let Some(Rise {
            lower,
            upper,
            lowest,
            highest,
        }) = rise(self.ok.iter().copied())
        else {
            return Check::Undecided(format!(
                "the stair's rise is not measured: {}",
                self.missing.join("; ")
            ));
        };
        let scale = highest
            .upper_metres()
            .abs()
            .max(lowest.lower_metres().abs());
        let measured = format!(
            "the stair rises {} from its lowest flight's base to its highest flight's top",
            shown(lower, upper)
        );
        let allowed = format!("at most {} allowed", metres(maximum));
        match judge(lower, upper, None, Some(maximum + slack(scale))) {
            Verdict::Fail(_) => Check::failed(
                format!("{measured}; {allowed}"),
                Some(Deviation::above(maximum, lower, upper)),
            ),
            Verdict::Pass if self.missing.is_empty() => Check::Pass,
            Verdict::Pass => {
                Check::Undecided(format!("{measured}, but {}", self.missing.join("; ")))
            }
            Verdict::Undecided(_) => {
                let open: Vec<String> = self
                    .ok
                    .iter()
                    .filter_map(|flight| {
                        let why = flight.open_end()?;
                        Some(format!(
                            "whether a further riser follows {} is not known: {why}",
                            flight.object()
                        ))
                    })
                    .collect();
                let more = if open.is_empty() {
                    String::new()
                } else {
                    format!(": {}", open.join("; "))
                };
                Check::Undecided(format!("{measured}, which straddles {allowed}{more}"))
            }
        }
    }

    /// The handrail along each side across every landing between
    /// consecutive flights.
    fn continuity(&self, check: &HandrailCheck<'_>) -> Checks {
        Across {
            context: self.context,
            stairs: self.flights.stairs,
            free: self.flights.free,
            rails: self.flights.selections.rails.as_ref(),
            landings: self.flights.selections.landings.as_ref(),
            doors: self.doors,
            break_height: self.mode.break_doors.map(|(_, height)| height),
        }
        .continuity(check, self.ok, self.missing)
    }
}
