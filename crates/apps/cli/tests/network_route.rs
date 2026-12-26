//! `axioval check` of rules over one route through a distribution network
//! (#592) end to end through the real binary: a heater feeding taps through
//! pipes and fittings joined at their ports.
#![allow(missing_docs)]

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use axioval::ifc::IFC4_TYPE_SYSTEM;
use serde_json::{Value, json};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/schema-v0.1.0"
);

/// A capability's full parameter signature as the registry declares it.
fn registry_signature(capability: &str) -> Value {
    let registry = axioval::default_registry().unwrap();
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

/// The kinds of element the model holds, by the end of their identity.
const KINDS: [(&str, &str); 4] = [
    ("heater", "IfcBoiler"),
    ("pipe", "IfcPipeSegment"),
    ("fitting", "IfcPipeFitting"),
    ("tap", "IfcSanitaryTerminal"),
];

fn property(set: &str, name: &str) -> Value {
    json!({"kind": "property", "propertySet": set, "property": name})
}

fn number(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "number", "value": value}})
}

fn binary(kind: &str, left: &Value, right: &Value) -> Value {
    json!({"kind": kind, "left": left, "right": right})
}

/// Every heater of `model` checked against `requirement`, the ruleset
/// deriving `values`: the saved report, or why it did not compile.
fn check(
    name: &str,
    model: &str,
    requirement: &Value,
    message: &str,
    values: &Value,
) -> Result<Value, String> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    let bound = |id: &str, name: &str| {
        json!({
            "id": id,
            "name": {"default": name, "translations": {}},
            "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": name}],
            "citations": [],
        })
    };
    for (id, name) in KINDS {
        let id = format!("axioval:example.ifc.{id}");
        definitions["objectTypes"][&id] = bound(&id, name);
    }
    definitions["propertySets"]["t:Pipe"] = bound("t:Pipe", "Pipe");
    for name in ["Bore", "Run"] {
        let id = format!("t:{name}");
        definitions["properties"][&id] = bound(&id, name);
        definitions["properties"][&id]["valueKind"] = json!("quantity");
        definitions["properties"][&id]["unitDimension"] = json!("length");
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
    ruleset["schemaVersion"] = json!("0.2.0");
    ruleset["values"] = values.clone();
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = json!({
        "requirement": {"type": "expression", "value": requirement},
        "message": {"type": "string", "value": message},
    });
    rule["applicability"]["groups"]["walls"]["selector"] = json!({
        "kind": "entityType", "objectType": "axioval:example.ifc.heater", "includeSubtypes": true});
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
    let result = std::fs::read_to_string(dir.join("result.json"))
        .map_err(|_| String::from_utf8_lossy(&output.stderr).into_owned())?;
    let result: Value = serde_json::from_str(&result).unwrap();
    Ok(result["report"].clone())
}

/// Heater #10, pipes #20 (4 m), #21 (3 m) to tap #40 and #22 (8 m) to tap
/// #41 behind elbow #31, all but the last of 16 mm bore and that of 20 mm;
/// #30 is the tee between. The elbow's outlet states `elbow`.
fn model(elbow: &str) -> String {
    let mut data = String::from(
        "#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,#3);\n\
         #2=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
         #3=IFCUNITASSIGNMENT((#2));\n\
         #10=IFCBOILER('0000000000000000000010',$,'Heater',$,$,$,$,$,.WATER.);\n\
         #20=IFCPIPESEGMENT('0000000000000000000020',$,'P0',$,$,$,$,$,.RIGIDSEGMENT.);\n\
         #21=IFCPIPESEGMENT('0000000000000000000021',$,'P1',$,$,$,$,$,.RIGIDSEGMENT.);\n\
         #22=IFCPIPESEGMENT('0000000000000000000022',$,'P2',$,$,$,$,$,.RIGIDSEGMENT.);\n\
         #30=IFCPIPEFITTING('0000000000000000000030',$,'Tee',$,$,$,$,$,.JUNCTION.);\n\
         #31=IFCPIPEFITTING('0000000000000000000031',$,'Elbow',$,$,$,$,$,.BEND.);\n\
         #40=IFCSANITARYTERMINAL('0000000000000000000040',$,'Near',$,$,$,$,$,.SINK.);\n\
         #41=IFCSANITARYTERMINAL('0000000000000000000041',$,'Far',$,$,$,$,$,.SHOWER.);\n",
    );
    let links = [
        (10, 20, "SOURCE"),
        (20, 30, "SOURCE"),
        (30, 21, "SOURCE"),
        (21, 40, "SOURCE"),
        (30, 31, "SOURCE"),
        (31, 22, elbow),
        (22, 41, "SOURCE"),
    ];
    for (index, (from, to, outlet)) in links.into_iter().enumerate() {
        let port = 100 + 2 * index;
        for (port, element, flow) in [(port, from, outlet), (port + 1, to, "SINK")] {
            writeln!(
                data,
                "#{port}=IFCDISTRIBUTIONPORT('{port:022}',$,$,$,$,$,$,.{flow}.,.PIPE.,.DOMESTICHOTWATER.);\n\
                 #{nest}=IFCRELNESTS('{nest:022}',$,$,$,#{element},(#{port}));",
                nest = port + 1000,
            )
            .unwrap();
        }
        writeln!(
            data,
            "#{id}=IFCRELCONNECTSPORTS('{id:022}',$,$,$,#{port},#{next},$);",
            id = 2000 + index,
            next = port + 1,
        )
        .unwrap();
    }
    for (pipe, bore, run) in [(20, 16.0, 4000.0), (21, 16.0, 3000.0), (22, 20.0, 8000.0)] {
        let [first, second, set, relation] = [3000, 3100, 3200, 3300].map(|base| base + pipe);
        writeln!(
            data,
            "#{first}=IFCPROPERTYSINGLEVALUE('Bore',$,IFCPOSITIVELENGTHMEASURE({bore:.1}),$);\n\
             #{second}=IFCPROPERTYSINGLEVALUE('Run',$,IFCPOSITIVELENGTHMEASURE({run:.1}),$);\n\
             #{set}=IFCPROPERTYSET('{set:022}',$,'Pipe',$,(#{first},#{second}));\n\
             #{relation}=IFCRELDEFINESBYPROPERTIES('{relation:022}',$,$,$,(#{pipe}),#{set});",
        )
        .unwrap();
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

/// The water a pipe holds, `π/4 · bore² · run`, as a value of the ruleset.
fn water() -> Value {
    let bore = property("t:Pipe", "t:Bore");
    json!({"water": {
        "name": {"default": "Water content", "translations": {}},
        "expression": binary(
            "multiply",
            &number(std::f64::consts::FRAC_PI_4),
            &binary("multiply", &binary("multiply", &bore, &bore), &property("t:Pipe", "t:Run")),
        ),
    }})
}

/// `value` at most `limit` of `unit`.
fn at_most(value: &str, limit: f64, unit: Option<&str>) -> Value {
    let right = unit.map_or_else(
        || number(limit),
        |unit| json!({"kind": "literal", "value": {"type": "quantity", "value": limit, "unit": unit}}),
    );
    let mut left = property("axioval:measured", value);
    left["label"] = json!("value");
    json!({"kind": "compare", "operator": "lessThanOrEquals", "left": left, "right": right})
}

/// Whether the one heater passes, fails or is left open, with the message.
fn verdict(report: &Value) -> (&'static str, String) {
    let list = |name: &str| report[name].as_array().cloned().unwrap_or_default();
    let (findings, open) = (list("findings"), list("not_evaluated"));
    let message = |of: &Value| of["message"].as_str().unwrap().to_owned();
    match (&findings[..], &open[..]) {
        ([], []) => ("passes", String::new()),
        ([finding], []) => ("fails", message(finding)),
        ([], [outcome]) => ("open", message(outcome)),
        _ => panic!("{report:#}"),
    }
}

const WATER: &str =
    "network_volume;elements=IfcPipeSegment;to=IfcSanitaryTerminal;value=axioval:value/water";

#[test]
fn the_water_to_the_farthest_tap_is_bounded() {
    // 4 m of 16 mm and 8 m of 20 mm: 0.8042… l and 2.5132… l.
    for (limit, expected) in [(3.32, "passes"), (3.31, "fails")] {
        let report = check(
            "network-litres",
            &model("SOURCE"),
            &at_most(WATER, limit, Some("l")),
            "{value}",
            &water(),
        )
        .unwrap();
        let (found, message) = verdict(&report);
        assert_eq!(found, expected, "{report:#}");
        if found == "fails" {
            assert!(message.starts_with("0.00331752"), "{message}");
            // Its evidence names the route.
            let evidence = report["findings"][0]["evidence"].to_string();
            let route = ["#20", "#30", "#31", "#22"].map(|id| format!("ifc-step:model.ifc/{id}"));
            assert!(
                evidence.contains(&format!("#41;via={}", route.join(","))),
                "{evidence}"
            );
        }
    }
}

#[test]
fn a_run_is_bounded_by_its_length_and_its_fittings() {
    let run = "network_length;elements=IfcPipeSegment;to=IfcSanitaryTerminal;value=t:Pipe/t:Run";
    let fittings = "network_count;elements=IfcPipeFitting;to=IfcSanitaryTerminal";
    for (value, limit, unit, expected) in [
        (run, 12.0, Some("m"), "passes"),
        (run, 11.9, Some("m"), "fails"),
        (fittings, 2.0, None, "passes"),
        (fittings, 1.0, None, "fails"),
    ] {
        let requirement = at_most(value, limit, unit);
        let report = check(
            "network-run",
            &model("SOURCE"),
            &requirement,
            "{value}",
            &json!({}),
        )
        .unwrap();
        assert_eq!(verdict(&report).0, expected, "{value} {limit}: {report:#}");
    }
    // A shower behind an elbow that may pass flow either way: the near tap
    // is 7 m away, the far one perhaps reached over 12 m.
    for (limit, expected) in [(12.0, "passes"), (11.9, "open"), (6.9, "fails")] {
        let requirement = at_most(run, limit, Some("m"));
        let report = check(
            "network-run-undecided",
            &model("SOURCEANDSINK"),
            &requirement,
            "{value}",
            &json!({}),
        )
        .unwrap();
        assert_eq!(verdict(&report).0, expected, "{limit}: {report:#}");
    }
}

/// The longest route of a list relates the tap and the elements on the way.
#[test]
fn the_longest_route_is_shown_by_its_elements() {
    let list = "network_routes;elements=IfcPipeSegment;to=IfcSanitaryTerminal;value=t:Pipe/t:Run";
    let length = property("axioval:member", "length");
    let requirement = json!({"kind": "compare", "operator": "lessThanOrEquals",
        "left": {"kind": "argmax", "over": {"kind": "measured", "name": list},
                 "by": length, "value": length, "label": "value"},
        "right": {"kind": "literal", "value": {"type": "quantity", "value": 10.0, "unit": "m"}}});
    let report = check(
        "network-routes",
        &model("SOURCE"),
        &requirement,
        "{value}",
        &json!({}),
    )
    .unwrap();
    assert_eq!(verdict(&report), ("fails", "12 m".to_owned()), "{report:#}");
    let mut related: Vec<&str> = report["findings"][0]["related"]
        .as_array()
        .unwrap()
        .iter()
        .map(|object| object["local_id"].as_str().unwrap())
        .collect();
    related.sort_unstable();
    assert_eq!(related, ["#20", "#22", "#30", "#31", "#41"]);
}

/// A value reading itself along a route would never end: refused.
#[test]
fn a_value_summing_itself_along_a_route_is_refused() {
    let itself = json!({"water": {
        "name": {"default": "Water content", "translations": {}},
        "expression": property("axioval:measured", WATER),
    }});
    let why = check(
        "network-itself",
        &model("SOURCE"),
        &at_most(WATER, 1.0, Some("l")),
        "{value}",
        &itself,
    )
    .unwrap_err();
    assert!(why.contains("water"), "{why}");
}
