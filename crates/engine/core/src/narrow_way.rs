//! How narrow a way is: the least clear width of a floor or a surface one
//! walks or drives on, and its narrow places (#633).
//!
//! ADR 0004: this seam measures. How wide a way has to be is a rule's
//! judgement.
//!
//! The width of a way at a place is the diameter of the circle that touches
//! what bounds it on both sides there and holds nothing else. A **narrow
//! place** is where that is least, or where it stays the same, provided the
//! way goes on beyond the place on both sides at least as far as it is wide
//! there, to where whoever uses it fits: a recess, a corner, the short end of
//! a room or the gap behind a cupboard is none. A surface without any is one
//! room, as wide as the largest circle that fits.
//!
//! Where two ways lead round something, as beside a column, the wider one is
//! the way; the other is **bypassed** and does not narrow it.

use axioval_ir::{Evidence, ObjectId};

use crate::door_leaves::{SweptDoor, tidy_swept};
use crate::driving::{DrivenSide, DrivingError};

/// The way over one surface, and what bounds it.
#[derive(Clone, Debug, PartialEq)]
pub struct NarrowWayRequest {
    /// The surface asked about: a space, a slab, a pavement.
    pub surface: ObjectId,
    /// Surfaces the way may go on over. Those that meet it, directly or
    /// through one another, count as one with it; only places over
    /// [`Self::surface`] are told.
    pub continuing: Vec<ObjectId>,
    pub side: DrivenSide,
    /// What stands in the way.
    pub obstacles: Vec<ObjectId>,
    /// Objects that may stand in it: the answer holds with and without them.
    pub possible_obstacles: Vec<ObjectId>,
    /// Doors standing open: whatever their leaves sweep is taken.
    pub swept: Vec<SweptDoor>,
    pub possible_swept: Vec<SweptDoor>,
    /// Doors taken to stand open whose leaves cannot be read, with why: they
    /// refuse the answer unless they stand too far off for any leaf of
    /// theirs to reach the way.
    pub unread_doors: Vec<(ObjectId, String)>,
    /// From where to where above the surface obstacles count, in metres.
    pub band: (f64, f64),
    /// How deep a part leading nowhere may be and still be a recess, in
    /// metres; as deep as it is wide where it is `None`.
    pub recess: Option<f64>,
    /// How wide whoever uses the way is, in metres: a part they do not fit
    /// in, such as the gap behind a cupboard, is no place to get to.
    pub user_width: f64,
    /// Places narrower than this are listed, in metres; none where it is
    /// `None`.
    pub below: Option<f64>,
}

impl NarrowWayRequest {
    /// The request with every list sorted, each object once, and what the
    /// way runs over no obstacle to itself.
    ///
    /// # Errors
    ///
    /// [`DrivingError::Unavailable`] for a band that is none, a width or a
    /// depth that is no length, or one door given twice with different
    /// leaves.
    pub fn tidied(mut self) -> Result<Self, DrivingError> {
        let length = |value: f64| value.is_finite() && value >= 0.0;
        let (from, to) = self.band;
        let sound = length(from)
            && length(to)
            && from < to
            && self.recess.is_none_or(length)
            && length(self.user_width)
            && self.below.is_none_or(length);
        if !sound {
            return Err(DrivingError::Unavailable(message!(
                "a height or a width asked for is no length"
            )));
        }
        let sorted = |list: &mut Vec<ObjectId>| {
            list.sort();
            list.dedup();
        };
        self.continuing.retain(|object| *object != self.surface);
        sorted(&mut self.continuing);
        let over = |object: &ObjectId| {
            *object == self.surface || self.continuing.binary_search(object).is_ok()
        };
        self.obstacles.retain(|object| !over(object));
        self.possible_obstacles
            .retain(|object| !over(object) && !self.obstacles.contains(object));
        sorted(&mut self.obstacles);
        sorted(&mut self.possible_obstacles);
        let doors = |swept: Vec<SweptDoor>| {
            tidy_swept(swept).ok_or_else(|| {
                DrivingError::Unavailable(message!("one door is given twice with different leaves"))
            })
        };
        self.unread_doors.sort();
        self.unread_doors.dedup();
        self.swept = doors(self.swept)?;
        self.possible_swept = doors(self.possible_swept)?;
        Ok(self)
    }
}

/// A narrow place of a way. Lengths are bounds, in metres.
#[derive(Clone, Debug, PartialEq)]
pub struct NarrowPlace {
    /// The clear width where it is narrowest; zero where the way is closed.
    pub width: (f64, f64),
    /// How far, straight on, the gap stays narrower than asked, measured
    /// square to it.
    pub length: (f64, f64),
    /// Whether another way at least as wide leads round it; `None` where
    /// that is not known.
    pub bypassed: Option<bool>,
    /// Whether it is surely there and narrower than asked.
    pub certain: bool,
    /// The middle of the way there, in the frame the source is measured in,
    /// and how far the true one may lie from it.
    pub middle: [f64; 2],
    pub within: f64,
    /// The least and the greatest height of the surface there.
    pub height: (f64, f64),
}

/// How narrow the way over a surface is.
#[derive(Clone, Debug, PartialEq)]
pub struct NarrowWays {
    pub request: NarrowWayRequest,
    /// The least width of a place no other way bypasses, or of the largest
    /// circle where there is no such place.
    pub narrowest: (f64, f64),
    /// The places narrower than [`NarrowWayRequest::below`], the narrowest
    /// first.
    pub places: Vec<NarrowPlace>,
    pub evidence: Evidence,
}

impl NarrowWays {
    /// Whether it answers `request` with bounds that are some.
    pub(crate) fn answers(&self, request: &NarrowWayRequest) -> Result<(), DrivingError> {
        let bounds = |(low, high): (f64, f64)| low >= 0.0 && low <= high && high.is_finite();
        let sound = bounds(self.narrowest)
            && self
                .places
                .iter()
                .all(|place| bounds(place.width) && bounds(place.length))
            && !self.evidence.locator.trim().is_empty();
        if self.request == *request && sound {
            Ok(())
        } else {
            Err(DrivingError::ResponseRequestMismatch)
        }
    }
}
