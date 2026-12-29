//! The triangles of an object's mesh as a value, counted by the host as
//! `triangle-count` reads them: a count of a tessellation is cited as
//! approximate evidence, as the capability cites it.

use axioval_engine::{
    MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue, NotEvaluatedReason,
    PropertyResolutionError, RuleContext, TriangleCountServiceHandle,
};
use axioval_ir::ObjectId;
use axioval_ir::measured::MeasuredCall;

use super::count_error;
use crate::measured_kinds::{interval, refused};
use crate::support::Unavailable;

fn counts<'c>(context: &'c RuleContext<'_>) -> Result<&'c TriangleCountServiceHandle, Unavailable> {
    context
        .services
        .get::<TriangleCountServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "triangle-count service is not registered".into(),
            )
        })
}

/// Measures `triangle_count` and `body_quality`.
pub(crate) struct TriangleMeasures;

const TRIANGLE_COUNT: &str = "triangle_count";
const BODY_QUALITY: &str = "body_quality";

impl MeasuredProvider for TriangleMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[TRIANGLE_COUNT]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[BODY_QUALITY]
    }

    #[allow(clippy::cast_precision_loss)]
    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        let refuse = refused(call.name(), object);
        let found = counts(context)
            .map_err(&refuse)?
            .inspect_body(object)
            .map_err(|error| refuse(count_error(&error)))?;
        let Some(found) = found else {
            return Ok(Vec::new());
        };
        let exact = found.evidence.exact;
        let at = |field: &str| format!("{}:{field}", found.evidence.locator);
        let number = |field: &'static str, (least, most): (u64, u64), exact: bool| {
            let bounds = (least as f64, most as f64);
            (
                field,
                MemberValue::Measured(interval(bounds, None, exact, at(field))),
            )
        };
        let one = |count: u64| (count, count);
        let fields = MemberFields::from([
            (
                "closed",
                MemberValue::Truth {
                    value: found.closed,
                    locator: at("closed"),
                },
            ),
            number("open_edges", one(found.open_edges), exact),
            number("pieces", found.pieces, exact),
            number("crossings", found.crossings, exact),
            number("flat_faces", one(found.flat_faces), exact),
        ]);
        Ok(vec![MeasuredMember {
            certain: true,
            exact,
            fields,
            evidence: vec![found.evidence],
        }])
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        let refuse = refused(call.name(), object);
        let counts = counts(context).map_err(&refuse)?;
        let count = counts
            .count_triangles(object)
            .map_err(|error| refuse(count_error(&error)))?;
        #[allow(clippy::cast_precision_loss)]
        let triangles = count.triangles() as f64;
        Ok(interval(
            (triangles, triangles),
            None,
            count.is_exact(),
            count.evidence().locator.clone(),
        ))
    }
}
