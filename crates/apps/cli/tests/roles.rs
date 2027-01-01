//! A rule on a role, checked on models of two formats through the real binary
//! (ADR 0010): the rule names no format, and each format's mapping says how it
//! states a building and its storeys.
#![allow(missing_docs)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use axioval::city::CITY_TYPE_SYSTEM;
use axioval::ifc::IFC4_TYPE_SYSTEM;
use serde_json::{Value, json};

fn text(value: &str) -> Value {
    json!({"default": value, "translations": {}})
}

fn package(id: &str, parts: &Value) -> Value {
    let mut package = json!({
        "schemaVersion": "0.4.0",
        "package": {"id": id, "name": text(id), "version": "1.0.0"},
    });
    for (name, part) in parts.as_object().unwrap() {
        package[name] = part.clone();
    }
    package
}

fn vocabulary() -> Value {
    package(
        "v:town",
        &json!({
            "roles": {"v:building": {"id": "v:building", "name": text("Building")}},
            "properties": {"v:storeys": {"id": "v:storeys", "name": text("Storeys above ground"),
                                         "valueKind": "integer"}},
            "definitions": {"v:holds": {"id": "v:holds", "name": text("Holds"),
                "capability": "axioval:capability.expression",
                "parameters": {"requirement": {"id": "requirement", "name": text("Requirement"),
                                               "kind": "expression"}}}},
        }),
    )
}

/// At most three storeys, wherever a building comes from.
fn ruleset() -> Value {
    package(
        "r:town",
        &json!({
            "definitionPackages": ["v:town"],
            "root": {"id": "root", "name": text("Town"), "rules": [{
                "id": "storeys", "definitionId": "v:holds", "name": text("At most three storeys"),
                "severity": "error",
                "applicability": {"kind": "role", "role": "v:building"},
                "parameters": {"requirement": {"type": "expression", "value": {
                    "kind": "compare", "operator": "lessThanOrEquals",
                    "left": {"kind": "property", "property": "v:storeys"},
                    "right": {"kind": "literal", "value": {"type": "integer", "value": 3}}}}},
            }]},
        }),
    )
}

/// A package saying that a building is of `class` and states its storeys as
/// `property` of `set`.
fn mapping(id: &str, system: &str, class: &str, (set, property): (&str, &str)) -> Value {
    let named = |name: &str| json!([{"typeSystem": system, "name": name}]);
    package(
        id,
        &json!({
            "objectTypes": {"m:building": {"id": format!("{id}.building"), "name": text(class),
                                           "externalNames": named(class)}},
            "propertySets": {"m:set": {"id": format!("{id}.set"), "name": text(set),
                                       "externalNames": named(set)}},
            "properties": {"m:storeys": {"id": format!("{id}.storeys"), "name": text(property),
                "valueKind": "integer", "externalNames": named(property)}},
            "mappings": [{
                "typeSystems": [system],
                "roles": {"v:building": {"selector":
                    {"kind": "entityType", "objectType": format!("{id}.building")}}},
                "properties": {"v:storeys": {"expression":
                    {"kind": "property", "propertySet": format!("{id}.set"),
                     "property": format!("{id}.storeys")}}},
            }],
        }),
    )
}

const IFC: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');
FILE_NAME('house.ifc','2026-12-30T00:00:00',('A'),('B'),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0000000000000000000001',$,'Town',$,$,$,$,$,#2);
#2=IFCUNITASSIGNMENT((#3));
#3=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#4=IFCBUILDING('0000000000000000000002',$,'House',$,$,$,$,$,.ELEMENT.,$,$,$);
#5=IFCRELAGGREGATES('0000000000000000000003',$,$,$,#1,(#4));
#6=IFCPROPERTYSINGLEVALUE('NumberOfStoreys',$,IFCINTEGER(2),$);
#7=IFCPROPERTYSET('0000000000000000000004',$,'Pset_BuildingCommon',$,(#6));
#8=IFCRELDEFINESBYPROPERTIES('0000000000000000000005',$,$,$,(#4),#7);
#9=IFCWALL('0000000000000000000006',$,'Wall',$,$,$,$,$,$);
#10=IFCBUILDINGELEMENTPROXY('0000000000000000000007',$,'Gate',$,$,$,$,$,$);
ENDSEC;
END-ISO-10303-21;
";

fn city() -> Value {
    let building = |storeys: Value| json!({"type": "Building", "attributes": {"storeysAboveGround": storeys}, "geometry": []});
    json!({"type": "CityJSON", "version": "2.0",
        "transform": {"scale": [1.0, 1.0, 1.0], "translate": [0.0, 0.0, 0.0]},
        "CityObjects": {"tower": building(json!(9)), "shed": building(json!(1)),
                        "road": {"type": "Road", "geometry": []}},
        "vertices": []})
}

struct Town(PathBuf);

impl Town {
    fn new(name: &str) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let town = Self(folder);
        town.write("house.ifc", IFC);
        town.write("town.city.json", &city().to_string());
        town.write("vocabulary.json", &vocabulary().to_string());
        town.write("rules.json", &ruleset().to_string());
        let mut mappings = [
            mapping(
                "m:ifc",
                IFC4_TYPE_SYSTEM,
                "IfcBuilding",
                ("Pset_BuildingCommon", "NumberOfStoreys"),
            ),
            mapping(
                "m:city",
                CITY_TYPE_SYSTEM,
                "AbstractBuilding",
                ("attributes", "storeysAboveGround"),
            ),
        ];
        for (mapping, name) in mappings.iter_mut().zip(["ifc", "city"]) {
            // The keys are the ids.
            for part in ["objectTypes", "propertySets", "properties"] {
                let entry = mapping[part]
                    .as_object()
                    .unwrap()
                    .values()
                    .next()
                    .unwrap()
                    .clone();
                let id = entry["id"].as_str().unwrap().to_owned();
                mapping[part] = json!({id: entry});
            }
            town.write(&format!("{name}-mapping.json"), &mapping.to_string());
        }
        town
    }

    fn write(&self, name: &str, contents: &str) {
        std::fs::write(self.0.join(name), contents).unwrap();
    }

    fn run(&self, command: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&self.0)
            .arg(command)
            .args(["--model", "house.ifc", "--model", "town.city.json"])
            .args(["--definitions", "vocabulary.json"])
            .args(args)
            .output()
            .unwrap()
    }

    fn check(&self, args: &[&str]) -> (Option<i32>, Value) {
        let output = self.run(
            "check",
            &[
                &["--ruleset", "rules.json", "--report", "result.json"],
                args,
            ]
            .concat(),
        );
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        let saved = std::fs::read_to_string(self.0.join("result.json"))
            .unwrap_or_else(|error| panic!("{error}: {said}"));
        let mut result: Value = serde_json::from_str(&saved).unwrap();
        let report = result["report"].take();
        for (name, part) in report.as_object().unwrap() {
            result[name] = part.clone();
        }
        (output.status.code(), result)
    }
}

const BOTH: [&str; 4] = [
    "--mapping",
    "ifc-mapping.json",
    "--mapping",
    "city-mapping.json",
];

#[test]
fn one_rule_checks_an_ifc_and_a_city_model() {
    let town = Town::new("roles-both");
    let (status, result) = town.check(&BOTH);
    assert_eq!(status, Some(3), "{result:#}");
    let findings = result["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert!(findings[0].to_string().contains("tower"));
    // The words of the finding name the property, not the engine's own set.
    let message = findings[0]["message"].as_str().unwrap();
    assert!(!message.contains("axioval:mapped"), "{message}");
    assert!(message.contains("read v:storeys = 9"), "{message}");
    assert_eq!(result["not_evaluated"], json!([]));
    let mappings: Vec<&str> = result["mappings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|mapping| mapping["id"].as_str().unwrap())
        .collect();
    assert_eq!(mappings, ["m:ifc", "m:city"]);
    let counts: Vec<u64> = result["roles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|count| count["objects"].as_u64().unwrap())
        .collect();
    assert_eq!(counts, [2, 1], "{:#}", result["roles"]);
}

#[test]
fn a_model_without_its_mapping_is_open_and_not_passed() {
    let town = Town::new("roles-one");
    let (status, result) = town.check(&["--mapping", "ifc-mapping.json"]);
    assert_eq!(status, Some(4), "{result:#}");
    let open = result["not_evaluated"].as_array().unwrap();
    assert_eq!(open.len(), 1, "{open:#?}");
    assert_eq!(open[0]["reason"], "unbound_concept");
    assert!(open[0]["message"].as_str().unwrap().contains("v:building"));
}

#[test]
fn roles_tells_what_each_mapping_recognises() {
    let town = Town::new("roles-told");
    let output = town.run("roles", &BOTH);
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    assert_eq!(output.status.code(), Some(0), "{said}");
    assert!(
        said.contains("Building (v:building): 2 object(s)"),
        "{said}"
    );
    assert!(
        said.contains("Building (v:building): 1 object(s)"),
        "{said}"
    );
    // The wall has no role; the project and the building are no elements.
    assert!(
        said.contains("1 IFCWALL:") && said.contains("1 IFCBUILDINGELEMENTPROXY:"),
        "{said}"
    );
    let output = town.run("roles", &["--json", "--mapping", "ifc-mapping.json"]);
    assert_eq!(output.status.code(), Some(4));
    let told: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(told["roles"].as_array().unwrap().len(), 2);
    assert!(told["roles"].to_string().contains("\"stated\":false"));
    assert!(told.get("objects").is_none(), "only when asked for");
    let output = town.run(
        "roles",
        &["--json", "--objects", "--mapping", "ifc-mapping.json"],
    );
    let told: Value = serde_json::from_slice(&output.stdout).unwrap();
    let building = &told["objects"]["roles"]["v:building"];
    assert_eq!(building["objects"][0]["mapping"], "m:ifc", "{told:#}");
    assert_eq!(building["objects"].as_array().unwrap().len(), 1);
    let kinds = told["objects"]["without_role"].as_array().unwrap();
    assert_eq!(kinds.len(), told["without_role"].as_array().unwrap().len());
}

#[test]
fn a_ruleset_that_uses_a_mapping_is_refused() {
    let town = Town::new("roles-used");
    let mut rules = ruleset();
    rules["definitionPackages"] = json!(["v:town", "m:ifc"]);
    town.write("rules.json", &rules.to_string());
    let output = town.run(
        "check",
        &[
            "--definitions",
            "ifc-mapping.json",
            "--ruleset",
            "rules.json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(said.contains("supplied with the models"), "{said}");
}

/// A role tells the kind of an object where the model leaves it open, and
/// never over what the model says.
#[test]
fn a_role_tells_the_kind_a_proxy_leaves_open() {
    let town = Town::new("roles-kinds");
    let mut words = vocabulary();
    words["roles"]["v:door"] = json!({"id": "v:door", "name": text("Door"), "objectKind": "door"});
    town.write("vocabulary.json", &words.to_string());
    let mut rules = ruleset();
    let rule = &mut rules["root"]["rules"][0];
    rule["applicability"] = json!({"kind": "role", "role": "v:door"});
    rule["parameters"]["requirement"]["value"] = json!({"kind": "isDefined", "operand":
        {"kind": "property", "propertySet": "axioval:measured", "property": "flight_rise"}});
    town.write("rules.json", &rules.to_string());
    // By their GlobalIds: a gate nobody classed, and a wall.
    let project = package(
        "m:project",
        &json!({"mappings": [{"typeSystems": [IFC4_TYPE_SYSTEM], "objects": {
            "0000000000000000000007": {"has": ["v:door"]},
            "0000000000000000000006": {"has": ["v:door"]}}}]}),
    );
    town.write("project.json", &project.to_string());
    let (_, result) = town.check(&["--mapping", "project.json"]);
    let open = result["not_evaluated"].to_string();
    assert!(
        open.contains("stair flights and slabs only, and a role of the object states another kind"),
        "{open}"
    );
    assert!(open.contains("the object is of kind `IFCWALL`"), "{open}");
    let output = town.run("roles", &["--json", "--mapping", "project.json"]);
    let told: Value = serde_json::from_slice(&output.stdout).unwrap();
    let door = told["roles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|count| count["role"] == "v:door" && count["objects"] == 2)
        .unwrap_or_else(|| panic!("{told:#}"));
    // The model says that a wall is no door, and nothing of the proxy.
    let differs = door["other_kind"].as_array().unwrap();
    assert_eq!(differs.len(), 1, "{door:#}");
    assert_eq!(differs[0]["local_id"], "#9");
}

/// A rule selects by a neutral kind without naming a class; what a proxy
/// leaves open is not evaluated, or as a role tells (#704).
#[test]
fn a_rule_selects_every_object_of_a_neutral_kind() {
    let town = Town::new("object-kinds");
    let mut words = vocabulary();
    words["roles"]["v:door"] = json!({"id": "v:door", "name": text("Door"), "objectKind": "door"});
    town.write("vocabulary.json", &words.to_string());
    let mapping = |object: &str| {
        package(
            "m:project",
            &json!({"mappings": [{"typeSystems": [IFC4_TYPE_SYSTEM], "objects": {
                object: {"has": ["v:door"]}}}]}),
        )
        .to_string()
    };
    town.write("gate.json", &mapping("0000000000000000000007"));
    town.write("wall.json", &mapping("0000000000000000000006"));
    let asked = |kind: &str, args: &[&str]| {
        let mut rules = ruleset();
        let rule = &mut rules["root"]["rules"][0];
        rule["applicability"] = json!({"kind": "objectKind", "objectKind": kind});
        rule["parameters"]["requirement"]["value"] =
            json!({"kind": "literal", "value": {"type": "boolean", "value": false}});
        town.write("rules.json", &rules.to_string());
        let (_, result) = town.check(args);
        let ids = |part: &str| -> Vec<String> {
            let outcomes = result[part].as_array().unwrap().iter();
            outcomes.map(|one| one["object_id"].to_string()).collect()
        };
        (ids("findings").len(), ids("not_evaluated").len())
    };
    // The wall and the proxy, and two buildings, which a city model has as
    // bodies; the building of the house is spatial, as the road is.
    assert_eq!(asked("physical", &[]), (4, 0));
    assert_eq!(asked("spatial", &[]), (2, 0));
    assert_eq!(asked("void", &[]), (0, 0));
    // A wall is no door, and nothing tells what the proxy is, but a role.
    assert_eq!(asked("door", &[]), (0, 1));
    assert_eq!(asked("door", &["--mapping", "gate.json"]), (1, 0));
    assert_eq!(asked("door", &["--mapping", "wall.json"]), (0, 1));
    let neutral = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(&town.0)
        .args(["validate", "--neutral", "--definitions", "vocabulary.json"])
        .args(["--ruleset", "rules.json"])
        .output()
        .unwrap();
    assert!(neutral.status.success(), "{neutral:?}");
}

/// Two roles stating different kinds leave the kind of a proxy open (#698).
#[test]
fn roles_that_disagree_on_a_kind_tell_none() {
    let town = Town::new("roles-disagree");
    let mut words = vocabulary();
    words["roles"]["v:door"] = json!({"id": "v:door", "name": text("Door"), "objectKind": "door"});
    words["roles"]["v:window"] =
        json!({"id": "v:window", "name": text("Window"), "objectKind": "window"});
    town.write("vocabulary.json", &words.to_string());
    let mut rules = ruleset();
    let rule = &mut rules["root"]["rules"][0];
    rule["applicability"] = json!({"kind": "objectKind", "objectKind": "door"});
    rule["parameters"]["requirement"]["value"] =
        json!({"kind": "literal", "value": {"type": "boolean", "value": false}});
    town.write("rules.json", &rules.to_string());
    for (has, open) in [(vec!["v:door"], 0), (vec!["v:door", "v:window"], 1)] {
        let project = package(
            "m:project",
            &json!({"mappings": [{"typeSystems": [IFC4_TYPE_SYSTEM], "objects": {
                "0000000000000000000007": {"has": has}}}]}),
        );
        town.write("project.json", &project.to_string());
        let (_, result) = town.check(&["--mapping", "project.json"]);
        assert_eq!(result["not_evaluated"].as_array().unwrap().len(), open);
        assert_eq!(result["findings"].as_array().unwrap().len(), 1 - open);
    }
}

/// The result is the same on any number of threads (#693).
#[test]
fn roles_are_told_alike_on_any_number_of_threads() {
    let town = Town::new("roles-threads");
    let on = |threads: &str| town.check(&[&BOTH[..], &["--threads", threads]].concat());
    let alone = on("1");
    assert_eq!(on("2"), alone);
    assert_eq!(on("7"), alone);
}

/// A model that never states what a role rests on does not pass for one
/// without such objects (#708).
#[test]
fn a_mark_no_model_states_is_told() {
    let town = Town::new("roles-silent");
    let mut mapping: Value =
        serde_json::from_str(&std::fs::read_to_string(town.0.join("ifc-mapping.json")).unwrap())
            .unwrap();
    let building = mapping["mappings"][0]["roles"]["v:building"]["selector"].take();
    mapping["mappings"][0]["roles"]["v:building"]["selector"] = json!({"kind": "allOf",
        "operands": [building, {"kind": "propertyPattern", "propertyPattern": "Listed",
            "matched": "any", "operator": "equals",
            "value": {"type": "boolean", "value": true}}]});
    town.write("ifc-mapping.json", &mapping.to_string());
    let (code, result) = town.check(&BOTH);
    assert_eq!(result["not_evaluated"].as_array().unwrap().len(), 1);
    // The tower is a finding.
    assert_eq!(code, Some(3), "{result:#}");

    let output = town.run("roles", &[&BOTH[..], &["--objects"]].concat());
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(said.contains("1 object(s) are taken not to have it, since the model does not say"));
    assert!(said.contains("#4 is taken not to have it"), "{said}");
    assert_eq!(output.status.code(), Some(4), "{said}");
    town.check(&[&BOTH[..], &["--html", "report.html"]].concat());
    let page = std::fs::read_to_string(town.0.join("report.html")).unwrap();
    assert!(page.contains("Model does not say"));
}

#[test]
fn the_report_for_people_tells_what_each_role_found() {
    let town = Town::new("roles-html");
    let args = [
        "--mapping",
        "ifc-mapping.json",
        "--html",
        "report.html",
        "--xlsx",
        "report.xlsx",
    ];
    town.check(&args);
    let page = std::fs::read_to_string(town.0.join("report.html")).unwrap();
    for part in [
        "<h3>Roles</h3>",
        "Building</bdi>",
        "no mapping states it",
        "Mappings",
        "m:ifc",
    ] {
        assert!(page.contains(part), "no {part}");
    }
    assert!(town.0.join("report.xlsx").exists());
    town.check(&[&args[..], &["--locale", "de"]].concat());
    let page = std::fs::read_to_string(town.0.join("report.html")).unwrap();
    for part in [
        "<h3>Rollen</h3>",
        "keine Zuordnung gibt sie an",
        "Zuordnungen",
    ] {
        assert!(page.contains(part), "no {part}");
    }
}

/// `validate` tells where a ruleset names a format's own words (#697).
#[test]
fn a_ruleset_that_names_a_formats_words_is_told_where() {
    let town = Town::new("roles-neutral");
    let validate = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&town.0)
            .args([
                "validate",
                "--definitions",
                "vocabulary.json",
                "--ruleset",
                "rules.json",
            ])
            .args(args)
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).into_owned(),
        )
    };
    assert_eq!(validate(&["--neutral"]), (Some(0), String::new()));

    let mut words = vocabulary();
    words["objectTypes"] = json!({"v:wall": {"id": "v:wall", "name": text("Wall"),
        "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": "IfcWall"}]}});
    town.write("vocabulary.json", &words.to_string());
    let mut rules = ruleset();
    let rule = &mut rules["root"]["rules"][0];
    rule["applicability"] = json!({"kind": "related", "path": ["IfcRelVoidsElement:backward"],
        "selector": {"kind": "entityType", "objectType": "v:wall"}});
    rule["parameters"]["requirement"]["value"] = json!({"kind": "isDefined", "operand":
        {"kind": "property", "propertySet": "axioval:measured",
         "property": "distance;to=IfcSlab,IfcWall"}});
    town.write("rules.json", &rules.to_string());
    let (status, said) = validate(&[]);
    assert_eq!(status, Some(0), "{said}");
    for part in [
        "warning: storeys: `IfcRelVoidsElement` is a relationship of a format; every source \
         answers `axioval:relationship.voids` (/root/rules/0/applicability/path/0)",
        "`distance` takes `to` as the class `IfcSlab` of a format",
        "warning: the rules select by `v:wall`, which `v:town` binds to IfcWall; a role",
    ] {
        assert!(said.contains(part), "no {part} in:\n{said}");
    }
    let (status, said) = validate(&["--neutral"]);
    assert_eq!(status, Some(3));
    assert!(said.contains("error: storeys:"), "{said}");
    let (_, said) = validate(&["--locale", "de"]);
    assert!(said.contains("ist eine Beziehung eines Formats"), "{said}");
}
