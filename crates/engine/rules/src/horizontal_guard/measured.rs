//! Exposed edges as measured members: what guards each edge the guard
//! service samples, measured under the searches and gaps the list states,
//! with the thresholds that vary by use (barrier height, fall height, how
//! low a climbable object may be) left to the expression or template
//! judging them.
//!
//! - `guard_edges`, a member list: each edge of the object, with the
//!   height its barriers reach along all of it (`guarded_height`), the
//!   share barriers reach along at all (`barrier_share`), the tallest such
//!   barrier (`tallest_barrier`, `tallest`, `tallest_top`), the tallest
//!   barrier along part of it (`partial_height`), the fall onto landings
//!   covering it (`landing_fall`), the landing nearest it (`nearest_gap`,
//!   `nearest_fall`, `nearest_width`, `nearest`) and the lowest object
//!   beside a barrier to climb (`climbable_height`, and, with
//!   `climb_height`, the first no taller, `climbable`), where it starts and
//!   ends in the model, how long it is, and, where `corner` ends it at every
//!   corner, a `key` it keeps in the next delivery;
//! - `guard_surfaces`: how many surfaces the one request measured, refused
//!   as `horizontal-guard` leaves its rule open.
//!
//! With `surfaces`, the surfaces are measured together in one request,
//! kept for the run, from which each surface's edges are listed; without
//! it, the object alone. Role selections (`barriers`, `landings`,
//! `climbables`) are kinds or a rule's selector, whose undecided objects
//! refuse the search. An edge is guarded by `horizontal-guard` exactly
//! when `guarded_height` reaches the barrier height and no
//! `climbable_height` defeats it, or, with less than half of it reached by
//! barriers (`barrier_share`), when `landing_fall` is within the fall
//! allowed.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axioval_engine::{
    Citation, GuardCandidate, GuardEdge, GuardEvidence, GuardSearch, GuardServiceHandle,
    LocalOrigin, MeasuredMember, MeasuredMemo, MeasuredProvider, Measurement, MemberFields,
    MemberValue, NotEvaluatedReason, PropertyResolutionError, RuleContext, Sifted,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall, MeasuredSelection};
use axioval_ir::wording::Listed as _;
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use super::{
    BARRIER_OPENING_M, EPSILON_M, REQUIRED_COVERAGE, admitted, at_most, barrier_height,
    coverage_gap, guard_search, may_climb, nearest_landing, reaching_barriers,
    tallest_reaching_barrier, unmeasured_reason, wide_enough,
};
use crate::measured_kinds::{interval, refused, resolution_error, selection};
use crate::places::{END, KEY, Place, START, keep_unique, key, length as metres, untold};
use crate::support::{Unavailable, local_origin};

/// Measures the exposed edges of walking surfaces.
pub(crate) struct GuardMeasures;

const EDGES: &str = "guard_edges";
const SURFACES: &str = "guard_surfaces";

fn length(call: &MeasuredCall, key: &str) -> f64 {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value) | MeasuredArgument::Number(value)) => *value,
        _ => 0.0,
    }
}

/// The objects an argument names, as a memo keys them.
#[derive(Clone, Hash, PartialEq, Eq)]
enum Named {
    Object(ObjectId),
    Kinds(String),
    Selection(BTreeSet<ObjectId>, BTreeSet<ObjectId>),
}

fn named(call: &MeasuredCall, key: &str) -> Option<Named> {
    Some(match call.argument(key)? {
        // By the objects picked: the rule's selection read once for the
        // rule and again for its objects is one search.
        MeasuredArgument::Objects(picked) => {
            Named::Selection(picked.matched.clone(), picked.undecided.clone())
        }
        argument => Named::Kinds(format!("{argument:?}")),
    })
}

/// What one search measured, for every surface it names.
struct Measured {
    /// What was measured, every candidate the search does not admit for its
    /// role removed.
    evidence: GuardEvidence,
    /// The places in it of each surface's edges.
    edges: BTreeMap<ObjectId, Vec<usize>>,
    /// Why a surface's edges could not be measured.
    refused: BTreeMap<ObjectId, String>,
}

impl Measured {
    /// What `search` measured. Its edges are shared, never copied: they are
    /// most of what the search holds.
    fn of(evidence: GuardEvidence, search: &GuardSearch) -> Self {
        let refused = search
            .surfaces()
            .iter()
            .filter_map(|surface| Some((surface.clone(), evidence.refusal(surface)?.to_owned())))
            .collect();
        let evidence = admitted(evidence, search);
        let mut edges: BTreeMap<ObjectId, Vec<usize>> = BTreeMap::new();
        for (at, edge) in evidence.edges().iter().enumerate() {
            match edges.get_mut(edge.surface()) {
                Some(held) => held.push(at),
                None => {
                    edges.insert(edge.surface().clone(), vec![at]);
                }
            }
        }
        Self {
            evidence,
            edges,
            refused,
        }
    }
}

/// The search `call` states for `object`, measured once per run for every
/// value and list reading it.
fn measured(
    context: &RuleContext<'_>,
    call: &MeasuredCall,
    object: Option<&ObjectId>,
) -> Result<Arc<Measured>, Unavailable> {
    #[derive(Hash, PartialEq, Eq)]
    struct Key(Named, [u64; 5], Option<u64>, [Option<Named>; 3]);
    let corner = corner(call);
    let gaps = [
        length(call, "barrier_gap"),
        length(call, "platform_gap"),
        length(call, "landing_gap"),
        length(call, "climb_distance"),
        match call.argument("barrier_opening") {
            Some(MeasuredArgument::Length(value) | MeasuredArgument::Number(value)) => *value,
            _ => BARRIER_OPENING_M,
        },
    ];
    let pick = |key: &str, leave_out: Option<&ObjectId>| {
        selection(context, call, key, leave_out).map_err(crate::selection::property_error)
    };
    // Without `surfaces`, the object alone, which no role kind names.
    let (surfaces, alone) = match (named(call, "surfaces"), object) {
        (Some(surfaces), _) => (surfaces, None),
        (None, Some(object)) => (Named::Object(object.clone()), Some(object)),
        (None, None) => {
            return Err((
                NotEvaluatedReason::InvalidDeclaration,
                "the project's surfaces are named by `surfaces`".to_owned(),
            ));
        }
    };
    let key = Key(
        surfaces,
        gaps.map(f64::to_bits),
        corner.map(f64::to_bits),
        ["barriers", "landings", "climbables"].map(|role| named(call, role)),
    );
    MeasuredMemo::of(context.services, key, || {
        let service = context
            .services
            .get::<GuardServiceHandle>()
            .ok_or_else(|| {
                (
                    NotEvaluatedReason::MissingService,
                    "guard service is not registered".to_owned(),
                )
            })?;
        let search = guard_search(gaps).ok_or_else(|| {
            (
                NotEvaluatedReason::InvalidDeclaration,
                "horizontal-guard thresholds do not define a usable search".to_owned(),
            )
        })?;
        let surfaces: Vec<ObjectId> = match alone {
            Some(object) => vec![object.clone()],
            None => pick("surfaces", None)?
                .map(|picked| picked.matched.into_iter().collect())
                .unwrap_or_default(),
        };
        let mut search = search.with_surfaces(surfaces);
        if let Some(corner) = corner {
            search = search.with_corner(corner.to_radians());
        }
        // An object a role selection cannot decide might be the rail that
        // guards an edge, or the cupboard that must not.
        let decided = |picked: Option<MeasuredSelection>| match picked {
            Some(picked) if !picked.undecided.is_empty() => Err((
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "horizontal-guard: `{parameter}` cannot be decided for {undecided_count} object(s)",
                    parameter = picked.parameter,
                    undecided_count = picked.undecided.len()
                ),
            )),
            picked => Ok(picked.map(|picked| picked.matched.into_iter().collect::<Vec<_>>())),
        };
        if let Some(barriers) = decided(pick("barriers", alone)?)? {
            search = search.with_barrier_candidates(barriers);
        }
        if let Some(landings) = decided(pick("landings", alone)?)? {
            search = search.with_landing_candidates(landings);
        }
        if let Some(climbables) = decided(pick("climbables", alone)?)? {
            search = search.with_climbable_candidates(climbables);
        }
        let evidence = service
            .measure_guard_edges(search.clone())
            .map_err(|error| (unmeasured_reason(&error), error.to_string()))?;
        Ok(Arc::new(Measured::of(evidence, &search)))
    })
}

/// The angle in degrees above which a corner ends an edge, where stated.
fn corner(call: &MeasuredCall) -> Option<f64> {
    match call.argument("corner") {
        Some(MeasuredArgument::Length(value) | MeasuredArgument::Number(value)) => Some(*value),
        _ => None,
    }
}

/// Where an edge lies, in the model, and its key, without the fields
/// `unread`: a slab may have hundreds of edges, all held at once.
fn place_fields(
    call: &MeasuredCall,
    edge: &GuardEdge,
    origin: LocalOrigin,
    unread: &[&'static str],
    at: &dyn Fn(&str) -> String,
) -> Vec<(&'static str, MemberValue)> {
    let placing = || START.into_iter().chain(END).chain(["length", KEY]);
    if placing().all(|name| unread.contains(&name)) {
        return Vec::new();
    }
    let Some(place) = edge.place() else {
        let stated = placing().filter(|name| !unread.contains(name));
        return untold(stated, "the guard service does not say where the edge lies");
    };
    let ends = place
        .ends()
        .map(|end| Place::new(origin, end, place.within_metres(), Some(place.level())));
    let mut fields = ends[0].fields(START, at);
    fields.extend(ends[1].fields(END, at));
    fields.push(("length", metres(place.length(), at("length"))));
    let lasting = if corner(call).is_some() {
        key("edge", &ends)
    } else {
        MemberValue::Undecided {
            why: "it has no lasting key: without `corner` an edge runs on around corners and \
                  begins wherever the outline does"
                .to_owned(),
        }
    };
    fields.push((KEY, lasting));
    fields.retain(|(name, _)| !unread.contains(name));
    fields
}

/// The least (or greatest) `key` at which the candidates within `gap`
/// cover the whole edge: candidates are taken in order of `key` until
/// their union covers it. `GuardEdge::covered_fraction` leaves out the
/// candidates beyond `gap`, so coverage only grows at a level one within
/// it holds, and only such a level is answered.
fn covering(
    candidates: &[GuardCandidate],
    gap: f64,
    key: impl Fn(&GuardCandidate) -> f64,
    descending: bool,
) -> Option<f64> {
    let mut sorted: Vec<&GuardCandidate> = candidates.iter().collect();
    sorted.sort_by(|a, b| {
        let order = key(a).total_cmp(&key(b));
        if descending { order.reverse() } else { order }
    });
    // Where each level ends: every candidate at one is taken together.
    let ends: Vec<usize> = (1..=sorted.len())
        .filter(|&end| {
            end == sorted.len() || key(sorted[end]).total_cmp(&key(sorted[end - 1])).is_ne()
        })
        .collect();
    let covers = |end: usize| {
        GuardEdge::covered_fraction(sorted[..end].iter().copied(), gap) >= REQUIRED_COVERAGE
    };
    let first = ends.partition_point(|&end| !covers(end));
    ends.get(first).map(|&end| key(sorted[end - 1]))
}

fn number(
    value: Option<f64>,
    dimension: Option<QuantityDimension>,
    locator: String,
) -> MemberValue {
    MemberValue::Measured(match value {
        Some(value) => Measurement::Value {
            lower: value,
            upper: value,
            dimension,
            locator,
        },
        None => Measurement::Absent { locator },
    })
}

fn objects(found: Option<&ObjectId>) -> MemberValue {
    MemberValue::Objects {
        objects: found.into_iter().cloned().collect(),
    }
}

const LENGTH: Option<QuantityDimension> = Some(QuantityDimension::Length);

/// What guards one edge: what surely stands there, and, where bodies are
/// not known exactly, every field an interval up to what may stand there
/// too, or undecided where that alone gives it a value.
pub(super) fn edge_member(
    exact: bool,
    call: &MeasuredCall,
    edge: &GuardEdge,
    sifted: &RefCell<Sifted>,
    at: &dyn Fn(&str) -> String,
) -> MeasuredMember {
    let mut fields = edge_fields(call, edge, sifted, at);
    let possible = edge.at_most();
    if let Some(possible) = &possible {
        let because: Vec<String> = edge.because().iter().map(ToString::to_string).collect();
        let most = edge_fields(call, possible, sifted, at);
        for (name, value) in fields.iter_mut() {
            // An object that may stand there, but too tall to climb, is
            // none whichever it is.
            if *name == "climbable_height"
                && let (Some(height), Some(limit)) = (known(&most[name]), climb_height(call))
                && !at_most(height, limit)
            {
                continue;
            }
            if let Some(open) = between(value, &most[name], &because) {
                *value = open;
            }
        }
    }
    MeasuredMember {
        certain: true,
        exact: exact && possible.is_none(),
        fields,
        evidence: Vec::new(),
    }
}

/// The number a field states exactly.
fn known(value: &MemberValue) -> Option<f64> {
    match value {
        MemberValue::Measured(Measurement::Value { lower, .. }) => Some(*lower),
        _ => None,
    }
}

/// A field between what surely stands at an edge and what may; `None`
/// where both say the same, and for objects, which are those surely there.
fn between(sure: &MemberValue, most: &MemberValue, because: &[String]) -> Option<MemberValue> {
    let (MemberValue::Measured(first), MemberValue::Measured(_)) = (sure, most) else {
        return None;
    };
    match (known(sure), known(most)) {
        (None, None) => None,
        (Some(a), Some(b)) if a.total_cmp(&b).is_eq() => None,
        (Some(a), Some(b)) => match first {
            Measurement::Value {
                dimension, locator, ..
            } => Some(MemberValue::Measured(Measurement::Value {
                lower: a.min(b),
                upper: a.max(b),
                dimension: *dimension,
                locator: locator.clone(),
            })),
            _ => None,
        },
        _ => Some(MemberValue::Undecided {
            why: message!(
                "what stands at this edge depends on bodies not known exactly: {objects}",
                objects = because.listed(", ")
            ),
        }),
    }
}

/// How tall an object may be and still be climbed, where stated.
fn climb_height(call: &MeasuredCall) -> Option<f64> {
    match call.argument("climb_height") {
        Some(MeasuredArgument::Length(most) | MeasuredArgument::Number(most)) => Some(*most),
        _ => None,
    }
}

/// The fields of one edge, under the searches and gaps `call` states;
/// `sifted` is one for every edge of the same call.
#[allow(clippy::too_many_lines)]
fn edge_fields(
    call: &MeasuredCall,
    edge: &GuardEdge,
    sifted: &RefCell<Sifted>,
    at: &dyn Fn(&str) -> String,
) -> MemberFields {
    // Every filter is the capability's own, under the gaps the list states.
    let (barrier_gap, platform_gap) = (length(call, "barrier_gap"), length(call, "platform_gap"));
    let gap = coverage_gap(barrier_gap, platform_gap);
    let from_curb = call.choice("measure_from") == Some("curb")
        || matches!(
            call.argument("from_curb"),
            Some(MeasuredArgument::Truth(true))
        );
    let height = |barrier: &GuardCandidate| barrier_height(barrier, from_curb);
    let (landing_width, climb_side) = (length(call, "landing_width"), length(call, "climb_side"));
    let climb_distance = length(call, "climb_distance");
    let reaching = reaching_barriers(edge, platform_gap);
    let tallest = tallest_reaching_barrier(edge, platform_gap, from_curb);
    let share = GuardEdge::covered_fraction(&reaching, gap);
    // Barriers within the gap along part of the edge at all.
    let partial = edge
        .barriers()
        .iter()
        .filter(|barrier| {
            let [start, end] = barrier.edge_interval();
            barrier.horizontal_gap_metres() <= gap && end > start
        })
        .map(height)
        .reduce(f64::max);
    let wide: Vec<GuardCandidate> = edge
        .landings()
        .iter()
        .filter(|landing| wide_enough(landing, landing_width))
        .cloned()
        .collect();
    let nearest = nearest_landing(edge);
    // Edges share the lists of what stands beside a barrier, and one test.
    let mut climbable: Option<f64> = None;
    // The first no taller than `climb_height`, as the capability names it.
    let mut defeating = None;
    let most = climb_height(call);
    edge.climbables().sift(
        &mut sifted.borrow_mut(),
        |climbable| may_climb(climbable, climb_distance, climb_side),
        |found| {
            let height = found.top_offset_metres();
            climbable = Some(climbable.map_or(height, |least| least.min(height)));
            if defeating.is_none() && most.is_some_and(|most| at_most(height, most)) {
                defeating = Some(found.element().clone());
            }
        },
    );
    let guarded = covering(edge.barriers(), gap, height, true);
    let fall = covering(
        &wide,
        length(call, "landing_gap") + EPSILON_M,
        |landing| -landing.top_offset_metres(),
        false,
    );
    let curb_top = tallest
        .as_ref()
        .filter(|barrier| from_curb && barrier.curb_top_offset_metres().is_some())
        .map(GuardCandidate::top_offset_metres);
    MemberFields::from([
        (
            "guarded_height",
            number(guarded, LENGTH, at("guarded_height")),
        ),
        (
            "tallest_barrier",
            number(tallest.as_ref().map(height), LENGTH, at("tallest_barrier")),
        ),
        (
            "tallest",
            objects(tallest.as_ref().map(GuardCandidate::element)),
        ),
        ("tallest_top", number(curb_top, LENGTH, at("tallest_top"))),
        (
            "partial_height",
            number(partial, LENGTH, at("partial_height")),
        ),
        (
            "barrier_share",
            number(Some(share), None, at("barrier_share")),
        ),
        ("landing_fall", number(fall, LENGTH, at("landing_fall"))),
        (
            "nearest_gap",
            number(
                nearest.as_ref().map(GuardCandidate::horizontal_gap_metres),
                LENGTH,
                at("nearest_gap"),
            ),
        ),
        (
            "nearest_fall",
            number(
                nearest.as_ref().map(|landing| -landing.top_offset_metres()),
                LENGTH,
                at("nearest_fall"),
            ),
        ),
        (
            "nearest_width",
            number(
                nearest.as_ref().map(GuardCandidate::landing_width_metres),
                LENGTH,
                at("nearest_width"),
            ),
        ),
        (
            "nearest",
            objects(nearest.as_ref().map(GuardCandidate::element)),
        ),
        (
            "climbable_height",
            number(climbable, LENGTH, at("climbable_height")),
        ),
        ("climbable", objects(defeating.as_ref())),
    ])
}

/// The edges of `object` the search measured, without the fields `unread`
/// saying where one lies. With any of these no number says where it came from:
/// written out for ten numbers of each of a thousand edges, that is a third of
/// what the list takes.
fn edges(
    unread: &[&'static str],
    context: &RuleContext<'_>,
    call: &MeasuredCall,
    object: &ObjectId,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let measured = measured(context, call, Some(object))?;
    let edges = measured
        .edges
        .get(object)
        .filter(|edges| !edges.is_empty())
        .ok_or_else(|| {
            (
                NotEvaluatedReason::IncompleteEvidence,
                measured.refused.get(object).cloned().unwrap_or_else(|| {
                    "no edge was measured for this walking surface; it has no measurable body"
                        .to_owned()
                }),
            )
        })?;
    let total = edges.len();
    let name = call.name();
    let origin = local_origin(context, &object.source);
    let sifted = RefCell::default();
    let exact = measured.evidence.evidence().exact;
    let mut members: Vec<MeasuredMember> = edges
        .iter()
        .enumerate()
        .map(|(index, edge)| {
            let edge = &measured.evidence.edges()[*edge];
            let at = |field: &str| {
                if !unread.is_empty() {
                    return String::new();
                }
                // Kept for every field of every edge: without spare room.
                let mut locator = format!("{name}:{object}#{}/{total}:{field}", index + 1);
                locator.shrink_to_fit();
                locator
            };
            let mut member = edge_member(exact, call, edge, &sifted, &at);
            member
                .fields
                .extend(place_fields(call, edge, origin, unread, &at));
            member
        })
        .collect();
    keep_unique(&mut members);
    Ok(members)
}

impl MeasuredProvider for GuardMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[SURFACES]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[EDGES]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        let _ = (call, object, context);
        Err(PropertyResolutionError::InvalidRequest)
    }

    /// How many surfaces the one request measured, of the project.
    fn measure_project(
        &self,
        call: &MeasuredCall,
        context: &RuleContext<'_>,
    ) -> Result<(Measurement, Citation), PropertyResolutionError> {
        let measured = measured(context, call, None).map_err(|(reason, why)| {
            resolution_error((
                reason,
                message!("`{call}` of the project: {why}", call = call.name(), why),
            ))
        })?;
        #[allow(clippy::cast_precision_loss)]
        let count = measured.evidence.evaluated_surfaces() as f64;
        Ok((
            interval(
                (count, count),
                None,
                measured.evidence.evidence().exact,
                measured.evidence.evidence().locator.clone(),
            ),
            Citation::default(),
        ))
    }

    /// One request per search for the run, whichever value or list reads it.
    fn memoizes(&self) -> bool {
        true
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        edges(&[], context, call, object).map_err(refused(call.name(), object))
    }

    fn members_without(
        &self,
        unread: &[&'static str],
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        edges(unread, context, call, object)
            .map(|members| (members, Vec::new()))
            .map_err(refused(call.name(), object))
    }
}
