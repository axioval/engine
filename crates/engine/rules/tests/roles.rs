//! Roles a rule names, and the mappings supplied with the models that
//! recognise them (ADR 0010).
#![allow(missing_docs, clippy::needless_pass_by_value)]

mod common;

use axioval_engine::{
    CapabilityRegistry, EngineError, EvidenceSession, Runtime, compile, recognition_plan,
};
use axioval_ir::{DefinitionPackage, ExternalId, NotEvaluatedReason, Report, Scope};
use axioval_rules::register_builtins;
use common::runtime::{TYPE_SYSTEM, definitions, entity, rule, ruleset, run, session, session_in};
use common::{Model, id};
use serde_json::{Value, json};

const EXISTS: &str = "axioval:capability.property-exists";

fn registry() -> CapabilityRegistry {
    register_builtins(CapabilityRegistry::new()).unwrap()
}

fn text(value: &str) -> Value {
    json!({ "default": value, "translations": {} })
}

fn package(id: &str, parts: Value) -> DefinitionPackage {
    let mut package = json!({
        "schemaVersion": "0.4.0",
        "package": { "id": id, "name": text(id), "version": "1.0.0" },
    });
    for (name, part) in parts.as_object().unwrap() {
        package[name] = part.clone();
    }
    serde_json::from_value(package).unwrap()
}

/// Walls, those that bear load among them, and a rating without a name.
fn vocabulary() -> DefinitionPackage {
    package(
        "v:roles",
        json!({
            "roles": {
                "v:wall": { "id": "v:wall", "name": text("Wall") },
                "v:bearing": { "id": "v:bearing", "name": text("Load-bearing wall"),
                               "kindOf": ["v:wall"] },
            },
            "properties": { "v:rating": { "id": "v:rating", "name": text("Rating"),
                                          "valueKind": "string" } },
        }),
    )
}

fn role(name: &str) -> Value {
    json!({ "kind": "role", "role": name })
}

fn named(name: &str) -> Value {
    json!([{ "typeSystem": TYPE_SYSTEM, "name": name }])
}

/// A package of mappings `id` for the test's type system, with the concepts
/// `m:wall`, `m:Bears` and `m:Fire`.
fn mapping(id: &str, stated: Value) -> DefinitionPackage {
    let mut mapping = json!({ "typeSystems": [TYPE_SYSTEM] });
    for (name, part) in stated.as_object().unwrap() {
        mapping[name] = part.clone();
    }
    package(
        id,
        json!({
            "objectTypes": { "m:wall": { "id": "m:wall", "name": text("wall"),
                                         "externalNames": named("wall") } },
            "properties": {
                "m:Bears": { "id": "m:Bears", "name": text("Bears"), "valueKind": "boolean",
                             "externalNames": named("Bears") },
                "m:Fire": { "id": "m:Fire", "name": text("Fire"), "valueKind": "string",
                            "externalNames": named("Fire") },
            },
            "mappings": [mapping],
        }),
    )
}

/// A wall is of the class, and one bears load where it says so.
fn format() -> DefinitionPackage {
    mapping(
        "m:format",
        json!({
            "roles": {
                "v:wall": { "selector": { "kind": "entityType", "objectType": "m:wall",
                    "includeSubtypes": false } },
                "v:bearing": { "selector": { "kind": "certain", "operand": {
                    "kind": "allOf", "operands": [role("v:wall"), {
                        "kind": "property", "property": "m:Bears", "operator": "equals",
                        "value": { "type": "boolean", "value": true } }] } } },
            },
            "properties": { "v:rating": { "expression":
                { "kind": "upper", "operand": { "kind": "property", "property": "m:Fire" } } } },
        }),
    )
}

/// `bears` and `light` say whether they bear load, `silent` does not, and
/// `proxy` is a wall nobody classed.
fn model() -> Model {
    let mut model = Model::default()
        .object("bears", "wall")
        .object("light", "wall")
        .object("silent", "wall")
        .object("proxy", "proxy");
    for (object, bears) in [("bears", true), ("light", false)] {
        model = model.value(
            object,
            "Pset",
            "Bears",
            axioval_ir::PropertyValue::Boolean(bears),
        );
    }
    model
        .text("bears", "Pset", "Fire", "f90")
        .with_external_ids(&[(id("proxy"), ExternalId::new("guid", "2O2F").unwrap())])
}

fn needs_rating(selector: Value) -> Value {
    rule(
        "rated",
        EXISTS,
        "error",
        selector,
        json!({ "property": { "type": "propertyReference", "property": "v:rating" } }),
        json!({}),
    )
}

fn check_in(
    selector: Value,
    mappings: &[DefinitionPackage],
    session: &EvidenceSession,
) -> Result<Report, EngineError> {
    let registry = registry();
    let definitions = definitions(&registry, &[EXISTS], &["wall"], &[], &[]);
    let mut set = ruleset(vec![needs_rating(selector)]);
    set.schema_version = "0.4.0".into();
    set.definition_packages.push("v:roles".into());
    let mut plan = compile(&registry, &[definitions, vocabulary()], &set)?;
    for mapping in mappings {
        plan.supply_mapping(mapping)?;
    }
    run(registry, plan, session, |runtime| runtime)
}

fn check(selector: Value, mappings: &[DefinitionPackage]) -> Result<Report, EngineError> {
    check_in(selector, mappings, &session(model()))
}

fn found(report: &Report) -> Vec<String> {
    report.findings().iter().map(common::subject).collect()
}

fn open(report: &Report) -> Vec<(Scope, NotEvaluatedReason)> {
    report
        .not_evaluated()
        .iter()
        .map(|outcome| (outcome.scope.clone(), outcome.reason.clone()))
        .collect()
}

#[test]
fn a_rule_checks_the_objects_a_mapping_recognises() {
    let report = check(role("v:wall"), &[format()]).unwrap();
    // `bears` states a rating, read through the mapping.
    assert_eq!(found(&report), ["light", "silent"]);
    assert!(open(&report).is_empty(), "{:?}", open(&report));
    // It is named as the source calls it.
    let message = &report.findings()[0].message;
    assert!(
        message.contains("Fire") && !message.contains("v:rating"),
        "{message}"
    );
    let [count] = &report.roles[..] else {
        panic!("{:?}", report.roles);
    };
    assert_eq!((count.role.as_str(), count.objects), ("v:wall", 3));
}

#[test]
fn a_role_that_cannot_be_told_leaves_the_object_open() {
    let report = check(role("v:bearing"), &[format()]).unwrap();
    assert!(found(&report).is_empty());
    assert_eq!(
        open(&report),
        [(
            Scope::Object(id("silent")),
            NotEvaluatedReason::IncompleteEvidence
        )]
    );
    // Not one that surely is none.
    let none = check(
        json!({ "kind": "not", "operand": role("v:bearing") }),
        &[format()],
    );
    assert_eq!(found(&none.unwrap()), ["light", "proxy"]);
}

#[test]
fn a_role_no_mapping_states_is_open_once_for_the_source() {
    for mappings in [vec![], vec![mapping("m:empty", json!({}))]] {
        let report = check(role("v:wall"), &mappings).unwrap();
        assert!(found(&report).is_empty());
        let [outcome] = report.not_evaluated() else {
            panic!("{:?}", report.not_evaluated());
        };
        assert_eq!(outcome.reason, NotEvaluatedReason::UnboundConcept);
        assert_eq!(outcome.scope, Scope::Source(common::source()));
        assert!(outcome.message.contains("`v:wall`"), "{}", outcome.message);
        assert!(!report.roles[0].stated);
    }
    // One for another type system says nothing here.
    let other = session_in(model(), "axioval:other");
    let report = check_in(role("v:wall"), &[format()], &other).unwrap();
    assert_eq!(report.not_evaluated().len(), 1);
}

/// A wall bears load where the model says so, and none where it is silent.
fn marked_only() -> DefinitionPackage {
    mapping(
        "m:format",
        json!({ "roles": {
            "v:wall": { "selector": { "kind": "entityType", "objectType": "m:wall",
                "includeSubtypes": false } },
            "v:bearing": { "selector": { "kind": "allOf", "operands": [role("v:wall"), {
                "kind": "property", "property": "m:Bears", "operator": "equals",
                "value": { "type": "boolean", "value": true } }] } },
        }, "properties": { "v:rating": { "expression":
            { "kind": "property", "property": "m:Fire" } } } }),
    )
}

/// Two walls, each bearing load as `says` tells, and a proxy.
fn walls(says: [Option<bool>; 2]) -> EvidenceSession {
    let mut model = Model::default()
        .object("one", "wall")
        .object("two", "wall")
        .object("proxy", "proxy");
    for (object, bears) in ["one", "two"].into_iter().zip(says) {
        if let Some(bears) = bears {
            let bears = axioval_ir::PropertyValue::Boolean(bears);
            model = model.value(object, "Pset", "Bears", bears);
        }
    }
    session(model)
}

/// A model that marks nothing looks like one without load-bearing walls
/// (#708).
#[test]
fn a_mark_the_model_states_nowhere_leaves_the_rule_open_once() {
    let bearing = role("v:bearing");
    let of = |selector: &Value, says| {
        check_in(selector.clone(), &[marked_only()], &walls(says)).unwrap()
    };
    let report = of(&bearing, [None, None]);
    let [outcome] = report.not_evaluated() else {
        panic!("{:?}", report.not_evaluated());
    };
    assert_eq!(outcome.scope, Scope::Source(common::source()));
    assert_eq!(outcome.reason, NotEvaluatedReason::IncompleteEvidence);
    assert!(
        outcome
            .message
            .contains("2 object(s) are left out only because")
            && outcome.message.contains("Bears"),
        "{}",
        outcome.message
    );
    let count = &report.roles[0];
    assert_eq!((count.objects, count.undecided, count.silent), (0, 0, 2));
    assert_eq!(count.not_stated.len(), 2);

    // One that says no of one wall still leaves the other unsaid.
    assert_eq!(of(&bearing, [Some(false), None]).not_evaluated().len(), 1);
    // One that says no of each has none, and one that marks a wall marks
    // what has to be marked.
    let none = of(&bearing, [Some(false), Some(false)]);
    assert!(none.not_evaluated().is_empty() && none.roles[0].silent == 0);
    let one = of(&bearing, [Some(true), None]);
    assert!(one.not_evaluated().is_empty());
    assert_eq!(found(&one), ["one"]);
    assert_eq!((one.roles[0].objects, one.roles[0].silent), (1, 1));

    // Where the rule selects something, silence stays a no.
    let other = json!({ "kind": "allOf", "operands": [
        role("v:wall"), { "kind": "not", "operand": bearing } ] });
    let report = of(&other, [None, None]);
    assert!(report.not_evaluated().is_empty());
    assert_eq!(found(&report), ["one", "two"]);
    // Who asks for certainty gets it, of each object.
    let certain = json!({ "kind": "certain", "operand": role("v:bearing") });
    assert_eq!(of(&certain, [Some(true), None]).not_evaluated().len(), 1);
}

/// A rule that names no role answers as it always did.
#[test]
fn silence_opens_no_rule_without_a_role() {
    let marked = json!({ "kind": "propertyPattern", "propertyPattern": "Bears",
        "matched": "any", "operator": "equals", "value": { "type": "boolean", "value": true } });
    let report = check_in(marked, &[marked_only()], &walls([None, None])).unwrap();
    assert!(report.not_evaluated().is_empty());
}

#[test]
fn a_narrower_role_has_the_broader_one() {
    // The project tells a load-bearing wall by its name alone, whatever class
    // it has; the walls of the format stay.
    let project = mapping(
        "m:project",
        json!({ "roles": { "v:bearing": { "selector": {
            "kind": "propertyPattern", "propertyPattern": "Mark", "matched": "any",
            "operator": "exists" } } } }),
    );
    let marked = session(model().text("proxy", "Pset", "Mark", "B1"));
    let report = check_in(role("v:wall"), &[format(), project], &marked).unwrap();
    assert_eq!(found(&report), ["light", "proxy", "silent"]);
    assert!(open(&report).is_empty());
}

#[test]
fn a_later_mapping_replaces_or_adds() {
    let proxies = |adds: bool| {
        mapping(
            "m:project",
            json!({ "roles": { "v:wall": { "adds": adds, "selector": {
                "kind": "not", "operand": { "kind": "entityType", "objectType": "m:wall",
                    "includeSubtypes": false } } } } }),
        )
    };
    let walls = |project| {
        let mut found = found(&check(role("v:wall"), &[format(), project]).unwrap());
        found.sort();
        found
    };
    assert_eq!(walls(proxies(false)), ["proxy"]);
    assert_eq!(walls(proxies(true)), ["light", "proxy", "silent"]);
}

#[test]
fn a_project_says_what_a_single_object_is() {
    let project = mapping(
        "m:project",
        json!({ "objects": {
            "2O2F": { "has": ["v:bearing"] },
            "silent": { "hasNot": ["v:wall", "v:bearing"] },
        } }),
    );
    let report = check(role("v:wall"), &[format(), project.clone()]).unwrap();
    // The proxy bears load, so it is a wall too.
    assert_eq!(found(&report), ["light", "proxy"]);
    let report = check(role("v:bearing"), &[format(), project]).unwrap();
    assert_eq!(found(&report), ["proxy"]);
    assert!(open(&report).is_empty());
}

#[test]
fn the_evidence_names_the_mapping() {
    let report = check(role("v:wall"), &[format()]).unwrap();
    let evidence = &report.findings()[0].evidence;
    assert!(
        evidence
            .iter()
            .any(|entry| entry.locator.contains("v:rating;mapping=m:format@1.0.0")),
        "{evidence:#?}"
    );
}

#[test]
fn a_role_reads_as_any_selector_does() {
    let some = json!({ "kind": "anyOf", "operands": [
        { "kind": "allOf", "operands": [role("v:wall"), entity("wall")] },
        { "kind": "not", "operand": { "kind": "all" } },
    ] });
    let report = check(some, &[format()]).unwrap();
    assert_eq!(found(&report), ["light", "silent"]);
}

#[test]
fn what_each_role_finds_is_told_without_a_rule() {
    let registry = registry();
    let mut plan = recognition_plan(&registry, &[vocabulary()]).unwrap();
    plan.supply_mapping(&format()).unwrap();
    let report = Runtime::new(registry)
        .run_session(&session(model()), plan)
        .unwrap();
    let counts: Vec<_> = report
        .roles
        .iter()
        .map(|count| (count.role.as_str(), count.objects, count.undecided))
        .collect();
    assert_eq!(counts, [("v:bearing", 1, 1), ("v:wall", 3, 0)]);
    assert_eq!(report.roles[0].why.len(), 1);
    let [without] = &report.without_role[..] else {
        panic!("{:?}", report.without_role);
    };
    assert_eq!((without.kind.as_str(), without.objects), ("proxy", 1));
    assert_eq!(without.examples, [id("proxy")]);
}

/// The objects behind the counts, from a plan with rules or without (#702).
#[test]
fn which_objects_each_role_has_is_told_on_request() {
    let registry = registry();
    let mut rules = ruleset(vec![needs_rating(role("v:wall"))]);
    rules.schema_version = "0.4.0".into();
    rules.definition_packages.push("v:roles".into());
    let definitions = definitions(&registry, &[EXISTS], &["wall"], &[], &[]);
    let packages = [definitions, vocabulary()];
    let plans = [
        recognition_plan(&registry, &[vocabulary()]).unwrap(),
        compile(&registry, &packages, &rules).unwrap(),
    ];
    for mut plan in plans {
        plan.supply_mapping(&format()).unwrap();
        let recognised = Runtime::new(self::registry())
            .recognise_session(&session(model()), plan)
            .unwrap();
        let bearing = &recognised.roles["v:bearing"];
        let objects = |role: &str| -> Vec<_> {
            let objects = &recognised.roles[role].objects;
            objects
                .iter()
                .map(|one| one.object.local_id.clone())
                .collect()
        };
        assert_eq!(
            (objects("v:bearing").len(), objects("v:wall").len()),
            (1, 3)
        );
        assert_eq!(bearing.objects[0].mapping, recognised.mappings[0].id);
        let [undecided] = &bearing.undecided[..] else {
            panic!("{bearing:?}");
        };
        assert_eq!(undecided.object, id("silent"));
        assert!(!undecided.why.is_empty() && bearing.unstated.is_empty());
        let [kind] = &recognised.without_role[..] else {
            panic!("{:?}", recognised.without_role);
        };
        assert_eq!(
            (kind.kind.as_str(), &kind.objects[..]),
            ("proxy", &[id("proxy")][..])
        );
    }
    // Without a mapping nothing is known of any object.
    let plan = recognition_plan(&registry, &[vocabulary()]).unwrap();
    let recognised = Runtime::new(self::registry())
        .recognise_session(&session(model()), plan)
        .unwrap();
    let wall = &recognised.roles["v:wall"];
    assert!(wall.objects.is_empty() && wall.unstated.len() == 1);
}

#[test]
fn what_a_mapping_cannot_say_is_refused_before_anything_runs() {
    let refused =
        |mappings: &[DefinitionPackage]| check(role("v:wall"), mappings).unwrap_err().to_string();
    let states = |role_: &str, selector: Value| {
        mapping(
            "m:wrong",
            json!({ "roles": { role_: { "selector": selector } } }),
        )
    };
    for (mappings, why) in [
        (vec![format(), format()], "supplied twice"),
        (vec![vocabulary()], "has no mappings"),
        (
            vec![states(
                "v:wall",
                json!({ "kind": "entityType", "objectType": "m:slab" }),
            )],
            "names `m:slab`",
        ),
        (vec![states("v:wall", role("v:roof"))], "names `v:roof`"),
    ] {
        let message = refused(&mappings);
        assert!(message.contains(why), "{message}");
    }
    let cycle = refused(&[mapping(
        "m:cycle",
        json!({ "roles": {
            "v:wall": { "selector": role("v:bearing") },
            "v:bearing": { "selector": role("v:wall") },
        } }),
    )]);
    assert!(cycle.contains("recognised by one another"), "{cycle}");
}

/// A mapping reads a property from another set, in another unit or as a word it
/// translates; what the source does not state stays absent (#694).
#[test]
fn a_property_is_translated_and_never_made_up() {
    let bears = |expression: Value| {
        let mut words = vocabulary();
        words.properties.get_mut("v:rating").unwrap().value_kind =
            serde_json::from_value(json!("boolean")).unwrap();
        let mut mapping = format();
        mapping.mappings[0].properties = serde_json::from_value(json!({
            "v:rating": { "expression": expression } }))
        .unwrap();
        let registry = registry();
        let definitions = definitions(&registry, &[EXISTS], &["wall"], &[], &[]);
        let mut set = ruleset(vec![needs_rating(role("v:wall"))]);
        set.schema_version = "0.4.0".into();
        set.definition_packages.push("v:roles".into());
        let mut plan = compile(&registry, &[definitions, words], &set).unwrap();
        plan.supply_mapping(&mapping)?;
        run(registry, plan, &session(model()), |runtime| runtime)
    };
    let fire = json!({ "kind": "property", "property": "m:Fire" });
    let word =
        |text: &str| json!({ "kind": "literal", "value": { "type": "string", "value": text } });
    let is = |text: &str| json!({ "kind": "compare", "operator": "equals", "left": fire, "right": word(text) });
    // `bears` says `f90`; the others say nothing, and so have no value.
    assert_eq!(found(&bears(is("f90")).unwrap()), ["light", "silent"]);
    // An expression of another type is refused before anything runs.
    let refused = bears(fire.clone()).unwrap_err().to_string();
    assert!(refused.contains("v:rating"), "{refused}");
}

/// Classes and groups a ruleset derives take a role as any selector (#693).
#[test]
fn a_ruleset_derives_classes_and_groups_from_roles() {
    let checked = |selector: Value| {
        let registry = registry();
        let definitions = definitions(&registry, &[EXISTS], &["wall"], &["Fire"], &[]);
        let mut set = ruleset(vec![needs_rating(selector)]);
        set.schema_version = "0.4.0".into();
        set.definition_packages.push("v:roles".into());
        set.classifications = serde_json::from_value(json!({ "use": {
            "id": "use", "name": text("Use"), "mode": "firstMatch",
            "rows": [{ "selector": role("v:wall"), "class": "wall" },
                     { "selector": { "kind": "all" }, "class": "other" }],
        } }))
        .unwrap();
        set.groupings = serde_json::from_value(json!({ "walls": {
            "id": "walls", "name": text("Walls"), "members": role("v:wall"),
            "by": { "kind": "property", "property": "t:Fire" },
        } }))
        .unwrap();
        let mut plan = compile(&registry, &[definitions, vocabulary()], &set).unwrap();
        plan.supply_mapping(&format()).unwrap();
        run(registry, plan, &session(model()), |runtime| runtime).unwrap()
    };
    let classed = |class: &str| {
        checked(json!({ "kind": "derivedClass", "classification": "use", "class": class }))
    };
    assert_eq!(found(&classed("wall")), ["light", "silent"]);
    assert_eq!(found(&classed("other")), ["proxy"]);
    // One group, of the wall that states its rating.
    let report = checked(json!({ "kind": "derivedGroup", "grouping": "walls" }));
    let told = report.findings().len() + report.not_evaluated().len();
    assert_eq!(told, 1, "{report:?}");
}

/// Two packages cannot say what one role is.
#[test]
fn a_role_declared_twice_is_refused() {
    let registry = registry();
    let definitions = definitions(&registry, &[EXISTS], &["wall"], &[], &[]);
    let mut again = vocabulary();
    again.package.id = "v:again".into();
    again.properties.clear();
    let mut set = ruleset(vec![needs_rating(role("v:wall"))]);
    set.schema_version = "0.4.0".into();
    set.definition_packages
        .extend(["v:roles".into(), "v:again".into()]);
    let refused = compile(&registry, &[definitions, vocabulary(), again], &set)
        .map(|_| ())
        .unwrap_err()
        .to_string();
    assert!(refused.contains("duplicate concept"), "{refused}");
}

#[test]
fn an_editor_is_offered_the_roles_of_a_package() {
    let catalogue = axioval_rules::catalogue::catalogue(&registry(), &[vocabulary()]).unwrap();
    let catalogue = serde_json::to_value(&catalogue).unwrap();
    let roles = catalogue["concepts"][0]["roles"].as_object().unwrap();
    assert_eq!(roles["v:bearing"]["kindOf"], json!(["v:wall"]));
    let kinds = catalogue["selectorKinds"].as_array().unwrap();
    assert!(kinds.iter().any(|kind| kind["kind"] == "role"));
}
