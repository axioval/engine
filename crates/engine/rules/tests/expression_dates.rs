//! Rules over periods between dates, run end to end in
//! `axioval:capability.expression` rules.
#![allow(missing_docs)]

mod common;

use axioval_engine::CapabilityRegistry;
use axioval_ir::contract::PropertyValueKind;
use axioval_ir::{NotEvaluatedReason, PropertyValue, Report};
use axioval_rules::register_builtins;
use common::Model;
use common::runtime::{definitions, entity, plan, rule, run, session};
use serde_json::{Value, json};

const EXPRESSION: &str = "axioval:capability.expression";

fn property(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "t:Pset", "property": format!("t:{name}")})
}

fn integer(value: i64) -> Value {
    json!({"kind": "literal", "value": {"type": "integer", "value": value}})
}

fn compare(operator: &str, left: &Value, right: &Value) -> Value {
    json!({"kind": "compare", "operator": operator, "left": left, "right": right})
}

fn check(requirement: &Value, names: &[&str], model: Model) -> Result<Report, String> {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let mut package = definitions(&registry, &[EXPRESSION], &["subject"], names, &["Pset"]);
    for name in names {
        let property = package.properties.get_mut(&format!("t:{name}")).unwrap();
        property.value_kind = PropertyValueKind::Date;
    }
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

fn dated(objects: &[(&str, &[(&str, &str)])]) -> Model {
    let mut model = Model::default();
    for (object, dates) in objects {
        model = model.object(object, "subject");
        for (name, date) in *dates {
            model = model.value(
                object,
                "Pset",
                name,
                PropertyValue::Date(date.parse().unwrap()),
            );
        }
    }
    model
}

fn failing(report: &Report) -> Vec<String> {
    let mut subjects: Vec<String> = report.findings().iter().map(common::subject).collect();
    subjects.sort();
    subjects
}

#[test]
fn an_inspection_is_recent_at_the_handover() {
    // At most two years before the date the rule states.
    let handover = json!({"kind": "literal", "value": {"type": "date", "value": "2026-02-28"}});
    let requirement = compare(
        "greaterThanOrEquals",
        &json!({"kind": "addMonths", "operand": property("Inspected"), "months": integer(24)}),
        &handover,
    );
    let report = check(
        &requirement,
        &["Inspected"],
        dated(&[
            ("a", &[("Inspected", "2025-06-01")]),
            // The leap day two years before ends on the last of February.
            ("b", &[("Inspected", "2024-02-29")]),
            ("c", &[("Inspected", "2024-02-28")]),
            ("d", &[("Inspected", "2024-02-27")]),
            // Whether the zoned date ends in time is open.
            ("e", &[("Inspected", "2024-02-28Z")]),
        ]),
    )
    .unwrap();
    assert_eq!(failing(&report), ["d"]);
    let [open] = &report.not_evaluated[..] else {
        panic!("{:?}", report.not_evaluated);
    };
    assert_eq!(open.object_id().unwrap().local_id, "e");
}

#[test]
fn a_warranty_runs_long_enough() {
    let requirement = compare(
        "greaterThanOrEquals",
        &property("End"),
        &json!({"kind": "addMonths", "operand": property("Start"), "months": integer(60)}),
    );
    let names = &["Start", "End"];
    let report = check(
        &requirement,
        names,
        dated(&[
            ("a", &[("Start", "2024-02-29"), ("End", "2029-02-28")]),
            ("b", &[("Start", "2024-03-01"), ("End", "2029-02-28")]),
        ]),
    )
    .unwrap();
    assert_eq!(failing(&report), ["b"]);
    // Counted in days.
    let days = json!({"kind": "daysBetween", "from": property("Start"), "to": property("End")});
    let report = check(
        &compare("greaterThanOrEquals", &days, &integer(1826)),
        names,
        dated(&[
            ("a", &[("Start", "2024-02-29"), ("End", "2029-02-28")]),
            ("b", &[("Start", "2024-02-28"), ("End", "2029-02-27")]),
            ("c", &[("Start", "2024-03-01"), ("End", "2029-02-28")]),
            ("d", &[("Start", "2024-03-01Z"), ("End", "2029-02-28")]),
        ]),
    )
    .unwrap();
    assert_eq!(failing(&report), ["c"]);
    let [open] = &report.not_evaluated[..] else {
        panic!("{:?}", report.not_evaluated);
    };
    assert_eq!(open.object_id().unwrap().local_id, "d");
    assert_eq!(open.reason, NotEvaluatedReason::InvalidEvidence);
    assert!(
        open.message.contains("an unknown time apart"),
        "{}",
        open.message
    );
}

#[test]
fn what_is_no_date_is_refused_when_the_ruleset_compiles() {
    let instant =
        json!({"kind": "literal", "value": {"type": "dateTime", "value": "2026-02-28T00:00:00Z"}});
    let days = |from: &Value, to: &Value| {
        compare(
            "greaterThan",
            &json!({"kind": "daysBetween", "from": from, "to": to}),
            &integer(0),
        )
    };
    for (requirement, words) in [
        (days(&property("Start"), &instant), "a date and a date-time"),
        (
            days(&integer(1), &instant),
            "a date or a date-time is needed",
        ),
        (
            compare(
                "greaterThan",
                &json!({"kind": "addMonths", "operand": property("Start"),
                    "months": {"kind": "literal", "value": {"type": "quantity", "value": 1.0, "unit": "h"}}}),
                &property("Start"),
            ),
            "addMonths.months",
        ),
    ] {
        let refused = check(&requirement, &["Start"], dated(&[])).unwrap_err();
        assert!(refused.contains(words), "{refused}");
    }
}
