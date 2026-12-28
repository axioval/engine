//! `axioval check` of rules over the curves of a ramp's edges (#597) end to
//! end through the real binary: annular sectors and straight ramps as extruded
//! solids of an IFC file, turned and far from the origin.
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

/// Every ramp of `model` checked against `requirement`: the saved result.
fn check(name: &str, model: &str, requirement: &Value) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    definitions["objectTypes"]["axioval:example.ifc.ramp"] = json!({
        "id": "axioval:example.ifc.ramp",
        "name": {"default": "IfcRamp", "translations": {}},
        "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": "IfcRamp"}],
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
        "kind": "entityType", "objectType": "axioval:example.ifc.ramp", "includeSubtypes": true});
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

/// A ramp's slab, `outline` (entity `#20`, drawn from `#21` on) extruded by
/// 0.2 m, in a building placed at `at` and turned by `turn` radians.
fn model(outline: &str, at: [f64; 3], turn: f64) -> String {
    let (sin, cos) = turn.sin_cos();
    let [east, north, up] = at;
    format!(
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
         #13=IFCLOCALPLACEMENT($,#12);\n\
         {outline}\
         #14=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#20);\n\
         #15=IFCEXTRUDEDAREASOLID(#14,#2,#4,0.2);\n\
         #16=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#15));\n\
         #17=IFCPRODUCTDEFINITIONSHAPE($,$,(#16));\n\
         #18=IFCRAMP('0000000000000000000018',$,'ramp',$,$,#13,#17,$,.NOTDEFINED.);\n\
         ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

/// The outline of an annular sector over `angle` radians, of true arcs.
fn sector([inner, outer]: [f64; 2], angle: f64) -> String {
    let at = |r: f64, a: f64| format!("({:?},{:?})", r * a.cos(), r * a.sin());
    format!(
        "#21=IFCCARTESIANPOINTLIST2D(({},{},{},{},{},{}),$);\n\
         #20=IFCINDEXEDPOLYCURVE(#21,(IFCARCINDEX((1,2,3)),IFCLINEINDEX((3,4)),\
         IFCARCINDEX((4,5,6)),IFCLINEINDEX((6,1))),.F.);\n",
        at(outer, 0.0),
        at(outer, angle / 2.0),
        at(outer, angle),
        at(inner, angle),
        at(inner, angle / 2.0),
        at(inner, 0.0),
    )
}

fn literal(value: &Value) -> Value {
    json!({"kind": "literal", "value": value})
}

/// No curve on `side` over chords of `chord` metres is tighter than `metres`.
fn at_least(side: &str, chord: f64, metres: f64) -> Value {
    let field =
        |name: &str| json!({"kind": "property", "propertySet": "axioval:member", "property": name});
    let there = json!({"kind": "compare", "operator": "equals", "left": field("side"),
                       "right": literal(&json!({"type": "string", "value": side}))});
    let tight = json!({"kind": "compare", "operator": "lessThan", "left": field("radius"),
                       "right": literal(&json!({"type": "quantity", "value": metres, "unit": "m"}))});
    json!({"kind": "aggregate", "function": "none",
           "over": {"kind": "measured", "name": format!("edge_curves;chord={chord}")},
           "value": {"kind": "and", "operands": [there, tight]}})
}

/// How many findings and how many open results `requirement` leaves.
fn outcome(name: &str, model: &str, requirement: &Value) -> (usize, usize) {
    let result = check(name, model, requirement);
    let count = |key: &str| {
        result["report"][key]
            .as_array()
            .unwrap_or_else(|| panic!("{result:#}"))
            .len()
    };
    (count("findings"), count("not_evaluated"))
}

#[test]
fn a_ramps_inner_radius_is_checked_wherever_it_lies() {
    for (index, (at, turn)) in [
        ([0.0; 3], 0.0),
        ([30.0, -12.0, 4.0], 0.7),
        ([412_000.0, 5_653_000.0, 240.0], 2.1),
    ]
    .into_iter()
    .enumerate()
    {
        for angle in [std::f64::consts::FRAC_PI_2, 3.0] {
            let ramp = model(&sector([5.2, 8.9], angle), at, turn);
            let name = format!("edge-curves-{index}");
            // A longer chord tells the radius more closely.
            for (side, chord, held, not) in [
                ("inner", 2.0, 5.0, 5.4),
                ("inner", 5.0, 5.15, 5.23),
                ("outer", 2.0, 8.4, 9.4),
                ("outer", 5.0, 8.75, 9.1),
            ] {
                assert_eq!(
                    outcome(&name, &ramp, &at_least(side, chord, held)),
                    (0, 0),
                    "{side}"
                );
                assert_eq!(
                    outcome(&name, &ramp, &at_least(side, chord, not)),
                    (1, 0),
                    "{side}"
                );
            }
        }
    }
}

#[test]
fn a_straight_ramp_has_no_curve_to_fail() {
    let straight = "#21=IFCCARTESIANPOINTLIST2D(((0.,0.),(20.,0.),(20.,3.),(0.,3.)),$);\n\
                    #20=IFCINDEXEDPOLYCURVE(#21,(IFCLINEINDEX((1,2,3,4,1))),.F.);\n";
    let ramp = model(straight, [3.0, 4.0, 0.0], 0.4);
    for side in ["inner", "outer"] {
        assert_eq!(
            outcome("edge-curves-straight", &ramp, &at_least(side, 2.0, 100.0)),
            (0, 0)
        );
    }
}

/// The tightest curve is named by its place, not by the key it keeps in the
/// next delivery (#621).
#[test]
fn a_finding_names_a_curve_by_its_place() {
    let field =
        |name: &str| json!({"kind": "property", "propertySet": "axioval:member", "property": name});
    let tightest = json!({"kind": "compare", "operator": "greaterThan",
        "left": {"kind": "argmin", "over": {"kind": "measured", "name": "edge_curves;chord=2"},
                 "by": field("radius"), "value": field("radius")},
        "right": literal(&json!({"type": "quantity", "value": 100.0, "unit": "m"}))});
    let ramp = model(&sector([5.2, 8.9], 1.5), [0.0; 3], 0.0);
    let result = check("edge-curves-named", &ramp, &tightest);
    let findings = result["report"]["findings"].to_string();
    assert!(findings.contains("curve at ("), "{findings}");
    assert!(!findings.contains("inner:"), "{findings}");
}
