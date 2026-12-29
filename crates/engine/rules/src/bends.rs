//! The bends of a swept body (#657): the member list `bends`.

use axioval_engine::{
    MeasuredMember, MeasuredProvider, Measurement, MemberAxis, MemberAxisServiceHandle,
    MemberFields, MemberValue, NotEvaluatedReason, PropertyResolutionError, RuleContext,
};
use axioval_ir::measured::MeasuredCall;
use axioval_ir::{ObjectId, QuantityDimension};

use crate::measured_kinds::{interval, refused};
use crate::places::{POINT, Place};
use crate::support::{Unavailable, local_origin};

/// Measures the bends of bodies.
pub(crate) struct BendMeasures;

const BENDS: &str = "bends";

/// How long the axis runs straight up to `at` or from there on.
fn straight(axis: &MemberAxis, at: f64, on: bool) -> f64 {
    axis.stretches
        .iter()
        .find_map(|stretch| {
            let length = stretch
                .from
                .iter()
                .zip(stretch.to)
                .map(|(from, to)| (to - from).powi(2))
                .sum::<f64>()
                .sqrt();
            let met = if on { stretch.at } else { stretch.at + length };
            ((met - at).abs() <= 1.0e-6).then_some(length)
        })
        .unwrap_or(0.0)
}

fn bends(object: &ObjectId, context: &RuleContext<'_>) -> Result<Vec<MeasuredMember>, Unavailable> {
    let axes = context
        .services
        .get::<MemberAxisServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "no member-axis service is registered".to_owned(),
            )
        })?
        .member_axes(object)
        .map_err(|error| (NotEvaluatedReason::IncompleteEvidence, error.to_string()))?;
    let evidence = axes.evidence();
    let origin = local_origin(context, &object.source);
    let off = axes.off();
    let mut found = Vec::new();
    for (which, axis) in axes.axes().iter().enumerate() {
        for (index, bend) in axis.bends.iter().enumerate() {
            let at =
                |field: &str| format!("{}#{}.{}:{field}", evidence.locator, which + 1, index + 1);
            let told = |field: &str, value: f64, off: f64, dimension| {
                MemberValue::Measured(interval(
                    ((value - off).max(0.0), value + off),
                    dimension,
                    evidence.exact,
                    at(field),
                ))
            };
            let metres = |field: &str, value: f64, off: f64| {
                told(field, value, off, Some(QuantityDimension::Length))
            };
            // The points of a course lie on the curve itself, but for the
            // rounding of its coordinates.
            let radius = |field: &str, less: f64| match bend.radius {
                Some(radius) => told(
                    field,
                    (radius - less).max(0.0),
                    0.0,
                    Some(QuantityDimension::Length),
                ),
                None => MemberValue::Undecided {
                    why: message!("the bend is no arc of a circle"),
                },
            };
            #[allow(clippy::cast_precision_loss)] // Counts.
            let count = |field: &str, value: usize| told(field, value as f64 + 1.0, 0.0, None);
            let absent =
                |field: &str| MemberValue::Measured(Measurement::Absent { locator: at(field) });
            let end = bend.at + bend.length;
            let mut fields = MemberFields::from([
                ("index", count("index", index)),
                ("axis", count("axis", which)),
                ("radius", radius("radius", 0.0)),
                (
                    "inside_radius",
                    match axis.radius {
                        Some(section) => radius("inside_radius", section),
                        None => absent("inside_radius"),
                    },
                ),
                (
                    "section_radius",
                    match axis.radius {
                        Some(section) => told(
                            "section_radius",
                            section,
                            0.0,
                            Some(QuantityDimension::Length),
                        ),
                        None => absent("section_radius"),
                    },
                ),
                (
                    "angle",
                    told(
                        "angle",
                        bend.angle,
                        0.0,
                        Some(QuantityDimension::PlaneAngle),
                    ),
                ),
                ("length", metres("length", bend.length, 0.0)),
                ("station", metres("station", bend.at, off)),
                (
                    "before",
                    metres("before", straight(axis, bend.at, false), 0.0),
                ),
                ("after", metres("after", straight(axis, end, true), 0.0)),
            ]);
            let [x, y, z] = bend.middle;
            let lies = Place::new(origin, [x, y], off, Some((z - off, z + off)));
            fields.extend(lies.fields(POINT, &at));
            found.push(MeasuredMember {
                certain: true,
                exact: evidence.exact,
                fields,
                evidence: vec![evidence.clone()],
            });
        }
    }
    Ok(found)
}

impl MeasuredProvider for BendMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[BENDS]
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
        bends(object, context).map_err(refused(call.name(), object))
    }
}
