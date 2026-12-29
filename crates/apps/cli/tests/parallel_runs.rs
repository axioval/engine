//! How far reinforcing bars run side by side, end to end through the real
//! binary (#601).
#![allow(missing_docs)]

use std::path::Path;
use std::process::Command;

use axioval::ifc::{IFC2X3_TYPE_SYSTEM, IFC4_TYPE_SYSTEM, IFC4X3_TYPE_SYSTEM};
use serde_json::{Value, json};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/schema-v0.1.0"
);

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

/// Every bar of `model` checked against `requirement`: the bars flagged and
/// those left open, with why.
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
    definitions["objectTypes"]["axioval:example.ifc.bar"] = json!({
        "id": "axioval:example.ifc.bar",
        "name": {"default": "IfcReinforcingBar", "translations": {}},
        "externalNames": named("IfcReinforcingBar"),
        "citations": [],
    });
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
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = json!({"requirement": {"type": "expression", "value": requirement}});
    rule["applicability"]["groups"]["walls"]["selector"] = json!({
        "kind": "entityType", "objectType": "axioval:example.ifc.bar", "includeSubtypes": true});
    std::fs::write(dir.join("definitions.json"), definitions.to_string()).unwrap();
    std::fs::write(dir.join("ruleset.json"), ruleset.to_string()).unwrap();
    std::fs::write(dir.join("model.ifc"), model).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(&dir)
        .args(["check", "--model", "model.ifc"])
        .args(["--definitions", "definitions.json"])
        .args([
            "--ruleset",
            "ruleset.json",
            "--geometry",
            "--report",
            "result.json",
        ])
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

/// A model of 16 mm bars #100, #200, … each with the body its item, whose
/// last instance is `N` + 9, is.
fn model(bars: &[String]) -> String {
    use std::fmt::Write as _;
    let mut data = String::from(
        "#1=IFCCARTESIANPOINT((0.,0.,0.));\n#2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCLOCALPLACEMENT($,#2);\n\
         #4=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #5=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n#6=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
         #7=IFCUNITASSIGNMENT((#5,#6));\n\
         #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#4),#7);\n",
    );
    for (index, item) in bars.iter().enumerate() {
        let n = 100 * (index + 1);
        let item = item.replace('@', &(n / 10).to_string());
        write!(
            data,
            "{item}\
             #{a}=IFCSHAPEREPRESENTATION(#4,'Body','AdvancedSweptSolid',(#{b}));\n\
             #{c}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{a}));\n\
             #{n}=IFCREINFORCINGBAR('{n:022}',$,'B{n}',$,$,#3,#{c},$,$,0.016,0.0002,$,$,$);\n",
            a = n + 1,
            b = n + 9,
            c = n + 2,
        )
        .unwrap();
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

type P3 = [f64; 3];

fn list(points: &[P3]) -> String {
    let points: Vec<String> = points
        .iter()
        .map(|[x, y, z]| format!("({x:?},{y:?},{z:?})"))
        .collect();
    points.join(",")
}

/// A bar along a line through `points`, drawn as a swept disk.
fn swept(points: &[P3]) -> String {
    format!(
        "#@3=IFCCARTESIANPOINTLIST3D(({}),$);\n\
         #@4=IFCINDEXEDPOLYCURVE(#@3,$,.F.);\n\
         #@9=IFCSWEPTDISKSOLID(#@4,0.008,$,$,$);\n",
        list(points)
    )
}

/// The same with its middle point on a round bend of the two legs.
fn bent(points: &[P3]) -> String {
    format!(
        "#@3=IFCCARTESIANPOINTLIST3D(({}),$);\n\
         #@4=IFCINDEXEDPOLYCURVE(#@3,(IFCLINEINDEX((1,2)),IFCARCINDEX((2,3,4)),IFCLINEINDEX((4,5))),.F.);\n\
         #@9=IFCSWEPTDISKSOLID(#@4,0.008,$,$,$);\n",
        list(points)
    )
}

/// A bar upright from `foot`, drawn as an extruded circle.
fn extruded([x, y, z]: P3, length: f64) -> String {
    format!(
        "#@3=IFCCARTESIANPOINT(({x:?},{y:?},{z:?}));\n\
         #@4=IFCAXIS2PLACEMENT3D(#@3,$,$);\n\
         #@5=IFCCIRCLEPROFILEDEF(.AREA.,$,$,0.008);\n\
         #@6=IFCDIRECTION((0.,0.,1.));\n\
         #@9=IFCEXTRUDEDAREASOLID(#@5,#@4,#@6,{length:?});\n"
    )
}

const RUNS: &str = "parallel_runs;with=IfcReinforcingBar;distance=0.1";

/// Whether some bar laps the checked one by at least `metres`.
fn lapped(metres: f64) -> Value {
    json!({"kind": "aggregate", "function": "any",
           "over": {"kind": "measured", "name": RUNS},
           "value": {"kind": "compare", "operator": "greaterThanOrEquals",
                     "left": {"kind": "property", "propertySet": "axioval:member",
                              "property": "overlap"},
                     "right": {"kind": "literal",
                               "value": {"type": "quantity", "value": metres, "unit": "m"}}}})
}

#[test]
fn bars_lap_by_the_length_they_run_side_by_side() {
    // Lying, inclined and standing: each pair laps 0.8 m, 20 mm apart.
    let slope = |t: f64, y: f64| [0.6 * t, y, 0.8 * t];
    let pairs = [
        [
            swept(&[[0.0, 0.0, 0.0], [5.0, 0.0, 0.0]]),
            swept(&[[9.0, 0.02, 0.0], [4.2, 0.02, 0.0]]),
        ],
        [
            swept(&[slope(0.0, 0.0), slope(5.0, 0.0)]),
            swept(&[slope(4.2, 0.02), slope(9.0, 0.02)]),
        ],
        [
            extruded([0.0, 0.0, 0.0], 3.0),
            extruded([0.02, 0.0, 2.2], 3.0),
        ],
    ];
    for (index, pair) in pairs.iter().enumerate() {
        let name = format!("runs-straight-{index}");
        let model = model(pair);
        assert_eq!(check(&name, &model, &lapped(0.799)), (vec![], vec![]));
        let (flagged, open) = check(&name, &model, &lapped(0.801));
        assert_eq!((flagged.len(), open.len()), (2, 0), "{index}: {open:?}");
    }
}

#[test]
fn bars_end_to_end_apart_and_bent_are_told_apart() {
    let bar = swept(&[[0.0, 0.0, 0.0], [5.0, 0.0, 0.0]]);
    let met = model(&[bar.clone(), swept(&[[5.0, 0.0, 0.0], [9.0, 0.0, 0.0]])]);
    // End to end they are listed with no overlap; apart, not at all.
    let listed = json!({"kind": "compare", "operator": "greaterThan",
        "left": {"kind": "aggregate", "function": "count",
                 "over": {"kind": "measured", "name": RUNS}},
        "right": {"kind": "literal", "value": {"type": "integer", "value": 0}}});
    assert_eq!(check("runs-met", &met, &listed), (vec![], vec![]));
    assert_eq!(check("runs-met", &met, &lapped(0.001)).0.len(), 2);
    let away = model(&[bar, swept(&[[4.2, 0.2, 0.0], [9.0, 0.2, 0.0]])]);
    assert_eq!(check("runs-away", &away, &listed).0.len(), 2);
    // A bar bent up with a radius of 0.1 m, lapping an upright one from
    // 0.4 m to its end at 1 m.
    let (c, s) = (0.1 * 0.5_f64.sqrt(), 0.1 * (1.0 - 0.5_f64.sqrt()));
    let hook = bent(&[
        [0.0, 0.0, 0.0],
        [1.9, 0.0, 0.0],
        [1.9 + c, 0.0, s],
        [2.0, 0.0, 0.1],
        [2.0, 0.0, 1.0],
    ]);
    let hooked = model(&[hook, extruded([2.03, 0.0, 0.4], 2.0)]);
    assert_eq!(
        check("runs-bent", &hooked, &lapped(0.599)),
        (vec![], vec![])
    );
    assert_eq!(check("runs-bent", &hooked, &lapped(0.601)).0.len(), 2);
}

/// A bar whose axis no item states leaves open what lies near it, and only
/// that.
#[test]
fn a_bar_without_a_known_axis_leaves_its_neighbours_open() {
    // Only its faces are stated.
    let block = "#@3=IFCCARTESIANPOINTLIST3D(((-0.008,-0.008,0.),(0.008,-0.008,0.),\
                 (0.008,0.008,0.),(-0.008,0.008,0.),(-0.008,-0.008,3.),(0.008,-0.008,3.),\
                 (0.008,0.008,3.),(-0.008,0.008,3.)));\n\
                 #@9=IFCTRIANGULATEDFACESET(#@3,$,$,((1,3,2),(1,4,3),(5,6,7),(5,7,8),(1,2,6),\
                 (1,6,5),(2,3,7),(2,7,6),(3,4,8),(3,8,7),(4,1,5),(4,5,8)),$);\n"
        .to_owned();
    let model = model(&[
        block,
        extruded([0.05, 0.0, 0.0], 3.0),
        extruded([5.0, 0.0, 0.0], 3.0),
    ]);
    let (flagged, open) = check("runs-unknown", &model, &lapped(0.8));
    assert_eq!(flagged, ["#300"], "{open:?}");
    let ids: Vec<&str> = open.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["#100", "#200"], "{open:?}");
    assert!(
        open[1]
            .1
            .contains("neither a swept disk nor an extruded section"),
        "{open:?}"
    );
}
