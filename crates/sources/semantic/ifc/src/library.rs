//! What the errors of the libraries this crate calls say, in their own
//! words, by variant: so a message quoting one keeps a code and arguments
//! ([`axioval_ir::wording::library`]). A variant left out here, one a later
//! release adds, or one it words anew is quoted as it stands.

use axioval_ir::wording::{Quoted, Verbatim, debugged, library};
use ifc_classification::ClassificationError;
use ifc_geometry::GeometryError;
use ifc_georef::GeorefError;
use ifc_material::MaterialError;
use ifc_model::ModelError;
use ifc_properties::{ExactPropertyError, ExactUnitError};
use ifc_style::StyleError;

/// A library's error whose variants are worded here.
pub(crate) trait Worded {
    /// The library's text, noted by its variant.
    fn worded(&self) -> String;
}

impl Worded for GeometryError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || {
            match self {
        GeometryError::MissingEntity { referrer, missing } => message!("{referrer} references missing entity {missing}", referrer, missing),
        GeometryError::MissingAttribute { entity, type_name, attribute } => message!("{entity} ({type_name}) has no {attribute}", entity, type_name = Verbatim(type_name), attribute = Verbatim(attribute)),
        GeometryError::WrongValueKind { entity, type_name, attribute, expected, found } => message!("{entity} ({type_name}).{attribute}: expected {expected}, found {found}", entity, type_name = Verbatim(type_name), attribute = Verbatim(attribute), expected = Quoted(expected), found = Quoted(found)),
        GeometryError::WrongEntityType { entity, actual, expected } => message!("{entity} is {actual}, not a {expected}", entity, actual = Quoted(actual), expected = Quoted(expected)),
        GeometryError::Unsupported { type_name, entity, detail } => message!("{type_name} ({entity}) is valid IFC but not yet interpreted: {detail}", type_name = Verbatim(type_name), entity, detail = Quoted(detail)),
        GeometryError::CyclicChain { kind, entity } => message!("cyclic {kind} chain through {entity}", kind = Quoted(kind), entity),
        GeometryError::UnitRecordDamaged { entity, diagnostic } => message!("{entity} is a unit record the reader reported (diagnostic {diagnostic}), so the model's units are not shown", entity, diagnostic),
        GeometryError::UnitsIncomplete { diagnostics } => message!("{diagnostics} reader diagnostics may hide a unit record, so the model's units are not shown", diagnostics),
        GeometryError::ChainTooDeep { kind, entity, limit } => message!("{kind} chain through {entity} exceeded depth {limit}", kind = Quoted(kind), entity, limit),
        GeometryError::AggregateTooLarge { entity, type_name, requested, what, limit } => message!("{entity} ({type_name}) declares {requested} {what}, over the limit of {limit}", entity, type_name = Verbatim(type_name), requested, what = Quoted(what), limit),
        GeometryError::LayerNotSplit { layer, product, cause } => message!("layer {layer} of {product} could not be split from its Body: {cause}", layer, product, cause = Quoted(cause)),
        GeometryError::OpeningNotSubtracted { opening, host, cause } => message!("opening {opening} could not be subtracted from {host}: {cause}", opening, host, cause = Quoted(cause)),
        GeometryError::GridAxisWithoutGrid { axis } => message!("grid axis {axis} belongs to no IfcGrid, so it has no placement frame", axis),
        GeometryError::PlacementRelToConflict { placement, stated, implied } => message!("{placement}: PlacementRelTo {stated} resolves to a different frame than {implied}, the placement of the alignment or grid it is defined on", placement, stated, implied),
        GeometryError::Degenerate { entity, type_name, detail } => message!("{entity} ({type_name}) is geometrically invalid: {detail}", entity, type_name = Verbatim(type_name), detail = Quoted(detail)),
        GeometryError::Units(detail) => message!("unit resolution failed: {detail}", detail = Quoted(detail)),
        GeometryError::LengthUnitUndeclared { .. } => "the model declares no length unit (no IfcProject, no UnitsInContext, or no LENGTHUNIT in it), so its coordinates have no scale".to_owned(),
        GeometryError::AngleUnitUndeclared { entity } => message!("{entity} holds a plane angle, and the project declares no PLANEANGLEUNIT", entity),
        GeometryError::UnitUnreadable { unit, unit_type, detail } => message!("{unit} ({unit_type}) cannot be read: {detail}", unit, unit_type = Verbatim(unit_type), detail = Quoted(detail)),
        GeometryError::UnitsAmbiguous { first, second, kind } => message!("{first} and {second} are both the model's {kind}; IFC allows one", first, second, kind = Quoted(kind)),
            _ => String::new(),
        }
        })
    }
}

impl Worded for GeorefError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || {
            match self {
        GeorefError::MissingEntity { referrer, missing } => message!("{referrer} references missing {missing}", referrer, missing),
        GeorefError::WrongType { entity, actual, expected } => message!("{entity} is {actual}, expected {expected}", entity, actual = Quoted(actual), expected = Quoted(expected)),
        GeorefError::MissingAttribute { entity, name, index } => message!("{entity} is missing {name} at slot {index}", entity, name = Verbatim(name), index),
        GeorefError::InvalidAttribute { entity, name, index } => message!("{entity} has invalid {name} at slot {index}", entity, name = Verbatim(name), index),
        GeorefError::UnsupportedOperation { entity, actual } => message!("{entity} uses unsupported coordinate operation {actual}", entity, actual = Quoted(actual)),
        GeorefError::CoordinateMeasureMismatch { entity, actual, expected } => message!("{entity} has {actual} coordinates, this reader requires {expected}", entity, actual = Quoted(actual), expected = Quoted(expected)),
        GeorefError::DegenerateAxis { entity } => message!("{entity} has a zero-length or non-finite map x axis", entity),
        GeorefError::InvalidScale { entity, value } => message!("{entity} has invalid map scale {value}", entity, value),
        GeorefError::InvalidUnit { entity, detail } => message!("{entity} has unsupported or invalid map unit: {detail}", entity, detail = Quoted(detail)),
        GeorefError::UnitCycle { entity } => message!("unit conversion chain at {entity} is cyclic or too deep", entity),
        GeorefError::UnitRecordDamaged { entity, diagnostic } => message!("{entity} is a unit record the reader reported (diagnostic {diagnostic}), so the map unit is not shown", entity, diagnostic),
        GeorefError::RecordDamaged { entity, diagnostic } => message!("{entity} is a record the reader reported (diagnostic {diagnostic}), so the georeferencing is not shown", entity, diagnostic),
        GeorefError::RecordsIncomplete { diagnostics } => message!("{diagnostics} reader diagnostics may hide a record georeferencing reads, so it is not shown", diagnostics),
        GeorefError::MissingSchema => "model header declares no FILE_SCHEMA token".to_owned(),
        GeorefError::AmbiguousSchema { tokens } => message!("model header declares multiple schemas: {tokens}", tokens = Quoted(format!("{tokens:?}"))),
        GeorefError::UnsupportedSchema { token } => message!("schema {token} does not declare IFC georeferencing entities or its coordinate-operation profile is not projected here", token = Verbatim(token)),
        GeorefError::MissingProjectFrame => "chaining a project-to-map operation onto a project frame requires that frame to be supplied explicitly".to_owned(),
        GeorefError::DegenerateProjectFrame => "supplied project frame is not an invertible rigid transform (zero or non-finite determinant)".to_owned(),
        GeorefError::NonFiniteDirection { entity } => message!("{entity} has a non-finite or zero-length direction", entity),
        GeorefError::RuleViolation { entity, rule } => message!("{entity} violates {rule}", entity, rule = Quoted(rule)),
        GeorefError::InvalidCompoundAngle { entity, name, index, rule } => message!("{entity} {name} at slot {index} violates {rule}", entity, name = Verbatim(name), index, rule = Quoted(rule)),
        GeorefError::InvalidParameter { name, value } => message!("parameter {name} has invalid value {value}", name = Verbatim(name), value),
        GeorefError::IncompletePropertySets { host, missing } => message!("{host} carries one georeferencing property set but not {missing}", host, missing = Quoted(missing)),
        GeorefError::MissingProperty { property_set, name } => message!("{property_set} has no value for required property {name}", property_set, name = Verbatim(name)),
        GeorefError::InvalidProperty { property_set, name, property, expected } => message!("{property_set} property {name} ({property}) must be {expected}", property_set, name = Verbatim(name), property, expected = Quoted(expected)),
            _ => String::new(),
        }
        })
    }
}

impl Worded for ClassificationError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || match self {
            ClassificationError::WrongEntityType { expected, actual } => message!(
                "expected {expected}, found {actual}",
                expected = Verbatim(expected),
                actual = Verbatim(actual)
            ),
            ClassificationError::MissingAttribute {
                entity,
                id,
                attribute,
            } => message!(
                "{entity} {id} is missing required attribute {attribute}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute)
            ),
            ClassificationError::InvalidValue {
                entity,
                id,
                attribute,
                value,
            } => message!(
                "{entity} {id} has invalid {attribute}: {value}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute),
                value = Verbatim(value)
            ),
            ClassificationError::UnknownEntity { id } => message!("entity {id} does not exist", id),
            ClassificationError::DanglingReference {
                entity,
                id,
                attribute,
                target,
            } => message!(
                "{entity} {id}.{attribute} reference {target} does not resolve",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute),
                target
            ),
            ClassificationError::ReferenceType {
                entity,
                id,
                attribute,
                target,
                actual,
                expected,
            } => message!(
                "{entity} {id}.{attribute} reference {target} has type {actual}, expected {expected}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute),
                target,
                actual = Verbatim(actual),
                expected = Verbatim(expected)
            ),
            ClassificationError::Cycle { path } => message!(
                "classification hierarchy contains a cycle: {path}",
                path = Quoted(format!("{path:?}"))
            ),
            ClassificationError::BudgetExceeded {
                max_depth,
                max_nodes,
            } => message!(
                "classification hierarchy exceeded max_depth={max_depth} or max_nodes={max_nodes}",
                max_depth,
                max_nodes
            ),
            ClassificationError::AmbiguousType { object, count } => message!(
                "object {object} has {count} assigned IFC types",
                object,
                count
            ),
            ClassificationError::MultipleSchemas { schemas } => message!(
                "the header declares {schemas} schemas; classification reads bind to exactly one",
                schemas
            ),
            ClassificationError::NotInSchema {
                entity,
                id,
                attribute,
                schema,
            } => message!(
                "{entity} {id}.{attribute} is not defined by {schema}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute),
                schema = Quoted(format!("{schema:?}"))
            ),
            ClassificationError::StructuredValue {
                entity,
                id,
                attribute,
                target,
            } => message!(
                "{entity} {id}.{attribute} is the record {target}, not text",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute),
                target
            ),
            ClassificationError::UnsupportedSchema { schema } => message!(
                "the header declares {schema}, a release this crate has no verified layout for",
                schema = Verbatim(schema)
            ),
            ClassificationError::EntityNotInSchema { entity, schema } => message!(
                "cannot author {entity}: not an instantiable entity of {schema}",
                entity = Verbatim(entity),
                schema = Quoted(format!("{schema:?}"))
            ),
            _ => String::new(),
        })
    }
}

impl Worded for MaterialError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || match self {
            MaterialError::WrongEntityType { expected, actual } => message!(
                "expected {expected}, found {actual}",
                expected = Verbatim(expected),
                actual = Verbatim(actual)
            ),
            MaterialError::MissingAttribute {
                entity,
                id,
                attribute,
            } => message!(
                "{entity} {id} is missing required attribute {attribute}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute)
            ),
            MaterialError::InvalidValue {
                entity,
                id,
                attribute,
                value,
            } => message!(
                "{entity} {id} has invalid {attribute}: {value}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute),
                value = Verbatim(value)
            ),
            MaterialError::UnknownEntity { id } => message!("entity {id} does not exist", id),
            MaterialError::DanglingReference { target, source_id } => message!(
                "reference {target} from {source_id} does not resolve",
                target,
                source_id
            ),
            MaterialError::ReferenceType {
                target,
                source_id,
                actual,
                expected,
            } => message!(
                "reference {target} from {source_id} has type {actual}, expected {expected}",
                target,
                source_id,
                actual = Verbatim(actual),
                expected = Verbatim(expected)
            ),
            MaterialError::AmbiguousAssignment { object, count } => message!(
                "object {object} is assigned {count} distinct materials",
                object,
                count
            ),
            MaterialError::AmbiguousType { object, count } => message!(
                "object {object} has {count} assigned IFC types",
                object,
                count
            ),
            MaterialError::MultipleSchemas { schemas } => message!(
                "the header declares {schemas} schemas; material reads bind to exactly one",
                schemas
            ),
            MaterialError::UnsupportedSchema { schema } => message!(
                "the header declares {schema}, a release this crate has no verified layout for",
                schema = Verbatim(schema)
            ),
            MaterialError::NotInSchema {
                entity,
                id,
                attribute,
                schema,
            } => message!(
                "{entity} {id}.{attribute} is not defined by {schema}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute),
                schema = Quoted(format!("{schema:?}"))
            ),
            MaterialError::EntityNotInSchema { entity, schema, .. } => message!(
                "{entity} is not an instantiable entity of {schema}",
                entity = Verbatim(entity),
                schema = Quoted(format!("{schema:?}"))
            ),
            _ => String::new(),
        })
    }
}

impl Worded for StyleError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || match self {
            StyleError::UnknownEntity { id } => message!("entity {id} does not exist", id),
            StyleError::WrongEntityType {
                expected,
                actual,
                id,
            } => message!(
                "expected {expected}, found {actual} at {id}",
                expected = Verbatim(expected),
                actual = Verbatim(actual),
                id
            ),
            StyleError::UnsupportedEntity { schema, entity } => message!(
                "schema {schema} does not declare {entity}",
                schema = Verbatim(schema),
                entity = Verbatim(entity)
            ),
            StyleError::UnsupportedSchema { schema } => message!(
                "schema {schema} is not a release this projection is verified for",
                schema = Verbatim(schema)
            ),
            StyleError::MissingAttribute {
                entity,
                id,
                attribute,
            } => message!(
                "{entity} {id} is missing required attribute {attribute}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute)
            ),
            StyleError::InvalidValue {
                entity,
                id,
                attribute,
                value,
            } => message!(
                "{entity} {id} has invalid {attribute}: {value}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute),
                value = Verbatim(value)
            ),
            StyleError::UnsupportedAttribute {
                entity,
                schema,
                attribute,
            } => message!(
                "entity {entity} in schema {schema} has no attribute {attribute}",
                entity = Verbatim(entity),
                schema = Verbatim(schema),
                attribute = Verbatim(attribute)
            ),
            StyleError::DanglingReference { target, source_id } => message!(
                "reference {target} from {source_id} does not resolve",
                target,
                source_id
            ),
            StyleError::ReferenceType {
                target,
                actual,
                expected,
            } => message!(
                "reference {target} has type {actual}, expected {expected}",
                target,
                actual = Verbatim(actual),
                expected = Verbatim(expected)
            ),
            StyleError::OutOfRange {
                entity,
                id,
                attribute,
                minimum,
                maximum,
                value,
            } => message!(
                "{entity} {id}.{attribute} is outside [{minimum}, {maximum}]: {value}",
                entity = Verbatim(entity),
                id,
                attribute = Verbatim(attribute),
                minimum,
                maximum,
                value
            ),
            StyleError::AmbiguousStyleAssignment { item, count } => message!(
                "representation item {item} has {count} direct styled-item assignments",
                item,
                count
            ),
            StyleError::UnsupportedFill {
                style,
                construct,
                entity,
            } => message!(
                "fill area style {style} uses {construct} at {entity}, which is not resolved into hatch lines",
                style,
                construct = Quoted(construct),
                entity
            ),
            StyleError::UnitUndeclared { entity, unit } => message!(
                "{entity} needs the project {unit}, which is not stated",
                entity,
                unit = Quoted(unit)
            ),
            StyleError::InvalidUnits { factor, value } => message!(
                "unit factor {factor} must be finite and positive, got {value}",
                factor = Quoted(factor),
                value
            ),
            StyleError::UnknownTargetView { value } => message!(
                "{value} is no IfcGeometricProjectionEnum literal",
                value = Quoted(format!("{value:?}"))
            ),
            _ => String::new(),
        })
    }
}

impl Worded for ModelError {
    #[allow(clippy::too_many_lines, unreachable_patterns)] // One arm a variant.
    fn worded(&self) -> String {
        library(self, || match self {
            ModelError::Io(detail) => message!("io error: {detail}", detail = Quoted(detail)),
            ModelError::WrongFormat { expected, detail } => message!(
                "not a {expected} file: {detail}",
                expected = Verbatim(expected),
                detail = Quoted(detail)
            ),
            ModelError::Syntax { offset, detail } => message!(
                "syntax error at byte {offset}: {detail}",
                offset,
                detail = Quoted(detail)
            ),
            ModelError::DanglingReference { from, to } => {
                message!("entity {from} references missing entity {to}", from, to)
            }
            ModelError::DuplicateId(detail) => {
                message!("duplicate entity id {detail}", detail = Quoted(detail))
            }
            ModelError::Write(detail) => message!("write error: {detail}", detail = Quoted(detail)),
            _ => String::new(),
        })
    }
}

impl Worded for ExactUnitError {
    fn worded(&self) -> String {
        library(self, || {
            message!(
                "exact IFC unit resolution failed: {cause}",
                cause = debugged(self)
            )
        })
    }
}

impl Worded for ExactPropertyError {
    fn worded(&self) -> String {
        library(self, || {
            message!(
                "exact IFC property resolution failed: {cause}",
                cause = debugged(self)
            )
        })
    }
}

#[cfg(test)]
mod tests {
    /// The variants a refusal may name by its `Debug` text
    /// ([`axioval_ir::wording::debugged`]), each a text of the catalogue.
    const VARIANTS: &[&str] = &[
        "ComplexBudgetExceeded",
        "ComplexCycle",
        "ComplexTooDeep",
        "ConflictingOperationType",
        "ConflictingPartitioningType",
        "ConversionChainTooDeep",
        "CyclicConversion",
        "DamagedRecord",
        "DimensionMismatch",
        "DuplicateAggregateMember",
        "DuplicateMatchingProperties",
        "DuplicateMatchingSets",
        "DuplicateProjectUnit",
        "IncompleteModel",
        "InconsistentValues",
        "InvalidOccurrenceTarget",
        "InvalidPanelWidth",
        "InvalidQueryObject",
        "InvalidSplit",
        "InvalidTypeTarget",
        "LiningCount",
        "MalformedAggregate",
        "MalformedEntitySlots",
        "MalformedName",
        "MalformedUnit",
        "MeasureNotInSchema",
        "MissingOperationType",
        "MissingOverallHeight",
        "MissingOverallWidth",
        "MissingPanelWidth",
        "MissingPartitioningType",
        "MissingReference",
        "MissingSchema",
        "MissingSplit",
        "MissingValueSlot",
        "MultipleProjects",
        "MultipleSchemas",
        "MultipleTypeAssignments",
        "NoLiningProperties",
        "NoPanelProperties",
        "NoPlanHandedness",
        "NoProject",
        "NoProjectUnit",
        "NonFiniteReal",
        "NonRigidPlacement",
        "NotAMeasure",
        "NotAPredefinedSet",
        "NotInSchema",
        "PanelCount",
        "PanelMismatch",
        "PanelWidthsDoNotPartition",
        "RefusedOperation",
        "RefusedPanelOperation",
        "RefusedPartitioning",
        "Structure",
        "UnexpectedUnit",
        "UnitTypeMismatch",
        "UnknownPrefix",
        "UnknownUnitName",
        "UnmappedMeasureType",
        "UnplacedPanel",
        "UnsupportedDefinition",
        "UnsupportedOffset",
        "UnsupportedProperty",
        "UnsupportedRelationship",
        "UnsupportedSchema",
        "UnsupportedTypeObject",
        "UnsupportedUnit",
        "UnsupportedValue",
    ];

    #[test]
    fn every_variant_has_an_entry() {
        for variant in VARIANTS {
            let entry = format!(": \"{variant}\"");
            assert!(crate::MESSAGES.en.contains(&entry), "{variant}");
        }
    }

    /// A text a library words anew is quoted from it: then its pattern
    /// above is out of date.
    #[test]
    fn the_libraries_say_what_is_worded_here() {
        use super::*;
        use axioval_ir::wording::{Catalogue, Gaps, Locale, Recording};
        use ifc_model::EntityId;

        let recording = Recording::start();
        let catalogue =
            Catalogue::compile(&[axioval_ir::wording::MESSAGES, crate::MESSAGES]).unwrap();
        let (one, two) = (EntityId(1), EntityId(2));
        for text in [
            GeometryError::MissingEntity {
                referrer: one,
                missing: two,
            }
            .worded(),
            GeometryError::GridAxisWithoutGrid { axis: one }.worded(),
            GeorefError::DegenerateAxis { entity: one }.worded(),
            GeorefError::MissingSchema.worded(),
            ClassificationError::UnknownEntity { id: one }.worded(),
            MaterialError::AmbiguousType {
                object: one,
                count: 2,
            }
            .worded(),
            StyleError::DanglingReference {
                target: one,
                source_id: two,
            }
            .worded(),
            ModelError::DanglingReference { from: one, to: two }.worded(),
            ExactUnitError::NoProject.worded(),
            ExactPropertyError::MissingSchema.worded(),
        ] {
            let mut gaps = Gaps::default();
            let worded = catalogue.word(&recording, &text, Some(Locale::De), &mut gaps);
            let german = worded.translation.unwrap().message;
            assert!(gaps.is_empty() && german != text, "{text}");
            assert!(!german.contains("Programmbibliothek"), "{german}");
        }
    }
}
