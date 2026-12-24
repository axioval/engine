//! Rules reading a part of a text, or the number a text states, run end to
//! end in `axioval:capability.expression` rules.
#![allow(missing_docs)]

mod common;

use axioval_engine::CapabilityRegistry;
use axioval_ir::{NotEvaluatedReason, PropertyValue, Report};
use axioval_rules::register_builtins;
use common::Model;
use common::runtime::{definitions, entity, plan, rule, run, session};
use serde_json::{Value, json};

const EXPRESSION: &str = "axioval:capability.expression";

fn property(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "t.Pset", "property": format!("t.{name}")})
}

fn extract(operand: &Value, pattern: &str) -> Value {
    json!({"kind": "extract", "operand": operand, "pattern": pattern})
}

fn check(requirement: &Value, names: &[&str], model: Model) -> Report {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let package = definitions(&registry, &[EXPRESSION], &["subject"], names, &["Pset"]);
    let rule = rule(
        "r",
        EXPRESSION,
        "error",
        entity("subject"),
        json!({"requirement": {"type": "expression", "value": requirement}}),
        json!({}),
    );
    let plan = plan(&registry, &package, vec![rule]).unwrap();
    run(registry, plan, &session(model), |runtime| runtime).unwrap()
}

/// Objects by name with one text value each.
fn stating(name: &str, values: &[(&str, &str)]) -> Model {
    values
        .iter()
        .fold(Model::default(), |model, (object, value)| {
            model.object(object, "subject").value(
                object,
                "Pset",
                name,
                PropertyValue::String((*value).into()),
            )
        })
}

fn failing(report: &Report) -> Vec<String> {
    let mut subjects: Vec<String> = report.findings().iter().map(common::subject).collect();
    subjects.sort();
    subjects
}

/// The one object left open, and why.
fn open(report: &Report) -> (String, NotEvaluatedReason, String) {
    let [outcome] = &report.not_evaluated[..] else {
        panic!("{:?}", report.not_evaluated);
    };
    (
        outcome.object_id().unwrap().local_id.clone(),
        outcome.reason.clone(),
        outcome.message.clone(),
    )
}

#[test]
fn a_fire_rating_is_compared_by_its_minutes() {
    let minutes = json!({"kind": "toNumber", "operand": extract(
        &property("FireRating"), r"(?:[REIW]+|[FTG]) ?(\d+).*")});
    let requirement = json!({"kind": "compare", "operator": "greaterThanOrEquals",
        "left": minutes, "right": {"kind": "literal", "value": {"type": "integer", "value": 60}}});
    let report = check(
        &requirement,
        &["FireRating"],
        stating(
            "FireRating",
            &[
                ("a", "REI 90"),
                ("b", "F90-A"),
                ("c", "EI30"),
                ("d", "T 30"),
                ("e", "EI 60"),
                // No rating of this form is no value, which a requirement
                // reports as it reports a missing property.
                ("f", "hfh"),
            ],
        ),
    );
    assert_eq!(failing(&report), ["c", "d", "f"]);
    assert!(
        report.not_evaluated.is_empty(),
        "{:?}",
        report.not_evaluated
    );
}

#[test]
fn a_room_number_starts_with_its_storey() {
    let requirement = json!({"kind": "compare", "operator": "equals",
        "left": {"kind": "toNumber", "operand": extract(&property("Number"), r"(-?\d+)\..*")},
        "right": {"kind": "toNumber", "operand": property("Storey")}});
    let mut model = stating(
        "Number",
        &[
            ("a", "03.117"),
            ("b", "02.001"),
            ("c", "-1.05"),
            ("d", "03.004"),
        ],
    );
    for (object, storey) in [("a", "3"), ("b", "3"), ("c", "-1"), ("d", "EG")] {
        model = model.value(
            object,
            "Pset",
            "Storey",
            PropertyValue::String(storey.into()),
        );
    }
    let report = check(&requirement, &["Number", "Storey"], model);
    assert_eq!(failing(&report), ["b"]);
    let (object, reason, why) = open(&report);
    assert_eq!(
        (object.as_str(), reason),
        ("d", NotEvaluatedReason::InvalidEvidence)
    );
    assert!(why.contains("the text `EG` states no number"), "{why}");
}

#[test]
fn a_number_written_as_text_is_compared_as_a_number() {
    let requirement = json!({"kind": "compare", "operator": "greaterThanOrEquals",
        "left": {"kind": "toNumber", "operand": property("Width"), "decimalSeparator": "comma"},
        "right": {"kind": "literal", "value": {"type": "number", "value": 1.2}}});
    let report = check(
        &requirement,
        &["Width"],
        stating(
            "Width",
            &[("a", "1,25"), ("b", "1,2"), ("c", "0,9"), ("d", "1.25")],
        ),
    );
    assert_eq!(failing(&report), ["c"]);
    let (object, _, why) = open(&report);
    assert_eq!(object, "d");
    assert!(why.contains("the text `1.25` states no number"), "{why}");
}
