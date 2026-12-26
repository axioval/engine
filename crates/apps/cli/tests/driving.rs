//! `axioval check` of what a vehicle gets to (#597) end to end through the
//! real binary: a yard with walls and gaps, a low beam, and two storeys with
//! a ramp between them, as face sets of an IFC file.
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

/// Every gate of `model` checked against `requirement`: the saved result.
fn check(name: &str, model: &str, requirement: &Value) -> Value {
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
        "name": {"default": "IfcBuildingElementProxy", "translations": {}},
        "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": "IfcBuildingElementProxy"}],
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
        "kind": "entityType", "objectType": "axioval:example.ifc.gate", "includeSubtypes": true});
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

/// Every bay is reached by a car.
fn reached(reversing: bool) -> Value {
    let name = format!(
        "drivable_targets;to=IfcSpace;over=IfcSlab,IfcRamp;obstacles=IfcWall,IfcBeam;\
         length=4.74;width=1.76;wheelbase=2.7;front_overhang=0.94;turning_radius=5.85;\
         height=2.1;reversing={reversing}"
    );
    json!({"kind": "aggregate", "function": "all",
           "over": {"kind": "measured", "name": name},
           "value": {"kind": "compare", "operator": "equals",
                     "left": {"kind": "property", "propertySet": "axioval:member",
                              "property": "reached"},
                     "right": {"kind": "literal", "value": {"type": "boolean", "value": true}}}})
}

/// `held`, `broken`, or why it is open.
fn outcome(name: &str, model: &str, reversing: bool) -> String {
    let result = check(name, model, &reached(reversing));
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

const GATE: Body = flat("IFCBUILDINGELEMENTPROXY", [3.0, 4.0], [2.0, 4.0], 0.0, 1.0);

/// A yard 40 m by 6 m with a bay beyond its far end, and `more`.
fn yard(more: Vec<Body>) -> Vec<Body> {
    let mut bodies = vec![
        GATE,
        flat("IFCSLAB", [0.0, 25.0], [0.0, 6.0], -0.2, 0.0),
        // The yard goes on over a joint of a centimetre, 2 cm lower.
        flat("IFCSLAB", [25.01, 40.0], [0.0, 6.0], -0.22, -0.02),
        flat("IFCSPACE", [34.0, 39.0], [1.75, 4.25], 0.0, 2.2),
    ];
    bodies.extend(more);
    bodies
}

fn wall(y: [f64; 2]) -> Body {
    flat("IFCWALL", [18.0, 18.2], y, 0.0, 3.0)
}

#[test]
fn a_yard_is_crossed_where_the_car_fits_through() {
    let places = [([0.0; 3], 0.0), ([412_000.0, 5_653_000.0, 240.0], 0.6)];
    for (at, turn) in places {
        let ask = |bodies: &[Body]| outcome("driving-yard", &model(bodies, at, turn), false);
        assert_eq!(ask(&yard(vec![])), "held");
        assert_eq!(ask(&yard(vec![wall([0.0, 6.0])])), "broken");
        // A gap wider than the car, and one narrower.
        assert_eq!(ask(&yard(vec![wall([0.0, 2.0]), wall([4.2, 6.0])])), "held");
        assert_eq!(
            ask(&yard(vec![wall([0.0, 2.2]), wall([3.9, 6.0])])),
            "broken"
        );
        // Overhead: a beam too low, and one high enough.
        let beam = |low: f64| flat("IFCBEAM", [18.0, 18.3], [0.0, 6.0], low, low + 0.4);
        assert_eq!(ask(&yard(vec![beam(1.9)])), "broken");
        assert_eq!(ask(&yard(vec![beam(2.2)])), "held");
    }
}

/// The upper of two storeys is reached up a ramp under its own edge, and not
/// where it only lies beside the lower one in plan, or above it.
#[test]
fn another_storey_is_reached_only_up_a_ramp() {
    let ramp = |to: f64| Body {
        kind: "IFCRAMP",
        x: [15.0, 35.0],
        y: [0.0, 6.0],
        thick: 0.2,
        top: [0.0, to],
    };
    let storeys = |between: Body| {
        vec![
            GATE,
            flat("IFCSLAB", [0.0, 15.0], [0.0, 6.0], -0.2, 0.0),
            between,
            flat("IFCSLAB", [35.0, 50.0], [0.0, 6.0], 2.6, 2.8),
            flat("IFCSPACE", [44.0, 49.0], [1.75, 4.25], 2.8, 5.0),
        ]
    };
    let ask = |bodies: &[Body]| outcome("driving-storeys", &model(bodies, [0.0; 3], 0.3), false);
    assert_eq!(ask(&storeys(ramp(2.8))), "held");
    // The ramp ends half a metre short of the slab's height.
    let short = ask(&storeys(ramp(2.3)));
    assert!(short.contains("no way was found"), "{short}");
    // The bay lies above the yard, nothing leading up to it.
    let mut above = yard(vec![flat("IFCSLAB", [30.0, 45.0], [0.0, 6.0], 2.6, 2.8)]);
    above[3] = flat("IFCSPACE", [32.0, 37.0], [1.75, 4.25], 2.8, 5.0);
    let open = ask(&above);
    assert!(open != "held" && open != "broken", "{open}");
}

#[test]
fn what_is_not_measured_leaves_the_target_open_with_its_name() {
    let mut text = model(&yard(vec![wall([0.0, 2.0])]), [0.0; 3], 0.0);
    // The wall's body is lost, so it may stand anywhere.
    text = text.replace(
        "#502=IFCTRIANGULATEDFACESET(#501,$,.T.,((1,4,3)",
        "#502=IFCTRIANGULATEDFACESET(#501,$,.T.,((1,4,99)",
    );
    let open = outcome("driving-unmeasured", &text, false);
    assert!(open.contains("#500"), "{open}");
}
