//! Walks past bodies known only within bounds (#661): one the host could not
//! mesh but bounds, a tessellation, or a mesh that does not close.
//!
//! Such a body stands somewhere within its bound, so every walk is measured
//! twice. With none of them in the way no true walk is shorter; with whatever
//! they may occupy taken, every walk found is a true one. The answer lies
//! between, and is as exact as before where they leave the walk's levels as
//! they are, which are then the very same regions. Nothing is unreachable
//! unless it is without them.
//!
//! The farthest place is looked for among the places none of them may cover.

use std::sync::Arc;

use axioval_engine::{
    FarthestPointEvidence, FarthestPointOutcome, FarthestPointRequest, ForcedWalkEvidence,
    ForcedWalkOutcome, ForcedWalkRequest, LengthInterval, MetricRoutingError,
    NearestTargetEvidence, NearestTargetOutcome, NearestTargetRequest, RouteLeg, RouteLegs,
    RouteLegsRequest,
};
use axioval_ir::Evidence;

use super::{Routing, WALK_STEPS, Walks};

/// Lengths this near are one, in metres.
const SAME: f64 = 1.0e-6;

/// Why nothing is known with the bodies in the way that is without them.
fn may_block(why: &str) -> String {
    message!(
        "a body known only within bounds may stand in the way: {why}",
        why
    )
}

/// The evidence of a walk found past them, its lower bound found without.
fn past(evidence: &Evidence, lower: f64) -> Evidence {
    Evidence {
        locator: locator!(
            "{locator}:without-uncertain-bodies-at-least={lower:.6}",
            locator = evidence.locator,
            lower
        ),
        ..evidence.clone()
    }
}

/// From the least `a` may be to the most `b` may.
fn between(a: &LengthInterval, b: &LengthInterval) -> Result<LengthInterval, String> {
    let upper = b.upper_metres();
    LengthInterval::try_new(a.lower_metres().min(upper), upper).map_err(|error| error.to_string())
}

fn same(a: &LengthInterval, b: &LengthInterval) -> bool {
    (a.lower_metres() - b.lower_metres()).abs() <= SAME
        && (a.upper_metres() - b.upper_metres()).abs() <= SAME
}

pub(super) fn nearest(
    open: &Arc<Routing>,
    guarded: Option<&Arc<Routing>>,
    request: &NearestTargetRequest,
    walks: &Walks,
) -> Result<NearestTargetOutcome, MetricRoutingError> {
    let free = walks.outcome(open.nearest_within(request, walks))?;
    let (Some(guarded), NearestTargetOutcome::Reached(least)) = (guarded, &free) else {
        return Ok(free);
    };
    let walks = Walks::new(WALK_STEPS);
    let refused = |why: String| MetricRoutingError::Unavailable(may_block(&why));
    match walks.outcome(guarded.nearest_within(request, &walks)) {
        Ok(NearestTargetOutcome::Reached(most)) => {
            if same(least.shortest_distance(), most.shortest_distance()) {
                return Ok(free);
            }
            between(least.shortest_distance(), most.shortest_distance())
                .and_then(|distance| {
                    NearestTargetEvidence::try_new(
                        most.target(),
                        distance,
                        most.waypoints().to_vec(),
                        past(most.evidence(), distance.lower_metres()),
                    )
                    .map_err(|error| error.to_string())
                })
                .map(NearestTargetOutcome::Reached)
                .map_err(MetricRoutingError::Unavailable)
        }
        Ok(NearestTargetOutcome::Unreachable(_)) => {
            Err(refused(message!("no target is reached past it")))
        }
        Err(MetricRoutingError::Unavailable(why)) => Err(refused(why)),
        Err(error) => Err(error),
    }
}

pub(super) fn farthest(
    open: &Arc<Routing>,
    guarded: Option<&Arc<Routing>>,
    request: &FarthestPointRequest,
    walks: &Walks,
) -> Result<FarthestPointOutcome, MetricRoutingError> {
    let free = walks.outcome(open.farthest_within(request, guarded, walks))?;
    let (Some(guarded), FarthestPointOutcome::Bounded(least)) = (guarded, &free) else {
        return Ok(free);
    };
    let walks = Walks::new(WALK_STEPS);
    let refused = |why: String| MetricRoutingError::Unavailable(may_block(&why));
    match walks.outcome(guarded.farthest_within(request, None, &walks)) {
        Ok(FarthestPointOutcome::Bounded(most)) => {
            if same(least.distance(), most.distance()) {
                return Ok(free);
            }
            between(least.distance(), most.distance())
                .and_then(|distance| {
                    let wide = distance.upper_metres() - distance.lower_metres();
                    FarthestPointEvidence::try_new(
                        distance,
                        most.witness().clone(),
                        wide <= request.tolerance_metres(),
                        past(most.evidence(), distance.lower_metres()),
                    )
                    .map_err(|error| error.to_string())
                })
                .map(FarthestPointOutcome::Bounded)
                .map_err(MetricRoutingError::Unavailable)
        }
        Ok(FarthestPointOutcome::Unreachable(_)) => Err(refused(message!(
            "part of the region reaches no target past it"
        ))),
        Err(MetricRoutingError::Unavailable(why)) => Err(refused(why)),
        Err(error) => Err(error),
    }
}

pub(super) fn forced(
    open: &Arc<Routing>,
    guarded: Option<&Arc<Routing>>,
    request: &ForcedWalkRequest,
) -> Result<ForcedWalkOutcome, String> {
    let free = open.forced_within(request)?;
    let (Some(guarded), ForcedWalkOutcome::Bounded(least)) = (guarded, &free) else {
        return Ok(free);
    };
    match guarded.forced_within(request) {
        Ok(ForcedWalkOutcome::Bounded(most)) => {
            let (lower, upper) = (least.lower_metres(), most.upper_metres());
            ForcedWalkEvidence::try_new(
                lower.min(upper),
                upper,
                upper - lower <= request.tolerance_metres(),
                past(most.evidence(), lower.min(upper)),
            )
            .map(ForcedWalkOutcome::Bounded)
            .map_err(|error| error.to_string())
        }
        Ok(ForcedWalkOutcome::NeverEntered(_)) => {
            Err(may_block(&message!("no target is reached past it")))
        }
        Err(why) => Err(may_block(&why)),
    }
}

/// Whether two legs lead over the same, from and to the same places.
fn same_way(a: &RouteLeg, b: &RouteLeg) -> bool {
    let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() <= SAME);
    a.object == b.object
        && a.entrance.as_ref().map(|by| &by.object) == b.entrance.as_ref().map(|by| &by.object)
        && same(&a.length, &b.length)
        && near(a.start, b.start)
        && near(a.end, b.end)
}

/// The leg `free` of a walk none of the bodies is near, with what they may
/// change beside it as `taken` has it: how narrow it gets, and how far it leads
/// one way only.
fn beside(free: &RouteLeg, taken: &RouteLeg) -> Result<RouteLeg, String> {
    let mut leg = free.clone();
    leg.one_way = between(&free.one_way, &taken.one_way)?;
    if let (Some(own), Some(its)) = (&mut leg.entrance, &taken.entrance) {
        own.width.0 = own.width.0.min(its.width.0);
    }
    let alike = match (&free.width, &taken.width) {
        (Ok(Some(a)), Ok(Some(b))) => (a.0 - b.0).abs() <= SAME && (a.1 - b.1).abs() <= SAME,
        (Ok(None), Ok(None)) | (Err(_), _) => true,
        _ => false,
    };
    if !alike {
        leg.width = Err(message!("a body known only within bounds may narrow it"));
    }
    Ok(leg)
}

/// Which legs a walk has is one thing, not two: they are told only where the
/// bodies leave the walk itself as it is.
pub(super) fn legs(
    open: &Arc<Routing>,
    guarded: Option<&Arc<Routing>>,
    request: &RouteLegsRequest,
    walks: &Walks,
) -> Result<RouteLegs, MetricRoutingError> {
    let mut free = walks.outcome(open.legs(request, walks))?;
    let Some(guarded) = guarded.filter(|_| free.target.is_some()) else {
        return Ok(free);
    };
    let walks = Walks::new(WALK_STEPS);
    let refused = |why: String| MetricRoutingError::Unavailable(may_block(&why));
    let taken = match walks.outcome(guarded.legs(request, &walks)) {
        Ok(taken) => taken,
        Err(MetricRoutingError::Unavailable(why)) => return Err(refused(why)),
        Err(error) => return Err(error),
    };
    let same = taken.legs.len() == free.legs.len()
        && taken
            .legs
            .iter()
            .zip(&free.legs)
            .all(|(a, b)| same_way(a, b));
    if !same {
        return Err(refused(message!("the walk leads another way past it")));
    }
    free.legs = free
        .legs
        .iter()
        .zip(&taken.legs)
        .map(|(own, its)| beside(own, its))
        .collect::<Result<_, _>>()
        .map_err(MetricRoutingError::Unavailable)?;
    Ok(free)
}
