//! The storey order measures (`levels_above`, `levels_below`, `storey_end`)
//! read the storeys' `Elevation` attribute through the concept the definition
//! package binds to that external name, whatever its id (#511).
#![allow(missing_docs)]

mod common;

use axioval_engine::{CapabilityRegistry, EvidenceSession};
use axioval_ir::contract::ExternalName;
use axioval_ir::{
    ATTRIBUTE_SET, DefinitionPackage, NotEvaluatedReason, PropertyValue, QuantityDimension, Report,
};
use axioval_rules::register_builtins;
use common::runtime::{TYPE_SYSTEM, definitions, entity, plan, rule, run, session};
use common::{Model, subject};
use serde_json::{Value, json};

const EXISTS: &str = "axioval:capability.property-exists";

/// A storey's elevation, a length.
fn elevation(value: f64) -> PropertyValue {
    PropertyValue::Quantity {
        value,
        dimension: QuantityDimension::Length,
    }
}

/// Storeys at 0 and 3 m with a wall on each.
fn building() -> Model {
    let mut model = Model::default();
    for (storey, wall, height) in [("s0", "w0", 0.0), ("s1", "w1", 3.0)] {
        model = model
            .object(storey, "storey")
            .value(storey, ATTRIBUTE_SET, "Elevation", elevation(height))
            .object(wall, "wall")
            .edge("contains", storey, wall);
    }
    model
}

/// The test definitions with the property concepts `elevations` added: each
/// `(id, external name)` is a length property of the test type system.
fn declaring(registry: &CapabilityRegistry, elevations: &[(&str, &str)]) -> DefinitionPackage {
    let package = definitions(registry, &[EXISTS], &["wall", "storey"], &["Label"], &[]);
    let mut package = serde_json::to_value(package).unwrap();
    for (id, name) in elevations {
        package["properties"][id] = json!({
            "id": id,
            "name": { "default": id, "translations": {} },
            "valueKind": "quantity",
            "unitDimension": "length",
            "externalNames": [{ "typeSystem": TYPE_SYSTEM, "name": name }],
        });
    }
    serde_json::from_value(package).unwrap()
}

/// Walls with no `Label` on the top storey (`levels_above` 0) are findings.
fn on_top() -> Value {
    rule(
        "top",
        EXISTS,
        "error",
        json!({ "kind": "allOf", "operands": [
            entity("wall"),
            { "kind": "property", "propertySet": "axioval:measured",
              "property": "levels_above;levels=storey;path=contains:backward",
              "operator": "equals", "value": { "type": "number", "value": 0.0 } },
        ] }),
        json!({ "property": { "type": "propertyReference", "property": "t.Label" } }),
        json!({}),
    )
}

fn check(definitions: &DefinitionPackage, session: &EvidenceSession) -> Report {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let plan = plan(&registry, definitions, vec![on_top()]).unwrap();
    run(registry, plan, session, |runtime| runtime).unwrap()
}

fn declared(elevations: &[(&str, &str)]) -> Report {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    check(&declaring(&registry, elevations), &session(building()))
}

fn findings(report: &Report) -> Vec<String> {
    report.findings().iter().map(subject).collect()
}

#[test]
fn a_prefixed_id_with_the_external_name_orders_the_storeys() {
    let report = declared(&[("t.attr.Elevation", "Elevation")]);
    assert!(
        report.not_evaluated().is_empty(),
        "{:?}",
        report.not_evaluated()
    );
    assert_eq!(findings(&report), ["w1"], "only the top storey's wall");
}

#[test]
fn a_literal_id_keeps_working() {
    let report = declared(&[("Elevation", "Elevation")]);
    assert!(
        report.not_evaluated().is_empty(),
        "{:?}",
        report.not_evaluated()
    );
    assert_eq!(findings(&report), ["w1"]);
}

#[test]
fn a_literal_id_wins_over_another_concept_with_the_name() {
    let report = declared(&[
        ("Elevation", "Elevation"),
        ("t.attr.Elevation", "Elevation"),
    ]);
    assert!(
        report.not_evaluated().is_empty(),
        "{:?}",
        report.not_evaluated()
    );
    assert_eq!(findings(&report), ["w1"]);
}

#[test]
fn no_concept_with_the_name_is_refused_naming_the_requirement() {
    let report = declared(&[("t.attr.Height", "Height")]);
    assert!(report.findings().is_empty());
    let open = report.not_evaluated();
    assert!(!open.is_empty());
    for outcome in open {
        assert_eq!(outcome.reason, NotEvaluatedReason::InvalidDeclaration);
        assert!(
            outcome.message.contains("`Elevation`")
                && outcome.message.contains("property concept named"),
            "{}",
            outcome.message
        );
    }
}

#[test]
fn two_concepts_with_the_name_are_refused_by_name_never_picked() {
    let report = declared(&[
        ("t.a.Elevation", "Elevation"),
        ("t.b.Elevation", "Elevation"),
    ]);
    assert!(report.findings().is_empty());
    let open = report.not_evaluated();
    assert!(!open.is_empty());
    for outcome in open {
        assert_eq!(outcome.reason, NotEvaluatedReason::InvalidDeclaration);
        assert!(
            outcome.message.contains("t.a.Elevation") && outcome.message.contains("t.b.Elevation"),
            "{}",
            outcome.message
        );
    }
}

#[test]
fn a_name_in_another_type_system_does_not_count() {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let mut package =
        serde_json::to_value(declaring(&registry, &[("t.attr.Elevation", "Elevation")])).unwrap();
    package["properties"]["t.attr.Elevation"]["externalNames"] =
        serde_json::to_value([ExternalName {
            type_system: "axioval:elsewhere".into(),
            name: "Elevation".into(),
        }])
        .unwrap();
    let package: DefinitionPackage = serde_json::from_value(package).unwrap();
    let report = check(&package, &session(building()));
    assert!(report.findings().is_empty());
    assert!(!report.not_evaluated().is_empty());
}
