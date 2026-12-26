//! What a selector node states beyond its structure, checked when a ruleset
//! is compiled.
//!
//! A comparison that can never be decided (a text pattern over a number, a
//! list compared without saying how, a value of another kind than the
//! property's) would leave every object not evaluated, model after model.
//! The package says so on its own, so the compiler refuses it with the
//! package's mistake rather than a run with the model's. Whatever only a value read from a
//! model tells is still checked when it is read.

use axioval_ir::TemporalPrecision;
use axioval_ir::contract::{
    ComparisonOperator, ParameterValue, PropertyValueKind, Quantifier, Selector, SourceField,
};

use crate::concepts::ConceptCatalog;
use crate::xsd_pattern;

/// A comparison as a selector states it.
struct Comparison<'a> {
    operator: &'a ComparisonOperator,
    value: Option<&'a ParameterValue>,
    /// `caseSensitive` is false or `trim` true.
    folds_text: bool,
    quantifier: Option<Quantifier>,
    precision: Option<TemporalPrecision>,
}

/// Refuses `selector`, one node without those inside it, if it states a
/// comparison, a pattern or a path that can never be decided.
pub(crate) fn check(concepts: &ConceptCatalog, selector: &Selector) -> Result<(), String> {
    match selector {
        Selector::Property {
            property_set,
            property,
            operator,
            value,
            case_sensitive,
            trim,
            quantifier,
            precision,
        } => comparison(
            concepts.value_kind(property_set.as_deref(), property),
            &Comparison {
                operator,
                value: value.as_ref(),
                folds_text: !case_sensitive || *trim,
                quantifier: *quantifier,
                precision: *precision,
            },
        )
        .map_err(|detail| message!("comparing `{property}`: {detail}", property, detail)),
        Selector::PropertyPattern {
            property_set_pattern,
            property_pattern,
            operator,
            value,
            case_sensitive,
            trim,
            quantifier,
            precision,
            ..
        } => {
            for pattern in property_set_pattern.iter().chain([property_pattern]) {
                schema_pattern(pattern)?;
            }
            let comparison_ = Comparison {
                operator,
                value: value.as_ref(),
                folds_text: !case_sensitive || *trim,
                quantifier: *quantifier,
                precision: *precision,
            };
            comparison(None, &comparison_).map_err(|detail| {
                message!(
                    "comparing `{property}`: {detail}",
                    property = property_pattern,
                    detail
                )
            })
        }
        Selector::Source {
            field,
            operator,
            value,
            case_sensitive,
            trim,
            quantifier,
        } => {
            let kind = match field {
                SourceField::FileSize => PropertyValueKind::Integer,
                _ => PropertyValueKind::String,
            };
            let comparison_ = Comparison {
                operator,
                value: value.as_ref(),
                folds_text: !case_sensitive || *trim,
                quantifier: *quantifier,
                precision: None,
            };
            comparison(Some(kind), &comparison_).map_err(|detail| {
                message!(
                    "comparing `{property}`: {detail}",
                    property = field.as_str(),
                    detail
                )
            })
        }
        Selector::Classification {
            code,
            code_pattern,
            include_descendants,
            ..
        } => {
            if code.is_some() && code_pattern.is_some() {
                return Err("`code` and `codePattern` exclude each other".into());
            }
            if *include_descendants && code.is_none() && code_pattern.is_none() {
                return Err("`includeDescendants` needs a `code` or a `codePattern`".into());
            }
            code_pattern.as_deref().map_or(Ok(()), schema_pattern)
        }
        Selector::Related { path, .. } => crate::path::check_steps(concepts, path),
        _ => Ok(()),
    }
}

fn schema_pattern(pattern: &str) -> Result<(), String> {
    xsd_pattern::translate(pattern).map(drop).map_err(|why| {
        message!(
            "`{pattern}` is no XML Schema pattern the engine reads: {why}",
            pattern,
            why
        )
    })
}

/// Refuses a comparison no value of `kind` decides; `kind` is `None` where
/// only reading the value tells it.
fn comparison(kind: Option<PropertyValueKind>, stated: &Comparison<'_>) -> Result<(), String> {
    use ComparisonOperator as Op;
    let operator = name(stated.operator);
    let presence = matches!(stated.operator, Op::Exists | Op::IsEmpty | Op::IsNotEmpty);
    if presence && stated.quantifier.is_some() {
        return Err(message!(
            "the {operator} operator must not have a quantifier",
            operator
        ));
    }
    let value = match stated.value {
        Some(_) if presence => {
            return Err(message!(
                "the {operator} operator must not have a value",
                operator
            ));
        }
        None if !presence => return Err("comparison has no expected value".into()),
        value => value,
    };
    let kind = match kind {
        Some(PropertyValueKind::StringList | PropertyValueKind::ReferenceList)
            if !presence && stated.quantifier.is_none() =>
        {
            return Err(
                "the value is a list; state `quantifier` `any` or `all` to compare its values"
                    .into(),
            );
        }
        Some(PropertyValueKind::StringList) => Some(PropertyValueKind::String),
        Some(PropertyValueKind::ReferenceList) => Some(PropertyValueKind::Reference),
        kind => kind,
    };
    let compared = match value {
        None => None,
        Some(value) => {
            compared_kind(kind.as_ref(), stated, value)?;
            Some(value)
        }
    };
    let text = matches!(
        compared,
        Some(
            ParameterValue::String { .. }
                | ParameterValue::Enum { .. }
                | ParameterValue::Reference { .. }
                | ParameterValue::StringList { .. }
        )
    );
    if stated.folds_text && !text {
        return Err("`caseSensitive` and `trim` apply to text comparisons only".into());
    }
    let temporal = matches!(
        compared,
        Some(ParameterValue::Date { .. } | ParameterValue::DateTime { .. })
    );
    if stated.precision.is_some() && !temporal {
        return Err("`precision` applies to a date or date-time comparison only".into());
    }
    Ok(())
}

/// Refuses a value the operator does not take, or of another kind than the
/// property states.
fn compared_kind(
    kind: Option<&PropertyValueKind>,
    stated: &Comparison<'_>,
    value: &ParameterValue,
) -> Result<(), String> {
    use ComparisonOperator as Op;
    let operator = name(stated.operator);
    let text_property = kind.is_none_or(|kind| {
        matches!(
            kind,
            PropertyValueKind::String | PropertyValueKind::Enum | PropertyValueKind::Reference
        )
    });
    let of_text = || {
        if text_property {
            Ok(())
        } else {
            Err(message!(
                "`{operator}` compares texts, and the property states none",
                operator
            ))
        }
    };
    match stated.operator {
        Op::Matches | Op::Like | Op::Contains => {
            if !matches!(value, ParameterValue::String { .. }) {
                return Err(message!(
                    "`{operator}` takes {kind}",
                    operator,
                    kind = "a string"
                ));
            }
            of_text()
        }
        Op::OneOf | Op::NoneOf => {
            if !matches!(value, ParameterValue::StringList { .. }) {
                return Err(message!("`{operator}` takes a string list", operator));
            }
            of_text()
        }
        _ => {
            let Some(found) = scalar_kind(value) else {
                return Err(message!(
                    "`{operator}` does not apply to this value",
                    operator
                ));
            };
            let ordering = !matches!(stated.operator, Op::Equals | Op::NotEquals);
            if ordering
                && matches!(
                    found,
                    PropertyValueKind::Boolean
                        | PropertyValueKind::Enum
                        | PropertyValueKind::Reference
                )
            {
                return Err(message!(
                    "`{operator}` does not apply to this value",
                    operator
                ));
            }
            let Some(kind) = kind else { return Ok(()) };
            if comparable(kind, &found, stated.precision.is_some()) {
                Ok(())
            } else {
                Err(message!(
                    "the property states {kind}, not {found}",
                    kind = kind_name(kind),
                    found = kind_name(&found)
                ))
            }
        }
    }
}

/// Whether values of the two kinds compare: texts, enumeration values and
/// references with one another, whole numbers with other plain numbers, and,
/// at day precision, which reads a date-time as the day it states, dates with
/// date-times. Any other kind compares only with itself.
fn comparable(left: &PropertyValueKind, right: &PropertyValueKind, by_day: bool) -> bool {
    use PropertyValueKind as K;
    let group = |kind: &K| match kind {
        K::String | K::Enum | K::Reference => K::String,
        K::Integer | K::Number => K::Number,
        K::Date | K::DateTime if by_day => K::Date,
        other => other.clone(),
    };
    group(left) == group(right)
}

/// The kind of property a scalar value could be read from.
fn scalar_kind(value: &ParameterValue) -> Option<PropertyValueKind> {
    Some(match value {
        ParameterValue::String { .. } => PropertyValueKind::String,
        ParameterValue::Boolean { .. } => PropertyValueKind::Boolean,
        ParameterValue::Integer { .. } => PropertyValueKind::Integer,
        ParameterValue::Number { .. } => PropertyValueKind::Number,
        ParameterValue::Quantity { .. } => PropertyValueKind::Quantity,
        ParameterValue::Enum { .. } => PropertyValueKind::Enum,
        ParameterValue::Reference { .. } => PropertyValueKind::Reference,
        ParameterValue::Date { .. } => PropertyValueKind::Date,
        ParameterValue::DateTime { .. } => PropertyValueKind::DateTime,
        _ => return None,
    })
}

/// A value kind in the words of a message.
pub(crate) fn kind_name(kind: &PropertyValueKind) -> &'static str {
    match kind {
        PropertyValueKind::String => "a text",
        PropertyValueKind::Boolean => "a truth",
        PropertyValueKind::Integer => "an integer",
        PropertyValueKind::Number => "a number",
        PropertyValueKind::Quantity => "a quantity",
        PropertyValueKind::Enum => "an enumeration value",
        PropertyValueKind::Date => "a date",
        PropertyValueKind::DateTime => "a date-time",
        PropertyValueKind::Reference => "a reference",
        PropertyValueKind::StringList => "a list of texts",
        PropertyValueKind::ReferenceList => "a list of references",
    }
}

/// An operator as packages write it.
fn name(operator: &ComparisonOperator) -> &'static str {
    match operator {
        ComparisonOperator::Equals => "equals",
        ComparisonOperator::NotEquals => "notEquals",
        ComparisonOperator::LessThan => "lessThan",
        ComparisonOperator::LessThanOrEquals => "lessThanOrEquals",
        ComparisonOperator::GreaterThan => "greaterThan",
        ComparisonOperator::GreaterThanOrEquals => "greaterThanOrEquals",
        ComparisonOperator::Matches => "matches",
        ComparisonOperator::Like => "like",
        ComparisonOperator::Contains => "contains",
        ComparisonOperator::OneOf => "oneOf",
        ComparisonOperator::NoneOf => "noneOf",
        ComparisonOperator::Exists => "exists",
        ComparisonOperator::IsEmpty => "isEmpty",
        ComparisonOperator::IsNotEmpty => "isNotEmpty",
    }
}
