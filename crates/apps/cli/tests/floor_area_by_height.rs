//! `axioval check` of rules over a space's floor area by clear height (#590)
//! end to end through the real binary: a level room, an attic under a gable
//! roof and one under a round vault, as extruded solids of an IFC file.
#![allow(missing_docs)]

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

/// Every space of `model` checked against `requirement`: the saved result.
fn check(name: &str, model: &str, requirement: &Value) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    definitions["objectTypes"]["axioval:example.ifc.space"] = json!({
        "id": "axioval:example.ifc.space",
        "name": {"default": "IfcSpace", "translations": {}},
        "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": "IfcSpace"}],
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
    let text = std::fs::read_to_string(dir.join("result.json"))
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    serde_json::from_str(&text).unwrap()
}

/// A space extruded 10 m along x from `profile`, an IFC curve `#first + 1`
/// in the plane of y and z.
fn space(first: u32, name: &str, profile: &str) -> String {
    let [area, solid, shape, definition] = [2, 3, 4, 5].map(|offset| first + offset);
    format!(
        "{profile}#{area}=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{curve});\n\
         #{solid}=IFCEXTRUDEDAREASOLID(#{area},#12,#4,10.);\n\
         #{shape}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{solid}));\n\
         #{definition}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}));\n\
         #{first}=IFCSPACE('{first:022}',$,'{name}',$,$,#3,#{definition},$,.ELEMENT.,$,$);\n",
        curve = first + 1,
    )
}

/// The polyline `#first + 1` through `points`.
fn polyline(first: u32, points: &[[f64; 2]]) -> String {
    use std::fmt::Write as _;
    let mut text = String::new();
    let mut names = Vec::new();
    for (k, [y, z]) in points.iter().enumerate() {
        let name = first + 10 + u32::try_from(k).unwrap();
        writeln!(text, "#{name}=IFCCARTESIANPOINT(({y:.3},{z:.3}));").unwrap();
        names.push(format!("#{name}"));
    }
    names.push(names[0].clone());
    writeln!(text, "#{}=IFCPOLYLINE(({}));", first + 1, names.join(",")).unwrap();
    text
}

/// A level room 4 m wide and 2.4 m high, an attic 8 m wide and 3 m high at
/// its ridge, and a half cylinder of 3 m radius lying on its flat side.
fn model() -> String {
    let room = polyline(100, &[[0.0, 0.0], [4.0, 0.0], [4.0, 2.4], [0.0, 2.4]]);
    let attic = polyline(200, &[[0.0, 0.0], [8.0, 0.0], [4.0, 3.0]]);
    let vault = "#310=IFCCARTESIANPOINTLIST2D(((0.,0.),(6.,0.),(3.,3.)));\n\
                 #301=IFCINDEXEDPOLYCURVE(#310,(IFCLINEINDEX((1,2)),IFCARCINDEX((2,3,1))),.F.);\n";
    let spaces = [
        space(100, "room", &room),
        space(200, "attic", &attic),
        space(300, "vault", vault),
    ]
    .concat();
    // The profile's x is the model's y and its y the model's z.
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCLOCALPLACEMENT($,#2);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCUNITASSIGNMENT((#6));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#7);\n\
         #10=IFCDIRECTION((1.,0.,0.));\n\
         #11=IFCDIRECTION((0.,1.,0.));\n\
         #12=IFCAXIS2PLACEMENT3D(#1,#10,#11);\n\
         {spaces}\
         ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

fn measured(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "axioval:measured", "property": name})
}

fn number(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "number", "value": value}})
}

fn area(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m2"}})
}

fn binary(kind: &str, left: &Value, right: &Value) -> Value {
    json!({"kind": kind, "left": left, "right": right})
}

fn at_least(left: &Value, right: &Value) -> Value {
    json!({"kind": "compare", "operator": "greaterThanOrEquals", "left": left, "right": right})
}

/// The spaces a requirement fails, every one being decided.
fn failing(result: &Value) -> Vec<String> {
    let report = &result["report"];
    assert_eq!(report["not_evaluated"], json!([]), "{report:#}");
    let mut spaces: Vec<String> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| {
            finding["object_id"]["local_id"]
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    spaces.sort();
    spaces
}

#[test]
fn living_area_counts_low_floor_by_half_or_not_at_all() {
    let living = binary(
        "add",
        &measured("floor_area_by_height;from=2"),
        &binary(
            "multiply",
            &number(0.5),
            &measured("floor_area_by_height;from=1;to=2"),
        ),
    );
    // The room 40 m². The attic 80 m² less 26 2/3 m² below 1 m and half of
    // as much below 2 m: 40 m². The vault, whose floor reaches a height z
    // over 2·√(9 − z²): 44.7213595…  m² from 2 m, 56.5685424… m² from 1 m,
    // so 50.6449510… m².
    for (limit, fails) in [
        (39.99, &[][..]),
        (40.01, &["#100", "#200"]),
        (50.5, &["#100", "#200"]),
        (50.8, &["#100", "#200", "#300"]),
    ] {
        let result = check("living-area", &model(), &at_least(&living, &area(limit)));
        assert_eq!(failing(&result), fails, "{limit}");
    }
    // The vault is meshed within a deviation, which leaves a limit at its
    // very area open.
    let result = check("living-area", &model(), &at_least(&living, &area(50.645)));
    let open = result["report"]["not_evaluated"].as_array().unwrap();
    assert_eq!(open.len(), 1, "{open:#?}");
    assert_eq!(open[0]["object_id"]["local_id"], "#300", "{open:#?}");
}

#[test]
fn a_share_of_the_floor_has_its_clear_height() {
    let share = |from: &str| {
        binary(
            "divide",
            &measured(&format!("floor_area_by_height;from={from}")),
            &measured("floor_area_by_height"),
        )
    };
    // A full storey: 2.3 m over two thirds of its floor. The attic has it
    // over 14/60 of its own, the vault over 0.642.
    let full = at_least(&share("2.3"), &number(2.0 / 3.0));
    assert_eq!(
        failing(&check("full-storey", &model(), &full)),
        ["#200", "#300"]
    );
    // A habitable attic room: 2.2 m over half of it.
    let habitable = at_least(&share("2.2"), &number(0.5));
    assert_eq!(failing(&check("habitable", &model(), &habitable)), ["#200"]);
}
