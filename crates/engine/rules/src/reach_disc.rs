//! Reach discs: how far an object reaches where it states its reach as a
//! length, such as a crane's jib. The disc lies in plan about the object's
//! placement point (the origin its source places it at), never about its
//! footprint: a slewing jib's body says nothing about where it reaches.
//!
//! `effective-coverage` covers by such discs and reads the radius and the
//! placement here:
//!
//! - a radius is a length quantity of at least zero, or a measured interval
//!   of one. One not stated (absent, null or blank) is told apart from one
//!   that cannot be read: a bare number states no unit, so it is no length;
//! - a centre is the placement's origin, read from the object-frame
//!   service, so a turned placement and a body modelled off its origin move
//!   nothing.

use axioval_engine::{NotEvaluatedReason, ObjectFrameServiceHandle, RuleContext};
use axioval_ir::{Evidence, ObjectId, PropertyValue, QuantityDimension};

use crate::selection::object_by_id;
use crate::support::{PropertyRef, Unavailable, display, resolve, undefined};

/// An interval `(lower, upper)`.
pub(crate) type Span = (f64, f64);

/// A length an object states.
pub(crate) enum Stated {
    /// The interval it lies in, a point where it is stated exactly.
    Length(Span, Vec<Evidence>),
    /// Not stated: absent, null or blank.
    Missing(Vec<Evidence>),
    /// It cannot be read, or is no length.
    Unknown(Unavailable),
}

/// The length `object` states under `property`.
fn length(context: &RuleContext<'_>, object: &ObjectId, property: PropertyRef<'_>) -> Stated {
    let Some(found) = object_by_id(context, object) else {
        return Stated::Unknown((
            NotEvaluatedReason::IncompleteEvidence,
            format!("{object} is not in the project"),
        ));
    };
    let resolved = match resolve(context, found, property) {
        Ok(resolved) => resolved,
        Err((reason, message)) => {
            return Stated::Unknown((reason, format!("{property} of {object}: {message}")));
        }
    };
    let cited = resolved.evidence();
    let value = resolved.value();
    if undefined(value) {
        return Stated::Missing(cited);
    }
    match value.and_then(metres) {
        Some(span) => Stated::Length(span, cited),
        None => Stated::Unknown((
            NotEvaluatedReason::InvalidEvidence,
            format!("{property} of {object} is {}, not a length", display(value)),
        )),
    }
}

/// The radius `object` states under `property`: a length of at least zero.
pub(crate) fn radius(
    context: &RuleContext<'_>,
    object: &ObjectId,
    property: PropertyRef<'_>,
) -> Stated {
    match length(context, object, property) {
        Stated::Length((lower, upper), _) if lower < 0.0 => Stated::Unknown((
            NotEvaluatedReason::InvalidEvidence,
            format!(
                "{property} of {object} is {}, and a reach is not negative",
                if lower < upper {
                    format!("between {lower} and {upper} m")
                } else {
                    format!("{lower} m")
                }
            ),
        )),
        stated => stated,
    }
}

/// A length as the interval it lies in: a length quantity, or a measured
/// one.
fn metres(value: &PropertyValue) -> Option<Span> {
    match value {
        PropertyValue::Quantity {
            value,
            dimension: QuantityDimension::Length,
        } => Some((*value, *value)),
        PropertyValue::Measured {
            lower,
            upper,
            dimension: Some(QuantityDimension::Length),
        } => Some((*lower, *upper)),
        _ => None,
    }
    .filter(|(lower, upper)| lower.is_finite() && upper.is_finite() && lower <= upper)
}

/// Where `object` is placed in plan, in the frame the geometry services
/// measure in: every source of a session is measured about one local origin
/// (#372), so the centres of two sources compare as their bodies do.
pub(crate) fn centre(
    context: &RuleContext<'_>,
    object: &ObjectId,
) -> Result<([f64; 2], Evidence), Unavailable> {
    let frames = context
        .services
        .get::<ObjectFrameServiceHandle>()
        .ok_or_else(|| {
            (
                NotEvaluatedReason::MissingService,
                "object-frame service is not registered".to_owned(),
            )
        })?;
    let frame = frames.object_frame(object).map_err(|error| {
        let (reason, _) = crate::body_extent::frame_error(&error);
        (
            reason,
            format!("the placement of {object} cannot be read: {error}"),
        )
    })?;
    let [x, y, _] = frame.frame().origin().coordinates_metres();
    Ok(([x, y], frame.evidence().clone()))
}
