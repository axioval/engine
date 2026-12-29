//! What the sources' effect areas cover of an element, as measured values,
//! measured exactly as `effective-coverage` measures it: the sources and
//! blockers near the element from the plan broad phase, a source counting
//! surely only where it is picked (and, touching, surely touches), the
//! connections through doors and openings, and a source or blocker that
//! cannot be placed widening the cover.
//!
//! - `effective_reaching`: how many sources reach the element; `null`
//!   where the element states no area under `area_property`, which then
//!   is all there is to say;
//! - `effective_area`: the area the cover is a share of: the stated area,
//!   or the footprint;
//! - `effective_covered` and `effective_share`: the part covered and its
//!   share, citing the sources surely contributing and noting why it may
//!   be covered more;
//! - `effective_capacity` and `effective_unread`: the summed capacity of
//!   the sources whose effect meets the footprint, each times its
//!   multiplier, over the contributions read, and how many cannot be read;
//! - `effective_missing`, a member list: each surely contributing source
//!   stating no capacity or multiplier;
//! - `effective_ranges`, a member list of the project: each source surely
//!   picked whose own range (`range_property`) is not stated or cannot be
//!   read.
//!
//! Every argument is named as the capability names its parameter. The
//! sources' and blockers' extents, and the sources' own ranges and
//! placements, are read once per selection, the access
//! index once per declaration, and each element's measurement once per run
//! for every value reading it.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axioval_engine::rounding::of_area_share;
use axioval_engine::{
    ArgumentsKey, Citation, EffectField, MeasuredMember, MeasuredMemo, MeasuredProvider,
    Measurement, MemberValue, NotEvaluatedReason, ObjectFrameServiceHandle,
    PropertyResolutionError, RuleContext,
};
use axioval_ir::contract::ParameterValue;
use axioval_ir::measured::{MeasuredArgument, MeasuredCall, MeasuredSelection, SelectionIdentity};
use axioval_ir::{Object, ObjectId, QuantityDimension};

use super::{
    Around, Capacity, Centres, Element, Field, Fields, Mode, Multiplier, Ranges, Services, Setting,
    Unmeasured,
};
use crate::measured_kinds::{
    interval, property, refused, refused_field, resolution_error, selection,
};
use crate::near::{Candidates, bounds};
use crate::reach_disc::{self, Stated};
use crate::selection::object_by_id;
use crate::space_access::{AccessDeclaration, AccessIndex, Pick};
use crate::support::{Parameters, PropertyRef, Unavailable, invalid};

/// Measures `effective_reaching`, `effective_area`, `effective_covered`,
/// `effective_share`, `effective_capacity` and `effective_unread`, and lists
/// `effective_missing` and `effective_ranges`.
pub(crate) struct EffectMeasures;

const REACHING: &str = "effective_reaching";
const AREA: &str = "effective_area";
const COVERED: &str = "effective_covered";
const SHARE: &str = "effective_share";
const CAPACITY: &str = "effective_capacity";
const UNREAD: &str = "effective_unread";
const MISSING: &str = "effective_missing";
const RANGES: &str = "effective_ranges";

/// Checks the access declaration a call names, as the capability read it:
/// what [`AccessDeclaration::parse`] refuses, in its order and words.
///
/// # Errors
///
/// The declaration's refusal.
pub(crate) fn check_arguments(
    arguments: &std::collections::BTreeMap<String, ParameterValue>,
) -> Result<(), Unavailable> {
    let rule = crate::light_area::synthesised(arguments.clone());
    AccessDeclaration::parse(&Parameters(&rule)).map(|_| ())
}

/// The objects an `objects` argument names, as a memo keys them.
#[derive(Clone, Hash, PartialEq, Eq)]
enum Named {
    Kinds(String),
    Selection(SelectionIdentity),
}

/// The objects `key` names, borrowed where the call holds a bound
/// selection: every value of every element reads them, so they are never
/// copied or formatted for a read.
fn named<'c>(
    context: &RuleContext<'_>,
    call: &'c MeasuredCall,
    key: &str,
) -> Result<Option<(Cow<'c, MeasuredSelection>, Named)>, Unavailable> {
    match call.argument(key) {
        None => Ok(None),
        Some(MeasuredArgument::Objects(picked)) => Ok(Some((
            Cow::Borrowed(&**picked),
            Named::Selection(SelectionIdentity(picked.clone())),
        ))),
        Some(argument) => {
            let identity = Named::Kinds(format!("{argument:?}"));
            let picked = selection(context, call, key, None)
                .map_err(|error| (NotEvaluatedReason::IncompleteEvidence, error.to_string()))?;
            Ok(picked.map(|picked| (Cow::Owned(picked), identity)))
        }
    }
}

fn length(call: &MeasuredCall, key: &str) -> Option<f64> {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value) | MeasuredArgument::Number(value)) => Some(*value),
        _ => None,
    }
}

/// The bound arguments an element's measurement depends on besides its
/// sources and blockers, in this order.
const SETTING: [&str; 17] = [
    "mode",
    "range",
    "range_property",
    "touch_tolerance",
    "area_property",
    "access_path",
    "capacity_property",
    "capacity_multiplier",
    "capacity_multiplier_property",
    "door_selector",
    "opening_selector",
    "space_selector",
    "field_angle",
    "field_angle_property",
    "field_axis",
    "field_turn_property",
    "least_range",
];

/// One bound argument as a memo keys it: a number by its bits, a selection
/// by its identity. Every value of every element builds one per argument,
/// so nothing is formatted and only what the call states is copied.
#[derive(Hash, PartialEq, Eq)]
enum Keyed {
    Number(bool, u64),
    Choice(&'static str),
    Property(Option<String>, String),
    Path(Vec<String>),
    Selection(SelectionIdentity),
    Other(String),
}

impl Keyed {
    fn of(argument: &MeasuredArgument) -> Self {
        match argument {
            MeasuredArgument::Length(value) => Self::Number(true, value.to_bits()),
            MeasuredArgument::Number(value) => Self::Number(false, value.to_bits()),
            MeasuredArgument::Choice(choice) => Self::Choice(choice),
            MeasuredArgument::Property { set, name } => Self::Property(set.clone(), name.clone()),
            MeasuredArgument::Path(steps) => Self::Path(steps.clone()),
            MeasuredArgument::Objects(picked) => Self::Selection(SelectionIdentity(picked.clone())),
            other => Self::Other(format!("{other:?}")),
        }
    }
}

/// The arguments the access index is built from.
const ACCESS: &[&str] = &[
    "access_path",
    "door_selector",
    "opening_selector",
    "space_selector",
];

/// The sources and blockers a call names, their extents read once per
/// selection.
struct Placed {
    sources: Arc<Candidates>,
    blockers: Arc<Candidates>,
    /// The sources' placement points, where their effects are discs about
    /// them.
    centres: Option<Arc<Centres>>,
}

/// The range each source of a selection states under `property`, read once
/// per run.
fn ranges(
    context: &RuleContext<'_>,
    (sources, named): &(Cow<'_, MeasuredSelection>, Named),
    property: PropertyRef<'_>,
) -> Arc<Ranges> {
    #[derive(Hash, PartialEq, Eq)]
    struct Read(Named, Option<String>, String);
    let key = Read(
        named.clone(),
        property.set.map(str::to_owned),
        property.name.to_owned(),
    );
    MeasuredMemo::of(context.services, key, || {
        let mut ranges = Ranges {
            stated: BTreeMap::new(),
            unread: BTreeMap::new(),
        };
        for source in sources.matched.union(&sources.undecided) {
            let why = match reach_disc::radius(context, source, property) {
                Stated::Length(range, cited) => {
                    ranges.stated.insert(source.clone(), (range, cited));
                    continue;
                }
                Stated::Missing(_) => {
                    message!("{property} of {source} is not stated", property, source)
                }
                Stated::Unknown((_, why)) => why,
            };
            ranges
                .unread
                .insert(source.clone(), message!("{why}, so it may cover it", why));
        }
        Arc::new(ranges)
    })
}

/// The placement point of each source of a selection that has one, read
/// once per run.
fn centres(
    context: &RuleContext<'_>,
    (sources, named): &(Cow<'_, MeasuredSelection>, Named),
) -> Arc<Centres> {
    #[derive(Hash, PartialEq, Eq)]
    struct Read(Named);
    MeasuredMemo::of(context.services, Read(named.clone()), || {
        Arc::new(
            sources
                .matched
                .union(&sources.undecided)
                .filter_map(|source| {
                    let placed = reach_disc::centre(context, source).ok()?;
                    Some((source.clone(), placed))
                })
                .collect(),
        )
    })
}

/// How a call says where each source has its effect: a field of an angle about
/// an axis of its placement, turned by what it states, and not too near.
#[derive(Clone, Copy)]
struct AskedField<'c> {
    /// How far it opens, in degrees, or where each source states it.
    opening: Option<Result<f64, PropertyRef<'c>>>,
    axis: Option<&'static str>,
    turn: Option<PropertyRef<'c>>,
    from: f64,
}

impl<'c> AskedField<'c> {
    /// `None` where every source reaches all round.
    fn of(call: &'c MeasuredCall, mode: Mode) -> Result<Option<Self>, Unavailable> {
        let opening = match (
            length(call, "field_angle"),
            property(call, "field_angle_property"),
        ) {
            (Some(_), Some(_)) => {
                return Err(invalid(
                    "declare field_angle or field_angle_property, not both",
                ));
            }
            (Some(angle), None) => Some(Ok(angle)),
            (None, own) => own.map(Err),
        };
        let asked = Self {
            opening,
            axis: call.choice("field_axis"),
            turn: property(call, "field_turn_property"),
            from: length(call, "least_range").unwrap_or(0.0),
        };
        if asked.opening.is_some() != asked.axis.is_some()
            || (asked.turn.is_some() && asked.axis.is_none())
        {
            return Err(invalid(
                "a field needs its angle and its axis (`field_axis`), and only a field turns",
            ));
        }
        if asked.opening.is_none() && asked.from <= 0.0 {
            return Ok(None);
        }
        if !matches!(mode, Mode::Disc | Mode::Visible) {
            return Err(invalid(
                "a field and a least range need the mode `disc` or `visible`",
            ));
        }
        Ok(Some(asked))
    }

    /// The field of `source`, and why it is not known, where it is not.
    fn read(self, context: &RuleContext<'_>, source: &ObjectId) -> Field {
        let whole = std::f64::consts::TAU;
        let mut evidence = Vec::new();
        let Some(opening) = self.opening else {
            let field = EffectField {
                towards: None,
                opening: (whole, whole),
                from: self.from,
            };
            return Field {
                lies: field,
                evidence,
                unread: None,
            };
        };
        let mut unread = None;
        let mut stated =
            |property: PropertyRef<'_>| match reach_disc::angle(context, source, property) {
                Stated::Length(angle, cited) => {
                    evidence.extend(cited);
                    Some(angle)
                }
                Stated::Missing(_) => {
                    unread = Some(message!(
                        "{property} of {source} is not stated",
                        property,
                        source
                    ));
                    None
                }
                Stated::Unknown((_, why)) => {
                    unread = Some(why);
                    None
                }
            };
        let opening = match opening {
            Ok(degrees) => (degrees.to_radians(), degrees.to_radians()),
            Err(property) => stated(property)
                .filter(|(least, _)| *least >= 0.0)
                .unwrap_or((0.0, whole)),
        };
        let turn = match self.turn {
            None => Some((0.0, 0.0)),
            Some(property) => stated(property),
        };
        let facing = match facing(context, source, self.axis.unwrap_or("own_x")) {
            Ok((angle, cited)) => {
                evidence.push(cited);
                Some(angle)
            }
            Err(why) => {
                unread = Some(why);
                None
            }
        };
        let towards = facing
            .zip(turn)
            .map(|(facing, (least, most))| (facing + least, facing + most));
        Field {
            lies: EffectField {
                towards,
                opening,
                from: self.from,
            },
            evidence,
            unread: unread
                .map(|why| message!("{why}, so where {source} reaches is not known", why, source)),
        }
    }
}

/// Where an axis of `source`'s placement points in plan, in radians.
fn facing(
    context: &RuleContext<'_>,
    source: &ObjectId,
    axis: &str,
) -> Result<(f64, axioval_ir::Evidence), String> {
    let frames = context
        .services
        .get::<ObjectFrameServiceHandle>()
        .ok_or_else(|| message!("object-frame service is not registered"))?;
    let placed = frames
        .object_frame(source)
        .map_err(|error| crate::body_extent::frame_error(&error).1)?;
    let frame = placed.frame();
    let (own, sign) = match axis {
        "minus_x" => (frame.right(), -1.0),
        "own_y" => (frame.forward(), 1.0),
        "minus_y" => (frame.forward(), -1.0),
        "own_z" => (frame.up(), 1.0),
        "minus_z" => (frame.up(), -1.0),
        _ => (frame.right(), 1.0),
    };
    let [x, y, _] = own.components();
    if x.hypot(y) < UPRIGHT {
        return Err(message!(
            "the axis {axis} of {source} points up or down",
            axis,
            source
        ));
    }
    Ok(((sign * y).atan2(sign * x), placed.evidence().clone()))
}

/// The part of an axis that lies in plan below which it points nowhere there.
const UPRIGHT: f64 = 1.0e-3;

/// The field of each source of a selection, read once per run.
fn fields(
    context: &RuleContext<'_>,
    (sources, named): &(Cow<'_, MeasuredSelection>, Named),
    asked: AskedField<'_>,
) -> Arc<Fields> {
    #[derive(Hash, PartialEq, Eq)]
    struct Read(
        Named,
        [Option<(Option<String>, String)>; 2],
        [Option<u64>; 2],
        Option<&'static str>,
    );
    let own = |property: Option<PropertyRef<'_>>| {
        property.map(|property| (property.set.map(str::to_owned), property.name.to_owned()))
    };
    let key = Read(
        named.clone(),
        [own(asked.opening.and_then(Result::err)), own(asked.turn)],
        [
            asked.opening.and_then(Result::ok).map(f64::to_bits),
            Some(asked.from.to_bits()),
        ],
        asked.axis,
    );
    MeasuredMemo::of(context.services, key, || {
        Arc::new(
            sources
                .matched
                .union(&sources.undecided)
                .map(|source| (source.clone(), asked.read(context, source)))
                .collect(),
        )
    })
}

fn placed(
    context: &RuleContext<'_>,
    services: &Services<'_>,
    picked: &(Cow<'_, MeasuredSelection>, Named),
    blockers: Option<&(Cow<'_, MeasuredSelection>, Named)>,
    mode: Mode,
) -> Placed {
    #[derive(Hash, PartialEq, Eq)]
    struct Read(Named, Option<Named>);
    #[derive(Hash, PartialEq, Eq)]
    struct Points(Named);
    let (sources, sources_named) = picked;
    let centres = (mode == Mode::Disc).then(|| centres(context, picked));
    let source_candidates = if let Some(centres) = &centres {
        MeasuredMemo::of(context.services, Points(sources_named.clone()), || {
            Arc::new(Candidates::at_points(
                sources.matched.clone(),
                &sources.undecided,
                |source| centres.get(source).map(|(centre, _)| *centre),
            ))
        })
    } else {
        MeasuredMemo::of(context.services, Read(sources_named.clone(), None), || {
            Arc::new(
                Candidates::read(
                    services.proximity,
                    sources.matched.clone(),
                    &sources.undecided,
                )
                .0,
            )
        })
    };
    let blocker_candidates = match blockers {
        None => Arc::new(Candidates::read(services.proximity, BTreeSet::new(), &BTreeSet::new()).0),
        Some((blockers, blockers_named)) => MeasuredMemo::of(
            context.services,
            Read(blockers_named.clone(), Some(sources_named.clone())),
            || {
                // A source never blocks.
                let source = |object: &ObjectId| {
                    sources.matched.contains(object) || sources.undecided.contains(object)
                };
                let matched: BTreeSet<ObjectId> = blockers
                    .matched
                    .iter()
                    .filter(|object| !source(object))
                    .cloned()
                    .collect();
                let undecided: BTreeSet<ObjectId> = blockers
                    .undecided
                    .iter()
                    .filter(|object| !source(object))
                    .cloned()
                    .collect();
                Arc::new(Candidates::read(services.proximity, matched, &undecided).0)
            },
        ),
    };
    Placed {
        sources: source_candidates,
        blockers: blocker_candidates,
        centres,
    }
}

/// The access index a call's path, elements and spaces declare, built once
/// per run for them.
fn index(
    context: &RuleContext<'_>,
    call: &MeasuredCall,
) -> Result<Option<Arc<AccessIndex>>, Unavailable> {
    #[derive(Hash, PartialEq, Eq)]
    struct Access(ArgumentsKey);
    let Some(MeasuredArgument::Path(steps)) = call.argument("access_path") else {
        return Ok(None);
    };
    let key = Access(ArgumentsKey::of_keys(call, ACCESS));
    MeasuredMemo::of(context.services, key, || {
        let pick = |key: &str| {
            selection(context, call, key, None)
                .map_err(|error| (NotEvaluatedReason::IncompleteEvidence, error.to_string()))
        };
        let (doors, openings, spaces) = (
            pick("door_selector")?,
            pick("opening_selector")?,
            pick("space_selector")?,
        );
        let access = AccessDeclaration::of(
            steps,
            doors.as_ref().map(Pick::Selected),
            openings.as_ref().map(Pick::Selected),
            spaces.as_ref().map(Pick::Selected),
        )?;
        Ok(Arc::new(access.index(context)))
    })
    .map(Some)
}

/// Where an element's measurement is cited.
fn locator(object: &Object) -> String {
    format!("effective-coverage:{}", object.id)
}

/// What one element's measurement came to, as the values read it.
struct Summary {
    /// Where it is cited, worded once for every value reading it.
    locator: String,
    area: (f64, f64),
    area_exact: bool,
    reaching: usize,
    covered: (f64, f64),
    share: (f64, f64),
    coverage_exact: bool,
    notes: Vec<String>,
    sure: Vec<ObjectId>,
    capacity: Option<Summed>,
}

/// The summed capacity, as the values read it.
struct Summed {
    lower: f64,
    upper: f64,
    unread: usize,
    exact: bool,
    unknown: Vec<String>,
    sure: Vec<ObjectId>,
    /// Each missing value: the source, the property and whether the
    /// absence was read exactly.
    missing: Vec<(ObjectId, String, bool)>,
}

impl Summed {
    fn of(summed: super::Summed) -> Self {
        Self {
            lower: summed.lower,
            upper: summed.upper,
            unread: summed.unread,
            exact: summed.evidence.iter().all(|cited| cited.exact),
            unknown: summed.unknown,
            sure: summed.sure,
            missing: summed
                .missing
                .into_iter()
                .map(|(source, property, _, cited)| {
                    let exact = cited.iter().all(|cited| cited.exact);
                    (source, property, exact)
                })
                .collect(),
        }
    }
}

/// The range a call states for every source, or the property each states its
/// own under.
fn declared_range(call: &MeasuredCall) -> Result<(f64, Option<PropertyRef<'_>>), Unavailable> {
    match (length(call, "range"), property(call, "range_property")) {
        (Some(range), None) => Ok((range, None)),
        (None, Some(own)) => Ok((0.0, Some(own))),
        (None, None) => Err(invalid("range or range_property is required")),
        (Some(_), Some(_)) => Err(invalid("declare range or range_property, not both")),
    }
}

/// Why sources whose range is not known may cover `element`: every one of
/// them, or, where only what touches it counts, those standing near enough
/// (`reaching`, which they leave).
fn rangeless<'r>(
    setting: &Setting<'r>,
    reaching: &mut Vec<ObjectId>,
    element: &ObjectId,
) -> Vec<&'r str> {
    let Some(ranges) = setting.ranges else {
        return Vec::new();
    };
    let why = ranges
        .unread
        .iter()
        .filter(|(source, _)| {
            *source != element && (setting.mode != Mode::Touching || reaching.contains(source))
        })
        .map(|(_, why)| why.as_str())
        .collect();
    reaching.retain(|source| ranges.stated.contains_key(source));
    why
}

/// Why an element has no summary: its stated area is missing (where the
/// absence was read, and why), or it cannot be measured.
#[derive(Clone)]
enum Unsummed {
    Missing(String),
    Unavailable(Unavailable),
}

/// The element's measurement, once per run for every value reading it.
fn summary(
    context: &RuleContext<'_>,
    call: &MeasuredCall,
    object: &Object,
) -> Result<Arc<Summary>, Unsummed> {
    #[derive(Hash, PartialEq, Eq)]
    struct Cached(ObjectId, Named, Option<Named>, [Option<Keyed>; 17]);
    let unavailable = Unsummed::Unavailable;
    let services = Services::of(context).map_err(unavailable)?;
    let sources = named(context, call, "sources")
        .map_err(unavailable)?
        .ok_or_else(|| Unsummed::Unavailable(invalid("`sources` names no sources")))?;
    let blockers = named(context, call, "blockers").map_err(unavailable)?;
    let mode = call
        .choice("mode")
        .and_then(Mode::of)
        .unwrap_or(Mode::Grown);
    let (range, own_range) = declared_range(call).map_err(unavailable)?;
    let asked_field = AskedField::of(call, mode).map_err(unavailable)?;
    let key = Cached(
        object.id.clone(),
        sources.1.clone(),
        blockers.as_ref().map(|(_, named)| named.clone()),
        SETTING.map(|key| call.argument(key).map(Keyed::of)),
    );
    MeasuredMemo::of(context.services, key, || {
        let ranges = own_range.map(|property| ranges(context, &sources, property));
        let fields = asked_field.map(|asked| fields(context, &sources, asked));
        let placed = placed(context, &services, &sources, blockers.as_ref(), mode);
        let setting = Setting {
            mode,
            range: ranges.as_ref().map_or(range, |ranges| {
                ranges
                    .stated
                    .values()
                    .map(|((_, most), _)| *most)
                    .fold(0.0, f64::max)
            }),
            ranges: ranges.as_deref(),
            centres: placed.centres.as_deref(),
            fields: fields.as_deref(),
            touch: length(call, "touch_tolerance").unwrap_or(0.0),
            area: property(call, "area_property"),
        };
        let own = bounds(services.proximity, &object.id).map_err(|(reason, message)| {
            Unsummed::Unavailable((
                reason,
                message!("{message}; its coverage was not checked", message),
            ))
        })?;
        let index = index(context, call).map_err(Unsummed::Unavailable)?;
        let mut reaching = placed
            .sources
            .near_by(&own, |source| setting.margin_of(source));
        let rangeless = rangeless(&setting, &mut reaching, &object.id);
        // A walk or a sight line reaching the element within the range
        // stays within the range of it, so only blockers there can cut it.
        let blocking = placed
            .blockers
            .near(&own, if index.is_some() { setting.range } else { 0.0 });
        let element = Element {
            context,
            setting: &setting,
            services: &services,
            around: Around {
                reaching: &reaching,
                blocking: &blocking,
                sources: &placed.sources.matched,
                blockers: &placed.blockers.matched,
                blind: &placed.sources.blind,
                blind_blockers: &placed.blockers.blind,
                rangeless,
                index: index.as_deref(),
            },
            object,
        };
        let measured = match element.measure() {
            Ok(measured) => measured,
            Err(Unmeasured::Missing(message, cited)) => {
                let read = cited.first().map_or_else(String::new, |cited| {
                    message!("{locator}: ", locator = cited.locator)
                });
                return Err(Unsummed::Missing(axioval_ir::wording::concat(&[
                    &read, &message,
                ])));
            }
            Err(Unmeasured::Unavailable(refused)) => return Err(Unsummed::Unavailable(refused)),
        };
        let covered = element.covered(&measured);
        let capacity =
            capacity(call).map(|capacity| Summed::of(element.capacity(&measured, capacity)));
        Ok(Arc::new(Summary {
            locator: locator(object),
            area: (measured.area.lower, measured.area.upper),
            area_exact: measured.area.evidence.iter().all(|cited| cited.exact),
            reaching: measured.asked.request.sources().len(),
            covered: covered.covered,
            share: covered.share,
            coverage_exact: covered.evidence.iter().all(|cited| cited.exact),
            notes: covered.notes,
            sure: super::contributing(&measured.asked.request, &measured.coverage, true),
            capacity,
        }))
    })
}

/// The capacity a call declares, where it declares one.
fn capacity(call: &MeasuredCall) -> Option<Capacity<'_>> {
    let stated = property(call, "capacity_property")?;
    let multiplier = match (
        length(call, "capacity_multiplier"),
        property(call, "capacity_multiplier_property"),
    ) {
        (Some(constant), None) => Multiplier::Constant(constant),
        (None, Some(per_source)) => Multiplier::Property(per_source),
        _ => return None,
    };
    Some(Capacity {
        property: stated,
        multiplier,
    })
}

/// The value `call` names of `object`, with what it cites.
fn value(
    call: &MeasuredCall,
    object: &Object,
    context: &RuleContext<'_>,
) -> Result<(Measurement, Citation), Unavailable> {
    // One measurement of the element, cited once however many values read
    // it, under the locator worded with it.
    let summary = match summary(context, call, object) {
        Ok(summary) => summary,
        // Nothing is measured of an element stating no area: its reach is
        // stated absent, the element's finding; every other value refused.
        Err(Unsummed::Missing(why)) if call.name() == REACHING => {
            return Ok((
                Measurement::Absent {
                    locator: message!("{object}: {why}", object = self::locator(object), why),
                },
                Citation::default(),
            ));
        }
        Err(Unsummed::Missing(_)) => {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                "the element states no area".to_owned(),
            ));
        }
        Err(Unsummed::Unavailable(refused)) => return Err(refused),
    };
    let locator = &summary.locator;
    let area = Some(QuantityDimension::Area);
    let cited = |(lower, upper): (f64, f64), dimension, exact| Measurement::Cited {
        lower,
        upper,
        dimension,
        locator: locator.clone(),
        exact,
    };
    Ok(match call.name() {
        REACHING => {
            #[allow(clippy::cast_precision_loss)]
            let count = summary.reaching as f64;
            (
                interval((count, count), None, true, locator.clone()),
                Citation::default(),
            )
        }
        AREA => (
            cited(summary.area, area, summary.area_exact),
            Citation::default(),
        ),
        COVERED => (
            cited(summary.covered, area, summary.coverage_exact),
            Citation::default(),
        ),
        SHARE => (
            cited(summary.share, None, summary.coverage_exact).within(of_area_share(summary.area)),
            Citation {
                // The sources surely contributing, which a finding relates.
                related: summary.sure.clone(),
                evidence: Vec::new(),
                // Why it may be covered more than measured.
                notes: summary.notes.clone(),
                sources: Vec::new(),
            },
        ),
        name => {
            let summed = summary
                .capacity
                .as_ref()
                .ok_or_else(|| invalid("no capacity is declared"))?;
            if name == UNREAD {
                #[allow(clippy::cast_precision_loss)]
                let count = summed.unread as f64;
                (
                    interval((count, count), None, true, locator.clone()),
                    Citation::default(),
                )
            } else {
                (
                    cited((summed.lower, summed.upper), area, summed.exact),
                    Citation {
                        related: summed.sure.clone(),
                        evidence: Vec::new(),
                        // Why the sum cannot be bounded above.
                        notes: summed.unknown.clone(),
                        sources: Vec::new(),
                    },
                )
            }
        }
    })
}

/// The missing values of `object`'s surely contributing sources.
fn missing(
    call: &MeasuredCall,
    object: &Object,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let summary = match summary(context, call, object) {
        Ok(summary) => summary,
        Err(Unsummed::Missing(_)) => {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                "the element states no area".to_owned(),
            ));
        }
        Err(Unsummed::Unavailable(refused)) => return Err(refused),
    };
    let summed = summary
        .capacity
        .as_ref()
        .ok_or_else(|| invalid("no capacity is declared"))?;
    Ok(summed
        .missing
        .iter()
        .map(|(source, property, exact)| MeasuredMember {
            certain: true,
            exact: *exact,
            fields: [
                (
                    "source",
                    MemberValue::Objects {
                        objects: vec![source.clone()],
                    },
                ),
                (
                    "property",
                    MemberValue::Text {
                        text: property.clone(),
                    },
                ),
                (
                    "missing",
                    MemberValue::Truth {
                        value: true,
                        locator: format!("{MISSING}:{}:{source}", object.id),
                    },
                ),
            ]
            .into_iter()
            .collect(),
            evidence: Vec::new(),
        })
        .collect())
}

/// Each source `call` surely picks whose range is missing or unread.
fn unread_ranges(
    call: &MeasuredCall,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let sources =
        named(context, call, "sources")?.ok_or_else(|| invalid("`sources` names no sources"))?;
    let property = property(call, "range_property")
        .ok_or_else(|| invalid("`range_property` names no property"))?;
    let mut members = Vec::new();
    for source in &sources.0.matched {
        let mut fields = BTreeMap::from([(
            "source",
            MemberValue::Objects {
                objects: vec![source.clone()],
            },
        )]);
        let evidence = match reach_disc::radius(context, source, property) {
            Stated::Length(..) => continue,
            Stated::Missing(cited) => {
                fields.insert(
                    "missing",
                    MemberValue::Truth {
                        value: true,
                        locator: format!("{RANGES}:{source}"),
                    },
                );
                fields.insert(
                    "reason",
                    MemberValue::Text {
                        text: String::new(),
                    },
                );
                cited
            }
            Stated::Unknown(refused) => {
                fields.extend(refused_field("missing", refused));
                Vec::new()
            }
        };
        members.push(MeasuredMember {
            certain: true,
            exact: evidence.iter().all(|cited| cited.exact),
            fields: fields.into(),
            evidence,
        });
    }
    Ok(members)
}

impl MeasuredProvider for EffectMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[REACHING, AREA, COVERED, SHARE, CAPACITY, UNREAD]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[MISSING, RANGES]
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        let refuse = refused(call.name(), object);
        let Some(found) = object_by_id(context, object) else {
            return Err(refuse((
                NotEvaluatedReason::IncompleteEvidence,
                "the object is not in the project".into(),
            )));
        };
        missing(call, found, context).map_err(refuse)
    }

    fn members_of_project(
        &self,
        call: &MeasuredCall,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<axioval_ir::Evidence>), PropertyResolutionError> {
        unread_ranges(call, context)
            .map(|members| (members, Vec::new()))
            .map_err(resolution_error)
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        self.measure_cited(call, object, context)
            .map(|(measurement, _)| measurement)
    }

    /// Each element is measured once per run, whichever value reads it.
    fn memoizes(&self) -> bool {
        true
    }

    fn measure_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Measurement, Citation), PropertyResolutionError> {
        let refuse = refused(call.name(), object);
        let Some(found) = object_by_id(context, object) else {
            return Err(refuse((
                NotEvaluatedReason::IncompleteEvidence,
                "the object is not in the project".into(),
            )));
        };
        value(call, found, context).map_err(refuse)
    }
}
