//! Values the engine measures from geometry services and answers as the
//! reserved property set [`axioval_ir::MEASURED_SET`].
//!
//! Each value is an interval sure to hold the exact value, and its evidence
//! is exact exactly when the measurement states so: the service's evidence
//! for what the engine measures itself, the [`provider::Measurement`]
//! variant for built-in code. Exactness is never inferred from a point: a
//! tessellation may measure a point too. An exact point is a quantity (or
//! a number); anything else is a [`PropertyValue::Measured`], with exact
//! evidence when the interval holds only the rounding of exact arithmetic.
//! Arithmetic over measured values (sums, differences, shares) rounds
//! outward. A missing service is a fact of the run, never of the object.
//!
//! Two names take parameters after the name, `;`-separated `key=value`
//! pairs: `bottom_above_level;path=<steps>` and
//! `boundary_area;kind=<kind>[;plane=<metres>]`. `level_height` is stated by
//! the source, not measured, and is answered by the host's resolver.

use axioval_ir::wording::Listed as _;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Arc, LazyLock, Mutex};

use axioval_ir::{
    Evidence, MEASURED_AREA, MEASURED_BOTTOM, MEASURED_BOTTOM_ABOVE_LEVEL, MEASURED_BOUNDARY_AREA,
    MEASURED_EXTENT_X, MEASURED_EXTENT_Y, MEASURED_EXTENT_Z, MEASURED_LEVEL_HEIGHT, MEASURED_SET,
    MEASURED_TOP, MEASURED_VOLUME, MEASURED_X, MEASURED_Y, MEASURED_Z, ObjectId, Project, Property,
    PropertyValue, QuantityDimension,
};

mod alignment;
mod angles;
mod areas;
mod clearance;
pub(crate) mod documents;
pub(crate) mod domain;
pub(crate) mod elements;
pub(crate) mod faces;
pub(crate) mod layers;
mod levels;
mod own_axes;
mod profile;
pub(crate) mod provider;
mod scan;
mod section;
mod sight_distance;
mod space;
mod surface;
mod terrain;
pub(crate) mod terrain_gap;
pub(crate) mod terrain_volume;

use own_axes::BodyAxis;

use axioval_ir::measured::{
    ANGLE_TO, BEARING, CROSS_FALL, EXTENT, GRADIENT_DIRECTION, INCLINATION, LENGTH,
    MeasuredArgument, MeasuredCall, MeasuredSelection, PERIMETER, SKEW, SLOPE, SLOPE_ALONG,
    THICKNESS,
};

use crate::ServiceRegistry;
use crate::boundary_coverage::{
    BoundaryCoverageRequest, BoundaryCoverageServiceHandle, BoundaryPlacement,
};
use crate::concepts::TypeHierarchyServiceHandle;
use crate::coordinate_system::CoordinateSystemServiceHandle;
use crate::free_space::MetricDirection;
use crate::object_frame::ObjectFrameServiceHandle;
use crate::path::PathSegment;
use crate::plan_area::PlanAreaServiceHandle;
use crate::plan_span::{PlanRectangle, PlanSpanServiceHandle};
use crate::properties::{
    CompletePropertyAbsenceEvidence, PropertyRequest, PropertyResolution, PropertyResolutionError,
    PropertyResolutionServiceHandle, ResolvedProperty,
};
use crate::proximity::ProximityServiceHandle;
use crate::relationships::{
    AbsentEndPolicy, RelationshipSelectionError, RelationshipSelectionServiceHandle,
};
use crate::space::SpaceServiceHandle;
use crate::vertical_extent::{SurfaceFace, VerticalExtentServiceHandle};
use crate::walking_surface::WalkingSurfaceServiceHandle;

/// A measured name, parsed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MeasuredName {
    /// A name without parameters.
    Plain(&'static str),
    /// The bottom above the one level the path reaches.
    BottomAboveLevel(Vec<PathSegment>),
    /// The summed area of the space boundaries against the elements `kind`
    /// names: source kinds, or those a selector picked.
    BoundaryArea { kind: MeasuredArgument, plane: f64 },
    /// A slope, fall or tilt, measured from a face's normals or an axis.
    Surface(MeasuredCall),
    /// An angle to other objects or a bearing, with the path's steps.
    Angle(MeasuredCall, Vec<PathSegment>),
    /// A clearance: headroom, clearance below, clear width or height.
    Clearance(MeasuredCall),
    /// A space-validation aspect of a space or storey.
    Space(MeasuredCall),
    /// Where an object's level stands among its source's levels.
    Level(MeasuredCall),
    /// An area, share or coverage of the object.
    Area(MeasuredCall),
    /// A dimension of the body: an extent, length, thickness or perimeter.
    Dimension(MeasuredCall),
    /// A position along an alignment, or a parameter of it there.
    Alignment(MeasuredCall),
    /// A section across an alignment, or a clearance envelope swept along
    /// it.
    Section(MeasuredCall),
    /// A value along a station range of an alignment.
    Profile(MeasuredCall),
    /// The available sight distance along an alignment.
    SightDistance(MeasuredCall),
    /// A height above the terrain, or the mean terrain height.
    Terrain(MeasuredCall),
    /// How the body lies to the scanned surface of a point cloud.
    Scan(MeasuredCall),
    /// A value a registered provider measures.
    Provided(MeasuredCall),
}

/// Why a plan value of an object whose footprint is empty, such as an
/// opening's, is not evaluated: it has no body in plan, which is not an
/// area of nothing (#502).
const NO_FOOTPRINT: &str = "has no plan footprint (no body)";

/// The names without parameters the engine measures itself.
const CORE: &[&str] = &[
    MEASURED_AREA,
    MEASURED_BOTTOM,
    MEASURED_EXTENT_X,
    MEASURED_EXTENT_Y,
    MEASURED_EXTENT_Z,
    MEASURED_LEVEL_HEIGHT,
    MEASURED_TOP,
    MEASURED_VOLUME,
    MEASURED_X,
    MEASURED_Y,
    MEASURED_Z,
];

/// Whether the engine measures `name` itself, rather than a provider.
pub(crate) fn measured_by_core(name: &str) -> bool {
    CORE.contains(&name)
        || [
            MEASURED_BOTTOM_ABOVE_LEVEL,
            MEASURED_BOUNDARY_AREA,
            SLOPE,
            SLOPE_ALONG,
            CROSS_FALL,
            INCLINATION,
            GRADIENT_DIRECTION,
            ANGLE_TO,
            BEARING,
            SKEW,
            EXTENT,
            LENGTH,
            THICKNESS,
            PERIMETER,
        ]
        .contains(&name)
        || clearance::NAMES.contains(&name)
        || space::NAMES.contains(&name)
        || levels::NAMES.contains(&name)
        || areas::NAMES.contains(&name)
        || alignment::NAMES.contains(&name)
        || section::NAMES.contains(&name)
        || profile::NAMES.contains(&name)
        || sight_distance::NAMES.contains(&name)
        || terrain::NAMES.contains(&name)
        || scan::NAMES.contains(&name)
}

/// Parses a name in the measured set through the registry
/// ([`axioval_ir::measured`]), or says why it is none. A name naming a rule
/// parameter or the anchor (`@name`) is none here: only the rule reading
/// it binds one ([`MeasuredValues::read_bound_batch`]).
pub(crate) fn parse(name: &str) -> Result<MeasuredName, String> {
    let call = axioval_ir::measured::parse(name).map_err(|error| error.to_string())?;
    if let Some((key, argument)) = call.references().next() {
        return Err(message!(
            "`{call}` parameter `{key}`: `{written}` names a rule parameter, which only a rule's own expression binds",
            call = call.name(),
            key,
            written = argument.written().unwrap_or_default()
        ));
    }
    of_call(call)
}

/// The engine's form of a call whose every argument is bound.
fn of_call(call: MeasuredCall) -> Result<MeasuredName, String> {
    call.check_parameters().map_err(|error| error.to_string())?;
    Ok(match call.descriptor.name {
        MEASURED_BOTTOM_ABOVE_LEVEL => {
            let Some(MeasuredArgument::Path(steps)) = call.argument("path") else {
                return Err("`bottom_above_level` needs `path`".into());
            };
            MeasuredName::BottomAboveLevel(
                steps
                    .iter()
                    .map(|step| PathSegment::parse(step))
                    .collect::<Result<_, _>>()?,
            )
        }
        MEASURED_BOUNDARY_AREA => {
            let Some(
                kind @ (MeasuredArgument::SourceKind(_)
                | MeasuredArgument::Objects(_)
                | MeasuredArgument::Parameter(_)
                | MeasuredArgument::Anchor),
            ) = call.argument("kind")
            else {
                return Err("`boundary_area` needs `kind`".into());
            };
            let Some(MeasuredArgument::Length(plane)) = call.argument("plane") else {
                return Err("`boundary_area` needs `plane`".into());
            };
            MeasuredName::BoundaryArea {
                kind: kind.clone(),
                plane: *plane,
            }
        }
        SLOPE | SLOPE_ALONG | CROSS_FALL | INCLINATION | GRADIENT_DIRECTION => {
            MeasuredName::Surface(call)
        }
        EXTENT | THICKNESS | LENGTH | PERIMETER => MeasuredName::Dimension(call),
        name if clearance::NAMES.contains(&name) => MeasuredName::Clearance(call),
        name if space::NAMES.contains(&name) => MeasuredName::Space(call),
        name if levels::NAMES.contains(&name) => MeasuredName::Level(call),
        name if areas::NAMES.contains(&name) => MeasuredName::Area(call),
        name if alignment::NAMES.contains(&name) => MeasuredName::Alignment(call),
        name if section::NAMES.contains(&name) => MeasuredName::Section(call),
        name if profile::NAMES.contains(&name) => MeasuredName::Profile(call),
        name if sight_distance::NAMES.contains(&name) => MeasuredName::SightDistance(call),
        name if terrain::NAMES.contains(&name) => {
            terrain::validate(&call)?;
            MeasuredName::Terrain(call)
        }
        name if scan::NAMES.contains(&name) => {
            scan::validate(&call)?;
            MeasuredName::Scan(call)
        }
        ANGLE_TO | BEARING | SKEW => {
            let steps = match call.argument("path") {
                Some(MeasuredArgument::Path(steps)) => steps
                    .iter()
                    .map(|step| PathSegment::parse(step))
                    .collect::<Result<_, _>>()?,
                _ => Vec::new(),
            };
            MeasuredName::Angle(call, steps)
        }
        name if CORE.contains(&name) => MeasuredName::Plain(name),
        _ => MeasuredName::Provided(call),
    })
}

/// The measured value `name` (with its parameters) of `object`, measured
/// with the geometry services in `services` as a run would, outside a run:
/// for a host previewing a value or a test comparing one with a
/// capability's judgement. `project` holds the objects a path may reach.
///
/// # Errors
///
/// As a run's property resolution: an unknown or malformed name, a missing
/// service, or a measurement that cannot be made.
pub fn measured_value(
    services: &ServiceRegistry,
    project: &Project,
    object: &ObjectId,
    name: &str,
) -> Result<PropertyResolution, PropertyResolutionError> {
    let host = services.get::<PropertyResolutionServiceHandle>();
    let request = PropertyRequest::try_new(object.clone(), Some(MEASURED_SET.to_owned()), name)?;
    Measures::of(services, host, project).resolve(&request)
}

/// `minuend - subtrahend` as an interval holding the exact difference.
pub(crate) fn rounded_difference(minuend: f64, subtrahend: f64) -> (f64, f64) {
    let rounded = minuend - subtrahend;
    let back = rounded - minuend;
    let error = (minuend - (rounded - back)) + (-subtrahend - back);
    if error > 0.0 {
        (rounded, rounded.next_up())
    } else if error < 0.0 {
        (rounded.next_down(), rounded)
    } else {
        (rounded, rounded)
    }
}

/// `[lower, upper]` as an interval, for sound arithmetic over measured
/// bounds.
pub(crate) fn span(lower: f64, upper: f64) -> crate::expression::Interval {
    crate::expression::Interval { lower, upper }
}

/// The bounds of a sum, difference or share of measured intervals, rounded
/// outward; an overflow is no value.
pub(crate) fn bounds(
    result: crate::expression::IntervalResult,
) -> Result<(f64, f64), PropertyResolutionError> {
    result
        .map(|interval| (interval.lower, interval.upper))
        .map_err(|_| PropertyResolutionError::InvalidValue)
}

/// One measured value of one object as the run's resolver answers a
/// request for it, without the request binding a property resolution
/// carries: the same value and evidence ([`MeasuredValues`]).
#[derive(Clone, Debug, PartialEq)]
pub enum MeasuredRead {
    /// The value, the evidence it cites, and how far the measurement states
    /// the rounding of its coordinates may move it
    /// ([`Property::rounding`](axioval_ir::Property::rounding)).
    Value(PropertyValue, Option<Evidence>, Option<f64>),
    /// No value, known exactly, and the evidence of its absence.
    Absent(Evidence),
}

/// The run's measured values, read directly: what the run's resolver
/// answers for a request in the measured set (`axioval:measured`), the very
/// same measurement, value and evidence, for many objects at once, without
/// building a request and a resolution per object.
///
/// Every run installs one beside its resolver, sharing its measurements
/// (and the run's [`MeasuredMemo`](provider::MeasuredMemo)). A template
/// reads a value that is one measured read through it; anything else goes
/// through property resolution.
#[derive(Clone)]
pub struct MeasuredValues(Measures);

impl MeasuredValues {
    /// The measured values of `project`'s objects as `services` measure
    /// them, `level_height` stated by the resolver `services` hold: what
    /// [`measured_value`] reads, for a host or a test reading values outside
    /// a run as a run reads them. A run installs its own.
    #[must_use]
    pub fn of(services: &ServiceRegistry, project: &Project) -> Self {
        let host = services.get::<PropertyResolutionServiceHandle>();
        Self(Measures::of(services, host, project))
    }

    /// The values `measures` answer: the run's resolver's own.
    pub(crate) fn sharing(measures: &Measures) -> Self {
        Self(measures.clone())
    }

    /// The measured value `name` (with its parameters, as a request in
    /// the measured set names it) of each of `objects`, one answer per
    /// object in order: each exactly the value and evidence the run's
    /// resolver answers for that request, or its refusal. A provider
    /// measures every object through its batch entry point.
    #[must_use]
    pub fn read_batch(
        &self,
        name: &str,
        objects: &[&ObjectId],
    ) -> Vec<Result<MeasuredRead, PropertyResolutionError>> {
        self.0.read_batch(name, objects)
    }

    /// The measured value `call` of each of `objects`, its every argument
    /// bound from the reading rule's parameters ([`MeasuredCall::bind`]),
    /// as `written` by the rule (`shelf_length;doors=@door_selector`), the
    /// name its evidence carries: one answer per object in order, each the
    /// value and evidence a read of `written` would answer with those
    /// arguments, and what the measurement was made against
    /// ([`provider::Citation`]). Each is measured once per run for the
    /// object, the name and the bound arguments
    /// ([`MeasuredMemo`](provider::MeasuredMemo)).
    #[must_use]
    pub fn read_bound_batch(
        &self,
        written: &str,
        call: &MeasuredCall,
        objects: &[&ObjectId],
    ) -> Vec<Result<BoundRead, PropertyResolutionError>> {
        self.0
            .read_prepared(&PreparedRead::of(written, call), objects)
    }

    /// [`Self::read_bound_batch`] of a call prepared once
    /// ([`PreparedRead::of`]): what a rule reading one bound value of
    /// object after object prepares once, answering exactly what
    /// [`Self::read_bound_batch`] answers.
    #[must_use]
    pub fn read_prepared(
        &self,
        prepared: &PreparedRead,
        objects: &[&ObjectId],
    ) -> Vec<Result<BoundRead, PropertyResolutionError>> {
        self.0.read_prepared(prepared, objects)
    }

    /// [`Self::read_prepared`] of a call prepared with its anchor left
    /// ([`PreparedRead::anchored`]), the anchor bound to `anchor`: exactly
    /// what [`Self::read_bound_batch`] answers for the call so bound,
    /// without preparing it again for every anchor.
    #[must_use]
    pub fn read_anchored(
        &self,
        prepared: &PreparedRead,
        anchor: &ObjectId,
        objects: &[&ObjectId],
    ) -> Vec<Result<BoundRead, PropertyResolutionError>> {
        self.0.read_anchored(prepared, anchor, objects)
    }
}

/// A measured value's call with every reference bound, prepared to be read
/// for many objects: parsed into what measures it once, and keyed once for
/// the run's memo (each selection by its identity), so each object's read
/// builds no key of its own.
#[derive(Clone)]
pub struct PreparedRead(Arc<Prepared>);

struct Prepared {
    name: Result<MeasuredName, PropertyResolutionError>,
    key: BoundKey,
    /// A call whose anchor (`@anchor`) each read binds: the call, every
    /// other reference bound, and the keys naming the anchor.
    anchored: Option<(MeasuredCall, Vec<&'static str>)>,
}

/// The memo key of a prepared read beside the object: the name as written,
/// the bound arguments and their selections' identities, hashed once, and
/// the anchor a read bound.
#[derive(Clone, PartialEq, Eq)]
struct BoundKey {
    hash: u64,
    parts: Arc<(String, String, Vec<axioval_ir::measured::SelectionIdentity>)>,
    anchor: Option<ObjectId>,
}

impl std::hash::Hash for BoundKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
        self.anchor.hash(state);
    }
}

impl PreparedRead {
    /// `call`, written `written`, prepared: a reference left unbound or a
    /// call that does not parse is refused by every read.
    #[must_use]
    pub fn of(written: &str, call: &MeasuredCall) -> Self {
        Self::of_owned(written, call.clone())
    }

    /// [`Self::of`] of a call the caller gives up.
    #[must_use]
    pub fn of_owned(written: &str, call: MeasuredCall) -> Self {
        let key = BoundKey::of(written, &call);
        let unbound = call
            .references()
            .next()
            .map(|(key, argument)| unbound(&call, key, argument));
        let name = match unbound {
            Some(error) => Err(error),
            None => of_call(call).map_err(PropertyResolutionError::InvalidArgument),
        };
        Self(Arc::new(Prepared {
            name,
            key,
            anchored: None,
        }))
    }

    /// `call`, written `written`, every reference bound but the anchor's
    /// (`@anchor`), prepared once to be read of object after object: each
    /// read binds the anchor it is given
    /// ([`MeasuredValues::read_anchored`]) and answers what
    /// [`Self::of`] of the call so bound answers. A call naming no anchor
    /// is prepared as [`Self::of`] prepares it.
    #[must_use]
    pub fn anchored(written: &str, call: MeasuredCall) -> Self {
        let anchors: Vec<&'static str> = call
            .references()
            .filter(|(_, argument)| **argument == MeasuredArgument::Anchor)
            .map(|(key, _)| key)
            .collect();
        if anchors.is_empty()
            || call
                .references()
                .any(|(_, argument)| *argument != MeasuredArgument::Anchor)
        {
            return Self::of_owned(written, call);
        }
        let key = BoundKey::of(written, &call);
        Self(Arc::new(Prepared {
            name: Err(PropertyResolutionError::InvalidRequest),
            key,
            anchored: Some((call, anchors)),
        }))
    }
}

impl BoundKey {
    /// The key of `call`, written `written`.
    fn of(written: &str, call: &MeasuredCall) -> Self {
        use std::hash::BuildHasher;
        let (arguments, selections) = arguments_key(call);
        let parts = Arc::new((written.to_owned(), arguments, selections));
        // Hashed once per prepared read, within the process (a selection
        // hashes by its address): a fast fixed hasher, as the memo's.
        let hash = foldhash::fast::FixedState::default().hash_one(&*parts);
        Self {
            hash,
            parts,
            anchor: None,
        }
    }
}

/// The refusal of a call whose reference `key` is left unbound.
fn unbound(call: &MeasuredCall, key: &str, argument: &MeasuredArgument) -> PropertyResolutionError {
    PropertyResolutionError::InvalidArgument(message!(
        "`{call}` parameter `{key}`: `{written}` is not bound",
        call = call.name(),
        key,
        written = argument.written().unwrap_or_default()
    ))
}

/// The bound arguments of `call` in a form a memo keys by: every argument's
/// key and value, in key order, and each selection of objects by its
/// identity (the rule binds one shared selection into every value naming
/// it), so a key stays small however many objects a selector picks.
fn arguments_key(call: &MeasuredCall) -> (String, Vec<axioval_ir::measured::SelectionIdentity>) {
    use std::fmt::Write as _;
    let mut key = String::new();
    let mut selections = Vec::new();
    // Written without the formatting machinery where it can be: a key only
    // tells calls apart, each argument's kind marked in lower case (a
    // variant's own words start upper case) and a word's length given, so
    // no two arguments write alike.
    let bits = |key: &mut String, mark: char, value: f64| {
        key.push(mark);
        let _ = write!(key, "{:x}", value.to_bits());
    };
    for (name, argument) in &call.arguments {
        key.push_str(name);
        key.push('=');
        match argument {
            MeasuredArgument::Objects(selection) => {
                key.push('@');
                key.push_str(&selection.parameter);
                selections.push(axioval_ir::measured::SelectionIdentity(selection.clone()));
            }
            MeasuredArgument::Length(value) => bits(&mut key, 'l', *value),
            MeasuredArgument::Number(value) => bits(&mut key, 'n', *value),
            MeasuredArgument::Truth(value) => key.push_str(if *value { "t1" } else { "t0" }),
            MeasuredArgument::Choice(choice) => {
                key.push('c');
                key.push_str(choice);
            }
            MeasuredArgument::Text(text) | MeasuredArgument::SourceKind(text) => {
                let mark = if matches!(argument, MeasuredArgument::Text(_)) {
                    'x'
                } else {
                    's'
                };
                let _ = write!(key, "{mark}{}:", text.len());
                key.push_str(text);
            }
            other => {
                let _ = write!(key, "{other:?}");
            }
        }
        key.push(';');
    }
    (key, selections)
}

/// A measured value read with arguments bound from a rule: the value and
/// what it was measured against.
pub type BoundRead = (MeasuredRead, provider::Citation);

/// The answer a provider's measurement is. The provider states
/// exactness by the variant it answers; a `Value` states none, so it is
/// never exact, a point included.
fn answer_of(measurement: provider::Measurement) -> Answer {
    match measurement {
        provider::Measurement::Value {
            lower,
            upper,
            dimension,
            locator,
        } => Answer::Value(lower, upper, dimension, locator, false),
        provider::Measurement::Rounded {
            lower,
            upper,
            dimension,
            locator,
        } => Answer::Value(lower, upper, dimension, locator, true),
        provider::Measurement::Cited {
            lower,
            upper,
            dimension,
            locator,
            exact,
        } => Answer::Value(lower, upper, dimension, locator, exact),
        provider::Measurement::Within { measured, rounding } => {
            answer_of(*measured).within(rounding)
        }
        provider::Measurement::Absent { locator } => Answer::Absent(locator),
    }
}

/// How far, in radians, the rounding of its components may turn a direction a
/// source writes, such as a placement's axis: components of a vector of
/// length one, written as finely as coordinates are.
pub(crate) const DIRECTION_ROUNDING: f64 = 2.0 * crate::comparison::SURFACE_ROUNDING;

/// A measured answer before it becomes a property.
enum Answer {
    /// A value sure to lie in `[lower, upper]`, of a dimension (`None` for a
    /// plain number, such as a count), located, and whether its evidence is
    /// exact. Every measurement states its exactness; none is inferred from
    /// a point.
    Value(f64, f64, Option<QuantityDimension>, String, bool),
    /// An answer moved by no more than this by the rounding of what it was
    /// measured from ([`provider::Measurement::Within`]).
    Within(Box<Answer>, f64),
    Absent(String),
}

/// A value whose selection leaves objects open, asked without them and with
/// them, where each more can only move it one way; `None` where nothing is open
/// or that is not so.
fn split_by_undecided(name: &MeasuredName) -> Option<[MeasuredName; 2]> {
    let call = name.call()?;
    let key = call.descriptor.bounded_by_undecided()?;
    let Some(MeasuredArgument::Objects(selection)) = call.argument(key) else {
        return None;
    };
    if selection.undecided.is_empty() {
        return None;
    }
    let decided = |with: bool| {
        let mut picked = MeasuredSelection::clone(selection);
        let open = std::mem::take(&mut picked.undecided);
        if with {
            picked.matched.extend(open);
        }
        let mut call = call.clone();
        call.arguments
            .insert(key, MeasuredArgument::Objects(Arc::new(picked)));
        of_call(call).ok()
    };
    Some([decided(false)?, decided(true)?])
}

/// The value sure to lie where either answer or anything between them does;
/// `None` where one of them states none and the other does.
fn between(without: Answer, with: Answer) -> Option<Answer> {
    match (without, with) {
        (Answer::Within(a, own), Answer::Within(b, its)) => {
            Some(between(*a, *b)?.within(own.max(its)))
        }
        (Answer::Within(a, rounding), b) | (b, Answer::Within(a, rounding)) => {
            Some(between(*a, b)?.within(rounding))
        }
        (
            Answer::Value(low, high, dimension, locator, exact),
            Answer::Value(its_low, its_high, _, its_locator, its_exact),
        ) => Some(Answer::Value(
            low.min(its_low),
            high.max(its_high),
            dimension,
            if locator == its_locator {
                locator
            } else {
                [locator, its_locator].listed("; ")
            },
            exact && its_exact,
        )),
        (Answer::Absent(locator), Answer::Absent(_)) => Some(Answer::Absent(locator)),
        _ => None,
    }
}

impl Answer {
    /// This answer with the rounding it states.
    fn within(self, rounding: f64) -> Self {
        match self {
            Self::Value(..) if rounding.is_finite() && rounding >= 0.0 => {
                Self::Within(Box::new(self), rounding)
            }
            Self::Within(answer, _) => answer.within(rounding),
            other => other,
        }
    }
}

/// Every measured name parsed in this process, as requested. Parsing is a
/// pure function of the name (the registry's tables and the path grammar),
/// so a run reading one name of many objects, and every later run, parses
/// it once; a name that does not parse is not kept. Cleared when it holds
/// [`PARSED_LIMIT`] names, so a long-lived host never grows it unbounded.
static PARSED: LazyLock<Mutex<HashMap<String, Arc<MeasuredName>>>> = LazyLock::new(Mutex::default);

/// How many parsed names [`PARSED`] keeps at most.
const PARSED_LIMIT: usize = 4096;

/// The geometry services a run measures with, as the host registered them,
/// and the project's objects a path may reach.
#[derive(Clone, Default)]
pub(crate) struct Measures {
    vertical: Option<VerticalExtentServiceHandle>,
    plan: Option<PlanAreaServiceHandle>,
    proximity: Option<ProximityServiceHandle>,
    frames: Option<ObjectFrameServiceHandle>,
    relationships: Option<RelationshipSelectionServiceHandle>,
    boundaries: Option<BoundaryCoverageServiceHandle>,
    hierarchy: Option<TypeHierarchyServiceHandle>,
    /// The run's roles, which tell the kind a source leaves open.
    roles: Option<Arc<crate::Roles>>,
    rectangles: Option<PlanSpanServiceHandle>,
    walking: Option<WalkingSurfaceServiceHandle>,
    facades: Option<crate::facade_area::FacadeAreaServiceHandle>,
    spaces: Option<SpaceServiceHandle>,
    coordinates: Option<CoordinateSystemServiceHandle>,
    alignments: Option<crate::alignment::AlignmentServiceHandle>,
    terrain: Option<crate::terrain::TerrainServiceHandle>,
    clouds: Option<crate::point_cloud::PointCloudServiceHandle>,
    /// The local frames sources are measured in (#372).
    origins: crate::LocalOrigins,
    host: Option<PropertyResolutionServiceHandle>,
    providers: Option<(provider::Providers, ServiceRegistry)>,
    kinds: Arc<BTreeMap<ObjectId, String>>,
    /// The host's watch over the services taken above without noting
    /// them ([`ServiceRegistry::peek`]): every measured read notes all.
    watch: Option<crate::ServiceWatch>,
}

impl Measures {
    pub(crate) fn of(
        services: &ServiceRegistry,
        host: Option<&PropertyResolutionServiceHandle>,
        project: &Project,
    ) -> Self {
        Self {
            vertical: services.peek::<VerticalExtentServiceHandle>().cloned(),
            plan: services.peek::<PlanAreaServiceHandle>().cloned(),
            proximity: services.peek::<ProximityServiceHandle>().cloned(),
            frames: services.peek::<ObjectFrameServiceHandle>().cloned(),
            relationships: services
                .peek::<RelationshipSelectionServiceHandle>()
                .cloned(),
            boundaries: services.peek::<BoundaryCoverageServiceHandle>().cloned(),
            hierarchy: services.peek::<TypeHierarchyServiceHandle>().cloned(),
            roles: services.peek::<Arc<crate::Roles>>().cloned(),
            rectangles: services.peek::<PlanSpanServiceHandle>().cloned(),
            walking: services.peek::<WalkingSurfaceServiceHandle>().cloned(),
            facades: services
                .peek::<crate::facade_area::FacadeAreaServiceHandle>()
                .cloned(),
            spaces: services.peek::<SpaceServiceHandle>().cloned(),
            coordinates: services.peek::<CoordinateSystemServiceHandle>().cloned(),
            alignments: services
                .peek::<crate::alignment::AlignmentServiceHandle>()
                .cloned(),
            terrain: services
                .peek::<crate::terrain::TerrainServiceHandle>()
                .cloned(),
            clouds: services
                .peek::<crate::point_cloud::PointCloudServiceHandle>()
                .cloned(),
            origins: services
                .peek::<crate::LocalOrigins>()
                .cloned()
                .unwrap_or_default(),
            host: host.cloned(),
            providers: services
                .peek::<provider::Providers>()
                .map(|providers| (providers.clone(), services.clone())),
            kinds: Arc::new(
                project
                    .objects()
                    .map(|object| (object.id.clone(), object.kind().to_owned()))
                    .collect(),
            ),
            watch: services.watching().cloned(),
        }
    }

    /// The project and the services measured in, where a provider is
    /// registered.
    pub(crate) fn context(&self) -> Option<crate::RuleContext<'_>> {
        self.providers
            .as_ref()
            .map(|(providers, services)| crate::RuleContext {
                project: &providers.project,
                services,
            })
    }

    /// Notes on the host's watch that a built-in measured value is read,
    /// which may ask any service taken at [`Self::of`].
    fn asked(&self) {
        if let Some(watch) = &self.watch {
            watch.note_every();
        }
    }

    /// `name` parsed, once per process ([`PARSED`]).
    fn parsed(name: &str) -> Result<Arc<MeasuredName>, PropertyResolutionError> {
        if let Ok(parsed) = PARSED.lock()
            && let Some(known) = parsed.get(name)
        {
            return Ok(known.clone());
        }
        let known = Arc::new(parse(name).map_err(|_| PropertyResolutionError::InvalidRequest)?);
        if let Ok(mut parsed) = PARSED.lock() {
            if parsed.len() >= PARSED_LIMIT {
                parsed.clear();
            }
            parsed.insert(name.to_owned(), known.clone());
        }
        Ok(known)
    }

    /// Answers one request in the measured set.
    pub(crate) fn resolve(
        &self,
        request: &PropertyRequest,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        let name = Self::parsed(request.property())?;
        self.defined(&name, request.object_id())?;
        if *name == MeasuredName::Plain(MEASURED_LEVEL_HEIGHT) {
            return self.level_height(request);
        }
        Self::resolution(request, self.measure(&name, request.object_id()))
    }

    /// `level_height`, stated by the source, not measured.
    fn level_height(
        &self,
        request: &PropertyRequest,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        match &self.host {
            Some(host) => host.resolve(request),
            None => Err(PropertyResolutionError::MissingService(
                "no property-resolution service states `level_height`".into(),
            )),
        }
    }

    /// The answer to `request` as a property, or its stated absence.
    fn resolution(
        request: &PropertyRequest,
        answer: Result<Answer, PropertyResolutionError>,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        match Self::read(request.object_id(), request.property(), answer)? {
            MeasuredRead::Absent(evidence) => Ok(PropertyResolution::Absent(
                CompletePropertyAbsenceEvidence::try_new(request.clone(), evidence)?,
            )),
            MeasuredRead::Value(value, evidence, rounding) => {
                let mut property = Property::new(MEASURED_SET, request.property(), value)
                    .map_err(|_| PropertyResolutionError::InvalidRequest)?;
                property.rounding = rounding;
                property.evidence = evidence;
                Ok(PropertyResolution::Present(ResolvedProperty::try_new(
                    request.clone(),
                    property,
                )?))
            }
        }
    }

    /// The answer about `object` to a request for the measured value
    /// `name`: its value and evidence, or its stated absence.
    fn read(
        object: &ObjectId,
        name: &str,
        answer: Result<Answer, PropertyResolutionError>,
    ) -> Result<MeasuredRead, PropertyResolutionError> {
        let locate = |locator: String| {
            let mut located =
                String::with_capacity(MEASURED_SET.len() + name.len() + locator.len() + 3);
            located.push_str(MEASURED_SET);
            located.push('/');
            let start = located.len();
            located.push_str(name);
            located[start..].make_ascii_lowercase();
            located.push_str(": ");
            located.push_str(&locator);
            located
        };
        let (answer, rounding) = match answer? {
            Answer::Within(answer, rounding) => (*answer, Some(rounding)),
            answer => (answer, None),
        };
        let (lower, upper, dimension, locator, exact) = match answer {
            Answer::Value(lower, upper, dimension, locator, exact) => {
                (lower, upper, dimension, locator, exact)
            }
            // `Answer::within` never nests.
            Answer::Within(..) => return Err(PropertyResolutionError::InvalidValue),
            Answer::Absent(locator) => {
                return Ok(MeasuredRead::Absent(Evidence::exact(
                    object.source.clone(),
                    locate(locator),
                )));
            }
        };
        if !(lower.is_finite() && upper.is_finite() && lower <= upper) {
            return Err(PropertyResolutionError::InvalidValue);
        }
        let point = lower.to_bits() == upper.to_bits();
        // Exact only as the measurement states: a point measured on a
        // tessellation is as inexact as an interval.
        let value = match (point && exact, dimension) {
            (true, Some(dimension)) => PropertyValue::Quantity {
                value: lower,
                dimension,
            },
            // A whole count is an integer; any other plain number a decimal.
            #[allow(clippy::cast_possible_truncation)]
            (true, None) if lower.fract() == 0.0 && lower.abs() < 9.0e15 => {
                PropertyValue::Integer(lower as i64)
            }
            (true, None) => PropertyValue::Decimal(lower),
            (false, dimension) => PropertyValue::Measured {
                lower,
                upper,
                dimension,
            },
        };
        let mut evidence = Evidence::exact(object.source.clone(), locate(locator));
        evidence.exact = exact;
        Ok(MeasuredRead::Value(value, Some(evidence), rounding))
    }

    /// The measured value `name` of each of `objects`, read directly
    /// ([`MeasuredValues::read_batch`]).
    fn read_batch(
        &self,
        name: &str,
        objects: &[&ObjectId],
    ) -> Vec<Result<MeasuredRead, PropertyResolutionError>> {
        let refused =
            |error: PropertyResolutionError| objects.iter().map(|_| Err(error.clone())).collect();
        let parsed = match Self::parsed(name) {
            Ok(parsed) => parsed,
            Err(error) => return refused(error),
        };
        // A name no property can carry is refused as a resolution refuses it.
        if Property::new(MEASURED_SET, name, PropertyValue::Null).is_err() {
            return refused(PropertyResolutionError::InvalidRequest);
        }
        // An object the value is not defined for is refused, and never
        // reaches a provider's batch.
        if !parsed.narrow() {
            return self.read_defined(name, &parsed, objects);
        }
        let defined = self.each_defined(&parsed, objects);
        let held: Vec<&ObjectId> = objects
            .iter()
            .zip(&defined)
            .filter(|(_, defined)| defined.is_ok())
            .map(|(object, _)| *object)
            .collect();
        let mut read = self.read_defined(name, &parsed, &held).into_iter();
        defined
            .into_iter()
            .map(|defined| {
                defined?;
                read.next()
                    .unwrap_or(Err(PropertyResolutionError::ResponseRequestMismatch))
            })
            .collect()
    }

    /// [`Self::read_batch`] of objects the value is defined for.
    fn read_defined(
        &self,
        name: &str,
        parsed: &MeasuredName,
        objects: &[&ObjectId],
    ) -> Vec<Result<MeasuredRead, PropertyResolutionError>> {
        if *parsed == MeasuredName::Plain(MEASURED_LEVEL_HEIGHT) {
            return objects
                .iter()
                .map(|object| {
                    let request = PropertyRequest::try_new(
                        (*object).clone(),
                        Some(MEASURED_SET.to_owned()),
                        name,
                    )?;
                    Ok(match self.level_height(&request)? {
                        PropertyResolution::Present(resolved) => {
                            let property = resolved.into_property();
                            MeasuredRead::Value(
                                property.value,
                                property.evidence,
                                property.rounding,
                            )
                        }
                        PropertyResolution::Absent(proof) => {
                            MeasuredRead::Absent(proof.evidence().clone())
                        }
                    })
                })
                .collect();
        }
        let answers = match parsed {
            MeasuredName::Provided(call) => self.provided_batch(call, objects),
            parsed => objects
                .iter()
                .map(|object| self.measure(parsed, object))
                .collect(),
        };
        objects
            .iter()
            .zip(answers)
            .map(|(object, answer)| Self::read(object, name, answer))
            .collect()
    }

    /// The measured value `prepared` reads of each of `objects`
    /// ([`MeasuredValues::read_prepared`]).
    fn read_prepared(
        &self,
        prepared: &PreparedRead,
        objects: &[&ObjectId],
    ) -> Vec<Result<BoundRead, PropertyResolutionError>> {
        let Prepared { name, key, .. } = &*prepared.0;
        let name = match name {
            Ok(name) => name,
            Err(error) => return objects.iter().map(|_| Err(error.clone())).collect(),
        };
        self.read_named(name, key, objects)
    }

    /// The measured value `prepared` reads of each of `objects`, its anchor
    /// bound to `anchor` ([`MeasuredValues::read_anchored`]).
    fn read_anchored(
        &self,
        prepared: &PreparedRead,
        anchor: &ObjectId,
        objects: &[&ObjectId],
    ) -> Vec<Result<BoundRead, PropertyResolutionError>> {
        let Some((call, anchors)) = &prepared.0.anchored else {
            return self.read_prepared(prepared, objects);
        };
        let mut call = call.clone();
        let selection = Arc::new(MeasuredSelection::anchor(anchor.clone()));
        for key in anchors {
            if let Err(error) = call.bind(key, MeasuredArgument::Objects(Arc::clone(&selection))) {
                let error = PropertyResolutionError::InvalidArgument(error.to_string());
                return objects.iter().map(|_| Err(error.clone())).collect();
            }
        }
        let name = match of_call(call) {
            Ok(name) => name,
            Err(error) => {
                let error = PropertyResolutionError::InvalidArgument(error);
                return objects.iter().map(|_| Err(error.clone())).collect();
            }
        };
        let key = BoundKey {
            anchor: Some(anchor.clone()),
            ..prepared.0.key.clone()
        };
        self.read_named(&name, &key, objects)
    }

    /// The measured value `name` of each of `objects`, kept in the run's
    /// memo by `key` unless its provider keeps it.
    fn read_named(
        &self,
        name: &MeasuredName,
        key: &BoundKey,
        objects: &[&ObjectId],
    ) -> Vec<Result<BoundRead, PropertyResolutionError>> {
        let written = &key.parts.0;
        let answered = |name: &MeasuredName, object: &ObjectId| match name {
            MeasuredName::Provided(call) => self.provided_cited(call, object),
            name => Ok((self.measure(name, object)?, provider::Citation::default())),
        };
        let split = split_by_undecided(name);
        let measure = |object: &ObjectId| -> Result<BoundRead, PropertyResolutionError> {
            self.defined(name, object)?;
            let (answer, citation) = match &split {
                None => answered(name, object)?,
                Some([without, with]) => {
                    let (without, _) = answered(without, object)?;
                    let (with, citation) = answered(with, object)?;
                    let whole = between(without, with).ok_or_else(|| {
                        Self::unavailable(
                            written,
                            object,
                            &message!(
                                "whether there is any depends on what a selection leaves open"
                            ),
                        )
                    })?;
                    (whole, citation)
                }
            };
            Ok((Self::read(object, written, Ok(answer))?, citation))
        };
        // A provider keeping its own measurements needs no second memo.
        let memoizes = match (name, &self.providers) {
            (MeasuredName::Provided(call), Some((providers, _))) => providers
                .of(call.name())
                .is_some_and(|provider| provider.memoizes()),
            _ => false,
        };
        objects
            .iter()
            .map(|object| match &self.providers {
                Some((_, services)) if !memoizes => {
                    provider::MeasuredMemo::of(services, ((*object).clone(), key.clone()), || {
                        measure(object)
                    })
                }
                _ => measure(object),
            })
            .collect()
    }

    /// What the provider registered for `call`'s name measures of `object`,
    /// with what it cites it measured against.
    fn provided_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<(Answer, provider::Citation), PropertyResolutionError> {
        let name = call.name();
        let Some((providers, services)) = &self.providers else {
            return Err(Self::missing(name, "built-in measurement"));
        };
        let provider = providers
            .of(name)
            .ok_or_else(|| Self::missing(name, "built-in measurement"))?;
        let context = crate::RuleContext {
            project: &providers.project,
            services,
        };
        provider::measure_subject(&**provider, call, object, &context)
            .map(|(measurement, citation)| (answer_of(measurement), citation))
    }

    fn missing(name: &str, service: &str) -> PropertyResolutionError {
        PropertyResolutionError::MissingService(message!(
            "no {service} service is registered, so `{MEASURED_SET}` value `{name}` cannot be measured",
            service,
            MEASURED_SET,
            name
        ))
    }

    /// Refuses `object` where its footprint is empty: a plan value of
    /// nothing would say "none of it", where nothing was measured (#502).
    fn has_footprint(&self, name: &str, object: &ObjectId) -> Result<(), PropertyResolutionError> {
        let area = self
            .plan
            .as_ref()
            .ok_or_else(|| Self::missing(name, "plan-area"))?
            .measure_footprint(object)
            .map_err(|error| Self::unavailable(name, object, &error.to_string()))?;
        if area.upper_square_metres() <= 0.0 {
            return Err(Self::without_footprint(name, object));
        }
        Ok(())
    }

    /// The refusal of a plan value of an object without a footprint:
    /// evidence the model does not hold, as `plan_area` says it, not a
    /// service that failed.
    fn without_footprint(name: &str, object: &ObjectId) -> PropertyResolutionError {
        PropertyResolutionError::Incomplete(message!(
            "`{MEASURED_SET}` value `{name}` of {object}: it {NO_FOOTPRINT}",
            MEASURED_SET,
            name,
            object,
            NO_FOOTPRINT
        ))
    }

    fn unavailable(name: &str, object: &ObjectId, error: &str) -> PropertyResolutionError {
        PropertyResolutionError::Unavailable(message!(
            "`{MEASURED_SET}` value `{name}` of {object}: {error}",
            MEASURED_SET,
            name,
            object,
            error
        ))
    }

    fn measure(
        &self,
        name: &MeasuredName,
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        // Built-in measurements use the services taken at `of`; a provider
        // looks up its own.
        if !matches!(name, MeasuredName::Provided(_)) {
            self.asked();
        }
        match name {
            MeasuredName::Plain(name) => self.plain(name, object),
            MeasuredName::BottomAboveLevel(steps) => self.bottom_above_level(steps, object),
            MeasuredName::BoundaryArea { kind, plane } => self.boundary_area(kind, *plane, object),
            MeasuredName::Surface(call) => self.surface(call, object),
            MeasuredName::Angle(call, steps) => self.angle(call, steps, object),
            MeasuredName::Dimension(call) => self.dimension(call, object),
            MeasuredName::Clearance(call) => self.clearance(call, object),
            MeasuredName::Space(call) => self.space(call, object),
            MeasuredName::Level(call) => self.level_measure(call, object),
            MeasuredName::Area(call) => self.area_measure(call, object),
            MeasuredName::Alignment(call) => self.along_alignment(call, object),
            MeasuredName::Section(call) => self.along_section(call, object),
            MeasuredName::Profile(call) => self.along_profile(call, object),
            MeasuredName::SightDistance(call) => self.sight_distance(call, object),
            MeasuredName::Terrain(call) => self.terrain_measure(call, object),
            MeasuredName::Scan(call) => self.scan_measure(call, object),
            MeasuredName::Provided(call) => self.provided(call, object),
        }
    }

    fn plain(&self, name: &str, object: &ObjectId) -> Result<Answer, PropertyResolutionError> {
        let unavailable = |error: String| Self::unavailable(name, object, &error);
        let length = Some(QuantityDimension::Length);
        match name {
            MEASURED_BOTTOM | MEASURED_TOP | MEASURED_EXTENT_Z => {
                let extent = self
                    .vertical
                    .as_ref()
                    .ok_or_else(|| Self::missing(name, "vertical-extent"))?
                    .measure_vertical_extent(object)
                    .map_err(|error| unavailable(error.to_string()))?;
                let locator = extent.evidence().locator.clone();
                let (lower, upper) = match name {
                    MEASURED_BOTTOM => (
                        extent.bottom().lower_metres(),
                        extent.bottom().upper_metres(),
                    ),
                    MEASURED_TOP => (extent.top().lower_metres(), extent.top().upper_metres()),
                    _ => extent.height_metres(),
                };
                Ok(Answer::Value(
                    lower,
                    upper,
                    length,
                    locator,
                    extent.evidence().exact,
                ))
            }
            MEASURED_EXTENT_X | MEASURED_EXTENT_Y => {
                let axis = if name == MEASURED_EXTENT_X {
                    [1.0, 0.0, 0.0]
                } else {
                    [0.0, 1.0, 0.0]
                };
                let direction = MetricDirection::try_new(axis)
                    .map_err(|error| unavailable(error.to_string()))?;
                let extent = self
                    .vertical
                    .as_ref()
                    .ok_or_else(|| Self::missing(name, "vertical-extent"))?
                    .measure_directional_extent(object, direction)
                    .map_err(|error| unavailable(error.to_string()))?;
                let (lower, upper) = extent.length_metres();
                Ok(Answer::Value(
                    lower,
                    upper,
                    length,
                    extent.evidence().locator.clone(),
                    extent.evidence().exact,
                ))
            }
            MEASURED_X | MEASURED_Y | MEASURED_Z => self.coordinate(name, object),
            MEASURED_AREA => {
                let area = self
                    .plan
                    .as_ref()
                    .ok_or_else(|| Self::missing(name, "plan-area"))?
                    .measure_footprint(object)
                    .map_err(|error| unavailable(error.to_string()))?;
                if area.upper_square_metres() <= 0.0 {
                    return Err(Self::without_footprint(name, object));
                }
                Ok(Answer::Value(
                    area.lower_square_metres(),
                    area.upper_square_metres(),
                    Some(QuantityDimension::Area),
                    area.evidence().locator.clone(),
                    area.evidence().exact,
                ))
            }
            MEASURED_VOLUME => {
                let body = self
                    .proximity
                    .as_ref()
                    .ok_or_else(|| Self::missing(name, "proximity"))?
                    .measure_body_volume(object)
                    .map_err(|error| unavailable(error.to_string()))?;
                Ok(Answer::Value(
                    body.volume().lower_cubic_metres(),
                    body.volume().upper_cubic_metres(),
                    Some(QuantityDimension::Volume),
                    body.evidence().locator.clone(),
                    body.evidence().exact,
                ))
            }
            _ => Err(PropertyResolutionError::InvalidRequest),
        }
    }

    /// `object`'s placement frame, stated exactly, and its locator.
    fn frame(
        &self,
        name: &str,
        object: &ObjectId,
    ) -> Result<(crate::free_space::MetricFrame, String), PropertyResolutionError> {
        let frame = self
            .frames
            .as_ref()
            .ok_or_else(|| Self::missing(name, "object-frame"))?
            .object_frame(object)
            .map_err(|error| Self::unavailable(name, object, &error.to_string()))?;
        if !frame.evidence().exact {
            return Err(Self::unavailable(
                name,
                object,
                "its placement is not stated exactly",
            ));
        }
        Ok((frame.frame().clone(), frame.evidence().locator.clone()))
    }

    /// `x`, `y` or `z`: a coordinate of `object`'s placement origin, read
    /// only when stated exactly, in model coordinates.
    fn coordinate(&self, name: &str, object: &ObjectId) -> Result<Answer, PropertyResolutionError> {
        let length = Some(QuantityDimension::Length);
        // A placement is read only when stated exactly.
        let (coordinate, locator) = self.origin(name, object)?;
        let axis = match name {
            MEASURED_X => 0,
            MEASURED_Y => 1,
            _ => 2,
        };
        // In model coordinates, wherever it is measured (#372); a
        // plan position moved back by the local origin keeps its
        // exactness within that move's rounding.
        let (plan, rounding) = self
            .origins
            .of(&object.source)
            .to_model_bounded([coordinate[0], coordinate[1]]);
        let (value, rounding) = match axis {
            2 => (coordinate[2], 0.0),
            axis => (plan[axis], rounding),
        };
        let (lower, upper) = if rounding > 0.0 {
            ((value - rounding).next_down(), (value + rounding).next_up())
        } else {
            (value, value)
        };
        Ok(Answer::Value(lower, upper, length, locator, true))
    }

    /// The coordinates of `object`'s placement origin, stated exactly, in the
    /// frame its source is measured in.
    fn origin(
        &self,
        name: &str,
        object: &ObjectId,
    ) -> Result<([f64; 3], String), PropertyResolutionError> {
        let (frame, locator) = self.frame(name, object)?;
        Ok((frame.origin().coordinates_metres(), locator))
    }

    /// The direction an axis argument names for `object`: an own axis of
    /// its placement, a world axis, or a stated vector.
    fn direction(
        &self,
        name: &str,
        argument: &MeasuredArgument,
        object: &ObjectId,
    ) -> Result<MetricDirection, PropertyResolutionError> {
        let vector = match argument {
            MeasuredArgument::Vector(vector) => *vector,
            MeasuredArgument::Choice("x") => [1.0, 0.0, 0.0],
            MeasuredArgument::Choice("y") => [0.0, 1.0, 0.0],
            MeasuredArgument::Choice("z") => [0.0, 0.0, 1.0],
            MeasuredArgument::Choice(own) => {
                let (frame, _) = self.frame(name, object)?;
                match *own {
                    "own_y" => frame.forward(),
                    "own_z" => frame.up(),
                    _ => frame.right(),
                }
                .components()
            }
            _ => return Err(PropertyResolutionError::InvalidRequest),
        };
        MetricDirection::try_new(vector)
            .map_err(|error| Self::unavailable(name, object, &error.to_string()))
    }

    /// An extent, length, thickness or perimeter of `object`'s body.
    fn dimension(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = call.name();
        let unavailable = |error: String| Self::unavailable(name, object, &error);
        let length = Some(QuantityDimension::Length);
        if name == PERIMETER {
            let perimeter = self
                .plan
                .as_ref()
                .ok_or_else(|| Self::missing(name, "plan-area"))?
                .measure_footprint_perimeter(object)
                .map_err(|error| unavailable(error.to_string()))?;
            if perimeter.upper_metres() <= 0.0 {
                return Err(Self::without_footprint(name, object));
            }
            return Ok(Answer::Value(
                perimeter.lower_metres(),
                perimeter.upper_metres(),
                length,
                perimeter.evidence().locator.clone(),
                perimeter.evidence().exact,
            ));
        }
        let service = self
            .vertical
            .as_ref()
            .ok_or_else(|| Self::missing(name, "vertical-extent"))?;
        let along = |key: &str| call.argument(key);
        if name == THICKNESS {
            return self.thickness(call, object, service);
        }
        let argument = along("axis")
            .or_else(|| along("direction"))
            .ok_or(PropertyResolutionError::InvalidRequest)?;
        if let MeasuredArgument::Choice(choice) = argument
            && let Some(axis) = BodyAxis::named(choice)
        {
            let own = self.body_axis(name, axis, object)?;
            let extent = service
                .measure_directional_extent(object, own.direction)
                .map_err(|error| unavailable(error.to_string()))?;
            return Ok(own_axes::along_body(
                extent.length_metres(),
                // An extent changes by at most the diagonal per radian.
                own.turn * own.reach,
                extent.evidence(),
                &own.cited,
            ));
        }
        let direction = self.direction(name, argument, object)?;
        if name == LENGTH {
            self.axis_of_the_body(call, argument, object, direction)?;
        }
        let extent = service
            .measure_directional_extent(object, direction)
            .map_err(|error| unavailable(error.to_string()))?;
        let (lower, upper) = extent.length_metres();
        Ok(Answer::Value(
            lower,
            upper,
            length,
            extent.evidence().locator.clone(),
            extent.evidence().exact,
        ))
    }

    /// The thickness of `object`'s body along the direction or square to the
    /// face `call` names.
    fn thickness(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        service: &VerticalExtentServiceHandle,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = call.name();
        let unavailable = |error: String| Self::unavailable(name, object, &error);
        // A direction square to a face measured on a tessellation is
        // itself approximate, whatever the thickness along it.
        let mut stated = true;
        if let Some(axis) = call.choice("direction").and_then(BodyAxis::named) {
            let own = self.body_axis(name, axis, object)?;
            let thickness = service
                .measure_thickness(object, own.direction)
                .map_err(|error| unavailable(error.to_string()))?;
            return Ok(own_axes::along_body(
                (thickness.lower_metres(), thickness.upper_metres()),
                self.turned_thickness(object, &own),
                thickness.evidence(),
                &own.cited,
            ));
        }
        let direction = match (call.argument("direction"), call.choice("face")) {
            (Some(argument), _) => {
                let direction = self.direction(name, argument, object)?;
                self.axis_of_the_body(call, argument, object, direction)?;
                direction
            }
            (None, face) => {
                let face = if face == Some("bottom") {
                    SurfaceFace::Bottom
                } else {
                    SurfaceFace::Top
                };
                let normals = service
                    .measure_face_normals(object, face)
                    .map_err(|error| unavailable(error.to_string()))?;
                stated = normals.evidence().exact;
                surface::plane_normal(normals.normals())
                    .and_then(|normal| {
                        MetricDirection::try_new(normal).map_err(|error| error.to_string())
                    })
                    .map_err(unavailable)?
            }
        };
        let thickness = service
            .measure_thickness(object, direction)
            .map_err(|error| unavailable(error.to_string()))?;
        Ok(Answer::Value(
            thickness.lower_metres(),
            thickness.upper_metres(),
            Some(QuantityDimension::Length),
            thickness.evidence().locator.clone(),
            stated && thickness.evidence().exact,
        ))
    }

    /// What the provider registered for `call`'s name measures of `object`.
    fn provided(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = call.name();
        let Some((providers, services)) = &self.providers else {
            return Err(Self::missing(name, "built-in measurement"));
        };
        let provider = providers
            .of(name)
            .ok_or_else(|| Self::missing(name, "built-in measurement"))?;
        let context = crate::RuleContext {
            project: &providers.project,
            services,
        };
        if !call.descriptor.subject.is_object() {
            return provider::measure_subject(&**provider, call, object, &context)
                .map(|(measurement, _)| answer_of(measurement));
        }
        provider.measure(call, object, &context).map(answer_of)
    }

    /// What the provider registered for `call`'s name measures of each of
    /// `objects`, through its batch entry point.
    fn provided_batch(
        &self,
        call: &MeasuredCall,
        objects: &[&ObjectId],
    ) -> Vec<Result<Answer, PropertyResolutionError>> {
        let name = call.name();
        let Some((providers, services)) = &self.providers else {
            return objects
                .iter()
                .map(|_| Err(Self::missing(name, "built-in measurement")))
                .collect();
        };
        let Some(provider) = providers.of(name) else {
            return objects
                .iter()
                .map(|_| Err(Self::missing(name, "built-in measurement")))
                .collect();
        };
        let context = crate::RuleContext {
            project: &providers.project,
            services,
        };
        // A source's or the project's value is measured for each object's
        // subject; the provider keeps what it measured.
        if !call.descriptor.subject.is_object() {
            return objects
                .iter()
                .map(|object| {
                    provider::measure_subject(&**provider, call, object, &context)
                        .map(|(measurement, _)| answer_of(measurement))
                })
                .collect();
        }
        let mut answers: Vec<Result<Answer, PropertyResolutionError>> = provider
            .measure_batch(call, objects, &context)
            .into_iter()
            .map(|measured| measured.map(answer_of))
            .collect();
        // A provider answering for other objects than asked answers none.
        if answers.len() != objects.len() {
            answers = objects
                .iter()
                .map(|_| Err(PropertyResolutionError::ResponseRequestMismatch))
                .collect();
        }
        answers
    }

    /// The least-area rectangle of `object`'s footprint.
    fn rectangle(
        &self,
        name: &str,
        object: &ObjectId,
    ) -> Result<PlanRectangle, PropertyResolutionError> {
        self.rectangles
            .as_ref()
            .ok_or_else(|| Self::missing(name, "plan-span"))?
            .measure_rectangle(object)
            .map_err(|error| Self::unavailable(name, object, &error.to_string()))
    }

    /// An angle between `object` and the objects `steps` reach, or a
    /// bearing of one of its axes.
    fn angle(
        &self,
        call: &MeasuredCall,
        steps: &[PathSegment],
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = call.name();
        let unavailable = |error: String| Self::unavailable(name, object, &error);
        let answer = |value: crate::expression::Interval, locator: String, exact: bool| {
            Answer::Value(
                value.lower,
                value.upper,
                Some(QuantityDimension::PlaneAngle),
                locator,
                exact,
            )
        };
        if name == BEARING {
            let (value, locator, exact, turn) = self.bearing(call, object)?;
            return Ok(answer(value, locator, exact).within(turn));
        }
        let (reached, cited) = self.reach(name, steps, object)?;
        if reached.is_empty() {
            return Ok(Answer::Absent(message!(
                "the path reaches no object ({cited})",
                cited = cited.listed("; ")
            )));
        }
        let faces = name == ANGLE_TO && call.choice("between") == Some("face_normal");
        let mut hull: Option<crate::expression::Interval> = None;
        let mut locators = Vec::new();
        let mut exact = true;
        // How far the rounding of coordinates may turn either side.
        let mut turn = Some(0.0_f64);
        let mut turned = |own: Option<f64>, theirs: Option<f64>| {
            turn = turn
                .zip(own.zip(theirs))
                .map(|(most, (own, theirs))| most.max(own + theirs));
        };
        if faces {
            let service = self
                .vertical
                .as_ref()
                .ok_or_else(|| Self::missing(name, "vertical-extent"))?;
            let face = |of: &ObjectId| {
                service
                    .measure_face_normals(of, SurfaceFace::Top)
                    .map_err(|error| Self::unavailable(name, of, &error.to_string()))
            };
            let own = face(object)?;
            locators.push(own.evidence().locator.clone());
            exact &= own.evidence().exact;
            for other in &reached {
                let theirs = face(other)?;
                locators.push(theirs.evidence().locator.clone());
                exact &= theirs.evidence().exact;
                turned(
                    surface::turned(own.normals()),
                    surface::turned(theirs.normals()),
                );
                let value =
                    angles::between_faces(own.normals(), theirs.normals()).map_err(unavailable)?;
                hull = Some(hull.map_or(value, |hull| hull.hull(value)));
            }
        } else {
            let own = self.rectangle(name, object)?;
            locators.push(own.evidence().locator.clone());
            exact &= own.evidence().exact;
            for other in &reached {
                let theirs = self.rectangle(name, other)?;
                locators.push(theirs.evidence().locator.clone());
                exact &= theirs.evidence().exact;
                turned(
                    Some(angles::rectangle_turn(&own)),
                    Some(angles::rectangle_turn(&theirs)),
                );
                let value = if name == SKEW {
                    angles::skew(&own, &theirs)
                } else {
                    angles::between_axes(&own, &theirs)
                }
                .map_err(unavailable)?;
                hull = Some(hull.map_or(value, |hull| hull.hull(value)));
            }
        }
        let value = hull.ok_or(PropertyResolutionError::InvalidRequest)?;
        let answer = answer(value, locators.listed("; "), exact);
        Ok(match turn {
            Some(turn) => answer.within(turn),
            None => answer,
        })
    }

    /// The plan bearing of one of `object`'s axes, its locator, whether it is
    /// exact, and how far the rounding of coordinates may turn it.
    fn bearing(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<(crate::expression::Interval, String, bool, f64), PropertyResolutionError> {
        let name = call.name();
        let unavailable = |error: String| Self::unavailable(name, object, &error);
        // A placement is read only when stated exactly.
        let (direction, undirected, locator, mut exact, turn) = match call.choice("axis") {
            Some("long") => {
                let rectangle = self.rectangle(name, object)?;
                let long = rectangle.long_axis().map_err(unavailable)?;
                (
                    rectangle.axes()[long],
                    true,
                    rectangle.evidence().locator.clone(),
                    rectangle.evidence().exact,
                    angles::rectangle_turn(&rectangle),
                )
            }
            axis => {
                let (frame, locator) = self.frame(name, object)?;
                let [x, y, _] = if axis == Some("own_y") {
                    frame.forward().components()
                } else {
                    frame.right().components()
                };
                let turn = surface::turned_by(DIRECTION_ROUNDING, x.hypot(y));
                ([x, y], false, locator, true, turn)
            }
        };
        let north = if call.choice("reference") == Some("true_north") {
            let system = self
                .coordinates
                .as_ref()
                .ok_or_else(|| Self::missing(name, "coordinate-system"))?
                .coordinate_system(&object.source)
                .map_err(|error| unavailable(error.to_string()))?;
            exact &= system.evidence().exact;
            system
                .true_north()
                .ok_or_else(|| unavailable("the source states no true north".into()))?
        } else {
            [0.0, 1.0]
        };
        // A true north is a direction the source writes as it writes axes.
        let turn = if call.choice("reference") == Some("true_north") {
            turn + DIRECTION_ROUNDING
        } else {
            turn
        };
        let value = angles::bearing(direction, north, undirected).map_err(unavailable)?;
        Ok((value, locator, exact, turn))
    }

    /// A slope, fall or tilt of `object`, as an angle.
    fn surface(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = call.name();
        let unavailable = |error: String| Self::unavailable(name, object, &error);
        let angle = |value: crate::expression::Interval, locator: String, exact: bool| {
            Answer::Value(
                value.lower,
                value.upper,
                Some(QuantityDimension::PlaneAngle),
                locator,
                exact,
            )
        };
        if name == INCLINATION {
            // A placement is read only when stated exactly.
            let (frame, locator) = self.frame(name, object)?;
            let (axis, from_vertical) = match call.choice("axis") {
                Some("own_x") => (frame.right(), false),
                Some("own_y") => (frame.forward(), false),
                _ => (frame.up(), true),
            };
            let tilt = surface::inclination(axis, from_vertical).map_err(unavailable)?;
            // An axis the source states, which carries no rounding (#369).
            return Ok(angle(tilt, locator, true));
        }
        let (normals, evidence) = faces::face_normals(
            self.vertical
                .as_ref()
                .ok_or_else(|| Self::missing(name, "vertical-extent"))?,
            call,
            object,
        )
        .map_err(unavailable)?;
        let pieces = &normals[..];
        let value = match name {
            SLOPE => surface::slope(pieces),
            GRADIENT_DIRECTION => surface::gradient_direction(pieces),
            _ => {
                let key = if name == SLOPE_ALONG {
                    "direction"
                } else {
                    "axis"
                };
                let direction = match call.choice(key) {
                    Some("x") => [1.0, 0.0, 0.0],
                    Some("y") => [0.0, 1.0, 0.0],
                    Some("own_y") => self.frame(name, object)?.0.forward().components(),
                    _ => self.frame(name, object)?.0.right().components(),
                };
                let direction = surface::PlanDirection::of(direction).map_err(unavailable)?;
                if name == SLOPE_ALONG {
                    surface::slope_along(pieces, direction)
                } else {
                    surface::cross_fall(pieces, direction)
                }
            }
        }
        .map_err(unavailable)?;
        let answer = angle(value, evidence.locator, evidence.exact);
        // How far the rounding of the face's coordinates may move the angle,
        // by how steep the face is.
        let Some(turn) = surface::turned(pieces) else {
            return Ok(answer);
        };
        let steep = surface::slope(pieces).map_err(unavailable)?;
        Ok(answer.within(match name {
            SLOPE => turn,
            GRADIENT_DIRECTION => surface::turned_in_plan(turn, steep.lower),
            _ => surface::turned_along(turn, steep),
        }))
    }

    /// The objects `steps` reach from `object`, walked one after another
    /// over the whole project, `object` itself left out, and the locators
    /// the walk cites.
    fn reach(
        &self,
        name: &str,
        steps: &[PathSegment],
        object: &ObjectId,
    ) -> Result<(BTreeSet<ObjectId>, Vec<String>), PropertyResolutionError> {
        let service = self
            .relationships
            .as_ref()
            .ok_or_else(|| Self::missing(name, "relationship-selection"))?;
        let mut frontier = BTreeSet::from([object.clone()]);
        let mut cited: Vec<String> = Vec::new();
        // Built once and shared by every hop; the project's objects are
        // unique, so it is never refused.
        let universe = crate::CandidateUniverse::try_new(self.kinds.keys().cloned().collect());
        for step in steps {
            let mut reached = BTreeSet::new();
            for from in &frontier {
                let (found, evidence) = universe
                    .clone()
                    .and_then(|universe| {
                        step.walk_within(
                            service,
                            from,
                            &universe,
                            &universe,
                            step.chain(),
                            AbsentEndPolicy::Refuse,
                        )
                    })
                    .map_err(|error| match error {
                        RelationshipSelectionError::Unavailable(message) => {
                            Self::unavailable(name, object, &message)
                        }
                        RelationshipSelectionError::InvalidRequest => {
                            PropertyResolutionError::InvalidRequest
                        }
                        other => PropertyResolutionError::Incomplete(message!(
                            "`{MEASURED_SET}` value `{name}` of {object}: {other}",
                            MEASURED_SET,
                            name,
                            object,
                            other
                        )),
                    })?;
                cited.extend(evidence.iter().map(|e| e.locator.clone()));
                reached.extend(found);
            }
            reached.remove(object);
            frontier = reached;
        }
        Ok((frontier, cited))
    }

    /// The object's bottom above the elevation of the one level `steps`
    /// reach from it: the level's placement origin. No level reached is an
    /// exact absence; levels at different elevations are a conflict.
    fn bottom_above_level(
        &self,
        steps: &[PathSegment],
        object: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = MEASURED_BOTTOM_ABOVE_LEVEL;
        let (frontier, cited) = self.reach(name, steps, object)?;
        if frontier.is_empty() {
            return Ok(Answer::Absent(message!(
                "the path reaches no level ({cited})",
                cited = cited.listed("; ")
            )));
        }
        let mut elevations = Vec::new();
        for level in &frontier {
            let (origin, _) = self.origin(name, level)?;
            elevations.push((level, origin[2]));
        }
        let (first, elevation) = elevations[0];
        #[allow(clippy::float_cmp)]
        if let Some((other, _)) = elevations.iter().find(|(_, other)| *other != elevation) {
            return Err(PropertyResolutionError::Conflicting(message!(
                "the path from {object} reaches levels {first} and {other} at different elevations",
                object,
                first,
                other
            )));
        }
        let extent = self
            .vertical
            .as_ref()
            .ok_or_else(|| Self::missing(name, "vertical-extent"))?
            .measure_vertical_extent(object)
            .map_err(|error| Self::unavailable(name, object, &error.to_string()))?;
        // The difference rounds; keep the exact one inside. The level's
        // elevation is stated exactly, so the bottom's evidence decides.
        let (lower, upper) = bounds(
            span(
                extent.bottom().lower_metres(),
                extent.bottom().upper_metres(),
            )
            .minus(span(elevation, elevation)),
        )?;
        Ok(Answer::Value(
            lower,
            upper,
            Some(QuantityDimension::Length),
            format!(
                "{locator} above level {first}",
                locator = extent.evidence().locator
            ),
            extent.evidence().exact,
        ))
    }

    /// The summed area of `space`'s boundaries against elements of `kind`
    /// (or a subtype), each as its surface interval. A boundary naming no
    /// element may be of any kind, so it refuses the sum.
    fn boundary_area(
        &self,
        kind: &MeasuredArgument,
        plane: f64,
        space: &ObjectId,
    ) -> Result<Answer, PropertyResolutionError> {
        let name = MEASURED_BOUNDARY_AREA;
        let unavailable = |error: String| Self::unavailable(name, space, &error);
        let request = BoundaryCoverageRequest::try_new(space.clone(), plane)
            .map_err(|_| PropertyResolutionError::InvalidRequest)?;
        let coverage = self
            .boundaries
            .as_ref()
            .ok_or_else(|| Self::missing(name, "boundary-coverage"))?
            .measure_boundary_coverage(&request)
            .map_err(|error| unavailable(error.to_string()))?;
        // Summed outward, so the sum holds the exact one.
        let mut sum = span(0.0, 0.0);
        for boundary in coverage.boundaries() {
            let Some(element) = boundary.element() else {
                return Err(unavailable(message!(
                    "boundary {boundary} names no bounding element, so its kind is unknown",
                    boundary = boundary.boundary()
                )));
            };
            if !self.is_named(element, kind).map_err(unavailable)? {
                continue;
            }
            if let BoundaryPlacement::OnSurface { area } = boundary.placement() {
                sum = sum
                    .plus(span(area.lower_square_metres(), area.upper_square_metres()))
                    .map_err(|_| PropertyResolutionError::InvalidValue)?;
            }
        }
        Ok(Answer::Value(
            sum.lower,
            sum.upper,
            Some(QuantityDimension::Area),
            format!(
                "{locator} kind={kind}",
                locator = coverage.evidence().locator,
                kind = match kind {
                    MeasuredArgument::SourceKind(kinds) => kinds.clone(),
                    MeasuredArgument::Objects(picked) => format!("@{}", picked.parameter),
                    other => other.written().unwrap_or_default(),
                }
            ),
            coverage.evidence().exact,
        ))
    }

    /// Whether `element` is among the objects `of` names: of one of its source
    /// kinds, or picked by its selector.
    fn is_named(&self, element: &ObjectId, of: &MeasuredArgument) -> Result<bool, String> {
        match of {
            MeasuredArgument::Objects(picked) if picked.undecided.contains(element) => {
                Err(message!(
                    "whether {opening} is selected is undecided",
                    opening = element
                ))
            }
            MeasuredArgument::Objects(picked) => Ok(picked.matched.contains(element)),
            MeasuredArgument::SourceKind(kinds) => {
                for kind in kinds.split(',') {
                    if self.is_kind(element, kind.trim())? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    /// Whether `element` is of the source kind `kind`, subtypes through the
    /// source's type hierarchy.
    fn is_kind(&self, element: &ObjectId, kind: &str) -> Result<bool, String> {
        let held = self
            .kinds
            .get(element)
            .ok_or_else(|| message!("bounding element {element} is not in the project", element))?;
        if held.eq_ignore_ascii_case(kind) {
            return Ok(true);
        }
        let hierarchy = self.hierarchy.as_ref().ok_or_else(|| {
            "no type-hierarchy service is registered; subtype membership is unknown".to_owned()
        })?;
        hierarchy
            .is_a(&element.source, held, kind)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_parse_with_their_parameters() {
        assert_eq!(
            parse("Extent_Z"),
            Ok(MeasuredName::Plain(MEASURED_EXTENT_Z))
        );
        assert_eq!(
            parse("bottom_above_level;path=IfcRelContainedInSpatialStructure:backward"),
            Ok(MeasuredName::BottomAboveLevel(vec![
                PathSegment::parse("IfcRelContainedInSpatialStructure:backward").unwrap()
            ]))
        );
        assert_eq!(
            parse("boundary_area;kind=IfcWall;plane=0.01"),
            Ok(MeasuredName::BoundaryArea {
                kind: MeasuredArgument::SourceKind("IfcWall".into()),
                plane: 0.01
            })
        );
        for invalid in [
            "height",
            "bottom_above_level",
            "boundary_area;plane=0.1",
            "boundary_area;kind=IfcWall;plane=-1",
            "extent_x;path=a",
            "bottom_above_level;path=a;path=b",
        ] {
            assert!(parse(invalid).is_err(), "{invalid}");
        }
    }
}
