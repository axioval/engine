//! How far an object reaches beyond others or a line in plan (#651): the
//! member list `overhangs`.

use axioval_engine::{
    FootprintOutline, MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue,
    NotEvaluatedReason, Overhang, PlanPolygon, PropertyResolutionError, RuleContext, overhangs,
};
use axioval_ir::measured::MeasuredCall;
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use crate::context_zone::{placed, polygons, statement};
use crate::facade_orientation::north_of;
use crate::measured_kinds::{refused, selection};
use crate::places::{END, Place, START};
use crate::support::{Unavailable, local_origin};

/// Measures overhangs.
pub(crate) struct OverhangMeasures;

const LIST: &str = "overhangs";

/// Bounds this near are one number, rounded.
const ROUNDED: f64 = 1.0e-6;

fn outline(
    context: &RuleContext<'_>,
    objects: &[ObjectId],
) -> Result<FootprintOutline, Unavailable> {
    crate::plan_area::service(context)?
        .measure_footprint_outline(objects)
        .map_err(crate::plan_area::unavailable)
}

/// The outline reached beyond, how well it is known and what it cites.
type Other = (Vec<Vec<[f64; 2]>>, f64, Evidence);

fn other(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Option<Other>, Unavailable> {
    let Some(mut picked) =
        selection(context, call, "over", None).map_err(crate::selection::property_error)?
    else {
        let zone = placed(context, call, object)?;
        let rings = polygons(&zone)?
            .iter()
            .flat_map(PlanPolygon::rings)
            .map(<[[f64; 2]]>::to_vec)
            .collect();
        let cited = statement(&zone, &object.source);
        return Ok(Some((rings, zone.accuracy_metres(), cited)));
    };
    picked.matched.remove(object);
    picked.undecided.remove(object);
    if let Some(open) = picked.undecided.first() {
        return Err((
            NotEvaluatedReason::IncompleteEvidence,
            message!("whether {opening} is selected is undecided", opening = open),
        ));
    }
    if picked.matched.is_empty() {
        return Ok(None);
    }
    let others: Vec<ObjectId> = picked.matched.into_iter().collect();
    let outline = outline(context, &others)?;
    Ok(Some((
        outline.rings().to_vec(),
        outline.deviation_metres(),
        outline.evidence().clone(),
    )))
}

fn told(
    (lower, upper): (f64, f64),
    dimension: QuantityDimension,
    exact: bool,
    locator: String,
) -> MemberValue {
    let dimension = Some(dimension);
    MemberValue::Measured(if exact && upper - lower <= ROUNDED {
        Measurement::Rounded {
            lower,
            upper,
            dimension,
            locator,
        }
    } else {
        Measurement::Cited {
            lower,
            upper,
            dimension,
            locator,
            exact,
        }
    })
}

/// Where a side faces, clockwise from north, known within half of `off` metres
/// at either end.
fn azimuth(side: &Overhang, north: [f64; 2], off: f64) -> (f64, f64) {
    let [[ax, ay], [bx, by]] = side.side;
    // The outside lies to the right of the way along it.
    let [x, y] = [by - ay, ax - bx];
    let east = [north[1], -north[0]];
    let angle = (x * east[0] + y * east[1])
        .atan2(x * north[0] + y * north[1])
        .rem_euclid(std::f64::consts::TAU);
    let turn = 2.0 * off / x.hypot(y) + 4.0 * f64::EPSILON;
    (angle - turn, angle + turn)
}

fn members(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let Some((rings, known, cited)) = other(call, object, context)? else {
        return Ok(Vec::new());
    };
    let own = outline(context, std::slice::from_ref(object))?;
    let north = north_of(call, context, &object.source);
    let exact = own.evidence().exact && cited.exact;
    let deviation = own.deviation_metres() + known;
    let frame = local_origin(context, &object.source);
    let locator = format!("{LIST}:{}:{}", own.evidence().locator, cited.locator);
    Ok(overhangs(own.rings(), &rings, deviation)
        .iter()
        .enumerate()
        .map(|(index, side)| {
            let at = |field: &str| format!("{locator}:{index}:{field}");
            let length = |name: &'static str, bounds| {
                let value = told(bounds, QuantityDimension::Length, exact, at(name));
                (name, value)
            };
            let facing = match &north {
                Ok((north, stated)) => told(
                    azimuth(side, *north, known),
                    QuantityDimension::PlaneAngle,
                    exact && *stated,
                    at("azimuth"),
                ),
                Err((_, why)) => MemberValue::Undecided { why: why.clone() },
            };
            let mut fields = MemberFields::from([
                length("least", side.least),
                length("greatest", side.greatest),
                length("along", (side.along, side.along)),
                length("beyond", side.beyond),
                ("azimuth", facing),
            ]);
            for (point, names) in side.side.into_iter().zip([START, END]) {
                fields.extend(Place::new(frame, point, known, None).fields(names, &at));
            }
            MeasuredMember {
                certain: true,
                exact,
                fields,
                evidence: vec![own.evidence().clone(), cited.clone()],
            }
        })
        .collect())
}

impl MeasuredProvider for OverhangMeasures {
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
