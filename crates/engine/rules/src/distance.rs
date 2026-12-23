//! Source-neutral distance capability.
//!
//! Each subject's counterparts must keep a declared distance, in one of three
//! modes:
//!
//! - `nearest` (the default): the nearest counterpart lies within
//!   `minimum_metres` and/or `maximum_metres`, which is no counterpart closer
//!   than the minimum and at least one within the maximum;
//! - `none_closer_than`: no counterpart lies closer than `minimum_metres`;
//! - `at_least`: at least `count` counterparts lie within `maximum_metres`,
//!   and no nearer than `minimum_metres` when one is declared.
//!
//! Distance is measured in the declared `projection`: surface to surface in
//! space, but 0 between two solids of which one lies inside the other
//! ([`crate::solid_distance`]), in plan, vertically between bodies above one another (only those
//! above or only those below with `vertical_direction`), or as overlap in
//! plan. Counterparts may be scoped to the subject's containers (its space,
//! its group) through the traversal parameters; with `container_selector`
//! only reached containers it picks count, so two sprinklers sharing a zone
//! of another type than a fire zone are not paired.
//!
//! A `vertical` distance may run between chosen surfaces
//! (`subject_surface` `top` or `bottom`, `counterpart_surface` `top`,
//! `bottom` or `nearest`): `nearest` is the counterpart's surface directly
//! over or under the subject's footprint, such as a sloped slab's underside
//! right above a sprinkler. A `horizontal` distance with `elevation_overlap`
//! `overlapping` relates only counterparts whose heights overlap the
//! subject's, or with `elevation_offset_metres` come closer than that in
//! height: a counterpart on another storey is ignored.
//!
//! With `subject_extent` or `counterpart_extent` `leaf_swing` (or its older
//! name `door_swing`), that side is measured by the plan area its doors'
//! leaves and windows' panels sweep (the swing footprint) instead of its
//! body, in plan (`projection: horizontal`). Each side-hinged sector is
//! bracketed between an inscribed and a circumscribed polygon, so its
//! distance is an interval too; a tilting window panel sweeps an exact
//! rectangle. A door or window whose leaves neither swing nor tilt sweeps
//! nothing and has no distance to anything.
//!
//! With `subject_extent` or `counterpart_extent` `disc`, that side is
//! measured by the disc of the radius it states under
//! `subject_radius_property` or `counterpart_radius_property` about its
//! placement point ([`crate::reach_disc`]), in plan too: the circle a
//! crane's jib sweeps about its mast, whatever its body shows. The distance
//! of the centre less the radius needs no polygon. A subject stating no
//! radius is a `missing value:` finding; a counterpart stating none is as
//! undecided as one whose extent cannot be read.
//!
//! Every distance is an interval, a point for exact geometry. A counterpart
//! counts only when its whole interval satisfies the bound, and is certainly
//! excluded only when its whole interval misses it; one whose interval
//! straddles a bound, whose distance or extent could not be read, or whose
//! container could not be decided is undecided. Undecided counterparts are
//! counted as unknown: a verdict is given only when they cannot change it.
//! The broad phase is complete in every projection, so a counterpart it does
//! not propose is proven beyond the search margin.
//!
//! It runs as a template ([`axioval_engine::template`]) over the measured
//! `distance_items`: the capability's own reading of each subject (the
//! broad phase once per rule, the counterparts in scope, measured, and
//! what keeping apart and lying within come to), the template judging the
//! nearest distances against the bounds and the counterparts counted
//! against `count`; the objects the selections and the broad phase leave
//! open are the measured `distance_open` of the project.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use axioval_engine::template::Template;
use axioval_engine::{
    Bounds3, CandidatePair, CapabilityEvaluation, CompiledRule, ConvexPlanRegion,
    CounterpartSurface, GeometryFidelity, LineDistanceRequest, LineProjection, NotEvaluatedReason,
    ObjectFrameServiceHandle, ParameterDescriptor, ParameterType, PointBox,
    ProjectedDistanceEvidence, ProximityProjection, ProximityRequest, ProximityServiceHandle,
    RegionDistanceRequest, RuleCapability, RuleContext, SubjectSurface, VerticalDirection,
    VerticalExtent, VerticalExtentServiceHandle, VerticalSurfaces,
};
use axioval_ir::contract::ParameterValue;
#[cfg(feature = "parity-reference")]
use axioval_ir::contract::Selector;
use axioval_ir::{Evidence, Object, ObjectId};

use crate::door_swing::{self, Footprint, box_gap};
use crate::limits::{SEARCH, longer, shorter};
use crate::pairs::{Prepared, Unevaluated, Voids, fidelity_note, reason};
use crate::reach_disc::{Disc, NoDisc, beyond};
#[cfg(feature = "parity-reference")]
use crate::selection::select_objects;
use crate::solid_distance::SolidDistance;
use crate::support::{
    Parameters, PropertyRef, Traversal, Unavailable, invalid, traversal_parameters,
};

mod items;
mod measured;
#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod template;

pub(crate) use items::DistanceItems;
pub(crate) use measured::DistanceMeasures;

/// Requires counterparts to keep a declared distance from each subject.
///
/// It runs as a template ([`axioval_engine::template`]) over the measured
/// `distance_items` of each subject and `distance_open` of the project.
pub struct Distance;

static TEMPLATE: LazyLock<Template> = LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

impl RuleCapability for Distance {
    /// The bodies of its subjects and counterparts, through the proximity and
    /// vertical-extent services, and the door frames a swing is measured
    /// from (#448). Containers are read by relationship, never measured.
    fn geometry_reach(&self, rule: &axioval_engine::CompiledRule) -> axioval_engine::GeometryReach {
        crate::reach::selected(
            rule,
            &["counterparts", "container_selector"],
            crate::reach::of![
                ProximityServiceHandle,
                ObjectFrameServiceHandle,
                VerticalExtentServiceHandle
            ],
        )
    }

    fn id(&self) -> &'static str {
        template::ID
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        TEMPLATE.parameters.clone()
    }

    fn grades_deviation(&self) -> bool {
        TEMPLATE.grades
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        if crate::object_parameters::has_object_parameters(rule) {
            return crate::object_parameters::per_object(self, context, rule);
        }
        crate::templates::run((&TEMPLATE, &PLANS), context, rule)
    }

    fn template(&self) -> Option<&Template> {
        Some(&TEMPLATE)
    }
}

/// The capability's parameters.
pub(crate) fn parameters() -> Vec<ParameterDescriptor> {
    let mut parameters = vec![
        ParameterDescriptor::required("counterparts", ParameterType::Selector),
        ParameterDescriptor::optional("minimum_metres", ParameterType::Number).per_object(),
        ParameterDescriptor::optional("maximum_metres", ParameterType::Number).per_object(),
        ParameterDescriptor::optional("mode", ParameterType::String),
        ParameterDescriptor::optional("count", ParameterType::Integer),
        ParameterDescriptor::optional("projection", ParameterType::String),
        ParameterDescriptor::optional("footprint_offset_metres", ParameterType::Number),
        ParameterDescriptor::optional("vertical_direction", ParameterType::String),
        ParameterDescriptor::optional("subject_extent", ParameterType::String),
        ParameterDescriptor::optional("counterpart_extent", ParameterType::String),
        ParameterDescriptor::optional("subject_radius_property", ParameterType::PropertyReference),
        ParameterDescriptor::optional(
            "counterpart_radius_property",
            ParameterType::PropertyReference,
        ),
        ParameterDescriptor::optional("subject_surface", ParameterType::String),
        ParameterDescriptor::optional("counterpart_surface", ParameterType::String),
        ParameterDescriptor::optional("elevation_overlap", ParameterType::String),
        ParameterDescriptor::optional("elevation_offset_metres", ParameterType::Number),
        ParameterDescriptor::optional("container_selector", ParameterType::Selector),
    ];
    parameters.extend(traversal_parameters());
    parameters
}

/// Checks the rule parameters `distance_items` names, as the rule states
/// them: what the capability refused of its declaration, in its order and
/// words.
pub(crate) fn check_arguments(
    arguments: &BTreeMap<String, ParameterValue>,
) -> Result<(), Unavailable> {
    let rule = crate::light_area::synthesised(arguments.clone());
    declaration(&rule).map(|_| ())
}

#[derive(Clone, Copy)]
pub(crate) enum Mode {
    Nearest,
    NoneCloserThan,
    AtLeast(u64),
}

/// What one side of the pairs is measured by.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Side {
    /// The body.
    Body,
    /// The plan area its door leaves or window panels sweep.
    Swing,
    /// The disc of the radius stated under this property about the
    /// placement point.
    Disc { set: Option<String>, name: String },
}

impl Side {
    /// How the rule names the extent.
    fn name(&self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::Swing => "leaf_swing",
            Self::Disc { .. } => "disc",
        }
    }
}

pub(crate) struct Declaration {
    pub(crate) mode: Mode,
    /// What the subjects and the counterparts are measured by.
    pub(crate) sides: (Side, Side),
    pub(crate) minimum: Option<f64>,
    pub(crate) maximum: Option<f64>,
    pub(crate) projection: ProximityProjection,
    pub(crate) scope: Option<Traversal>,
    /// Which reached objects count as containers; every one without it.
    #[cfg(feature = "parity-reference")]
    pub(crate) containers: Option<Selector>,
    /// With `elevation_overlap` `overlapping`, the height gap a counterpart
    /// must stay under (zero: the heights overlap).
    pub(crate) elevation: Option<f64>,
}

fn length(parameters: &Parameters<'_>, name: &str) -> Result<Option<f64>, Unavailable> {
    match parameters.number(name)? {
        Some(value) if value < 0.0 => Err(invalid(message!("`{name}` must not be negative", name))),
        other => Ok(other),
    }
}

/// The declared mode, checked against the declared bounds.
fn mode(
    parameters: &Parameters<'_>,
    minimum: Option<f64>,
    maximum: Option<f64>,
) -> Result<Mode, Unavailable> {
    let count = parameters.integer("count")?;
    Ok(
        match (parameters.string("mode")?.unwrap_or("nearest"), count) {
            ("nearest", None) => {
                if minimum.is_none() && maximum.is_none() {
                    return Err(invalid(
                        "`nearest` needs `minimum_metres`, `maximum_metres` or both",
                    ));
                }
                Mode::Nearest
            }
            ("none_closer_than", None) => {
                if !minimum.is_some_and(|minimum| minimum > 0.0) || maximum.is_some() {
                    return Err(invalid(
                        "`none_closer_than` needs a positive `minimum_metres` and no maximum",
                    ));
                }
                Mode::NoneCloserThan
            }
            ("at_least", Some(count)) => {
                let count = u64::try_from(count)
                    .ok()
                    .filter(|count| *count > 0)
                    .ok_or_else(|| invalid("`count` must be at least one"))?;
                if maximum.is_none() {
                    return Err(invalid("`at_least` needs `maximum_metres`"));
                }
                Mode::AtLeast(count)
            }
            ("at_least", None) => return Err(invalid("`at_least` needs `count`")),
            ("nearest" | "none_closer_than", Some(_)) => {
                return Err(invalid("`count` applies only to `at_least`"));
            }
            (other, _) => return Err(invalid(message!("mode `{other}` is unsupported", other))),
        },
    )
}

pub(crate) fn declaration(rule: &CompiledRule) -> Result<Declaration, Unavailable> {
    let parameters = Parameters(rule);
    let minimum = length(&parameters, "minimum_metres")?;
    let maximum = length(&parameters, "maximum_metres")?;
    let mode = mode(&parameters, minimum, maximum)?;
    if let (Some(minimum), Some(maximum)) = (minimum, maximum)
        && minimum > maximum
    {
        return Err(invalid("`minimum_metres` exceeds `maximum_metres`"));
    }
    let offset = length(&parameters, "footprint_offset_metres")?;
    let direction = match parameters.string("vertical_direction")? {
        None => None,
        Some("either") => Some(VerticalDirection::Either),
        Some("above") => Some(VerticalDirection::Above),
        Some("below") => Some(VerticalDirection::Below),
        Some(other) => {
            return Err(invalid(message!(
                "vertical direction `{other}` is unsupported; use `above`, `below` or `either`",
                other
            )));
        }
    };
    let surfaces = surfaces(&parameters)?;
    if surfaces.is_some() && parameters.string("projection")? != Some("vertical") {
        return Err(invalid(
            "`subject_surface` and `counterpart_surface` apply only to the `vertical` projection",
        ));
    }
    let projection = match (parameters.string("projection")?, offset, direction) {
        (None | Some("minimum_3d"), None, None) => ProximityProjection::Minimum3d,
        (Some("horizontal"), None, None) => ProximityProjection::Horizontal,
        (Some("plan_overlap"), None, None) => ProximityProjection::PlanOverlap,
        (Some("vertical"), offset, direction) => {
            let surfaces = surfaces.unwrap_or_default();
            if offset.is_some_and(|offset| offset > 0.0)
                && matches!(
                    surfaces,
                    VerticalSurfaces::Between {
                        counterpart: CounterpartSurface::Nearest,
                        ..
                    }
                )
            {
                return Err(invalid(
                    "`counterpart_surface` `nearest` lies over the footprint itself; it takes \
                     no `footprint_offset_metres`",
                ));
            }
            ProximityProjection::Vertical {
                footprint_offset_metres: offset.unwrap_or(0.0),
                direction: direction.unwrap_or(VerticalDirection::Either),
                surfaces,
            }
        }
        (None | Some("minimum_3d" | "horizontal" | "plan_overlap"), Some(_), _) => {
            return Err(invalid(
                "`footprint_offset_metres` applies only to the `vertical` projection",
            ));
        }
        (None | Some("minimum_3d" | "horizontal" | "plan_overlap"), None, Some(_)) => {
            return Err(invalid(
                "`vertical_direction` applies only to the `vertical` projection",
            ));
        }
        (Some(other), _, _) => {
            return Err(invalid(message!(
                "projection `{other}` is unsupported",
                other
            )));
        }
    };
    let sides = sides(&parameters, projection)?;
    let scope = parameters.traversal()?;
    let containers = parameters.selector("container_selector")?;
    if containers.is_some() && scope.is_none() {
        return Err(invalid(
            "`container_selector` picks among the containers `relationship` or `path` reaches; \
             declare one",
        ));
    }
    Ok(Declaration {
        mode,
        sides,
        minimum,
        maximum,
        elevation: elevation(&parameters, projection)?,
        projection,
        scope,
        #[cfg(feature = "parity-reference")]
        containers: containers.cloned(),
    })
}

/// What each side is measured by, a swing or a disc only in plan.
fn sides(
    parameters: &Parameters<'_>,
    projection: ProximityProjection,
) -> Result<(Side, Side), Unavailable> {
    let subject = side(parameters, "subject_extent", "subject_radius_property")?;
    let counterpart = side(
        parameters,
        "counterpart_extent",
        "counterpart_radius_property",
    )?;
    if projection != ProximityProjection::Horizontal
        && let Some(plan) = [&subject, &counterpart]
            .into_iter()
            .find(|side| **side != Side::Body)
    {
        return Err(invalid(message!(
            "a `{plan}` extent is a plan footprint: declare `projection` `horizontal`",
            plan = plan.name()
        )));
    }
    Ok((subject, counterpart))
}

/// What the parameter `extent` measures its side by, a disc by the radius
/// stated under `radius`.
fn side(parameters: &Parameters<'_>, extent: &str, radius: &str) -> Result<Side, Unavailable> {
    let property = parameters.property(radius)?;
    let side = match (parameters.string(extent)?, property) {
        (Some("disc"), Some(property)) => {
            return Ok(Side::Disc {
                set: property.set.map(str::to_owned),
                name: property.name.to_owned(),
            });
        }
        (Some("disc"), None) => {
            return Err(invalid(message!(
                "`{extent}` `disc` needs `{radius}`",
                extent,
                radius
            )));
        }
        (None | Some("body"), _) => Side::Body,
        (Some("leaf_swing" | "door_swing"), _) => Side::Swing,
        (Some(other), _) => {
            return Err(invalid(message!(
                "`{extent}` `{other}` is unsupported; use `body`, `leaf_swing` or `disc`",
                extent,
                other
            )));
        }
    };
    if property.is_some() {
        return Err(invalid(message!(
            "`{radius}` applies only to `{extent}` `disc`",
            radius,
            extent
        )));
    }
    Ok(side)
}

/// The declared surface pair, when both surfaces are declared.
fn surfaces(parameters: &Parameters<'_>) -> Result<Option<VerticalSurfaces>, Unavailable> {
    let subject = match parameters.string("subject_surface")? {
        None => None,
        Some("top") => Some(SubjectSurface::Top),
        Some("bottom") => Some(SubjectSurface::Bottom),
        Some(other) => {
            return Err(invalid(message!(
                "`subject_surface` `{other}` is unsupported; use `top` or `bottom`",
                other
            )));
        }
    };
    let counterpart = match parameters.string("counterpart_surface")? {
        None => None,
        Some("top") => Some(CounterpartSurface::Top),
        Some("bottom") => Some(CounterpartSurface::Bottom),
        Some("nearest") => Some(CounterpartSurface::Nearest),
        Some(other) => {
            return Err(invalid(message!(
                "`counterpart_surface` `{other}` is unsupported; use `top`, `bottom` or `nearest`",
                other
            )));
        }
    };
    match (subject, counterpart) {
        (None, None) => Ok(None),
        (Some(subject), Some(counterpart)) => Ok(Some(VerticalSurfaces::Between {
            subject,
            counterpart,
        })),
        _ => Err(invalid(
            "`subject_surface` and `counterpart_surface` are declared together",
        )),
    }
}

/// The height gap a counterpart must stay under, with `elevation_overlap`
/// `overlapping`.
fn elevation(
    parameters: &Parameters<'_>,
    projection: ProximityProjection,
) -> Result<Option<f64>, Unavailable> {
    let offset = length(parameters, "elevation_offset_metres")?;
    match (parameters.string("elevation_overlap")?, offset) {
        (None | Some("any"), None) => Ok(None),
        (None | Some("any"), Some(_)) => Err(invalid(
            "`elevation_offset_metres` applies only to `elevation_overlap` `overlapping`",
        )),
        (Some("overlapping"), offset) => {
            if projection == ProximityProjection::Horizontal {
                Ok(Some(offset.unwrap_or(0.0)))
            } else {
                Err(invalid(
                    "`elevation_overlap` applies only to the `horizontal` projection",
                ))
            }
        }
        (Some(other), _) => Err(invalid(message!(
            "`elevation_overlap` `{other}` is unsupported; use `any` or `overlapping`",
            other
        ))),
    }
}

impl Declaration {
    /// Whether both sides are measured by their bodies.
    pub(crate) fn bodies(&self) -> bool {
        self.sides == (Side::Body, Side::Body)
    }
    /// No counterpart may come closer than this.
    pub(crate) fn keep_apart(&self) -> Option<f64> {
        match self.mode {
            Mode::Nearest | Mode::NoneCloserThan => self.minimum,
            Mode::AtLeast(_) => None,
        }
    }
    /// At least this many counterparts must lie within `[lower, upper]`.
    pub(crate) fn within(&self) -> Option<(u64, f64, f64)> {
        match self.mode {
            Mode::Nearest => self.maximum.map(|maximum| (1, 0.0, maximum)),
            Mode::NoneCloserThan => None,
            Mode::AtLeast(count) => self
                .maximum
                .map(|maximum| (count, self.minimum.unwrap_or(0.0), maximum)),
        }
    }
    /// The broad-phase margin: beyond it no counterpart matters.
    pub(crate) fn margin(&self) -> f64 {
        self.maximum.or(self.minimum).unwrap_or(0.0)
    }
}

/// What is known about one counterpart of one subject.
pub(crate) struct Candidate {
    pub(crate) counterpart: ObjectId,
    /// Whether it shares a container with the subject and stands at its
    /// heights, as far as declared; why not, when undecided.
    pub(crate) in_scope: Result<bool, String>,
    pub(crate) measured: Result<Measured, Unavailable>,
}

/// A measured distance as an interval, with what it measured and the
/// evidence behind it.
pub(crate) struct Measured {
    distance: SolidDistance,
    /// `horizontal distance`, `vertical distance`, ...
    what: String,
    /// ` above`, ` below` or nothing.
    side: &'static str,
    /// Why the interval is not a point, for messages.
    note: String,
    pub(crate) evidence: Vec<Evidence>,
}

impl Measured {
    fn projected(context: &RuleContext<'_>, measured: &ProjectedDistanceEvidence) -> Self {
        let (what, side) = match measured.request().projection() {
            ProximityProjection::Minimum3d => ("distance".to_owned(), ""),
            ProximityProjection::Horizontal => ("horizontal distance".to_owned(), ""),
            ProximityProjection::Vertical {
                direction,
                surfaces,
                ..
            } => (
                match surfaces {
                    VerticalSurfaces::Extents => "vertical distance".to_owned(),
                    VerticalSurfaces::Between {
                        subject,
                        counterpart,
                    } => message!(
                        "vertical distance from its {subject} to the {counterpart} surface",
                        subject = subject.name(),
                        counterpart = counterpart.name()
                    ),
                },
                match direction {
                    VerticalDirection::Either => "",
                    VerticalDirection::Above => " above",
                    VerticalDirection::Below => " below",
                },
            ),
            ProximityProjection::PlanOverlap => ("plan-overlap distance".to_owned(), ""),
        };
        Self {
            distance: SolidDistance::between(context, measured),
            what,
            side,
            note: fidelity_note(measured.fidelity()),
            evidence: vec![measured.evidence().clone()],
        }
    }

    /// The least interval holding every distance it may be.
    pub(crate) fn interval_metres(&self) -> (f64, f64) {
        self.distance.interval()
    }
}

impl Candidate {
    pub(crate) fn interval(&self) -> Option<(f64, f64)> {
        self.measured.as_ref().ok().map(Measured::interval_metres)
    }
    /// Whether it was measured and `test` holds of every distance it may
    /// be.
    pub(crate) fn surely(&self, test: impl Fn((f64, f64)) -> bool) -> bool {
        self.measured
            .as_ref()
            .is_ok_and(|measured| measured.distance.surely(test))
    }
    /// Whether `test` holds of some distance it may be: of one that was not
    /// measured, always.
    pub(crate) fn possibly(&self, test: impl Fn((f64, f64)) -> bool) -> bool {
        self.measured
            .as_ref()
            .map_or(true, |measured| measured.distance.possibly(test))
    }
    pub(crate) fn certainly_in_scope(&self) -> bool {
        self.in_scope == Ok(true)
    }
    pub(crate) fn possibly_in_scope(&self) -> bool {
        self.in_scope != Ok(false)
    }
    /// Why this candidate leaves a check open.
    fn undecided(&self, bound: &str) -> Unavailable {
        if let Err(why) = &self.in_scope {
            return (NotEvaluatedReason::IncompleteEvidence, why.clone());
        }
        match &self.measured {
            Err(unavailable) => unavailable.clone(),
            Ok(measured) => (
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "{measured} to {counterpart} straddles {bound}{why}{note}",
                    measured = describe(measured),
                    counterpart = self.counterpart,
                    bound,
                    why = measured
                        .distance
                        .open()
                        .map_or_else(String::new, |why| message!(": {why}", why)),
                    note = measured.note
                ),
            ),
        }
    }
}

/// A distance as a reviewer reads it: a point, a range, or no relation.
fn describe(measured: &Measured) -> String {
    let (projection, side) = (&measured.what, measured.side);
    match measured.interval_metres() {
        (lower, _) if lower.is_infinite() => message!("no {projection}{side}", projection, side),
        // An interval of nothing but rounding reads as the point it is.
        (lower, upper) if upper - lower <= 8.0 * f64::EPSILON * upper.max(1.0) => {
            message!("{projection} {lower:.4} m{side}", projection, lower, side)
        }
        (lower, upper) if upper.is_infinite() => {
            message!(
                "{projection} of at least {lower:.4} m{side}, or none",
                projection,
                lower,
                side
            )
        }
        (lower, upper) => message!(
            "{projection} between {lower:.4} and {upper:.4} m{side}",
            projection,
            lower,
            upper,
            side
        ),
    }
}

/// What a check judged: the distance named against its bound, the
/// counterparts surely and possibly counted, or nothing measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Judged {
    /// The nearest counterpart's distance, which misses (or meets) the
    /// bound.
    Distance(f64, f64),
    /// The counterparts surely and possibly within the range.
    Count(u64, u64),
    /// No distance and no count: nothing the bound is judged on.
    Nothing,
}

/// The outcome of one check for one subject.
pub(crate) enum Verdict {
    Finding {
        message: String,
        related: Vec<ObjectId>,
        evidence: Vec<Evidence>,
        /// What the finding judged.
        judged: Judged,
    },
    NotEvaluated(Unavailable),
    Pass(Judged),
}

/// Whether a measured distance lies within `[lower, upper]`, its ends
/// included: `None` where it may and may not.
pub(crate) fn lies_within(span: (f64, f64), lower: f64, upper: f64) -> Option<bool> {
    match (shorter(span, lower), longer(span, upper)) {
        (Some(false), Some(false)) => Some(true),
        (Some(true), _) | (_, Some(true)) => Some(false),
        _ => None,
    }
}

/// No counterpart may come closer than `minimum`.
fn keep_apart(
    minimum: f64,
    candidates: &[Candidate],
    unmeasurable: &[Candidate],
    nearest_mode: bool,
) -> Verdict {
    let mut violating: Vec<&Candidate> = candidates
        .iter()
        .filter(|candidate| {
            candidate.certainly_in_scope()
                && candidate.surely(|span| shorter(span, minimum) == Some(true))
        })
        .collect();
    if violating.is_empty() {
        let bound = message!("the minimum {minimum:.4} m", minimum);
        return match candidates.iter().chain(unmeasurable).find(|candidate| {
            candidate.possibly_in_scope()
                && candidate.possibly(|span| shorter(span, minimum) != Some(false))
        }) {
            Some(open) => Verdict::NotEvaluated(open.undecided(&bound)),
            None => Verdict::Pass(Judged::Nothing),
        };
    }
    violating.sort_by(|a, b| {
        let key = |candidate: &Candidate| candidate.interval().map_or(f64::INFINITY, |(l, _)| l);
        key(a)
            .total_cmp(&key(b))
            .then_with(|| a.counterpart.cmp(&b.counterpart))
    });
    let nearest = violating[0];
    let Ok(measured) = &nearest.measured else {
        unreachable!("a violation is measured");
    };
    let message = if nearest_mode {
        message!(
            "nearest counterpart {counterpart} is at {measured}, closer than the required {minimum:.4} m{words}{note}",
            counterpart = nearest.counterpart,
            measured = describe(measured),
            minimum,
            words = measured.distance.words(),
            note = measured.note
        )
    } else {
        message!(
            "{violating} counterpart(s) closer than the required {minimum:.4} m; nearest {counterpart} at {measured}{words}{note}",
            violating = violating.len(),
            minimum,
            counterpart = nearest.counterpart,
            measured = describe(measured),
            words = measured.distance.words(),
            note = measured.note
        )
    };
    let shown: &[&Candidate] = if nearest_mode {
        &violating[..1]
    } else {
        &violating
    };
    let (lower, upper) = measured.interval_metres();
    Verdict::Finding {
        message,
        judged: Judged::Distance(lower, upper),
        related: shown.iter().map(|c| c.counterpart.clone()).collect(),
        evidence: shown
            .iter()
            .filter_map(|c| c.measured.as_ref().ok())
            .flat_map(|measured| measured.evidence.iter().cloned())
            .collect(),
    }
}

/// At least `count` counterparts must lie within `[lower, upper]`.
fn within(
    (count, lower, upper): (u64, f64, f64),
    candidates: &[Candidate],
    unmeasurable: &[Candidate],
    nearest_mode: bool,
) -> Verdict {
    let inside = |span: (f64, f64)| lies_within(span, lower, upper) == Some(true);
    let reaches = |span: (f64, f64)| lies_within(span, lower, upper) != Some(false);
    let certain = candidates
        .iter()
        .filter(|c| c.certainly_in_scope() && c.surely(inside))
        .count();
    let possible: Vec<&Candidate> = candidates
        .iter()
        .chain(unmeasurable)
        .filter(|c| c.possibly_in_scope() && c.possibly(reaches))
        .collect();
    let counted = Judged::Count(
        u64::try_from(certain).unwrap_or(u64::MAX),
        u64::try_from(possible.len()).unwrap_or(u64::MAX),
    );
    if u64::try_from(certain).unwrap_or(u64::MAX) >= count {
        return Verdict::Pass(counted);
    }
    let range = if lower > 0.0 {
        message!("between {lower:.4} and {upper:.4} m", lower, upper)
    } else {
        message!("within {upper:.4} m", upper)
    };
    if u64::try_from(possible.len()).unwrap_or(u64::MAX) >= count {
        let open = possible
            .iter()
            .find(|c| !(c.certainly_in_scope() && c.surely(inside)))
            .unwrap_or_else(|| unreachable!("fewer certain than possible"));
        return Verdict::NotEvaluated(open.undecided(&message!("the range {range}", range)));
    }
    // A shortfall. Name the nearest measured counterpart in scope, if any.
    let nearest = candidates
        .iter()
        .filter(|c| c.certainly_in_scope())
        .filter_map(|c| c.measured.as_ref().ok().map(|m| (c, m)))
        .filter(|(_, measured)| measured.interval_metres().0.is_finite())
        .min_by(|(a, am), (b, bm)| {
            am.interval_metres()
                .0
                .total_cmp(&bm.interval_metres().0)
                .then_with(|| a.counterpart.cmp(&b.counterpart))
        });
    let message = match (nearest_mode, nearest) {
        (true, Some((candidate, measured))) => message!(
            "nearest counterpart {counterpart} is at {measured}, farther than the allowed {upper:.4} m{note}",
            counterpart = candidate.counterpart,
            measured = describe(measured),
            upper,
            note = measured.note
        ),
        (true, None) => message!("no counterpart lies within {upper:.4} m", upper),
        (false, _) => message!(
            "{certain}{possible_count} counterpart(s) lie {range}, {count} required",
            certain = if possible.len() > certain {
                "at most "
            } else {
                ""
            },
            possible_count = possible.len(),
            range,
            count
        ),
    };
    let judged = match (nearest_mode, nearest) {
        (true, Some((_, measured))) => {
            let (low, high) = measured.interval_metres();
            Judged::Distance(low, high)
        }
        (true, None) => Judged::Nothing,
        (false, _) => counted,
    };
    let named: Vec<&Candidate> = if nearest_mode {
        nearest
            .map(|(candidate, _)| candidate)
            .into_iter()
            .collect()
    } else {
        possible
    };
    Verdict::Finding {
        message,
        judged,
        related: named.iter().map(|c| c.counterpart.clone()).collect(),
        evidence: named
            .iter()
            .filter_map(|c| c.measured.as_ref().ok())
            .flat_map(|measured| measured.evidence.iter().cloned())
            .collect(),
    }
}

/// The containers an object reaches, with the traversal's evidence.
type Containers = Result<(BTreeSet<ObjectId>, Vec<Evidence>), Unavailable>;

/// Whether a counterpart is in scope; why not decided, when undecided.
type Admission = Result<bool, String>;

/// Both admissions: out when either is, in when both are.
fn both(first: Admission, second: Admission) -> Admission {
    match (first, second) {
        (Ok(false), _) | (_, Ok(false)) => Ok(false),
        (Ok(true), Ok(true)) => Ok(true),
        (Err(why), _) | (_, Err(why)) => Err(why),
    }
}

/// The objects `container_selector` picks, and those it cannot decide.
pub(crate) struct Kinds {
    pub(crate) sure: BTreeSet<ObjectId>,
    pub(crate) undecided: BTreeSet<ObjectId>,
}

impl Kinds {
    #[cfg(feature = "parity-reference")]
    pub(crate) fn of(context: &RuleContext<'_>, selector: &Selector) -> Self {
        let (matched, selection) = select_objects(context, selector);
        Self {
            sure: matched.iter().map(|object| object.id.clone()).collect(),
            undecided: selection
                .not_evaluated_outcomes()
                .iter()
                .filter_map(|outcome| outcome.object_id().cloned())
                .collect(),
        }
    }

    /// The reached objects that surely, and that possibly, are containers.
    fn split(&self, reached: &BTreeSet<ObjectId>) -> (BTreeSet<ObjectId>, BTreeSet<ObjectId>) {
        let sure: BTreeSet<ObjectId> = reached.intersection(&self.sure).cloned().collect();
        let mut possible = sure.clone();
        possible.extend(reached.intersection(&self.undecided).cloned());
        (sure, possible)
    }
}

/// What a rule's subjects share: the containers each object reaches and
/// each counterpart's heights, read once.
#[derive(Default)]
pub(crate) struct Caches {
    reached: BTreeMap<ObjectId, Containers>,
    extents: BTreeMap<ObjectId, Result<VerticalExtent, String>>,
}

/// Containers reached from objects through the declared traversal, and the
/// heights a counterpart must stand at, around one subject.
pub(crate) struct Scope<'r, 'c> {
    traversal: Option<&'r Traversal>,
    kinds: Option<&'r Kinds>,
    /// The vertical-extent service and the height gap, with
    /// `elevation_overlap` `overlapping`.
    heights: Option<(&'r VerticalExtentServiceHandle, f64)>,
    /// The subject's heights, read by [`Self::enter`].
    subject: Option<VerticalExtent>,
    context: &'r RuleContext<'c>,
    everything: &'r [ObjectId],
    caches: &'r mut Caches,
}

impl<'r, 'c> Scope<'r, 'c> {
    pub(crate) fn new(
        declared: &'r Declaration,
        kinds: Option<&'r Kinds>,
        (context, everything): (&'r RuleContext<'c>, &'r [ObjectId]),
        caches: &'r mut Caches,
    ) -> Self {
        Self {
            traversal: declared.scope.as_ref(),
            kinds,
            heights: context
                .services
                .get::<VerticalExtentServiceHandle>()
                .zip(declared.elevation),
            subject: None,
            context,
            everything,
            caches,
        }
    }

    /// Reads the subject's heights, when they are declared to matter.
    fn enter(&mut self, subject: &ObjectId) -> Result<(), Unavailable> {
        if let Some((service, _)) = self.heights {
            let extent = service
                .measure_vertical_extent(subject)
                .map_err(|error| crate::orientation::extent_unavailable(&error))?;
            self.subject = Some(extent);
        }
        Ok(())
    }

    fn containers(&mut self, object: &ObjectId) -> &Containers {
        let Self {
            traversal,
            context,
            everything,
            caches,
            ..
        } = self;
        caches.reached.entry(object.clone()).or_insert_with(|| {
            let traversal = traversal.unwrap_or_else(|| unreachable!("scoped only when declared"));
            traversal
                .related_among(context, object, everything, everything)
                .map(|(found, evidence)| (found.into_iter().collect(), evidence))
        })
    }

    /// Whether `counterpart` comes closer than the offset to the subject in
    /// height (their heights overlap, for an offset of zero).
    fn admit(&mut self, counterpart: &ObjectId) -> Admission {
        let Some((service, offset)) = self.heights else {
            return Ok(true);
        };
        let theirs = self
            .caches
            .extents
            .entry(counterpart.clone())
            .or_insert_with(|| {
                service
                    .measure_vertical_extent(counterpart)
                    .map_err(|error| {
                        message!("whether {counterpart} stands at the subject's heights could not be decided: {error}", counterpart, error)
                    })
            })
            .clone()?;
        let own = self
            .subject
            .as_ref()
            .unwrap_or_else(|| unreachable!("a subject's heights are read first"));
        let (bottom, top) = (own.bottom(), own.top());
        let (other_bottom, other_top) = (theirs.bottom(), theirs.top());
        let most = (other_bottom.upper_metres() - top.lower_metres())
            .max(bottom.upper_metres() - other_top.lower_metres());
        let least = (other_bottom.lower_metres() - top.upper_metres())
            .max(bottom.lower_metres() - other_top.upper_metres());
        match shorter((least, most), offset) {
            Some(closer) => Ok(closer),
            None => Err(message!(
                "whether {counterpart} stands at the subject's heights straddles the height gap {offset:.4} m",
                counterpart,
                offset
            )),
        }
    }

    /// Whether `counterpart` shares a container with a subject reaching
    /// `subject_containers` and stands at its heights, as declared.
    fn shares(
        &mut self,
        subject_containers: &BTreeSet<ObjectId>,
        counterpart: &ObjectId,
    ) -> Admission {
        let heights = self.admit(counterpart);
        if heights == Ok(false) || self.traversal.is_none() {
            return heights;
        }
        let undecided = || {
            message!(
                "whether {counterpart} shares a container with the subject could not be decided",
                counterpart
            )
        };
        let theirs = match self.containers(counterpart) {
            Ok((containers, _)) => containers.clone(),
            Err(_) => return both(heights, Err(undecided())),
        };
        let shared = match self.kinds {
            None => Ok(!theirs.is_disjoint(subject_containers)),
            Some(kinds) => {
                let (own_sure, own_possible) = kinds.split(subject_containers);
                let (sure, possible) = kinds.split(&theirs);
                if !own_sure.is_disjoint(&sure) {
                    Ok(true)
                } else if own_possible.is_disjoint(&possible) {
                    Ok(false)
                } else {
                    Err(message!(
                        "whether {counterpart} shares a container of the declared kind with the subject could not be decided",
                        counterpart
                    ))
                }
            }
        };
        both(heights, shared)
    }
}

/// Subjects and counterparts measured by their bodies, after the broad
/// phase.
pub(crate) struct Bodies {
    #[cfg(feature = "parity-reference")]
    subjects: Vec<ObjectId>,
    unmeasurable_subjects: BTreeSet<ObjectId>,
    counterparts: BTreeSet<ObjectId>,
    unmeasurable_counterparts: BTreeSet<ObjectId>,
    placed: BTreeMap<ObjectId, BTreeSet<ObjectId>>,
    pairs: Vec<CandidatePair>,
    unevaluated: Unevaluated,
}

impl From<Prepared<'_>> for Bodies {
    fn from(prepared: Prepared<'_>) -> Self {
        Self {
            #[cfg(feature = "parity-reference")]
            subjects: prepared.subjects,
            unmeasurable_subjects: prepared.unmeasurable_subjects,
            counterparts: prepared.counterparts,
            unmeasurable_counterparts: prepared.unmeasurable_counterparts,
            placed: prepared.placed,
            pairs: prepared.pairs,
            unevaluated: prepared.unevaluated,
        }
    }
}

/// The counterparts whose extent could not be read, as candidates of
/// `subject`, in scope or undecided, but for those `beyond` tells surely
/// farther than the margin, where no counterpart matters (#569). A box only
/// rules one out: within reach it is no less undecided, whatever it holds.
fn unmeasurable(
    counterparts: &BTreeSet<ObjectId>,
    beyond: impl Fn(&ObjectId) -> bool,
    scope: &mut Scope<'_, '_>,
    subject: &ObjectId,
    subject_containers: &BTreeSet<ObjectId>,
) -> Vec<Candidate> {
    counterparts
        .iter()
        .filter(|counterpart| *counterpart != subject && !beyond(counterpart))
        .filter_map(|counterpart| {
            let in_scope = scope.shares(subject_containers, counterpart);
            (in_scope != Ok(false)).then(|| Candidate {
                counterpart: counterpart.clone(),
                in_scope,
                measured: Err((
                    NotEvaluatedReason::IncompleteEvidence,
                    axioval_ir::wording::because_of(
                        message!("the extent of counterpart {counterpart} could not be read, so its distance is unknown", counterpart),
                        [counterpart],
                    ),
                )),
            })
        })
        .collect()
}

impl Bodies {
    /// Candidates for `subject`: every counterpart the broad phase
    /// proposed, in scope or undecided, measured in the declared
    /// projection.
    pub(crate) fn candidates(
        &self,
        (context, service): (&RuleContext<'_>, &ProximityServiceHandle),
        projection: ProximityProjection,
        scope: &mut Scope<'_, '_>,
        (subject, subject_containers): (&ObjectId, &BTreeSet<ObjectId>),
    ) -> (Vec<Candidate>, Vec<Candidate>) {
        // The broad phase reports each pair once, in either orientation.
        let proposed = self.pairs.iter().filter_map(|pair| {
            if pair.subject() == subject {
                Some(pair.counterpart())
            } else if pair.counterpart() == subject && self.counterparts.contains(pair.subject()) {
                Some(pair.subject())
            } else {
                None
            }
        });
        let mut measured = Vec::new();
        for counterpart in proposed {
            let in_scope = scope.shares(subject_containers, counterpart);
            if in_scope == Ok(false) {
                continue;
            }
            let outcome =
                ProximityRequest::projected(subject.clone(), counterpart.clone(), projection)
                    .and_then(|request| service.measure_distance(&request))
                    .map(|measured| Measured::projected(context, &measured))
                    .map_err(|error| {
                        (
                            reason(&error),
                            message!(
                                "distance to {counterpart} could not be measured: {error}",
                                counterpart,
                                error
                            ),
                        )
                    });
            measured.push(Candidate {
                counterpart: counterpart.clone(),
                in_scope,
                measured: outcome,
            });
        }
        let unmeasurable = unmeasurable(
            &self.unmeasurable_counterparts,
            |counterpart| {
                self.placed
                    .get(counterpart)
                    .is_some_and(|subjects| !subjects.contains(subject))
            },
            scope,
            subject,
            subject_containers,
        );
        (measured, unmeasurable)
    }
}

/// What one side of a pair is measured by.
enum Extent {
    /// The body, with its plan box grown by the chord deviation.
    Body(([f64; 2], [f64; 2])),
    /// The swing footprint of a door's or window's leaves.
    Swing(Footprint),
    /// The disc of a stated radius about the placement point.
    Disc(Disc),
}

/// Why an extent is not read: the object states no radius (the finding's
/// words, with what they cite), or it cannot be.
enum Unread {
    Missing(String, Vec<Evidence>),
    Unavailable(Unavailable),
}

impl From<Unavailable> for Unread {
    fn from(unavailable: Unavailable) -> Self {
        Self::Unavailable(unavailable)
    }
}

/// A distance measured in plan between extents that are no two bodies.
fn horizontal((lower, upper): (f64, f64), evidence: Vec<Evidence>) -> Measured {
    Measured {
        distance: SolidDistance::plain((lower.max(0.0), upper.max(0.0))),
        what: "horizontal distance".to_owned(),
        side: "",
        note: String::new(),
        evidence,
    }
}

impl Extent {
    /// What `object` is measured by, as its side declares.
    fn read(
        context: &RuleContext<'_>,
        (frames, proximity): (&ObjectFrameServiceHandle, Option<&ProximityServiceHandle>),
        object: &ObjectId,
        side: &Side,
    ) -> Result<Self, Unread> {
        match side {
            Side::Body => {}
            Side::Swing => {
                let leaves = door_swing::leaves(frames, object)?;
                return Ok(Extent::Swing(Footprint::of(&leaves)?));
            }
            Side::Disc { set, name } => {
                let property = PropertyRef {
                    set: set.as_deref(),
                    name,
                };
                return match Disc::of(context, object, property) {
                    Ok(disc) => Ok(Extent::Disc(disc)),
                    Err(NoDisc::Missing(cited)) => Err(Unread::Missing(
                        message!("missing value: its {property} is not stated", property),
                        cited,
                    )),
                    Err(NoDisc::Unknown(unavailable)) => Err(unavailable.into()),
                };
            }
        }
        let Some(service) = proximity else {
            return Err(Unread::Unavailable((
                NotEvaluatedReason::MissingService,
                "proximity service is not registered".into(),
            )));
        };
        // Swings and discs are measured in plan alone.
        let bounds = service
            .bounds_in_plan(object)
            .map_err(|error| (reason(&error), error.to_string()))?;
        if bounds.object() != object {
            return Err(Unread::Unavailable((
                NotEvaluatedReason::InvalidEvidence,
                "proximity bounds name a different object".into(),
            )));
        }
        let enclosing = bounds.enclosing();
        let (low, high) = (enclosing.min(), enclosing.max());
        Ok(Extent::Body(([low[0], low[1]], [high[0], high[1]])))
    }

    /// The plan box around the extent; `None` for a footprint sweeping
    /// nothing.
    fn plan_box(&self) -> Option<([f64; 2], [f64; 2])> {
        match self {
            Self::Body(plan) => Some(*plan),
            Self::Swing(footprint) => footprint.plan_box(),
            Self::Disc(disc) => Some(disc.plan_box()),
        }
    }
}

/// A box in plan, its lowest and highest corner.
type PlanBox = ([f64; 2], [f64; 2]);

/// Subjects and counterparts measured by door swings or discs on at least
/// one side, with their extents read.
pub(crate) struct Swings {
    #[cfg(feature = "parity-reference")]
    subjects: Vec<ObjectId>,
    unmeasurable_subjects: BTreeSet<ObjectId>,
    /// The subjects stating no radius, each with its finding's words and
    /// what they cite.
    missing: BTreeMap<ObjectId, (String, Vec<Evidence>)>,
    counterparts: Vec<ObjectId>,
    extents: BTreeMap<(ObjectId, Side), Extent>,
    unmeasurable_counterparts: BTreeSet<ObjectId>,
    /// The plan boxes that surely hold those of them measured by a body the
    /// service places; the rest may be anywhere.
    placed: BTreeMap<ObjectId, Vec<PlanBox>>,
    unevaluated: Unevaluated,
    margin: f64,
    sides: (Side, Side),
}

impl Swings {
    /// Reads each selected object's extent, its door swing, its disc or its
    /// body, as its side declares; `unevaluated` the objects the selections left
    /// undecided. Why every subject is refused, when a service is missing.
    fn among(
        context: &RuleContext<'_>,
        declared: &Declaration,
        (subjects, counterparts): (&[&Object], &[&Object]),
        mut unevaluated: Unevaluated,
    ) -> Result<Self, Unavailable> {
        let Some(frames) = context.services.get::<ObjectFrameServiceHandle>() else {
            let swings = declared.sides.0 == Side::Swing || declared.sides.1 == Side::Swing;
            return Err((
                NotEvaluatedReason::MissingService,
                message!(
                    "{swings} need the object-frame service, which is not registered",
                    swings = if swings { "door swings" } else { "discs" }
                ),
            ));
        };
        let proximity = crate::pairs::proximity(context, Voids::Measured);
        if proximity.is_none() && (declared.sides.0 == Side::Body || declared.sides.1 == Side::Body)
        {
            return Err((
                NotEvaluatedReason::MissingService,
                "proximity service is not registered".to_owned(),
            ));
        }
        let mut extents = BTreeMap::new();
        let mut kept = (Vec::new(), Vec::new());
        let mut unmeasurable_subjects = BTreeSet::new();
        let mut missing = BTreeMap::new();
        let mut unmeasurable_counterparts = BTreeSet::new();
        for (objects, side, is_subject) in [
            (subjects, &declared.sides.0, true),
            (counterparts, &declared.sides.1, false),
        ] {
            for object in objects {
                if let Entry::Vacant(slot) = extents.entry((object.id.clone(), side.clone())) {
                    match Extent::read(context, (frames, proximity), &object.id, side) {
                        Ok(extent) => {
                            slot.insert(extent);
                        }
                        Err(Unread::Missing(words, cited)) if is_subject => {
                            unmeasurable_subjects.insert(object.id.clone());
                            missing.insert(object.id.clone(), (words, cited));
                            continue;
                        }
                        Err(unread) => {
                            let (why, message) = match unread {
                                Unread::Missing(words, _) => {
                                    (NotEvaluatedReason::IncompleteEvidence, words)
                                }
                                Unread::Unavailable(unavailable) => unavailable,
                            };
                            unevaluated.push(
                                object.id.clone(),
                                why,
                                message!("{message}; its distances were not checked", message),
                            );
                            if is_subject {
                                unmeasurable_subjects.insert(object.id.clone());
                            } else {
                                unmeasurable_counterparts.insert(object.id.clone());
                            }
                            continue;
                        }
                    }
                }
                if is_subject {
                    kept.0.push(object.id.clone());
                } else {
                    kept.1.push(object.id.clone());
                }
            }
        }
        // A counterpart whose extent failed as a subject may still have
        // failed only there; one failing as a counterpart is unmeasurable.
        kept.1
            .retain(|object| !unmeasurable_counterparts.contains(object));
        let placed = match (&declared.sides.1, proximity) {
            (Side::Body, Some(service)) => unmeasurable_counterparts
                .iter()
                .filter_map(|object| {
                    let boxes = service.enclosing_boxes(object).ok()?;
                    let plan = |bounds: Bounds3| {
                        let (min, max) = (bounds.min(), bounds.max());
                        ([min[0], min[1]], [max[0], max[1]])
                    };
                    Some((object.clone(), boxes.into_iter().map(plan).collect()))
                })
                .collect(),
            _ => BTreeMap::new(),
        };
        // A subject whose extent was read once, kept, is measurable.
        kept.0
            .retain(|object| !unmeasurable_subjects.contains(object));
        Ok(Self {
            #[cfg(feature = "parity-reference")]
            subjects: kept.0,
            unmeasurable_subjects,
            missing,
            counterparts: kept.1,
            extents,
            unmeasurable_counterparts,
            placed,
            unevaluated,
            margin: declared.margin(),
            sides: declared.sides.clone(),
        })
    }

    /// The plan distance from `footprint` to `body`'s footprint: bounded
    /// below through the circumscribed regions, above through the inscribed
    /// ones.
    fn to_body(
        proximity: Option<&ProximityServiceHandle>,
        footprint: &Footprint,
        body: &ObjectId,
    ) -> Result<Measured, Unavailable> {
        let Some(service) = proximity else {
            return Err((
                NotEvaluatedReason::MissingService,
                "proximity service is not registered".into(),
            ));
        };
        let measure = |region: &ConvexPlanRegion| {
            service
                .measure_region_distance(&RegionDistanceRequest::new(region.clone(), body.clone()))
                .map_err(|error| {
                    (
                        reason(&error),
                        message!("the distance from a door swing to {body} could not be measured: {error}", body, error),
                    )
                })
        };
        let mut nearest = (f64::INFINITY, f64::INFINITY);
        let mut evidence = vec![footprint.evidence.clone()];
        let mut fidelity = GeometryFidelity::Exact;
        for (inner, outer) in &footprint.parts {
            let below = measure(outer)?;
            let above = measure(inner)?;
            nearest.0 = nearest.0.min(below.interval_metres().0);
            nearest.1 = nearest.1.min(above.interval_metres().1);
            fidelity = fidelity.combined(below.fidelity());
            evidence.push(below.evidence().clone());
            evidence.push(above.evidence().clone());
        }
        Ok(Measured {
            note: fidelity_note(fidelity),
            ..horizontal(nearest, evidence)
        })
    }

    /// The plan distance from `disc` to `body`'s footprint: its centre's,
    /// less the radius.
    fn disc_to_body(
        proximity: Option<&ProximityServiceHandle>,
        disc: &Disc,
        body: &ObjectId,
    ) -> Result<Measured, Unavailable> {
        let Some(service) = proximity else {
            return Err((
                NotEvaluatedReason::MissingService,
                "proximity service is not registered".into(),
            ));
        };
        let [x, y] = disc.centre;
        let centre = PointBox::exact([x, y, 0.0])
            .map_err(|error| crate::orientation::extent_unavailable(&error))?;
        let request = LineDistanceRequest::new(body.clone(), centre, centre, LineProjection::Plan);
        let measured = service.measure_line_distance(&request).map_err(|error| {
            (
                reason(&error),
                message!(
                    "the distance from a disc to {body} could not be measured: {error}",
                    body,
                    error
                ),
            )
        })?;
        let mut evidence = disc.evidence.clone();
        evidence.push(measured.evidence().clone());
        Ok(horizontal(
            beyond(
                (measured.lower_metres(), measured.upper_metres()),
                disc.radius,
            ),
            evidence,
        ))
    }

    /// The plan distance between `disc` and a door's swing: its centre's to
    /// the circumscribed and the inscribed regions, less the radius.
    fn disc_to_swing(disc: &Disc, footprint: &Footprint) -> Measured {
        let mut nearest = (f64::INFINITY, f64::INFINITY);
        for (inner, outer) in &footprint.parts {
            nearest.0 = nearest.0.min(outer.distance_to(disc.centre));
            nearest.1 = nearest.1.min(inner.distance_to(disc.centre));
        }
        let mut evidence = disc.evidence.clone();
        evidence.push(footprint.evidence.clone());
        horizontal(beyond(nearest, disc.radius), evidence)
    }

    fn measure(
        &self,
        proximity: Option<&ProximityServiceHandle>,
        subject: &ObjectId,
        counterpart: &ObjectId,
    ) -> Result<Measured, Unavailable> {
        let (Some(from), Some(to)) = (
            self.extents.get(&(subject.clone(), self.sides.0.clone())),
            self.extents
                .get(&(counterpart.clone(), self.sides.1.clone())),
        ) else {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "the extent of {subject} or {counterpart} could not be read",
                    subject,
                    counterpart
                ),
            ));
        };
        match (from, to) {
            (Extent::Swing(from), Extent::Swing(to)) => {
                let evidence = vec![from.evidence.clone(), to.evidence.clone()];
                Ok(horizontal(from.distance_to(to), evidence))
            }
            (Extent::Disc(from), Extent::Disc(to)) => {
                let evidence = [&from.evidence[..], &to.evidence[..]].concat();
                Ok(horizontal(from.gap(to), evidence))
            }
            (Extent::Disc(disc), Extent::Swing(footprint))
            | (Extent::Swing(footprint), Extent::Disc(disc)) => {
                Ok(Self::disc_to_swing(disc, footprint))
            }
            (Extent::Disc(disc), Extent::Body(_)) => {
                Self::disc_to_body(proximity, disc, counterpart)
            }
            (Extent::Body(_), Extent::Disc(disc)) => Self::disc_to_body(proximity, disc, subject),
            (Extent::Swing(from), Extent::Body(_)) => Self::to_body(proximity, from, counterpart),
            (Extent::Body(_), Extent::Swing(to)) => Self::to_body(proximity, to, subject),
            (Extent::Body(_), Extent::Body(_)) => Err(invalid(
                "neither side is a door swing or a disc, so this pair belongs to the body path",
            )),
        }
    }

    /// Candidates for `subject`: every counterpart whose extent's plan box
    /// comes within the margin of the subject's, in scope or undecided.
    fn candidates(
        &self,
        proximity: Option<&ProximityServiceHandle>,
        scope: &mut Scope<'_, '_>,
        (subject, subject_containers): (&ObjectId, &BTreeSet<ObjectId>),
    ) -> (Vec<Candidate>, Vec<Candidate>) {
        let mut measured = Vec::new();
        let from = self
            .extents
            .get(&(subject.clone(), self.sides.0.clone()))
            .and_then(Extent::plan_box);
        for counterpart in &self.counterparts {
            if counterpart == subject {
                continue;
            }
            let to = self
                .extents
                .get(&(counterpart.clone(), self.sides.1.clone()))
                .and_then(Extent::plan_box);
            // A footprint sweeping nothing has no distance; a box gap
            // beyond the margin bounds the distance from below.
            let (Some(from), Some(to)) = (from, to) else {
                continue;
            };
            if box_gap(from, to) > self.margin + SEARCH {
                continue;
            }
            let in_scope = scope.shares(subject_containers, counterpart);
            if in_scope == Ok(false) {
                continue;
            }
            measured.push(Candidate {
                counterpart: counterpart.clone(),
                in_scope,
                measured: self.measure(proximity, subject, counterpart),
            });
        }
        let unmeasurable = unmeasurable(
            &self.unmeasurable_counterparts,
            |counterpart| {
                from.zip(self.placed.get(counterpart))
                    .is_some_and(|(from, boxes)| {
                        boxes
                            .iter()
                            .all(|to| box_gap(from, *to) > self.margin + SEARCH)
                    })
            },
            scope,
            subject,
            subject_containers,
        );
        (measured, unmeasurable)
    }
}

/// Where the pairs come from: bodies through the broad phase, or door
/// swings or discs on at least one side.
pub(crate) enum Pairs {
    Bodies(Bodies),
    Swings(Swings),
}

impl Pairs {
    /// Both groups, already selected (the objects in the project's order,
    /// `unevaluated` those their selections left undecided), prepared as
    /// the declaration measures them; why every subject is refused, where
    /// a service is missing or the broad phase cannot run.
    pub(crate) fn among(
        context: &RuleContext<'_>,
        declared: &Declaration,
        groups: (&[&Object], &[&Object]),
        unevaluated: Unevaluated,
    ) -> Result<Self, Unavailable> {
        if declared.bodies() {
            crate::pairs::prepare_among(
                context,
                groups,
                unevaluated,
                (declared.margin(), declared.projection, Voids::Measured),
            )
            .map(|prepared| Pairs::Bodies(prepared.into()))
        } else {
            Swings::among(context, declared, groups, unevaluated).map(Pairs::Swings)
        }
    }

    /// The subjects judged, in the selection's order.
    #[cfg(feature = "parity-reference")]
    pub(crate) fn subjects(&self) -> &[ObjectId] {
        match self {
            Self::Bodies(bodies) => &bodies.subjects,
            Self::Swings(swings) => &swings.subjects,
        }
    }

    /// The selected subjects whose extent could not be read.
    pub(crate) fn unmeasurable_subjects(&self) -> &BTreeSet<ObjectId> {
        match self {
            Self::Bodies(bodies) => &bodies.unmeasurable_subjects,
            Self::Swings(swings) => &swings.unmeasurable_subjects,
        }
    }

    /// The finding of a subject stating no radius: its words, and what they
    /// cite.
    pub(crate) fn missing(&self, subject: &ObjectId) -> Option<&(String, Vec<Evidence>)> {
        match self {
            Self::Bodies(_) => None,
            Self::Swings(swings) => swings.missing.get(subject),
        }
    }

    /// What the selections and the extents left open, by object.
    pub(crate) fn unevaluated(&self) -> &Unevaluated {
        match self {
            Self::Bodies(bodies) => &bodies.unevaluated,
            Self::Swings(swings) => &swings.unevaluated,
        }
    }

    /// What the selections and the extents left open, by object, taken.
    #[cfg(feature = "parity-reference")]
    pub(crate) fn into_unevaluated(self) -> Unevaluated {
        match self {
            Self::Bodies(bodies) => bodies.unevaluated,
            Self::Swings(swings) => swings.unevaluated,
        }
    }

    fn candidates(
        &self,
        context: &RuleContext<'_>,
        declared: &Declaration,
        scope: &mut Scope<'_, '_>,
        subject: (&ObjectId, &BTreeSet<ObjectId>),
    ) -> (Vec<Candidate>, Vec<Candidate>) {
        let proximity = crate::pairs::proximity(context, Voids::Measured);
        match self {
            Self::Bodies(bodies) => bodies.candidates(
                (
                    context,
                    proximity.unwrap_or_else(|| unreachable!("bodies are measured by the service")),
                ),
                declared.projection,
                scope,
                subject,
            ),
            Self::Swings(swings) => swings.candidates(proximity, scope, subject),
        }
    }
}

/// What one subject's checks come to: keeping its counterparts apart and
/// having them within reach, as declared, and the evidence of its
/// containers.
pub(crate) struct Verdicts {
    pub(crate) apart: Option<Verdict>,
    pub(crate) within: Option<Verdict>,
    pub(crate) scope_evidence: Vec<Evidence>,
}

/// Judges one subject's counterparts, or why its heights or containers
/// cannot be read.
pub(crate) fn verdicts(
    (context, declared): (&RuleContext<'_>, &Declaration),
    pairs: &Pairs,
    scope: &mut Scope<'_, '_>,
    subject: &ObjectId,
) -> Result<Verdicts, Unavailable> {
    scope.enter(subject).map_err(|(reason, message)| {
        (
            reason,
            message!(
                "the subject's heights could not be read: {message}",
                message
            ),
        )
    })?;
    let (subject_containers, scope_evidence) = if declared.scope.is_some() {
        match scope.containers(subject) {
            Ok((containers, evidence)) => (containers.clone(), evidence.clone()),
            Err((reason, message)) => {
                return Err((
                    reason.clone(),
                    message!(
                        "the subject's containers could not be decided: {message}",
                        message
                    ),
                ));
            }
        }
    } else {
        (BTreeSet::new(), Vec::new())
    };
    let (measured, unmeasurable) =
        pairs.candidates(context, declared, scope, (subject, &subject_containers));
    let nearest_mode = matches!(declared.mode, Mode::Nearest);
    Ok(Verdicts {
        apart: declared
            .keep_apart()
            .map(|minimum| keep_apart(minimum, &measured, &unmeasurable, nearest_mode)),
        within: declared
            .within()
            .map(|bounds| within(bounds, &measured, &unmeasurable, nearest_mode)),
        scope_evidence,
    })
}
