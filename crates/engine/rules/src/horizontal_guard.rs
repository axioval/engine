//! Exact source-neutral horizontal-guard capability.
//!
//! ADR 0004: exposed edges and nearby elements are measured by a
//! [`GuardServiceHandle`](axioval_engine::GuardServiceHandle), as the
//! measured member list `guard_edges` and the measured value
//! `guard_surfaces` ([`GuardMeasures`]); every height, gap and width that
//! decides whether an edge is adequately guarded, and which defect it has,
//! is the template's policy.
//!
//! An edge is protected when a barrier is tall enough and close enough, or
//! when the fall beyond it is short enough and lands somewhere wide enough to
//! stand. A barrier that is otherwise adequate can still be defeated by
//! something climbable beside it.
//!
//! Which objects may act as barriers, landings or climbing aids is a semantic
//! choice the ruleset states through the optional `barrier_selector`,
//! `landing_selector` and `climbable_selector`. Each resolved set travels in
//! the [`GuardSearch`], so a cupboard is not taken for a railing. An absent
//! selector leaves its role open to any nearby body.
//!
//! This module keeps what the measurement and the replaced implementation
//! share: the search the thresholds define, and the filters by which a
//! candidate reaches, stands or climbs.

use std::sync::LazyLock;

use axioval_engine::template::Template;
use axioval_engine::{
    CapabilityEvaluation, ClimbableCandidate, CompiledRule, GuardCandidate, GuardEdge, GuardError,
    GuardPossible, GuardSearch, NotEvaluatedReason, ParameterDescriptor, RuleCapability,
    RuleContext,
};

use crate::plan_area::{Verdict, judge_length};

mod measured;
#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod template;

pub(crate) use measured::GuardMeasures;

/// The capability's own tolerance for comparing measured lengths, in metres.
/// It widens each bound beyond the rounding every measured length is judged
/// within (#369), which counts once ([`at_least`], [`at_most`]).
pub(crate) const EPSILON_M: f64 = 1.0e-6;
/// An edge is guarded when this much of it is covered.
pub(crate) const REQUIRED_COVERAGE: f64 = 1.0 - 1.0e-6;

/// Requires exposed edges of walking surfaces to be guarded against falls.
///
/// It runs as a template ([`axioval_engine::template`]): the search measured
/// once for the rule's whole selection (`guard_surfaces`), then each
/// surface's exposed edges (`guard_edges`) judged one by one, one finding
/// per distinct defect on a surface.
pub struct HorizontalGuard;

static TEMPLATE: LazyLock<Template> = LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

impl RuleCapability for HorizontalGuard {
    /// Anything, for every rule: why is recorded in
    /// [`crate::reach::UNBOUNDED_REACH`] (#448).
    fn geometry_reach(
        &self,
        _rule: &axioval_engine::CompiledRule,
    ) -> axioval_engine::GeometryReach {
        axioval_engine::GeometryReach::Unbounded
    }

    fn id(&self) -> &'static str {
        template::ID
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

/// Why a failed guard measurement leaves the rule not evaluated.
pub(crate) fn unmeasured_reason(error: GuardError) -> NotEvaluatedReason {
    match error {
        GuardError::Unavailable => NotEvaluatedReason::IncompleteEvidence,
        GuardError::InvalidSearch => NotEvaluatedReason::InvalidDeclaration,
        GuardError::InexactEvidence | GuardError::InvalidQuantity => {
            NotEvaluatedReason::InvalidEvidence
        }
    }
}

/// The edge with every candidate the search did not admit for its role
/// removed.
///
/// The adapter is asked to filter already; repeating it here keeps a service
/// that ignores the sets from letting a cupboard count as a railing.
pub(crate) fn admitted(edge: &GuardEdge, search: &GuardSearch) -> GuardEdge {
    let sure = filtered(edge, search);
    match edge.at_most() {
        Some(possible) => {
            let possible = filtered(&possible, search);
            sure.with_possible(GuardPossible::new(
                possible.barriers().to_vec(),
                possible.landings().to_vec(),
                possible.climbables().to_vec(),
                edge.because().to_vec(),
            ))
        }
        None => sure,
    }
}

fn filtered(edge: &GuardEdge, search: &GuardSearch) -> GuardEdge {
    GuardEdge::new(
        edge.surface().clone(),
        edge.barriers()
            .iter()
            .filter(|barrier| search.admits_barrier(barrier.element()))
            .cloned()
            .collect(),
        edge.landings()
            .iter()
            .filter(|landing| {
                // Across a narrow opening the surface itself is stepped on.
                landing.element() == edge.surface() || search.admits_landing(landing.element())
            })
            .cloned()
            .collect(),
        edge.climbables()
            .iter()
            .filter(|climbable| {
                search.admits_climbable(climbable.element())
                    && search.admits_barrier(climbable.barrier())
            })
            .cloned()
            .collect(),
    )
}

/// The widest opening below or within a barrier where a rule states none, in
/// metres: a handrail on posts is a barrier, a wall or lintel overhead not.
pub(crate) const BARRIER_OPENING_M: f64 = 1.5;

/// The search for the barrier, platform and landing gaps, the climbing
/// distance and the widest opening in a barrier, or `None` when they define no usable search.
///
/// The search must reach at least as far as any threshold compared
/// against, or a candidate that would have passed is never measured and
/// the edge is wrongly reported unguarded. It samples an edge at half the
/// tightest gap that matters, so a candidate cannot slip between samples.
pub(crate) fn guard_search(
    [
        barrier_gap,
        platform_gap,
        landing_gap,
        climb_distance,
        barrier_opening,
    ]: [f64; 5],
) -> Option<GuardSearch> {
    let radius = barrier_gap
        .max(platform_gap)
        .max(landing_gap)
        .max(climb_distance);
    let spacing = (0.5 * barrier_gap.min(platform_gap)).max(0.1);
    let search = GuardSearch::try_new(radius, spacing).ok()?;
    Some(
        search
            .with_reaches(vec![
                platform_gap,
                barrier_gap.max(platform_gap),
                landing_gap,
            ])
            .with_barrier_opening(barrier_opening),
    )
}

/// The gap a barrier may leave along the edge and still cover it.
pub(crate) fn coverage_gap(barrier_gap: f64, platform_gap: f64) -> f64 {
    barrier_gap.max(platform_gap) + EPSILON_M
}

/// Every barrier close enough to the edge to count, whatever its height.
pub(crate) fn reaching_barriers(edge: &GuardEdge, platform_gap: f64) -> Vec<GuardCandidate> {
    edge.barriers()
        .iter()
        .filter(|barrier| reaches(barrier, platform_gap))
        .cloned()
        .collect()
}

/// Whether a measured length is at least `minimum`, within [`EPSILON_M`] and
/// the rounding of a measured length, as the template's ranges judge it.
pub(crate) fn at_least(length: f64, minimum: f64) -> bool {
    let raised = length + EPSILON_M;
    matches!(
        judge_length(raised, raised, Some(minimum), None),
        Verdict::Pass
    )
}

/// Whether a measured length is at most `maximum`, as [`at_least`].
pub(crate) fn at_most(length: f64, maximum: f64) -> bool {
    matches!(
        judge_length(length, length, None, Some(maximum + EPSILON_M)),
        Verdict::Pass
    )
}

/// Whether `barrier` stands within `platform_gap` of the edge.
fn reaches(barrier: &GuardCandidate, platform_gap: f64) -> bool {
    at_most(barrier.horizontal_gap_metres(), platform_gap)
}

/// The tallest barrier close enough to the edge to matter, regardless of
/// whether it is tall enough (the last of equally tall ones): what
/// distinguishes an inadequate barrier from none.
pub(crate) fn tallest_reaching_barrier(
    edge: &GuardEdge,
    platform_gap: f64,
    from_curb: bool,
) -> Option<GuardCandidate> {
    edge.barriers()
        .iter()
        .filter(|barrier| reaches(barrier, platform_gap))
        .max_by(|left, right| {
            barrier_height(left, from_curb).total_cmp(&barrier_height(right, from_curb))
        })
        .cloned()
}

/// The landing nearest the edge, whatever its quality.
pub(crate) fn nearest_landing(edge: &GuardEdge) -> Option<GuardCandidate> {
    edge.landings()
        .iter()
        .min_by(|left, right| {
            left.horizontal_gap_metres()
                .total_cmp(&right.horizontal_gap_metres())
        })
        .cloned()
}

/// A barrier standing on a curb is only as tall as its exposed part when the
/// declaration says to measure from the curb.
pub(crate) fn barrier_height(barrier: &GuardCandidate, from_curb: bool) -> f64 {
    match (from_curb, barrier.curb_top_offset_metres()) {
        (true, Some(curb)) => barrier.top_offset_metres() - curb,
        _ => barrier.top_offset_metres(),
    }
}

/// Whether `landing` is at least `minimum_width` wide to stand on.
pub(crate) fn wide_enough(landing: &GuardCandidate, minimum_width: f64) -> bool {
    at_least(landing.landing_width_metres(), minimum_width)
}

/// Whether `climbable` stands within `distance` of its barrier and is at
/// least `side` broad: close and broad enough to climb, whatever its
/// height.
pub(crate) fn may_climb(climbable: &ClimbableCandidate, distance: f64, side: f64) -> bool {
    at_most(climbable.distance_to_barrier_metres(), distance)
        && at_least(climbable.minimum_side_length_metres(), side)
}
