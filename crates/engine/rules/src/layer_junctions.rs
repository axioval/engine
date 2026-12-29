//! Whether layers run on where elements meet (#640): the member list
//! `layer_junctions`.
//!
//! A layer is what of the element's body lies as deep in it as the layer is
//! stated to. Only a body as thick as its layers together tells how deep that
//! is; where it is not, every value read from the layer stays undecided.

use std::cmp::Ordering;

use axioval_engine::{
    LayerAxis, LayerSense, MaterialLayer, MaterialLayerServiceHandle, MeasuredMember,
    MeasuredProvider, Measurement, MemberFields, MemberValue, ObjectFrameServiceHandle,
    PropertyResolutionError, ProximityServiceHandle, RuleContext, bodies_apart, body_between,
    junction_line, length_beside, reach_along,
};
use axioval_ir::measured::{MeasuredArgument, MeasuredCall, MeasuredSelection};
use axioval_ir::wording::Listed as _;
use axioval_ir::{ObjectId, QuantityDimension};
use regex::Regex;

use crate::facings::closed;
use crate::measured_kinds::{interval, refused, selection};
use crate::member_ends::{Faces, incomplete, missing};
use crate::selection::property_error;
use crate::support::{Unavailable, invalid};
use crate::translate_xsd_pattern;

/// Compares layers at junctions.
pub(crate) struct JunctionMeasures;

const LIST: &str = "layer_junctions";

/// How far the layers together may be from as thick as the body, in metres.
const AS_THICK: f64 = 1.0e-3;

type Face = [[f64; 3]; 3];

/// Layers side by side that were chosen: what they are called and their body.
struct Piece {
    name: String,
    faces: Vec<Face>,
}

struct Reader<'a> {
    context: &'a RuleContext<'a>,
    proximity: &'a ProximityServiceHandle,
    pattern: Regex,
    whole: Option<MeasuredSelection>,
}

impl Reader<'_> {
    fn chosen(&self, layer: &MaterialLayer) -> bool {
        [&layer.category, &layer.name, &layer.material]
            .into_iter()
            .flatten()
            .any(|text| self.pattern.is_match(text))
    }

    /// The chosen layers, those side by side as one: what they are called and
    /// how deep they start and end.
    fn together(
        &self,
        layers: &[MaterialLayer],
        thick: &[f64],
        from: f64,
    ) -> Vec<(Vec<String>, f64, f64)> {
        let mut found: Vec<(Vec<String>, f64, f64)> = Vec::new();
        let mut deep = from;
        let mut follows = false;
        for (layer, thickness) in layers.iter().zip(thick) {
            let next = deep + thickness;
            let chosen = self.chosen(layer);
            if chosen {
                let name = [&layer.name, &layer.material, &layer.category]
                    .into_iter()
                    .flatten()
                    .next()
                    .cloned()
                    .unwrap_or_default();
                match found.last_mut() {
                    Some(last) if follows => {
                        last.0.push(name);
                        last.2 = next;
                    }
                    _ => found.push((vec![name], deep, next)),
                }
            }
            follows = chosen;
            deep = next;
        }
        found
    }

    /// The chosen layers of an object, or why they cannot be told.
    fn pieces(&self, object: &ObjectId, body: &Faces) -> Result<Vec<Piece>, String> {
        if let Some(whole) = &self.whole {
            if whole.matched.contains(object) {
                return Ok(vec![Piece {
                    name: object.to_string(),
                    faces: body.all.clone(),
                }]);
            }
            if whole.undecided.contains(object) {
                return Err(message!(
                    "whether {opening} is selected is undecided",
                    opening = object
                ));
            }
        }
        let layers = self
            .context
            .services
            .get::<MaterialLayerServiceHandle>()
            .ok_or_else(|| {
                message!(
                    "the {service} service is not registered",
                    service = "material-layer"
                )
            })?
            .material_layers(object)
            .map_err(|error| error.to_string())?;
        if layers.layers().is_empty() {
            return Err(message!("no layers are stated for {object}", object));
        }
        if !layers.layers().iter().any(|layer| self.chosen(layer)) {
            // A layer that says nothing of itself may be one.
            let silent = layers.layers().iter().find(|layer| {
                layer.category.is_none() && layer.name.is_none() && layer.material.is_none()
            });
            return match silent {
                Some(layer) => Err(message!(
                    "layer {layer} of {object} states neither category, name nor material",
                    layer = layer.locator,
                    object
                )),
                None => Ok(Vec::new()),
            };
        }
        let mut thick = Vec::new();
        for layer in layers.layers() {
            thick.push(layer.thickness.clone()?);
        }
        let direction = layers.direction().ok_or_else(|| {
            message!(
                "the layers of {object} state no direction they stack in",
                object
            )
        })?;
        let frame = self
            .context
            .services
            .get::<ObjectFrameServiceHandle>()
            .ok_or_else(|| {
                message!(
                    "the {service} service is not registered",
                    service = "object-frame"
                )
            })?
            .object_frame(object)
            .map_err(|error| error.to_string())?;
        let way = match direction.axis {
            LayerAxis::First => frame.frame().right(),
            LayerAxis::Second => frame.frame().forward(),
            LayerAxis::Third => frame.frame().up(),
        }
        .components();
        let way = match direction.sense {
            LayerSense::Positive => way,
            LayerSense::Negative => way.map(|part| -part),
        };
        let (from, to) =
            reach_along(&body.all, way).ok_or_else(|| message!("{object} has no body", object))?;
        let together: f64 = thick.iter().sum();
        if (to - from - together).abs() > AS_THICK + 2.0 * body.deviation {
            return Err(message!(
                "the layers of {object} are {together} m thick together and its body {thickness} m, so where they lie in it is not known",
                object,
                together = format!("{together:.4}"),
                thickness = format!("{:.4}", to - from)
            ));
        }
        let found = self.together(layers.layers(), &thick, from);
        Ok(found
            .into_iter()
            .map(|(names, low, high)| Piece {
                name: names.listed(", "),
                faces: body_between(&body.all, way, (low, high)),
            })
            .filter(|piece| !piece.faces.is_empty())
            .collect())
    }
}

/// A length two bodies lie beside one another over, both known within `off`.
fn over((one, other): (&[Face], &[Face]), line: [f64; 3], (joint, off): (f64, f64)) -> (f64, f64) {
    // Faces drawn to touch lie within rounding of it.
    let most = length_beside(one, other, line, joint + off + 1.0e-6);
    let least = if off > 0.0 {
        length_beside(one, other, line, (joint - off).max(0.0))
    } else {
        most
    };
    ((least - off).max(0.0).min(most), most + off)
}

fn length(call: &MeasuredCall, key: &str, without: f64) -> f64 {
    match call.argument(key) {
        Some(MeasuredArgument::Length(value)) => *value,
        _ => without,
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
    let Some(MeasuredArgument::Text(pattern)) = call.argument("layer") else {
        return Err(invalid("`layer` is required"));
    };
    let pattern = translate_xsd_pattern(pattern)
        .ok()
        .and_then(|pattern| Regex::new(&pattern).ok())
        .ok_or_else(|| invalid(message!("`{pattern}` is no pattern", pattern)))?;
    let picked = selection(context, call, "with", Some(object))
        .map_err(property_error)?
        .ok_or_else(|| invalid("`with` is required"))?;
    let reader = Reader {
        context,
        proximity,
        pattern,
        whole: selection(context, call, "whole", None).map_err(property_error)?,
    };
    let (joint, reach) = (length(call, "joint", 0.001), length(call, "reach", 0.02));
    let bounds = |object: &ObjectId| {
        reader
            .proximity
            .bounds(object)
            .map(|bounds| bounds.enclosing())
            .map_err(|error| incomplete(message!("{object}: {why}", object, why = error)))
    };
    let around = bounds(object)?;
    let own = closed(proximity, object)?;
    let layers = reader.pieces(object, &own).map_err(incomplete)?;
    let mut found = Vec::new();
    if layers.is_empty() {
        return Ok(found);
    }
    for (other, certain) in picked
        .matched
        .iter()
        .map(|other| (other, true))
        .chain(picked.undecided.iter().map(|other| (other, false)))
        .filter(|(other, _)| *other != object)
    {
        let its = bounds(other)?;
        let apart = (0..3).any(|axis| {
            its.min()[axis] > around.max()[axis] + reach
                || its.max()[axis] < around.min()[axis] - reach
        });
        if apart {
            continue;
        }
        let body = closed(proximity, other)?;
        let off = own.deviation + body.deviation;
        let Some((line, _)) = junction_line(&own.all, &body.all, reach + off + 1.0e-6) else {
            continue;
        };
        let junction = over((&own.all, &body.all), line, (reach, off));
        let its = reader.pieces(other, &body);
        for (index, layer) in layers.iter().enumerate() {
            let at = |field: &str| format!("{LIST}:{object}->{other}#{}:{field}", index + 1);
            found.push(MeasuredMember {
                certain: certain && junction.0 > 0.0,
                exact: off <= 0.0,
                fields: compared(
                    (layer, its.as_deref()),
                    (line, joint, off),
                    (junction, other),
                    &at,
                ),
                evidence: vec![own.evidence.clone(), body.evidence.clone()],
            });
        }
    }
    Ok(found)
}

fn compared(
    (layer, its): (&Piece, Result<&[Piece], &String>),
    (line, joint, off): ([f64; 3], f64, f64),
    (junction, other): ((f64, f64), &ObjectId),
    at: &impl Fn(&str) -> String,
) -> MemberFields {
    let told = |field: &str, bounds| {
        MemberValue::Measured(interval(
            bounds,
            Some(QuantityDimension::Length),
            off <= 0.0,
            at(field),
        ))
    };
    let mut fields = MemberFields::from([
        (
            "other",
            MemberValue::Objects {
                objects: vec![other.clone()],
            },
        ),
        (
            "layer",
            MemberValue::Text {
                text: layer.name.clone(),
            },
        ),
        ("junction", told("junction", junction)),
    ]);
    let absent = |field: &str| MemberValue::Measured(Measurement::Absent { locator: at(field) });
    let truth = |value| MemberValue::Truth {
        value,
        locator: at("touches"),
    };
    match its {
        Err(why) => fields.extend(
            ["other_layer", "touches", "gap", "length"]
                .map(|field| (field, MemberValue::Undecided { why: why.clone() })),
        ),
        Ok(pieces) => {
            let nearest = pieces
                .iter()
                .map(|piece| {
                    let gap = bodies_apart(&layer.faces, &piece.faces);
                    let length = over((&layer.faces, &piece.faces), line, (joint, off));
                    (piece, gap, length)
                })
                .min_by(|a, b| match a.1.total_cmp(&b.1) {
                    Ordering::Equal => b.2.1.total_cmp(&a.2.1),
                    order => order,
                });
            let Some((piece, gap, length)) = nearest else {
                fields.extend([
                    ("other_layer", absent("other_layer")),
                    ("touches", truth(false)),
                    ("gap", absent("gap")),
                    ("length", told("length", (0.0, 0.0))),
                ]);
                return fields;
            };
            let (low, high) = ((gap - off).max(0.0), gap + off);
            fields.extend([
                (
                    "other_layer",
                    MemberValue::Text {
                        text: piece.name.clone(),
                    },
                ),
                (
                    "touches",
                    if high <= joint + 1.0e-6 {
                        truth(true)
                    } else if low > joint {
                        truth(false)
                    } else {
                        MemberValue::Undecided {
                            why: message!(
                                "the layers lie {low} to {high} m apart, and touch within {joint} m",
                                low = format!("{low:.4}"),
                                high = format!("{high:.4}"),
                                joint
                            ),
                        }
                    },
                ),
                ("gap", told("gap", (low, high))),
                ("length", told("length", length)),
            ]);
        }
    }
    fields
}

impl MeasuredProvider for JunctionMeasures {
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
