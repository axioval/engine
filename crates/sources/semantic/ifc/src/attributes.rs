//! Entity attributes read as properties in the reserved attribute sets.
//!
//! Much of what a checker asks about an IFC object is not in a property set
//! but in the entity itself: a space's number is `IfcSpace.Name`, its name is
//! `LongName`, a door's construction type is the `Name` of its
//! `IfcDoorType`. A request in [`ATTRIBUTE_SET`] reads the object's own
//! attribute by its schema name; one in [`TYPE_ATTRIBUTE_SET`] reads the
//! attribute of the type object assigned through `IfcRelDefinesByType`.
//!
//! Only scalar values that mean the same in every file are answered: text,
//! enumerations, booleans, integers, unit-free reals, measures
//! (`IfcLengthMeasure`, ...) converted from the project's default unit to SI,
//! and a reference to another instance, as that instance's source-qualified
//! identity. A select holding a typed value is read as that type. A measure
//! whose unit cannot be resolved exactly is refused, as is an aggregate
//! stating members. An unset attribute (`$`), an empty aggregate (`()`), a
//! logical unknown (`.U.`, which states no truth value), an attribute the
//! entity does not declare, and an object with no type are exact absences;
//! an object typed twice is a conflict.

use axioval_ir::wording::Listed as _;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use axioval_engine::PropertyResolutionError;
use axioval_ir::{
    ATTRIBUTE_SET, BODY_SET, MATERIAL_SET, ObjectId, PRESENTATION_BLUE, PRESENTATION_COLOUR,
    PRESENTATION_GREEN, PRESENTATION_LAYER, PRESENTATION_RED, PRESENTATION_SET,
    PRESENTATION_TRANSPARENCY, PropertyValue, SourceId, TASK_SET, TYPE_ATTRIBUTE_SET,
};
use ifc_model::{EntityId, Model, Value};
use ifc_schema::{Schema, TypeKind};

use crate::bodies::Bodies;
use crate::layers::{self, LayerIndex};
use crate::materials::Materials;
use crate::measure::si_value;
use crate::release::Release;
use crate::styles::{self, StyleIndex};
use crate::tasks::Tasks;

/// A present attribute value and the locator detail that proves it.
pub(crate) struct AttributeValue {
    pub(crate) value: PropertyValue,
    pub(crate) detail: String,
}

/// Type objects assigned to each object, with the assigning relationship.
pub(crate) type TypeIndex = BTreeMap<EntityId, Vec<(EntityId, EntityId)>>;

/// Answers attribute requests for one model.
pub(crate) struct Attributes {
    release: Release,
    /// The model's type, layer and style assignments, each indexed on its
    /// first request.
    /// Kept with the model, not in a check's derivation store (#443): read
    /// from the model alone, it is the same for every check of it.
    types: OnceLock<Result<TypeIndex, String>>,
    layers: OnceLock<Result<LayerIndex, String>>,
    styles: OnceLock<Result<StyleIndex, String>>,
    materials: Materials,
    tasks: Tasks,
    bodies: Bodies,
}

impl Attributes {
    pub(crate) fn new(release: Release) -> Self {
        Self {
            release,
            types: OnceLock::new(),
            layers: OnceLock::new(),
            styles: OnceLock::new(),
            materials: Materials::new(release),
            tasks: Tasks::new(release),
            bodies: Bodies::new(release),
        }
    }

    /// Reads `name` in the reserved `set` for `object`; `Ok(None)` is exact absence.
    pub(crate) fn resolve(
        &self,
        (source, model): (&SourceId, &Model),
        object: EntityId,
        set: &str,
        name: &str,
    ) -> Result<Option<AttributeValue>, PropertyResolutionError> {
        let schema = self.release.schema;
        let read = |id: EntityId| read(schema, (source, model), id, name);
        if set == ATTRIBUTE_SET {
            return read(object).map(|value| {
                value.map(|value| AttributeValue {
                    value,
                    detail: format!("attribute:{object}:{name}"),
                })
            });
        }
        if set == PRESENTATION_SET {
            if name.eq_ignore_ascii_case(PRESENTATION_TRANSPARENCY) {
                return self.transparency(model, object);
            }
            let component = [PRESENTATION_RED, PRESENTATION_GREEN, PRESENTATION_BLUE]
                .iter()
                .position(|component| name.eq_ignore_ascii_case(component));
            if component.is_some() || name.eq_ignore_ascii_case(PRESENTATION_COLOUR) {
                return self.colour(model, object, component);
            }
            return self.layer(model, object, name);
        }
        if set == MATERIAL_SET {
            return self.materials.resolve(model, object, name);
        }
        if set == TASK_SET {
            return self.tasks.resolve(model, object, name);
        }
        if set == BODY_SET {
            return self.bodies.resolve(model, object, name);
        }
        debug_assert_eq!(set, TYPE_ATTRIBUTE_SET);
        let types = self
            .types
            .get_or_init(|| index_types(schema, model))
            .as_ref()
            .map_err(|message| PropertyResolutionError::Incomplete(message.clone()))?;
        match types.get(&object).map(Vec::as_slice) {
            None | Some([]) => Ok(None),
            Some([(type_object, relationship)]) => read(*type_object).map(|value| {
                value.map(|value| AttributeValue {
                    value,
                    detail: format!("type-attribute:{relationship}:{type_object}:{name}"),
                })
            }),
            Some(several) => Err(PropertyResolutionError::Conflicting(message!(
                "{object} is typed by {several_count} type objects ({type_object})",
                object,
                several_count = several.len(),
                type_object = several
                    .iter()
                    .map(|(type_object, _)| type_object.to_string())
                    .collect::<Vec<_>>()
                    .listed(", ")
            ))),
        }
    }
}

impl Attributes {
    /// Every distinct presentation layer of `object`, sorted by name.
    ///
    /// An object on no layer is exactly absent, but only in a model that
    /// assigns layers at all; in one without a single layer assignment the
    /// source answers that it records none.
    fn layer(
        &self,
        model: &Model,
        object: EntityId,
        name: &str,
    ) -> Result<Option<AttributeValue>, PropertyResolutionError> {
        if !name.eq_ignore_ascii_case(PRESENTATION_LAYER) {
            return Ok(None);
        }
        let schema = self.release.schema;
        let index = self
            .layers
            .get_or_init(|| layers::index(schema, model))
            .as_ref()
            .map_err(|message| PropertyResolutionError::Incomplete(message.clone()))?;
        if index.is_empty() {
            // Nothing in the model is on a layer: an object's missing layer
            // says nothing about it. The message names the source only, so
            // every object answers identically and is reported once.
            return Err(PropertyResolutionError::NotRecorded(
                "the source assigns no presentation layers (no IfcPresentationLayerAssignment)"
                    .into(),
            ));
        }
        let found = layers::layers_of(schema, model, index, object)
            .map_err(PropertyResolutionError::Incomplete)?;
        if found.is_empty() {
            return Ok(None);
        }
        let assignments: Vec<String> = found.values().map(ToString::to_string).collect();
        Ok(Some(AttributeValue {
            value: PropertyValue::List(found.into_keys().map(PropertyValue::String).collect()),
            detail: format!("layer:{object}:{}", assignments.join(",")),
        }))
    }
}

impl Attributes {
    /// The surfaces drawing `object`'s body, and where they come from as
    /// `what`'s evidence; none for an object with no styled surface.
    ///
    /// Items styled themselves state their own; items without a surface
    /// style are drawn with the styles of the object's material.
    fn surfaces(
        &self,
        model: &Model,
        object: EntityId,
        what: &str,
    ) -> Result<(Vec<styles::Surface>, String), PropertyResolutionError> {
        let schema = self.release.schema;
        let index = self
            .styles
            .get_or_init(|| styles::index(schema, model))
            .as_ref()
            .map_err(|message| PropertyResolutionError::Incomplete(message.clone()))?;
        let surfaces = styles::surfaces_of(schema, model, index, object)?;
        // The material is consulted only when an item needs it and some
        // material in the model is styled at all.
        let material = if surfaces.unstyled && index.styles_materials() {
            let materials = self.materials.material_ids(model, object)?;
            index.material_surfaces(schema, model, &materials)?
        } else {
            Vec::new()
        };
        let ids = |surfaces: &[styles::Surface]| {
            let mut ids: Vec<EntityId> = surfaces.iter().map(|surface| surface.style).collect();
            ids.sort_unstable();
            ids.dedup();
            ids.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut detail = format!("{what}:{object}");
        if !surfaces.items.is_empty() {
            detail = format!("{detail}:{}", ids(&surfaces.items));
        }
        if !material.is_empty() {
            detail = format!("{detail}:material:{}", ids(&material));
        }
        let mut found = surfaces.items;
        found.extend(material);
        Ok((found, detail))
    }

    /// Every distinct surface transparency of `object`'s body, ascending.
    /// An object with no styled surface is exactly absent.
    fn transparency(
        &self,
        model: &Model,
        object: EntityId,
    ) -> Result<Option<AttributeValue>, PropertyResolutionError> {
        let (surfaces, detail) = self.surfaces(model, object, "transparency")?;
        if surfaces.is_empty() {
            return Ok(None);
        }
        let mut values: Vec<f64> = surfaces
            .iter()
            .map(|surface| surface.transparency)
            .collect();
        values.sort_by(f64::total_cmp);
        values.dedup();
        Ok(Some(AttributeValue {
            value: PropertyValue::List(values.into_iter().map(PropertyValue::Decimal).collect()),
            detail,
        }))
    }

    /// Every distinct surface colour of `object`'s body, as `#RRGGBB` in
    /// order, or one `component` of each in that order.
    fn colour(
        &self,
        model: &Model,
        object: EntityId,
        component: Option<usize>,
    ) -> Result<Option<AttributeValue>, PropertyResolutionError> {
        let (surfaces, detail) = self.surfaces(model, object, "colour")?;
        if surfaces.is_empty() {
            return Ok(None);
        }
        let mut colours = BTreeMap::new();
        for surface in surfaces {
            let colour = surface
                .colour
                .map_err(PropertyResolutionError::Incomplete)?;
            colours.entry(hex(colour)).or_insert(colour);
        }
        let values = colours
            .into_iter()
            .map(|(written, colour)| match component {
                Some(component) => PropertyValue::Decimal(colour[component]),
                None => PropertyValue::String(written),
            });
        Ok(Some(AttributeValue {
            value: PropertyValue::List(values.collect()),
            detail,
        }))
    }
}

/// A colour as `#RRGGBB`, each component from 0 to 1 rounded to a byte.
fn hex(colour: [f64; 3]) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let [red, green, blue] = colour.map(|component| (component * 255.0).round() as u8);
    format!("#{red:02X}{green:02X}{blue:02X}")
}

/// One attribute of one entity, by schema name (ASCII case-insensitive).
fn read(
    schema: &Schema,
    (source, model): (&SourceId, &Model),
    id: EntityId,
    name: &str,
) -> Result<Option<PropertyValue>, PropertyResolutionError> {
    let entity = model
        .get(id)
        .ok_or(PropertyResolutionError::InvalidRequest)?;
    let attributes = schema.attributes(&entity.type_name);
    let Some((slot, attribute)) = attributes
        .iter()
        .enumerate()
        .find(|(_, attribute)| attribute.name.eq_ignore_ascii_case(name))
    else {
        // The entity type declares no such attribute: it cannot have it.
        return Ok(None);
    };
    let unsupported = |why: &str| {
        Err(PropertyResolutionError::Unavailable(message!(
            "{id}.{attribute} {why}",
            id,
            attribute = attribute.name,
            why
        )))
    };
    if attribute.aggregate {
        // An empty aggregate states no value, as `$` does.
        return match entity.attribute(slot) {
            Some(Value::Null) => Ok(None),
            Some(Value::List(members)) if members.is_empty() => Ok(None),
            _ => unsupported("is an aggregate, not a scalar value"),
        };
    }
    match entity.attribute(slot) {
        None => Err(PropertyResolutionError::Incomplete(message!(
            "{id} has no slot for {attribute}",
            id,
            attribute = attribute.name
        ))),
        // A logical unknown states no truth value.
        Some(Value::Null | Value::LogicalUnknown) => Ok(None),
        Some(Value::Ref(target)) => {
            if model.get(*target).is_none() {
                return Err(PropertyResolutionError::Incomplete(message!(
                    "{id}.{attribute} references {target}, which is not in the model",
                    id,
                    attribute = attribute.name,
                    target
                )));
            }
            ObjectId::new(source.clone(), target.to_string())
                .map(|target| Some(PropertyValue::Reference(target)))
                .map_err(|_| PropertyResolutionError::InvalidRequest)
        }
        Some(Value::Derived) => unsupported("is derived and holds no stated value"),
        Some(Value::Typed { type_name, value }) => {
            typed(schema, model, type_name, value).and_then(|value| match value {
                Some(value) => Ok(Some(value)),
                None => unsupported("holds a value this adapter cannot read exactly"),
            })
        }
        Some(value) => {
            typed(schema, model, &attribute.type_name, value).and_then(|value| match value {
                Some(value) => Ok(Some(value)),
                None => unsupported("holds a value this adapter cannot read exactly"),
            })
        }
    }
}

/// A value of declared type `type_name`: a measure in SI, or a plain scalar.
fn typed(
    schema: &Schema,
    model: &Model,
    type_name: &str,
    value: &Value,
) -> Result<Option<PropertyValue>, PropertyResolutionError> {
    let raw = match value {
        Value::Text(text) => crate::temporal::Raw::Text(text),
        Value::Integer(seconds) => crate::temporal::Raw::Integer(*seconds),
        _ => crate::temporal::Raw::Other,
    };
    if let Some(value) = crate::temporal::read(type_name, &raw) {
        return value.map(Some);
    }
    if type_name.to_ascii_uppercase().ends_with("MEASURE") {
        #[allow(clippy::cast_precision_loss)]
        let number = match value {
            Value::Real(number) => *number,
            Value::Integer(number) if number.unsigned_abs() <= 1 << 53 => *number as f64,
            _ => return Ok(None),
        };
        // Attributes carry no explicit unit: the project default applies.
        return si_value(model, type_name, None, number);
    }
    Ok(scalar(schema, type_name, value))
}

/// A scalar value of declared type `type_name`, when it reads the same in every file.
fn scalar(schema: &Schema, type_name: &str, value: &Value) -> Option<PropertyValue> {
    if schema.entity(type_name).is_some() {
        return None;
    }
    let kind = schema
        .type_def(type_name)
        .map(|definition| &definition.kind);
    if let Some(TypeKind::Enumeration(_)) = kind {
        return match value {
            Value::Enum(item) => Some(PropertyValue::String(item.to_string())),
            _ => None,
        };
    }
    if let Some(TypeKind::Select(_)) = kind {
        // A select value is written typed; an untyped one cannot be placed.
        return None;
    }
    let base = schema.resolve_defined(type_name).to_ascii_uppercase();
    match value {
        Value::Text(text) if base.starts_with("STRING") => {
            Some(PropertyValue::String(text.to_string()))
        }
        Value::Bool(flag) if base == "BOOLEAN" || base == "LOGICAL" => {
            Some(PropertyValue::Boolean(*flag))
        }
        Value::Integer(number) if base == "INTEGER" => Some(PropertyValue::Integer(*number)),
        Value::Real(number) if base == "REAL" && number.is_finite() => {
            Some(PropertyValue::Decimal(*number))
        }
        #[allow(clippy::cast_precision_loss)]
        Value::Integer(number) if base == "REAL" && number.unsigned_abs() <= 1 << 53 => {
            Some(PropertyValue::Decimal(*number as f64))
        }
        _ => None,
    }
}

/// Every `IfcRelDefinesByType` edge, object to (type object, relationship).
pub(crate) fn index_types(schema: &Schema, model: &Model) -> Result<TypeIndex, String> {
    let names = schema.attribute_names("IfcRelDefinesByType");
    let slot = |name: &str| {
        names
            .iter()
            .position(|candidate| *candidate == name)
            .ok_or_else(|| message!("IfcRelDefinesByType declares no {name}", name))
    };
    let (related, relating) = (slot("RelatedObjects")?, slot("RelatingType")?);
    let mut index = TypeIndex::new();
    for relationship in model.ids_of_type("IfcRelDefinesByType") {
        let malformed = |what: &str| {
            message!(
                "{relationship} (IfcRelDefinesByType) {what}",
                relationship,
                what
            )
        };
        let entity = model
            .get(*relationship)
            .ok_or_else(|| malformed("is indexed but absent"))?;
        let Some(Value::Ref(type_object)) = entity.attribute(relating) else {
            return Err(malformed("has no RelatingType reference"));
        };
        if model.get(*type_object).is_none() {
            return Err(malformed("references a missing type object"));
        }
        let Some(Value::List(objects)) = entity.attribute(related) else {
            return Err(malformed("has no RelatedObjects list"));
        };
        for object in objects {
            let Value::Ref(object) = object else {
                return Err(malformed("lists a related object that is not a reference"));
            };
            let entry = index.entry(*object).or_default();
            if !entry.iter().any(|(held, _)| held == type_object) {
                entry.push((*type_object, *relationship));
            }
        }
    }
    Ok(index)
}
