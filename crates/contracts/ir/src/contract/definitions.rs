#![allow(missing_docs)]
use super::{
    Citation, Expression, ExternalName, LocalizedText, PackageMetadata, ParameterValue,
    ScalarValue, Selector, Source,
};
use crate::measured::ObjectKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObjectTypeDefinition {
    pub id: String,
    pub name: LocalizedText,
    pub description: Option<LocalizedText>,
    pub external_names: Vec<ExternalName>,
    #[serde(default)]
    pub citations: Vec<Citation>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropertyDefinition {
    pub id: String,
    pub name: LocalizedText,
    pub description: Option<LocalizedText>,
    pub value_kind: PropertyValueKind,
    pub unit_dimension: Option<String>,
    /// What the model schemas call it. One without any is read as the
    /// mappings supplied with the models state it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub external_names: Vec<ExternalName>,
    #[serde(default)]
    pub citations: Vec<Citation>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropertySetDefinition {
    pub id: String,
    pub name: LocalizedText,
    pub description: Option<LocalizedText>,
    pub external_names: Vec<ExternalName>,
    #[serde(default)]
    pub citations: Vec<Citation>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ParameterDefinition {
    pub id: String,
    pub name: LocalizedText,
    pub description: Option<LocalizedText>,
    pub kind: ParameterKind,
    pub referenced_value_kind: Option<PropertyValueKind>,
    #[serde(default = "yes")]
    pub required: bool,
    pub default_value: Option<ParameterValue>,
    /// The definition fixes this parameter: every instance takes
    /// `defaultValue` and may not state its own, so changing it means
    /// forking the definition. A fixed parameter requires a default, which
    /// binds it whatever `required` says. Omitted when false, so packages
    /// that fix nothing serialize unchanged.
    #[serde(default, skip_serializing_if = "is_false")]
    pub fixed: bool,
    #[serde(default)]
    pub allowed_values: Vec<ParameterValue>,
    pub unit_dimension: Option<String>,
    #[serde(default)]
    pub citations: Vec<Citation>,
    /// The columns of a `table` parameter, in presentation order; empty for
    /// every other kind and then omitted, so existing packages serialize
    /// unchanged.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<TableColumnDefinition>,
}
/// One named, typed column of a `table` parameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TableColumnDefinition {
    pub id: String,
    pub name: LocalizedText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<LocalizedText>,
    pub kind: ColumnKind,
    /// Whether every row must carry a cell in this column.
    #[serde(default = "yes")]
    pub required: bool,
    /// The dimension of a `quantity` column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit_dimension: Option<String>,
}
/// The kind of every cell in one table column.
///
/// Cells reuse the scalar value variants: a `string` or `textPattern` cell is
/// a `string` value, a `selector` cell a `selector` value, and so on. A text
/// pattern is a whole-value wildcard pattern (`*` any run, `?` one character,
/// `\` escapes the next character).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ColumnKind {
    String,
    TextPattern,
    Number,
    Quantity,
    Integer,
    Boolean,
    Selector,
    Reference,
    /// A calendar day, written as a `date` value.
    Date,
    /// An instant with its UTC offset, written as a `dateTime` value.
    DateTime,
}
impl ColumnKind {
    /// The kind's name in normalized packages.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::TextPattern => "textPattern",
            Self::Number => "number",
            Self::Quantity => "quantity",
            Self::Integer => "integer",
            Self::Boolean => "boolean",
            Self::Selector => "selector",
            Self::Reference => "reference",
            Self::Date => "date",
            Self::DateTime => "dateTime",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RuleDefinition {
    pub id: String,
    pub name: LocalizedText,
    pub description: Option<LocalizedText>,
    pub capability: String,
    #[serde(default)]
    pub parameters: BTreeMap<String, ParameterDefinition>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub citations: Vec<Citation>,
}
/// A measurement the engine does not make: whoever checks supplies its
/// results, which another program computed, as a file beside the model. The
/// declaration says what is measured and never how. Rules read it as a
/// property of the set `axioval:supplied`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MeasurementDefinition {
    pub id: String,
    pub name: LocalizedText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<LocalizedText>,
    /// What its values are: `length`, `area`, `volume`, `plane_angle`,
    /// `time`, `level` or a unit such as `W/(m2.K)`; a plain number without
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimension: Option<String>,
    /// The objects it is defined for. Reading it on another is not
    /// evaluated.
    pub defined_for: Selector,
    /// What it is computed with, by name. Results computed with anything
    /// else are not read.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub arguments: BTreeMap<String, ScalarValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub citations: Vec<Citation>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DefinitionPackage {
    pub schema_version: String,
    pub package: PackageMetadata,
    #[serde(default)]
    pub sources: BTreeMap<String, Source>,
    #[serde(default)]
    pub object_types: BTreeMap<String, ObjectTypeDefinition>,
    #[serde(default)]
    pub properties: BTreeMap<String, PropertyDefinition>,
    #[serde(default)]
    pub property_sets: BTreeMap<String, PropertySetDefinition>,
    #[serde(default)]
    pub definitions: BTreeMap<String, RuleDefinition>,
    /// The measurements whoever checks supplies, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub measurements: BTreeMap<String, MeasurementDefinition>,
    /// What rules mean by their objects, whatever a model schema calls them,
    /// by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub roles: BTreeMap<String, RoleDefinition>,
    /// How models of a type system state roles and properties. A package
    /// with any is supplied with the models, never used by a ruleset.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mappings: Vec<MappingDefinition>,
}
/// A role: what a rule means by an object, such as a load-bearing wall. It
/// names no model schema; a [`MappingDefinition`] says how one states it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoleDefinition {
    pub id: String,
    pub name: LocalizedText,
    /// What is one and what is not, in enough words that two people decide
    /// alike.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<LocalizedText>,
    /// The broader roles every object of this one has too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kind_of: Vec<String>,
    /// The kind of object it is, where measured values are defined for that
    /// kind. It counts where the source leaves the kind of an object open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_kind: Option<ObjectKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub citations: Vec<Citation>,
}
/// How models of one or more type systems state roles and properties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MappingDefinition {
    /// The type systems it speaks of, such as releases of a schema.
    pub type_systems: Vec<String>,
    /// How each role is recognised, by its id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub roles: BTreeMap<String, RoleMapping>,
    /// How each property without external names is read, by its id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, PropertyMapping>,
    /// The roles of single objects, by the id an object has outside its
    /// file, such as an IFC `GlobalId`: for what no selector tells. It ties
    /// the mapping to the models of one project.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub objects: BTreeMap<String, ObjectRoles>,
}
/// How a [`MappingDefinition`] recognises a role.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RoleMapping {
    /// The objects that have the role. A broader role it names is read as the
    /// mappings state that one, without its narrower roles.
    pub selector: Selector,
    /// Whether they are added to those of the mappings before it, instead of
    /// replacing them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adds: bool,
}
/// How a [`MappingDefinition`] reads a property.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PropertyMapping {
    /// The value, of the kind the property states; absent where it is null.
    pub expression: Expression,
}
/// The roles a [`MappingDefinition`] gives and denies one object, over what
/// its selectors and earlier mappings say.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ObjectRoles {
    /// The roles it has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub has: Vec<String>,
    /// The roles it has not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub has_not: Vec<String>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum ParameterKind {
    String,
    Boolean,
    Integer,
    Number,
    Quantity,
    Enum,
    /// An ISO 8601 calendar date.
    Date,
    /// An ISO 8601 date-time with a UTC offset.
    DateTime,
    Reference,
    ObjectTypeReference,
    PropertyReference,
    Selector,
    /// An expression; the capability states the type its value must have.
    Expression,
    StringList,
    ReferenceList,
    /// Rows of typed cells; the definition declares the columns.
    Table,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum PropertyValueKind {
    String,
    Boolean,
    Integer,
    Number,
    Quantity,
    Enum,
    /// An ISO 8601 calendar date.
    Date,
    /// An ISO 8601 date-time with a UTC offset.
    DateTime,
    Reference,
    StringList,
    ReferenceList,
}
#[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip_serializing_if signature
const fn is_false(value: &bool) -> bool {
    !*value
}
const fn yes() -> bool {
    true
}
