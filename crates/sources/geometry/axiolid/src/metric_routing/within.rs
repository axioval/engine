//! Walks from and to points known only within a bound (#544).
//!
//! The centre of a room whose corners rounded lies within some nanometres of
//! the one measured. A query is answered for the measured points, and its
//! bounds are widened to hold for every position the points may have:
//!
//! Let `p` be a measured point and `p'` one within `e` of it. Where the disc
//! of radius `e` around `p`, grown by the body's radius `r`, lies in the free
//! region of its level, the body can walk the straight segment from `p` to
//! `p'` and back: every point of it is within `e` of `p`, and the body
//! standing there within `e + r`. So from any walk that begins at `p` there
//! is one that begins at `p'` at most `e` longer, and the other way round,
//! and the least lengths over all walks differ by at most `e`. The same holds
//! at the walk's other end, for each target, so the distance to the nearest
//! of several differs by at most the origin's bound plus the largest of the
//! targets', and a pair no walk joins stays such a pair. A walk weighted by
//! costs grows by at most the greatest factor times that.
//!
//! The disc must also keep off the mid-lines of doors too narrow for the
//! body, which no walk crosses. Where the origin's disc is not proven to do
//! both the query is refused by name; a target's then counts by its
//! straight-line distance alone, as one the service cannot place does, which
//! changes by at most its bound whatever stands around it ([`unsteady`]).
//!
//! A point on another level than every walk's is not walked to, so its
//! position need only stay on its floor ([`unplaced`]).

use std::sync::Arc;

use axioval_engine::{
    FarthestPointEvidence, FarthestPointOutcome, FarthestPointRequest, ForcedWalkEvidence,
    ForcedWalkOutcome, ForcedWalkRequest, LengthInterval, MetricPoint, MetricRouteEvidence,
    MetricRouteOutcome, MetricRouteRequest, MobilityProfile, NearestTargetEvidence,
    NearestTargetOutcome, NearestTargetRequest, TravelCost,
};
use axioval_ir::Evidence;

use super::kept::Against;
use super::{Narrow, Place, Prepared, Routing, Walks, plan};
use crate::walkable::{MARGIN, Plan, point_segment_distance, subtract, sweep_inside, union};

/// How far the answers for the measured points may be off.
struct Shift {
    /// Of the origin.
    origin: f64,
    /// Of the targets, the most.
    targets: f64,
}

/// The greatest factor travel is weighed by, one for plain travel.
fn factor(costs: &[TravelCost]) -> f64 {
    costs.iter().map(TravelCost::factor).fold(1.0, f64::max)
}

/// `metres` widened by `by` and past the rounding of the sum.
fn above(metres: f64, by: f64) -> f64 {
    if by > 0.0 {
        (metres + by) * (1.0 + 4.0 * f64::EPSILON)
    } else {
        metres
    }
}

fn below(metres: f64, by: f64) -> f64 {
    if by > 0.0 {
        ((metres - by) * (1.0 - 4.0 * f64::EPSILON)).max(0.0)
    } else {
        metres
    }
}

fn widened(length: &LengthInterval, by: (f64, f64)) -> Result<LengthInterval, String> {
    LengthInterval::try_new(
        below(length.lower_metres(), by.0),
        above(length.upper_metres(), by.1),
    )
    .map_err(|error| error.to_string())
}

/// The evidence of the measured points' answer, saying what it was widened
/// by.
fn noted(evidence: &Evidence, shift: &Shift) -> Evidence {
    Evidence {
        locator: locator!(
            "{locator}:ends-within=({origin},{targets})",
            locator = evidence.locator,
            origin = format!("{:e}", shift.origin),
            targets = format!("{:e}", shift.targets)
        ),
        ..evidence.clone()
    }
}

/// What is not proven of a point known within a bound.
fn stands(point: &MetricPoint, why: &str) -> String {
    message!(
        "{subject} stands somewhere within {within_metres} m of the point measured, and {why}",
        subject = point.subject(),
        within_metres = format!("{:.1e}", point.within_metres()),
        why
    )
}

/// Why it is not proven that a body of `radius` can walk in `domain` between
/// every two positions `point` may have; `None` where it is, or the point is
/// exact.
pub(super) fn unsteady(
    point: &MetricPoint,
    domain: &Plan,
    narrow: &Narrow,
    radius: f64,
) -> Result<Option<String>, String> {
    let (at, within) = (plan(point), point.within_metres());
    if within <= 0.0 {
        return Ok(None);
    }
    let crosses = narrow.barriers.iter().any(|line| {
        line.windows(2)
            .any(|ends| point_segment_distance(at, (ends[0], ends[1])) <= within + MARGIN)
    });
    if crosses {
        return Ok(Some(stands(
            point,
            "that may be on either side of a door too narrow for the body",
        )));
    }
    let free = if narrow.cuts.is_empty() {
        sweep_inside(domain, &[at], within + radius)?
    } else {
        sweep_inside(domain, &[at], within + radius)?
            && sweep_inside(
                &subtract(domain, &union(narrow.cuts.clone())?)?,
                &[at],
                within,
            )?
    };
    Ok((!free).then(|| stands(point, "the floor around it is not proven free")))
}

/// Why it is not proven that `point`, placed at `place`, stands on the same
/// floor at every position it may have.
pub(super) fn unplaced(
    prepared: &Prepared,
    point: &MetricPoint,
    place: Place,
) -> Result<Option<String>, String> {
    let within = point.within_metres();
    if within <= 0.0 {
        return Ok(None);
    }
    let on_floor = match place {
        Place::Floor(index) => {
            sweep_inside(&prepared.floors[index].footprint, &[plan(point)], within)?
        }
        Place::Portal(_) => false,
    };
    Ok((!on_floor).then(|| stands(point, "that may be on another floor")))
}

impl Shift {
    fn of<'p>(
        origin: Option<&MetricPoint>,
        targets: impl IntoIterator<Item = &'p MetricPoint>,
    ) -> Option<Self> {
        let shift = Self {
            origin: origin.map_or(0.0, MetricPoint::within_metres),
            targets: targets
                .into_iter()
                .map(MetricPoint::within_metres)
                .fold(0.0, f64::max),
        };
        (shift.origin > 0.0 || shift.targets > 0.0).then_some(shift)
    }
}

impl Routing {
    /// Refuses a walk from or to `point` where [`unsteady`] says so. A walk
    /// asked for to targets that all stand off the point's level is decided
    /// by its floor alone.
    fn hold(
        self: &Arc<Self>,
        point: &MetricPoint,
        targets: Option<&[MetricPoint]>,
        against: Against<'_>,
        profile: MobilityProfile,
    ) -> Result<(), String> {
        if point.within_metres() <= 0.0 {
            return Ok(());
        }
        let (radius, step) = (profile.radius_metres(), profile.maximum_step_metres());
        let prepared = &self.prepared();
        // The query itself refuses a point that stands nowhere.
        let Ok(place) = Self::place(prepared, point, step) else {
            return Ok(());
        };
        let level = Self::level(prepared, Self::seeds(prepared, place, step), step)?;
        let walked = targets.is_none_or(|targets| {
            targets.iter().any(|target| {
                Self::place(prepared, target, step).is_ok_and(|place| level.holds(place))
            })
        });
        let refusal = if walked {
            let domain = self.domain(&level, against, profile, true)?;
            let narrow = Self::narrow(prepared, &level, &domain, radius);
            unsteady(point, &domain, &narrow, radius)?
        } else {
            unplaced(prepared, point, place)?
        };
        refusal.map_or(Ok(()), Err)
    }

    /// [`Self::nearest`] over every position of the points.
    pub(super) fn nearest_within(
        self: &Arc<Self>,
        request: &NearestTargetRequest,
        walks: &Walks,
    ) -> Result<NearestTargetOutcome, String> {
        let against = Against {
            avoided: request.avoided(),
            ..Against::default()
        };
        let shift = Shift::of(Some(request.origin()), request.targets());
        let targets = request.connectors().is_none().then_some(request.targets());
        self.hold(request.origin(), targets, against, request.profile())?;
        let outcome = self.nearest(request, walks)?;
        let (Some(shift), NearestTargetOutcome::Reached(reached)) = (shift, &outcome) else {
            return Ok(outcome);
        };
        let weight = factor(request.costs());
        let end = request.targets()[reached.target()].within_metres();
        NearestTargetEvidence::try_new(
            reached.target(),
            widened(
                reached.shortest_distance(),
                (
                    weight * (shift.origin + shift.targets),
                    weight * (shift.origin + end),
                ),
            )?,
            reached.waypoints().to_vec(),
            noted(reached.evidence(), &shift),
        )
        .map(NearestTargetOutcome::Reached)
        .map_err(|error| error.to_string())
    }

    /// [`Self::measure`] over every position of its ends. The reach of a
    /// walk up to an object crosses the object's own footprint, so the walk
    /// there is proven free with the object left out, all along the reach.
    pub(super) fn measure_within(
        self: &Arc<Self>,
        request: &MetricRouteRequest,
        walks: &Walks,
    ) -> Result<MetricRouteOutcome, String> {
        let (origin, end) = (request.origin(), request.destination());
        self.hold(origin, None, Against::default(), request.profile())?;
        if !request.approaches_destination() {
            self.hold(end, None, Against::default(), request.profile())?;
        }
        let outcome = self.measure(request, walks)?;
        if request.approaches_destination() && end.within_metres() > 0.0 {
            self.reached(request, &outcome)?;
        }
        let Some(shift) = Shift::of(Some(origin), [end]) else {
            return Ok(outcome);
        };
        let MetricRouteOutcome::Reachable(route) = &outcome else {
            return Ok(outcome);
        };
        let by = shift.origin + shift.targets;
        MetricRouteEvidence::try_new(
            widened(route.shortest_distance(), (by, by))?,
            route.waypoints().to_vec(),
            route.traversed_objects().to_vec(),
            noted(route.evidence(), &shift),
        )
        .map(MetricRouteOutcome::Reachable)
        .map_err(|error| error.to_string())
    }

    /// Proves the reach a walk up to an object ends in free of everything
    /// but the object, whichever position its point has; where no walk was
    /// found, the point alone, so that none is found to another position
    /// either.
    fn reached(
        self: &Arc<Self>,
        request: &MetricRouteRequest,
        outcome: &MetricRouteOutcome,
    ) -> Result<(), String> {
        let end = request.destination();
        let profile = request.profile();
        let step = profile.maximum_step_metres();
        let prepared = &self.prepared();
        let place = Self::place(prepared, end, step)?;
        let level = Self::level(prepared, Self::seeds(prepared, place, step), step)?;
        let against = Against {
            without: Some(end.subject()),
            ..Against::default()
        };
        let open = self.domain(&level, against, profile, false)?;
        let line = match outcome {
            MetricRouteOutcome::Reachable(route) => {
                let points = route.waypoints();
                points[points.len().saturating_sub(2)..]
                    .iter()
                    .map(plan)
                    .collect()
            }
            MetricRouteOutcome::Blocked(_) => vec![plan(end)],
        };
        if sweep_inside(&open, &line, end.within_metres())? {
            Ok(())
        } else {
            Err(stands(end, "the reach to it is not proven free"))
        }
    }

    /// [`Self::farthest`] over every position of the targets.
    pub(super) fn farthest_within(
        self: &Arc<Self>,
        request: &FarthestPointRequest,
        guarded: Option<&Arc<Self>>,
        walks: &Walks,
    ) -> Result<FarthestPointOutcome, String> {
        let shift = Shift::of(None, request.targets());
        let outcome = self.farthest(request, guarded, walks)?;
        let (Some(shift), FarthestPointOutcome::Bounded(bounded)) = (shift, &outcome) else {
            return Ok(outcome);
        };
        let by = factor(request.costs()) * shift.targets;
        let distance = widened(bounded.distance(), (by, by))?;
        let converged =
            distance.upper_metres() - distance.lower_metres() <= request.tolerance_metres();
        FarthestPointEvidence::try_new(
            distance,
            bounded.witness().clone(),
            converged,
            noted(bounded.evidence(), &shift),
        )
        .map(FarthestPointOutcome::Bounded)
        .map_err(|error| error.to_string())
    }

    /// [`Self::forced`] over every position of the points: a walk that
    /// enters the object enters it whatever its ends.
    pub(super) fn forced_within(
        self: &Arc<Self>,
        request: &ForcedWalkRequest,
    ) -> Result<ForcedWalkOutcome, String> {
        let against = Against {
            avoided: request.avoided(),
            ..Against::default()
        };
        let shift = Shift::of(Some(request.origin()), request.targets());
        self.hold(request.origin(), None, against, request.profile())?;
        let outcome = self.forced(request)?;
        let (Some(shift), ForcedWalkOutcome::Bounded(bounded)) = (shift, &outcome) else {
            return Ok(outcome);
        };
        let by = shift.origin + shift.targets;
        let (lower, upper) = (
            below(bounded.lower_metres(), by),
            above(bounded.upper_metres(), by),
        );
        ForcedWalkEvidence::try_new(
            lower,
            upper,
            upper - lower <= request.tolerance_metres(),
            noted(bounded.evidence(), &shift),
        )
        .map(ForcedWalkOutcome::Bounded)
        .map_err(|error| error.to_string())
    }
}
