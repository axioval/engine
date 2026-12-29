//! `axioval check` of rules reading where measured members lie and the keys
//! they keep (#621) end to end through the real binary: one slab as two
//! exports write it, and with one side moved.
#![allow(missing_docs)]

use std::collections::BTreeSet;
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

/// How many findings and how many open results `requirement` of every slab
/// of `model` leaves.
fn outcome(name: &str, model: &str, requirement: &Value) -> (usize, usize) {
    of_kind("IfcSlab", name, model, requirement)
}

/// [`outcome`] of every object of `kind`.
fn of_kind(kind: &str, name: &str, model: &str, requirement: &Value) -> (usize, usize) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    definitions["objectTypes"]["axioval:example.ifc.slab"] = json!({
        "id": "axioval:example.ifc.slab",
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
    ruleset["schemaVersion"] = json!("0.3.0");
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = json!({"requirement": {"type": "expression", "value": requirement}});
    rule["applicability"]["groups"]["walls"]["selector"] = json!({
        "kind": "entityType", "objectType": "axioval:example.ifc.slab", "includeSubtypes": true});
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
    let result: Value = serde_json::from_str(&text).unwrap();
    let count = |key: &str| {
        result["report"][key]
            .as_array()
            .unwrap_or_else(|| panic!("{result:#}"))
            .len()
    };
    (count("findings"), count("not_evaluated"))
}

/// How one export writes a model.
#[derive(Clone, Copy)]
struct Export {
    /// Added to every entity number.
    numbers: usize,
    /// The point the slab's outline is written from.
    first: usize,
    /// Whether the entities are written last to first.
    reversed: bool,
}

const FIRST: Export = Export {
    numbers: 0,
    first: 0,
    reversed: false,
};
const SECOND: Export = Export {
    numbers: 5000,
    first: 2,
    reversed: true,
};

/// A slab over `outline`, its top at 3 m, drawn turned by `turn` about the
/// origin and moved to `at`, as `export` writes it.
fn model(outline: &[[f64; 2]], (at, turn): ([f64; 2], f64), export: Export) -> String {
    let id = |number: usize| export.numbers + number;
    let (sin, cos) = turn.sin_cos();
    let mut points: Vec<[f64; 2]> = outline.to_vec();
    points.rotate_left(export.first);
    let points: Vec<String> = points
        .iter()
        .map(|[x, y]| format!("({x:?},{y:?})"))
        .collect();
    let all: Vec<String> = (1..=points.len())
        .chain([1])
        .map(|at| at.to_string())
        .collect();
    let mut entities = vec![
        (1, "IFCCARTESIANPOINT((0.,0.,0.))".to_owned()),
        (2, format!("IFCAXIS2PLACEMENT3D(#{},$,$)", id(1))),
        (4, "IFCDIRECTION((0.,0.,1.))".to_owned()),
        (
            5,
            format!(
                "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#{},$)",
                id(2)
            ),
        ),
        (6, "IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)".to_owned()),
        (7, "IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)".to_owned()),
        (8, format!("IFCUNITASSIGNMENT((#{},#{}))", id(6), id(7))),
        (
            9,
            format!(
                "IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#{}),#{})",
                id(5),
                id(8)
            ),
        ),
        (
            10,
            format!("IFCCARTESIANPOINT(({:?},{:?},2.8))", at[0], at[1]),
        ),
        (11, format!("IFCDIRECTION(({cos:?},{sin:?},0.))")),
        (
            12,
            format!("IFCAXIS2PLACEMENT3D(#{},#{},#{})", id(10), id(4), id(11)),
        ),
        (13, format!("IFCLOCALPLACEMENT($,#{})", id(12))),
        (
            21,
            format!("IFCCARTESIANPOINTLIST2D(({}),$)", points.join(",")),
        ),
        (
            20,
            format!(
                "IFCINDEXEDPOLYCURVE(#{},(IFCLINEINDEX(({}))),.F.)",
                id(21),
                all.join(",")
            ),
        ),
        (
            14,
            format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{})", id(20)),
        ),
        (
            15,
            format!(
                "IFCEXTRUDEDAREASOLID(#{},#{},#{},0.2)",
                id(14),
                id(2),
                id(4)
            ),
        ),
        (
            16,
            format!(
                "IFCSHAPEREPRESENTATION(#{},'Body','SweptSolid',(#{}))",
                id(5),
                id(15)
            ),
        ),
        (17, format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{}))", id(16))),
        (
            18,
            format!(
                "IFCSLAB('0000000000000000000018',$,'slab',$,$,#{},#{},$,.FLOOR.)",
                id(13),
                id(17)
            ),
        ),
    ];
    if export.reversed {
        entities.reverse();
    }
    let mut text =
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');\n\
         FILE_NAME('m.ifc','2026-12-28T00:00:00',(''),(''),'','','');\n\
         FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n"
            .to_owned();
    for (number, entity) in entities {
        writeln!(text, "#{}={entity};", id(number)).unwrap();
    }
    text + "ENDSEC;\nEND-ISO-10303-21;\n"
}

const EDGES: &str = "guard_edges;barrier_gap=0.1;platform_gap=0.1;landing_gap=0.3;\
                     landing_width=0.5;climb_distance=0.3;climb_side=0.1";

fn field(name: &str) -> Value {
    json!({"kind": "property", "propertySet": "axioval:member", "property": name})
}

/// Whether `value` holds of exactly `count` members of `list`.
fn count_is(list: &str, value: &Value, count: usize) -> Value {
    #[allow(clippy::cast_precision_loss)]
    let count = count as f64;
    let number =
        |value: f64| json!({"kind": "literal", "value": {"type": "number", "value": value}});
    json!({"kind": "compare", "operator": "equals",
           "left": {"kind": "aggregate", "function": "sum",
                    "over": {"kind": "measured", "name": list}, "value": {"kind": "if", "branches": [{"when": value, "then": number(1.0)}],
                              "else": number(0.0)}},
           "right": number(count)})
}

fn is_key(key: &str) -> Value {
    json!({"kind": "compare", "operator": "equals", "left": field("key"),
           "right": {"kind": "literal", "value": {"type": "string", "value": key}}})
}

/// The keys of the sides of `outline` placed at `place`, as the
/// documentation states them.
fn keys(outline: &[[f64; 2]], (at, turn): ([f64; 2], f64)) -> BTreeSet<String> {
    let (sin, cos) = turn.sin_cos();
    let shown = |[x, y]: [f64; 2]| {
        [x * cos - y * sin + at[0], x * sin + y * cos + at[1], 3.0]
            .map(|metres| format!("{:.0}", (metres * 1000.0 + 0.63).floor() + 0.0))
            .join(",")
    };
    (0..outline.len())
        .map(|index| {
            let end = outline[(index + 1) % outline.len()];
            format!("edge:{}/{}", shown(outline[index]), shown(end))
        })
        .collect()
}

/// The members of `list` have exactly these keys.
fn assert_keys(name: &str, model: &str, list: &str, keys: &BTreeSet<String>) {
    for key in keys {
        assert_eq!(
            outcome(name, model, &count_is(list, &is_key(key), 1)),
            (0, 0),
            "{key}"
        );
    }
    let any: Vec<Value> = keys.iter().map(|key| is_key(key)).collect();
    let all = json!({"kind": "aggregate", "function": "all",
                     "over": {"kind": "measured", "name": list},
                     "value": {"kind": "or", "operands": any}});
    assert_eq!(outcome(name, model, &all), (0, 0));
}

const OUTLINE: [[f64; 2]; 6] = [
    [0.0, 0.0],
    [6.0, 0.0],
    [6.0, 4.0],
    [2.0, 4.0],
    [2.0, 3.0],
    [0.0, 3.0],
];

#[test]
fn a_slab_delivered_again_keeps_the_keys_of_its_edges() {
    let list = format!("{EDGES};corner=30");
    for (index, place) in [
        ([0.0; 2], 0.0),
        ([31.25, -12.5], 0.3),
        ([412_000.0, 5_653_000.0], 1.1),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("member-places-{index}");
        let before = keys(&OUTLINE, place);
        assert_eq!(before.len(), 6);
        for export in [FIRST, SECOND] {
            assert_keys(&name, &model(&OUTLINE, place, export), &list, &before);
        }
        // The far side 0.4 m further out: that edge and the two it meets.
        let mut moved = OUTLINE;
        for point in &mut moved[1..3] {
            point[0] += 0.4;
        }
        let after = keys(&moved, place);
        assert_eq!(before.intersection(&after).count(), 3);
        assert_keys(&name, &model(&moved, place, SECOND), &list, &after);
    }
}

#[test]
fn an_edge_without_a_corner_has_no_key_but_a_place() {
    let model = model(&OUTLINE, ([0.0; 2], 0.0), FIRST);
    let name = "member-places-open";
    assert_eq!(
        outcome(name, &model, &count_is(EDGES, &is_key("edge:"), 0)),
        (0, 1)
    );
    // One edge all around, 20 m long.
    let long = json!({"kind": "compare", "operator": "equals", "left": field("length"),
        "right": {"kind": "literal", "value": {"type": "quantity", "value": 20.0, "unit": "m"}}});
    assert_eq!(outcome(name, &model, &count_is(EDGES, &long, 1)), (0, 0));
}

/// The south side of a slab is found by where it lies.
#[test]
fn an_edge_is_found_by_where_it_lies() {
    let model = model(&OUTLINE, ([100.0, 50.0], 0.0), SECOND);
    let at = |name: &str, metres: f64| {
        json!({"kind": "compare", "operator": "equals", "left": field(name),
               "right": {"kind": "literal",
                         "value": {"type": "quantity", "value": metres, "unit": "m"}}})
    };
    let south = json!({"kind": "and", "operands": [
        at("start_x", 100.0), at("start_y", 50.0), at("start_z", 3.0),
        at("end_x", 106.0), at("end_y", 50.0), at("end_z", 3.0), at("length", 6.0)]});
    let list = format!("{EDGES};corner=30");
    assert_eq!(
        outcome("member-places-south", &model, &count_is(&list, &south, 1)),
        (0, 0)
    );
}

/// A class, its profile in x and z, and the values of y it lies between.
type Drawn<'a> = (&'a str, &'a [[f64; 2]], [f64; 2]);

/// Bodies drawn from the side, each a profile in x and z between two values
/// of y, turned by `turn` about the origin and moved to `at`.
fn from_the_side(bodies: &[Drawn<'_>], (at, turn): ([f64; 2], f64)) -> String {
    let (sin, cos) = turn.sin_cos();
    let mut text = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');\n\
         FILE_NAME('m.ifc','2026-12-28T00:00:00',(''),(''),'','','');\n\
         FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCDIRECTION((0.,-1.,0.));\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.);\n\
         #8=IFCUNITASSIGNMENT((#6,#7));\n\
         #9=IFCPROJECT('0000000000000000000009',$,'P',$,$,$,$,(#5),#8);\n\
         #10=IFCCARTESIANPOINT(({:?},{:?},0.));\n\
         #11=IFCDIRECTION(({cos:?},{sin:?},0.));\n\
         #12=IFCAXIS2PLACEMENT3D(#10,#4,#11);\n\
         #13=IFCLOCALPLACEMENT($,#12);\n\
         #14=IFCDIRECTION((1.,0.,0.));\n",
        at[0], at[1]
    );
    for (index, (class, profile, y)) in bodies.iter().enumerate() {
        let id = 100 * (index + 1);
        let points: Vec<String> = profile
            .iter()
            .map(|[x, z]| format!("({x:?},{z:?})"))
            .collect();
        let ring: Vec<String> = (1..=points.len())
            .chain([1])
            .map(|at| at.to_string())
            .collect();
        let tail = if *class == "IFCSTAIRFLIGHT" {
            "$,$,$,$,$,$"
        } else {
            "$,$"
        };
        writeln!(
            text,
            "#{}=IFCCARTESIANPOINTLIST2D(({}),$);\n\
             #{}=IFCINDEXEDPOLYCURVE(#{},(IFCLINEINDEX(({}))),.F.);\n\
             #{}=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{});\n\
             #{}=IFCCARTESIANPOINT((0.,{:?},0.));\n\
             #{}=IFCAXIS2PLACEMENT3D(#{},#3,#14);\n\
             #{}=IFCEXTRUDEDAREASOLID(#{},#{},#4,{:?});\n\
             #{}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{id}={class}('{id:022}',$,$,$,$,#13,#{},{tail});",
            id + 1,
            points.join(","),
            id + 2,
            id + 1,
            ring.join(","),
            id + 3,
            id + 2,
            id + 4,
            y[1],
            id + 5,
            id + 4,
            id + 6,
            id + 3,
            id + 5,
            y[1] - y[0],
            id + 7,
            id + 6,
            id + 8,
            id + 7,
            id + 8,
        )
        .unwrap();
    }
    text + "ENDSEC;\nEND-ISO-10303-21;\n"
}

/// Each of `fields` within a tenth of a millimetre of its value.
fn lies(fields: &[(&str, f64)]) -> Value {
    let metres = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m"}});
    let operands: Vec<Value> = fields
        .iter()
        .flat_map(|(name, value)| {
            [("greaterThan", value - 1e-4), ("lessThan", value + 1e-4)].map(|(operator, bound)| {
                json!({"kind": "compare", "operator": operator, "left": field(name),
                       "right": metres(bound)})
            })
        })
        .collect();
    json!({"kind": "and", "operands": operands})
}

const PLACES: [([f64; 2], f64); 3] = [
    ([0.0; 2], 0.0),
    ([31.25, -12.5], 0.3),
    ([412_000.0, 5_653_000.0], 2.1),
];

fn moved([x, y]: [f64; 2], (at, turn): ([f64; 2], f64)) -> [f64; 2] {
    let (sin, cos) = turn.sin_cos();
    [x * cos - y * sin + at[0], x * sin + y * cos + at[1]]
}

#[test]
fn the_steps_of_a_flight_say_where_their_nosings_lie() {
    // Three risers of 0.17 m, goings of 0.28 m.
    let profile: &[[f64; 2]] = &[
        [0.0, 0.0],
        [0.84, 0.0],
        [0.84, 0.51],
        [0.56, 0.51],
        [0.56, 0.34],
        [0.28, 0.34],
        [0.28, 0.17],
        [0.0, 0.17],
    ];
    for place in PLACES {
        let model = from_the_side(&[("IFCSTAIRFLIGHT", profile, [0.5, 1.7])], place);
        for (step, x) in [0.0, 0.28, 0.56].into_iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let height = 0.17 * (step + 1) as f64;
            let ends = [moved([x, 0.5], place), moved([x, 1.7], place)];
            let lying = |[a, b]: [[f64; 2]; 2]| {
                lies(&[
                    ("start_x", a[0]),
                    ("start_y", a[1]),
                    ("start_z", height),
                    ("end_x", b[0]),
                    ("end_y", b[1]),
                    ("end_z", height),
                    ("length", 1.2),
                ])
            };
            let mut nosing = ends
                .map(|[x, y]| [x, y, height].map(|metres| (metres * 1000.0 + 0.63).floor() + 0.0));
            nosing.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
            let [a, b] = nosing.map(|end| end.map(|at| format!("{at:.0}")).join(","));
            let key = is_key(&format!("step:{a}/{b}"));
            assert_eq!(
                of_kind(
                    "IfcStairFlight",
                    "member-places-steps",
                    &model,
                    &count_is("steps", &key, 1)
                ),
                (0, 0),
                "{step} at {place:?}: {a}/{b}"
            );
            let either = json!({"kind": "or",
                                "operands": [lying(ends), lying([ends[1], ends[0]])]});
            assert_eq!(
                of_kind(
                    "IfcStairFlight",
                    "member-places-steps",
                    &model,
                    &count_is("steps", &either, 1)
                ),
                (0, 0),
                "{step} at {place:?}"
            );
        }
    }
}

#[test]
fn a_ramps_runs_and_the_ends_of_its_rails_say_where_they_lie() {
    // Rising 0.3 m over 5 m, with a rail in two pieces beside it.
    let ramp: &[[f64; 2]] = &[[0.0, 0.0], [5.0, 0.0], [5.0, 0.3]];
    let rail = |from: f64, to: f64| {
        let top = |x: f64| 0.9 + 0.06 * x;
        [
            [from, top(from) - 0.04],
            [to, top(to) - 0.04],
            [to, top(to)],
            [from, top(from)],
        ]
    };
    let (lower, upper) = (rail(-0.3, 2.5), rail(2.6, 5.2));
    let rails = "of=ramp;rails=IfcRailing;reach_across=0.2;reach_above=1.2";
    for place in PLACES {
        let model = from_the_side(
            &[
                ("IFCRAMPFLIGHT", ramp, [0.0, 1.5]),
                ("IFCRAILING", &lower, [1.5, 1.54]),
                ("IFCRAILING", &upper, [1.5, 1.54]),
            ],
            place,
        );
        let at = |x: f64, y: f64| moved([x, y], place);
        let (start, end) = (at(0.0, 0.75), at(5.0, 0.75));
        let run = lies(&[
            ("start_x", start[0]),
            ("start_y", start[1]),
            ("start_z", 0.0),
            ("end_x", end[0]),
            ("end_y", end[1]),
            ("end_z", 0.3),
        ]);
        let point = |[x, y]: [f64; 2]| lies(&[("x", x), ("y", y)]);
        let (from, to) = (at(2.5, 1.52), at(2.6, 1.52));
        let gap = lies(&[
            ("start_x", from[0]),
            ("start_y", from[1]),
            ("end_x", to[0]),
            ("end_y", to[1]),
        ]);
        for (list, value) in [
            ("runs".to_owned(), run),
            (format!("rail_extensions;{rails}"), point(at(-0.3, 1.52))),
            (format!("rail_extensions;{rails}"), point(at(5.2, 1.52))),
            (format!("rail_gaps;{rails}"), gap),
        ] {
            assert_eq!(
                of_kind(
                    "IfcRampFlight",
                    "member-places-runs",
                    &model,
                    &count_is(&list, &value, 1)
                ),
                (0, 0),
                "{list} at {place:?}"
            );
        }
    }
}

/// A rail returned to a wall at one end and led down to the floor at the
/// other, and the same one stopping short of both (#626).
#[test]
fn the_ends_of_a_rail_say_what_they_meet() {
    let rail = |from: f64, foot: f64| {
        [
            [from, 0.88],
            [3.96, 0.88],
            [3.96, foot],
            [4.0, foot],
            [4.0, 0.92],
            [from, 0.92],
        ]
    };
    let (met, short) = (rail(0.0, 0.0), rail(0.3, 0.25));
    let wall: &[[f64; 2]] = &[[-0.2, 0.0], [0.0, 0.0], [0.0, 2.5], [-0.2, 2.5]];
    let floor: &[[f64; 2]] = &[[-0.2, -0.2], [5.0, -0.2], [5.0, 0.0], [-0.2, 0.0]];
    let list = "handrail_ends;walls=IfcWall;floors=IfcSlab";
    let is_kind = |name: &str, kind: &str| {
        json!({"kind": "compare", "operator": "equals", "left": field(name),
               "right": {"kind": "literal", "value": {"type": "string", "value": kind}}})
    };
    for place in PLACES {
        for (rail, start, foot) in [(&met, 0.0, 0.0), (&short, 0.3, 0.25)] {
            let model = from_the_side(
                &[
                    ("IFCRAILING", rail, [0.5, 0.54]),
                    ("IFCWALL", wall, [-1.0, 2.0]),
                    ("IFCSLAB", floor, [-1.0, 2.0]),
                ],
                place,
            );
            for (at, height, gap, kind) in [
                (moved([start, 0.52], place), 0.9, start, "wall"),
                (moved([3.98, 0.52], place), foot, foot, "floor"),
            ] {
                let end = json!({"kind": "and", "operands": [
                    lies(&[("x", at[0]), ("y", at[1]), ("z", height),
                           ("ahead", gap), ("nearest", gap), (kind, gap)]),
                    is_kind("ahead_kind", kind),
                    is_kind("nearest_kind", kind),
                ]});
                assert_eq!(
                    of_kind(
                        "IfcRailing",
                        "member-places-rail-ends",
                        &model,
                        &count_is(list, &end, 1)
                    ),
                    (0, 0),
                    "{kind} {gap} at {place:?}"
                );
            }
        }
    }
}
