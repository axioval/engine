//! What a shortest walk passes on its way: its legs, one after another
//! (#634).
//!
//! ADR 0004: this seam measures. How far a leg may lead in one direction
//! only, or how many rooms a way may pass, is a rule's judgement.
//!
//! A **leg** is the part of a walk over one surface or up one connector. It
//! ends where the walk passes a portal, where it steps onto another surface
//! or connector and, where asked, where it has turned from the direction the
//! leg set out in.
//!
//! The walk leads **one way** up to the last line across it that every walk
//! from its start to any of the targets crosses. Past that line there is
//! another way to one of them.

use axioval_ir::{Evidence, ObjectId};

use crate::metric_routing::{
    ConnectorRouting, LengthInterval, MetricPoint, MetricRoutingError, MobilityProfile,
};
use crate::services::reviewable_exact_evidence;

/// The walk from a point to the nearest of several targets, asked leg by
/// leg. It climbs the connectors given and no other.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteLegsRequest {
    pub origin: MetricPoint,
    /// Where it may lead: at least one.
    pub targets: Vec<MetricPoint>,
    pub profile: MobilityProfile,
    pub connectors: ConnectorRouting,
    /// By how much, in radians, a walk turns from the direction a leg set
    /// out in where the next begins; `None` where a turn ends no leg.
    pub turn: Option<f64>,
}

impl RouteLegsRequest {
    /// # Errors
    ///
    /// [`MetricRoutingError::NoTargets`] without a target,
    /// [`MetricRoutingError::InvalidTolerance`] for a turn that is no angle.
    pub(crate) fn sound(&self) -> Result<(), MetricRoutingError> {
        if self.targets.is_empty() {
            return Err(MetricRoutingError::NoTargets);
        }
        if self
            .turn
            .is_some_and(|turn| !(turn > 0.0 && turn <= std::f64::consts::PI))
        {
            return Err(MetricRoutingError::InvalidTolerance);
        }
        Ok(())
    }
}

/// The door or opening a leg is entered by.
#[derive(Clone, Debug, PartialEq)]
pub struct LegEntrance {
    pub object: ObjectId,
    /// Bounds on how wide it is where the walk passes it, in metres.
    pub width: (f64, f64),
}

/// One leg of a walk. Lengths and heights are in metres.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteLeg {
    /// The surface or connector it leads over.
    pub object: ObjectId,
    /// Whether that is a connector.
    pub climbs: bool,
    pub entrance: Option<LegEntrance>,
    pub length: LengthInterval,
    /// How much of the leg lies where the walk leads one way only.
    pub one_way: LengthInterval,
    /// The clear width where the leg passes its narrowest place, or of the
    /// connector; `None` where it passes no narrow place, and why where that
    /// is not known. The entrance is
    /// none of them.
    pub width: Result<Option<(f64, f64)>, String>,
    /// How much higher the leg starts than the one before ended.
    pub step: f64,
    /// How much higher it ends than it starts.
    pub rise: f64,
    /// Its length in plan.
    pub plan_length: f64,
    /// The angle, in radians, between its first direction and the last one
    /// of the leg before; zero for the first leg.
    pub turn: f64,
    pub start: [f64; 3],
    pub end: [f64; 3],
}

/// A walk no longer than any other to a target, by its legs.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteLegs {
    pub request: RouteLegsRequest,
    /// Which target it reaches; `None` where complete evidence shows that no
    /// walk reaches any, and there are no legs.
    pub target: Option<usize>,
    pub legs: Vec<RouteLeg>,
    pub evidence: Evidence,
}

impl RouteLegs {
    /// Whether it answers `request`, and is what it says.
    pub(crate) fn answers(&self, request: &RouteLegsRequest) -> Result<(), MetricRoutingError> {
        if self.request != *request {
            return Err(MetricRoutingError::ResponseEndpointMismatch);
        }
        if !reviewable_exact_evidence(&self.evidence) {
            return Err(MetricRoutingError::InexactRouteEvidence);
        }
        let bounds = |(low, high): (f64, f64)| low >= 0.0 && low <= high && high.is_finite();
        let sound = |leg: &RouteLeg| {
            leg.one_way.upper_metres() <= leg.length.upper_metres()
                && !matches!(leg.width, Ok(Some(width)) if !bounds(width))
                && leg.entrance.as_ref().is_none_or(|by| bounds(by.width))
                && [leg.step, leg.rise, leg.turn]
                    .into_iter()
                    .all(f64::is_finite)
                && bounds((0.0, leg.plan_length))
                && leg.start.iter().chain(&leg.end).all(|at| at.is_finite())
        };
        let reached = match self.target {
            Some(target) => target < request.targets.len() && !self.legs.is_empty(),
            None => self.legs.is_empty(),
        };
        if reached && self.legs.iter().all(sound) {
            Ok(())
        } else {
            Err(MetricRoutingError::InconsistentResponse)
        }
    }
}

crate::renamed::named! {
    struct RouteLegsRequest { origin, targets, profile, connectors, turn }
    struct LegEntrance { object, width }
    struct RouteLeg { object, climbs, entrance, length, one_way, width, step, rise, plan_length, turn, start, end }
    struct RouteLegs { request, target, legs, evidence }
}
