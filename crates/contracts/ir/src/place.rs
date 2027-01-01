//! Where in the model a piece of evidence was measured, for evidence of
//! something other than a pair of bodies (whose spot is a
//! [`Witness`](crate::witness)): the step of a stair whose riser is too high,
//! the walk that is too long, the door it narrows at (#705, #706).
//!
//! A place is held to the rules of a witness: model coordinates in metres,
//! every point with how far the true one may lie from it, and none where the
//! spot was not measured. It is never a stand-in: a walk that was not measured
//! has no walk, not the straight line between its ends.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{ObjectId, WitnessBox, WitnessPoint};

/// How far a point left out of a [`Walk`] may lie from the straight line
/// between the points kept, in metres.
pub const STRAIGHT_WITHIN_METRES: f64 = 1.0e-6;

/// Where a piece of evidence was measured.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EvidencePlace {
    /// One spot: the door a walk passes, a point no walk leads away from.
    Point { at: WitnessPoint },
    /// The straight line something was measured along or lies along: the
    /// riser between two treads, the edge of a nosing.
    Segment {
        from: WitnessPoint,
        to: WitnessPoint,
    },
    /// A walk, as measured.
    Walk(Walk),
}

/// What one end of a [`Walk`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WalkEndRole {
    /// The point of the object farthest from every target.
    FarthestPoint,
    /// The object's representative point, which the walk starts from.
    Origin,
    /// The exit or destination the walk reaches.
    Target,
}

/// One end of a [`Walk`]: the object it lies on, and what it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WalkEnd {
    pub role: WalkEndRole,
    pub object: ObjectId,
}

/// Why a [`Walk`] was refused.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("a walk needs at least two points")]
pub struct WalkTooShort;

/// A walk as it was measured: its points in walking order, over storeys where
/// it climbs, and what its ends are.
///
/// It is one walk realizing what was measured, not the only one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "WalkWire")]
pub struct Walk {
    points: Vec<WitnessPoint>,
    from: WalkEnd,
    to: WalkEnd,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WalkWire {
    points: Vec<WitnessPoint>,
    from: WalkEnd,
    to: WalkEnd,
}

impl TryFrom<WalkWire> for Walk {
    type Error = WalkTooShort;
    fn try_from(wire: WalkWire) -> Result<Self, Self::Error> {
        Self::read(wire.points, wire.from, wire.to)
    }
}

impl Walk {
    fn read(points: Vec<WitnessPoint>, from: WalkEnd, to: WalkEnd) -> Result<Self, WalkTooShort> {
        if points.len() < 2 {
            return Err(WalkTooShort);
        }
        Ok(Self { points, from, to })
    }

    /// The walk over `points`, those left out that lie on the straight line
    /// between the ones before and after, to [`STRAIGHT_WITHIN_METRES`].
    ///
    /// # Errors
    ///
    /// Fewer than two points.
    pub fn try_new(
        points: Vec<WitnessPoint>,
        from: WalkEnd,
        to: WalkEnd,
    ) -> Result<Self, WalkTooShort> {
        Self::read(straightened(points), from, to)
    }

    /// Its points, in walking order.
    #[must_use]
    pub fn points(&self) -> &[WitnessPoint] {
        &self.points
    }

    /// What it starts from.
    #[must_use]
    pub fn from(&self) -> &WalkEnd {
        &self.from
    }

    /// What it leads to.
    #[must_use]
    pub fn to(&self) -> &WalkEnd {
        &self.to
    }

    /// Its length in plan, in metres.
    #[must_use]
    pub fn plan_length_metres(&self) -> f64 {
        self.points
            .windows(2)
            .map(|pair| {
                let ([ax, ay, _], [bx, by, _]) = (pair[0].metres(), pair[1].metres());
                (bx - ax).hypot(by - ay)
            })
            .sum()
    }
}

/// How far `at` lies from the line from `from` to `to`; infinite where it
/// does not lie between them.
fn aside(from: [f64; 3], to: [f64; 3], at: [f64; 3]) -> f64 {
    let minus = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[2].mul_add(b[2], a[0].mul_add(b[0], a[1] * b[1]));
    let (line, off) = (minus(to, from), minus(at, from));
    let long = dot(line, line);
    let along = dot(off, line) / long;
    if !(0.0..=1.0).contains(&along) {
        return f64::INFINITY;
    }
    let foot = line.map(|part| part * along);
    let away = minus(off, foot);
    dot(away, away).sqrt()
}

fn straightened(points: Vec<WitnessPoint>) -> Vec<WitnessPoint> {
    let mut kept: Vec<WitnessPoint> = Vec::with_capacity(points.len());
    // The points between the last kept one and the one before `next`.
    let mut passed: Vec<WitnessPoint> = Vec::new();
    for next in points {
        let Some(start) = kept.last() else {
            kept.push(next);
            continue;
        };
        let straight = passed.iter().all(|point| {
            aside(start.metres(), next.metres(), point.metres()) <= STRAIGHT_WITHIN_METRES
        });
        if !straight && let Some(turn) = passed.last().copied() {
            kept.push(turn);
            passed.clear();
        }
        passed.push(next);
    }
    kept.extend(passed.last());
    kept
}

impl EvidencePlace {
    /// Its points, in order.
    pub fn points(&self) -> impl Iterator<Item = WitnessPoint> + '_ {
        let (ends, walk): ([Option<WitnessPoint>; 2], &[WitnessPoint]) = match self {
            Self::Point { at } => ([Some(*at), None], &[]),
            Self::Segment { from, to } => ([Some(*from), Some(*to)], &[]),
            Self::Walk(walk) => ([None, None], &walk.points),
        };
        ends.into_iter().flatten().chain(walk.iter().copied())
    }

    /// The smallest box holding it: what a viewer frames to show it.
    #[must_use]
    pub fn frame(&self) -> WitnessBox {
        let mut points = self.points().map(|point| point.metres());
        // Every place has a point.
        let first = points.next().unwrap_or_default();
        let (min, max) = points.fold((first, first), |(min, max), point| {
            (
                [0, 1, 2].map(|axis| f64::min(min[axis], point[axis])),
                [0, 1, 2].map(|axis| f64::max(max[axis], point[axis])),
            )
        });
        WitnessBox::around(min, max)
    }

    /// The objects it names, to be renamed with the rest of a report.
    pub fn objects_mut(&mut self) -> impl Iterator<Item = &mut ObjectId> {
        match self {
            Self::Walk(walk) => vec![&mut walk.from.object, &mut walk.to.object],
            Self::Point { .. } | Self::Segment { .. } => Vec::new(),
        }
        .into_iter()
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // Points are compared exactly.
mod tests {
    use super::*;
    use crate::SourceId;

    fn point(metres: [f64; 3]) -> WitnessPoint {
        WitnessPoint::try_new(metres, 0.0).unwrap()
    }

    fn end(role: WalkEndRole, name: &str) -> WalkEnd {
        WalkEnd {
            role,
            object: ObjectId::new(SourceId::new("test", "a").unwrap(), name).unwrap(),
        }
    }

    fn walk(points: &[[f64; 3]]) -> Result<Walk, WalkTooShort> {
        Walk::try_new(
            points.iter().copied().map(point).collect(),
            end(WalkEndRole::FarthestPoint, "room"),
            end(WalkEndRole::Target, "exit"),
        )
    }

    fn kept(points: &[[f64; 3]]) -> Vec<[f64; 3]> {
        let walk = walk(points).unwrap();
        walk.points().iter().map(WitnessPoint::metres).collect()
    }

    #[test]
    fn a_walk_keeps_its_turns_and_drops_what_lies_straight_between() {
        let turns = [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 3.0, 0.0]];
        let drawn = [
            turns[0],
            [1.0, 0.0, 0.0],
            [3.0, 0.0, 0.0],
            turns[1],
            [4.0, 1.0, 0.0],
            turns[2],
        ];
        assert_eq!(kept(&drawn), turns);
        assert_eq!(walk(&drawn).unwrap().plan_length_metres(), 7.0);
        // The foot of a stair is a turn though the plan is straight, and so is
        // the end of a dead end walked into and back.
        let climb = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [4.0, 0.0, 1.0]];
        assert_eq!(kept(&climb), climb);
        let back = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        assert_eq!(kept(&back), back);
        // A point said twice is one.
        assert_eq!(
            kept(&[turns[0], turns[1], turns[1], turns[2]]),
            turns,
            "a point said twice"
        );
    }

    #[test]
    fn many_small_bends_are_not_taken_for_a_straight_line() {
        let bend = |step: i32| {
            let at = f64::from(step) * 0.01;
            [at.cos(), at.sin(), 0.0]
        };
        let arc: Vec<[f64; 3]> = (0..=100).map(bend).collect();
        assert_eq!(kept(&arc), arc);
    }

    #[test]
    fn a_walk_of_one_point_is_none() {
        assert_eq!(walk(&[[0.0; 3]]), Err(WalkTooShort));
        let json = serde_json::json!({
            "kind": "walk", "points": [],
            "from": end(WalkEndRole::Origin, "a"), "to": end(WalkEndRole::Target, "b"),
        });
        assert!(serde_json::from_value::<EvidencePlace>(json).is_err());
    }

    #[test]
    fn places_round_trip_and_are_framed() {
        let (low, high) = (point([0.0, 1.0, 0.0]), point([2.0, 0.0, 0.5]));
        let walk = walk(&[[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 3.0, 1.0]]).unwrap();
        for (place, kind, max) in [
            (EvidencePlace::Point { at: high }, "point", [2.0, 0.0, 0.5]),
            (
                EvidencePlace::Segment {
                    from: low,
                    to: high,
                },
                "segment",
                [2.0, 1.0, 0.5],
            ),
            (EvidencePlace::Walk(walk), "walk", [4.0, 3.0, 1.0]),
        ] {
            let json = serde_json::to_value(&place).unwrap();
            assert_eq!(json["kind"], kind);
            assert_eq!(
                serde_json::from_value::<EvidencePlace>(json).unwrap(),
                place
            );
            assert_eq!(place.frame().max(), max);
        }
    }
}
