//! `axioval:capability.property-value`: lexical constraints cast to the value.
#![allow(missing_docs)]

mod common;

use std::{collections::BTreeMap, sync::Arc};

use axioval_engine::{
    CapabilityEvaluation, CapabilityRegistry, CompiledRule, CompletePropertyAbsenceEvidence,
    PropertyRequest, PropertyResolution, PropertyResolutionError, PropertyResolutionService,
    PropertyResolutionServiceHandle, ResolvedProperty, RuleCapability, RuleContext,
    ServiceRegistry, SourceSnapshot,
};
use axioval_ir::contract::{ParameterValue, Selector, Severity};
use axioval_ir::{
    Evidence, NotEvaluatedReason, Object, ObjectId, Project, Property, PropertyValue,
    QuantityDimension, RuleId, SourceId,
};
use axioval_rules::{PropertyValueConstraint, register_builtins};

/// `property-value` runs as a template, held on every fixture to the
/// implementation it replaced.
const PROPERTY_VALUE: common::Held = common::Held(
    &PropertyValueConstraint,
    &axioval_rules::reference::PropertyValueConstraint,
);

fn source() -> SourceId {
    SourceId::new("cad", "native-model").unwrap()
}

fn object() -> Object {
    Object::new(ObjectId::new(source(), "wall-1").unwrap(), "wall")
}

/// One property `P.Code`, or none; resolution is exact either way.
struct OneProperty(Option<Property>, Vec<SourceSnapshot>);
impl PropertyResolutionService for OneProperty {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.1
    }
    fn resolve(
        &self,
        request: &PropertyRequest,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        match &self.0 {
            Some(property) => Ok(PropertyResolution::Present(ResolvedProperty::try_new(
                request.clone(),
                property.clone(),
            )?)),
            None => Ok(PropertyResolution::Absent(
                CompletePropertyAbsenceEvidence::try_new(
                    request.clone(),
                    Evidence::exact(source(), "complete native property table"),
                )
                .unwrap(),
            )),
        }
    }
}

enum Outcome {
    Meets,
    Fails(String),
    NotEvaluated(NotEvaluatedReason),
}

fn check(
    value: Option<PropertyValue>,
    data_type: Option<&str>,
    parameters: &[(&str, ParameterValue)],
) -> Outcome {
    let property = value.map(|value| {
        let property = Property::new("P", "Code", value)
            .unwrap()
            .with_evidence(Evidence::exact(source(), "native P.Code"));
        match data_type {
            Some(data_type) => property.with_data_type(data_type).unwrap(),
            None => property,
        }
    });
    check_property(property, parameters)
}

fn check_property(property: Option<Property>, parameters: &[(&str, ParameterValue)]) -> Outcome {
    outcome(&evaluation(property, parameters))
}

/// `property-value`'s evaluation of one wall holding `property` (or
/// none), named `P.Code` by the rule, held to its reference.
fn evaluation(
    property: Option<Property>,
    parameters: &[(&str, ParameterValue)],
) -> CapabilityEvaluation {
    let project = Project::new(vec![object()]).unwrap();
    let mut services = ServiceRegistry::new();
    services
        .register(PropertyResolutionServiceHandle::new(Arc::new(OneProperty(
            property,
            vec![],
        ))))
        .unwrap();
    let mut all = BTreeMap::from([(
        "property".to_owned(),
        ParameterValue::PropertyReference {
            property_set: Some("P".into()),
            property: "Code".into(),
        },
    )]);
    for (name, value) in parameters {
        all.insert((*name).to_owned(), value.clone());
    }
    let rule = CompiledRule {
        id: RuleId::new("value").unwrap(),
        capability: "axioval:capability.property-value".into(),
        severity: Severity::Error,
        selector: Selector::All,
        parameters: all,
    };
    PROPERTY_VALUE.evaluate(
        &RuleContext {
            project: &project,
            services: &services,
        },
        &rule,
    )
}

fn outcome(evaluation: &CapabilityEvaluation) -> Outcome {
    match (evaluation.findings(), evaluation.not_evaluated_outcomes()) {
        ([], []) => Outcome::Meets,
        ([finding], []) => {
            assert!(!finding.evidence.is_empty(), "{}", finding.message);
            Outcome::Fails(finding.message.clone())
        }
        ([], [outcome]) => Outcome::NotEvaluated(outcome.reason().clone()),
        (findings, outcomes) => panic!("{findings:?} {outcomes:?}"),
    }
}

fn values(literals: &[&str]) -> (&'static str, ParameterValue) {
    (
        "values",
        ParameterValue::StringList {
            value: literals
                .iter()
                .map(|literal| (*literal).to_owned())
                .collect(),
        },
    )
}

fn text(name: &'static str, value: &str) -> (&'static str, ParameterValue) {
    (
        name,
        ParameterValue::String {
            value: value.into(),
        },
    )
}

fn optional() -> (&'static str, ParameterValue) {
    ("optional", ParameterValue::Boolean { value: true })
}

#[allow(clippy::unnecessary_wraps)] // feeds the `Option` argument of `check`
fn string(value: &str) -> Option<PropertyValue> {
    Some(PropertyValue::String(value.into()))
}

fn meets(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Meets)
}

fn fails(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::Fails(_))
}

fn invalid(outcome: &Outcome) -> bool {
    matches!(
        outcome,
        Outcome::NotEvaluated(NotEvaluatedReason::InvalidDeclaration)
    )
}

#[test]
fn text_compares_exactly_and_case_sensitively() {
    assert!(meets(&check(string("Bar"), None, &[values(&["Bar"])])));
    assert!(fails(&check(string("bar"), None, &[values(&["Bar"])])));
    assert!(meets(&check(string("1"), None, &[values(&["1"])])));
    assert!(meets(&check(string("B"), None, &[values(&["A", "B"])])));
}

#[test]
fn patterns_and_lengths_apply_to_text() {
    let pattern = (
        "patterns",
        ParameterValue::StringList {
            value: vec!["EI [0-9]+".into()],
        },
    );
    assert!(meets(&check(
        string("EI 90"),
        None,
        std::slice::from_ref(&pattern)
    )));
    assert!(fails(&check(string("REI 90"), None, &[pattern])));
    let length = ("max_length", ParameterValue::Integer { value: 3 });
    assert!(meets(&check(
        string("äöü"),
        None,
        std::slice::from_ref(&length)
    )));
    assert!(fails(&check(string("abcd"), None, &[length])));
    let broken = (
        "patterns",
        ParameterValue::StringList {
            value: vec!["[a-z-[aeiou]]".into()],
        },
    );
    assert!(invalid(&check(string("b"), None, &[broken])));
    assert!(invalid(&check(
        string("b"),
        None,
        &[text("min_inclusive", "1")]
    )));
}

/// A number out of its bounds states them as data; a value that fails
/// anything else compares nothing (#680).
#[test]
fn a_number_out_of_bounds_states_what_it_was_held_to() {
    let property = |value| {
        let evidence = Evidence::exact(source(), "native P.Code");
        Some(
            Property::new("P", "Code", value)
                .unwrap()
                .with_evidence(evidence),
        )
    };
    let of = |value, parameters: &[(&str, ParameterValue)]| {
        let evaluation = evaluation(property(value), parameters);
        serde_json::to_value(&evaluation.findings()[0].comparison).unwrap()
    };
    let compared = of(
        PropertyValue::Integer(42),
        &[text("min_inclusive", "1"), text("max_exclusive", "42")],
    );
    assert_eq!(
        compared,
        serde_json::json!({
            "compared": {"kind": "property", "propertySet": "P", "property": "Code"},
            "value": {"lower": 42.0, "upper": 42.0},
            "atLeast": {"amount": {"lower": 1.0, "upper": 1.0}, "parameter": "min_inclusive"},
            "atMost": {"amount": {"lower": 42.0, "upper": 42.0}, "exclusive": true,
                       "parameter": "max_exclusive"},
        })
    );
    assert!(of(PropertyValue::Integer(42), &[values(&["41"])]).is_null());
}

#[test]
fn booleans_take_true_false_one_and_zero() {
    let value = Some(PropertyValue::Boolean(false));
    assert!(meets(&check(value.clone(), None, &[values(&["false"])])));
    assert!(meets(&check(value.clone(), None, &[values(&["0"])])));
    assert!(fails(&check(value.clone(), None, &[values(&["true"])])));
    assert!(invalid(&check(value, None, &[values(&["FALSE"])])));
}

#[test]
fn integers_take_integer_literals_and_numeric_bounds() {
    let value = Some(PropertyValue::Integer(42));
    assert!(meets(&check(value.clone(), None, &[values(&["42"])])));
    assert!(meets(&check(value.clone(), None, &[values(&["+42"])])));
    assert!(invalid(&check(value.clone(), None, &[values(&["42.3"])])));
    assert!(meets(&check(
        value.clone(),
        None,
        &[text("min_inclusive", "42")]
    )));
    assert!(fails(&check(
        value.clone(),
        None,
        &[text("max_exclusive", "42")]
    )));
    assert!(meets(&check(
        value.clone(),
        None,
        &[text("max_exclusive", "4.25e1")]
    )));
    assert!(invalid(&check(
        value,
        None,
        &[text("min_inclusive", "4,2")]
    )));
}

#[test]
fn decimals_equal_within_tolerance_and_bound_exactly() {
    let value = Some(PropertyValue::Decimal(42.0));
    assert!(meets(&check(value.clone(), None, &[values(&["42"])])));
    assert!(meets(&check(value.clone(), None, &[values(&["42.00001"])])));
    assert!(fails(&check(value.clone(), None, &[values(&["42.001"])])));
    assert!(meets(&check(
        Some(PropertyValue::Decimal(1234.5)),
        None,
        &[values(&["1.2345E3"])]
    )));
    // Ranges take no tolerance.
    let one = |value: f64, bound: (&'static str, ParameterValue)| {
        check(Some(PropertyValue::Decimal(value)), None, &[bound])
    };
    assert!(fails(&one(0.999_999_99, text("min_inclusive", "1.0"))));
    assert!(meets(&one(1.0, text("min_inclusive", "1.0"))));
    assert!(fails(&one(1.0, text("min_exclusive", "1.0"))));
    assert!(meets(&one(1.000_000_01, text("min_exclusive", "1.0"))));
    assert!(invalid(&check(value, None, &[values(&["42,3"])])));
}

#[test]
fn digits_bound_numbers_and_refuse_text() {
    let total = |digits| ("total_digits", ParameterValue::Integer { value: digits });
    let fraction = |digits| ("fraction_digits", ParameterValue::Integer { value: digits });
    let integer = |value| Some(PropertyValue::Integer(value));
    let decimal = |value| Some(PropertyValue::Decimal(value));
    assert!(meets(&check(integer(-999), None, &[total(3)])));
    assert!(fails(&check(integer(1000), None, &[total(3)])));
    assert!(meets(&check(integer(120), None, &[fraction(0)])));
    assert!(meets(&check(decimal(12.5), None, &[total(3), fraction(1)])));
    assert!(fails(&check(decimal(12.25), None, &[fraction(1)])));
    assert!(fails(&check(decimal(12.25), None, &[total(3)])));
    // 0.1 is not a binary double; its shortest decimal has one digit.
    assert!(meets(&check(decimal(0.1), None, &[total(1), fraction(1)])));
    assert!(invalid(&check(string("12"), None, &[total(3)])));
    assert!(invalid(&check(integer(1), None, &[total(0)])));
    assert!(invalid(&check(integer(1), None, &[fraction(-1)])));
}

#[test]
fn quantities_need_units_and_are_not_evaluated() {
    let quantity = Some(PropertyValue::Quantity {
        value: 2.5,
        dimension: QuantityDimension::Length,
    });
    assert!(matches!(
        check(quantity, None, &[values(&["2.5"])]),
        Outcome::NotEvaluated(NotEvaluatedReason::IncompleteEvidence)
    ));
}

#[test]
fn required_values_treat_absence_null_and_blank_as_missing() {
    for value in [None, Some(PropertyValue::Null), string(" ")] {
        let Outcome::Fails(message) = check(value, None, &[values(&["x"])]) else {
            panic!("must fail")
        };
        assert_eq!(message, "missing required property P.Code");
    }
}

#[test]
fn optional_values_pass_when_absent_or_null_and_check_what_is_there() {
    assert!(meets(&check(None, None, &[values(&["x"]), optional()])));
    assert!(meets(&check(
        Some(PropertyValue::Null),
        None,
        &[values(&["x"]), optional()]
    )));
    // An empty string is present, and not "x".
    assert!(fails(&check(
        string(""),
        None,
        &[values(&["x"]), optional()]
    )));
    assert!(meets(&check(
        string("x"),
        None,
        &[values(&["x"]), optional()]
    )));
    // A type alone is a constraint.
    assert!(meets(&check(
        None,
        None,
        &[text("data_type", "IFCLABEL"), optional()]
    )));
    assert!(fails(&check(
        string("x"),
        Some("IFCTEXT"),
        &[text("data_type", "IFCLABEL"), optional()]
    )));
}

#[test]
fn the_declared_type_is_checked_before_the_value() {
    let label = [text("data_type", "IFCLABEL"), values(&["x"])];
    assert!(meets(&check(string("x"), Some("IFCLABEL"), &label)));
    let Outcome::Fails(message) = check(string("x"), Some("IFCTEXT"), &label) else {
        panic!("must fail")
    };
    assert_eq!(message, "property P.Code is IFCTEXT, not IFCLABEL");
    assert!(matches!(
        check(string("x"), None, &label),
        Outcome::NotEvaluated(NotEvaluatedReason::IncompleteEvidence)
    ));
}

#[test]
fn a_rule_without_constraints_is_an_invalid_declaration() {
    assert!(invalid(&check(string("x"), None, &[])));
    assert!(invalid(&check(string("x"), None, &[optional()])));
    assert!(invalid(&check(
        string("x"),
        None,
        &[("length", ParameterValue::Integer { value: -1 })]
    )));
}

#[test]
fn the_capability_is_registered() {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    assert!(registry.get("axioval:capability.property-value").is_some());
}

fn metres(value: f64) -> PropertyValue {
    PropertyValue::Quantity {
        value,
        dimension: QuantityDimension::Length,
    }
}

fn si() -> (&'static str, ParameterValue) {
    ("si_units", ParameterValue::Boolean { value: true })
}

fn quantifier(value: &str) -> (&'static str, ParameterValue) {
    text("quantifier", value)
}

#[allow(clippy::unnecessary_wraps)] // feeds the `Option` argument of `check`
fn bounded(
    lower: Option<f64>,
    upper: Option<f64>,
    set_point: Option<f64>,
) -> Option<PropertyValue> {
    let part = |value: Option<f64>| value.map(|value| Box::new(metres(value)));
    Some(PropertyValue::Bounded {
        lower: part(lower),
        upper: part(upper),
        set_point: part(set_point),
    })
}

#[test]
fn quantities_compare_in_si_when_declared() {
    let length = Some(metres(2.5));
    assert!(meets(&check(
        length.clone(),
        None,
        &[values(&["2.5"]), si()]
    )));
    assert!(fails(&check(
        length.clone(),
        None,
        &[values(&["2500"]), si()]
    )));
    assert!(meets(&check(
        length.clone(),
        None,
        &[text("max_inclusive", "3"), si()]
    )));
    assert!(fails(&check(
        length,
        None,
        &[text("min_exclusive", "2.5"), si()]
    )));
}

#[test]
fn a_list_needs_a_quantifier_and_is_judged_value_by_value() {
    let list = Some(PropertyValue::List(vec![
        PropertyValue::String("X".into()),
        PropertyValue::String("Y".into()),
    ]));
    assert!(matches!(
        check(list.clone(), None, &[values(&["Y"])]),
        Outcome::NotEvaluated(NotEvaluatedReason::InvalidEvidence)
    ));
    assert!(meets(&check(
        list.clone(),
        None,
        &[values(&["Y"]), quantifier("any")]
    )));
    assert!(fails(&check(
        list.clone(),
        None,
        &[values(&["Z"]), quantifier("any")]
    )));
    assert!(fails(&check(
        list.clone(),
        None,
        &[values(&["Y"]), quantifier("all")]
    )));
    assert!(meets(&check(
        list.clone(),
        None,
        &[values(&["X", "Y"]), quantifier("all")]
    )));
    // A scalar under a quantifier is judged as itself.
    assert!(meets(&check(
        string("Y"),
        None,
        &[values(&["Y"]), quantifier("all")]
    )));
    // An empty list states nothing.
    assert!(fails(&check(
        Some(PropertyValue::List(Vec::new())),
        None,
        &[values(&["Y"]), quantifier("any")]
    )));
    assert!(invalid(&check(
        list,
        None,
        &[values(&["Y"]), quantifier("some")]
    )));
}

#[test]
fn a_bounded_value_is_judged_by_its_stated_values_and_its_open_ends() {
    let range = bounded(Some(1.0), Some(5.0), Some(3.0));
    for value in ["1", "3", "5"] {
        assert!(meets(&check(
            range.clone(),
            None,
            &[values(&[value]), quantifier("any"), si()]
        )));
    }
    assert!(fails(&check(
        range.clone(),
        None,
        &[values(&["2"]), quantifier("any"), si()]
    )));
    let within = [
        text("min_exclusive", "0.5"),
        text("max_inclusive", "5"),
        quantifier("all"),
        si(),
    ];
    assert!(meets(&check(range, None, &within)));
    assert!(fails(&check(
        bounded(Some(1.0), Some(6.0), None),
        None,
        &within
    )));
    // An open end has values beyond every bound on its side.
    assert!(fails(&check(bounded(None, Some(4.0), None), None, &within)));
    assert!(fails(&check(bounded(Some(3.0), None, None), None, &within)));
    // Without a bound on that side, the open end does not matter.
    assert!(meets(&check(
        bounded(Some(3.0), None, None),
        None,
        &[text("min_inclusive", "2"), quantifier("all"), si()]
    )));
}

#[test]
fn a_table_is_judged_by_its_defining_and_defined_values() {
    let table = Some(PropertyValue::Table(vec![axioval_ir::PropertyTableRow {
        defining: PropertyValue::String("X".into()),
        defined: metres(1.0),
    }]));
    assert!(meets(&check(
        table.clone(),
        None,
        &[values(&["X"]), quantifier("any")]
    )));
    // A value that cannot be judged leaves `any` open when nothing meets.
    assert!(matches!(
        check(table.clone(), None, &[values(&["Y"]), quantifier("any")]),
        Outcome::NotEvaluated(_)
    ));
    let texts = Some(PropertyValue::Table(vec![axioval_ir::PropertyTableRow {
        defining: PropertyValue::String("X".into()),
        defined: PropertyValue::String("Z".into()),
    }]));
    assert!(fails(&check(
        texts,
        None,
        &[values(&["Y"]), quantifier("any")]
    )));
    assert!(matches!(
        check(
            table.clone(),
            None,
            &[text("min_inclusive", "0"), quantifier("any")]
        ),
        Outcome::NotEvaluated(_)
    ));
    // A table whose columns declare different types reports none.
    assert!(matches!(
        check(
            table,
            None,
            &[
                text("data_type", "IFCLABEL"),
                values(&["X"]),
                quantifier("any")
            ]
        ),
        Outcome::NotEvaluated(NotEvaluatedReason::IncompleteEvidence)
    ));
}

#[test]
fn a_table_with_column_types_is_judged_by_the_cells_of_the_declared_type() {
    let table = Property::new(
        "P",
        "Code",
        PropertyValue::Table(vec![axioval_ir::PropertyTableRow {
            defining: PropertyValue::String("X".into()),
            defined: metres(1.0),
        }]),
    )
    .unwrap()
    .with_column_types("IFCLABEL", "IFCLENGTHMEASURE")
    .unwrap()
    .with_evidence(Evidence::exact(source(), "native P.Code"));
    let typed = |data_type: &str, literal: &str| {
        check_property(
            Some(table.clone()),
            &[
                text("data_type", data_type),
                values(&[literal]),
                quantifier("any"),
                si(),
            ],
        )
    };
    assert!(meets(&typed("IFCLABEL", "X")));
    assert!(meets(&typed("IfcLengthMeasure", "1")));
    assert!(fails(&typed("IFCLABEL", "Y")));
    // Only the defined length is compared: a label is no length.
    assert!(fails(&typed("IFCLENGTHMEASURE", "2")));
    // No column declares the type.
    assert!(matches!(
        typed("IFCREAL", "1"),
        Outcome::Fails(message) if message.contains("no column of type IFCREAL")
    ));
}

/// Every refusal keeps its words: the property's after `property-value: `,
/// a constraint's after `property-value parameters are invalid: `.
#[test]
fn every_refusal_keeps_its_wording() {
    let refusal = |parameters: &[(&str, ParameterValue)]| {
        evaluation(None, parameters)
            .not_evaluated_outcomes()
            .iter()
            .map(|outcome| outcome.message().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        refusal(&[text("property_pattern", "Code"), values(&["x"])]),
        ["property-value: declare `property` or `property_pattern`, not both"]
    );
    assert_eq!(
        refusal(&[]),
        ["property-value parameters are invalid: no data type and no value constraint"]
    );
    assert_eq!(
        refusal(&[values(&["x"]), quantifier("some")]),
        ["property-value parameters are invalid: quantifier `some` is not `any` or `all`"]
    );
    assert_eq!(
        refusal(&[text("data_type", " ")]),
        ["property-value parameters are invalid: data_type is blank"]
    );
}

/// Generated values of every kind (text, booleans, integers, decimals,
/// dates, quantities, measured intervals, `null`, complex values, lists,
/// ranges and tables), stated with and without a declared type or not at
/// all, judged against generated facets. The template is held to the
/// implementation it replaced on each.
mod generated {
    use super::*;
    use axioval_ir::{Date, DateTime};
    use proptest::prelude::*;

    fn value(kind: u8) -> Option<PropertyValue> {
        Some(match kind {
            0 => PropertyValue::String("F30".into()),
            1 => PropertyValue::String("  ".into()),
            2 => PropertyValue::Boolean(true),
            3 => PropertyValue::Integer(42),
            4 => PropertyValue::Decimal(42.000_000_5),
            5 => PropertyValue::Decimal(0.25),
            6 => metres(2.5),
            7 => PropertyValue::Measured {
                lower: 2.4,
                upper: 2.6,
                dimension: Some(QuantityDimension::Length),
            },
            8 => PropertyValue::Date("2026-09-27".parse::<Date>().unwrap()),
            9 => PropertyValue::DateTime("2026-09-27T10:00:00+02:00".parse::<DateTime>().unwrap()),
            10 => PropertyValue::Null,
            11 => PropertyValue::Complex,
            12 => PropertyValue::List(vec![
                PropertyValue::String("F30".into()),
                PropertyValue::String("F90".into()),
            ]),
            13 => bounded(Some(1.0), None, None)?,
            _ => return None,
        })
    }

    fn facet(kind: u8) -> Vec<(&'static str, ParameterValue)> {
        match kind {
            0 => vec![values(&["F30", "42", "true", "0.25", "2026-09-27"])],
            1 => vec![text("min_inclusive", "1"), text("max_exclusive", "50")],
            // Compiled rules hold parameters of their declared kinds only.
            2 => vec![(
                "patterns",
                ParameterValue::StringList {
                    value: vec!["F\\d+".into()],
                },
            )],
            3 => vec![("min_length", ParameterValue::Integer { value: 2 })],
            4 => vec![("total_digits", ParameterValue::Integer { value: 2 })],
            5 => vec![text("data_type", "IFCLABEL")],
            6 => vec![
                text("min_inclusive", "2026-01-01"),
                text("precision", "day"),
            ],
            7 => vec![values(&["x"]), text("quantifier", "nonsense")],
            _ => vec![
                values(&["F30"]),
                ("length", ParameterValue::Integer { value: 3 }),
            ],
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        #[test]
        fn generated_values_hold_parity(
            kind in 0u8..15,
            typed in proptest::option::of(0u8..2),
            facets in proptest::collection::vec(0u8..9, 1..3),
            optional_ in any::<bool>(),
            si_ in any::<bool>(),
            quantifier_ in proptest::option::of(any::<bool>()),
        ) {
            let property = value(kind).map(|value| {
                let property = Property::new("P", "Code", value)
                    .unwrap()
                    .with_evidence(Evidence::exact(source(), "native P.Code"));
                match typed {
                    Some(0) => property.with_data_type("IFCLABEL").unwrap(),
                    Some(_) => property.with_data_type("IFCREAL").unwrap(),
                    None => property,
                }
            });
            let mut parameters: Vec<(&str, ParameterValue)> =
                facets.iter().flat_map(|kind| facet(*kind)).collect();
            if optional_ {
                parameters.push(optional());
            }
            if si_ {
                parameters.push(si());
            }
            if let Some(all) = quantifier_ {
                parameters.push(quantifier(if all { "all" } else { "any" }));
            }
            evaluation(property, &parameters);
        }
    }
}
