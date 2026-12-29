//! `axioval check` of how far bodies stand apart along a road (#624) end to end
//! through the real binary: a protecting vehicle and a work area on a straight
//! and on a curve of 500 m radius, the road laid at several headings.
#![allow(missing_docs)]

use std::path::Path;
use std::process::Command;

use axioval::ifc::IFC4X3_TYPE_SYSTEM;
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

/// Every vehicle of `model` checked against `requirement`: the saved result.
fn check(name: &str, model: &str, requirement: &Value) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    definitions["objectTypes"]["axioval:example.ifc.vehicle"] = json!({
        "id": "axioval:example.ifc.vehicle",
        "name": {"default": "IfcVehicle", "translations": {}},
        "externalNames": [{"typeSystem": IFC4X3_TYPE_SYSTEM, "name": "IfcVehicle"}],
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
    ruleset["schemaVersion"] = json!("0.3.0");
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = json!({"requirement": {"type": "expression", "value": requirement}});
    rule["applicability"]["groups"]["walls"]["selector"] = json!({
        "kind": "entityType", "objectType": "axioval:example.ifc.vehicle", "includeSubtypes": true});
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

const RADIUS: f64 = 500.0;
const LENGTH: f64 = 300.0;

/// A box standing beside the road: `size` along and across it, its middle
/// `at` metres along and `left` of the axis.
struct Body {
    kind: &'static str,
    at: f64,
    left: f64,
    size: [f64; 2],
}

/// Where the axis is `at` metres along, and its heading there, as the road
/// starts at `start` heading `turn`: straight, or turning left at
/// [`RADIUS`].
fn axis(curved: bool, at: f64, start: [f64; 2], turn: f64) -> ([f64; 2], f64) {
    let (local, heading) = if curved {
        let angle = at / RADIUS;
        ([RADIUS * angle.sin(), RADIUS * (1.0 - angle.cos())], angle)
    } else {
        ([at, 0.0], 0.0)
    };
    let (sin, cos) = turn.sin_cos();
    (
        [
            start[0] + local[0] * cos - local[1] * sin,
            start[1] + local[0] * sin + local[1] * cos,
        ],
        turn + heading,
    )
}

/// How far a body reaches along the road from its middle: its corners on the
/// inner side of the curve stand farthest from it.
fn half(curved: bool, body: &Body) -> f64 {
    let long = 0.5 * body.size[0];
    if curved {
        RADIUS * (long / (RADIUS - body.left - 0.5 * body.size[1])).atan()
    } else {
        long
    }
}

/// An IFC4X3 road of [`LENGTH`] metres, level, with `bodies` beside it.
fn model(curved: bool, bodies: &[Body], start: [f64; 2], turn: f64) -> String {
    use std::fmt::Write as _;
    let (sin, cos) = turn.sin_cos();
    let [east, north] = start;
    let parent = if curved { "#70" } else { "#63" };
    let (end, heading) = axis(curved, LENGTH, start, turn);
    let mut text = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
         FILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4X3_ADD2'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCLOCALPLACEMENT($,#2);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
         #8=IFCUNITASSIGNMENT((#6,#7));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
         #40=IFCCARTESIANPOINT(({east:?},{north:?}));\n\
         #41=IFCDIRECTION(({cos:?},{sin:?}));\n\
         #42=IFCAXIS2PLACEMENT2D(#40,#41);\n\
         #60=IFCCARTESIANPOINT((0.,0.));\n\
         #61=IFCDIRECTION((1.,0.));\n\
         #62=IFCVECTOR(#61,1.);\n\
         #63=IFCLINE(#60,#62);\n\
         #64=IFCAXIS2PLACEMENT2D(#60,#61);\n\
         #65=IFCCURVESEGMENT(.CONTINUOUS.,#42,IFCLENGTHMEASURE(0.),IFCLENGTHMEASURE({LENGTH:?}),{parent});\n\
         #66=IFCCARTESIANPOINT(({:?},{:?}));\n\
         #67=IFCDIRECTION(({:?},{:?}));\n\
         #68=IFCAXIS2PLACEMENT2D(#66,#67);\n\
         #69=IFCCURVESEGMENT(.CONTINUOUS.,#68,IFCLENGTHMEASURE(0.),IFCLENGTHMEASURE(0.),#63);\n\
         #70=IFCCIRCLE(#64,{RADIUS:?});\n\
         #71=IFCCOMPOSITECURVE((#65,#69),.F.);\n\
         #72=IFCCURVESEGMENT(.CONTINUOUS.,#64,IFCLENGTHMEASURE(0.),IFCLENGTHMEASURE({LENGTH:?}),#63);\n\
         #73=IFCCARTESIANPOINT(({LENGTH:?},0.));\n\
         #74=IFCAXIS2PLACEMENT2D(#73,#61);\n\
         #75=IFCCURVESEGMENT(.CONTINUOUS.,#74,IFCLENGTHMEASURE(0.),IFCLENGTHMEASURE(0.),#63);\n\
         #76=IFCGRADIENTCURVE((#72,#75),.F.,#71,$);\n\
         #77=IFCSHAPEREPRESENTATION(#5,'Axis','Curve3D',(#76));\n\
         #78=IFCPRODUCTDEFINITIONSHAPE($,$,(#77));\n\
         #79=IFCALIGNMENT('0000000000000000000079',$,$,$,$,#3,#78,$);\n",
        end[0],
        end[1],
        heading.cos(),
        heading.sin(),
    );
    for (index, body) in bodies.iter().enumerate() {
        let n = 100 + 20 * index;
        let (foot, heading) = axis(curved, body.at, start, turn);
        let (sin, cos) = heading.sin_cos();
        let kind = body.kind.to_uppercase();
        let tail = if body.kind == "IfcVehicle" {
            ",$"
        } else {
            ",$,$"
        };
        let _ = write!(
            text,
            "#{}=IFCCARTESIANPOINT(({:?},{:?},0.));\n\
             #{}=IFCDIRECTION(({cos:?},{sin:?},0.));\n\
             #{}=IFCAXIS2PLACEMENT3D(#{},#4,#{});\n\
             #{}=IFCLOCALPLACEMENT($,#{});\n\
             #{}=IFCRECTANGLEPROFILEDEF(.AREA.,$,#64,{:?},{:?});\n\
             #{}=IFCEXTRUDEDAREASOLID(#{},#2,#4,2.);\n\
             #{}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{}={kind}('{:022}',$,$,$,$,#{},#{}{tail});\n",
            n,
            foot[0] - body.left * sin,
            foot[1] + body.left * cos,
            n + 1,
            n + 2,
            n,
            n + 1,
            n + 3,
            n + 2,
            n + 4,
            body.size[0],
            body.size[1],
            n + 5,
            n + 4,
            n + 6,
            n + 5,
            n + 7,
            n + 6,
            n + 8,
            n + 8,
            n + 3,
            n + 7,
        );
    }
    text + "ENDSEC;\nEND-ISO-10303-21;\n"
}

fn metres(value: f64) -> Value {
    json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m"}})
}

fn compare(left: &Value, operator: &str, right: f64) -> Value {
    json!({"kind": "compare", "operator": operator, "left": left, "right": metres(right)})
}

fn measured(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "axioval:measured", "property": name})
}

const AHEAD: &str = "alignment_distances;alignment=IfcAlignment;to=IfcBuildingElementProxy";

/// Every work area lies so far along the road that `operator` holds of its
/// clear distance and `limit`.
fn ahead(operator: &str, limit: f64) -> Value {
    let distance =
        json!({"kind": "property", "propertySet": "axioval:member", "property": "distance"});
    json!({"kind": "aggregate", "function": "all",
           "over": {"kind": "measured", "name": AHEAD},
           "value": compare(&distance, operator, limit)})
}

fn both(one: &Value, other: &Value) -> Value {
    json!({"kind": "and", "operands": [one, other]})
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

/// How the road is laid in the model.
const LAID: [([f64; 2], f64); 3] = [
    ([0.0, 0.0], 0.0),
    ([120.0, -40.0], 0.7),
    ([4_120.0, 5_650.0], 2.5),
];

/// A protecting vehicle 8 m long and a work area 30 m long on the lane 4 m
/// left of the axis, `clear` metres of road between their near ends; `ahead`
/// whether the work area is farther along.
fn guarded(curved: bool, clear: f64, ahead: bool) -> [Body; 2] {
    let mut vehicle = Body {
        kind: "IfcVehicle",
        at: 150.0,
        left: 4.0,
        size: [8.0, 2.5],
    };
    let mut area = Body {
        kind: "IfcBuildingElementProxy",
        at: 150.0,
        left: 4.0,
        size: [30.0, 3.5],
    };
    let apart = clear + half(curved, &vehicle) + half(curved, &area);
    let side = if ahead { 0.5 } else { -0.5 };
    vehicle.at -= side * apart;
    area.at += side * apart;
    [vehicle, area]
}

/// The requirement of `75 m` between their near ends, met by 75.1 m of road
/// and missed by 74.9 m, on a straight and on a curve of 500 m radius.
#[test]
fn a_protecting_vehicle_stands_far_enough_ahead_of_a_work_area() {
    for curved in [false, true] {
        for (index, (start, turn)) in LAID.into_iter().enumerate() {
            let name = format!("body-stations-{curved}-{index}");
            let far = model(curved, &guarded(curved, 75.1, true), start, turn);
            let held = both(
                &ahead("greaterThanOrEquals", 75.0),
                &both(
                    &ahead("greaterThanOrEquals", 75.099),
                    &ahead("lessThanOrEquals", 75.101),
                ),
            );
            assert_eq!(outcome(&name, &far, &held), (0, 0), "{name}");
            let near = model(curved, &guarded(curved, 74.9, true), start, turn);
            assert_eq!(
                outcome(&name, &near, &ahead("greaterThanOrEquals", 75.0)),
                (1, 0),
                "{name}"
            );
        }
    }
}

/// The other distances of the requirement, one per kind of road, as tightly.
#[test]
fn a_shorter_distance_on_slower_roads_is_kept_as_tightly() {
    let (start, turn) = LAID[1];
    for limit in [3.0, 10.0] {
        for (clear, findings) in [(limit + 0.1, 0), (limit - 0.1, 1)] {
            let road = model(true, &guarded(true, clear, true), start, turn);
            assert_eq!(
                outcome(
                    "body-stations-shorter",
                    &road,
                    &ahead("greaterThanOrEquals", limit)
                ),
                (findings, 0),
                "{clear}"
            );
        }
    }
}

/// On the curve the straight distance between the two is short of 75 m,
/// where the road between them is not.
#[test]
fn a_straight_measurement_reports_a_vehicle_that_stands_correctly() {
    let straight = measured("distance;to=IfcBuildingElementProxy;within=200");
    let (start, turn) = LAID[1];
    let far = model(true, &guarded(true, 75.1, true), start, turn);
    let name = "body-stations-straight-line";
    assert_eq!(
        outcome(name, &far, &compare(&straight, "greaterThanOrEquals", 75.0)),
        (1, 0)
    );
    assert_eq!(
        outcome(name, &far, &ahead("greaterThanOrEquals", 75.0)),
        (0, 0)
    );
}

/// Behind the vehicle the distance is negative, beside it zero.
#[test]
fn the_distance_is_signed_by_the_direction_of_travel() {
    for curved in [false, true] {
        let name = format!("body-stations-signed-{curved}");
        let (start, turn) = LAID[2];
        let behind = model(curved, &guarded(curved, 60.0, false), start, turn);
        let held = both(
            &ahead("greaterThanOrEquals", -60.001),
            &ahead("lessThanOrEquals", -59.999),
        );
        assert_eq!(outcome(&name, &behind, &held), (0, 0), "{name}");
        let beside = model(curved, &guarded(curved, -10.0, true), start, turn);
        let held = both(
            &ahead("greaterThanOrEquals", 0.0),
            &ahead("lessThanOrEquals", 0.0),
        );
        assert_eq!(outcome(&name, &beside, &held), (0, 0), "{name}");
    }
}

/// The least and the greatest station of the vehicle's body, half its length
/// to either side of its middle; one over the road's end is not evaluated,
/// nor is the distance to a work area there.
#[test]
fn a_bodys_ends_have_their_stations() {
    let end = |end: &str| measured(&format!("body_station;alignment=IfcAlignment;end={end}"));
    let vehicle = |at: f64| Body {
        kind: "IfcVehicle",
        at,
        left: 4.0,
        size: [8.0, 2.5],
    };
    for curved in [false, true] {
        let reach = half(curved, &vehicle(0.0));
        for (index, (start, turn)) in LAID.into_iter().enumerate() {
            let name = format!("body-stations-ends-{curved}-{index}");
            let near = |name: &str, value: f64| {
                both(
                    &compare(&end(name), "greaterThanOrEquals", value - 1e-3),
                    &compare(&end(name), "lessThanOrEquals", value + 1e-3),
                )
            };
            let held = both(&near("low", 80.0 - reach), &near("high", 80.0 + reach));
            let road = model(curved, &[vehicle(80.0)], start, turn);
            assert_eq!(outcome(&name, &road, &held), (0, 0), "{name}");
            let over = model(curved, &[vehicle(LENGTH - 2.0)], start, turn);
            assert_eq!(outcome(&name, &over, &held), (0, 1), "{name}");
            let area = Body {
                kind: "IfcBuildingElementProxy",
                at: LENGTH - 2.0,
                left: 4.0,
                size: [30.0, 3.5],
            };
            let off = model(curved, &[vehicle(80.0), area], start, turn);
            assert_eq!(
                outcome(&name, &off, &ahead("greaterThanOrEquals", 75.0)),
                (0, 1),
                "{name}"
            );
        }
    }
}
