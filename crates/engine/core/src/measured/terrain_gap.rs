//! The member list `terrain_distances` ([`TerrainDistanceMeasures`], #637): how
//! far an object's upper or lower side lies above the supplied terrain, least
//! and greatest, over all of its plan or along its outline.
//!
//! The object's surface is the one the proximity service hands out, moved into
//! the terrain's coordinates as every height above it is
//! ([`super::terrain`]); the terrain service measures the two against one
//! another ([`crate::terrain::TerrainGap`]).

use axioval_ir::measured::MeasuredCall;
use axioval_ir::{Evidence, ObjectId, QuantityDimension};

use super::Measures;
use super::provider::{MeasuredMember, MeasuredProvider, Measurement, MemberFields, MemberValue};
use super::terrain::placement_of;
use crate::RuleContext;
use crate::coordinate_system::CoordinateSystemServiceHandle;
use crate::local_origin::LocalOrigins;
use crate::plan_span::PlanSpanServiceHandle;
use crate::properties::PropertyResolutionError;
use crate::proximity::ProximityServiceHandle;
use crate::terrain::{BodySide, TerrainGapRequest, TerrainKind, TerrainServiceHandle};

/// The member list measured here.
const LIST: &str = "terrain_distances";

/// Measures the member list `terrain_distances` over the terrain service.
#[derive(Clone, Copy, Debug, Default)]
pub struct TerrainDistanceMeasures;

#[allow(clippy::too_many_lines)] // Asked for once, then told field by field.
fn measured(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
    let services = context.services;
    let refused = |why: String| Measures::unavailable(LIST, object, &why);
    let terrain = services
        .get::<TerrainServiceHandle>()
        .ok_or_else(|| Measures::missing(LIST, "terrain"))?;
    let kind = call
        .choice("terrain")
        .and_then(TerrainKind::parse)
        .ok_or(PropertyResolutionError::InvalidRequest)?;
    let surface = terrain
        .surface(kind)
        .map_err(|error| Measures::terrain_refused(LIST, object, &error))?;
    let origins = services.get::<LocalOrigins>().cloned().unwrap_or_default();
    let coordinates = services.get::<CoordinateSystemServiceHandle>();
    let placement = placement_of((&origins, coordinates), LIST, object, &surface)?;
    let body = services
        .get::<ProximityServiceHandle>()
        .ok_or_else(|| Measures::missing(LIST, "proximity"))?
        .body_surface(object)
        .map_err(|error| refused(error.to_string()))?;
    let placed = |[x, y, z]: [f64; 3]| {
        let [x, y] = placement.plan([x, y]);
        [x, y, placement.raised(z)]
    };
    let corner = |index: u32| {
        usize::try_from(index)
            .ok()
            .and_then(|index| body.positions().get(index))
            .copied()
            .ok_or(PropertyResolutionError::InvalidValue)
    };
    let triangles = body
        .triangles()
        .iter()
        .map(|&[a, b, c]| Ok([placed(corner(a)?), placed(corner(b)?), placed(corner(c)?)]))
        .collect::<Result<Vec<_>, PropertyResolutionError>>()?;
    let mut deviation = body.fidelity().deviation_metres();
    let mut evidence = Vec::new();
    let outline = if call.choice("along") == Some("outline") {
        let outline = services
            .get::<PlanSpanServiceHandle>()
            .ok_or_else(|| Measures::missing(LIST, "plan-span"))?
            .measure_outline(object)
            .map_err(|error| refused(error.to_string()))?;
        // The grid an exact plan is united on moves its corners by less than
        // a micrometre, less than the outline is read inside the body.
        if !outline.evidence().exact {
            deviation = deviation.max(outline.within_metres());
        }
        evidence.push(outline.evidence().clone());
        outline
            .rings()
            .iter()
            .map(|ring| ring.iter().map(|&point| placement.plan(point)).collect())
            .collect()
    } else {
        Vec::new()
    };
    let gap = terrain
        .measure_gap(&TerrainGapRequest {
            kind,
            side: if call.choice("edge") == Some("top") {
                BodySide::Top
            } else {
                BodySide::Bottom
            },
            triangles,
            outline,
            deviation: placement.length(deviation).max(deviation),
        })
        .map_err(|error| Measures::terrain_refused(LIST, object, &error))?;
    let locator = format!("{LIST}:{object};{}", gap.locator);
    let at = |field: &str| format!("{locator}:{field}");
    let rounding = placement.rounding();
    let length = |(low, high): (f64, f64), field: &str| {
        let dimension = Some(QuantityDimension::Length);
        let (lower, upper) = if rounding > 0.0 {
            ((low - rounding).next_down(), (high + rounding).next_up())
        } else {
            (low, high)
        };
        MemberValue::Measured(if gap.exact {
            Measurement::Rounded {
                lower,
                upper,
                dimension,
                locator: at(field),
            }
        } else {
            Measurement::Cited {
                lower,
                upper,
                dimension,
                locator: at(field),
                exact: false,
            }
        })
    };
    let mut fields = MemberFields::from([
        ("least", length(gap.least, "least")),
        ("greatest", length(gap.greatest, "greatest")),
        (
            "whole",
            MemberValue::Truth {
                value: gap.beyond <= 0.0,
                locator: at("whole"),
            },
        ),
    ]);
    for (names, place) in [
        (["least_x", "least_y"], gap.least_at),
        (["greatest_x", "greatest_y"], gap.greatest_at),
    ] {
        let place = placement.back(place);
        for (name, value) in names.into_iter().zip(place) {
            fields.extend([(name, length((value, value), name))]);
        }
    }
    evidence.push(Evidence {
        source: object.source.clone(),
        locator,
        exact: gap.exact,
        witness: None,
        place: None,
    });
    Ok(vec![MeasuredMember {
        certain: true,
        exact: gap.exact,
        fields,
        evidence,
    }])
}

impl MeasuredProvider for TerrainDistanceMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[]
    }

    fn member_lists(&self) -> &'static [&'static str] {
        &[LIST]
    }

    fn members(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Vec<MeasuredMember>, PropertyResolutionError> {
        measured(call, object, context)
    }

    fn measure(
        &self,
        _: &MeasuredCall,
        _: &ObjectId,
        _: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        Err(PropertyResolutionError::InvalidRequest)
    }
}
