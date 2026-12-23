//! Accessible route: route spaces must connect start points to destinations
//! for a mobility profile.
//!
//! The rule's selector picks the destinations (accessible rooms, say);
//! `start_selector` the start points (entrances). `route_selector` picks the
//! spaces a route may cross, `portal_selector` the doors and openings it may
//! pass, and `lift_selector`, `ramp_selector` and `stair_selector` the
//! vertical connectors it may climb. A start or destination the portal
//! selector picks is an entrance; any other is a walkable surface.
//!
//! One walkability snapshot is taken for the profile: a body `width_metres`
//! wide under `clear_height_metres` of headroom. The capability then judges
//! each passage on top of the snapshot's width bounds
//! ([`PassageAdmission`]): a portal must be at least `door_width_metres`
//! wide, a ramp `ramp_width_metres` and a stair `stair_width_metres`; a
//! stair is refused outright while `forbid_stairs` holds (the default). A
//! width is read from `clear_width_property` where it is stated, a portal's
//! from the geometry's bound otherwise, and a ramp's or stair's from its
//! measured flight or runs (the walking-surface service `stair-geometry`
//! and `ramp-geometry` measure with); a stated portal width also goes into
//! the request, so the geometry can admit the body through a door.
//!
//! `obstruction_depth_metres` tolerates obstacles within that distance of
//! a route space's boundary (a skirting), and `surface_gap_metres` joins
//! route spaces at most that far apart; `surface_step_metres` limits the
//! step between the floors of two joined ones, unlimited when absent. All
//! three go into the request. A block
//! inside one route space names where it lies and whether the space is too
//! narrow there, obstructed, or too low.
//!
//! With `subtract_door_swings`, the sectors the selected doors' leaves sweep
//! are obstacles on the surfaces they stand on: a body walks through its
//! own door's swing, never past another's. A door whose swing may count but
//! is unknown leaves every destination not evaluated.
//!
//! With `passing_width_metres`, `passing_length_metres` and
//! `passing_spacing_metres`, a proven route must also offer a free box that
//! size at most every `passing_spacing_metres` along it (see
//! [`crate::passing_spaces`]).
//!
//! Three-valued throughout: a destination some start reaches definitely
//! passes, one every start is proven cut off from is a finding relating the
//! elements that block it, and anything else is not evaluated. Objects whose
//! selection is undecided can only add routes or remove blocks, so they
//! leave a verdict standing only where they cannot change it.

mod measured;
#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod template;

pub(crate) use measured::RouteMeasures;

use axioval_ir::wording::Listed as _;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{LazyLock, OnceLock};

use axioval_engine::template::Template;

use axioval_engine::{
    CapabilityEvaluation, CompiledRule, LengthInterval, MeasuredInterval, NotEvaluatedReason,
    ParameterDescriptor, ParameterType, PassageAdmission, RuleCapability, RuleContext, SlopedRun,
    StretchLimit, SweptDoor, TreadFlightRequest, VerifiedWalkablePassage, VerticalConnector,
    VerticalConnectorKind, WalkabilityError, WalkabilityRequest, WalkabilityRouteOutcome,
    WalkabilityServiceHandle, WalkabilitySnapshot, WalkableStretch, WalkingSurfaceServiceHandle,
};
use axioval_ir::contract::Selector;
use axioval_ir::measured::MeasuredSelection;
use axioval_ir::{Evidence, Object, ObjectId, PropertyValue, QuantityDimension};

use crate::door_swing::Swings;
use crate::limits::{shorter, stated_shorter};
use crate::passing_spaces::{self, Ground, PassingSpaces, Spacing};
use crate::plan_area::shown;
use crate::selection::{Selection, selector_matches};
use crate::support::{Parameters, PropertyRef, Unavailable, display, finding, invalid, resolve};

/// Requires a route for a mobility profile from the start points to each
/// selected destination.
pub struct AccessibleRoute;

/// What picks the objects of one role: a rule's selector, evaluated per
/// object, or the objects a measured value's argument bound from it.
#[derive(Clone, Copy)]
enum Source<'a> {
    Selector(&'a Selector),
    Selected(&'a MeasuredSelection),
}

struct Declaration<'a> {
    route: Source<'a>,
    starts: Source<'a>,
    portals: Option<Source<'a>>,
    connectors: [(VerticalConnectorKind, Option<Source<'a>>); 3],
    obstacles: Option<Source<'a>>,
    swings: Option<Source<'a>>,
    width: f64,
    clear_height: Option<f64>,
    door_width: Option<f64>,
    ramp_width: Option<f64>,
    stair_width: Option<f64>,
    forbid_stairs: bool,
    clear_width: Option<PropertyRef<'a>>,
    passing: Option<PassingSpaces>,
    obstruction_depth: f64,
    surface_gap: f64,
    surface_step: Option<f64>,
}

fn length(parameters: &Parameters<'_>, name: &str) -> Result<Option<f64>, Unavailable> {
    match parameters.number(name)? {
        Some(value) if value <= 0.0 => Err(invalid(message!("`{name}` must be positive", name))),
        other => Ok(other),
    }
}

/// A tolerance: zero when absent, never negative.
fn tolerance(parameters: &Parameters<'_>, name: &str) -> Result<f64, Unavailable> {
    match parameters.number(name)? {
        Some(value) if !value.is_finite() || value < 0.0 => {
            Err(invalid(message!("`{name}` must not be negative", name)))
        }
        other => Ok(other.unwrap_or(0.0)),
    }
}

fn declaration(rule: &CompiledRule) -> Result<Declaration<'_>, Unavailable> {
    let parameters = Parameters(rule);
    let clear_height = length(&parameters, "clear_height_metres")?;
    let source = |name: &str| -> Result<Option<Source<'_>>, Unavailable> {
        Ok(parameters.selector(name)?.map(Source::Selector))
    };
    Ok(Declaration {
        route: Source::Selector(parameters.required_selector("route_selector")?),
        starts: Source::Selector(parameters.required_selector("start_selector")?),
        portals: source("portal_selector")?,
        connectors: [
            (VerticalConnectorKind::Lift, source("lift_selector")?),
            (VerticalConnectorKind::Ramp, source("ramp_selector")?),
            (VerticalConnectorKind::Stair, source("stair_selector")?),
        ],
        obstacles: source("obstacle_selector")?,
        swings: source("subtract_door_swings")?,
        width: length(&parameters, "width_metres")?
            .ok_or_else(|| invalid("parameter `width_metres` is required"))?,
        clear_height,
        door_width: length(&parameters, "door_width_metres")?,
        ramp_width: length(&parameters, "ramp_width_metres")?,
        stair_width: length(&parameters, "stair_width_metres")?,
        forbid_stairs: parameters.boolean("forbid_stairs")?.unwrap_or(true),
        clear_width: parameters.property("clear_width_property")?,
        passing: PassingSpaces::parse(&parameters, clear_height)?,
        obstruction_depth: tolerance(&parameters, "obstruction_depth_metres")?,
        surface_gap: tolerance(&parameters, "surface_gap_metres")?,
        surface_step: match parameters.number("surface_step_metres")? {
            None => None,
            Some(_) => Some(tolerance(&parameters, "surface_step_metres")?),
        },
    })
}

/// The capability's parameter descriptor.
pub(crate) fn parameters() -> Vec<ParameterDescriptor> {
    let mut parameters = vec![
        ParameterDescriptor::required("route_selector", ParameterType::Selector),
        ParameterDescriptor::required("start_selector", ParameterType::Selector),
        ParameterDescriptor::optional("portal_selector", ParameterType::Selector),
        ParameterDescriptor::optional("lift_selector", ParameterType::Selector),
        ParameterDescriptor::optional("ramp_selector", ParameterType::Selector),
        ParameterDescriptor::optional("stair_selector", ParameterType::Selector),
        ParameterDescriptor::optional("obstacle_selector", ParameterType::Selector),
        ParameterDescriptor::optional("subtract_door_swings", ParameterType::Selector),
        ParameterDescriptor::required("width_metres", ParameterType::Number),
        ParameterDescriptor::optional("clear_height_metres", ParameterType::Number),
        ParameterDescriptor::optional("door_width_metres", ParameterType::Number),
        ParameterDescriptor::optional("ramp_width_metres", ParameterType::Number),
        ParameterDescriptor::optional("stair_width_metres", ParameterType::Number),
        ParameterDescriptor::optional("forbid_stairs", ParameterType::Boolean),
        ParameterDescriptor::optional("clear_width_property", ParameterType::PropertyReference),
        ParameterDescriptor::optional("obstruction_depth_metres", ParameterType::Number),
        ParameterDescriptor::optional("surface_gap_metres", ParameterType::Number),
        ParameterDescriptor::optional("surface_step_metres", ParameterType::Number),
    ];
    parameters.extend(passing_spaces::parameters());
    parameters
}

static TEMPLATE: LazyLock<Template> = LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

/// The parameters asking for passing spaces, routed over the whole level.
const PASSING: [&str; 4] = [
    "passing_width_metres",
    "passing_length_metres",
    "passing_spacing_metres",
    "passing_reach_metres",
];

impl RuleCapability for AccessibleRoute {
    /// The bodies of its destinations and of the routes, starts, portals,
    /// connectors, obstacles and doors its selectors pick, through the
    /// walkability, walking-surface and object-frame services (#448). Passing
    /// spaces are routed over the whole level, so a rule stating a
    /// `passing_…` parameter may ask anything.
    fn geometry_reach(&self, rule: &axioval_engine::CompiledRule) -> axioval_engine::GeometryReach {
        if PASSING.iter().any(|name| crate::reach::states(rule, name)) {
            return axioval_engine::GeometryReach::Unbounded;
        }
        crate::reach::selected(
            rule,
            &[
                "route_selector",
                "start_selector",
                "portal_selector",
                "lift_selector",
                "ramp_selector",
                "stair_selector",
                "obstacle_selector",
                "subtract_door_swings",
            ],
            crate::reach::of![
                WalkabilityServiceHandle,
                WalkingSurfaceServiceHandle,
                ObjectFrameServiceHandle
            ],
        )
    }

    fn id(&self) -> &'static str {
        TEMPLATE.id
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

/// Checks the rule parameters `route_verdicts` names, as the rule states
/// them: the declaration the capability refused, in its order and words.
///
/// # Errors
///
/// An invalid declaration.
pub(crate) fn check_arguments(
    stated: &BTreeMap<String, axioval_ir::contract::ParameterValue>,
) -> Result<(), Unavailable> {
    let rule = crate::light_area::synthesised(stated.clone());
    declaration(&rule).map(|_| ())
}

/// `declared` with the selections a measured value's arguments bound in
/// place of the stated rule's stand-ins.
fn bound<'a>(
    mut declared: Declaration<'a>,
    call: &'a axioval_ir::measured::MeasuredCall,
) -> Declaration<'a> {
    let selected = |key: &str| match call.argument(key) {
        Some(axioval_ir::measured::MeasuredArgument::Objects(selection)) => {
            Some(Source::Selected(selection.as_ref()))
        }
        _ => None,
    };
    if let Some(route) = selected("route_selector") {
        declared.route = route;
    }
    if let Some(starts) = selected("start_selector") {
        declared.starts = starts;
    }
    declared.portals = selected("portal_selector");
    declared.connectors = [
        (VerticalConnectorKind::Lift, selected("lift_selector")),
        (VerticalConnectorKind::Ramp, selected("ramp_selector")),
        (VerticalConnectorKind::Stair, selected("stair_selector")),
    ];
    declared.obstacles = selected("obstacle_selector");
    declared.swings = selected("subtract_door_swings");
    declared
}

/// What a rule's walk reads once for all its destinations: the scene it
/// selected and the walkability snapshot taken for its profile.
pub(crate) struct Walked {
    scene: Scene,
    snapshot: WalkabilitySnapshot,
    passed: OnceLock<Passed>,
}

/// The scene and snapshot of `declared` for `destinations`, as the
/// capability took them before judging any destination.
fn walked(
    context: &RuleContext<'_>,
    declared: &Declaration<'_>,
    destinations: &[&Object],
) -> Result<Walked, Unavailable> {
    let Some(service) = context.services.get::<WalkabilityServiceHandle>() else {
        return Err((
            NotEvaluatedReason::MissingService,
            "walkability service is not registered".into(),
        ));
    };
    let scene = Scene::select(context, declared, destinations)?;
    let request = scene.request(declared)?;
    let snapshot = service.snapshot(&request).map_err(|error| {
        (
            error_reason(&error),
            message!("no walkability snapshot: {error}", error),
        )
    })?;
    Ok(Walked {
        scene,
        snapshot,
        passed: OnceLock::new(),
    })
}

impl Walked {
    fn judge<'a>(
        &'a self,
        context: &'a RuleContext<'a>,
        declared: &'a Declaration<'a>,
    ) -> Judge<'a> {
        Judge {
            context,
            declared,
            scene: &self.scene,
            snapshot: &self.snapshot,
            passed: self
                .passed
                .get_or_init(|| Passed::new(declared, &self.scene, &self.snapshot)),
        }
    }
}

fn error_reason(error: &WalkabilityError) -> NotEvaluatedReason {
    match error {
        WalkabilityError::Unavailable(_) | WalkabilityError::ObjectUnavailable => {
            NotEvaluatedReason::BackendUnavailable
        }
        WalkabilityError::IncompleteEvidence => NotEvaluatedReason::IncompleteEvidence,
        WalkabilityError::InvalidMinimumWidth
        | WalkabilityError::ConflictingConnector
        | WalkabilityError::InvalidStatedClearWidth => NotEvaluatedReason::InvalidDeclaration,
        _ => NotEvaluatedReason::InvalidEvidence,
    }
}

/// The objects a selector picks, and those it cannot decide with why.
#[derive(Default)]
struct Picked {
    decided: BTreeSet<ObjectId>,
    undecided: BTreeMap<ObjectId, String>,
}

impl Picked {
    fn select(context: &RuleContext<'_>, source: Option<Source<'_>>) -> Self {
        let mut picked = Self::default();
        let selector = match source {
            None => return picked,
            Some(Source::Selector(selector)) => selector,
            Some(Source::Selected(selected)) => {
                picked.decided.clone_from(&selected.matched);
                for object in &selected.undecided {
                    let why = selected.reasons.get(object).map_or_else(
                        || "its selection is undecided".to_owned(),
                        |(_, why)| why.clone(),
                    );
                    picked.undecided.insert(object.clone(), why);
                }
                return picked;
            }
        };
        for object in context.project.objects() {
            match selector_matches(context, selector, object, &mut Vec::new()) {
                Selection::Match => {
                    picked.decided.insert(object.id.clone());
                }
                Selection::NoMatch => {}
                Selection::NotEvaluated(_, message) => {
                    picked.undecided.insert(object.id.clone(), message);
                }
            }
        }
        picked
    }

    fn all(&self) -> impl Iterator<Item = &ObjectId> {
        self.decided.iter().chain(self.undecided.keys())
    }

    fn contains(&self, id: &ObjectId) -> bool {
        self.decided.contains(id) || self.undecided.contains_key(id)
    }
}

/// A clear width as the source states it.
enum Stated {
    Known(f64, Vec<Evidence>),
    Absent,
    Unknown(String),
}

/// A connector's width as its measured flight or runs show it.
enum Measured {
    Width(MeasuredInterval, Evidence),
    Unknown(String),
}

/// Everything the rule selected, and the widths it read or measured.
struct Scene {
    route: Picked,
    starts: Picked,
    portals: Picked,
    connectors: BTreeMap<ObjectId, (VerticalConnectorKind, Option<String>)>,
    obstacles: Vec<ObjectId>,
    swept: Vec<SweptDoor>,
    destinations: BTreeSet<ObjectId>,
    widths: BTreeMap<ObjectId, Stated>,
    measured: BTreeMap<ObjectId, Measured>,
}

impl Scene {
    fn select(
        context: &RuleContext<'_>,
        declared: &Declaration<'_>,
        destinations: &[&Object],
    ) -> Result<Self, Unavailable> {
        let obstacles = Picked::select(context, declared.obstacles);
        if let Some((object, why)) = obstacles.undecided.iter().next() {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "whether {object} is an obstacle is undecided: {why}",
                    object,
                    why
                ),
            ));
        }
        let swings = match declared.swings {
            Some(Source::Selected(doors)) => Swings::of_selection(context, doors),
            Some(Source::Selector(selector)) => Swings::select(context, Some(selector))?,
            None => Swings::default(),
        };
        if let Some(why) = swings.undecided() {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                message!("the door swings are not all known: {why}", why),
            ));
        }
        let mut connectors = BTreeMap::new();
        for (kind, selector) in declared.connectors {
            let picked = Picked::select(context, selector);
            for (object, undecided) in picked
                .decided
                .into_iter()
                .map(|object| (object, None))
                .chain(
                    picked
                        .undecided
                        .into_iter()
                        .map(|(object, why)| (object, Some(why))),
                )
            {
                if let Some((other, _)) = connectors.insert(object.clone(), (kind, undecided))
                    && other != kind
                {
                    return Err(invalid(message!(
                        "{object} is selected as both a {other} and a {kind}",
                        object,
                        other = other.as_str(),
                        kind = kind.as_str()
                    )));
                }
            }
        }
        let mut scene = Self {
            route: Picked::select(context, Some(declared.route)),
            starts: Picked::select(context, Some(declared.starts)),
            portals: Picked::select(context, declared.portals),
            connectors,
            obstacles: obstacles.decided.into_iter().collect(),
            swept: swings.sure,
            destinations: destinations
                .iter()
                .map(|object| object.id.clone())
                .collect(),
            widths: BTreeMap::new(),
            measured: BTreeMap::new(),
        };
        if scene.starts.decided.is_empty() && scene.starts.undecided.is_empty() {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                "the start selector selects no start point".into(),
            ));
        }
        if let Some(property) = declared.clear_width {
            let objects: BTreeMap<&ObjectId, &Object> = context
                .project
                .objects()
                .map(|object| (&object.id, object))
                .collect();
            let measured: Vec<ObjectId> = scene
                .portals
                .all()
                .cloned()
                .chain(scene.connectors.keys().cloned())
                .collect();
            for id in measured {
                let stated = match objects.get(&id) {
                    Some(object) => read_width(context, object, property),
                    None => Stated::Unknown(message!("{id} is not in the project", id)),
                };
                scene.widths.insert(id, stated);
            }
        }
        scene.measure_connectors(context, declared);
        Ok(scene)
    }

    /// Measures each ramp or stair with a minimum and no stated width, as
    /// `ramp-geometry` and `stair-geometry` measure it; only an exact
    /// absence moves on to the geometry.
    fn measure_connectors(&mut self, context: &RuleContext<'_>, declared: &Declaration<'_>) {
        let stairs = context.services.get::<WalkingSurfaceServiceHandle>();
        for (object, (kind, _)) in &self.connectors {
            let required = match kind {
                VerticalConnectorKind::Lift => None,
                VerticalConnectorKind::Ramp => declared.ramp_width,
                VerticalConnectorKind::Stair if declared.forbid_stairs => None,
                VerticalConnectorKind::Stair => declared.stair_width,
            };
            if required.is_none()
                || matches!(
                    self.widths.get(object),
                    Some(Stated::Known(..) | Stated::Unknown(_))
                )
            {
                continue;
            }
            let measured = match stairs {
                Some(stairs) => measure_width(stairs, object, *kind),
                None => Measured::Unknown("the walking-surface service is not registered".into()),
            };
            self.measured.insert(object.clone(), measured);
        }
    }

    fn request(&self, declared: &Declaration<'_>) -> Result<WalkabilityRequest, Unavailable> {
        let entrances: Vec<ObjectId> = self.portals.all().cloned().collect();
        let surfaces: Vec<ObjectId> = self
            .route
            .all()
            .chain(self.starts.all())
            .chain(&self.destinations)
            .filter(|object| !self.portals.contains(object))
            .cloned()
            .collect();
        let band = declared
            .clear_height
            .map(|height| LengthInterval::try_new(0.0, height))
            .transpose()
            .map_err(|error| invalid(message!("clear height: {error}", error)))?;
        let stated: Vec<(ObjectId, f64)> = self
            .widths
            .iter()
            .filter(|(object, _)| self.portals.contains(object))
            .filter_map(|(object, stated)| match stated {
                Stated::Known(metres, _) => Some((object.clone(), *metres)),
                _ => None,
            })
            .collect();
        WalkabilityRequest::try_new(
            surfaces,
            entrances,
            self.obstacles.clone(),
            declared.width,
            band,
            true,
            false,
        )
        .and_then(|request| {
            request.with_connectors(
                self.connectors
                    .iter()
                    .map(|(object, (kind, _))| VerticalConnector::new(object.clone(), *kind))
                    .collect(),
            )
        })
        .and_then(|request| request.with_stated_clear_widths(stated))
        .and_then(|request| request.with_swept_doors(self.swept.clone()))
        .and_then(|request| request.with_obstruction_depth(declared.obstruction_depth))
        .and_then(|request| request.with_surface_gap(declared.surface_gap))
        .and_then(|request| match declared.surface_step {
            Some(step) => request.with_surface_step(step),
            None => Ok(request),
        })
        .map_err(|error| invalid(message!("walkability request: {error}", error)))
    }
}

/// A ramp's or stair's width from its measured runs or flight: the
/// narrowest run governs a ramp, and a flight's width needs every tread's
/// sides.
fn measure_width(
    stairs: &WalkingSurfaceServiceHandle,
    object: &ObjectId,
    kind: VerticalConnectorKind,
) -> Measured {
    let measured = match kind {
        VerticalConnectorKind::Stair => stairs
            .measure_tread_flight(&TreadFlightRequest::new(object.clone()))
            .map(|flight| {
                flight.width().map_or_else(
                    || {
                        Measured::Unknown(
                            "a tread fills no rectangle along the walking direction".into(),
                        )
                    },
                    |width| Measured::Width(width, flight.evidence().clone()),
                )
            }),
        VerticalConnectorKind::Ramp => stairs.measure_sloped_runs(object).map(|surface| {
            let widths: Option<Vec<MeasuredInterval>> =
                surface.runs().iter().map(SlopedRun::width).collect();
            let narrowest = widths.and_then(|widths| {
                let lower = widths
                    .iter()
                    .map(MeasuredInterval::lower)
                    .reduce(f64::min)?;
                let upper = widths
                    .iter()
                    .map(MeasuredInterval::upper)
                    .reduce(f64::min)?;
                MeasuredInterval::try_new(lower, upper).ok()
            });
            narrowest.map_or_else(
                || Measured::Unknown("a run fills no rectangle along its slope".into()),
                |width| Measured::Width(width, surface.evidence().clone()),
            )
        }),
        VerticalConnectorKind::Lift => return Measured::Unknown("a lift has no width".into()),
    };
    measured.unwrap_or_else(|error| Measured::Unknown(error.to_string()))
}

/// A clear width read from `property`: a length, stated or absent.
fn read_width(context: &RuleContext<'_>, object: &Object, property: PropertyRef<'_>) -> Stated {
    match resolve(context, object, property) {
        Ok(resolved) => match resolved.value() {
            None => Stated::Absent,
            Some(PropertyValue::Quantity {
                value,
                dimension: QuantityDimension::Length,
            }) if value.is_finite() && *value > 0.0 => Stated::Known(*value, resolved.evidence()),
            Some(other) => Stated::Unknown(message!(
                "{property} of {object} is {other}, not a positive length",
                property,
                object = object.id,
                other = display(Some(other))
            )),
        },
        Err((_, message)) => Stated::Unknown(message!(
            "{property} of {object} cannot be read: {message}",
            property,
            object = object.id,
            message
        )),
    }
}

/// Why one element stops or may stop a route.
#[derive(Clone)]
struct Judgement {
    admission: PassageAdmission,
    element: Option<ObjectId>,
    reason: Option<String>,
    evidence: Vec<Evidence>,
    stairs_only: bool,
    /// Other objects the block depends on (the obstacles at a stretch).
    others: Vec<ObjectId>,
}

impl Judgement {
    fn admitted() -> Self {
        Self {
            admission: PassageAdmission::Admitted,
            element: None,
            reason: None,
            evidence: Vec::new(),
            stairs_only: false,
            others: Vec::new(),
        }
    }

    fn worst(self, other: Self) -> Self {
        let rank = |admission: PassageAdmission| match admission {
            PassageAdmission::Admitted => 0,
            PassageAdmission::Undecided => 1,
            PassageAdmission::Refused => 2,
        };
        if rank(other.admission) > rank(self.admission) {
            other
        } else {
            self
        }
    }
}

enum Verdict {
    Reachable,
    Blocked(Vec<Judgement>),
    /// Every proven route lacks passing spaces: per start, the message and
    /// evidence.
    Crowded(Vec<(ObjectId, String, Vec<Evidence>)>),
    Undecided(NotEvaluatedReason, String),
}

struct Judge<'a> {
    context: &'a RuleContext<'a>,
    declared: &'a Declaration<'a>,
    scene: &'a Scene,
    snapshot: &'a WalkabilitySnapshot,
    passed: &'a Passed,
}

/// What is judged once of a snapshot's passages for every start and
/// destination of the rule (#552).
struct Passed {
    /// Per passage, its judgement between two ends it does not touch.
    judged: Vec<Judgement>,
    /// Per passage, the objects of its regions that only an end of a route
    /// among them may cross: judged again for a route from or to one.
    ends: Vec<Vec<ObjectId>>,
    /// Each portal's crossings, by their numbers.
    crossings: BTreeMap<ObjectId, Vec<usize>>,
}

fn metres(value: f64) -> String {
    shown(value, value)
}

/// The objects of the regions `passage` joins.
fn joined<'s>(
    snapshot: &'s WalkabilitySnapshot,
    passage: &VerifiedWalkablePassage,
) -> Vec<&'s ObjectId> {
    let (a, b) = passage.endpoints();
    let regions = snapshot.regions();
    [a, b]
        .into_iter()
        .filter_map(|id| regions.binary_search_by(|region| region.id().cmp(id)).ok())
        .flat_map(|region| regions[region].objects())
        .collect()
}

impl Passed {
    fn new(declared: &Declaration<'_>, scene: &Scene, snapshot: &WalkabilitySnapshot) -> Self {
        let judging = Judging { declared, scene };
        let mut passed = Self {
            judged: Vec::with_capacity(snapshot.passages().len()),
            ends: Vec::with_capacity(snapshot.passages().len()),
            crossings: BTreeMap::new(),
        };
        for (number, passage) in snapshot.passages().iter().enumerate() {
            let objects = joined(snapshot, passage);
            passed.judged.push(judging.judge(passage, &objects, None));
            let refused = |object: &&ObjectId| {
                judging.transit(object, None).admission != PassageAdmission::Admitted
            };
            passed
                .ends
                .push(objects.into_iter().filter(refused).cloned().collect());
            if let Some(portal) = passage.portal() {
                passed
                    .crossings
                    .entry(portal.clone())
                    .or_default()
                    .push(number);
            }
        }
        passed
    }
}

/// How the scene of a rule stands to one passage.
struct Judging<'a> {
    declared: &'a Declaration<'a>,
    scene: &'a Scene,
}

/// Whether a passage measured `width` wide is narrower than `required`.
fn narrower(width: &LengthInterval, required: f64) -> Option<bool> {
    shorter((width.lower_metres(), width.upper_metres()), required)
}

impl Judging<'_> {
    /// Whether a route between `ends` may use `passage`, which joins the
    /// regions of `objects`.
    fn judge(
        &self,
        passage: &VerifiedWalkablePassage,
        objects: &[&ObjectId],
        ends: Option<(&ObjectId, &ObjectId)>,
    ) -> Judgement {
        let mut judged = self.step(passage);
        for object in objects {
            judged = judged.worst(self.transit(object, ends));
        }
        if let Some(portal) = passage.portal() {
            judged = judged.worst(self.portal(portal, passage));
        }
        if let Some(connector) = passage.connector() {
            judged = judged.worst(self.connector(connector));
        }
        judged
    }

    /// Whether the step a passage takes between two floors is one the rule
    /// allows; the backend already keeps a body from taking a higher one, so
    /// this names it.
    fn step(&self, passage: &VerifiedWalkablePassage) -> Judgement {
        let (Some(step), Some(allowed)) = (passage.step(), self.declared.surface_step) else {
            return Judgement::admitted();
        };
        if passage.clear_width().upper_metres() > 0.0 {
            return Judgement::admitted();
        }
        let [one, other] = step.surfaces();
        Judgement {
            admission: PassageAdmission::Refused,
            element: Some(one.clone()),
            reason: Some(message!(
                "the floors of {one} and {other} lie {height_metres} m apart in height, more than the {allowed} m step allowed",
                one,
                other,
                height_metres = metres(step.height_metres()),
                allowed = metres(allowed)
            )),
            evidence: vec![passage.evidence().clone()],
            stairs_only: false,
            others: vec![other.clone()],
        }
    }

    /// Whether a route between `ends` may cross `object`'s region.
    fn transit(&self, object: &ObjectId, ends: Option<(&ObjectId, &ObjectId)>) -> Judgement {
        let scene = self.scene;
        if ends.is_some_and(|(from, to)| object == from || object == to)
            || scene.route.decided.contains(object)
            || scene.portals.decided.contains(object)
        {
            return Judgement::admitted();
        }
        let why = scene
            .route
            .undecided
            .get(object)
            .or_else(|| scene.portals.undecided.get(object));
        match why {
            Some(why) => Judgement {
                admission: PassageAdmission::Undecided,
                element: Some(object.clone()),
                reason: Some(message!(
                    "whether {object} is on the route is undecided: {why}",
                    object,
                    why
                )),
                evidence: Vec::new(),
                stairs_only: false,
                others: Vec::new(),
            },
            None => Judgement {
                admission: PassageAdmission::Refused,
                element: Some(object.clone()),
                reason: Some(message!("{object} is not a route space", object)),
                evidence: Vec::new(),
                stairs_only: false,
                others: Vec::new(),
            },
        }
    }

    /// Whether a portal is wide enough for `door_width_metres`.
    fn portal(&self, portal: &ObjectId, crossing: &VerifiedWalkablePassage) -> Judgement {
        let Some(required) = self.declared.door_width else {
            return Judgement::admitted();
        };
        let judged = |admission, reason: Option<String>, evidence| Judgement {
            admission,
            element: Some(portal.clone()),
            reason,
            evidence,
            stairs_only: false,
            others: Vec::new(),
        };
        let bound = crossing.clear_width();
        match self.scene.widths.get(portal) {
            Some(Stated::Known(stated, evidence)) if stated_shorter(*stated, required) => judged(
                PassageAdmission::Refused,
                Some(message!(
                    "{portal} states a clear width of {stated} m, less than the {required} m required",
                    portal,
                    stated = metres(*stated),
                    required = metres(required)
                )),
                evidence.clone(),
            ),
            _ if narrower(&bound, required) == Some(true) => judged(
                PassageAdmission::Refused,
                Some(message!(
                    "{portal} is at most {upper_metres} m wide in the geometry, less than the {required} m required",
                    portal,
                    upper_metres = metres(bound.upper_metres()),
                    required = metres(required)
                )),
                vec![crossing.evidence().clone()],
            ),
            Some(Stated::Known(..)) => Judgement::admitted(),
            _ if narrower(&bound, required) == Some(false) => Judgement::admitted(),
            Some(Stated::Unknown(why)) => judged(
                PassageAdmission::Undecided,
                Some(message!(
                    "the clear width of {portal} is unknown: {why}",
                    portal,
                    why
                )),
                Vec::new(),
            ),
            _ => judged(
                PassageAdmission::Undecided,
                Some(message!(
                    "{portal} states no clear width, and the geometry bounds it only from above",
                    portal
                )),
                Vec::new(),
            ),
        }
    }

    /// Whether a connector stating no clear width is wide enough by its
    /// measured flight or runs.
    fn measured(&self, object: &ObjectId, kind: VerticalConnectorKind, required: f64) -> Judgement {
        let judged = |admission, reason: String, evidence| Judgement {
            admission,
            element: Some(object.clone()),
            reason: Some(reason),
            evidence,
            stairs_only: false,
            others: Vec::new(),
        };
        let kind = kind.as_str();
        match self.scene.measured.get(object) {
            Some(Measured::Width(width, evidence))
                if shorter((width.lower(), width.upper()), required) == Some(true) =>
            {
                judged(
                    PassageAdmission::Refused,
                    message!(
                        "{kind} {object} is at most {width} m wide in the geometry, less than the {required} m required",
                        kind,
                        object,
                        width = metres(width.upper()),
                        required = metres(required)
                    ),
                    vec![evidence.clone()],
                )
            }
            Some(Measured::Width(width, _))
                if shorter((width.lower(), width.upper()), required) == Some(false) =>
            {
                Judgement::admitted()
            }
            Some(Measured::Width(width, _)) => judged(
                PassageAdmission::Undecided,
                message!(
                    "{kind} {object} is {width} m wide in the geometry, which does not decide the {required} m required",
                    kind,
                    object,
                    width = shown(width.lower(), width.upper()),
                    required = metres(required)
                ),
                Vec::new(),
            ),
            Some(Measured::Unknown(why)) => judged(
                PassageAdmission::Undecided,
                message!(
                    "{kind} {object} states no clear width to compare with {required} m, and its width is not measured: {why}",
                    kind,
                    object,
                    required = metres(required),
                    why
                ),
                Vec::new(),
            ),
            None => judged(
                PassageAdmission::Undecided,
                message!(
                    "{kind} {object} states no clear width to compare with {required} m",
                    kind,
                    object,
                    required = metres(required)
                ),
                Vec::new(),
            ),
        }
    }

    /// Whether a connector may be climbed.
    fn connector(&self, connector: &VerticalConnector) -> Judgement {
        let object = connector.object();
        let kind = connector.kind();
        let judged = |admission, reason: String, evidence, stairs_only| Judgement {
            admission,
            element: Some(object.clone()),
            reason: Some(reason),
            evidence,
            stairs_only,
            others: Vec::new(),
        };
        if kind == VerticalConnectorKind::Stair && self.declared.forbid_stairs {
            return judged(
                PassageAdmission::Refused,
                message!("{object} is a stair, which the route may not use", object),
                Vec::new(),
                true,
            );
        }
        let required = match kind {
            VerticalConnectorKind::Lift => None,
            VerticalConnectorKind::Ramp => self.declared.ramp_width,
            VerticalConnectorKind::Stair => self.declared.stair_width,
        };
        let mut result = Judgement::admitted();
        if let Some(required) = required {
            result = match self.scene.widths.get(object) {
                Some(Stated::Known(stated, evidence)) if stated_shorter(*stated, required) => {
                    judged(
                        PassageAdmission::Refused,
                        message!(
                            "{kind} {object} states a clear width of {stated} m, less than the {required} m required",
                            kind = kind.as_str(),
                            object,
                            stated = metres(*stated),
                            required = metres(required)
                        ),
                        evidence.clone(),
                        false,
                    )
                }
                Some(Stated::Known(..)) => Judgement::admitted(),
                Some(Stated::Unknown(why)) => judged(
                    PassageAdmission::Undecided,
                    message!("the clear width of {object} is unknown: {why}", object, why),
                    Vec::new(),
                    false,
                ),
                Some(Stated::Absent) | None => self.measured(object, kind, required),
            };
        }
        if let Some((_, Some(why))) = self.scene.connectors.get(object) {
            result = result.worst(judged(
                PassageAdmission::Undecided,
                message!(
                    "whether {object} is a {kind} is undecided: {why}",
                    object,
                    kind = kind.as_str(),
                    why
                ),
                Vec::new(),
                false,
            ));
        }
        result
    }
}

impl Judge<'_> {
    fn judging(&self) -> Judging<'_> {
        Judging {
            declared: self.declared,
            scene: self.scene,
        }
    }

    /// Whether a route between `from` and `to` may use `passage`, one of the
    /// snapshot's.
    fn judge(
        &self,
        passage: &VerifiedWalkablePassage,
        from: &ObjectId,
        to: &ObjectId,
    ) -> Cow<'_, Judgement> {
        if let Some(number) = self.snapshot.passages().element_offset(passage)
            && !self.passed.ends[number]
                .iter()
                .any(|object| object == from || object == to)
        {
            return Cow::Borrowed(&self.passed.judged[number]);
        }
        let objects = joined(self.snapshot, passage);
        Cow::Owned(self.judging().judge(passage, &objects, Some((from, to))))
    }

    /// How an endpoint that is itself a portal stands: its own crossing is
    /// not on the route between its faces, so it is judged here.
    ///
    /// With `hoped`, a crossing whose walk was left untried for the budget
    /// counts as proven.
    fn endpoint(
        &self,
        object: &ObjectId,
        (from, to): (&ObjectId, &ObjectId),
        hoped: bool,
    ) -> Judgement {
        if !self.scene.portals.contains(object) {
            return Judgement::admitted();
        }
        let crossings: Vec<&VerifiedWalkablePassage> = self
            .passed
            .crossings
            .get(object)
            .into_iter()
            .flatten()
            .map(|number| &self.snapshot.passages()[*number])
            .collect();
        let width = self.declared.width;
        let mut judged = Judgement::admitted();
        for crossing in &crossings {
            let bound = crossing.clear_width();
            let step = self.judging().step(crossing);
            let own = if step.admission == PassageAdmission::Refused {
                step
            } else if narrower(&bound, width) == Some(true) {
                Judgement {
                    admission: PassageAdmission::Refused,
                    element: Some(object.clone()),
                    reason: Some(message!(
                        "{object} is at most {upper_metres} m wide, less than the {width} m body",
                        object,
                        upper_metres = metres(bound.upper_metres()),
                        width = metres(width)
                    )),
                    evidence: vec![crossing.evidence().clone()],
                    stairs_only: false,
                    others: Vec::new(),
                }
            } else if narrower(&bound, width) != Some(false) && !(hoped && crossing.is_untried()) {
                Judgement {
                    admission: PassageAdmission::Undecided,
                    element: Some(object.clone()),
                    reason: Some(message!(
                        "the body's passage through {object} is not proven",
                        object
                    )),
                    evidence: Vec::new(),
                    stairs_only: false,
                    others: Vec::new(),
                }
            } else {
                Judgement::admitted()
            };
            judged = judged
                .worst(own)
                .worst(self.judge(crossing, from, to).into_owned());
        }
        if crossings.is_empty() {
            judged = Judgement {
                admission: PassageAdmission::Undecided,
                element: Some(object.clone()),
                reason: Some(message!("{object} has no crossing to pass through", object)),
                evidence: Vec::new(),
                stairs_only: false,
                others: Vec::new(),
            };
        }
        judged
    }

    #[allow(clippy::too_many_lines)]
    fn destination(&self, destination: &ObjectId) -> Verdict {
        let scene = self.scene;
        let mut blocked: Vec<Judgement> = Vec::new();
        let mut undecided: BTreeSet<String> = BTreeSet::new();
        let mut open = false;
        let mut told = false;
        let mut limited = false;
        let mut spacing_reason = NotEvaluatedReason::IncompleteEvidence;
        let mut spacing_open: BTreeSet<String> = BTreeSet::new();
        let mut crowded = Vec::new();
        let mut unread: BTreeSet<&ObjectId> = BTreeSet::new();
        let starts = scene
            .starts
            .decided
            .iter()
            .map(|start| (start, None))
            .chain(
                scene
                    .starts
                    .undecided
                    .iter()
                    .map(|(start, why)| (start, Some(why))),
            );
        for (start, why) in starts {
            let ends = self
                .endpoint(start, (start, destination), false)
                .worst(self.endpoint(destination, (start, destination), false));
            if ends.admission == PassageAdmission::Refused {
                blocked.push(ends);
                continue;
            }
            let admit = |passage: &VerifiedWalkablePassage| {
                self.judge(passage, start, destination).admission
            };
            let outcome = if start == destination {
                Ok(WalkabilityRouteOutcome::Reachable(Vec::new()))
            } else {
                self.snapshot
                    .route_between_admitting(start, destination, admit)
            };
            match outcome {
                Ok(WalkabilityRouteOutcome::Reachable(_))
                    if why.is_none() && ends.admission == PassageAdmission::Admitted =>
                {
                    match self.spacing(start, destination) {
                        Spacing::Met => return Verdict::Reachable,
                        // The proven route lacks them, but another one over
                        // an undecided surface may have them.
                        Spacing::Missed(message, _)
                            if self.may_use(start, destination, admit, &mut unread) =>
                        {
                            spacing_open.insert(message);
                        }
                        Spacing::Missed(message, evidence) => {
                            crowded.push((start.clone(), message, evidence));
                        }
                        Spacing::Unknown(reason, message) => {
                            spacing_reason = reason;
                            spacing_open.insert(message);
                        }
                    }
                }
                Ok(
                    WalkabilityRouteOutcome::Reachable(_) | WalkabilityRouteOutcome::Indeterminate,
                ) => {
                    open = true;
                    limited |= why.is_none() && self.awaits_walks(start, destination, admit);
                    undecided.extend(
                        self.snapshot
                            .doubts_between(start, destination, admit)
                            .unwrap_or_default()
                            .into_iter()
                            .map(str::to_owned),
                    );
                    self.may_use(start, destination, admit, &mut unread);
                    if let Some(why) = why {
                        undecided.insert(message!(
                            "whether {start} is a start is undecided: {why}",
                            start,
                            why
                        ));
                    }
                    if let Some(reason) = ends.reason {
                        undecided.insert(reason);
                    }
                    // A passage no end of a route changes the judgement of
                    // is judged alike from every start.
                    let first = !std::mem::replace(&mut told, true);
                    for (passage, ends) in self.snapshot.passages().iter().zip(&self.passed.ends) {
                        if !first && ends.is_empty() {
                            continue;
                        }
                        let judged = self.judge(passage, start, destination);
                        if judged.admission == PassageAdmission::Undecided
                            && let Some(reason) = &judged.reason
                            && !undecided.contains(reason)
                        {
                            undecided.insert(reason.clone());
                        }
                    }
                }
                Ok(WalkabilityRouteOutcome::Unreachable) => {
                    match self.snapshot.blocking_passages(start, destination, admit) {
                        Ok(passages) => {
                            for passage in passages {
                                blocked.push(self.blocking(passage, start, destination));
                            }
                        }
                        Err(error) => {
                            return Verdict::Undecided(error_reason(&error), error.to_string());
                        }
                    }
                }
                Err(error) => {
                    return Verdict::Undecided(
                        error_reason(&error),
                        message!(
                            "no route from {start} to {destination}: {error}",
                            start,
                            destination,
                            error
                        ),
                    );
                }
            }
        }
        if open {
            let mut message = message!(
                "no route from a start to {destination} is proven for a body {width} m wide, and none is ruled out",
                destination,
                width = metres(self.declared.width)
            );
            undecided.extend(spacing_open);
            let surfaces = self.snapshot.undecided_surfaces();
            let (hanging, possible): (Vec<&ObjectId>, Vec<&ObjectId>) = self
                .snapshot
                .possible_obstacles()
                .iter()
                .partition(|object| surfaces.contains_key(*object));
            unread.extend(hanging);
            undecided.extend(self.unread(&unread));
            if !possible.is_empty() {
                undecided.insert(message!(
                    "{possible} could not be measured and may obstruct within {possible_2} bound",
                    possible = possible
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .listed(", "),
                    possible_2 = if possible.len() == 1 { "its" } else { "their" }
                ));
            }
            if !undecided.is_empty() {
                axioval_ir::wording::append(
                    &mut message,
                    &message!(
                        ": {causes}",
                        causes = undecided.into_iter().collect::<Vec<_>>().listed("; ")
                    ),
                );
            }
            // The budget alone keeps a route from being proven: a limit, not
            // missing evidence.
            let reason = if limited {
                NotEvaluatedReason::ResourceLimit
            } else {
                NotEvaluatedReason::IncompleteEvidence
            };
            return Verdict::Undecided(reason, message);
        }
        if !spacing_open.is_empty() {
            spacing_open.extend(self.unread(&unread));
            return Verdict::Undecided(
                spacing_reason,
                message!(
                    "a route to {destination} is proven, but not its passing spaces: {into_iter}",
                    destination,
                    into_iter = spacing_open.into_iter().collect::<Vec<_>>().listed("; ")
                ),
            );
        }
        if !crowded.is_empty() {
            return Verdict::Crowded(crowded);
        }
        Verdict::Blocked(blocked)
    }

    /// Whether a route from `start` to `destination` would be proven if every
    /// walk left untried for the backend's budget were.
    fn awaits_walks(
        &self,
        start: &ObjectId,
        destination: &ObjectId,
        admit: impl Fn(&VerifiedWalkablePassage) -> PassageAdmission,
    ) -> bool {
        let ends = (start, destination);
        self.snapshot
            .awaits_untried_walks(start, destination, admit)
            .unwrap_or(false)
            && self
                .endpoint(start, ends, true)
                .worst(self.endpoint(destination, ends, true))
                .admission
                == PassageAdmission::Admitted
    }

    /// Adds to `found` the surfaces a route from `start` to `destination`
    /// could use whose floor is not known exactly; whether there are any.
    fn may_use<'s>(
        &'s self,
        start: &ObjectId,
        destination: &ObjectId,
        admit: impl Fn(&VerifiedWalkablePassage) -> PassageAdmission,
        found: &mut BTreeSet<&'s ObjectId>,
    ) -> bool {
        let surfaces = self
            .snapshot
            .undecided_surfaces_between(start, destination, admit)
            .unwrap_or_default();
        let any = !surfaces.is_empty();
        found.extend(surfaces);
        any
    }

    /// Names each of `surfaces` with why its floor is not known exactly.
    fn unread(&self, surfaces: &BTreeSet<&ObjectId>) -> Vec<String> {
        surfaces
            .iter()
            .filter_map(|surface| {
                let reason = self.snapshot.undecided_surfaces().get(*surface)?;
                Some(message!(
                    "a route may use or be obstructed by {surface}, which is not decided: {reason}",
                    surface,
                    reason
                ))
            })
            .collect()
    }

    /// Whether the proven route from `start` has its passing spaces.
    fn spacing(&self, start: &ObjectId, destination: &ObjectId) -> Spacing {
        let Some(passing) = &self.declared.passing else {
            return Spacing::Met;
        };
        if start == destination {
            return Spacing::Met;
        }
        let services = match passing_spaces::Services::of(self.context) {
            Ok(services) => services,
            Err((reason, message)) => return Spacing::Unknown(reason, message),
        };
        let scene = self.scene;
        let spaces: BTreeSet<ObjectId> = scene
            .route
            .decided
            .iter()
            .chain([start, destination])
            .filter(|object| !scene.portals.contains(object))
            .cloned()
            .collect();
        let ground = Ground {
            spaces: &spaces,
            portals: &scene.portals.decided,
            obstacles: &scene.obstacles,
            swept: &scene.swept,
            body: self.declared.width,
        };
        passing_spaces::judge(passing, &services, &ground, start, destination)
    }

    /// Why `passage` blocks: its own judgement, or its width.
    fn blocking(
        &self,
        passage: &VerifiedWalkablePassage,
        from: &ObjectId,
        to: &ObjectId,
    ) -> Judgement {
        let judged = self.judge(passage, from, to);
        if judged.admission == PassageAdmission::Refused {
            return judged.into_owned();
        }
        if let Some(stretch) = passage.stretch() {
            return Judgement {
                admission: PassageAdmission::Refused,
                element: Some(stretch.surface().clone()),
                reason: Some(self.stretch_reason(stretch)),
                evidence: vec![passage.evidence().clone()],
                stairs_only: false,
                others: stretch.obstacles().to_vec(),
            };
        }
        let element = passage
            .portal()
            .or_else(|| passage.connector().map(VerticalConnector::object))
            .cloned();
        Judgement {
            admission: PassageAdmission::Refused,
            reason: Some(message!(
                "{element} is at most {upper_metres} m wide, less than the {width} m body",
                element = element
                    .as_ref()
                    .map_or_else(|| "a passage".to_owned(), ToString::to_string),
                upper_metres = metres(passage.clear_width().upper_metres()),
                width = metres(self.declared.width)
            )),
            element,
            evidence: vec![passage.evidence().clone()],
            stairs_only: false,
            others: Vec::new(),
        }
    }

    /// Where and why a stretch of one route space stops the body.
    fn stretch_reason(&self, stretch: &WalkableStretch) -> String {
        let surface = stretch.surface();
        // Reported in model coordinates (#372).
        let [x, y, z] = crate::support::local_origin(self.context, &surface.source)
            .point_to_model(stretch.at());
        let at = message!(
            "({metres}, {metres_2}, {metres_3})",
            metres = metres(x),
            metres_2 = metres(y),
            metres_3 = metres(z)
        );
        let listed = || {
            stretch
                .obstacles()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .listed(", ")
        };
        let body = metres(self.declared.width);
        match stretch.limit() {
            StretchLimit::Narrow => {
                message!(
                    "{surface} is too narrow near {at} for a body {body} m wide",
                    surface,
                    at,
                    body
                )
            }
            StretchLimit::Obstructed if stretch.obstacles().is_empty() => {
                message!(
                    "{surface} is obstructed near {at} for a body {body} m wide",
                    surface,
                    at,
                    body
                )
            }
            StretchLimit::Obstructed => message!(
                "{surface} is obstructed near {at} for a body {body} m wide by {listed}",
                surface,
                at,
                body,
                listed = listed()
            ),
            StretchLimit::Low => {
                let under = if stretch.obstacles().is_empty() {
                    "overhead obstacles".to_owned()
                } else {
                    listed()
                };
                let headroom = stretch.headroom().map_or_else(
                    || "is below the clear height".to_owned(),
                    |headroom| {
                        message!(
                            "is {upper_metres} m",
                            upper_metres = shown(headroom.lower_metres(), headroom.upper_metres())
                        )
                    },
                );
                message!(
                    "{surface} is too low near {at} for a body {body} m wide: the headroom under {under} {headroom}",
                    surface,
                    at,
                    body,
                    under,
                    headroom
                )
            }
        }
    }

    /// The finding for a destination whose every proven route lacks
    /// passing spaces.
    fn crowded(
        &self,
        rule: &CompiledRule,
        destination: &ObjectId,
        missed: Vec<(ObjectId, String, Vec<Evidence>)>,
    ) -> axioval_ir::Finding {
        let mut evidence = vec![self.snapshot.evidence().clone()];
        let mut related = Vec::new();
        let mut messages = Vec::new();
        for (start, message, cited) in missed {
            related.push(start);
            messages.push(message);
            evidence.extend(cited);
        }
        finding(
            rule,
            destination,
            message!(
                "no route to {destination} has its passing spaces: {messages}",
                destination,
                messages = messages.listed("; ")
            ),
            evidence,
            related,
        )
    }

    fn finding(
        &self,
        rule: &CompiledRule,
        destination: &ObjectId,
        blocked: Vec<Judgement>,
    ) -> axioval_ir::Finding {
        let mut evidence = vec![self.snapshot.evidence().clone()];
        let mut related = BTreeSet::new();
        let mut reasons = BTreeSet::new();
        let stairs_only = !blocked.is_empty() && blocked.iter().all(|judged| judged.stairs_only);
        for judged in blocked {
            evidence.extend(judged.evidence);
            related.extend(judged.element);
            related.extend(judged.others);
            reasons.extend(judged.reason);
        }
        let message = if reasons.is_empty() {
            message!(
                "no route space connects {destination} to a start",
                destination
            )
        } else if stairs_only {
            message!(
                "{destination} is connected to the starts by stairs only: {related}",
                destination,
                related = related
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .listed(", ")
            )
        } else {
            message!(
                "no accessible route reaches {destination} for a body {width} m wide: {into_iter}",
                destination,
                width = metres(self.declared.width),
                into_iter = reasons.into_iter().collect::<Vec<_>>().listed("; ")
            )
        };
        finding(
            rule,
            destination,
            message,
            evidence,
            related.into_iter().collect(),
        )
    }
}
