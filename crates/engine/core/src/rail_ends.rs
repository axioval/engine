//! The ends of a handrail and what each meets (#626).
//!
//! A rail is asked about alone, or with the other pieces that continue it:
//! only its own ends are listed, and none where another piece goes on.

use axioval_ir::{Evidence, ObjectId};

use crate::WalkingSurfaceError;

/// What an end of a handrail may meet.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RailTarget {
    /// A wall.
    Wall,
    /// A floor, or anything else to stand on.
    Floor,
    /// A post, of the rail itself or an object of its own.
    Post,
}

impl RailTarget {
    /// Every one, in the order one is named where several are equally near.
    pub const ALL: [Self; 3] = [Self::Wall, Self::Floor, Self::Post];

    /// Its name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wall => "wall",
            Self::Floor => "floor",
            Self::Post => "post",
        }
    }
}

/// The objects that are a target: those surely, and those that may be.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RailTargets {
    sure: Vec<ObjectId>,
    possible: Vec<ObjectId>,
}

impl RailTargets {
    /// Targets `sure` and, undecided, `possible`.
    pub fn new(
        sure: impl IntoIterator<Item = ObjectId>,
        possible: impl IntoIterator<Item = ObjectId>,
    ) -> Self {
        let sorted = |objects: &mut Vec<ObjectId>| {
            objects.sort();
            objects.dedup();
        };
        let mut sure: Vec<ObjectId> = sure.into_iter().collect();
        let mut possible: Vec<ObjectId> = possible.into_iter().collect();
        sorted(&mut sure);
        sorted(&mut possible);
        possible.retain(|object| sure.binary_search(object).is_err());
        Self { sure, possible }
    }

    /// Those surely a target.
    #[must_use]
    pub fn sure(&self) -> &[ObjectId] {
        &self.sure
    }

    /// Those that may be one.
    #[must_use]
    pub fn possible(&self) -> &[ObjectId] {
        &self.possible
    }
}

/// Which handrail's ends are asked for, and what they may meet.
#[derive(Clone, Debug, PartialEq)]
pub struct RailEndsRequest {
    subject: ObjectId,
    pieces: Vec<ObjectId>,
    targets: [Option<RailTargets>; 3],
    thickness: f64,
    joint: f64,
    reach: f64,
}

impl RailEndsRequest {
    /// The ends of `subject`, a rail at most `thickness` across whose parts
    /// up to `joint` apart are one, looked at within `reach` of each.
    ///
    /// # Errors
    ///
    /// [`WalkingSurfaceError::InvalidMeasurement`] unless `0 < joint <=
    /// thickness / 2` and `thickness` and `reach` are finite and positive.
    pub fn try_new(
        subject: ObjectId,
        thickness: f64,
        joint: f64,
        reach: f64,
    ) -> Result<Self, WalkingSurfaceError> {
        let usable = |value: f64| value.is_finite() && value > 0.0;
        if ![thickness, joint, reach].into_iter().all(usable) || joint > thickness / 2.0 {
            return Err(WalkingSurfaceError::InvalidMeasurement);
        }
        Ok(Self {
            subject,
            pieces: Vec::new(),
            targets: [None, None, None],
            thickness,
            joint,
            reach,
        })
    }

    /// Names the other objects the rail goes on in.
    #[must_use]
    pub fn with_pieces(mut self, pieces: impl IntoIterator<Item = ObjectId>) -> Self {
        self.pieces = pieces
            .into_iter()
            .filter(|piece| *piece != self.subject)
            .collect();
        self.pieces.sort();
        self.pieces.dedup();
        self
    }

    /// Names the objects that are `target`; the rail itself is none.
    #[must_use]
    pub fn with_targets(mut self, target: RailTarget, objects: RailTargets) -> Self {
        let keep = |objects: Vec<ObjectId>| {
            let subject = &self.subject;
            objects.into_iter().filter(move |object| object != subject)
        };
        let objects = RailTargets::new(keep(objects.sure), keep(objects.possible));
        self.targets[target as usize] = Some(objects);
        self
    }

    /// The rail whose ends are listed.
    #[must_use]
    pub fn subject(&self) -> &ObjectId {
        &self.subject
    }

    /// The other objects it goes on in.
    #[must_use]
    pub fn pieces(&self) -> &[ObjectId] {
        &self.pieces
    }

    /// The objects that are `target`; `None` where the request names none.
    #[must_use]
    pub fn targets(&self, target: RailTarget) -> Option<&RailTargets> {
        self.targets[target as usize].as_ref()
    }

    /// The most a rail measures across, in metres.
    #[must_use]
    pub fn thickness(&self) -> f64 {
        self.thickness
    }

    /// The most two parts of one rail lie apart, in metres.
    #[must_use]
    pub fn joint(&self) -> f64 {
        self.joint
    }

    /// How far from an end anything is looked for, in metres.
    #[must_use]
    pub fn reach(&self) -> f64 {
        self.reach
    }
}

/// How far it is from an end to something.
#[derive(Clone, Debug, PartialEq)]
pub enum RailGap {
    /// Between two distances in metres, to one of the objects named, the
    /// first the one to name: several where they are equally near, or where
    /// it cannot be told which is nearer.
    Within {
        /// The least and the greatest distance.
        metres: [f64; 2],
        /// What may be there; no target for another piece of the rail.
        meets: Vec<(Option<RailTarget>, ObjectId)>,
        /// Whether the first named surely is the nearest, or as near.
        sure: bool,
    },
    /// Surely nothing within reach.
    Nothing,
    /// Not to be told, and why.
    Unknown(String),
}

/// One end of a handrail, in the frame the geometry is in.
#[derive(Clone, Debug, PartialEq)]
pub struct RailEnd {
    /// Why this may be no end; `None` for one that surely is.
    pub doubt: Option<String>,
    /// The centre of its end face, or the middle of a rounded end.
    pub position: [f64; 3],
    /// How far off, in any direction, the true one may lie.
    pub within: f64,
    /// The unit direction the rail points in there and how far, in radians,
    /// it may be off; `None` where the rail is not straight there.
    pub direction: Option<([f64; 3], f64)>,
    /// Whether a part of the same rail runs above it, as over a knee rail;
    /// `None` where it cannot be told.
    pub lower: Option<bool>,
    /// The first target straight on in its direction.
    pub ahead: RailGap,
    /// The nearest target whatever the direction.
    pub nearest: RailGap,
    /// The nearest of each target ([`RailTarget::ALL`]).
    pub targets: [RailGap; 3],
    /// The nearest other piece of the rail, which it does not join.
    pub piece: RailGap,
    /// Whether every body measured is known exactly, and where it lies.
    pub exact: bool,
}

/// The ends of one handrail.
#[derive(Clone, Debug, PartialEq)]
pub struct RailEndsEvidence {
    request: RailEndsRequest,
    ends: Vec<RailEnd>,
    evidence: Evidence,
}

impl RailEndsEvidence {
    /// The ends answering `request`.
    ///
    /// # Errors
    ///
    /// [`WalkingSurfaceError::InvalidMeasurement`] for a position or
    /// direction that is no number, or distances out of order.
    pub fn try_new(
        request: RailEndsRequest,
        ends: Vec<RailEnd>,
        evidence: Evidence,
    ) -> Result<Self, WalkingSurfaceError> {
        let ordered = |gap: &RailGap| match gap {
            RailGap::Within { metres, meets, .. } => {
                metres[0] >= 0.0
                    && metres[0] <= metres[1]
                    && metres[1].is_finite()
                    && !meets.is_empty()
            }
            _ => true,
        };
        let sound = |end: &RailEnd| {
            end.position.iter().all(|value| value.is_finite())
                && end.within.is_finite()
                && end.within >= 0.0
                && end.direction.is_none_or(|(direction, off)| {
                    let [x, y, z] = direction;
                    (x.hypot(y).hypot(z) - 1.0).abs() < 1e-9 && off.is_finite() && off >= 0.0
                })
                && [&end.ahead, &end.nearest, &end.piece]
                    .into_iter()
                    .chain(&end.targets)
                    .all(ordered)
        };
        if !ends.iter().all(sound) {
            return Err(WalkingSurfaceError::InvalidMeasurement);
        }
        Ok(Self {
            request,
            ends,
            evidence,
        })
    }

    /// The request answered.
    #[must_use]
    pub fn request(&self) -> &RailEndsRequest {
        &self.request
    }

    /// The ends, by where they lie.
    #[must_use]
    pub fn ends(&self) -> &[RailEnd] {
        &self.ends
    }

    /// What they were measured from.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }
}

crate::renamed::named! {
    struct RailTargets { sure, possible }
    struct RailEndsRequest { subject, pieces, targets, thickness, joint, reach }
    enum RailGap { Within { metres, meets, sure }, Nothing, Unknown(value) }
    struct RailEnd { doubt, position, within, direction, lower, ahead, nearest, targets, piece, exact }
    struct RailEndsEvidence { request, ends, evidence }
}
crate::renamed::nameless! {
    enum RailTarget { Wall, Floor, Post }
}
