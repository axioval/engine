//! Where a measured member lies, and the key it keeps (#621).
//!
//! A place is stated in the coordinates of the model, in metres: a member
//! along something by its start and end, one at a point by its position.
//!
//! A key is made of nothing but such coordinates, each brought to a
//! millimetre, so it is the same whatever the model numbers its entities and
//! in whatever order it lists them. Two deliveries of one model differ by
//! rounding: a coordinate that close to where one millimetre becomes the next
//! has no key, rather than one that may change. The steps lie off the values
//! models are drawn to (whole, half and quarter millimetres, sixteenths of
//! an inch), which are far enough from one.

use std::collections::BTreeMap;

use axioval_engine::template::Placing;
use axioval_engine::{
    ElevationInterval, LocalOrigin, MeasuredMember, Measurement, MemberValue, MetricDirection,
    MetricPoint, across,
};
use axioval_ir::{
    EvidencePlace, ObjectId, QuantityDimension, Walk, WalkEnd, WalkEndRole, WitnessPoint,
};

/// How far two deliveries of one model may put a point apart, in metres.
const DELIVERED: f64 = 1.0e-6;

/// Where between two whole millimetres one becomes the next.
const STEP_AT: f64 = 0.37;

/// A point in model coordinates and how far the true one may lie from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
    pub(crate) plan: [f64; 2],
    pub(crate) within: f64,
    /// The least and greatest height it may have; `None` where only its plan
    /// is known.
    pub(crate) height: Option<(f64, f64)>,
}

impl Place {
    /// `plan`, known `within` metres in the frame `origin` states, in model
    /// coordinates.
    pub(crate) fn new(
        origin: LocalOrigin,
        plan: [f64; 2],
        within: f64,
        height: Option<(f64, f64)>,
    ) -> Self {
        let (plan, rounding) = origin.to_model_bounded(plan);
        Self {
            plan,
            within: within + rounding,
            height,
        }
    }

    /// The point `along` a horizontal `direction` and `beside` it across, as
    /// the walking-surface service states positions, in model coordinates.
    pub(crate) fn framed(
        origin: LocalOrigin,
        direction: MetricDirection,
        (along, beside): (ElevationInterval, ElevationInterval),
        height: Option<ElevationInterval>,
    ) -> Self {
        let middle = |at: ElevationInterval| f64::midpoint(at.lower_metres(), at.upper_metres());
        let half = |at: ElevationInterval| (at.upper_metres() - at.lower_metres()) / 2.0;
        let (forward, aside) = (middle(along), middle(beside));
        let [dx, dy, _] = direction.components();
        let [ax, ay, _] = across(direction).components();
        // A rotation of two rounded positions rounds by a few units in the
        // last place of the greater.
        let rounding = 8.0 * f64::EPSILON * forward.abs().max(aside.abs());
        Self::new(
            origin,
            [
                forward.mul_add(dx, aside * ax),
                forward.mul_add(dy, aside * ay),
            ],
            half(along) + half(beside) + rounding,
            height.map(|at| (at.lower_metres(), at.upper_metres())),
        )
    }

    /// The point, as evidence states it; `None` where its height is unknown.
    pub(crate) fn spot(&self) -> Option<EvidencePlace> {
        let (low, high) = self.height?;
        let [x, y] = self.plan;
        WitnessPoint::try_new(
            [x, y, f64::midpoint(low, high)],
            self.within + (high - low) / 2.0,
        )
        .ok()
        .map(|at| EvidencePlace::Point { at })
    }

    /// Its coordinates under `names`, as fields.
    pub(crate) fn fields(
        &self,
        names: [&'static str; 3],
        at: &dyn Fn(&str) -> String,
    ) -> Vec<(&'static str, MemberValue)> {
        let mut fields: Vec<_> = (0..2)
            .map(|axis| {
                let value = self.plan[axis];
                let value = (value - self.within, value + self.within);
                (names[axis], length(value, at(names[axis])))
            })
            .collect();
        if let Some(height) = self.height {
            fields.push((names[2], length(height, at(names[2]))));
        }
        fields
    }

    /// The least and the greatest whole millimetre each of its coordinates may
    /// be brought to in another delivery.
    fn millimetres(&self) -> impl Iterator<Item = (f64, f64)> {
        let height = self.height.map(|(low, high)| f64::midpoint(low, high));
        self.plan.into_iter().chain(height).map(|metres| {
            let millimetres = metres.mul_add(1000.0, 1.0 - STEP_AT);
            let slack = DELIVERED * 1000.0;
            // `+ 0.0` keeps a negative zero from being a key of its own.
            (
                (millimetres - slack).floor() + 0.0,
                (millimetres + slack).floor() + 0.0,
            )
        })
    }

    /// Its coordinates to the millimetre, `None` where one lies too close to
    /// a step.
    fn shown(&self) -> Option<String> {
        let steps: Option<Vec<String>> = self
            .millimetres()
            .map(|(low, high)| low.total_cmp(&high).is_eq().then(|| format!("{low:.0}")))
            .collect();
        steps.map(|steps| steps.join(","))
    }
}

/// The two ends of what has neither a first nor a last, in the order another
/// delivery gives them too: the one with the lesser x first, to the millimetre,
/// then y, then the height.
pub(crate) fn ordered([a, b]: [Place; 2]) -> [Place; 2] {
    let earlier = b
        .millimetres()
        .zip(a.millimetres())
        .map(|((b, _), (a, _))| b.total_cmp(&a))
        .find(|order| order.is_ne());
    if earlier == Some(std::cmp::Ordering::Less) {
        [b, a]
    } else {
        [a, b]
    }
}

/// The field holding a member's key.
pub(crate) const KEY: &str = "key";

/// The fields saying where a member lies.
pub(crate) const PLACING: [&str; 11] = [
    "start_x", "start_y", "start_z", "end_x", "end_y", "end_z", "length", KEY, "x", "y", "z",
];

pub(crate) const POINT: [&str; 3] = ["x", "y", "z"];
pub(crate) const START: [&str; 3] = ["start_x", "start_y", "start_z"];
pub(crate) const END: [&str; 3] = ["end_x", "end_y", "end_z"];

pub(crate) fn length((lower, upper): (f64, f64), locator: String) -> MemberValue {
    MemberValue::Measured(Measurement::Value {
        lower,
        upper,
        dimension: Some(QuantityDimension::Length),
        locator,
    })
}

/// The fields `names` of a place that cannot be told, and why.
pub(crate) fn untold(
    names: impl IntoIterator<Item = &'static str>,
    why: &str,
) -> Vec<(&'static str, MemberValue)> {
    names
        .into_iter()
        .map(|name| {
            let why = why.to_owned();
            (name, MemberValue::Undecided { why })
        })
        .collect()
}

/// The middle between a surface's two sides.
pub(crate) fn midway(
    (left, right): (ElevationInterval, ElevationInterval),
) -> Option<ElevationInterval> {
    ElevationInterval::try_new(
        f64::midpoint(left.lower_metres(), right.lower_metres()),
        f64::midpoint(left.upper_metres(), right.upper_metres()),
    )
    .ok()
}

/// A point of a walk in model coordinates, `origin` the frame it was walked in.
fn walked_point(origin: LocalOrigin, point: &MetricPoint) -> Option<WitnessPoint> {
    let [x, y, z] = point.coordinates_metres();
    let ([x, y], rounding) = origin.to_model_bounded([x, y]);
    WitnessPoint::try_new([x, y, z], point.within_metres() + rounding).ok()
}

/// The spot `point` of a walk, as evidence states it.
pub(crate) fn spot(origin: LocalOrigin, point: &MetricPoint) -> Option<EvidencePlace> {
    walked_point(origin, point).map(|at| EvidencePlace::Point { at })
}

/// The walk over `points` from `from` to the target `to`, as evidence states
/// it; `None` where it has no length.
pub(crate) fn walk(
    origin: LocalOrigin,
    points: &[MetricPoint],
    (role, from): (WalkEndRole, &ObjectId),
    to: &ObjectId,
) -> Option<EvidencePlace> {
    let points: Option<Vec<WitnessPoint>> = points
        .iter()
        .map(|point| walked_point(origin, point))
        .collect();
    Walk::try_new(
        points?,
        WalkEnd {
            role,
            object: from.clone(),
        },
        WalkEnd {
            role: WalkEndRole::Target,
            object: to.clone(),
        },
    )
    .ok()
    .map(EvidencePlace::Walk)
}

/// The bounds of a member's number, `None` where it has none.
fn bounds(member: &MeasuredMember, field: &str) -> Option<(f64, f64)> {
    let MemberValue::Measured(measured) = member.fields.get(field)? else {
        return None;
    };
    match measured.parts().0 {
        Measurement::Value { lower, upper, .. }
        | Measurement::Rounded { lower, upper, .. }
        | Measurement::Cited { lower, upper, .. } => Some((*lower, *upper)),
        _ => None,
    }
}

/// The point a member states by the three fields `names`.
fn stated(member: &MeasuredMember, names: [&str; 3]) -> Option<WitnessPoint> {
    let [x, y, z] = names.map(|name| bounds(member, name));
    let sides = [x?, y?, z?];
    // No coordinate lies farther than half its interval from the middle.
    let off = sides
        .map(|(lower, upper)| (upper - lower) / 2.0)
        .into_iter()
        .fold(0.0_f64, f64::hypot);
    let middle = sides.map(|(lower, upper)| f64::midpoint(lower, upper));
    WitnessPoint::try_new(middle, off).ok()
}

/// The middle of the edge a member states.
fn mid_edge(member: &MeasuredMember) -> Option<WitnessPoint> {
    let (start, end) = (stated(member, START)?, stated(member, END)?);
    let (a, b) = (start.metres(), end.metres());
    WitnessPoint::try_new(
        [0, 1, 2].map(|axis| f64::midpoint(a[axis], b[axis])),
        start.deviation_metres().max(end.deviation_metres()),
    )
    .ok()
}

/// What `placing` marks of `member`, the one before it in its list `before`;
/// `None` where what it is taken from was not measured.
pub(crate) fn of_item(
    placing: Placing,
    member: &MeasuredMember,
    before: Option<&MeasuredMember>,
) -> Option<EvidencePlace> {
    let risen = |point: WitnessPoint, (lower, upper): (f64, f64)| {
        let [x, y, z] = point.metres();
        WitnessPoint::try_new(
            [x, y, z + f64::midpoint(lower, upper)],
            point.deviation_metres() + (upper - lower).abs() / 2.0,
        )
        .ok()
    };
    match placing {
        Placing::Own => match (stated(member, START), stated(member, END)) {
            (Some(from), Some(to)) => Some(EvidencePlace::Segment { from, to }),
            _ => stated(member, POINT).map(|at| EvidencePlace::Point { at }),
        },
        Placing::Riser { height } => {
            let (lower, upper) = bounds(member, height)?;
            let (from, to) = if let Some(top) = mid_edge(member) {
                (risen(top, (-upper, -lower))?, top)
            } else {
                let foot =
                    member
                        .evidence
                        .iter()
                        .find_map(|cited| match cited.place.as_deref() {
                            Some(EvidencePlace::Point { at }) => Some(*at),
                            _ => None,
                        })?;
                (foot, risen(foot, (lower, upper))?)
            };
            Some(EvidencePlace::Segment { from, to })
        }
        Placing::FromPrevious => Some(EvidencePlace::Segment {
            from: mid_edge(before?)?,
            to: mid_edge(member)?,
        }),
    }
}

/// The key of what `kind` names at `places`, as the field `key`: not
/// evaluated where one of them lies too close to a step.
pub(crate) fn key(kind: &str, places: &[Place]) -> MemberValue {
    let shown: Option<Vec<String>> = places.iter().map(Place::shown).collect();
    shown.map_or_else(
        || MemberValue::Undecided {
            why: "it has no lasting key: a coordinate lies so close to where one millimetre \
                  becomes the next that another delivery may round it to either"
                .to_owned(),
        },
        |shown| MemberValue::Text {
            text: format!("{kind}:{}", shown.join("/")),
        },
    )
}

/// Leaves the key of every member not evaluated that another of the list has
/// too: a key names one of them or none.
pub(crate) fn keep_unique(members: &mut [MeasuredMember]) {
    let mut held: BTreeMap<String, usize> = BTreeMap::new();
    let text = |member: &MeasuredMember| match member.fields.get("key") {
        Some(MemberValue::Text { text }) => Some(text.clone()),
        _ => None,
    };
    for key in members.iter().filter_map(text) {
        *held.entry(key).or_default() += 1;
    }
    held.retain(|_, count| *count > 1);
    if held.is_empty() {
        return;
    }
    for member in members {
        if text(member).is_some_and(|key| held.contains_key(&key))
            && let Some(key) = member.fields.get_mut("key")
        {
            *key = MemberValue::Undecided {
                why: "it has no lasting key: another member of the list lies at the same \
                      millimetre"
                    .to_owned(),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(plan: [f64; 2]) -> Place {
        Place::new(LocalOrigin::default(), plan, 0.0, None)
    }

    #[test]
    fn a_key_outlasts_rounding_and_changes_with_the_place() {
        for drawn in [
            0.0,
            1.0,
            -2.5,
            0.0125,
            0.012_25,
            0.254 / 16.0,
            5_653_000.017,
        ] {
            let first = key("edge", &[at([drawn, 0.0])]);
            assert!(matches!(first, MemberValue::Text { .. }), "{drawn}");
            for off in [1e-9, -1e-9, 5e-7, -5e-7] {
                assert_eq!(first, key("edge", &[at([drawn + off, off])]), "{drawn}");
            }
            for off in [0.001, -0.001, 0.02] {
                assert_ne!(first, key("edge", &[at([drawn + off, 0.0])]), "{drawn}");
            }
        }
        assert_eq!(
            key("edge", &[at([12.0, -0.0])]),
            MemberValue::Text {
                text: "edge:12000,0".to_owned()
            }
        );
    }

    /// Which end is told first, and a rounding between them, leave the order
    /// of two ends as it is.
    #[test]
    fn two_ends_are_ordered_whichever_is_told_first() {
        let (a, b) = (at([2.0, 1.0]), at([2.0 - 1e-9, 5.0]));
        for ends in [[a, b], [b, a]] {
            assert_eq!(ordered(ends), [a, b]);
        }
        let low = at([-3.0, 9.0]);
        assert_eq!(ordered([a, low]), [low, a]);
    }

    #[test]
    fn a_coordinate_at_a_step_has_no_key() {
        for off in [0.0, 4e-7, -4e-7] {
            assert!(matches!(
                key("edge", &[at([3.000_37 + off, 0.0])]),
                MemberValue::Undecided { .. }
            ));
        }
    }

    #[test]
    fn members_at_one_place_have_no_key() {
        let member = |plan| MeasuredMember {
            certain: true,
            exact: true,
            fields: [("key", key("edge", &[at(plan)]))].into(),
            evidence: Vec::new(),
        };
        let mut members = vec![member([1.0, 0.0]), member([2.0, 0.0]), member([1.0, 0.0])];
        keep_unique(&mut members);
        let kept: Vec<bool> = members
            .iter()
            .map(|member| matches!(member.fields["key"], MemberValue::Text { .. }))
            .collect();
        assert_eq!(kept, [false, true, false]);
    }
}
