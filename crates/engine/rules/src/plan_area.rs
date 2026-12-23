//! Judgements over plan-projected areas: area ranges, and the area readers
//! `area-ratio` and `plan-coverage` share.

use axioval_engine::comparison::{Order, Tolerance, numbers};
use axioval_engine::expression::Unit;
use axioval_engine::template::Template;
use axioval_engine::{
    BodyVolume, CapabilityEvaluation, CompiledRule, Deviation, FacadeArea, FacadeAreaError,
    FacadeAreaServiceHandle, NotEvaluatedReason, ParameterDescriptor, PlanArea, PlanAreaError,
    PlanAreaServiceHandle, ProximityServiceHandle, RuleCapability, RuleContext,
};
use axioval_ir::{Evidence, Object, ObjectId, PropertyValue, QuantityDimension};
#[cfg(feature = "parity-reference")]
use axioval_ir::{ReportColumn, ReportTable, RuleId};

mod measured;
#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod template;

pub(crate) use measured::AreaMeasures;

use crate::counts::{Population, tally};
#[cfg(feature = "parity-reference")]
use crate::support::Parameters;
use crate::support::{PropertyRef, Unavailable, display, invalid, resolve};

pub(crate) fn service<'a>(
    context: &RuleContext<'a>,
) -> Result<&'a PlanAreaServiceHandle, Unavailable> {
    context.services.get::<PlanAreaServiceHandle>().ok_or((
        NotEvaluatedReason::MissingService,
        "plan-area service is not registered".into(),
    ))
}

#[allow(clippy::needless_pass_by_value)]
pub(crate) fn unavailable(error: PlanAreaError) -> Unavailable {
    let reason = match error {
        PlanAreaError::Unavailable(_) | PlanAreaError::UnknownObject(_) => {
            NotEvaluatedReason::BackendUnavailable
        }
        PlanAreaError::InvalidMeasurement | PlanAreaError::InexactEvidence => {
            NotEvaluatedReason::InvalidEvidence
        }
    };
    (reason, error.to_string())
}

fn facade_service<'a>(
    context: &RuleContext<'a>,
) -> Result<&'a FacadeAreaServiceHandle, Unavailable> {
    context.services.get::<FacadeAreaServiceHandle>().ok_or((
        NotEvaluatedReason::MissingService,
        "facade-area service is not registered".into(),
    ))
}

#[allow(clippy::needless_pass_by_value)]
fn facade_unavailable(error: FacadeAreaError) -> Unavailable {
    let reason = match error {
        FacadeAreaError::Unavailable(_) | FacadeAreaError::UnknownObject(_) => {
            NotEvaluatedReason::BackendUnavailable
        }
        FacadeAreaError::InvalidMeasurement | FacadeAreaError::InexactEvidence => {
            NotEvaluatedReason::InvalidEvidence
        }
    };
    (reason, error.to_string())
}

/// Which area of an object is measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Measure {
    /// The plan footprint, from the plan-area service.
    Footprint,
    /// The outward-facing surface, from the facade-area service.
    Facade,
}

impl Measure {
    /// The `measure` parameter: `footprint` (the default) or `facade`.
    #[cfg(feature = "parity-reference")]
    fn parse(parameters: &Parameters<'_>) -> Result<Self, Unavailable> {
        Ok(Self::named(parameters, "measure")?.unwrap_or(Self::Footprint))
    }

    /// A measure parameter named `name`, if declared.
    #[cfg(feature = "parity-reference")]
    fn named(parameters: &Parameters<'_>, name: &str) -> Result<Option<Self>, Unavailable> {
        match parameters.string(name)? {
            None => Ok(None),
            Some("footprint") => Ok(Some(Self::Footprint)),
            Some("facade") => Ok(Some(Self::Facade)),
            Some(other) => Err(invalid(format!(
                "{name} `{other}` is unsupported; use `footprint` or `facade`"
            ))),
        }
    }

    /// The numerator's and the denominator's measures: `measure` for both,
    /// or `numerator_measure` and `denominator_measure` each (defaulting to
    /// the footprint), never `measure` beside them.
    #[cfg(feature = "parity-reference")]
    pub(crate) fn sides(parameters: &Parameters<'_>) -> Result<(Self, Self), Unavailable> {
        let both = Self::named(parameters, "measure")?;
        let top = Self::named(parameters, "numerator_measure")?;
        let bottom = Self::named(parameters, "denominator_measure")?;
        if both.is_some() && (top.is_some() || bottom.is_some()) {
            return Err(invalid(
                "`measure` applies to both sides; declare it or `numerator_measure` and \
                 `denominator_measure`, not both",
            ));
        }
        let both = both.unwrap_or(Self::Footprint);
        Ok((top.unwrap_or(both), bottom.unwrap_or(both)))
    }

    #[cfg(feature = "parity-reference")]
    pub(crate) fn noun(self) -> &'static str {
        match self {
            Self::Footprint => "plan area",
            Self::Facade => "facade area",
        }
    }

    /// The report-table column holding an area of this measure.
    #[cfg(feature = "parity-reference")]
    fn column(self) -> &'static str {
        match self {
            Self::Footprint => "plan_area",
            Self::Facade => "facade_area",
        }
    }
}

/// A report table with valid, fixed columns.
#[cfg(feature = "parity-reference")]
pub(crate) fn table(rule: &RuleId, name: &str, columns: Vec<ReportColumn>) -> ReportTable {
    ReportTable::new(rule.clone(), name, columns).expect("fixed table columns are valid")
}

#[cfg(feature = "parity-reference")]
pub(crate) fn area_column(id: &str) -> ReportColumn {
    ReportColumn::quantity(id, QuantityDimension::Area)
}

/// A sum of areas as an interval, with every measurement's evidence.
#[derive(Default)]
pub(crate) struct Sum {
    pub(crate) lower: f64,
    pub(crate) upper: f64,
    /// How far the rounding of the areas measured may move the sum: that of
    /// each together, none of one a source states.
    pub(crate) rounding: f64,
    pub(crate) evidence: Vec<Evidence>,
}

/// How far the rounding of an area measured as `upper` at most may move it.
fn area_rounding(upper: f64) -> f64 {
    let unit = Unit::of(Some(QuantityDimension::Area)).of_measured();
    Tolerance::measured(&unit).rounding_of(upper)
}

impl Sum {
    pub(crate) fn add(&mut self, area: &PlanArea) {
        self.lower += area.lower_square_metres();
        self.upper += area.upper_square_metres();
        self.rounding += area_rounding(area.upper_square_metres());
        self.evidence.push(area.evidence().clone());
    }

    /// Where the sum stands against its bounds, within its rounding.
    #[cfg(feature = "parity-reference")]
    pub(crate) fn judge(&self, minimum: Option<f64>, maximum: Option<f64>) -> Verdict {
        let within = axioval_engine::rounding::within(self.rounding);
        judge_measured(self.lower, self.upper, minimum, maximum, &within)
    }

    fn facades(context: &RuleContext<'_>, objects: &[ObjectId]) -> Result<Self, Unavailable> {
        let service = facade_service(context)?;
        let mut sum = Self::default();
        for object in objects {
            let area = service
                .measure_facade_area(object)
                .map_err(facade_unavailable)?;
            sum.lower += area.lower_square_metres();
            sum.upper += area.upper_square_metres();
            sum.rounding += area_rounding(area.upper_square_metres());
            sum.evidence.push(area.evidence().clone());
        }
        Ok(sum)
    }

    fn footprints(
        service: &PlanAreaServiceHandle,
        objects: &[ObjectId],
    ) -> Result<Self, Unavailable> {
        let mut sum = Self::default();
        for object in objects {
            sum.add(&service.measure_footprint(object).map_err(unavailable)?);
        }
        Ok(sum)
    }

    /// The summed areas of `objects`: stated by `property` when declared,
    /// otherwise measured as plan footprints.
    pub(crate) fn areas(
        context: &RuleContext<'_>,
        property: Option<PropertyRef<'_>>,
        objects: &[ObjectId],
    ) -> Result<Self, Unavailable> {
        Self::measured(context, property, Measure::Footprint, objects)
    }

    /// The summed areas of `objects`: stated by `property` when declared,
    /// otherwise measured as `measure` says.
    pub(crate) fn measured(
        context: &RuleContext<'_>,
        property: Option<PropertyRef<'_>>,
        measure: Measure,
        objects: &[ObjectId],
    ) -> Result<Self, Unavailable> {
        let Some(property) = property else {
            return match measure {
                Measure::Footprint => Self::footprints(service(context)?, objects),
                Measure::Facade => Self::facades(context, objects),
            };
        };
        let mut sum = Self::default();
        for id in objects {
            let object = crate::selection::object_by_id(context, id)
                .ok_or_else(|| invalid(message!("{id} is not in the project", id)))?;
            let resolved = resolve(context, object, property)?;
            let Some(PropertyValue::Quantity {
                value,
                dimension: QuantityDimension::Area,
            }) = resolved.value()
            else {
                return Err((
                    NotEvaluatedReason::IncompleteEvidence,
                    message!(
                        "{id} states no area {property} ({resolved})",
                        id,
                        property,
                        resolved = display(resolved.value())
                    ),
                ));
            };
            sum.lower += value;
            sum.upper += value;
            if axioval_engine::expression::from_geometry(property.set, property.name) {
                sum.rounding += resolved.rounding().unwrap_or_else(|| area_rounding(*value));
            }
            sum.evidence.extend(resolved.evidence());
        }
        Ok(sum)
    }
}

/// A ratio interval as a reviewer reads it.
pub(crate) fn shown(lower: f64, upper: f64) -> String {
    let round = |value: f64| (value * 1e4).round() / 1e4;
    axioval_ir::wording::interval(round(lower), round(upper), None)
}

/// How far an interval failing [`judge`] misses the bound it fails,
/// relative to that bound; `None` when it fails neither.
pub(crate) fn deviation(
    lower: f64,
    upper: f64,
    minimum: Option<f64>,
    maximum: Option<f64>,
) -> Option<Deviation> {
    if let Some(minimum) = minimum
        && upper < minimum
    {
        return Some(Deviation::below(minimum, lower, upper));
    }
    if let Some(maximum) = maximum
        && lower > maximum
    {
        return Some(Deviation::above(maximum, lower, upper));
    }
    None
}

/// Where a measured interval stands against its bounds.
pub(crate) enum Verdict {
    Pass,
    Fail(String),
    Undecided(String),
}

/// [`judge_measured`] for a measured length.
pub(crate) fn judge_length(
    lower: f64,
    upper: f64,
    minimum: Option<f64>,
    maximum: Option<f64>,
) -> Verdict {
    judge_measured(lower, upper, minimum, maximum, &length_rounding())
}

/// [`judge_measured`] for a measured area.
#[cfg(feature = "parity-reference")]
pub(crate) fn judge_area(
    lower: f64,
    upper: f64,
    minimum: Option<f64>,
    maximum: Option<f64>,
) -> Verdict {
    let area = Unit::of(Some(QuantityDimension::Area)).of_measured();
    judge_measured(lower, upper, minimum, maximum, &Tolerance::measured(&area))
}

/// Whether a measured length is longer than another by more than its
/// rounding.
#[cfg(feature = "parity-reference")]
pub(crate) fn longer(length: f64, than: f64) -> bool {
    more(length, than, Some(QuantityDimension::Length))
}

/// Whether a measured value of `dimension` is more than another by more
/// than its rounding.
#[cfg(feature = "parity-reference")]
pub(crate) fn more(value: f64, than: f64, dimension: Option<QuantityDimension>) -> bool {
    let rounding = Tolerance::measured(&Unit::of(dimension).of_measured());
    let (value, than) = ((value, value), (than, than));
    numbers(Order::Greater, value, than, &rounding) == Ok(true)
}

/// The rounding of a measured length.
pub(crate) fn length_rounding() -> Tolerance {
    Tolerance::measured(&Unit::of(Some(QuantityDimension::Length)).of_measured())
}

/// Where a value measured from geometry stands against its inclusive
/// bounds; no verdict rests on its rounding ([`Tolerance::measured`]).
pub(crate) fn judge_measured(
    lower: f64,
    upper: f64,
    minimum: Option<f64>,
    maximum: Option<f64>,
    tolerance: &Tolerance,
) -> Verdict {
    judge_bounds(
        lower,
        upper,
        minimum.map(Bound::inclusive),
        maximum.map(Bound::inclusive),
        tolerance,
    )
}

/// A bound, and whether it excludes its own value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bound {
    pub(crate) value: f64,
    pub(crate) exclusive: bool,
}

impl Bound {
    pub(crate) fn inclusive(value: f64) -> Self {
        Self {
            value,
            exclusive: false,
        }
    }
}

/// Where an interval stands against bounds that may exclude their value: a
/// verdict needs the whole interval on one side, and an exclusive bound
/// fails the value it names. Each bound is the one comparison every rule
/// decides with (`axioval_engine::comparison::numbers`, exact but for the
/// `tolerance` a measured value carries): the end
/// nearest to passing fails the bound or the interval does not, and the
/// other end decides whether it passes or straddles. A value that is no
/// number leaves the interval undecided.
pub(crate) fn judge_bounds(
    lower: f64,
    upper: f64,
    minimum: Option<Bound>,
    maximum: Option<Bound>,
    tolerance: &Tolerance,
) -> Verdict {
    // The bound is worded only for a verdict that names it.
    let bounds = [
        minimum.map(|Bound { value, exclusive }| {
            let (order, words) = if exclusive {
                (Order::Greater, "more than")
            } else {
                (Order::GreaterOrEqual, "at least")
            };
            (order, value, words, upper, lower)
        }),
        maximum.map(|Bound { value, exclusive }| {
            let (order, words) = if exclusive {
                (Order::Less, "less than")
            } else {
                (Order::LessOrEqual, "at most")
            };
            (order, value, words, lower, upper)
        }),
    ];
    let holds = |order, end: f64, value: f64| numbers(order, (end, end), (value, value), tolerance);
    for (order, value, words, nearest, farthest) in bounds.into_iter().flatten() {
        match (holds(order, nearest, value), holds(order, farthest, value)) {
            (Ok(false), _) => return Verdict::Fail(message!("{words} {value}", words, value)),
            (Ok(true), Ok(true)) => {}
            _ => return Verdict::Undecided(message!("{words} {value}", words, value)),
        }
    }
    Verdict::Pass
}

/// Requires measured plan areas to lie within a range, in square metres.
///
/// Without `member_selector`, each selected object's own footprint must lie
/// within `minimum` and `maximum`, inclusive; at least one is required: a
/// space of at least 8 m², a fire compartment of at most 400 m².
///
/// With `member_selector`, each selected object is an anchor, and the summed
/// footprints of the members it reaches (through the declared relationship,
/// or everywhere in its source, as in `related-count`) must lie within the
/// range: the space area of each storey. Footprints are summed, so
/// overlapping members count twice; select members that do not overlap.
///
/// Areas are intervals. A verdict needs the whole interval on one side of a
/// bound; one straddling it is not evaluated. An object with no plan
/// footprint (no body) is not evaluated, and so is an anchor with such a
/// member. An anchor with members whose selection is undecided is judged
/// only when they cannot change the verdict: they can only add area, so a
/// sum already above the maximum stands.
///
/// `measure: facade` bounds the outward-facing surface instead, through the
/// facade-area service: the facade area of each storey, summed over the
/// external walls it contains. A facade area may be zero; a footprint may
/// not, since an empty one means the object has no body.
///
/// Every run reports the table `areas`, one row per subject whose area was
/// measured, passing or not, in the column `plan_area` or, with `measure:
/// facade`, `facade_area`. A subject with undecided members has no row: its
/// area is known only from below.
///
/// It runs as a template ([`axioval_engine::template`]): the measured
/// `plan_area` of the object, or summed by an aggregate over the anchor's
/// members, judged by the generic range judge and graded.
pub struct PlanAreaRange;

static TEMPLATE: std::sync::LazyLock<Template> = std::sync::LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

impl RuleCapability for PlanAreaRange {
    /// The footprints of its subjects and their members, through the
    /// plan-area service (#448). A facade area depends on every body against
    /// it, so a rule measuring one may ask anything.
    fn geometry_reach(&self, rule: &axioval_engine::CompiledRule) -> axioval_engine::GeometryReach {
        if crate::reach::chooses(
            rule,
            &["measure", "numerator_measure", "denominator_measure"],
            "facade",
        ) {
            return axioval_engine::GeometryReach::Unbounded;
        }
        crate::reach::selected(
            rule,
            &["member_selector"],
            crate::reach::of![PlanAreaServiceHandle],
        )
    }

    fn id(&self) -> &'static str {
        template::ID
    }

    fn grades_deviation(&self) -> bool {
        TEMPLATE.grades
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        TEMPLATE.parameters.clone()
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        crate::templates::run((&TEMPLATE, &PLANS), context, rule)
    }

    fn template(&self) -> Option<&Template> {
        Some(&TEMPLATE)
    }
}

/// The area of one object: a footprint that is not empty, or its facade.
fn own_area(
    context: &RuleContext<'_>,
    measure: Measure,
    object: &ObjectId,
) -> Result<Sum, Unavailable> {
    match measure {
        Measure::Footprint => {
            let mut sum = Sum::default();
            sum.add(&footprint(context, object)?);
            Ok(sum)
        }
        Measure::Facade => Sum::facades(context, std::slice::from_ref(object)),
    }
}

/// A footprint that is not empty: an empty one means the object has no body.
pub(crate) fn footprint(
    context: &RuleContext<'_>,
    object: &ObjectId,
) -> Result<PlanArea, Unavailable> {
    let area = service(context)?
        .measure_footprint(object)
        .map_err(unavailable)?;
    if area.upper_square_metres() <= 0.0 {
        return Err((
            NotEvaluatedReason::IncompleteEvidence,
            message!("{object} has no plan footprint (no body)", object),
        ));
    }
    Ok(area)
}

/// The certified volume an object's closed body encloses.
pub(crate) fn body_volume(
    context: &RuleContext<'_>,
    object: &ObjectId,
) -> Result<BodyVolume, Unavailable> {
    let service = context.services.get::<ProximityServiceHandle>().ok_or((
        NotEvaluatedReason::MissingService,
        "proximity service is not registered".into(),
    ))?;
    service.measure_body_volume(object).map_err(|error| {
        (
            crate::pairs::reason(&error),
            message!(
                "the volume of {object} is unavailable: {error}",
                object,
                error
            ),
        )
    })
}

/// The area of an object's largest plane face.
pub(crate) fn face_area(
    context: &RuleContext<'_>,
    object: &ObjectId,
) -> Result<FacadeArea, Unavailable> {
    facade_service(context)?
        .measure_face_area(object)
        .map_err(facade_unavailable)
}

/// A summed area, with the members summed and the number left undecided
/// when members were summed.
pub(crate) type Measured = (Sum, Option<(Vec<ObjectId>, usize)>);

/// The summed areas of the members `anchor` reaches, with the decided
/// members and the number of undecided ones.
pub(crate) fn member_areas(
    context: &RuleContext<'_>,
    traversal: Option<&crate::support::Traversal>,
    anchor: &Object,
    population: &Population,
    measure: Measure,
) -> Result<Measured, Unavailable> {
    let reached = tally(context, traversal, anchor, population)?;
    let mut sum = Sum::default();
    for member in &reached.decided {
        let area = own_area(context, measure, member)?;
        sum.lower += area.lower;
        sum.upper += area.upper;
        sum.rounding += area.rounding;
        sum.evidence.extend(area.evidence);
    }
    sum.evidence.extend(reached.evidence);
    Ok((sum, Some((reached.decided, reached.undecided))))
}

#[cfg(test)]
mod tests {
    use super::{Bound, Verdict, judge_bounds};

    /// The range judge before it decided through the shared comparison.
    fn replaced(lower: f64, upper: f64, minimum: Option<Bound>, maximum: Option<Bound>) -> Verdict {
        if let Some(Bound { value, exclusive }) = minimum {
            let text = if exclusive {
                format!("more than {value}")
            } else {
                format!("at least {value}")
            };
            let below = |measured: f64| measured < value || (exclusive && measured <= value);
            if below(upper) {
                return Verdict::Fail(text);
            }
            if below(lower) {
                return Verdict::Undecided(text);
            }
        }
        if let Some(Bound { value, exclusive }) = maximum {
            let text = if exclusive {
                format!("less than {value}")
            } else {
                format!("at most {value}")
            };
            let above = |measured: f64| measured > value || (exclusive && measured >= value);
            if above(lower) {
                return Verdict::Fail(text);
            }
            if above(upper) {
                return Verdict::Undecided(text);
            }
        }
        Verdict::Pass
    }

    fn shown(verdict: &Verdict) -> String {
        match verdict {
            Verdict::Pass => "pass".into(),
            Verdict::Fail(bound) => format!("fail {bound}"),
            Verdict::Undecided(bound) => format!("undecided {bound}"),
        }
    }

    /// Every interval (reversed and unbounded ones included) against
    /// every pair of bounds is judged as before.
    #[test]
    fn the_shared_comparison_judges_bounds_as_the_range_judge_did() {
        let values = [
            f64::NEG_INFINITY,
            -1.0,
            0.0,
            0.5,
            1.0,
            1.0 + f64::EPSILON,
            2.0,
            f64::INFINITY,
        ];
        let bounds: Vec<Option<Bound>> = std::iter::once(None)
            .chain(values.iter().flat_map(|value| {
                [false, true].map(|exclusive| {
                    Some(Bound {
                        value: *value,
                        exclusive,
                    })
                })
            }))
            .collect();
        for lower in values {
            for upper in values {
                for minimum in &bounds {
                    for maximum in &bounds {
                        assert_eq!(
                            shown(&judge_bounds(
                                lower,
                                upper,
                                *minimum,
                                *maximum,
                                &axioval_engine::comparison::Tolerance::EXACT
                            )),
                            shown(&replaced(lower, upper, *minimum, *maximum)),
                            "{lower} {upper} {minimum:?} {maximum:?}"
                        );
                    }
                }
            }
        }
    }
}
