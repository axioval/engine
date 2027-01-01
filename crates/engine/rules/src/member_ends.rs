//! The ends of a long member and what each meets (#655): the member list
//! `member_ends`.

use axioval_engine::{
    Bounds3, MeasuredMember, MeasuredProvider, Measurement, MemberAxisServiceHandle, MemberEnd,
    MemberFields, MemberValue, NotEvaluatedReason, PlanSpanServiceHandle, PropertyResolutionError,
    ProximityServiceHandle, RectangleOrientation, RuleContext, VerticalExtentServiceHandle,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::line_in_body::Mesh;
use crate::measured_kinds::{interval, refused, selection};
use crate::places::{POINT, Place};
use crate::support::{Unavailable, invalid, local_origin};

/// Lists the ends of members.
pub(crate) struct EndMeasures;

const LIST: &str = "member_ends";

/// A footprint this much longer than wide has a long axis.
const LONG: f64 = 1.2;

type P3 = [f64; 3];

pub(crate) fn incomplete(why: String) -> Unavailable {
    (NotEvaluatedReason::IncompleteEvidence, why)
}

pub(crate) fn missing(service: &str) -> Unavailable {
    (
        NotEvaluatedReason::MissingService,
        message!("the {service} service is not registered", service),
    )
}

/// The faces of one body and how far the true ones may lie from them.
pub(crate) struct Faces {
    pub(crate) all: Vec<[P3; 3]>,
    pub(crate) deviation: f64,
    pub(crate) evidence: Evidence,
}

pub(crate) fn faces(
    proximity: &ProximityServiceHandle,
    object: &ObjectId,
) -> Result<Faces, Unavailable> {
    let surface = proximity
        .body_surface(object)
        .map_err(|error| incomplete(message!("{object}: {why}", object, why = error)))?;
    let deviation = surface.fidelity().deviation_metres();
    Ok(Faces {
        all: surface
            .triangles()
            .iter()
            .map(|triangle| triangle.map(|corner| surface.positions()[corner as usize]))
            .collect(),
        deviation,
        evidence: Evidence {
            source: object.source.clone(),
            locator: axioval_ir::locator!("{LIST}:surface:{object}", LIST, object),
            exact: deviation <= 0.0,
            witness: None,
            place: None,
        },
    })
}

/// A member's axis: its two ends with the way each points, how thick the
/// member is at most, and what says so.
struct Axis {
    ends: [(P3, P3); 2],
    thickness: f64,
    /// Whether it bends anywhere.
    bent: bool,
    evidence: Evidence,
}

/// The axis the member was authored along.
fn authored(
    context: &RuleContext<'_>,
    object: &ObjectId,
    own: &Faces,
) -> Result<Axis, Unavailable> {
    let swept = context
        .services
        .get::<MemberAxisServiceHandle>()
        .ok_or_else(|| missing("member-axis"))?
        .member_axes(object)
        .map_err(|error| incomplete(error.to_string()))?;
    let [axis] = swept.axes() else {
        return Err(incomplete(message!(
            "{object} is swept along {axes} axes, not one",
            object,
            axes = swept.axes().len()
        )));
    };
    let (Some(&[first, second]), Some(&[before, last])) = (
        axis.course.first_chunk::<2>(),
        axis.course.last_chunk::<2>(),
    ) else {
        return Err(incomplete(message!(
            "the axis of {object} has no length",
            object
        )));
    };
    let thickness = axis.radius.map_or_else(
        || 2.0 * axioval_engine::farthest_from_line(&own.all, first, last),
        |radius| 2.0 * radius,
    );
    Ok(Axis {
        ends: [(first, second), (last, before)]
            .map(|(end, before)| (end, axioval_engine::pointing(before, end))),
        thickness,
        bent: axis.course.len() > 2,
        evidence: swept.evidence().clone(),
    })
}

/// The longer way through the footprint, midway between its sides and heights.
fn long(context: &RuleContext<'_>, object: &ObjectId) -> Result<Axis, Unavailable> {
    let rectangle = context
        .services
        .get::<PlanSpanServiceHandle>()
        .ok_or_else(|| missing("plan-span"))?
        .measure_rectangle(object)
        .map_err(|error| incomplete(error.to_string()))?;
    let [(one, _), (other, _)] = rectangle.half_extents_metres();
    let (reach, short, along) = if one >= other {
        (one, other, rectangle.axes()[0])
    } else {
        (other, one, rectangle.axes()[1])
    };
    if rectangle.orientation() == RectangleOrientation::Tied || reach < LONG * short {
        return Err(incomplete(message!(
            "{object} has no long axis: its footprint is {long} m by {short} m",
            object,
            long = format!("{:.3}", 2.0 * reach),
            short = format!("{:.3}", 2.0 * short)
        )));
    }
    let height = context
        .services
        .get::<VerticalExtentServiceHandle>()
        .ok_or_else(|| missing("vertical-extent"))?
        .measure_vertical_extent(object)
        .map_err(|error| incomplete(error.to_string()))?;
    let z = f64::midpoint(height.bottom().lower_metres(), height.top().upper_metres());
    let [x, y] = rectangle.centre();
    let end = |side: f64| {
        let out = [side * along[0], side * along[1], 0.0];
        let at = [out[0].mul_add(reach, x), out[1].mul_add(reach, y), z];
        (at, out)
    };
    Ok(Axis {
        ends: [end(-1.0), end(1.0)],
        thickness: 2.0 * short,
        bent: false,
        evidence: rectangle.evidence().clone(),
    })
}

/// Whether a body's bounds come within `reach` of a point.
fn near(bounds: &Bounds3, at: P3, reach: f64) -> bool {
    (0..3).all(|axis| {
        bounds.min()[axis] - reach <= at[axis] && at[axis] <= bounds.max()[axis] + reach
    })
}

/// The nearest of the others on one side of an end: which, how far, and how
/// well that is known.
#[derive(Default)]
struct Nearest(Option<(ObjectId, f64, f64)>);

impl Nearest {
    fn take(&mut self, object: &ObjectId, gap: Option<f64>, off: f64) {
        if let Some(gap) = gap
            && self.0.as_ref().is_none_or(|(_, least, _)| gap < *least)
        {
            self.0 = Some((object.clone(), gap, off));
        }
    }
}

struct Other {
    object: ObjectId,
    faces: Faces,
}

/// The others whose bounds come near either end.
fn others(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
    (axis, reach): (&Axis, f64),
) -> Result<Vec<Other>, Unavailable> {
    let proximity = context
        .services
        .get::<ProximityServiceHandle>()
        .ok_or_else(|| missing("proximity"))?;
    let picked = selection(context, call, "with", Some(object))
        .map_err(crate::selection::property_error)?
        .ok_or_else(|| invalid("`with` is required"))?;
    let mut found = Vec::new();
    for (other, certain) in picked
        .matched
        .iter()
        .map(|other| (other, true))
        .chain(picked.undecided.iter().map(|other| (other, false)))
        .filter(|(other, _)| *other != object)
    {
        let bounds = proximity
            .bounds(other)
            .map_err(|error| incomplete(message!("{object}: {why}", object = other, why = error)))?
            .enclosing();
        let around = reach + 2.0 * axis.thickness;
        if !axis.ends.iter().any(|(at, _)| near(&bounds, *at, around)) {
            continue;
        }
        if !certain {
            return Err(incomplete(message!(
                "whether {opening} is selected is undecided",
                opening = other
            )));
        }
        found.push(Other {
            object: other.clone(),
            faces: faces(proximity, other)?,
        });
    }
    Ok(found)
}

fn members(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let proximity = context
        .services
        .get::<ProximityServiceHandle>()
        .ok_or_else(|| missing("proximity"))?;
    let reach = match call.argument("reach") {
        Some(MeasuredArgument::Length(reach)) => *reach,
        _ => return Err(invalid("`reach` is a length")),
    };
    let own = faces(proximity, object)?;
    let axis = if call.choice("along") == Some("axis") {
        authored(context, object, &own)?
    } else {
        long(context, object)?
    };
    let others = others(call, object, context, (&axis, reach))?;
    let origin = local_origin(context, &object.source);
    let mut found = Vec::new();
    for (index, &end) in axis.ends.iter().enumerate() {
        let end = MemberEnd::of(&own.all, end, axis.thickness, axis.bent).ok_or_else(|| {
            incomplete(message!("{object} has no body where its axis ends", object))
        })?;
        let (mut ahead, mut beside) = (Nearest::default(), Nearest::default());
        let mut evidence = vec![axis.evidence.clone(), own.evidence.clone()];
        for Other { object, faces } in &others {
            let off = own.deviation + faces.deviation;
            let gaps = end.gaps(&faces.all, reach);
            let within =
                Mesh::new(faces.all.clone(), faces.deviation).holds(end.within()) == Some(true);
            ahead.take(object, if within { Some(0.0) } else { gaps.ahead }, off);
            beside.take(object, gaps.beside, off);
            if within || gaps.ahead.or(gaps.beside).is_some() {
                evidence.push(faces.evidence.clone());
            }
        }
        let exact = evidence.iter().all(|evidence| evidence.exact);
        let place = |field: &str| format!("{LIST}:{object}#{}:{field}", index + 1);
        let which = |nearest: &Nearest| MemberValue::Objects {
            objects: nearest
                .0
                .iter()
                .map(|(object, ..)| object.clone())
                .collect(),
        };
        let gap = |nearest: &Nearest, field: &str| {
            MemberValue::Measured(match &nearest.0 {
                Some((_, gap, off)) => interval(
                    ((gap - off).max(0.0), gap + off),
                    Some(QuantityDimension::Length),
                    exact,
                    place(field),
                ),
                None => Measurement::Absent {
                    locator: place(field),
                },
            })
        };
        let slope = axioval_engine::rise_angle(end.out);
        #[allow(clippy::cast_precision_loss)] // One or two.
        let number = index as f64 + 1.0;
        let mut fields = MemberFields::from([
            (
                "end",
                MemberValue::Measured(interval((number, number), None, true, place("end"))),
            ),
            ("ahead", which(&ahead)),
            ("ahead_gap", gap(&ahead, "ahead_gap")),
            ("beside", which(&beside)),
            ("beside_gap", gap(&beside, "beside_gap")),
            (
                "free",
                MemberValue::Truth {
                    value: ahead.0.is_none() && beside.0.is_none(),
                    locator: place("free"),
                },
            ),
            (
                "slope",
                MemberValue::Measured(interval(
                    (slope, slope),
                    Some(QuantityDimension::PlaneAngle),
                    exact,
                    place("slope"),
                )),
            ),
        ]);
        let [x, y, z] = end.tip();
        let off = own.deviation;
        let lies = Place::new(origin, [x, y], off, Some((z - off, z + off)));
        fields.extend(lies.fields(POINT, &place));
        found.push(MeasuredMember {
            certain: true,
            exact,
            fields,
            evidence,
        });
    }
    Ok(found)
}

impl MeasuredProvider for EndMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[LIST]
    }

    fn measure(
        &self,
        _: &MeasuredCall,
        _: &ObjectId,
        _: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        Err(PropertyResolutionError::InvalidRequest)
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        members(call, object, context).map_err(refused(LIST, object))
    }
}
