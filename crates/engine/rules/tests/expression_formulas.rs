//! Formulas of standards written as expressions, run end to end in
//! `axioval:capability.expression` rules: powers and logarithms.
#![allow(missing_docs)]

mod common;

use axioval_engine::CapabilityRegistry;
use axioval_ir::contract::PropertyValueKind;
use axioval_ir::{NotEvaluatedReason, PropertyValue, QuantityDimension, Report};
use axioval_rules::register_builtins;
use common::Model;
use common::runtime::{definition, definitions, entity, plan, rule, run, session};
use serde_json::{Value, json};

const EXPRESSION: &str = "axioval:capability.expression";

fn property(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "t:Pset", "property": format!("t:{name}")})
}

fn number(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "number", "value": value}})
}

fn binary(kind: &str, left: &Value, right: &Value) -> Value {
    json!({"kind": kind, "left": left, "right": right})
}

fn compare(operator: &str, left: &Value, right: &Value) -> Value {
    json!({"kind": "compare", "operator": operator, "left": left, "right": right})
}

/// `requirement` of every `subject`, the properties `kinds` typed.
fn check(
    requirement: &Value,
    kinds: &[(&str, PropertyValueKind, Option<&str>)],
    model: Model,
) -> Result<Report, String> {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let names: Vec<&str> = kinds.iter().map(|(name, ..)| *name).collect();
    let mut package = definitions(
        &registry,
        &[EXPRESSION],
        &["subject", "part"],
        &names,
        &["Pset"],
    );
    for (name, kind, dimension) in kinds {
        let property = package.properties.get_mut(&format!("t:{name}")).unwrap();
        property.value_kind = kind.clone();
        property.unit_dimension = dimension.map(str::to_owned);
    }
    assert!(package.definitions.contains_key(&definition(EXPRESSION)));
    let rule = rule(
        "r",
        EXPRESSION,
        "error",
        entity("subject"),
        json!({"requirement": {"type": "expression", "value": requirement}}),
        json!({}),
    );
    let plan = plan(&registry, &package, vec![rule]).map_err(|error| error.to_string())?;
    Ok(run(registry, plan, &session(model), |runtime| runtime).unwrap())
}

fn failing(report: &Report) -> Vec<String> {
    let mut subjects: Vec<String> = report.findings().iter().map(common::subject).collect();
    subjects.sort();
    subjects
}

fn open(report: &Report) -> Vec<(String, NotEvaluatedReason, String)> {
    let mut open: Vec<_> = report
        .not_evaluated
        .iter()
        .map(|outcome| {
            (
                outcome.object_id().unwrap().local_id.clone(),
                outcome.reason.clone(),
                outcome.message.clone(),
            )
        })
        .collect();
    open.sort_by(|a, b| a.0.cmp(&b.0));
    open
}

/// `10^(value/10)`.
fn from_level(value: &Value) -> Value {
    json!({"kind": "power", "base": number(10.0), "exponent": binary("divide", value, &number(10.0))})
}

fn sum_over_parts(value: &Value) -> Value {
    json!({"kind": "aggregate", "function": "sum",
        "over": {"kind": "selector", "selector": entity("part")}, "value": value})
}

fn parts(parts: &[(f64, f64)]) -> Model {
    let mut model = Model::default().object("facade", "subject");
    for (index, (area, level)) in parts.iter().enumerate() {
        let part = format!("part-{index}");
        model = model
            .object(&part, "part")
            .value(
                &part,
                "Pset",
                "Area",
                PropertyValue::Quantity {
                    value: *area,
                    dimension: QuantityDimension::Area,
                },
            )
            .value(&part, "Pset", "Level", PropertyValue::Decimal(*level));
    }
    model
}

const PART: &[(&str, PropertyValueKind, Option<&str>)] = &[
    ("Area", PropertyValueKind::Quantity, Some("area")),
    ("Level", PropertyValueKind::Number, None),
];

#[test]
fn the_sound_reduction_of_a_composed_facade_is_computed() {
    // R = −10·lg(1/S · Σ Sᵢ·10^(−Rᵢ/10)) of 10 m² with 50 dB, 2 m² with
    // 32 dB and 1.5 m² with 37 dB: 39.0991079085626….
    let model = || parts(&[(10.0, 50.0), (2.0, 32.0), (1.5, 37.0)]);
    let negated = json!({"kind": "negate", "operand": property("Level")});
    let passed = sum_over_parts(&binary(
        "multiply",
        &property("Area"),
        &from_level(&negated),
    ));
    let share = binary("divide", &passed, &sum_over_parts(&property("Area")));
    let reduction = binary(
        "multiply",
        &number(-10.0),
        &json!({"kind": "log10", "operand": share}),
    );
    let at_least = |limit: f64| {
        let report = check(
            &compare("greaterThanOrEquals", &reduction, &number(limit)),
            PART,
            model(),
        )
        .unwrap();
        assert!(open(&report).is_empty(), "{:?}", open(&report));
        failing(&report)
    };
    assert!(at_least(39.099_107_908_56).is_empty());
    assert_eq!(at_least(39.099_107_908_57), ["facade"]);
}

#[test]
fn sound_levels_are_summed() {
    // L = 10·lg Σ 10^(Lᵢ/10) of 60, 63 and 55.5 dB: 65.2505462122965….
    let model = || parts(&[(1.0, 60.0), (1.0, 63.0), (1.0, 55.5)]);
    let level = binary(
        "multiply",
        &number(10.0),
        &json!({"kind": "log10", "operand": sum_over_parts(&from_level(&property("Level")))}),
    );
    let at_most = |limit: f64| {
        let report = check(
            &compare("lessThanOrEquals", &level, &number(limit)),
            PART,
            model(),
        )
        .unwrap();
        assert!(open(&report).is_empty(), "{:?}", open(&report));
        failing(&report)
    };
    assert!(at_most(65.250_546_212_30).is_empty());
    assert_eq!(at_most(65.250_546_212_29), ["facade"]);
    // A sum over no part is no level: zero has no logarithm.
    let empty = Model::default().object("facade", "subject");
    let report = check(
        &compare("lessThanOrEquals", &level, &number(70.0)),
        PART,
        empty,
    )
    .unwrap();
    let open = open(&report);
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(open[0].1, NotEvaluatedReason::InvalidEvidence);
    assert!(
        open[0]
            .2
            .contains("the operand of a logarithm may be zero or below"),
        "{open:?}"
    );
    // A level in `dB` is no plain number, so the compiler refuses it.
    let decibels =
        json!({"kind": "literal", "value": {"type": "quantity", "value": 60.0, "unit": "dB"}});
    let refused = check(
        &compare(
            "lessThanOrEquals",
            &json!({"kind": "power", "base": number(10.0), "exponent": decibels}),
            &number(1.0),
        ),
        PART,
        parts(&[]),
    )
    .unwrap_err();
    assert!(
        refused.contains("requirement.compare.left.power.exponent")
            && refused.contains("a number is needed"),
        "{refused}"
    );
}

#[test]
fn a_pipe_flows_as_manning_and_strickler_state() {
    // v = k·R^(2/3)·I^(1/2) with k = 80, R = 0.12 and I = 0.005:
    // 1.37624520819721…. The unit of k is m^(1/3)/s, which no unit states,
    // so the formula takes the metres' numbers.
    let kinds = &[
        ("Radius", PropertyValueKind::Number, None),
        ("Slope", PropertyValueKind::Number, None),
    ];
    let two_thirds = binary("divide", &number(2.0), &number(3.0));
    let flow = binary(
        "multiply",
        &binary(
            "multiply",
            &number(80.0),
            &json!({"kind": "power", "base": property("Radius"), "exponent": two_thirds}),
        ),
        &json!({"kind": "power", "base": property("Slope"), "exponent": number(0.5)}),
    );
    let model = || {
        Model::default()
            .object("pipe", "subject")
            .value("pipe", "Pset", "Radius", PropertyValue::Decimal(0.12))
            .value("pipe", "Pset", "Slope", PropertyValue::Decimal(0.005))
            .object("rising", "subject")
            .value("rising", "Pset", "Radius", PropertyValue::Decimal(0.12))
            .value("rising", "Pset", "Slope", PropertyValue::Decimal(-0.005))
    };
    for (limit, fails) in [(1.376_245_208_197, false), (1.376_245_208_198, true)] {
        let report = check(
            &compare("greaterThanOrEquals", &flow, &number(limit)),
            kinds,
            model(),
        )
        .unwrap();
        assert_eq!(!failing(&report).is_empty(), fails, "{limit}");
        let open = open(&report);
        assert_eq!(open.len(), 1, "{open:?}");
        assert_eq!(open[0].0, "rising");
        assert!(
            open[0].2.contains("a base that may be negative"),
            "{open:?}"
        );
    }
}
