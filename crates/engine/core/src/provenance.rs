//! What a package says about itself: where its values come from, what its
//! rules require in words, and what its definitions declare. None of it
//! changes a result, so a mistake in it would never show in one; the
//! compiler refuses it instead. The structure of all this is the format's
//! ([`crate::format`]); what is checked here are the references within it.

use std::collections::BTreeSet;

use axioval_ir::Date;
use axioval_ir::contract::{
    Citation, DefinitionPackage, ExplanatoryImage, ParameterDefinition, ParameterKind,
    ParameterValue, RuleApplicability, RuleDefinition, RuleFolder, RuleInstance, RuleSetPackage,
    Source,
};

use crate::EngineError;
use crate::format::FormatError;

fn refuse<T>(path: String, detail: String) -> Result<T, FormatError> {
    Err(FormatError { path, detail })
}

/// The citations of one rule or component: each names a declared source, and
/// no two share an id.
struct Cited<'a> {
    sources: &'a std::collections::BTreeMap<String, Source>,
    ids: BTreeSet<&'a str>,
}

impl<'a> Cited<'a> {
    fn of(sources: &'a std::collections::BTreeMap<String, Source>) -> Self {
        Self {
            sources,
            ids: BTreeSet::new(),
        }
    }

    fn check(&mut self, citations: &'a [Citation], at: &str) -> Result<(), FormatError> {
        citations.iter().try_for_each(|citation| {
            self.check_one(citation, &format!("{at}.citations[{}]", citation.id))
        })
    }

    fn check_one(&mut self, citation: &'a Citation, at: &str) -> Result<(), FormatError> {
        if !self.sources.contains_key(&citation.source_id) {
            return refuse(
                format!("{at}.sourceId"),
                message!(
                    "the package declares no source `{source_id}`",
                    source_id = citation.source_id
                ),
            );
        }
        if !self.ids.insert(&citation.id) {
            return refuse(
                at.to_owned(),
                message!("two citations have the id `{id}`", id = citation.id),
            );
        }
        Ok(())
    }
}

fn sources(sources: &std::collections::BTreeMap<String, Source>) -> Result<(), FormatError> {
    for (id, source) in sources {
        // The format states the shape of a date; a day must also exist.
        if let Some(date) = &source.publication_date
            && date.len() == "2018-12-31".len()
            && date.parse::<Date>().is_err()
        {
            return refuse(
                format!("sources[{id}].publicationDate"),
                message!("`{date}` is no day of the calendar", date),
            );
        }
    }
    Ok(())
}

/// Checks what a ruleset says about its rules.
pub(crate) fn check_ruleset(ruleset: &RuleSetPackage) -> Result<(), FormatError> {
    sources(&ruleset.sources)?;
    folder(ruleset, &ruleset.root, "root")
}

fn folder(ruleset: &RuleSetPackage, folder_: &RuleFolder, at: &str) -> Result<(), FormatError> {
    for rule_ in &folder_.rules {
        rule(ruleset, rule_, &format!("{at}.rules[{}]", rule_.id))?;
    }
    folder_
        .folders
        .iter()
        .try_for_each(|inner| folder(ruleset, inner, &format!("{at}.folders[{}]", inner.id)))
}

fn rule(ruleset: &RuleSetPackage, rule: &RuleInstance, at: &str) -> Result<(), FormatError> {
    let mut cited = Cited::of(&ruleset.sources);
    cited.check(&rule.citations, at)?;
    for requirement in &rule.requirements {
        let at = format!("{at}.requirements[{}]", requirement.id);
        let RuleApplicability::Groups(groups) = &rule.applicability else {
            return refuse(
                at,
                "a requirement is about target groups, and the rule names none".into(),
            );
        };
        if let Some(unknown) = requirement
            .target_groups
            .iter()
            .find(|group| !groups.groups.contains_key(*group))
        {
            return refuse(
                format!("{at}.targetGroups"),
                message!("the rule has no target group `{unknown}`", unknown),
            );
        }
        cited.check(&requirement.citations, &at)?;
    }
    for (index, parameter) in rule.parameter_citations.iter().enumerate() {
        let at = format!("{at}.parameterCitations[{index}]");
        if let Some(unknown) = parameter
            .parameter_ids
            .iter()
            .find(|name| !rule.parameters.contains_key(*name))
        {
            return refuse(
                format!("{at}.parameterIds"),
                message!("the rule states no parameter `{unknown}`", unknown),
            );
        }
        cited.check_one(&parameter.citation, &format!("{at}.citation"))?;
    }
    rule.explanatory_images
        .iter()
        .try_for_each(|image| image_type(image, &format!("{at}.explanatoryImages[{}]", image.id)))
}

/// The media type of an image is the one its file name states.
fn image_type(image: &ExplanatoryImage, at: &str) -> Result<(), FormatError> {
    let extension = image
        .path
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let named = match extension.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        _ => "",
    };
    if named == image.media_type {
        return Ok(());
    }
    refuse(
        format!("{at}.mediaType"),
        message!(
            "`{path}` is no file name of the media type `{media_type}`",
            path = image.path,
            media_type = image.media_type
        ),
    )
}

/// Checks what a definition package declares.
pub(crate) fn check_definitions(package: &DefinitionPackage) -> Result<(), FormatError> {
    sources(&package.sources)?;
    let components = package
        .object_types
        .iter()
        .map(|(id, concept)| (format!("objectTypes[{id}]"), &concept.citations))
        .chain(
            package
                .properties
                .iter()
                .map(|(id, concept)| (format!("properties[{id}]"), &concept.citations)),
        )
        .chain(
            package
                .property_sets
                .iter()
                .map(|(id, concept)| (format!("propertySets[{id}]"), &concept.citations)),
        )
        .chain(
            package
                .measurements
                .iter()
                .map(|(id, concept)| (format!("measurements[{id}]"), &concept.citations)),
        );
    for (at, citations) in components {
        Cited::of(&package.sources).check(citations, &at)?;
    }
    for (id, property) in &package.properties {
        if property.unit_dimension.is_some()
            && property.value_kind != axioval_ir::contract::PropertyValueKind::Quantity
        {
            return dimension_without_quantity(&format!("properties[{id}]"));
        }
    }
    for (id, definition) in &package.definitions {
        rule_definition(package, definition, &format!("definitions[{id}]"))?;
    }
    Ok(())
}

fn rule_definition(
    package: &DefinitionPackage,
    definition: &RuleDefinition,
    at: &str,
) -> Result<(), FormatError> {
    let mut cited = Cited::of(&package.sources);
    cited.check(&definition.citations, at)?;
    for (name, declared) in &definition.parameters {
        let at = format!("{at}.parameters[{name}]");
        cited.check(&declared.citations, &at)?;
        parameter(declared, &at)?;
    }
    Ok(())
}

fn dimension_without_quantity<T>(at: &str) -> Result<T, FormatError> {
    refuse(
        format!("{at}.unitDimension"),
        "only a quantity has a dimension".into(),
    )
}

/// Checks that a parameter's members fit its kind, and that its default and
/// allowed values are values of it.
fn parameter(declared: &ParameterDefinition, at: &str) -> Result<(), FormatError> {
    if declared.unit_dimension.is_some() && declared.kind != ParameterKind::Quantity {
        return dimension_without_quantity(at);
    }
    if declared.referenced_value_kind.is_some() && declared.kind != ParameterKind::PropertyReference
    {
        return refuse(
            format!("{at}.referencedValueKind"),
            "only a property reference constrains the kind of a property".into(),
        );
    }
    if (declared.kind == ParameterKind::Table) == declared.columns.is_empty() {
        return refuse(
            format!("{at}.columns"),
            "a table declares its columns, and no other kind has any".into(),
        );
    }
    for column in &declared.columns {
        if column.unit_dimension.is_some()
            && column.kind != axioval_ir::contract::ColumnKind::Quantity
        {
            return dimension_without_quantity(&format!("{at}.columns[{}]", column.id));
        }
    }
    if declared.kind == ParameterKind::Table {
        return default_rows(declared, at);
    }
    let kind = crate::compiler::from_kind(&declared.kind);
    let stated = declared
        .default_value
        .iter()
        .map(|value| (format!("{at}.defaultValue"), value))
        .chain(
            declared
                .allowed_values
                .iter()
                .enumerate()
                .map(|(index, value)| (format!("{at}.allowedValues[{index}]"), value)),
        );
    for (at, value) in stated {
        // Only the check knows which parameters may be computed.
        let computed = matches!(value, ParameterValue::Expression { .. });
        if !computed && !kind.accepts(value) {
            return refuse(at, "it is no value of the parameter's kind".into());
        }
    }
    match &declared.default_value {
        Some(default)
            if !declared.allowed_values.is_empty()
                && !declared.allowed_values.contains(default) =>
        {
            refuse(
                format!("{at}.defaultValue"),
                "it is none of the allowed values".into(),
            )
        }
        _ => Ok(()),
    }
}

/// Checks the rows a table parameter defaults to against its columns. A
/// table file's are checked once they are loaded, when a rule binds them.
fn default_rows(declared: &ParameterDefinition, at: &str) -> Result<(), FormatError> {
    if !declared.allowed_values.is_empty() {
        return refuse(
            format!("{at}.allowedValues"),
            "a table has no allowed values".into(),
        );
    }
    let columns: Vec<_> = declared
        .columns
        .iter()
        .map(|column| (column.id.as_str(), column.kind, column.required))
        .collect();
    match &declared.default_value {
        Some(ParameterValue::Table { value: rows }) => {
            for (index, row) in rows.iter().enumerate() {
                let computed = row
                    .values()
                    .any(|cell| matches!(cell, ParameterValue::Expression { .. }));
                if !computed && let Err(detail) = crate::compiler::validate_row(&columns, row) {
                    return refuse(format!("{at}.defaultValue.value[{index}]"), detail);
                }
            }
            Ok(())
        }
        None | Some(ParameterValue::TableFile(_)) => Ok(()),
        Some(_) => refuse(
            format!("{at}.defaultValue"),
            "it is no value of the parameter's kind".into(),
        ),
    }
}

impl FormatError {
    /// As the compiler reports it, in the package `id`.
    pub(crate) fn in_package(self, package_kind: &'static str, id: &str) -> EngineError {
        EngineError::InvalidPackage {
            package_kind,
            package_id: id.to_owned(),
            path: self.path,
            detail: self.detail,
        }
    }
}
