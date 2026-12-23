//! The spacing of slabs stacked above one another, from their surfaces.
//!
//! `level-spacing` reads storey elevations; this reads the measured bottom
//! and top of each slab. Two slabs belong to one stack when their plan
//! footprints overlap by at least a declared share, and each slab is checked
//! against the next one up in its stack.
//!
//! Every measurement is an interval: a tessellated slab's elevations and a
//! tessellated footprint are approximate. A verdict needs the whole interval
//! on one side of a bound, and anything the intervals leave open -- whether
//! two slabs stack, which of two slabs is the next one up, whether a distance
//! meets a bound -- is not evaluated, never passed.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use axioval_engine::template::Template;
use axioval_engine::{
    Bounds3, CapabilityEvaluation, CompiledRule, ElevationInterval, NotEvaluatedReason,
    ParameterDescriptor, PlanArea, PlanAreaError, PlanAreaServiceHandle, ProximityServiceHandle,
    RuleCapability, RuleContext, VerticalExtent, VerticalExtentError,
};
use axioval_ir::{Evidence, ObjectId};

mod measured;
#[cfg(feature = "parity-reference")]
pub(crate) mod reference;
mod template;

pub(crate) use measured::StackMeasures;

use crate::support::Unavailable;
use axioval_engine::rounding;

/// Checks the distances between consecutive slabs of each stack.
///
/// Two selected slabs stack when the overlap of their footprints is at least
/// `minimum_overlap_ratio` of the smaller footprint. Stacked slabs are
/// ordered by the elevation of their tops, and each slab is checked against
/// the next slab up that it stacks with:
///
/// - top to top: the rise from this slab's top to the next one's top;
/// - bottom to bottom: the rise from bottom to bottom;
/// - top to bottom: the clear gap from this slab's top to the next one's
///   underside, negative when they overlap vertically.
///
/// Each distance may be bounded by `<measure>_minimum` and
/// `<measure>_maximum`, inclusive. `consistent` names the measures that must
/// be equal, within `tolerance` (1 mm by default), across every pair of one
/// stack: slabs connected through consecutive pairs. The reference is the
/// prevailing distance, as in `level-spacing`.
///
/// A slab with no stack partner above it, including the top of a stack and
/// a slab standing alone, has nothing to check.
///
/// It runs as a template ([`axioval_engine::template`]): the measured
/// `stack_distance` of each slab to the next one up in its stack within
/// each measure's bounds, and against `stack_prevailing`, the distance its
/// stack's consecutive slabs prevailingly share, where the measure must be
/// consistent.
pub struct SlabStackSpacing;

static TEMPLATE: LazyLock<Template> = LazyLock::new(template::template);

/// The plans of the rules bound to it, kept across runs.
static PLANS: crate::templates::Plans = crate::templates::Plans::new();

impl RuleCapability for SlabStackSpacing {
    /// Its subjects' bodies, through the vertical-extent, plan-area and
    /// proximity services (#448).
    fn geometry_reach(&self, rule: &axioval_engine::CompiledRule) -> axioval_engine::GeometryReach {
        crate::reach::selected(
            rule,
            &[],
            crate::reach::of![
                VerticalExtentServiceHandle,
                PlanAreaServiceHandle,
                ProximityServiceHandle
            ],
        )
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Measure {
    TopToTop,
    BottomToBottom,
    TopToBottom,
}

impl Measure {
    /// The distance from `lower` up to `upper`, as an interval.
    fn between(self, lower: &VerticalExtent, upper: &VerticalExtent) -> Interval {
        let (from, to) = match self {
            Self::TopToTop => (lower.top(), upper.top()),
            Self::BottomToBottom => (lower.bottom(), upper.bottom()),
            Self::TopToBottom => (lower.top(), upper.bottom()),
        };
        Interval {
            lower: to.lower_metres() - from.upper_metres(),
            upper: to.upper_metres() - from.lower_metres(),
        }
    }
}

#[derive(Clone, Copy)]
struct Interval {
    lower: f64,
    upper: f64,
}

impl Interval {
    fn midpoint(self) -> f64 {
        f64::midpoint(self.lower, self.upper)
    }
}

fn extent_unavailable(error: &VerticalExtentError) -> Unavailable {
    let reason = match error {
        VerticalExtentError::UnknownObject(_) | VerticalExtentError::Unavailable(_) => {
            NotEvaluatedReason::BackendUnavailable
        }
        VerticalExtentError::InvalidMeasurement | VerticalExtentError::InexactEvidence => {
            NotEvaluatedReason::InvalidEvidence
        }
    };
    (reason, error.to_string())
}

fn area_unavailable(error: &PlanAreaError) -> Unavailable {
    let reason = match error {
        PlanAreaError::UnknownObject(_) | PlanAreaError::Unavailable(_) => {
            NotEvaluatedReason::BackendUnavailable
        }
        PlanAreaError::InvalidMeasurement | PlanAreaError::InexactEvidence => {
            NotEvaluatedReason::InvalidEvidence
        }
    };
    (reason, error.to_string())
}

struct Member {
    id: ObjectId,
    extent: VerticalExtent,
    /// `false` for an object whose selection is undecided: it may be a slab,
    /// so it may be the next one up, but it is never checked itself.
    selected: bool,
}

/// How far a certified bound is taken to reach beyond its own elevations,
/// for the rounding of placing it, in metres.
const BOUND_ROUNDING: f64 = 1e-7;

/// A slab whose extent could not be measured but whose body surely lies
/// within some boxes (#507).
struct Bounded {
    id: ObjectId,
    boxes: Vec<Bounds3>,
}

/// Whether two boxes share no area in plan.
fn plan_apart(a: &Bounds3, b: &Bounds3) -> bool {
    (0..2).any(|axis| a.max()[axis].min(b.max()[axis]) <= a.min()[axis].max(b.min()[axis]))
}

/// Whether two objects stack, as far as their footprints tell.
#[derive(Clone)]
enum Partnership {
    Stacked(Vec<Evidence>),
    Apart,
    Unknown(Unavailable),
}

/// Whether `upper` surely comes after `lower` in stack order: its top is
/// above `lower`'s top whatever the intervals hold, or both tops are the
/// same exact elevation and identity breaks the tie.
fn above(lower: &Member, upper: &Member) -> bool {
    let (from, to) = (lower.extent.top(), upper.extent.top());
    #[allow(clippy::float_cmp)]
    let tied = from.is_exact() && to.is_exact() && from.lower_metres() == to.lower_metres();
    to.lower_metres() > from.upper_metres() || (tied && upper.id > lower.id)
}

fn midpoint(elevation: ElevationInterval) -> f64 {
    f64::midpoint(elevation.lower_metres(), elevation.upper_metres())
}

struct Stacks<'a> {
    members: Vec<Member>,
    areas: &'a PlanAreaServiceHandle,
    /// Optional broad phase: enclosing boxes prove disjoint footprints apart
    /// without measuring their overlap.
    boxes: Option<&'a ProximityServiceHandle>,
    ratio: f64,
    footprints: BTreeMap<usize, Result<PlanArea, Unavailable>>,
    partners: BTreeMap<(usize, usize), Partnership>,
}

impl Stacks<'_> {
    fn footprint(&mut self, index: usize) -> Result<PlanArea, Unavailable> {
        let areas = self.areas;
        let members = &self.members;
        self.footprints
            .entry(index)
            .or_insert_with(|| {
                areas
                    .measure_footprint(&members[index].id)
                    .map_err(|error| area_unavailable(&error))
            })
            .clone()
    }

    /// The box enclosing a member, where a proximity service states it.
    fn enclosing(&self, index: usize) -> Option<Bounds3> {
        let bounds = self.boxes?.bounds(&self.members[index].id).ok()?;
        (bounds.object() == &self.members[index].id).then(|| bounds.enclosing())
    }

    /// Whether the enclosing plan boxes of two objects share no area.
    fn plan_disjoint(&self, first: usize, second: usize) -> bool {
        let (Some(a), Some(b)) = (self.enclosing(first), self.enclosing(second)) else {
            return false;
        };
        plan_apart(&a, &b)
    }

    /// The boxes of `bounded` that share plan area with a member's: where
    /// the two stack, the area they share lies under one of them. None
    /// means they surely do not stack, their footprints overlapping by
    /// nothing and so falling short of any ratio.
    ///
    /// Any shared area may be enough: the ratio is of the smaller
    /// footprint, and the unmeasured one may be as small as that area.
    fn shared<'b>(
        &self,
        bounded: &'b Bounded,
        member: usize,
    ) -> impl Iterator<Item = &'b Bounds3> + use<'b> {
        let own = self.enclosing(member);
        bounded
            .boxes
            .iter()
            .filter(move |held| own.is_none_or(|own| !plan_apart(&own, held)))
    }

    /// Whether `bounded` may stack with a member.
    fn may_stack(&self, bounded: &Bounded, member: usize) -> bool {
        self.shared(bounded, member).next().is_some()
    }

    /// Whether `bounded` could change which slab is the next one up of
    /// `slab`, given the one `next_up` finds among the measured members.
    ///
    /// The next one up is the lowest-topped of the slabs that stack with
    /// `slab` and top out above it. The unmeasured one surely is not it, and
    /// leaves the found one in place, where it
    ///
    /// - cannot stack with `slab` at all ([`Self::may_stack`]);
    /// - tops out below `slab`'s top even at the top of its highest box, so
    ///   it comes before `slab` in the order;
    /// - tops out above the found one's top and comes after it: stacking
    ///   with `slab` it has a point in a box over or under `slab`
    ///   ([`Self::shared`]), and every such box lies above that top. With
    ///   none found it would be the next one up.
    ///
    /// Equal elevations are ordered by identity, so they decide nothing.
    fn may_come_next(&self, bounded: &Bounded, slab: usize, next: Option<usize>) -> bool {
        let top = |index: usize| self.members[index].extent.top();
        let high = bounded
            .boxes
            .iter()
            .map(|held| held.max()[2] + BOUND_ROUNDING)
            .fold(f64::NEG_INFINITY, f64::max);
        high >= top(slab).lower_metres()
            && self.shared(bounded, slab).any(|held| {
                next.is_none_or(|next| held.min()[2] - BOUND_ROUNDING <= top(next).upper_metres())
            })
    }

    fn partnership(&mut self, first: usize, second: usize) -> Partnership {
        let key = (first.min(second), first.max(second));
        if let Some(known) = self.partners.get(&key) {
            return known.clone();
        }
        let found = self.measure(key.0, key.1);
        self.partners.insert(key, found.clone());
        found
    }

    fn measure(&mut self, first: usize, second: usize) -> Partnership {
        if self.plan_disjoint(first, second) {
            return Partnership::Apart;
        }
        let measured = (|| {
            let a = self.footprint(first)?;
            let b = self.footprint(second)?;
            let overlap = self
                .areas
                .measure_plan_overlap(&self.members[first].id, &self.members[second].id)
                .map_err(|error| area_unavailable(&error))?;
            let smaller_upper = a.upper_square_metres().min(b.upper_square_metres());
            if smaller_upper <= 0.0 {
                return Err((
                    NotEvaluatedReason::IncompleteEvidence,
                    message!(
                        "{members} or {second} has no plan footprint to stack by",
                        members = self.members[first].id,
                        second = self.members[second].id
                    ),
                ));
            }
            let smaller_lower = a.lower_square_metres().min(b.lower_square_metres());
            let lower = overlap.lower_square_metres() / smaller_upper;
            let upper = if smaller_lower > 0.0 {
                overlap.upper_square_metres() / smaller_lower
            } else {
                f64::INFINITY
            };
            let evidence = vec![
                a.evidence().clone(),
                b.evidence().clone(),
                overlap.evidence().clone(),
            ];
            let off = rounding::of_area_share((smaller_lower, smaller_upper));
            Ok((lower, upper, off, evidence))
        })();
        let (lower, upper, off, evidence) = match measured {
            Ok(measured) => measured,
            Err(unavailable) => return Partnership::Unknown(unavailable),
        };
        let (a, b) = (&self.members[first], &self.members[second]);
        if rounding::misses(upper, self.ratio, off) {
            Partnership::Apart
        } else if !rounding::reaches(lower, self.ratio, off) {
            Partnership::Unknown((
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "whether {id} and {id_2} stack cannot be decided: their plan overlap ratio straddles {ratio}",
                    id = a.id,
                    id_2 = b.id,
                    ratio = self.ratio
                ),
            ))
        } else if !(a.selected && b.selected) {
            let undecided = if a.selected { &b.id } else { &a.id };
            Partnership::Unknown((
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "{undecided} stacks here but whether it is selected is undecided",
                    undecided
                ),
            ))
        } else {
            Partnership::Stacked(evidence)
        }
    }

    fn next_up(&mut self, slab: usize) -> Result<Option<(usize, Vec<Evidence>)>, Unavailable> {
        // Candidates that may stack with `slab` and are not surely below it.
        let mut higher = Vec::new();
        for other in 0..self.members.len() {
            if other == slab || above(&self.members[other], &self.members[slab]) {
                continue;
            }
            let partnership = self.partnership(slab, other);
            if matches!(partnership, Partnership::Apart) {
                continue;
            }
            if !above(&self.members[slab], &self.members[other]) {
                return Err((
                    NotEvaluatedReason::IncompleteEvidence,
                    message!(
                        "{slab} may stack with {other} but which of their tops is higher cannot be decided",
                        slab = self.members[slab].id,
                        other = self.members[other].id
                    ),
                ));
            }
            higher.push((other, partnership));
        }
        let members = &self.members;
        let Some((position, _)) = higher.iter().enumerate().min_by(|(_, left), (_, right)| {
            let (left, right) = (&members[left.0], &members[right.0]);
            midpoint(left.extent.top())
                .total_cmp(&midpoint(right.extent.top()))
                .then_with(|| left.id.cmp(&right.id))
        }) else {
            return Ok(None);
        };
        let (next, partnership) = higher.swap_remove(position);
        if let Some((other, _)) = higher
            .iter()
            .find(|(other, _)| !above(&members[next], &members[*other]))
        {
            return Err((
                NotEvaluatedReason::IncompleteEvidence,
                message!(
                    "the next slab up may be {next} or {other}: their tops cannot be ordered",
                    next = members[next].id,
                    other = members[*other].id
                ),
            ));
        }
        match partnership {
            Partnership::Stacked(evidence) => Ok(Some((next, evidence))),
            Partnership::Unknown((reason, message)) => Err((
                reason,
                message!("the next slab up cannot be identified: {message}", message),
            )),
            Partnership::Apart => unreachable!("slabs apart were skipped"),
        }
    }
}

/// A consecutive pair and what was measured between it.
fn root(parent: &mut [usize], mut node: usize) -> usize {
    while parent[node] != node {
        parent[node] = parent[parent[node]];
        node = parent[node];
    }
    node
}

/// Pair indices grouped by stack: slabs connected through consecutive pairs.
fn components(count: usize, pairs: &[(usize, usize, Vec<Evidence>)]) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..count).collect();
    for (lower, upper, _) in pairs {
        let (a, b) = (root(&mut parent, *lower), root(&mut parent, *upper));
        parent[a.max(b)] = a.min(b);
    }
    let mut stacks: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, (lower, _, _)) in pairs.iter().enumerate() {
        stacks
            .entry(root(&mut parent, *lower))
            .or_default()
            .push(index);
    }
    stacks.into_values().collect()
}
