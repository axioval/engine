//! Where an object stands against the structural grids of its source:
//! `grid_distance`, and the member lists `grid_axes` and `grid_crossings`.
//!
//! The object is taken at a point in plan: the centre of its footprint, or its
//! placement's origin. The distances are the grid's
//! ([`axioval_engine::StructuralGrid`]), widened by how far the point and the
//! axes may lie from where they are computed. A source without a grid has no
//! distance: absent, never far.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, TAU};

use axioval_engine::{
    AgainstAxis, Citation, GridCurve, GridError, MeasuredMember, MeasuredProvider, Measurement,
    MemberValue, NotEvaluatedReason, ObjectFrameServiceHandle, PlanRectangle,
    PropertyResolutionError, RuleContext, StructuralGrid, StructuralGridServiceHandle,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::measured_kinds::{interval, refused};
use crate::orientation::{rectangle, rectangle_service};
use crate::support::{Unavailable, local_origin};

/// Measures objects against structural grids.
pub(crate) struct GridMeasures;

const DISTANCE: &str = "grid_distance";
const AXES: &str = "grid_axes";
const CROSSINGS: &str = "grid_crossings";

/// A plan point in the frame bodies are measured in, how far the object's own
/// may lie from it, and what it rests on.
struct Place {
    point: [f64; 2],
    off: f64,
    exact: bool,
    evidence: Evidence,
}

fn place(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Place, Unavailable> {
    if call.choice("of") == Some("placement") {
        let frames = context
            .services
            .get::<ObjectFrameServiceHandle>()
            .ok_or_else(|| {
                (
                    NotEvaluatedReason::MissingService,
                    "object-frame service is not registered".to_owned(),
                )
            })?;
        let frame = frames.object_frame(object).map_err(|error| {
            (
                NotEvaluatedReason::IncompleteEvidence,
                message!("the placement of {object}: {error}", object, error),
            )
        })?;
        let [x, y, _] = frame.frame().origin().coordinates_metres();
        return Ok(Place {
            point: [x, y],
            off: 0.0,
            exact: true,
            evidence: frame.evidence().clone(),
        });
    }
    let centre = rectangle_service(context)?
        .measure_centre(object)
        .map_err(|error| {
            (
                NotEvaluatedReason::IncompleteEvidence,
                message!("the centre of {object}: {error}", object, error),
            )
        })?;
    Ok(Place {
        point: centre.point(),
        off: centre.radius_metres(),
        exact: centre.is_exact(),
        evidence: centre.evidence().clone(),
    })
}

fn grid_error(error: &GridError) -> Unavailable {
    let reason = match error {
        GridError::InexactEvidence | GridError::Invalid(_) => NotEvaluatedReason::InvalidEvidence,
        _ => NotEvaluatedReason::IncompleteEvidence,
    };
    (reason, error.to_string())
}

/// The grids of `object`'s source `call` asks for, about the origin its bodies
/// are measured from.
fn grids(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<StructuralGrid>, Unavailable> {
    let service = context
        .services
        .get::<StructuralGridServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "no structural-grid service is registered".to_owned(),
            )
        })?;
    let origin = local_origin(context, &object.source).metres();
    let named = match call.argument("grid") {
        Some(MeasuredArgument::Text(name)) => Some(name.as_str()),
        _ => None,
    };
    Ok(service
        .grids(&object.source)
        .map_err(|error| grid_error(&error))?
        .into_iter()
        .filter(|grid| named.is_none_or(|name| grid.name() == Some(name)))
        .map(|grid| grid.seen_from(origin))
        .collect())
}

/// `value` within `off` of the true one, never below zero.
fn within(value: f64, off: f64) -> (f64, f64) {
    ((value - off).max(0.0), value + off)
}

/// The nearest of `distances`, each an interval: the true least of them lies
/// between the least lower and the least upper bound.
fn nearest(distances: impl Iterator<Item = (f64, f64)>) -> Option<(f64, f64)> {
    distances.reduce(|(lower, upper), (low, high)| (lower.min(low), upper.min(high)))
}

/// The acute angle between the long axis of `rectangle` and an axis where it
/// is nearest, or why there is none.
fn angle(
    rectangle: &Result<PlanRectangle, Unavailable>,
    curve: &GridCurve,
    against: &AgainstAxis,
    off: f64,
) -> Result<(f64, f64), String> {
    let rectangle = rectangle.as_ref().map_err(|(_, why)| why.clone())?;
    let long = rectangle.axes()[rectangle.long_axis()?];
    let [x, y] = against.direction;
    let turned = (long[0] * y - long[1] * x)
        .abs()
        .atan2((long[0] * x + long[1] * y).abs());
    // How far what the points may be off by turns either direction: an axis
    // over its length, an arc's tangent with the point it is nearest to.
    let curved = match curve {
        GridCurve::Straight { from, to, .. } => {
            2.0 * off / (to[0] - from[0]).hypot(to[1] - from[1])
        }
        GridCurve::Circular { radius, .. } => {
            let out = (against.offset + radius).max(0.0);
            if out > 2.0 * off {
                TAU * off / out
            } else {
                TAU
            }
        }
        GridCurve::Other(_) => TAU,
    };
    let error = rectangle.axis_error_radians() + curved + 8.0 * f64::EPSILON;
    let (lower, upper) = within(turned, error);
    Ok((lower, upper.min(FRAC_PI_2)))
}

/// The members of one of the lists, and what they rest on.
fn listed(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), Unavailable> {
    let grids = grids(call, object, context)?;
    let mut evidence: Vec<Evidence> = grids.iter().map(|grid| grid.evidence().clone()).collect();
    if grids.is_empty() {
        return Ok((Vec::new(), evidence));
    }
    let place = place(call, object, context)?;
    evidence.push(place.evidence.clone());
    let length = |value: (f64, f64), at: String| {
        MemberValue::Measured(interval(
            value,
            Some(QuantityDimension::Length),
            place.exact,
            at,
        ))
    };
    let text = |value: Option<&str>, at: &str| {
        value.map_or_else(
            || {
                MemberValue::Measured(Measurement::Absent {
                    locator: at.to_owned(),
                })
            },
            |text| MemberValue::Text {
                text: text.to_owned(),
            },
        )
    };
    let member = |fields| MeasuredMember {
        certain: true,
        exact: place.exact,
        fields,
        evidence: Vec::new(),
    };
    let mut members = Vec::new();
    if call.name() == CROSSINGS {
        for grid in &grids {
            for crossing in grid.crossings().map_err(|error| grid_error(&error))? {
                let called = grid.called(&crossing);
                let at = format!("{}:{called}", grid.evidence().locator);
                let [x, y] = crossing.point;
                let apart = (place.point[0] - x).hypot(place.point[1] - y);
                let off = place.off + grid.off() + crossing.off;
                let (first, second) = (&grid.axes()[crossing.first], &grid.axes()[crossing.second]);
                members.push(member(BTreeMap::from([
                    ("crossing", MemberValue::Text { text: called }),
                    ("distance", length(within(apart, off), at.clone())),
                    ("first", text(first.tag.as_deref(), &at)),
                    ("grid", text(grid.name(), &at)),
                    ("second", text(second.tag.as_deref(), &at)),
                ])));
            }
        }
        return Ok((members, evidence));
    }
    let rectangle = rectangle_service(context).and_then(|service| rectangle(service, object));
    if let Ok(rectangle) = &rectangle {
        evidence.push(rectangle.evidence().clone());
    }
    for grid in &grids {
        let against = grid
            .against(place.point)
            .map_err(|error| grid_error(&error))?;
        let off = place.off + 2.0 * grid.off();
        for (axis, against) in grid.axes().iter().zip(against) {
            let at = format!("{}:{}", grid.evidence().locator, axis.locator);
            let offset = (against.offset - off, against.offset + off);
            let angle = match angle(&rectangle, &axis.curve, &against, off) {
                Ok(angle) => MemberValue::Measured(interval(
                    angle,
                    Some(QuantityDimension::PlaneAngle),
                    place.exact && rectangle.as_ref().is_ok_and(PlanRectangle::is_exact),
                    at.clone(),
                )),
                Err(why) => MemberValue::Undecided {
                    why: message!("{object} has no direction in plan: {why}", object, why),
                },
            };
            let family = ["u", "v", "w"].get(axis.family).copied();
            members.push(member(BTreeMap::from([
                ("angle", angle),
                (
                    "axis",
                    MemberValue::Text {
                        text: axis.called().to_owned(),
                    },
                ),
                (
                    "distance",
                    length(within(against.distance, off), at.clone()),
                ),
                ("family", text(family, &at)),
                ("grid", text(grid.name(), &at)),
                ("offset", length(offset, at.clone())),
                ("tag", text(axis.tag.as_deref(), &at)),
            ])));
        }
    }
    Ok((members, evidence))
}

/// The distance to the nearest axis or crossing.
fn distance(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<(Measurement, Citation), Unavailable> {
    let grids = grids(call, object, context)?;
    let cited = |evidence| Citation {
        evidence,
        ..Citation::default()
    };
    let mut evidence: Vec<Evidence> = grids.iter().map(|grid| grid.evidence().clone()).collect();
    let locator = format!("{DISTANCE}:{object}");
    let absent = |evidence| {
        let locator = format!("{locator}->none");
        Ok((Measurement::Absent { locator }, cited(evidence)))
    };
    if grids.is_empty() {
        return absent(evidence);
    }
    let place = place(call, object, context)?;
    evidence.push(place.evidence.clone());
    let mut found = Vec::new();
    for grid in &grids {
        let off = place.off + 2.0 * grid.off();
        if call.choice("to") == Some("crossing") {
            for crossing in grid.crossings().map_err(|error| grid_error(&error))? {
                let [x, y] = crossing.point;
                let apart = (place.point[0] - x).hypot(place.point[1] - y);
                found.push(within(apart, off + crossing.off));
            }
        } else {
            let against = grid
                .against(place.point)
                .map_err(|error| grid_error(&error))?;
            found.extend(against.iter().map(|against| within(against.distance, off)));
        }
    }
    let Some(nearest) = nearest(found.into_iter()) else {
        return absent(evidence);
    };
    Ok((
        interval(
            nearest,
            Some(QuantityDimension::Length),
            place.exact,
            locator,
        ),
        cited(evidence),
    ))
}

impl MeasuredProvider for GridMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[DISTANCE]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[AXES, CROSSINGS]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        self.measure_cited(call, object, context)
            .map(|(measurement, _)| measurement)
    }

    fn measure_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Measurement, Citation), PropertyResolutionError> {
        distance(call, object, context).map_err(refused(call.name(), object))
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        self.members_cited(call, object, context)
            .map(|(members, _)| members)
    }

    fn members_cited(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<(Vec<MeasuredMember>, Vec<Evidence>), PropertyResolutionError> {
        listed(call, object, context).map_err(refused(call.name(), object))
    }
}
