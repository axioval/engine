//! When tasks take place, read from the model and compared along their
//! sequence, end to end through the real binary (#602).
#![allow(missing_docs)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use axioval::ifc::{IFC2X3_TYPE_SYSTEM, IFC4_TYPE_SYSTEM, IFC4X3_TYPE_SYSTEM};
use serde_json::{Value, json};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/schema-v0.1.0"
);

const FACTS: [(&str, &str); 7] = [
    ("ScheduledStart", "date"),
    ("ScheduledFinish", "date"),
    ("ScheduledDuration", "number"),
    ("ActualStart", "date"),
    ("ActualFinish", "date"),
    ("ActualDuration", "number"),
    ("Completion", "number"),
];

fn registry_signature(capability: &str) -> Value {
    let registry =
        axioval::rules::register_builtins(axioval::engine::CapabilityRegistry::new()).unwrap();
    registry
        .get(capability)
        .unwrap()
        .parameters()
        .into_iter()
        .map(|parameter| {
            let id = parameter.name.clone();
            let declared = json!({"id": id, "name": {"default": id, "translations": {}},
                       "kind": parameter.parameter_type.package_kind(),
                       "required": parameter.required, "allowedValues": [], "citations": []});
            (id, declared)
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// Every task of `model` checked against `requirement`: the tasks flagged
/// and those left open, with why.
fn check(name: &str, model: &str, requirement: &Value) -> (Vec<String>, Vec<(String, String)>) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    let systems = [IFC2X3_TYPE_SYSTEM, IFC4_TYPE_SYSTEM, IFC4X3_TYPE_SYSTEM];
    let named =
        |name: &str| json!(systems.map(|system| json!({"typeSystem": system, "name": name})));
    definitions["objectTypes"]["axioval:example.ifc.task"] = json!({
        "id": "axioval:example.ifc.task",
        "name": {"default": "IfcTask", "translations": {}},
        "externalNames": named("IfcTask"),
        "citations": [],
    });
    for (fact, kind) in FACTS {
        let id = format!("axioval:example.{fact}");
        definitions["properties"][&id] = json!({
            "id": id, "name": {"default": fact, "translations": {}},
            "valueKind": kind, "externalNames": named(fact), "citations": [],
        });
    }
    let capability = "axioval:capability.expression";
    definitions["definitions"]["axioval:example.under-test"] = json!({
        "id": "axioval:example.under-test",
        "name": {"default": "Under test", "translations": {}},
        "description": {"default": "The capability under test.", "translations": {}},
        "capability": capability,
        "parameters": registry_signature(capability),
        "citations": [],
        "tags": [],
    });
    let mut ruleset = read("ruleset.json");
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = json!({"requirement": {"type": "expression", "value": requirement}});
    rule["applicability"]["groups"]["walls"]["selector"] = json!({
        "kind": "entityType", "objectType": "axioval:example.ifc.task", "includeSubtypes": true});
    std::fs::write(dir.join("definitions.json"), definitions.to_string()).unwrap();
    std::fs::write(dir.join("ruleset.json"), ruleset.to_string()).unwrap();
    std::fs::write(dir.join("model.ifc"), model).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(&dir)
        .args(["check", "--model", "model.ifc"])
        .args(["--definitions", "definitions.json"])
        .args(["--ruleset", "ruleset.json", "--report", "result.json"])
        .output()
        .unwrap();
    let text = std::fs::read_to_string(dir.join("result.json"))
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let report = serde_json::from_str::<Value>(&text).unwrap()["report"].clone();
    let of = |item: &Value| {
        item["object_id"]["local_id"]
            .as_str()
            .unwrap_or("-")
            .to_owned()
    };
    let list = |name: &str| report[name].as_array().cloned().unwrap_or_default();
    let mut found: Vec<String> = list("findings").iter().map(of).collect();
    found.sort();
    let open = list("not_evaluated")
        .iter()
        .map(|item| (of(item), item["message"].as_str().unwrap().to_owned()))
        .collect();
    (found, open)
}

/// Formwork #10 (1 to 5 March, done), concrete #20 (6 to 8 March), an early
/// curing #30 (7 March on, before the concrete ends) and #40 without dates,
/// each after the one before it.
fn model(release: &str) -> String {
    let old = release == "IFC2X3";
    let oh = if old { "#5" } else { "$" };
    let mut data = format!(
        "#1=IFCPERSON($,'D','J',$,$,$,$,$);\n#2=IFCORGANIZATION($,'F',$,$,$);\n\
         #3=IFCPERSONANDORGANIZATION(#1,#2,$);\n#4=IFCAPPLICATION(#2,'1','A','A');\n\
         #5=IFCOWNERHISTORY(#3,#4,$,.ADDED.,$,$,$,0);\n\
         #6=IFCPROJECT('0000000000000000000006',{oh},'P',$,$,$,$,$,$);\n"
    );
    let times = [
        (10, "Formwork", Some((1, 5, Some(1.0)))),
        (20, "Concrete", Some((6, 8, None))),
        (30, "Curing", Some((7, 14, None))),
        (40, "Unplanned", None),
    ];
    for (task, name, time) in times {
        if old {
            writeln!(
                data,
                "#{task}=IFCTASK('{task:022}',{oh},'{name}',$,$,'T{task}',$,$,.F.,$);"
            )
            .unwrap();
        } else {
            let time = time.map_or("$".to_owned(), |_| format!("#{}", task + 1));
            writeln!(
                data,
                "#{task}=IFCTASK('{task:022}',{oh},'{name}',$,$,'T{task}',$,$,$,.F.,$,{time},$);"
            )
            .unwrap();
        }
        let Some((start, finish, done)) = time else {
            continue;
        };
        let done = done.map_or("$".to_owned(), |done: f64| format!("{done:?}"));
        if old {
            // 5 days of 86 400 s each, whatever the dates.
            let (control, from, to) = (task + 1, task + 2, task + 3);
            writeln!(
                data,
                "#{from}=IFCCALENDARDATE({start},3,2026);\n#{to}=IFCCALENDARDATE({finish},3,2026);\n\
                 #{control}=IFCSCHEDULETIMECONTROL('{control:022}',{oh},$,$,$,$,$,$,#{from},$,$,$,#{to},432000.,$,$,$,$,$,$,$,$,{done});\n\
                 #{rel}=IFCRELASSIGNSTASKS('{rel:022}',{oh},$,$,(#{task}),$,#90,#{control});",
                rel = task + 4,
            )
            .unwrap();
        } else {
            writeln!(
                data,
                "#{time}=IFCTASKTIME($,$,$,.WORKTIME.,'P5D','2026-03-{start:02}T08:00:00','2026-03-{finish:02}',$,$,$,$,$,$,$,$,$,$,$,$,{done});",
                time = task + 1,
            )
            .unwrap();
        }
    }
    for (rel, before, after) in [(71, 10, 20), (72, 20, 30), (73, 30, 40)] {
        let kind = if old {
            "0.,.FINISH_START."
        } else {
            "$,.FINISH_START.,$"
        };
        writeln!(
            data,
            "#{rel}=IFCRELSEQUENCE('{rel:022}',{oh},$,$,#{before},#{after},{kind});"
        )
        .unwrap();
    }
    if old {
        writeln!(
            data,
            "#90=IFCWORKSCHEDULE('0000000000000000000090',{oh},'S',$,$,'S',#92,$,$,$,$,#92,$,$,$);\n\
             #92=IFCCALENDARDATE(1,1,2026);"
        )
        .unwrap();
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('{release}'));\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

const RELEASES: [&str; 3] = ["IFC2X3", "IFC4", "IFC4X3_ADD2"];

fn fact(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "axioval:task",
           "property": format!("axioval:example.{name}")})
}

fn compare(operator: &str, left: &Value, right: &Value) -> Value {
    json!({"kind": "compare", "operator": operator, "left": left, "right": right})
}

fn literal(kind: &str, value: impl Into<Value>) -> Value {
    json!({"kind": "literal", "value": {"type": kind, "value": value.into()}})
}

/// A rule on a task without dates holds trivially: `value` where it is
/// stated.
fn where_dated(value: &Value) -> Value {
    json!({"kind": "implies",
           "antecedent": {"kind": "isDefined", "operand": fact("ScheduledStart")},
           "consequent": value})
}

#[test]
fn every_task_starts_after_its_predecessor_ends() {
    let mut started = fact("ScheduledStart");
    started["of"] = json!("subject");
    // None ends on or after its start, which the first task meets too.
    let after = where_dated(&json!({"kind": "aggregate", "function": "none",
        "over": {"kind": "path", "path": ["IfcRelSequence:backward"]},
        "value": compare("greaterThanOrEquals", &fact("ScheduledFinish"), &started)}));
    for release in RELEASES {
        let (found, open) = check(&format!("tasks-after-{release}"), &model(release), &after);
        assert_eq!(found, ["#30"], "{release}: {open:?}");
        assert_eq!(open, [], "{release}");
    }
}

#[test]
fn tasks_lie_within_the_milestones_and_state_their_progress() {
    let within = |last: &str| {
        where_dated(&json!({"kind": "and", "operands": [
            compare("greaterThanOrEquals", &fact("ScheduledStart"), &literal("date", "2026-03-01")),
            compare("lessThanOrEquals", &fact("ScheduledFinish"), &literal("date", last)),
        ]}))
    };
    let undated = json!({"kind": "isDefined", "operand": fact("ScheduledStart")});
    let done = json!({"kind": "isDefined", "operand": fact("Completion")});
    let five = where_dated(&compare(
        "equals",
        &fact("ScheduledDuration"),
        &literal("number", 5.0),
    ));
    for release in RELEASES {
        let name = format!("tasks-within-{release}");
        for (requirement, flagged) in [
            (within("2026-03-14"), vec![]),
            (within("2026-03-13"), vec!["#30"]),
            // Without dates, none: absent, not a day zero.
            (undated.clone(), vec!["#40"]),
            (done.clone(), vec!["#20", "#30", "#40"]),
            (five.clone(), vec![]),
        ] {
            let (found, open) = check(&name, &model(release), &requirement);
            assert_eq!(found, flagged, "{release}: {requirement} {open:?}");
            assert_eq!(open, [], "{release}");
        }
    }
    // A month has no fixed number of days.
    let months = model("IFC4").replace("'P5D'", "'P1M'");
    let (_, open) = check("tasks-months", &months, &five);
    assert_eq!(open.len(), 3, "{open:?}");
    assert!(
        open[0].1.contains("no duration of a fixed number of days"),
        "{open:?}"
    );
}
