//! `axioval check` of how much of the overlap of two objects a third covers
//! (#625) end to end through the real binary: a net between two workplaces
//! above one another, and cladding running on behind the junction of two walls,
//! as extrusions of an IFC file turned to several angles.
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

/// Every footing of `model` checked against `requirement`: the saved result.
fn check(name: &str, model: &str, requirement: &Value) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    definitions["objectTypes"]["axioval:example.ifc.footing"] = json!({
        "id": "axioval:example.ifc.footing",
        "name": {"default": "IfcFooting", "translations": {}},
        "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": "IfcFooting"}],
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
        "kind": "entityType", "objectType": "axioval:example.ifc.footing", "includeSubtypes": true});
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

/// A box, extruded upwards: its class, plan and height.
#[derive(Clone, Copy)]
struct Body {
    kind: &'static str,
    x: [f64; 2],
    y: [f64; 2],
    z: [f64; 2],
}

const fn body(kind: &'static str, x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Body {
    Body { kind, x, y, z }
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
        let middle = |[low, high]: [f64; 2]| f64::midpoint(low, high);
        let long = |[low, high]: [f64; 2]| high - low;
        writeln!(
            text,
            "#{p}=IFCCARTESIANPOINT(({:?},{:?},{:?}));\n\
             #{a}=IFCAXIS2PLACEMENT3D(#{p},$,$);\n\
             #{r}=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,{:?},{:?});\n\
             #{e}=IFCEXTRUDEDAREASOLID(#{r},#{a},#4,{:?});\n\
             #{s}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{e}));\n\
             #{d}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{s}));\n\
             #{id}={}('{id:022}',$,$,$,$,#13,#{d},$,$);",
            middle(body.x),
            middle(body.y),
            body.z[0],
            long(body.x),
            long(body.y),
            long(body.z),
            body.kind,
            p = id + 1,
            a = id + 2,
            r = id + 3,
            e = id + 4,
            s = id + 5,
            d = id + 6,
        )
        .unwrap();
    }
    text + "ENDSEC;\nEND-ISO-10303-21;\n"
}

/// `held`, `broken`, or why it is open: at most a thousandth of the region
/// `name` asks for is left uncovered, and it is there.
fn outcome(case: &str, model: &str, name: &str) -> String {
    let measured = |value: &str| {
        json!({"kind": "property", "propertySet": "axioval:measured",
               "property": format!("{value};{name}")})
    };
    let than = |operator: &str, value: &str, limit: Value| {
        json!({"kind": "compare", "operator": operator, "left": measured(value),
               "right": {"kind": "literal", "value": limit}})
    };
    let area = json!({"type": "quantity", "value": 0.1, "unit": "m2"});
    let share = json!({"type": "number", "value": 0.001});
    let result = check(
        case,
        model,
        &json!({"kind": "and", "operands": [
            than("greaterThan", "counterpart_whole", area),
            than("lessThanOrEquals", "counterpart_uncovered_share", share)]}),
    );
    let of = |key: &str| {
        result["report"][key]
            .as_array()
            .unwrap_or_else(|| panic!("{result:#}"))
            .clone()
    };
    if let Some(open) = of("not_evaluated").first() {
        return open["message"].as_str().unwrap().to_owned();
    }
    if of("findings").is_empty() {
        "held"
    } else {
        "broken"
    }
    .to_owned()
}

const PLACES: [([f64; 3], f64); 4] = [
    ([0.0; 3], 0.0),
    ([12.0, -7.0, 3.0], 0.35),
    ([0.0; 3], std::f64::consts::FRAC_PI_2),
    ([412_000.0, 5_653_000.0, 240.0], 2.6),
];

/// The lower workplace is the footing, the higher one a slab over its last
/// 3 m, the net a plate.
#[test]
fn a_net_has_to_cover_only_where_two_workplaces_overlap() {
    let site = |net: Option<([f64; 2], f64)>| {
        let mut bodies = vec![
            body("IFCFOOTING", [0.0, 10.0], [0.0, 2.0], [0.0, 0.2]),
            body("IFCSLAB", [7.0, 17.0], [0.0, 2.0], [5.0, 5.2]),
        ];
        bodies.extend(net.map(|(x, z)| body("IFCPLATE", x, [0.0, 2.0], [z, z + 0.02])));
        bodies
    };
    let between = "by=IfcPlate;shared_with=IfcSlab;horizontal=0;between=true";
    let anywhere = "by=IfcPlate;shared_with=IfcSlab;horizontal=0";
    for (at, turn) in PLACES {
        let ask = |net, name| outcome("overlap-net", &model(&site(net), at, turn), name);
        assert_eq!(ask(Some(([7.0, 17.0], 3.0)), between), "held");
        assert_eq!(ask(Some(([8.5, 17.0], 3.0)), between), "broken");
        assert_eq!(ask(None, between), "broken");
        // Above both, it protects nobody between them.
        assert_eq!(ask(Some(([7.0, 17.0], 8.0)), between), "broken");
        assert_eq!(ask(Some(([7.0, 17.0], 8.0)), anywhere), "held");
    }
}

/// The wall of lower resistance is the footing, ending 12.5 mm before the
/// wall it joins; the cladding runs on in between.
#[test]
fn cladding_has_to_run_on_behind_the_whole_junction() {
    let site = |cladding: &[([f64; 2], [f64; 2])]| {
        let mut bodies = vec![
            body("IFCFOOTING", [-0.1, 0.1], [0.0125, 4.0], [0.0, 3.0]),
            body("IFCWALL", [-3.0, 3.0], [-0.3, 0.0], [0.0, 3.0]),
        ];
        bodies.extend(
            cladding
                .iter()
                .map(|(x, z)| body("IFCCOVERING", *x, [0.0, 0.0125], *z)),
        );
        bodies
    };
    let junction = "by=IfcCovering;shared_with=IfcWall;horizontal=0;meeting=face;\
                    gap=0.0125;between=true";
    for (at, turn) in PLACES {
        let ask = |cladding: &[_]| {
            outcome(
                "overlap-junction",
                &model(&site(cladding), at, turn),
                junction,
            )
        };
        assert_eq!(ask(&[([-3.0, 3.0], [0.0, 3.0])]), "held");
        // Two boards meeting behind the wall.
        assert_eq!(
            ask(&[([-3.0, 0.0], [0.0, 3.0]), ([0.0, 3.0], [0.0, 3.0])]),
            "held"
        );
        // A strip left out behind part of it.
        assert_eq!(
            ask(&[([-3.0, 0.03], [0.0, 3.0]), ([0.05, 3.0], [0.0, 3.0])]),
            "broken"
        );
        assert_eq!(ask(&[([-3.0, 3.0], [0.0, 2.5])]), "broken");
        // Cladding beside the wall alone.
        assert_eq!(
            ask(&[([-3.0, -0.1], [0.0, 3.0]), ([0.1, 3.0], [0.0, 3.0])]),
            "broken"
        );
        assert_eq!(ask(&[]), "broken");
    }
}
