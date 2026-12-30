//! `flight_sides`: what stands along each side of a stair flight, or of each
//! run of a ramp, measured as `guard_edges` measures a level edge, with
//! heights above the pitch line.
//!
//! The side of a flight runs through the ends of its nosings, so along a
//! winding flight it is as many straight pieces as the flight has goings. It
//! begins at the first nosing and ends where a straight flight meets the
//! floor it leads to, at the last nosing of a turning one. A side that has no
//! length, as at the newel of a spiral, is none.

use std::cell::RefCell;

use axioval_engine::{
    ElevationInterval, GuardServiceHandle, GuardSide, MeasuredMember, MeasuredProvider,
    Measurement, MemberValue, MetricDirection, NotEvaluatedReason, PropertyResolutionError,
    RuleContext, TreadFlight, WalkingLine, WalkingSurfaceServiceHandle, across,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId};

use super::measured::edge_member;
use super::{BARRIER_OPENING_M, guard_search, unmeasured_reason};
use crate::measured_kinds::{refused, selection};
use crate::places::{END, KEY, Place, START, keep_unique, key, length as metres};
use crate::support::{Unavailable, local_origin};

/// Measures what stands along the sides of flights and ramps.
pub(crate) struct SideMeasures;

const SIDES: &str = "flight_sides";

/// The fields of an edge a side states too; how far the next landing lies
/// and what may be climbed are not measured of a slope.
const STATED: [&str; 6] = [
    "guarded_height",
    "tallest_barrier",
    "tallest",
    "partial_height",
    "barrier_share",
    "landing_fall",
];

/// A point of a side: in plan, between two heights, known within a bound.
#[derive(Clone, Copy)]
struct At {
    plan: [f64; 2],
    height: ElevationInterval,
    within: f64,
}

/// One side: the run it belongs to, whether it is the left one seen
/// climbing, and its points from the lowest.
struct Line {
    run: usize,
    left: bool,
    points: Vec<At>,
}

fn incomplete(why: String) -> Unavailable {
    (NotEvaluatedReason::IncompleteEvidence, why)
}

/// The point `along` a direction and `beside` it.
fn framed(
    direction: MetricDirection,
    (along, beside): (ElevationInterval, ElevationInterval),
    height: ElevationInterval,
) -> At {
    let middle = |at: ElevationInterval| f64::midpoint(at.lower_metres(), at.upper_metres());
    let half = |at: ElevationInterval| (at.upper_metres() - at.lower_metres()) / 2.0;
    let ([dx, dy, _], [ax, ay, _]) = (direction.components(), across(direction).components());
    let (forward, aside) = (middle(along), middle(beside));
    At {
        plan: [
            forward.mul_add(dx, aside * ax),
            forward.mul_add(dy, aside * ay),
        ],
        height,
        within: half(along) + half(beside),
    }
}

/// Both sides of a straight stretch through `(along, sides, height)`, lowest
/// first; across a direction the greater position is the left.
fn straight(
    run: usize,
    direction: MetricDirection,
    stations: &[(
        ElevationInterval,
        (ElevationInterval, ElevationInterval),
        ElevationInterval,
    )],
) -> [Line; 2] {
    [true, false].map(|left| Line {
        run,
        left,
        points: stations
            .iter()
            .map(|(along, (lower, higher), height)| {
                let beside = if left { *higher } else { *lower };
                framed(direction, (*along, beside), *height)
            })
            .collect(),
    })
}

fn flight_lines(flight: &TreadFlight) -> Result<Vec<Line>, String> {
    let treads = flight.treads();
    match flight.walking_line() {
        WalkingLine::Straight(direction) => {
            let mut stations = Vec::with_capacity(treads.len() + 1);
            for (index, tread) in treads.iter().enumerate() {
                let sides = tread.sides().ok_or_else(|| {
                    message!(
                        "tread {tread} fills no rectangle across the flight, so where its sides \
                         run is not known",
                        tread = index + 1
                    )
                })?;
                stations.push((tread.front(), sides, tread.elevation()));
            }
            if flight.ends_in_riser()
                && let Some(last) = treads.last()
                && let Some(sides) = last.sides()
            {
                stations.push((last.back(), sides, flight.arrives_at()));
            }
            Ok(straight(1, *direction, &stations).into())
        }
        WalkingLine::Turning(_) => {
            let mut nosings = Vec::with_capacity(treads.len());
            for (index, tread) in treads.iter().enumerate() {
                let nosing = tread.nosing().ok_or_else(|| {
                    message!(
                        "the nosing of tread {tread} is not measured, so where the sides run is \
                         not known",
                        tread = index + 1
                    )
                })?;
                nosings.push((nosing, tread.elevation()));
            }
            let middle = |index: usize| {
                let (from, to) = (nosings[index].0.from(), nosings[index].0.to());
                [0, 1].map(|axis| f64::midpoint(from[axis], to[axis]))
            };
            let count = nosings.len();
            let mut lines = [true, false].map(|left| Line {
                run: 1,
                left,
                points: Vec::with_capacity(count),
            });
            if count < 2 {
                return Err("the flight has a single nosing, so no side to follow".to_owned());
            }
            for (index, (nosing, height)) in nosings.iter().enumerate() {
                // Climbing from this nosing to the next, onto the last from
                // the one before it.
                let (here, next) = if index + 1 < count {
                    (middle(index), middle(index + 1))
                } else {
                    (middle(index - 1), middle(index))
                };
                let ahead = [next[0] - here[0], next[1] - here[1]];
                let (from, to) = (nosing.from(), nosing.to());
                let aside = [to[0] - from[0], to[1] - from[1]];
                let (left, right) = if ahead[0] * aside[1] - ahead[1] * aside[0] > 0.0 {
                    (to, from)
                } else {
                    (from, to)
                };
                for (line, plan) in lines.iter_mut().zip([left, right]) {
                    line.points.push(At {
                        plan,
                        height: *height,
                        within: nosing.radius(),
                    });
                }
            }
            Ok(lines.into())
        }
    }
}

/// The sides of `object`, lowest run first, the left one before the right.
fn lines(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<(Vec<Line>, Evidence), Unavailable> {
    if call.choice("of") != Some("ramp") {
        let offset = match call.argument("walking_line_offset") {
            Some(MeasuredArgument::Length(offset)) => Some(*offset),
            _ => None,
        };
        let flight = crate::stair_geometry::items::flight(context, object, offset)?;
        let lines = flight_lines(&flight).map_err(incomplete)?;
        return Ok((lines, flight.evidence().clone()));
    }
    let service = context
        .services
        .get::<WalkingSurfaceServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "the walking-surface service is not registered".to_owned(),
            )
        })?;
    let ramp = service
        .measure_sloped_runs(object)
        .map_err(|error| crate::stair_geometry::service_error(&error))?;
    let mut lines = Vec::new();
    for (index, run) in ramp.runs().iter().enumerate() {
        let sides = run.sides().ok_or_else(|| {
            incomplete(message!(
                "run {run} fills no rectangle along its slope, so where its sides run is not \
                 known",
                run = index + 1
            ))
        })?;
        lines.extend(straight(
            index + 1,
            run.direction(),
            &[
                (run.start(), sides, run.bottom()),
                (run.end(), sides, run.top()),
            ],
        ));
    }
    Ok((lines, ramp.evidence().clone()))
}

/// Half a millimetre: points nearer in plan are one, and a side no longer is
/// none.
const APART: f64 = 5.0e-4;

/// `line` as the guard service follows it; `None` where it has no length.
fn side(object: &ObjectId, line: &Line) -> Result<Option<GuardSide>, Unavailable> {
    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut within: f64 = 0.0;
    for at in &line.points {
        let (low, high) = (at.height.lower_metres(), at.height.upper_metres());
        let [x, y] = at.plan;
        within = within.max(at.within).max((high - low) / 2.0);
        if points
            .last()
            .is_none_or(|last| (last[0] - x).hypot(last[1] - y) > APART)
        {
            points.push([x, y, f64::midpoint(low, high)]);
        }
    }
    if points.len() < 2 {
        return Ok(None);
    }
    GuardSide::try_new(object.clone(), points, within)
        .map(Some)
        .map_err(|error| (unmeasured_reason(&error), error.to_string()))
}

fn number(call: &MeasuredCall, key: &str) -> Option<f64> {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value)) => Some(*value),
        _ => None,
    }
}

fn sides(
    context: &RuleContext<'_>,
    call: &MeasuredCall,
    object: &ObjectId,
) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), Unavailable> {
    let (lines, cited) = lines(call, object, context)?;
    let gap = |key: &str| number(call, key).unwrap_or(0.0);
    let gaps = [
        gap("barrier_gap"),
        gap("platform_gap"),
        gap("landing_gap"),
        0.0,
        number(call, "barrier_opening").unwrap_or(BARRIER_OPENING_M),
    ];
    let mut search = guard_search(gaps).ok_or_else(|| {
        (
            NotEvaluatedReason::InvalidDeclaration,
            "the gaps do not define a usable search".to_owned(),
        )
    })?;
    // An object a selection cannot decide might be the railing.
    let picked = |key: &str| -> Result<Option<Vec<ObjectId>>, Unavailable> {
        match selection(context, call, key, Some(object))
            .map_err(crate::selection::property_error)?
        {
            Some(picked) if !picked.undecided.is_empty() => Err(incomplete(message!(
                "`{parameter}` cannot be decided for {undecided_count} object(s)",
                parameter = picked.parameter,
                undecided_count = picked.undecided.len()
            ))),
            picked => Ok(picked.map(|picked| picked.matched.into_iter().collect())),
        }
    };
    if let Some(barriers) = picked("barriers")? {
        search = search.with_barrier_candidates(barriers);
    }
    if let Some(landings) = picked("landings")? {
        search = search.with_landing_candidates(landings);
    }
    let mut asked = Vec::new();
    let mut stated = Vec::new();
    for line in &lines {
        if let Some(side) = side(object, line)? {
            asked.push(side);
            stated.push(line);
        }
    }
    if asked.is_empty() {
        return Err(incomplete("no side has a length".to_owned()));
    }
    let measured = context
        .services
        .get::<GuardServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "guard service is not registered".to_owned(),
            )
        })?
        .measure_guard_sides(&search, &asked)
        .map_err(|error| (unmeasured_reason(&error), error.to_string()))?;
    let exact = measured.evidence().exact && cited.exact;
    let origin = local_origin(context, &object.source);
    let total = stated.len();
    let mut members: Vec<MeasuredMember> = stated
        .iter()
        .zip(measured.edges())
        .enumerate()
        .map(|(index, (line, edge))| {
            let at = |field: &str| format!("{SIDES}:{object}#{}/{total}:{field}", index + 1);
            let edge = edge_member(exact, call, edge, &RefCell::default(), &at);
            let stated = edge
                .fields
                .into_iter()
                .filter(|(name, _)| STATED.contains(name));
            MeasuredMember {
                fields: stated.chain(placed(line, origin, &at)).collect(),
                ..edge
            }
        })
        .collect();
    keep_unique(&mut members);
    Ok((members, vec![measured.evidence().clone(), cited]))
}

/// Which side it is, where it starts and ends, how long it is and its key.
fn placed(
    line: &Line,
    origin: axioval_engine::LocalOrigin,
    at: &dyn Fn(&str) -> String,
) -> Vec<(&'static str, MemberValue)> {
    #[allow(clippy::cast_precision_loss)]
    let run = line.run as f64;
    let mut fields = vec![
        (
            "run",
            MemberValue::Measured(Measurement::Value {
                lower: run,
                upper: run,
                dimension: None,
                locator: at("run"),
            }),
        ),
        (
            "left",
            MemberValue::Truth {
                value: line.left,
                locator: at("left"),
            },
        ),
    ];
    let (first, last) = (line.points[0], line.points[line.points.len() - 1]);
    let ends = [first, last].map(|end| {
        let height = (end.height.lower_metres(), end.height.upper_metres());
        Place::new(origin, end.plan, end.within, Some(height))
    });
    let (mut long, mut off) = (0.0, 0.0);
    for pair in line.points.windows(2) {
        let height = |at: At| f64::midpoint(at.height.lower_metres(), at.height.upper_metres());
        let rise = height(pair[1]) - height(pair[0]);
        long += (pair[1].plan[0] - pair[0].plan[0])
            .hypot(pair[1].plan[1] - pair[0].plan[1])
            .hypot(rise);
        off += pair
            .iter()
            .map(|at| at.within + (at.height.upper_metres() - at.height.lower_metres()) / 2.0)
            .sum::<f64>();
    }
    fields.extend(ends[0].fields(START, at));
    fields.extend(ends[1].fields(END, at));
    fields.push((
        "length",
        metres(((long - off).max(0.0), long + off), at("length")),
    ));
    fields.push((KEY, key("side", &ends)));
    fields
}

impl MeasuredProvider for SideMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[SIDES]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        let _ = (call, object, context);
        Err(PropertyResolutionError::InvalidRequest)
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        sides(context, call, object)
            .map(|(members, _)| members)
            .map_err(refused(call.name(), object))
    }

    fn members_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        sides(context, call, object).map_err(refused(call.name(), object))
    }
}

#[cfg(test)]
mod tests {
    use super::{ElevationInterval, flight_lines};
    use axioval_engine::{PlanSegment, Tread, TreadFlight, TreadFlightRequest, WalkingLine};
    use axioval_ir::{Evidence, ObjectId, SourceId};

    /// A flight winding anticlockwise about a newel at the origin, its
    /// nosings drawn from the newel out or from outside in.
    #[test]
    fn the_sides_of_a_winding_flight_run_through_the_ends_of_its_nosings() {
        let at = |value: f64| ElevationInterval::try_new(value, value).unwrap();
        let ray = |step: u32, radius: f64| {
            let angle = 0.4 * f64::from(step);
            [radius * angle.cos(), radius * angle.sin()]
        };
        for turned in [false, true] {
            let treads: Vec<Tread> = (0..5)
                .map(|step| {
                    let front = 0.4 * f64::from(step);
                    let (inner, outer) = (ray(step, 0.3), ray(step, 1.3));
                    let (from, to) = if turned {
                        (outer, inner)
                    } else {
                        (inner, outer)
                    };
                    Tread::try_new(at(0.2 * f64::from(step + 1)), at(front), at(front + 0.4))
                        .unwrap()
                        .with_nosing(PlanSegment::try_new(from, to, 0.0).unwrap())
                })
                .collect();
            let source = SourceId::new("test", "model").unwrap();
            let flight = TreadFlight::try_new(
                TreadFlightRequest::new(ObjectId::new(source.clone(), "flight").unwrap()),
                WalkingLine::Turning((0..5).map(|step| ray(step, 0.8)).collect()),
                at(0.0),
                at(1.0),
                treads,
                Evidence::exact(source, "flight"),
            )
            .unwrap();
            let lines = flight_lines(&flight).unwrap();
            assert_eq!(lines.len(), 2);
            for line in lines {
                // Climbing anticlockwise, the newel is on the left.
                let radius = if line.left { 0.3 } else { 1.3 };
                assert_eq!(line.points.len(), 5);
                for point in line.points {
                    let [x, y] = point.plan;
                    assert!((x.hypot(y) - radius).abs() < 1e-9);
                }
            }
        }
    }
}
