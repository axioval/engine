//! A fixed requirement takes the property, the objects and the path it asks
//! about from the rule (#665): `@name` in place of each.
#![allow(missing_docs)]

mod common;

use axioval_engine::{CapabilityRegistry, EngineError};
use axioval_ir::contract::PropertyValueKind;
use axioval_ir::{DefinitionPackage, PropertyValue, QuantityDimension};
use axioval_rules::register_builtins;
use common::Model;
use common::runtime::{definition, definitions, entity, plan, rule, run, session};
use serde_json::{Value, json};

const EXPRESSION: &str = "axioval:capability.expression";

/// The load a duct serves: a stated property of the objects a path reaches,
/// those a selection picks, stays below a limit.
fn served() -> Value {
    json!({"kind": "compare", "operator": "lessThanOrEquals",
        "left": {"kind": "aggregate", "function": "sum",
            "over": {"kind": "path", "path": ["@way"]},
            "where": {"kind": "entityType", "objectType": "@served"},
            "value": {"kind": "coalesce", "operands": [
                {"kind": "property", "property": "@load"},
                {"kind": "literal", "value": {"type": "quantity", "value": 0, "unit": "m3"}}]}},
        "right": {"kind": "parameter", "name": "limit"}})
}

fn vocabulary(requirement: &Value) -> DefinitionPackage {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let mut package = definitions(
        &registry,
        &[EXPRESSION],
        &["duct", "outlet", "grille"],
        &["Flow", "Demand"],
        &["Pset"],
    );
    for name in ["t:Flow", "t:Demand"] {
        let property = package.properties.get_mut(name).unwrap();
        property.value_kind = PropertyValueKind::Quantity;
        property.unit_dimension = Some("volume".into());
    }
    let template = package
        .definitions
        .get_mut(&definition(EXPRESSION))
        .unwrap();
    let mut declared = serde_json::to_value(&template.parameters).unwrap();
    let text = |name: &str| json!({"default": name, "translations": {}});
    declared["requirement"]["defaultValue"] = json!({"type": "expression", "value": requirement});
    declared["requirement"]["fixed"] = json!(true);
    for (name, kind, required) in [
        ("way", "stringList", true),
        ("served", "selector", false),
        ("load", "propertyReference", false),
        ("limit", "quantity", true),
        ("least", "quantity", false),
        ("limits", "table", false),
    ] {
        declared[name] = json!({"id": name, "name": text(name), "kind": kind, "required": required,
            "allowedValues": [], "citations": []});
    }
    declared["limits"]["columns"] = json!([
        {"id": "size", "name": text("size"), "kind": "number"},
        {"id": "limit", "name": text("limit"), "kind": "quantity"}]);
    template.parameters = serde_json::from_value(declared).unwrap();
    package
}

/// Two ducts: one serves two outlets by one relationship, the other a grille
/// by another.
fn model() -> Model {
    let volume = |value: f64| PropertyValue::Quantity {
        value,
        dimension: QuantityDimension::Volume,
    };
    Model::default()
        .object("d", "duct")
        .object("o1", "outlet")
        .object("o2", "outlet")
        .object("g", "grille")
        .edge("Feeds", "d", "o1")
        .edge("Feeds", "d", "o2")
        .edge("Feeds", "d", "g")
        .edge("Drains", "d", "g")
        .value("o1", "Pset", "Flow", volume(2.0))
        .value("o2", "Pset", "Flow", volume(3.0))
        .value("g", "Pset", "Flow", volume(20.0))
        .value("g", "Pset", "Demand", volume(1.0))
}

fn stated(more: &Value) -> Value {
    let mut parameters = json!({
        "way": {"type": "stringList", "value": ["Feeds"]},
        "limit": {"type": "quantity", "value": 5, "unit": "m3"}});
    for (name, value) in more.as_object().unwrap() {
        parameters[name] = value.clone();
    }
    rule(
        "served",
        EXPRESSION,
        "error",
        entity("duct"),
        parameters,
        json!({}),
    )
}

fn kind(name: &str) -> Value {
    json!({"type": "selector", "value": entity(name)})
}

fn load(name: &str) -> Value {
    json!({"type": "propertyReference", "propertySet": "t:Pset", "property": name})
}

/// How many findings the rule makes about the one duct.
fn findings(more: &Value) -> usize {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let plan = plan(&registry, &vocabulary(&served()), vec![stated(more)]).unwrap();
    let report = run(registry, plan, &session(model()), |runtime| runtime).unwrap();
    assert!(report.not_evaluated().is_empty(), "{report:?}");
    report.findings().len()
}

#[test]
fn a_rule_says_which_property_objects_and_path_a_fixed_requirement_asks_about() {
    // Two outlets of 2 and 3, with a grille of 20 beside them.
    let outlets = json!({"served": kind("outlet"), "load": load("t:Flow")});
    assert_eq!(findings(&outlets), 0);
    let grille = json!({"served": kind("grille"), "load": load("t:Flow")});
    assert_eq!(findings(&grille), 1);
    let demand = json!({"served": kind("grille"), "load": load("t:Demand")});
    assert_eq!(findings(&demand), 0);
    let drains = json!({"served": kind("grille"), "load": load("t:Flow"),
        "way": {"type": "stringList", "value": ["Drains"]}});
    assert_eq!(findings(&drains), 1);
}

#[test]
fn what_a_rule_leaves_out_is_null_and_selects_nothing() {
    assert_eq!(findings(&json!({"load": load("t:Flow")})), 0);
    assert_eq!(findings(&json!({"served": kind("grille")})), 0);
}

/// A value, a table and an argument of a measured name the rule leaves out.
#[test]
fn an_optional_value_table_and_argument_may_be_left_out() {
    let limit = |more: Value| {
        json!({"kind": "coalesce", "operands": [more,
            {"kind": "literal", "value": {"type": "quantity", "value": 4, "unit": "m3"}}]})
    };
    for left_out in [
        json!({"kind": "parameter", "name": "least"}),
        json!({"kind": "lookup", "table": "limits", "column": "limit", "keys": {
            "size": {"kind": "literal", "value": {"type": "number", "value": 1}}}}),
    ] {
        let mut requirement = served();
        requirement["right"] = limit(left_out);
        let registry = register_builtins(CapabilityRegistry::new()).unwrap();
        let more = json!({"served": kind("outlet"), "load": load("t:Flow")});
        let plan = plan(&registry, &vocabulary(&requirement), vec![stated(&more)]).unwrap();
        let report = run(registry, plan, &session(model()), |runtime| runtime).unwrap();
        // The outlets take 5, above the 4 that count where nothing is stated.
        assert_eq!(report.findings().len(), 1, "{report:?}");
    }
    // Without the obstacles it may name, a way is measured as if none stood in it.
    let measured = json!({"kind": "compare", "operator": "greaterThan",
        "left": {"kind": "property", "propertySet": "axioval:measured",
                 "property": "narrowest_width;band_to=2;obstacles=@served"},
        "right": {"kind": "literal", "value": {"type": "quantity", "value": 1, "unit": "m"}}});
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let plan = plan(&registry, &vocabulary(&measured), vec![stated(&json!({}))]).unwrap();
    let bound = format!("{:?}", plan.rules()[0].parameters["requirement"]);
    assert!(bound.contains("narrowest_width;band_to=2\""), "{bound}");
}

fn refused(requirement: &Value, more: &Value) -> (String, String) {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let error = plan(&registry, &vocabulary(requirement), vec![stated(more)]).unwrap_err();
    let EngineError::InvalidExpression { path, detail, .. } = error else {
        panic!("{error:?}");
    };
    (path, detail)
}

#[test]
fn a_name_of_another_kind_is_refused_where_it_stands() {
    let mut other = served();
    other["left"]["where"]["objectType"] = json!("@limit");
    let (path, detail) = refused(&other, &json!({}));
    assert_eq!(path, "requirement.compare.left.aggregate.where.entityType");
    assert!(detail.contains("must be a selector"), "{detail}");
    let mut other = served();
    other["left"]["over"]["path"] = json!(["@ways"]);
    let (path, detail) = refused(&other, &json!({}));
    assert_eq!(path, "requirement.compare.left.aggregate.over.path.path[0]");
    assert!(detail.contains("names no parameter"), "{detail}");
    // Types are checked on the property the rule names.
    let (_, detail) = refused(
        &json!({"kind": "compare", "operator": "greaterThan",
            "left": {"kind": "property", "property": "@load"},
            "right": {"kind": "literal", "value": {"type": "string", "value": "much"}}}),
        &json!({"load": load("t:Flow")}),
    );
    assert!(!detail.is_empty());
}
