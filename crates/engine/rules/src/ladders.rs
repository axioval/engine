//! The rungs of a ladder (#648): the member list `ladder_rungs`.

use axioval_engine::{
    Ladder, MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue,
    NotEvaluatedReason, PropertyResolutionError, ProximityServiceHandle, RuleContext,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall};
use axioval_ir::{Object, ObjectId, QuantityDimension};

use crate::measured_kinds::{interval, refused};
use crate::member_ends::{faces, incomplete, missing};
use crate::places::{POINT, Place};
use crate::support::{Traversal, Unavailable, local_origin};

/// Lists the rungs of ladders.
pub(crate) struct LadderMeasures;

const LIST: &str = "ladder_rungs";

fn members(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, Unavailable> {
    let proximity = context
        .services
        .get::<ProximityServiceHandle>()
        .ok_or_else(|| missing("proximity"))?;
    let bodies = match call.argument("pieces") {
        Some(MeasuredArgument::Path(steps)) => {
            let everything: Vec<&Object> = context.project.objects().collect();
            let (found, _) = Traversal::path(steps)?.related(context, object, &everything)?;
            if found.is_empty() {
                return Err((
                    NotEvaluatedReason::IncompleteEvidence,
                    message!("{object} has no parts along `pieces`", object),
                ));
            }
            found
        }
        _ => vec![object.clone()],
    };
    let (mut whole, mut deviation, mut evidence) = (Vec::new(), 0.0_f64, Vec::new());
    for body in &bodies {
        let read = faces(proximity, body)?;
        whole.extend(read.all);
        deviation = deviation.max(read.deviation);
        evidence.push(read.evidence);
    }
    let ladder = Ladder::of(&whole).ok_or_else(|| {
        incomplete(message!(
            "{object} has no rungs: down its middle its body is cut as one piece",
            object
        ))
    })?;
    let exact = deviation <= 0.0;
    let origin = local_origin(context, &object.source);
    let mut below = ladder.foot;
    Ok(ladder
        .rungs
        .iter()
        .enumerate()
        .map(|(index, rung)| {
            let at = |field: &str| format!("{LIST}:{object}#{}:{field}", index + 1);
            // Either end of a length may lie off by the deviation.
            let metres = |field: &str, value: f64| {
                MemberValue::Measured(interval(
                    ((value - 2.0 * deviation).max(0.0), value + 2.0 * deviation),
                    Some(QuantityDimension::Length),
                    exact,
                    at(field),
                ))
            };
            let [x, y, top] = rung.at;
            #[allow(clippy::cast_precision_loss)] // A count.
            let number = index as f64 + 1.0;
            let mut fields = MemberFields::from([
                (
                    "rung",
                    MemberValue::Measured(interval((number, number), None, true, at("rung"))),
                ),
                ("height", metres("height", top - ladder.foot)),
                ("spacing", metres("spacing", top - below)),
                (
                    "clear_width",
                    rung.clear_width.map_or_else(
                        || {
                            MemberValue::Measured(Measurement::Absent {
                                locator: at("clear_width"),
                            })
                        },
                        |width| metres("clear_width", width),
                    ),
                ),
                ("depth", metres("depth", rung.depth)),
                ("above", metres("above", ladder.head - top)),
                (
                    "last",
                    MemberValue::Truth {
                        value: index + 1 == ladder.rungs.len(),
                        locator: at("last"),
                    },
                ),
            ]);
            below = top;
            let height = Some((top - deviation, top + deviation));
            fields.extend(Place::new(origin, [x, y], deviation, height).fields(POINT, &at));
            MeasuredMember {
                certain: true,
                exact,
                fields,
                evidence: evidence.clone(),
            }
        })
        .collect())
}

impl MeasuredProvider for LadderMeasures {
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
