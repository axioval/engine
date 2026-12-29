//! Driving a vehicle over surfaces: whether it can get from one object to
//! others (#597).
//!
//! ADR 0004: this seam measures. It says which targets a vehicle reaches;
//! whether it has to is a rule's judgement.
//!
//! An answer is one of three. *Reached* is proven by a way whose whole swept
//! area lies on the surfaces and off every obstacle. *Separated* is proven
//! where no way exists even for a disc as wide as the vehicle, which any
//! vehicle contains wherever it stands. Everything between is *undecided*,
//! since a search that finds no way does not show that there is none.

use std::sync::Arc;

use axioval_ir::{Evidence, ObjectId};
use thiserror::Error;

use crate::narrow_way::{NarrowWayRequest, NarrowWays};
use crate::vehicle_path::Vehicle;

/// Which side of a body is driven on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrivenSide {
    /// Its upper side: a slab, a ramp, a road.
    Top,
    /// Its lower side: the floor of a space.
    Floor,
}

/// Where a vehicle drives, from what to what.
#[derive(Clone, Debug, PartialEq)]
pub struct DrivingRequest {
    /// The object the vehicle starts from: its middle lies over it.
    pub start: ObjectId,
    /// The surfaces it drives on.
    pub surfaces: Vec<ObjectId>,
    /// Objects that may be such surfaces: they prove no way, and are not
    /// left out where none is to exist.
    pub possible_surfaces: Vec<ObjectId>,
    /// What it is to reach: its middle comes to lie over it.
    pub targets: Vec<ObjectId>,
    /// What stands in its way.
    pub obstacles: Vec<ObjectId>,
    /// Objects that may stand in its way.
    pub possible_obstacles: Vec<ObjectId>,
    pub side: DrivenSide,
    pub vehicle: Vehicle,
    /// The height it needs clear above the surfaces, in metres.
    pub height: f64,
    /// The highest step it drives over, in metres.
    pub step: f64,
    /// Whether it may drive backwards.
    pub reversing: bool,
}

/// Whether one target is reached.
#[derive(Clone, Debug, PartialEq)]
pub enum DrivingOutcome {
    /// A way was found, this many metres long.
    Reached { length: f64 },
    /// No way exists.
    Separated,
    /// Neither is shown: why, in plain words.
    Undecided(String),
}

/// One target and whether it is reached.
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    pub target: ObjectId,
    pub outcome: DrivingOutcome,
    pub evidence: Evidence,
}

/// Why nothing could be said of any target.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum DrivingError {
    /// The start or the surfaces could not be measured.
    #[error("{}", message!("driving is not measured: {value}", value = _0))]
    Unavailable(String),
    /// The service answered another request than asked, or with bounds that
    /// are none.
    #[error("the driving service answered another request than asked")]
    ResponseRequestMismatch,
}

/// Measures where a vehicle gets.
pub trait DrivingService: Send + Sync + 'static {
    /// Every target of `request` with its outcome, in the request's order.
    // gate: measures length
    fn drives(&self, request: &DrivingRequest) -> Result<Vec<Drive>, DrivingError>;

    /// How narrow the way over a surface is (#633). Refused by default,
    /// never answered with a width nobody measured.
    // gate: measures length
    fn narrow_ways(&self, _: &NarrowWayRequest) -> Result<NarrowWays, DrivingError> {
        Err(DrivingError::Unavailable(message!(
            "this service does not measure how narrow a way is"
        )))
    }
}

/// The registered [`DrivingService`].
#[derive(Clone)]
pub struct DrivingServiceHandle(Arc<dyn DrivingService>);

impl DrivingServiceHandle {
    /// Wraps `service`.
    #[must_use]
    pub fn new(service: Arc<dyn DrivingService>) -> Self {
        Self(service)
    }

    /// Every target of `request` with its outcome, in the request's order;
    /// an answer for other targets is refused.
    pub fn drives(&self, request: &DrivingRequest) -> Result<Vec<Drive>, DrivingError> {
        let found = self.0.drives(request)?;
        if !found
            .iter()
            .map(|drive| &drive.target)
            .eq(request.targets.iter())
        {
            return Err(DrivingError::ResponseRequestMismatch);
        }
        Ok(found)
    }

    /// How narrow the way over a surface is; an answer to another request is
    /// refused.
    pub fn narrow_ways(&self, request: NarrowWayRequest) -> Result<NarrowWays, DrivingError> {
        let request = request.tidied()?;
        let found = self.0.narrow_ways(&request)?;
        found.answers(&request)?;
        Ok(found)
    }
}
