//! `axioval check` of how narrow a way is (#633) end to end through the real
//! binary: corridors of an IFC file with cupboards, columns and doors, held
//! against a table stating widths by the number of people in steps (#632).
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

fn read(file: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap()).unwrap()
}

fn text(value: &str) -> Value {
    json!({"default": value, "translations": {}})
}

/// The spaces of `model` held against `requirement`: the outcome of each by
/// its name, `held`, `broken` or why it is open.
fn outcomes(name: &str, model: &str, requirement: &Value, table: Option<Value>) -> Vec<String> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut definitions = read("definitions.json");
    definitions["objectTypes"]["axioval:example.ifc.space"] = json!({
        "id": "axioval:example.ifc.space", "name": text("IfcSpace"),
        "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": "IfcSpace"}],
        "citations": []});
    let column = |id: &str, kind: &str| {
        json!({"id": id, "name": text(id), "kind": kind, "required": false,
               "unitDimension": if kind == "quantity" { json!("length") } else { Value::Null }})
    };
    let mut parameters = json!({"requirement": {"id": "requirement", "name": text("requirement"),
        "kind": "expression", "required": true}});
    let mut stated = json!({"requirement": {"type": "expression", "value": requirement}});
    if let Some(rows) = table {
        parameters["widths"] = json!({"id": "widths", "name": text("widths"), "kind": "table",
            "required": true, "columns": [column("people", "number"), column("width", "quantity")]});
        stated["widths"] = json!({"type": "table", "value": rows});
    }
    definitions["definitions"]["axioval:example.under-test"] = json!({
        "id": "axioval:example.under-test", "name": text("Under test"),
        "description": text("The capability under test."),
        "capability": "axioval:capability.expression",
        "parameters": parameters, "citations": [], "tags": []});
    let mut ruleset = read("ruleset.json");
    ruleset["schemaVersion"] = json!("0.3.0");
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = stated;
    rule["applicability"]["groups"]["walls"]["selector"] = json!({
        "kind": "entityType", "objectType": "axioval:example.ifc.space", "includeSubtypes": true});
    std::fs::write(dir.join("definitions.json"), definitions.to_string()).unwrap();
    std::fs::write(dir.join("ruleset.json"), ruleset.to_string()).unwrap();
    std::fs::write(dir.join("model.ifc"), model).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(&dir)
        .args(["check", "--model", "model.ifc", "--geometry"])
        .args(["--definitions", "definitions.json"])
        .args(["--ruleset", "ruleset.json", "--report", "result.json"])
        .output()
        .unwrap();
    let report = std::fs::read_to_string(dir.join("result.json"))
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    let result: Value = serde_json::from_str(&report).unwrap();
    let of = |key: &str| result["report"][key].as_array().unwrap().clone();
    let open: Vec<String> = of("not_evaluated")
        .iter()
        .map(|item| item["message"].as_str().unwrap().to_owned())
        .collect();
    let mut found = vec!["broken".to_owned(); of("findings").len()];
    found.extend(open);
    found
}

/// A corridor 12 m by 2 m, a room beside it, and `more`, all turned and far
/// from the origin.
fn model(more: &[(&str, [f64; 2], [f64; 2], f64)], door: Option<f64>) -> String {
    let mut text = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');\n\
         FILE_NAME('m.ifc','2026-12-29T00:00:00',(''),(''),'','','');\n\
         FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
         #8=IFCUNITASSIGNMENT((#6,#7));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
         #10=IFCCARTESIANPOINT((412000.,5653000.,240.));\n\
         #11=IFCDIRECTION((0.8,0.6,0.));\n\
         #12=IFCAXIS2PLACEMENT3D(#10,#4,#11);\n\
         #13=IFCLOCALPLACEMENT($,#12);\n",
    );
    let bodies = [("IFCSPACE", [0.0, 12.0], [0.0, 2.0], 2.5)];
    for (index, (kind, x, y, height)) in bodies.iter().chain(more).enumerate() {
        let id = 100 * (index + 1);
        let tail = if *kind == "IFCSPACE" {
            "$,.ELEMENT.,.INTERNAL.,$"
        } else {
            "$,$"
        };
        writeln!(
            text,
            "#{}=IFCCARTESIANPOINT(({:?},{:?}));\n\
             #{}=IFCAXIS2PLACEMENT2D(#{},$);\n\
             #{}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#{},{:?},{:?});\n\
             #{}=IFCEXTRUDEDAREASOLID(#{},#2,#4,{height:?});\n\
             #{}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{id}={kind}('{id:022}',$,$,$,$,#13,#{},{tail});",
            id + 1,
            f64::midpoint(x[0], x[1]),
            f64::midpoint(y[0], y[1]),
            id + 2,
            id + 1,
            id + 3,
            id + 2,
            x[1] - x[0],
            y[1] - y[0],
            id + 4,
            id + 3,
            id + 5,
            id + 4,
            id + 6,
            id + 5,
            id + 6,
        )
        .unwrap();
    }
    if let Some(at) = door {
        // A door in the corridor's long side, opening into it.
        writeln!(
            text,
            "#9001=IFCCARTESIANPOINT(({at:?},0.,0.));\n\
             #9002=IFCAXIS2PLACEMENT3D(#9001,$,$);\n\
             #9003=IFCLOCALPLACEMENT(#13,#9002);\n\
             #9000=IFCDOOR('0000000000000000009000',$,$,$,$,#9003,$,$,2.1,0.9,.DOOR.,\
             .SINGLE_SWING_LEFT.,$);"
        )
        .unwrap();
    }
    text + "ENDSEC;\nEND-ISO-10303-21;\n"
}

fn measured(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "axioval:measured", "property": name})
}

fn metres(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m"}})
}

fn compared(operator: &str, left: &Value, right: &Value) -> Value {
    json!({"kind": "compare", "operator": operator, "left": left, "right": right})
}

const WIDTH: &str = "narrowest_width;band_to=2;on=floor;\
                     obstacles=IfcColumn,IfcBuildingElementProxy;open_doors=IfcDoor";

fn at_least(width: f64) -> Value {
    compared("greaterThanOrEquals", &measured(WIDTH), &metres(width))
}

#[test]
fn a_corridor_keeps_its_width_beside_what_stands_in_it() {
    let cupboard = ("IFCBUILDINGELEMENTPROXY", [4.0, 5.0], [0.0, 0.5], 1.8);
    let shelf = ("IFCBUILDINGELEMENTPROXY", [4.0, 5.0], [0.0, 0.5], 0.4);
    let free = model(&[], None);
    let narrowed = model(&[cupboard], None);
    let held: [String; 0] = [];
    // Exactly as wide as asked is wide enough.
    assert_eq!(outcomes("way-free", &free, &at_least(2.0), None), held);
    assert_eq!(
        outcomes("way-free-2", &free, &at_least(2.01), None),
        ["broken"]
    );
    assert_eq!(
        outcomes("way-cupboard", &narrowed, &at_least(1.5), None),
        held
    );
    assert_eq!(
        outcomes("way-cupboard-2", &narrowed, &at_least(1.6), None),
        ["broken"]
    );
    // Low things count from where the band begins.
    let above = compared(
        "greaterThanOrEquals",
        &measured(&format!("{WIDTH};band_from=0.5")),
        &metres(2.0),
    );
    assert_eq!(
        outcomes("way-low", &model(&[shelf], None), &above, None),
        held
    );
}

#[test]
fn a_door_standing_open_takes_its_leaf_from_the_way() {
    let door = model(&[], Some(6.0));
    let held: [String; 0] = [];
    assert_eq!(outcomes("way-door", &door, &at_least(1.05), None), held);
    assert_eq!(
        outcomes("way-door-2", &door, &at_least(1.2), None),
        ["broken"]
    );
}

#[test]
fn a_short_narrow_stretch_may_be_allowed() {
    // No place narrower than 1.6 m longer than 1.2 m, unless bypassed.
    let requirement = json!({"kind": "aggregate", "function": "all",
        "over": {"kind": "measured",
            "name": "narrow_places;below=1.6;band_to=2;on=floor;obstacles=IfcColumn"},
        "value": {"kind": "or", "operands": [
            {"kind": "property", "propertySet": "axioval:member", "property": "bypassed"},
            compared("lessThanOrEquals",
                &json!({"kind": "property", "propertySet": "axioval:member",
                        "property": "length"}),
                &metres(1.2))]}});
    let requirement = json!({"kind": "coalesce", "operands": [requirement,
        {"kind": "literal", "value": {"type": "boolean", "value": true}}]});
    let column = |x: [f64; 2]| ("IFCCOLUMN", x, [0.0, 0.6], 2.5);
    let held: [String; 0] = [];
    let of = |name: &str, x| outcomes(name, &model(&[column(x)], None), &requirement, None);
    assert_eq!(of("way-short", [4.0, 5.2]), held);
    assert_eq!(of("way-long", [4.0, 5.3]), ["broken"]);
}

#[test]
fn the_width_suits_the_number_of_people_in_steps() {
    // Up to 5 people 0.9 m, up to 20 people 1.0 m, up to 200 1.2 m, and
    // 2.4 m for more; the corridor is left 1.1 m wide.
    let row = |people: Option<f64>, width: f64| {
        let mut row = json!({"width": {"type": "quantity", "value": width, "unit": "m"}});
        if let Some(people) = people {
            row["people"] = json!({"type": "number", "value": people});
        }
        row
    };
    let table = json!([
        row(Some(200.0), 1.2),
        row(Some(5.0), 0.9),
        row(None, 2.4),
        row(Some(20.0), 1.0)
    ]);
    let cupboard = ("IFCBUILDINGELEMENTPROXY", [4.0, 5.0], [0.0, 0.9], 1.8);
    let corridor = model(&[cupboard], None);
    for (people, expected) in [(5.0, 0), (20.0, 0), (21.0, 1), (500.0, 1)] {
        let requirement = compared(
            "greaterThanOrEquals",
            &measured(WIDTH),
            &json!({"kind": "lookup", "table": "widths", "column": "width",
                "keys": {"people": {"kind": "literal",
                    "value": {"type": "number", "value": people}}},
                "steps": {"people": "upTo"}}),
        );
        let found = outcomes("way-people", &corridor, &requirement, Some(table.clone()));
        assert_eq!(found, vec!["broken"; expected], "{people}");
    }
}
