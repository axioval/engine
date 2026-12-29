//! Where lightning may strike past the air terminals (#656): the member list
//! `strike_places`.

use axioval_engine::{
    MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue,
    PropertyResolutionError, ProximityServiceHandle, RuleContext, StrikeRule, Struck, StruckKind,
    strike,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::facings::closed;
use crate::measured_kinds::{interval, refused, selection};
use crate::member_ends::missing;
use crate::places::{POINT, Place};
use crate::selection::property_error;
use crate::support::{Unavailable, invalid, local_origin};

/// Rolls the sphere.
pub(crate) struct StrikeMeasures;

const LIST: &str = "strike_places";

type Face = [[f64; 3]; 3];

/// The bodies a selection names: those surely and those that may be.
type Bodies = [Vec<Face>; 2];

fn rule(call: &MeasuredCall) -> Result<StrikeRule, Unavailable> {
    match (call.argument("radius"), call.argument("angle")) {
        (Some(MeasuredArgument::Length(radius)), None) => Ok(StrikeRule::Sphere(*radius)),
        (None, Some(MeasuredArgument::Number(degrees))) => {
            Ok(StrikeRule::Cone(degrees.to_radians()))
        }
        _ => Err(invalid("either `radius` or `angle` is required")),
    }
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
    let rule = rule(call)?;
    let ground = match call.argument("ground") {
        Some(MeasuredArgument::Length(ground)) => Some(*ground),
        _ => None,
    };
    let own = closed(proximity, object)?;
    let mut deviation = own.deviation;
    let mut evidence: Vec<Evidence> = vec![own.evidence.clone()];
    let mut read = |key: &str| -> Result<Bodies, Unavailable> {
        let mut found: Bodies = [Vec::new(), Vec::new()];
        let Some(picked) = selection(context, call, key, Some(object)).map_err(property_error)?
        else {
            return Ok(found);
        };
        for (which, picked) in [&picked.matched, &picked.undecided].into_iter().enumerate() {
            for body in picked.iter().filter(|body| *body != object) {
                let its = closed(proximity, body)?;
                deviation = deviation.max(its.deviation);
                evidence.push(its.evidence);
                found[which].extend(its.all);
            }
        }
        Ok(found)
    };
    let (terminals, others) = (read("terminals")?, read("others")?);
    let struck = |terminals: &[Face], others: &[Face]| {
        strike(&own.all, (terminals, others), rule, (ground, deviation))
    };
    let mut found = struck(&terminals[0], &others[0]);
    if terminals
        .iter()
        .chain(&others)
        .skip(1)
        .step_by(2)
        .any(|open| !open.is_empty())
    {
        // Everything that may stand there keeps more of it safe.
        let all = |[sure, open]: &Bodies| [sure.as_slice(), open.as_slice()].concat();
        let least = struck(&all(&terminals), &all(&others));
        for part in &mut found {
            let still = least
                .iter()
                .find(|other| other.kind == part.kind && same(part, other, &own.all));
            part.certain &= still.is_some_and(|still| still.certain);
            part.size.0 = still.map_or(0.0, |still| still.size.0).min(part.size.1);
        }
    }
    let exact = deviation <= 0.0;
    let origin = local_origin(context, &object.source);
    Ok(found
        .iter()
        .enumerate()
        .map(|(index, part)| {
            let at = |field: &str| format!("{LIST}:{object}#{}:{field}", index + 1);
            let told = |kind: StruckKind, field: &str, dimension| {
                MemberValue::Measured(if part.kind == kind {
                    interval(part.size, Some(dimension), exact, at(field))
                } else {
                    Measurement::Absent { locator: at(field) }
                })
            };
            let [x, y, z] = part.at;
            let height = Some((z - deviation, z + deviation));
            let mut fields = MemberFields::from([
                (
                    "part",
                    MemberValue::Text {
                        text: match part.kind {
                            StruckKind::Face => "face",
                            StruckKind::Edge => "edge",
                            StruckKind::Corner => "corner",
                        }
                        .to_owned(),
                    },
                ),
                (
                    "area",
                    told(StruckKind::Face, "area", QuantityDimension::Area),
                ),
                (
                    "length",
                    told(StruckKind::Edge, "length", QuantityDimension::Length),
                ),
            ]);
            fields.extend(Place::new(origin, [x, y], deviation, height).fields(POINT, &at));
            MeasuredMember {
                certain: part.certain,
                exact,
                fields,
                evidence: evidence.clone(),
            }
        })
        .collect())
}

/// Whether two parts are of the same face, edge or corner of a body: no face of
/// it tells their places apart.
fn same(one: &Struck, other: &Struck, faces: &[Face]) -> bool {
    let on = |face: &Face, place: [f64; 3]| {
        let less = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let (u, v, by) = (
            less(face[1], face[0]),
            less(face[2], face[0]),
            less(place, face[0]),
        );
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let size = normal.iter().map(|part| part * part).sum::<f64>().sqrt();
        let off: f64 = normal.iter().zip(by).map(|(a, b)| a * b).sum();
        size <= 0.0 || off.abs() <= 1.0e-5 * size
    };
    faces
        .iter()
        .all(|face| on(face, one.at) == on(face, other.at))
}

impl MeasuredProvider for StrikeMeasures {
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
