//! Measure values converted to canonical SI quantities.
//!
//! A measure in an IFC file is a number in some unit: the explicit unit of a
//! property, otherwise the project's default unit of that kind. Reading the
//! bare number would compare millimetres with metres, so every measure goes
//! through `ifc_properties::exact_unit`, which resolves the effective unit to
//! an exact SI scale (and offset, for degrees Celsius) or refuses. A refusal
//! is reported, never replaced by a guess. A sound pressure or sound power
//! level is stated in decibels, no scale of a base unit: its assigned unit is
//! read from the model here ([`decibels`]).

use crate::library::Worded as _;
use axioval_engine::PropertyResolutionError;
use axioval_ir::{PropertyValue, QuantityDimension};
use ifc_model::{Entity, EntityId, Model, RecordDamage, Value};
use ifc_properties::{ExactUnitError, exact_project_unit, exact_unit};

/// The measures that state a level in decibels, each with the
/// `IfcDerivedUnitEnum` constant a project assigns its unit under. IFC4 and
/// later define them and the constants; IFC2X3 has neither.
const LEVELS: [(&str, &str); 2] = [
    ("IFCSOUNDPOWERLEVELMEASURE", "SOUNDPOWERLEVELUNIT"),
    ("IFCSOUNDPRESSURELEVELMEASURE", "SOUNDPRESSURELEVELUNIT"),
];

/// `value` of declared type `measure_type` in SI, or `None` when the type is
/// not a measure at all.
///
/// Dimensionless measures (ratios, counts) become plain decimals; plane
/// angles become radians; sound pressure and sound power levels become
/// levels in decibels; everything else becomes a quantity of its SI
/// dimension.
pub(crate) fn si_value(
    model: &Model,
    measure_type: &str,
    unit: Option<EntityId>,
    value: f64,
) -> Result<Option<PropertyValue>, PropertyResolutionError> {
    let measure_type = measure_type.to_ascii_uppercase();
    let resolved = match exact_unit(model, &measure_type, unit) {
        Ok(resolved) => resolved,
        Err(ExactUnitError::NotAMeasure { .. }) => return Ok(None),
        // No scale makes a level of a sound power or pressure, so the
        // resolver maps no unit to one: only a decibel is read, as stated.
        Err(ExactUnitError::UnmappedMeasureType { .. })
            if LEVELS.iter().any(|(level, _)| *level == measure_type) =>
        {
            decibels(model, &measure_type, unit).map_err(|why| {
                PropertyResolutionError::Incomplete(message!(
                    "the unit of a {measure_type} cannot be resolved exactly: {why}",
                    measure_type,
                    why
                ))
            })?;
            return if value.is_finite() {
                Ok(Some(PropertyValue::Quantity {
                    value,
                    dimension: QuantityDimension::Level,
                }))
            } else {
                Err(PropertyResolutionError::InvalidValue)
            };
        }
        Err(error) => {
            return Err(PropertyResolutionError::Incomplete(message!(
                "the unit of a {measure_type} cannot be resolved exactly: {error}",
                measure_type,
                error = error.worded()
            )));
        }
    };
    // The double nearest the decimal stated: `950` millimetres is `0.95`
    // metres and `20` degrees Celsius are `293.15` kelvin, as a rule writes
    // them.
    let si = axioval_engine::decimal::coherent_from(value, resolved.scale, resolved.offset);
    if !si.is_finite() {
        return Err(PropertyResolutionError::InvalidValue);
    }
    let mut exponents = [0_i8; 7];
    for (target, exponent) in exponents.iter_mut().zip(resolved.dimensions) {
        *target = i8::try_from(exponent).map_err(|_| {
            PropertyResolutionError::Incomplete(message!(
                "{measure_type} has a dimension exponent out of range",
                measure_type
            ))
        })?;
    }
    Ok(Some(match QuantityDimension::from_exponents(exponents) {
        Some(dimension) => PropertyValue::Quantity {
            value: si,
            dimension,
        },
        None if measure_type.contains("PLANEANGLE") => PropertyValue::Quantity {
            value: si,
            dimension: QuantityDimension::PlaneAngle,
        },
        None => PropertyValue::Decimal(si),
    }))
}

/// Whether a level of `measure_type` is stated in decibels, or why not.
///
/// The unit that applies is the explicit one, else the one the project
/// assigns under the measure's `IfcDerivedUnitEnum` constant. IFC knows no
/// decibel among its SI unit names, and both measures are levels by
/// definition, which are stated in decibels; so a project assigning no unit
/// states decibels, and one assigned must be a decibel by name.
fn decibels(model: &Model, measure_type: &str, unit: Option<EntityId>) -> Result<(), String> {
    let Some((_, unit_type)) = LEVELS.iter().find(|(level, _)| *level == measure_type) else {
        return Err("it states no level".into());
    };
    let (unit, whose) = match unit {
        Some(unit) => (unit, "its unit"),
        None => match exact_project_unit(model, unit_type) {
            Ok(unit) => (unit, "the project's unit"),
            Err(ExactUnitError::NoProjectUnit { .. }) => return Ok(()),
            Err(error) => return Err(error.worded()),
        },
    };
    is_decibel(model, unit, unit_type)
        .map_err(|why| message!("{whose} #{unit} {why}", whose, unit = unit.0, why))
}

/// Whether `unit` is a decibel: a unit named so without dimensions, or a
/// derived unit of `unit_type` made of that unit alone, to the power one.
fn is_decibel(model: &Model, unit: EntityId, unit_type: &str) -> Result<(), String> {
    let damage =
        RecordDamage::of(model).map_err(|_| "cannot be read: the file is damaged".to_owned())?;
    let record = |id: EntityId| -> Result<&Entity, String> {
        if damage.reported(id).is_some() {
            return Err(message!(
                "cannot be read: the record #{id} is damaged",
                id = id.0
            ));
        }
        model
            .get(id)
            .ok_or_else(|| message!("cannot be read: the file has no #{id}", id = id.0))
    };
    let entity = record(unit)?;
    if !entity.is_type("IFCDERIVEDUNIT") {
        return named_decibel(&record, entity);
    }
    match entity.attribute(1) {
        Some(Value::Enum(stated)) if stated.eq_ignore_ascii_case(unit_type) => {}
        _ => return Err(message!("is no {unit_type}", unit_type)),
    }
    let elements = entity
        .attribute(0)
        .and_then(Value::as_list)
        .unwrap_or_default();
    let [Value::Ref(element)] = elements else {
        return Err("is no decibel: it is derived from several units".into());
    };
    let element = record(*element)?;
    if element.attribute(1).and_then(Value::as_i64) != Some(1) {
        return Err("is no decibel: it is derived from a power of a unit".into());
    }
    let of = element
        .reference(0)
        .ok_or_else(|| "is derived from no unit".to_owned())?;
    named_decibel(&record, record(of)?)
}

/// Whether `entity` is a unit named the decibel, without dimensions.
fn named_decibel<'m>(
    record: &dyn Fn(EntityId) -> Result<&'m Entity, String>,
    entity: &Entity,
) -> Result<(), String> {
    let name = ["IFCCONTEXTDEPENDENTUNIT", "IFCCONVERSIONBASEDUNIT"]
        .into_iter()
        .any(|named| entity.is_type(named))
        .then(|| entity.text(2))
        .flatten()
        .ok_or_else(|| {
            message!(
                "is no decibel: it is an {type_name}",
                type_name = entity.type_name
            )
        })?;
    if !["db", "decibel", "decibels"].contains(&name.trim().to_lowercase().as_str()) {
        return Err(message!("is no decibel: it is named `{name}`", name));
    }
    let exponents = record(entity.reference(0).ok_or("states no dimensions")?)?;
    if exponents.is_type("IFCDIMENSIONALEXPONENTS")
        && exponents.attributes.len() == 7
        && exponents
            .attributes
            .iter()
            .all(|exponent| exponent.as_i64() == Some(0))
    {
        Ok(())
    } else {
        Err(message!("is no decibel: `{name}` states dimensions", name))
    }
}
