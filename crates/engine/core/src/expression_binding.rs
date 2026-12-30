//! Checking a rule's expression parameters when the ruleset is compiled:
//! structure, the concepts they read and their types.

use std::collections::BTreeMap;

use axioval_ir::contract::{
    AggregateSource, CatalogueDefinition, ColumnKind, Expression, ParameterDefinition,
    ParameterKind, ParameterValue, PropertyDefinition, PropertyValueKind,
};

use axioval_ir::QuantityDimension;

use crate::EngineError;
use crate::concepts::ConceptCatalog;
use crate::expression::{
    CatalogueTypes, Type, TypeEnvironment, Unit, catalogue_column, check, check_as, measured_type,
    parse_unit, parse_whole_unit,
};

/// The types an expression of one rule may read: the vocabulary's
/// properties, measured values, and the rule's own parameters.
struct RuleEnvironment<'a> {
    concepts: &'a ConceptCatalog,
    properties: &'a BTreeMap<&'a str, &'a PropertyDefinition>,
    values: &'a BTreeMap<String, Type>,
    catalogues: &'a BTreeMap<String, CatalogueTypes>,
    ranges: &'a BTreeMap<String, Type>,
    rule: &'a str,
    parameters: &'a BTreeMap<String, ParameterValue>,
    declared: &'a BTreeMap<String, ParameterDefinition>,
}

impl TypeEnvironment for RuleEnvironment<'_> {
    fn property(&self, set: Option<&str>, name: &str) -> Result<Type, String> {
        if set == Some(axioval_ir::MEASURED_SET) {
            let found = measured_type(name)?;
            references(name, self.parameters)?;
            crate::compiler::measured_paths(self.concepts, name)?;
            return Ok(found);
        }
        if set == Some(axioval_ir::VALUE_SET) {
            return self.derived(name);
        }
        crate::compiler::require_property(self.concepts, self.rule, set, name)
            .map_err(|error| error.to_string())?;
        if set == Some(axioval_ir::SUPPLIED_SET) {
            return self
                .concepts
                .measurement(name)
                .ok_or_else(|| message!("no measurement `{name}` is declared", name))
                .and_then(crate::supplied::unit_of)
                .map(Type::Number);
        }
        if set.is_some_and(axioval_ir::is_derived_set) {
            return Ok(Type::Any);
        }
        Ok(self.properties.get(name).map_or(Type::Any, |property| {
            property_type(&property.value_kind, property.unit_dimension.as_deref())
        }))
    }

    fn members(&self, over: &AggregateSource) -> Result<(), String> {
        match over {
            AggregateSource::Path { path } => crate::path::check_steps(self.concepts, path),
            AggregateSource::Group { grouping } if !self.concepts.grouping(grouping) => Err(
                message!("the ruleset declares no grouping `{grouping}`", grouping),
            ),
            // The member in scope tells whether it has such a field.
            AggregateSource::Group { .. } | AggregateSource::Member { .. } => Ok(()),
            AggregateSource::Selector { selector } => {
                crate::compiler::validate_selector_concepts(self.concepts, self.rule, selector)
                    .map_err(|error| error.to_string())
            }
            AggregateSource::Measured { name } => axioval_ir::measured::parse_members(name)
                .map_err(|error| error.to_string())
                .and_then(|call| crate::compiler::call_paths(self.concepts, &call)),
        }
    }

    fn parameter(&self, name: &str) -> Result<Type, String> {
        let value = self
            .parameters
            .get(name)
            .ok_or_else(|| message!("the rule has no parameter `{name}`", name))?;
        value_type(value).ok_or_else(|| message!("parameter `{name}` is no single value", name))
    }

    fn derived(&self, name: &str) -> Result<Type, String> {
        self.values
            .get(name)
            .cloned()
            .ok_or_else(|| message!("the ruleset derives no value `{name}`", name))
    }

    fn lookup(&self, table: &str, column: &str) -> Result<(BTreeMap<String, Type>, Type), String> {
        let declared = self
            .declared
            .get(table)
            .filter(|declared| declared.kind == ParameterKind::Table)
            .ok_or_else(|| message!("the rule has no table parameter `{table}`", table))?;
        let columns: BTreeMap<String, Type> = declared
            .columns
            .iter()
            .map(|declared| {
                (
                    declared.id.clone(),
                    column_type(declared.kind, declared.unit_dimension.as_deref()),
                )
            })
            .collect();
        let result = columns
            .get(column)
            .cloned()
            .ok_or_else(|| message!("table `{table}` has no column `{column}`", table, column))?;
        Ok((columns, result))
    }

    fn catalogue(&self, catalogue: &str, column: &str) -> Result<Type, String> {
        catalogue_column(self.catalogues, catalogue, column)
    }

    fn catalogue_ranges(&self, catalogue: &str) -> Result<Option<Type>, String> {
        if !self.catalogues.contains_key(catalogue) {
            return Err(message!(
                "the ruleset declares no catalogue `{catalogue}`",
                catalogue
            ));
        }
        Ok(self.ranges.get(catalogue).cloned())
    }
}

/// The type of the positions each catalogue stating its entries per range
/// states (its `from` column's), by catalogue id (#324).
pub(crate) fn catalogue_ranges(catalogues: &[CatalogueDefinition]) -> BTreeMap<String, Type> {
    let types = catalogue_types(catalogues);
    catalogues
        .iter()
        .filter_map(|catalogue| {
            let ranges = catalogue.ranges.as_ref()?;
            let found = types.get(&catalogue.id)?.get(&ranges.from)?.clone();
            Some((catalogue.id.clone(), found))
        })
        .collect()
}

/// The types of each catalogue's value columns, by catalogue id: the
/// key column read as a value is the key itself, so it is not one.
pub(crate) fn catalogue_types(
    catalogues: &[CatalogueDefinition],
) -> BTreeMap<String, CatalogueTypes> {
    catalogues
        .iter()
        .map(|catalogue| {
            let columns = catalogue
                .columns
                .iter()
                .filter(|column| column.id != catalogue.key)
                .filter_map(|column| {
                    let found = match column.kind {
                        ColumnKind::Quantity => Type::Number(
                            parse_whole_unit(column.unit.as_deref().unwrap_or_default())
                                .ok()?
                                .unit()
                                .clone(),
                        ),
                        kind => column_kind_type(kind)?,
                    };
                    Some((column.id.clone(), found))
                })
                .collect();
            (catalogue.id.clone(), columns)
        })
        .collect()
}

/// Checks that every rule parameter the measured name `name` names
/// (`@name`) is one the rule states, of the kind its measured parameter
/// takes ([`axioval_ir::measured::ParameterReference`]). The anchor is
/// always bound. With every parameter it names stated, the name must state
/// one alternative of its one-of group and what its parameters need.
fn references(name: &str, parameters: &BTreeMap<String, ParameterValue>) -> Result<(), String> {
    use axioval_ir::measured::MeasuredArgument;
    let call = axioval_ir::measured::parse(name).map_err(|error| error.to_string())?;
    call.check_parameters().map_err(|error| error.to_string())?;
    for (key, argument) in call.references() {
        let MeasuredArgument::Parameter(parameter) = argument else {
            continue;
        };
        let Some(reference) = call
            .parameter(key)
            .map(|declared| declared.kind.reference())
        else {
            continue;
        };
        let stated = || {
            message!(
                "`{call}` parameter `{key}` names `@{parameter}`",
                call = call.name(),
                key,
                parameter
            )
        };
        let value = parameters.get(parameter).ok_or_else(|| {
            message!("{stated}, which the rule does not state", stated = stated())
        })?;
        let (fits, what) = bindable(reference, value);
        if !fits {
            return Err(message!(
                "{stated}, which is not {what}",
                stated = stated(),
                what
            ));
        }
    }
    Ok(())
}

/// Whether `value` is what a measured parameter naming it as `reference`
/// takes, and what that is.
fn bindable(
    reference: axioval_ir::measured::ParameterReference,
    value: &ParameterValue,
) -> (bool, &'static str) {
    use axioval_ir::measured::ParameterReference;
    let length = Unit::of(Some(QuantityDimension::Length));
    match reference {
        ParameterReference::Length => (
            match value {
                ParameterValue::Number { .. } | ParameterValue::Integer { .. } => true,
                ParameterValue::Quantity { unit, .. } => {
                    parse_unit(unit).is_ok_and(|(_, unit)| unit == length)
                }
                _ => false,
            },
            "a number of metres or a length",
        ),
        ParameterReference::StringList => (
            matches!(value, ParameterValue::StringList { .. }),
            "a string list",
        ),
        ParameterReference::String => (matches!(value, ParameterValue::String { .. }), "a string"),
        // A string holds source kinds, as the argument itself may.
        ParameterReference::Selector => (
            matches!(
                value,
                ParameterValue::Selector { .. } | ParameterValue::String { .. }
            ),
            "a selector",
        ),
        ParameterReference::Property => (
            matches!(value, ParameterValue::PropertyReference { .. }),
            "a property reference",
        ),
        ParameterReference::Table => (matches!(value, ParameterValue::Table { .. }), "a table"),
        ParameterReference::Number => (
            matches!(
                value,
                ParameterValue::Number { .. } | ParameterValue::Integer { .. }
            ),
            "a number",
        ),
        ParameterReference::Angle => (
            match value {
                ParameterValue::Number { .. } | ParameterValue::Integer { .. } => true,
                ParameterValue::Quantity { unit, .. } => parse_unit(unit)
                    .is_ok_and(|(_, unit)| unit == Unit::of(Some(QuantityDimension::PlaneAngle))),
                _ => false,
            },
            "a number of degrees or a plane angle",
        ),
        ParameterReference::Boolean => {
            (matches!(value, ParameterValue::Boolean { .. }), "a boolean")
        }
        ParameterReference::Area => (
            match value {
                ParameterValue::Number { .. } | ParameterValue::Integer { .. } => true,
                ParameterValue::Quantity { unit, .. } => parse_unit(unit)
                    .is_ok_and(|(_, unit)| unit == Unit::of(Some(QuantityDimension::Area))),
                _ => false,
            },
            "a number of square metres or an area",
        ),
        ParameterReference::Volume => (
            match value {
                ParameterValue::Number { .. } | ParameterValue::Integer { .. } => true,
                ParameterValue::Quantity { unit, .. } => parse_unit(unit)
                    .is_ok_and(|(_, unit)| unit == Unit::of(Some(QuantityDimension::Volume))),
                _ => false,
            },
            "a number of cubic metres or a volume",
        ),
    }
}

/// The unit a declared `unitDimension` names (`length`, `area`, `volume`,
/// `plane_angle`, `level`, `time`, a unit such as `W/m2K`, or the QUDT quantity kind
/// of one of the first four), if it names one. Any other quantity kind is
/// known when a value is read.
pub(crate) fn dimension_unit(dimension: Option<&str>) -> Option<Unit> {
    let dimension = dimension?.trim();
    let quantity_kind = ["https://", "http://"]
        .iter()
        .find_map(|scheme| dimension.strip_prefix(scheme))
        .and_then(|rest| rest.strip_prefix("qudt.org/vocab/quantitykind/"));
    let named = match quantity_kind.unwrap_or(dimension) {
        "length" | "Length" => Some(QuantityDimension::Length),
        "area" | "Area" => Some(QuantityDimension::Area),
        "volume" | "Volume" => Some(QuantityDimension::Volume),
        "plane_angle" | "planeAngle" | "PlaneAngle" => Some(QuantityDimension::PlaneAngle),
        "level" => Some(QuantityDimension::Level),
        "time" | "Time" => return parse_whole_unit("s").ok().map(|unit| unit.unit().clone()),
        _ => None,
    };
    named.map_or_else(
        || {
            parse_whole_unit(dimension)
                .ok()
                .map(|written| written.unit().clone().dimensional())
        },
        |named| Some(Unit::of(Some(named))),
    )
}

/// A quantity of the declared dimension, or known only when read.
fn quantity(dimension: Option<&str>) -> Type {
    dimension_unit(dimension).map_or(Type::Any, Type::Number)
}

fn property_type(kind: &PropertyValueKind, dimension: Option<&str>) -> Type {
    match kind {
        PropertyValueKind::Quantity => quantity(dimension),
        PropertyValueKind::String => Type::Text,
        PropertyValueKind::Boolean => Type::Boolean,
        PropertyValueKind::Integer => Type::Integer,
        PropertyValueKind::Number => Type::NUMBER,
        PropertyValueKind::Enum => Type::Enum(None),
        PropertyValueKind::Date => Type::Date,
        PropertyValueKind::DateTime => Type::DateTime,
        // Every other kind is known when read.
        PropertyValueKind::Reference
        | PropertyValueKind::StringList
        | PropertyValueKind::ReferenceList => Type::Any,
    }
}

fn column_type(kind: ColumnKind, dimension: Option<&str>) -> Type {
    match kind {
        ColumnKind::Quantity => quantity(dimension),
        ColumnKind::String | ColumnKind::TextPattern => Type::Text,
        ColumnKind::Integer => Type::Integer,
        ColumnKind::Number => Type::NUMBER,
        ColumnKind::Boolean => Type::Boolean,
        ColumnKind::Date => Type::Date,
        ColumnKind::DateTime => Type::DateTime,
        ColumnKind::Selector | ColumnKind::Reference => Type::Any,
    }
}

/// The type of a scalar parameter value.
pub(crate) fn value_type(value: &ParameterValue) -> Option<Type> {
    Some(match value {
        ParameterValue::Boolean { .. } => Type::Boolean,
        ParameterValue::Integer { .. } => Type::Integer,
        ParameterValue::Number { .. } => Type::NUMBER,
        ParameterValue::Quantity { unit, .. } => Type::Number(
            parse_whole_unit(unit).map_or(Unit::NONE, |written| written.unit().clone()),
        ),
        ParameterValue::String { .. } => Type::Text,
        ParameterValue::Enum { value } => Type::Enum(Some(vec![value.clone()])),
        ParameterValue::Date { .. } => Type::Date,
        ParameterValue::DateTime { .. } => Type::DateTime,
        _ => return None,
    })
}

/// Checks every expression parameter of a bound rule: its structure, the
/// concepts it reads, and that its value is a truth.
pub(crate) fn check_rule_expressions(
    vocabulary: &Vocabulary<'_>,
    rule: &str,
    parameters: &BTreeMap<String, ParameterValue>,
    declared: &BTreeMap<String, ParameterDefinition>,
    descriptors: &[crate::ParameterDescriptor],
) -> Result<(), EngineError> {
    let environment = RuleEnvironment {
        concepts: vocabulary.concepts,
        properties: vocabulary.properties,
        values: &vocabulary.values,
        catalogues: &vocabulary.catalogues,
        ranges: &vocabulary.ranges,
        rule,
        parameters,
        declared,
    };
    for (name, value) in parameters {
        let parameter_type = descriptors
            .iter()
            .find(|descriptor| descriptor.name == *name)
            .map(|descriptor| descriptor.parameter_type);
        let invalid = |path: String, detail: String| EngineError::InvalidExpression {
            rule: rule.into(),
            parameter: name.clone(),
            path,
            detail,
        };
        let check = |expression: &Expression, path: &str, expected: Option<Type>| {
            expression
                .validate()
                .map_err(|error| invalid(path.to_owned(), error.to_string()))?;
            filter_concepts(vocabulary.concepts, rule, expression)?;
            let found = crate::expression::check(expression, path, &environment)
                .map_err(|error| invalid(error.path.clone(), error.to_string()))?;
            match expected {
                Some(expected) if !fits(&expected, &found) => Err(invalid(
                    path.to_owned(),
                    message!(
                        "`{path}`: {expected} is needed, not {found}",
                        path,
                        expected,
                        found
                    ),
                )),
                _ => Ok(()),
            }
        };
        match (value, parameter_type) {
            (ParameterValue::Expression { value: expression }, kind) => {
                let text = descriptors
                    .iter()
                    .any(|descriptor| descriptor.name == *name && descriptor.expression_text);
                let expected = match kind {
                    // The capability checks it against what only it knows.
                    _ if text => {
                        filter_concepts(vocabulary.concepts, rule, expression)?;
                        continue;
                    }
                    None | Some(crate::ParameterType::Expression) => Some(Type::Boolean),
                    Some(crate::ParameterType::NumberExpression) => Some(Type::NUMBER),
                    Some(kind) => parameter_type_of(kind),
                };
                check(expression, name, expected)?;
            }
            (ParameterValue::Table { value: rows }, Some(crate::ParameterType::Table(columns))) => {
                for (index, row) in rows.iter().enumerate() {
                    for (column, cell) in row {
                        let ParameterValue::Expression { value: expression } = cell else {
                            continue;
                        };
                        let expected = columns
                            .iter()
                            .find(|declared| declared.id == column)
                            .and_then(|declared| column_kind_type(declared.kind));
                        check(expression, &format!("{name}[{index}].{column}"), expected)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// Whether a value of type `found` may stand where `expected` is needed: a
/// quantity of any unit where a quantity is, text or an enumeration value
/// where either is, and a value known only when read anywhere.
fn fits(expected: &Type, found: &Type) -> bool {
    match (expected, found) {
        (_, Type::Any | Type::Null) | (Type::Text | Type::Enum(_), Type::Text | Type::Enum(_)) => {
            true
        }
        // A quantity parameter takes any unit but a plain number's.
        (Type::Number(unit), Type::Number(found)) if !unit.is_plain() => !found.is_plain(),
        (Type::Number(unit), Type::Integer) => unit.is_plain(),
        (expected, found) => expected == found,
    }
}

/// The type a computed parameter of `kind` must have.
fn parameter_type_of(kind: crate::ParameterType) -> Option<Type> {
    use crate::ParameterType as P;
    Some(match kind {
        P::Boolean => Type::Boolean,
        P::Integer => Type::Integer,
        P::Number => Type::NUMBER,
        // Any non-plain unit; `fits` accepts every one.
        P::Quantity => Type::Number(Unit::of(Some(QuantityDimension::Length))),
        P::String => Type::Text,
        P::Enum => Type::Enum(None),
        P::Date => Type::Date,
        P::DateTime => Type::DateTime,
        _ => return None,
    })
}

/// The type a computed cell of a column of `kind` must have.
fn column_kind_type(kind: ColumnKind) -> Option<Type> {
    Some(match kind {
        ColumnKind::String | ColumnKind::TextPattern => Type::Text,
        ColumnKind::Integer => Type::Integer,
        ColumnKind::Number => Type::NUMBER,
        ColumnKind::Quantity => Type::Number(Unit::of(Some(QuantityDimension::Length))),
        ColumnKind::Boolean => Type::Boolean,
        ColumnKind::Date => Type::Date,
        ColumnKind::DateTime => Type::DateTime,
        ColumnKind::Selector | ColumnKind::Reference => return None,
    })
}

impl Vocabulary<'_> {
    /// The types the vocabulary declares, as a run installs them.
    pub(crate) fn declared_types(&self) -> crate::expression::DeclaredTypes {
        let properties = self
            .properties
            .iter()
            .map(|(id, property)| {
                (
                    (*id).to_owned(),
                    property_type(&property.value_kind, property.unit_dimension.as_deref()),
                )
            })
            .collect();
        crate::expression::DeclaredTypes::new(properties, self.values.clone())
            .with_catalogues(self.catalogues.clone())
            .with_catalogue_ranges(self.ranges.clone())
    }
}

/// What a ruleset's expressions may read: its concepts, the vocabulary's
/// property definitions and the types of its derived values.
pub(crate) struct Vocabulary<'a> {
    pub(crate) concepts: &'a ConceptCatalog,
    pub(crate) properties: &'a BTreeMap<&'a str, &'a PropertyDefinition>,
    pub(crate) values: BTreeMap<String, Type>,
    pub(crate) catalogues: BTreeMap<String, CatalogueTypes>,
    pub(crate) ranges: BTreeMap<String, Type>,
}

/// What the selectors and expressions of one package of mappings may read:
/// its own concepts.
pub(crate) struct PackageVocabulary<'a> {
    concepts: &'a ConceptCatalog,
    properties: BTreeMap<&'a str, &'a PropertyDefinition>,
}

impl<'a> PackageVocabulary<'a> {
    pub(crate) fn new(
        concepts: &'a ConceptCatalog,
        package: &'a axioval_ir::DefinitionPackage,
    ) -> Self {
        Self {
            concepts,
            properties: package
                .properties
                .iter()
                .map(|(id, property)| (id.as_str(), property))
                .collect(),
        }
    }

    fn vocabulary(&self) -> Vocabulary<'_> {
        Vocabulary {
            concepts: self.concepts,
            properties: &self.properties,
            values: BTreeMap::new(),
            catalogues: BTreeMap::new(),
            ranges: BTreeMap::new(),
        }
    }

    pub(crate) fn declared_types(&self) -> crate::expression::DeclaredTypes {
        self.vocabulary().declared_types()
    }

    /// Checks that `selector` names what is declared and that its
    /// expressions are truths.
    pub(crate) fn check_selector(
        &self,
        place: &str,
        selector: &axioval_ir::contract::Selector,
    ) -> Result<(), EngineError> {
        crate::compiler::validate_selector_concepts(self.concepts, place, selector)?;
        check_selector(&self.vocabulary(), place, "selector", selector)
    }

    /// Checks that `expression`, which reads the property `property`, names
    /// what is declared, reads no rule's outcome and is of the type
    /// `expected`.
    pub(crate) fn check_value(
        &self,
        property: &str,
        expression: &Expression,
        expected: &Type,
    ) -> Result<(), EngineError> {
        let invalid = |detail: String| EngineError::InvalidExpression {
            rule: property.into(),
            parameter: "expression".into(),
            path: "expression".into(),
            detail,
        };
        expression_concepts(self.concepts, property, expression)?;
        if let Some(rule) = expression.rule_references().first() {
            return Err(invalid(message!(
                "it reads rule `{rule}`'s outcome; a value is derived before any rule runs",
                rule
            )));
        }
        let vocabulary = self.vocabulary();
        let (parameters, declared) = (BTreeMap::new(), BTreeMap::new());
        let environment = RuleEnvironment {
            concepts: vocabulary.concepts,
            properties: vocabulary.properties,
            values: &vocabulary.values,
            catalogues: &vocabulary.catalogues,
            ranges: &vocabulary.ranges,
            rule: property,
            parameters: &parameters,
            declared: &declared,
        };
        let found = check(expression, "expression", &environment)
            .map_err(|error| invalid(error.to_string()))?;
        if matches!(expected, Type::Any) || fits(expected, &found) {
            return Ok(());
        }
        Err(invalid(message!(
            "`{path}`: {expected} is needed, not {found}",
            path = "expression",
            expected,
            found
        )))
    }
}

/// Checks a ruleset's derived values in dependency order, then every
/// expression selector it holds, and gives the values' expressions: each
/// well formed, reading only declared concepts and values.
pub(crate) fn check_values<'a>(
    concepts: &'a ConceptCatalog,
    properties: &'a BTreeMap<&'a str, &'a PropertyDefinition>,
    catalogues: &[CatalogueDefinition],
    ruleset: &axioval_ir::RuleSetPackage,
) -> Result<(Vocabulary<'a>, BTreeMap<String, Expression>), EngineError> {
    let values = &ruleset.values;
    let ranges = catalogue_ranges(catalogues);
    let catalogues = catalogue_types(catalogues);
    let mut types = BTreeMap::new();
    let none = BTreeMap::new();
    let undeclared = BTreeMap::new();
    for name in crate::values::order(values)? {
        let expression = &values[&name].expression;
        let invalid = |detail: String| EngineError::InvalidValue {
            value: name.clone(),
            detail,
        };
        expression
            .validate()
            .map_err(|error| invalid(error.to_string()))?;
        filter_concepts(concepts, &name, expression)?;
        if let Some(rule) = expression.rule_references().first() {
            return Err(invalid(message!(
                "it reads rule `{rule}`'s outcome; a value is derived before any rule runs",
                rule
            )));
        }
        let environment = RuleEnvironment {
            concepts,
            properties,
            values: &types,
            catalogues: &catalogues,
            ranges: &ranges,
            rule: &name,
            parameters: &none,
            declared: &undeclared,
        };
        let found = check(expression, &format!("values.{name}"), &environment)
            .map_err(|error| invalid(error.to_string()))?;
        types.insert(name, found);
    }
    let expressions = values
        .iter()
        .map(|(name, definition)| (name.clone(), definition.expression.clone()))
        .collect();
    let vocabulary = Vocabulary {
        concepts,
        properties,
        values: types,
        catalogues,
        ranges,
    };
    check_ruleset_selectors(&vocabulary, ruleset)?;
    Ok((vocabulary, expressions))
}

/// Checks an expression's structure and that every property it reads is a
/// declared concept, a measured name the registry accepts or a value the
/// ruleset derives; its types are checked once the values are known.
pub(crate) fn expression_concepts(
    concepts: &ConceptCatalog,
    rule: &str,
    expression: &Expression,
) -> Result<(), EngineError> {
    let invalid = |detail: String| EngineError::InvalidExpression {
        rule: rule.into(),
        parameter: "selector".into(),
        path: "selector.expression".into(),
        detail,
    };
    expression
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    let mut pending = vec![expression];
    while let Some(node) = pending.pop() {
        if let Expression::Property {
            property_set,
            property,
            ..
        } = node
        {
            crate::compiler::require_property(concepts, rule, property_set.as_deref(), property)?;
        }
        pending.extend(node.children());
    }
    filter_concepts(concepts, rule, expression)
}

/// Checks the concepts every aggregate member filter in `expression` names.
fn filter_concepts(
    concepts: &ConceptCatalog,
    rule: &str,
    expression: &Expression,
) -> Result<(), EngineError> {
    expression
        .filters()
        .into_iter()
        .try_for_each(|filter| crate::compiler::validate_selector_concepts(concepts, rule, filter))
}

/// Checks that every expression of `selector` is a truth over what the
/// ruleset declares, reading no rule parameter. `owner` and `place` name
/// where the selector sits (a rule and its applicability, a classification
/// and its row).
pub(crate) fn check_selector(
    vocabulary: &Vocabulary<'_>,
    owner: &str,
    place: &str,
    selector: &axioval_ir::contract::Selector,
) -> Result<(), EngineError> {
    let none = BTreeMap::new();
    let undeclared = BTreeMap::new();
    let environment = RuleEnvironment {
        concepts: vocabulary.concepts,
        properties: vocabulary.properties,
        values: &vocabulary.values,
        catalogues: &vocabulary.catalogues,
        ranges: &vocabulary.ranges,
        rule: owner,
        parameters: &none,
        declared: &undeclared,
    };
    for expression in selector.expressions() {
        check_as(
            expression,
            "selector.expression",
            &Type::Boolean,
            &environment,
        )
        .map_err(|error| EngineError::InvalidExpression {
            rule: owner.into(),
            parameter: place.into(),
            path: error.path.clone(),
            detail: error.to_string(),
        })?;
    }
    Ok(())
}

/// Checks every expression selector of `ruleset`: in its rules'
/// applicability and selector parameters (table cells included), its
/// classifications' rows, its groupings' members and its relations' ends.
pub(crate) fn check_ruleset_selectors(
    vocabulary: &Vocabulary<'_>,
    ruleset: &axioval_ir::RuleSetPackage,
) -> Result<(), EngineError> {
    use axioval_ir::contract::{RuleApplicability, RuleFolder, Selector};
    fn values<'a>(value: &'a ParameterValue, out: &mut Vec<&'a Selector>) {
        match value {
            ParameterValue::Selector { value } => out.push(value),
            ParameterValue::Table { value: rows } => {
                for cell in rows.iter().flat_map(std::collections::BTreeMap::values) {
                    values(cell, out);
                }
            }
            _ => {}
        }
    }
    fn folder(vocabulary: &Vocabulary<'_>, folder_: &RuleFolder) -> Result<(), EngineError> {
        for rule in &folder_.rules {
            let applicability: Vec<&Selector> = match &rule.applicability {
                RuleApplicability::Selector(selector) => vec![selector],
                RuleApplicability::Groups(groups) => groups
                    .groups
                    .values()
                    .map(|group| &group.selector)
                    .collect(),
            };
            for selector in applicability {
                check_selector(vocabulary, &rule.id, "applicability", selector)?;
            }
            for (name, value) in &rule.parameters {
                let mut selectors = Vec::new();
                values(value, &mut selectors);
                for selector in selectors {
                    check_selector(vocabulary, &rule.id, name, selector)?;
                }
            }
        }
        folder_
            .folders
            .iter()
            .try_for_each(|inner| folder(vocabulary, inner))
    }
    folder(vocabulary, &ruleset.root)?;
    for (id, classification) in &ruleset.classifications {
        for (index, row) in classification.rows.iter().enumerate() {
            check_selector(vocabulary, id, &format!("rows[{index}]"), &row.selector)?;
        }
    }
    for (id, grouping) in &ruleset.groupings {
        check_selector(vocabulary, id, "members", &grouping.members)?;
    }
    for (id, relation) in &ruleset.relations {
        check_selector(vocabulary, id, "from", &relation.from)?;
        check_selector(vocabulary, id, "to", &relation.to)?;
    }
    Ok(())
}

#[cfg(test)]
mod dimension_tests {
    use super::{QuantityDimension, Unit, dimension_unit};

    #[test]
    fn a_quantity_kind_is_the_dimension_it_names() {
        let kind = |name: &str| format!("https://qudt.org/vocab/quantitykind/{name}");
        for (name, dimension) in [
            ("Length", QuantityDimension::Length),
            ("Area", QuantityDimension::Area),
            ("Volume", QuantityDimension::Volume),
            ("PlaneAngle", QuantityDimension::PlaneAngle),
        ] {
            assert_eq!(
                dimension_unit(Some(&kind(name))),
                Some(Unit::of(Some(dimension)))
            );
        }
        assert_eq!(dimension_unit(Some(&kind("Luminance"))), None);
        assert_eq!(dimension_unit(None), None);
    }
}
