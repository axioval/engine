//! `axioval check` of a relationship asked of an object it is not defined for
//! (#611) end to end through the real binary: a door exchanged as a proxy.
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

/// Every `kind` of `model` that `selector` selects too, checked against
/// `requirement`: the saved result.
fn check(
    name: &str,
    model: &str,
    kind: &str,
    requirement: &Value,
    selector: Option<Value>,
) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    definitions["objectTypes"]["axioval:example.ifc.gate"] = json!({
        "id": "axioval:example.ifc.gate",
        "name": {"default": kind, "translations": {}},
        "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": kind}],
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
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = json!({"requirement": {"type": "expression", "value": requirement}});
    let of_kind = json!({
        "kind": "entityType", "objectType": "axioval:example.ifc.gate", "includeSubtypes": true});
    rule["applicability"]["groups"]["walls"]["selector"] = match selector {
        Some(selector) => json!({"kind": "allOf", "operands": [of_kind, selector]}),
        None => of_kind,
    };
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

/// A body over the plan rectangle `x` by `y`, its lower side at `low` and
/// its top rising from `top[0]` to `top[1]` along x, both sides sloping alike.
struct Body {
    kind: &'static str,
    x: [f64; 2],
    y: [f64; 2],
    thick: f64,
    top: [f64; 2],
}

const fn flat(kind: &'static str, x: [f64; 2], y: [f64; 2], low: f64, top: f64) -> Body {
    Body {
        kind,
        x,
        y,
        thick: top - low,
        top: [top, top],
    }
}

/// The model of `bodies`, turned by `turn` radians and moved to `at`.
fn model(bodies: &[Body], at: [f64; 3], turn: f64) -> String {
    use std::fmt::Write as _;
    let (sin, cos) = turn.sin_cos();
    let [east, north, up] = at;
    let mut text = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');\n\
         FILE_NAME('m.ifc','2026-12-25T00:00:00',(''),(''),'','','');\n\
         FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
         #8=IFCUNITASSIGNMENT((#6,#7));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
         #10=IFCCARTESIANPOINT(({east:?},{north:?},{up:?}));\n\
         #11=IFCDIRECTION(({cos:?},{sin:?},0.));\n\
         #12=IFCAXIS2PLACEMENT3D(#10,#4,#11);\n\
         #13=IFCLOCALPLACEMENT($,#12);\n"
    );
    for (index, body) in bodies.iter().enumerate() {
        let id = 100 * (index + 1);
        let corners = [
            (body.x[0], body.y[0], body.top[0]),
            (body.x[1], body.y[0], body.top[1]),
            (body.x[1], body.y[1], body.top[1]),
            (body.x[0], body.y[1], body.top[0]),
        ];
        let points: Vec<String> = [body.thick, 0.0]
            .into_iter()
            .flat_map(|down| corners.map(|(x, y, z)| format!("({x:?},{y:?},{:?})", z - down)))
            .collect();
        let faces = "((1,4,3),(1,3,2),(5,6,7),(5,7,8),(1,2,6),(1,6,5),(2,3,7),(2,7,6),(3,4,8),\
                     (3,8,7),(4,1,5),(4,5,8))";
        let tail = match body.kind {
            "IFCSPACE" => "$,.ELEMENT.,$,$",
            _ => "$,$",
        };
        writeln!(
            text,
            "#{}=IFCCARTESIANPOINTLIST3D(({}),$);\n\
             #{}=IFCTRIANGULATEDFACESET(#{},$,.T.,{faces},$);\n\
             #{}=IFCSHAPEREPRESENTATION(#5,'Body','Tessellation',(#{}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{id}={}('{id:022}',$,$,$,$,#13,#{},{tail});",
            id + 1,
            points.join(","),
            id + 2,
            id + 1,
            id + 3,
            id + 2,
            id + 4,
            id + 3,
            body.kind,
            id + 4,
        )
        .unwrap();
    }
    text + "ENDSEC;\nEND-ISO-10303-21;\n"
}

/// Two rooms with a door between them, exchanged as `kind`.
fn rooms(kind: &'static str) -> String {
    model(
        &[
            flat("IFCSPACE", [0.0, 4.0], [0.0, 3.0], 0.0, 2.5),
            flat("IFCSPACE", [4.2, 8.0], [0.0, 3.0], 0.0, 2.5),
            flat(kind, [4.0, 4.2], [1.0, 2.0], 0.0, 2.1),
        ],
        [0.0; 3],
        0.0,
    )
}

const BESIDE: &str = "axioval:derived.adjacent-space;reach=0.5";

#[test]
fn a_door_exchanged_as_a_proxy_is_open_not_beside_no_space() {
    let two = json!({"kind": "compare", "operator": "equals",
        "left": {"kind": "aggregate", "function": "count",
                 "over": {"kind": "path", "path": [BESIDE]}},
        "right": {"kind": "literal", "value": {"type": "integer", "value": 2}}});
    let count = |result: &Value, key: &str| result["report"][key].as_array().unwrap().len();
    let door = check("undefined-door", &rooms("IFCDOOR"), "IfcDoor", &two, None);
    assert_eq!(
        (count(&door, "findings"), count(&door, "not_evaluated")),
        (0, 0),
        "{door:#}"
    );
    let proxy = "IfcBuildingElementProxy";
    let open = check(
        "undefined-proxy",
        &rooms("IFCBUILDINGELEMENTPROXY"),
        proxy,
        &two,
        None,
    );
    assert_eq!(
        (count(&open, "findings"), count(&open, "not_evaluated")),
        (0, 1),
        "{open:#}"
    );
    let why = open["report"]["not_evaluated"][0]["message"]
        .as_str()
        .unwrap();
    assert!(why.contains("doors, windows and openings"), "{why}");
    // Selected by what lies beside it, a proxy is not selected, not open.
    let beside = json!({"kind": "related", "path": [BESIDE], "selector": {"kind": "all"}});
    let none = check(
        "undefined-selected",
        &rooms("IFCBUILDINGELEMENTPROXY"),
        proxy,
        &two,
        Some(beside),
    );
    assert_eq!(
        (count(&none, "findings"), count(&none, "not_evaluated")),
        (0, 0),
        "{none:#}"
    );
}
