//! How light the colours are an object is shown in, `luminance`: the relative
//! luminance of its sRGB surface colours, 0 for black and 1 for white.
//!
//! An object of several colours has several luminances, which the reserved
//! set lists side by side. The value covers them all unless `colour` picks
//! the darkest or the lightest, so a contrast against it holds or fails only
//! where it does for each of them.

use axioval_engine::expression::{Interval, IntervalFailure};
use axioval_engine::{
    MeasuredProvider, Measurement, NotEvaluatedReason, PropertyRequest, PropertyResolution,
    PropertyResolutionError, PropertyResolutionServiceHandle, RuleContext,
};
use axioval_ir::measured::MeasuredCall;
use axioval_ir::{
    ObjectId, PRESENTATION_BLUE, PRESENTATION_GREEN, PRESENTATION_RED, PRESENTATION_SET,
    PropertyValue,
};

use crate::measured_kinds::{interval, refused};
use crate::selection::property_error;
use crate::support::{Unavailable, display, invalid};

/// Measures `luminance`.
pub(crate) struct LuminanceMeasures;

const LUMINANCE: &str = "luminance";

/// The share each component has in the luminance (ITU-R BT.709).
const SHARES: [(&str, f64); 3] = [
    (PRESENTATION_RED, 0.2126),
    (PRESENTATION_GREEN, 0.7152),
    (PRESENTATION_BLUE, 0.0722),
];

impl MeasuredProvider for LuminanceMeasures {
    fn names(&self) -> &'static [&'static str] {
        &[LUMINANCE]
    }

    fn measure(
        &self,
        call: &MeasuredCall,
        object: &ObjectId,
        context: &RuleContext<'_>,
    ) -> Result<Measurement, PropertyResolutionError> {
        luminance(call, object, context).map_err(refused(call.name(), object))
    }
}

/// One component of every colour, `None` for an object of no colour.
fn component(
    service: &PropertyResolutionServiceHandle,
    object: &ObjectId,
    name: &str,
) -> Result<Option<Vec<f64>>, Unavailable> {
    let request = PropertyRequest::try_new(object.clone(), Some(PRESENTATION_SET.to_owned()), name)
        .map_err(|error| invalid(error.to_string()))?;
    let resolved = match service.resolve(&request).map_err(|error| {
        let (reason, message) = property_error(error);
        (
            reason,
            message!(
                "`{PRESENTATION_SET}.{name}`: {message}",
                PRESENTATION_SET,
                name,
                message
            ),
        )
    })? {
        PropertyResolution::Absent(_) => return Ok(None),
        PropertyResolution::Present(resolved) => resolved,
    };
    let value = &resolved.property().value;
    let read = |value: &PropertyValue| match value {
        PropertyValue::Decimal(share) if (0.0..=1.0).contains(share) => Some(*share),
        _ => None,
    };
    let shares: Option<Vec<f64>> = match value {
        PropertyValue::List(values) => values.iter().map(read).collect(),
        one => read(one).map(|share| vec![share]),
    };
    shares.map(Some).ok_or_else(|| {
        (
            NotEvaluatedReason::InvalidEvidence,
            message!(
                "`{PRESENTATION_SET}.{name}` is {value}, not shares from 0 to 1",
                PRESENTATION_SET,
                name,
                value = display(Some(value))
            ),
        )
    })
}

/// An sRGB component as a share of light (IEC 61966-2-1).
fn linear(share: f64) -> Result<Interval, IntervalFailure> {
    if share <= 0.040_45 {
        return Interval::point(share).divided_by(Interval::point(12.92));
    }
    Interval::point(share)
        .plus(Interval::point(0.055))?
        .divided_by(Interval::point(1.055))?
        .power(Interval::point(2.4))
}

fn luminance(
    call: &MeasuredCall,
    object: &ObjectId,
    context: &RuleContext<'_>,
) -> Result<Measurement, Unavailable> {
    let service = context
        .services
        .get::<PropertyResolutionServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "property-resolution service is not registered".to_owned(),
            )
        })?;
    let locator = format!("{LUMINANCE}:{object}");
    let mut colours: Vec<Interval> = Vec::new();
    for (name, share) in SHARES {
        let Some(components) = component(service, object, name)? else {
            return Ok(Measurement::Absent { locator });
        };
        if colours.is_empty() {
            colours = vec![Interval::point(0.0); components.len()];
        }
        if components.is_empty() || colours.len() != components.len() {
            return Err((
                NotEvaluatedReason::InvalidEvidence,
                "its colours state different numbers of components".to_owned(),
            ));
        }
        for (sum, component) in colours.iter_mut().zip(components) {
            *sum = linear(component)
                .and_then(|light| light.times(Interval::point(share)))
                .and_then(|light| sum.plus(light))
                // Shares from 0 to 1 stay finite throughout.
                .map_err(|_| invalid("its luminance is out of range"))?;
        }
    }
    let picked = |pick: fn(Interval, Interval) -> Interval| colours.iter().copied().reduce(pick);
    let value = match call.choice("colour") {
        Some("darkest") => picked(Interval::min),
        Some("lightest") => picked(Interval::max),
        _ => picked(Interval::hull),
    }
    .expect("a colour was read");
    Ok(interval((value.lower, value.upper), None, true, locator))
}
