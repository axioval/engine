//! End to end: a concept bound to a class one IFC release lacks (#512).
//!
//! `IfcDuctSegment` is an IFC4 class; an IFC2X3 model holds flow segments.
//! A package binds one name for every release, so a rule naming ducts
//! selects none in an IFC2X3 source and says so once, instead of leaving
//! every object of that source undecided. A name no release declares stays
//! refused per object.
#![cfg(feature = "ifc")]
#![allow(missing_docs)]

mod common;
use std::sync::Arc;

use axioval::engine::{
    Bounds3, CapabilityRegistry, EvidenceSession, GeometryFidelity, ObjectBounds, ProximityError,
    ProximityEvidence, ProximityRequest, ProximityService, ProximityServiceHandle, Runtime,
    compile,
};
use axioval::ifc::{IFC2X3_TYPE_SYSTEM, IFC4_TYPE_SYSTEM, import_ifc_session};
use axioval::ir::{
    DefinitionPackage, Evidence, NotEvaluatedReason, ObjectId, Report, RuleSetPackage, RuleStatus,
    Scope, SourceId,
};
use axioval::rules::register_builtins;
use common::kind;
use serde_json::{Value, json};

const CAPABILITIES: [&str; 3] = ["property-required", "distance", "containment"];

fn step(schema: &str, data: &str) -> String {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
         FILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('{schema}'));\nENDSEC;\nDATA;\n\
         {data}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

/// Walls #1, #2 and flow segment #5 (no class of IFC2X3 calls it a duct).
fn ifc2x3() -> String {
    step(
        "IFC2X3",
        "#1=IFCWALL('0000000000000000000A10',$,'W1',$,$,$,$,$);\n\
         #2=IFCWALL('0000000000000000000A20',$,'W2',$,$,$,$,$);\n\
         #5=IFCFLOWSEGMENT('0000000000000000000A50',$,'F1',$,$,$,$,$);\n",
    )
}

/// Wall #1 and duct segment #2 beside it.
fn ifc4() -> String {
    step(
        "IFC4",
        "#1=IFCWALL('0000000000000000000B10',$,'W1',$,$,$,$,$,.STANDARD.);\n\
         #2=IFCDUCTSEGMENT('0000000000000000000B20',$,'D1',$,$,$,$,$,.RIGIDSEGMENT.);\n",
    )
}

fn text(value: &str) -> Value {
    json!({ "default": value, "translations": {} })
}

fn concept(id: &str, name: &str) -> Value {
    json!({
        "id": id,
        "name": text(id),
        "externalNames": [
            { "typeSystem": IFC2X3_TYPE_SYSTEM, "name": name },
            { "typeSystem": IFC4_TYPE_SYSTEM, "name": name },
        ],
    })
}

fn definitions(registry: &CapabilityRegistry) -> DefinitionPackage {
    let definitions: serde_json::Map<String, Value> = CAPABILITIES
        .iter()
        .map(|name| {
            let capability = format!("axioval:capability.{name}");
            let parameters: serde_json::Map<String, Value> = registry
                .get(&capability)
                .unwrap()
                .parameters()
                .into_iter()
                .map(|descriptor| {
                    let mut parameter = json!({
                        "id": descriptor.name,
                        "name": text(&descriptor.name),
                        "kind": kind(descriptor.parameter_type),
                        "required": descriptor.required,
                    });
                    if let axioval::engine::ParameterType::Table(columns) =
                        descriptor.parameter_type
                    {
                        parameter["columns"] = columns
                            .iter()
                            .map(|column| {
                                json!({
                                    "id": column.id,
                                    "name": text(column.id),
                                    "kind": column.kind,
                                    "required": column.required,
                                })
                            })
                            .collect();
                    }
                    (descriptor.name.clone(), parameter)
                })
                .collect();
            let id = format!("t.{name}");
            (
                id.clone(),
                json!({
                    "id": id,
                    "name": text(name),
                    "capability": capability,
                    "parameters": parameters,
                }),
            )
        })
        .collect();
    let mut tag = concept("t.tag", "Tag");
    tag["valueKind"] = json!("string");
    serde_json::from_value(json!({
        "schemaVersion": "0.1.0",
        "package": {
            "id": "t.definitions", "name": text("test"), "version": "0.1.0", "authors": [],
        },
        "objectTypes": {
            "t.wall": concept("t.wall", "IfcWall"),
            "t.segment": concept("t.segment", "IfcFlowSegment"),
            "t.duct": concept("t.duct", "IfcDuctSegment"),
            "t.typo": concept("t.typo", "IfcDuctSegmnet"),
        },
        "properties": { "t.tag": tag },
        "propertySets": {},
        "definitions": definitions,
    }))
    .unwrap()
}

fn entity(concept: &str) -> Value {
    json!({ "kind": "entityType", "objectType": concept })
}

fn not(operand: &Value) -> Value {
    json!({ "kind": "not", "operand": operand })
}

fn rule(id: &str, definition: &str, applicability: &Value, parameters: &Value) -> Value {
    json!({
        "id": id,
        "definitionId": format!("t.{definition}"),
        "name": text(id),
        "severity": "error",
        "applicability": applicability,
        "parameters": parameters,
    })
}

/// Every selected object fails: none states the property.
fn flag(id: &str, applicability: &Value) -> Value {
    rule(
        id,
        "property-required",
        applicability,
        &json!({ "property": { "type": "propertyReference", "property": "t.tag" } }),
    )
}

fn counterparts(concept: &str) -> Value {
    json!({ "type": "selector", "value": entity(concept) })
}

fn distance(id: &str, concept: &str) -> Value {
    rule(
        id,
        "distance",
        &entity("t.wall"),
        &json!({
            "counterparts": counterparts(concept),
            "minimum_metres": { "type": "number", "value": 0.5 },
        }),
    )
}

/// Unit cubes at their STEP ids along X, so #1 and #2 touch.
struct Cubes;

impl ProximityService for Cubes {
    fn bounds(&self, object: &ObjectId) -> Result<ObjectBounds, ProximityError> {
        let x: f64 = object.local_id[1..].parse().unwrap();
        ObjectBounds::try_new(
            object.clone(),
            Bounds3::try_new([x, 0.0, 0.0], [x + 1.0, 1.0, 1.0])?,
            GeometryFidelity::Exact,
        )
    }

    fn measure_proximity(
        &self,
        request: &ProximityRequest,
    ) -> Result<ProximityEvidence, ProximityError> {
        let at = |object: &ObjectId| object.local_id[1..].parse::<f64>().unwrap();
        let apart = (at(request.subject()) - at(request.counterpart())).abs() - 1.0;
        ProximityEvidence::try_new(
            request.clone(),
            apart.max(0.0),
            Some(0.0),
            Some(0.0),
            None,
            GeometryFidelity::Exact,
            Evidence::exact(request.subject().source.clone(), "cubes"),
        )
    }
}

fn run_with(models: &[(&str, String)], rules: &[Value], extra: &Value) -> Report {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let mut package = json!({
        "schemaVersion": "0.1.0",
        "package": { "id": "t.rules", "name": text("test"), "version": "0.1.0", "authors": [] },
        "definitionPackages": ["t.definitions"],
        "root": { "id": "root", "name": text("root"), "folders": [], "rules": rules },
    });
    for (name, value) in extra.as_object().unwrap() {
        package[name] = value.clone();
    }
    let ruleset: RuleSetPackage = serde_json::from_value(package).unwrap();
    let plan = compile(&registry, &[definitions(&registry)], &ruleset).unwrap();
    let session = EvidenceSession::federate(
        models
            .iter()
            .map(|(document, ifc)| import_ifc_session(*document, ifc.as_bytes()).unwrap()),
    )
    .unwrap();
    let snapshots: Vec<_> = session.snapshots().cloned().collect();
    let session = session
        .with_host_service(ProximityServiceHandle::new(Arc::new(Cubes)), &snapshots)
        .unwrap();
    Runtime::new(registry)
        .with_rule_summaries()
        .run_session(&session, plan)
        .unwrap()
}

fn run(models: &[(&str, String)], rules: &[Value]) -> Report {
    run_with(models, rules, &json!({}))
}

fn flagged(report: &Report, rule: &str) -> Vec<String> {
    report
        .findings()
        .iter()
        .filter(|finding| finding.rule_id.to_string() == rule)
        .filter_map(|finding| finding.object_id())
        .map(|id| format!("{}{}", id.source.document, id.local_id))
        .collect()
}

fn status(report: &Report, rule: &str) -> RuleStatus {
    report
        .rules()
        .iter()
        .find(|summary| summary.rule_id.to_string() == rule)
        .unwrap()
        .status
}

/// Asserts that all `rule` left open is one note about `document` naming
/// the concept, the class and the release.
fn assert_noted(report: &Report, rule: &str, document: &str) {
    let left: Vec<_> = report
        .not_evaluated()
        .iter()
        .filter(|outcome| outcome.rule_id.to_string() == rule)
        .collect();
    let [note] = left.as_slice() else {
        panic!("{rule}: one note expected, not {left:?}");
    };
    assert_eq!(note.reason, NotEvaluatedReason::UnboundConcept);
    assert_eq!(
        note.scope,
        Scope::Source(SourceId::new("ifc-step", document).unwrap())
    );
    for named in ["`t.duct`", "`IfcDuctSegment`", "IFC2X3"] {
        assert!(note.message.contains(named), "{}", note.message);
    }
}

#[test]
fn a_class_the_release_lacks_selects_nothing_and_says_so_once() {
    let ducts = entity("t.duct");
    let either = json!({ "kind": "anyOf", "operands": [ducts, entity("t.segment")] });
    let walls_not_ducts = json!({
        "kind": "allOf", "operands": [entity("t.wall"), not(&ducts)],
    });
    let mut exact = ducts.clone();
    exact["includeSubtypes"] = json!(false);
    let report = run(
        &[("old", ifc2x3())],
        &[
            flag("ducts", &ducts),
            flag("ducts-exact", &exact),
            flag("either", &either),
            flag("not-ducts", &walls_not_ducts),
            flag("walls", &entity("t.wall")),
        ],
    );
    for rule in ["ducts", "either", "not-ducts"] {
        assert_noted(&report, rule, "old");
    }
    // Nothing selected, and never a pass.
    assert!(flagged(&report, "ducts").is_empty());
    assert_eq!(status(&report, "ducts"), RuleStatus::NotEvaluated);
    // An exact name asks no hierarchy: it matches nothing, as it did, and
    // the summary says that nothing was selected.
    assert_eq!(status(&report, "ducts-exact"), RuleStatus::NothingSelected);
    // What the release does declare is judged: under `anyOf`, and under
    // `not`, where a class no object is of is surely false.
    assert_eq!(flagged(&report, "either"), ["old#5"]);
    assert_eq!(flagged(&report, "not-ducts"), ["old#1", "old#2"]);
    // A rule naming no such class carries no note.
    assert_eq!(status(&report, "walls"), RuleStatus::Failed);
    assert_eq!(report.not_evaluated().len(), 3);
}

#[test]
fn a_counterpart_class_the_release_lacks_leaves_no_subject_undecided() {
    let report = run(
        &[("old", ifc2x3())],
        &[
            distance("near-duct", "t.duct"),
            rule(
                "in-duct",
                "containment",
                &entity("t.wall"),
                &json!({
                    "counterparts": counterparts("t.duct"),
                    "minimum_volume_ratio": { "type": "number", "value": 0.5 },
                    "report_orphans": { "type": "boolean", "value": true },
                }),
            ),
        ],
    );
    assert_noted(&report, "near-duct", "old");
    assert_noted(&report, "in-duct", "old");
    assert!(flagged(&report, "near-duct").is_empty());
    assert_eq!(status(&report, "near-duct"), RuleStatus::NotEvaluated);
    // No duct holds a wall.
    assert_eq!(flagged(&report, "in-duct"), ["old#1", "old#2"]);
}

#[test]
fn a_mixed_federation_notes_only_the_source_lacking_the_class() {
    let models = [("new", ifc4()), ("old", ifc2x3())];
    let report = run(
        &models,
        &[
            flag("ducts", &entity("t.duct")),
            distance("near-duct", "t.duct"),
        ],
    );
    assert_noted(&report, "ducts", "old");
    assert_noted(&report, "near-duct", "old");
    assert_eq!(flagged(&report, "ducts"), ["new#2"]);
    // The IFC4 duct is a counterpart of the IFC2X3 walls too.
    assert!(flagged(&report, "near-duct").contains(&"new#1".to_owned()));
    assert!(flagged(&report, "near-duct").contains(&"old#1".to_owned()));
}

#[test]
fn a_name_no_release_declares_stays_refused_for_every_object() {
    let typo = entity("t.typo");
    let report = run(
        &[("old", ifc2x3())],
        &[
            flag("typo", &typo),
            flag("not-typo", &not(&typo)),
            distance("near-typo", "t.typo"),
        ],
    );
    assert!(report.findings().is_empty());
    for (rule, objects) in [("typo", 3), ("not-typo", 3), ("near-typo", 3)] {
        let left: Vec<_> = report
            .not_evaluated()
            .iter()
            .filter(|outcome| outcome.rule_id.to_string() == rule)
            .collect();
        assert_eq!(left.len(), objects, "{rule}: {left:?}");
        for outcome in left {
            assert_eq!(outcome.reason, NotEvaluatedReason::InvalidEvidence);
            assert!(outcome.object_id().is_some());
            assert!(outcome.message.contains("`IfcDuctSegmnet`"));
        }
    }
}

/// A class named only by a classification a rule reads empties a row of it,
/// so the rule reading it says so; a rule reading nothing of it does not.
#[test]
fn a_class_named_through_a_classification_is_noted_on_the_rules_reading_it() {
    let extra = json!({ "classifications": { "trade": {
        "id": "trade", "name": text("trade"), "rows": [
            { "selector": entity("t.duct"), "class": "ventilation" },
            { "selector": { "kind": "all" }, "class": "other" },
        ],
    }}});
    let class =
        |class: &str| json!({ "kind": "derivedClass", "classification": "trade", "class": class });
    let report = run_with(
        &[("old", ifc2x3())],
        &[
            flag("other", &class("other")),
            flag("ventilation", &class("ventilation")),
            flag("walls", &entity("t.wall")),
        ],
        &extra,
    );
    assert_noted(&report, "other", "old");
    assert_noted(&report, "ventilation", "old");
    assert_eq!(flagged(&report, "other"), ["old#1", "old#2", "old#5"]);
    assert_eq!(report.not_evaluated().len(), 2);
}

/// A rule reading another's judgement per object reads it as decided; one
/// that runs only if the other passed stays undecided.
#[test]
fn a_dependent_rule_reads_the_objects_the_noted_rule_decided() {
    let mut gated = flag("gated", &entity("t.wall"));
    gated["gate"] = json!({ "rule": "near-duct", "condition": "allIfPassed" });
    let passed = json!({ "kind": "ruleOutcome", "rule": "near-duct", "outcome": "passed" });
    let report = run(
        &[("old", ifc2x3())],
        &[
            distance("near-duct", "t.duct"),
            flag("passed", &passed),
            gated,
        ],
    );
    assert_eq!(flagged(&report, "passed"), ["old#1", "old#2"]);
    assert!(flagged(&report, "gated").is_empty());
    assert_eq!(status(&report, "gated"), RuleStatus::NotEvaluated);
}
