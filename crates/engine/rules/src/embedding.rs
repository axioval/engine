//! Where a member runs inside other objects and where beside them (#638): the
//! member list `embedded_stretches`.

use axioval_engine::{
    MeasuredMember, MeasuredProvider, Measurement, MemberAxes, MemberAxis, MemberAxisServiceHandle,
    MemberFields, MemberValue, NotEvaluatedReason, PropertyResolutionError, ProximityServiceHandle,
    RuleContext,
};
use axioval_ir::measured::MeasuredCall;
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::line_in_body::{Cut, Mesh};
use crate::measured_kinds::{interval, refused, selection};
use crate::places::{END, Place, START};
use crate::support::{Unavailable, invalid, local_origin};

/// Measures where members run inside others.
pub(crate) struct EmbeddingMeasures;

const LIST: &str = "embedded_stretches";

type P3 = [f64; 3];

/// A stretch of an axis within one object, or outside it.
struct Stretch {
    from: (Cut, P3),
    to: (Cut, P3),
    inside: Option<bool>,
}

fn point(from: P3, to: P3, at: f64) -> P3 {
    let along = [0, 1, 2].map(|axis| to[axis] - from[axis]);
    let length = along.iter().map(|part| part * part).sum::<f64>().sqrt();
    [0, 1, 2].map(|axis| (at / length).mul_add(along[axis], from[axis]))
}

/// The stretches of `axis` inside `body` and outside it, in order.
fn stretches(axis: &MemberAxis, body: &Mesh) -> Vec<Stretch> {
    let mut found: Vec<Stretch> = Vec::new();
    let mut walked = 0.0;
    for pair in axis.course.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let parts = body.parts(from, to);
        let length = parts.last().map_or(0.0, |part| part.to.at);
        for part in parts {
            let placed = |cut: Cut| {
                let at = point(from, to, cut.at);
                let cut = Cut {
                    at: cut.at + walked,
                    off: cut.off,
                };
                (cut, at)
            };
            match found.last_mut() {
                Some(last) if last.inside == part.inside => last.to = placed(part.to),
                _ => found.push(Stretch {
                    from: placed(part.from),
                    to: placed(part.to),
                    inside: part.inside,
                }),
            }
        }
        walked += length;
    }
    found
}

/// One object's mesh, `None` where it lies apart from the member's axes.
fn body(
    object: &ObjectId,
    axes: &MemberAxes,
    proximity: &ProximityServiceHandle,
) -> Result<Option<(Mesh, Evidence)>, Unavailable> {
    let because = |why: String| {
        (
            NotEvaluatedReason::IncompleteEvidence,
            message!("{object}: {why}", object, why),
        )
    };
    let bounds = proximity
        .bounds(object)
        .map_err(|error| because(error.to_string()))?
        .enclosing();
    let met = axes.axes().iter().any(|axis| {
        (0..3).all(|side| {
            let ends = axis.course.iter().map(|point| point[side]);
            let (low, high) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| {
                (low.min(at), high.max(at))
            });
            low <= bounds.max()[side] + axes.off() && high >= bounds.min()[side] - axes.off()
        })
    });
    if !met {
        return Ok(None);
    }
    let surface = proximity
        .body_surface(object)
        .map_err(|error| because(error.to_string()))?;
    let corner = |index: u32| surface.positions()[index as usize];
    let deviation = surface.fidelity().deviation_metres();
    let evidence = Evidence {
        source: object.source.clone(),
        locator: axioval_ir::locator!("{LIST}:surface:{object}", LIST, object),
        exact: deviation <= 0.0,
        witness: None,
        place: None,
    };
    let triangles = surface
        .triangles()
        .iter()
        .map(|triangle| triangle.map(corner))
        .collect();
    Ok(Some((Mesh::new(triangles, deviation), evidence)))
}

#[allow(clippy::too_many_lines)] // One field after another.
fn embedded(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let missing = |service: &str| {
        (
            NotEvaluatedReason::MissingService,
            message!("the {service} service is not registered", service),
        )
    };
    let axes = context
        .services
        .get::<MemberAxisServiceHandle>()
        .ok_or_else(|| missing("member-axis"))?
        .member_axes(object)
        .map_err(|error| (NotEvaluatedReason::IncompleteEvidence, error.to_string()))?;
    let proximity = context
        .services
        .get::<ProximityServiceHandle>()
        .ok_or_else(|| missing("proximity"))?;
    let others = selection(context, call, "in", Some(object))
        .map_err(crate::selection::property_error)?
        .ok_or_else(|| invalid("`in` is required"))?;
    let origin = local_origin(context, &object.source);
    let mut found = Vec::new();
    let named = others
        .matched
        .iter()
        .map(|other| (other, true))
        .chain(others.undecided.iter().map(|other| (other, false)))
        .filter(|(other, _)| *other != object);
    for (other, certain) in named {
        let Some((mesh, evidence)) = body(other, &axes, proximity)? else {
            continue;
        };
        for (which, axis) in axes.axes().iter().enumerate() {
            let parts = stretches(axis, &mesh);
            if parts.iter().all(|part| part.inside == Some(false)) {
                continue;
            }
            let whole = parts.last().map_or(0.0, |part| part.to.0.at);
            for (index, part) in parts.iter().enumerate() {
                let at = |field: &str| {
                    format!(
                        "{LIST}:{object}->{other}#{}.{}:{field}",
                        which + 1,
                        index + 1
                    )
                };
                let exact = evidence.exact;
                let metres = |field: &str, value: f64, off: f64| {
                    MemberValue::Measured(interval(
                        ((value - off).max(0.0), value + off),
                        Some(QuantityDimension::Length),
                        exact,
                        at(field),
                    ))
                };
                let ((from, start), (to, end)) = (part.from, part.to);
                let reach = mesh.distance(start).max(mesh.distance(end));
                let deviation = if exact { 0.0 } else { from.off.max(to.off) };
                #[allow(clippy::cast_precision_loss)] // A count.
                let axis_number = which as f64 + 1.0;
                let truth = |field: &str, value: Option<bool>| match value {
                    Some(value) => MemberValue::Truth {
                        value,
                        locator: at(field),
                    },
                    None => MemberValue::Undecided {
                        why: message!("it runs along the surface of {other}", other),
                    },
                };
                let mut fields = MemberFields::from([
                    (
                        "other",
                        MemberValue::Objects {
                            objects: vec![other.clone()],
                        },
                    ),
                    ("inside", truth("inside", part.inside)),
                    (
                        "axis",
                        MemberValue::Measured(interval(
                            (axis_number, axis_number),
                            None,
                            true,
                            at("axis"),
                        )),
                    ),
                    (
                        "length",
                        metres("length", to.at - from.at, from.off + to.off),
                    ),
                    ("before", metres("before", from.at, from.off)),
                    ("after", metres("after", whole - to.at, to.off)),
                    ("reach", metres("reach", reach, deviation)),
                    ("first", truth("first", Some(index == 0))),
                    ("last", truth("last", Some(index + 1 == parts.len()))),
                ]);
                for (names, [x, y, z], off) in [(START, start, from.off), (END, end, to.off)] {
                    let off = off + axes.off();
                    let lies = Place::new(origin, [x, y], off, Some((z - off, z + off)));
                    fields.extend(lies.fields(names, &at));
                }
                found.push(MeasuredMember {
                    certain,
                    exact,
                    fields,
                    evidence: vec![axes.evidence().clone(), evidence.clone()],
                });
            }
        }
    }
    Ok(found)
}

impl MeasuredProvider for EmbeddingMeasures {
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
        embedded(call, object, context).map_err(refused(call.name(), object))
    }
}
