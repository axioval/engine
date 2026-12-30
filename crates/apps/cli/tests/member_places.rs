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
    let report = report(kind, name, model, requirement);
    let count = |key: &str| {
        report[key]
            .as_array()
            .unwrap_or_else(|| panic!("{report:#}"))
            .len()
    };
    (count("findings"), count("not_evaluated"))
}

/// The report on `requirement` of every object of `kind`.
fn report(kind: &str, name: &str, model: &str, requirement: &Value) -> Value {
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
    let mut result: Value = serde_json::from_str(&text).unwrap();
    result["report"].take()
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

/// `model` with a railing of `height` along each of `sides` of `outline`, both
/// drawn at `place`.
fn railed(
    model: &str,
    outline: &[[f64; 2]],
    place: ([f64; 2], f64),
    sides: &[usize],
    height: f64,
) -> String {
    let mut text = String::new();
    for &side in sides {
        let id = 20_000 + 100 * side;
        let (a, b) = (outline[side], outline[(side + 1) % outline.len()]);
        let length = (b[0] - a[0]).hypot(b[1] - a[1]);
        // Its left is inside: the outline runs counter-clockwise.
        let inwards = [-(b[1] - a[1]) / length, (b[0] - a[0]) / length];
        let inner = |[x, y]: [f64; 2]| [x + 0.05 * inwards[0], y + 0.05 * inwards[1]];
        let corners = [a, b, inner(b), inner(a)].map(|corner| {
            let [x, y] = moved(corner, place);
            format!("({x:?},{y:?})")
        });
        writeln!(
            text,
            "#{id}=IFCCARTESIANPOINTLIST2D(({}),$);\n\
             #{}=IFCINDEXEDPOLYCURVE(#{id},(IFCLINEINDEX((1,2,3,4,1))),.F.);\n\
             #{}=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{});\n\
             #{}=IFCCARTESIANPOINT((0.,0.,3.));\n\
             #{}=IFCAXIS2PLACEMENT3D(#{},$,$);\n\
             #{}=IFCEXTRUDEDAREASOLID(#{},#{},#4,{height:?});\n\
             #{}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{}=IFCRAILING('{id:022}',$,$,$,$,$,#{},$,.GUARDRAIL.);",
            corners.join(","),
            id + 1,
            id + 2,
            id + 1,
            id + 3,
            id + 4,
            id + 3,
            id + 5,
            id + 2,
            id + 4,
            id + 6,
            id + 5,
            id + 7,
            id + 6,
            id + 8,
            id + 7,
        )
        .unwrap();
    }
    model.replace("ENDSEC;\nEND-ISO", &(text + "ENDSEC;\nEND-ISO"))
}

/// #676, #677: a slab with nine edges, one of them open and one with a guard
/// too low: the finding names both, with their ends, and says of each what was
/// measured and what was asked for.
#[test]
fn a_finding_names_the_edges_that_are_not_guarded() {
    let outline: Vec<[f64; 2]> = (0..9)
        .map(|corner| {
            let angle = f64::from(corner) * std::f64::consts::TAU / 9.0;
            [5.0 * angle.cos(), 5.0 * angle.sin()]
        })
        .collect();
    let edges = "guard_edges;barrier_gap=0.1;platform_gap=0.1;landing_gap=0.3;landing_width=0.3;\
                 climb_distance=0.3;climb_side=0.1;surfaces=IfcSlab;barriers=IfcRailing;climbables=IfcFurniture;\
                 corner=30";
    let metres = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m"}});
    let guarded = json!({"kind": "aggregate", "function": "all",
        "over": {"kind": "measured", "name": edges},
        "value": {"kind": "compare", "operator": "greaterThanOrEquals",
                  "left": {"kind": "coalesce", "operands": [field("guarded_height"), metres(0.0)]},
                  "right": metres(1.0)}});
    for (name, place) in [
        ("nine-edges", ([0.0; 2], 0.0)),
        ("nine-edges-turned", ([1200.0, 450.0], 0.6)),
    ] {
        let slab = model(&outline, place, FIRST);
        let high: Vec<usize> = (0..9).filter(|side| ![3, 7].contains(side)).collect();
        let text = railed(&slab, &outline, place, &high, 1.1);
        let text = railed(&text, &outline, place, &[7], 0.9);
        let report = report("IfcSlab", name, &text, &guarded);
        let findings = report["findings"].as_array().unwrap();
        assert_eq!(findings.len(), 1, "{report:#}");
        assert!(findings[0].get("comparison").is_none(), "{report:#}");
        let entry = findings[0]["explanation"]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["kind"] == "aggregate")
            .unwrap();
        // A stretch ends where the railing of the next side comes near; the
        // three of a side are told as one (#682).
        let named = entry["members"]["members"].as_array().unwrap();
        assert_eq!(named.len(), 2, "{entry:#}");
        assert!(entry["members"].get("more").is_none(), "{entry:#}");
        for (side, height) in [(3, 0.0), (7, 0.9)] {
            let ends = [side, side + 1].map(|corner| moved(outline[corner % 9], place));
            let near = |at: &Value, [x, y]: [f64; 2]| {
                let [east, north, up] = [0, 1, 2].map(|axis| at[axis].as_f64().unwrap());
                (east - x).hypot(north - y) < 1e-6 && (up - 3.0).abs() < 1e-6
            };
            let edge = named
                .iter()
                .find(|edge| {
                    let (start, end) = (&edge["place"]["start"], &edge["place"]["end"]);
                    near(start, ends[0]) && near(end, ends[1])
                        || near(start, ends[1]) && near(end, ends[0])
                })
                .unwrap_or_else(|| panic!("{name}: side {side} is not named: {entry:#}"));
            assert_eq!(edge["joined"], 3, "{edge:#}");
            let whole = (ends[1][0] - ends[0][0]).hypot(ends[1][1] - ends[0][1]);
            let length = edge["length"].as_f64().unwrap();
            assert!((length - whole).abs() < 1e-6, "{edge:#}");
            let compared = &edge["comparison"];
            let value = compared["value"]["lower"].as_f64().unwrap();
            assert!((value - height).abs() < 1e-6, "{edge:#}");
            assert_eq!(compared["value"]["unit"], "m");
            assert_eq!(
                compared["compared"],
                json!({"kind": "field", "field": "guarded_height"})
            );
            assert_eq!(compared["atLeast"]["amount"]["lower"], 1.0, "{edge:#}");
        }
    }
}

/// #682: of more edges than a finding names, it names the longest.
#[test]
fn a_finding_names_the_longest_of_many_open_edges() {
    // A comb: teeth 0.1 m wide and as far apart, a long side at its back.
    let mut outline = vec![[0.0, 0.0], [6.0, 0.0]];
    for tooth in (0..30).rev() {
        let x = 0.2 * f64::from(tooth);
        outline.extend([[x + 0.1, 0.3], [x + 0.1, 0.2], [x, 0.2]]);
        if tooth > 0 {
            outline.push([x, 0.3]);
        }
    }
    let edges = format!("{EDGES};barriers=IfcRailing;climbables=IfcFurniture;corner=30");
    let guarded = json!({"kind": "aggregate", "function": "all",
        "over": {"kind": "measured", "name": edges},
        "value": {"kind": "isDefined", "operand": field("guarded_height")}});
    let report = report(
        "IfcSlab",
        "comb",
        &model(&outline, ([0.0; 2], 0.0), FIRST),
        &guarded,
    );
    let entries = report["findings"][0]["explanation"]["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("{report:#}"));
    let members = entries
        .iter()
        .find_map(|entry| entry.get("members"))
        .unwrap();
    let named = members["members"].as_array().unwrap();
    assert_eq!(named.len(), 16, "{members:#}");
    let lengths: Vec<f64> = named
        .iter()
        .map(|edge| edge["length"].as_f64().unwrap())
        .collect();
    assert!((lengths[0] - 6.0).abs() < 1e-6, "{lengths:?}");
    assert!(
        lengths.windows(2).all(|pair| pair[0] >= pair[1]),
        "{lengths:?}"
    );
    let told: u64 = named
        .iter()
        .map(|edge| edge["joined"].as_u64().unwrap_or(1))
        .sum();
    assert_eq!(told + members["more"].as_u64().unwrap(), members["of"]);
}

/// #678: a flight between walls, one with a railing before the drop, one open
/// there and one whose railing has a gap, wherever it stands: the finding
/// names the one side, how high it is guarded and how far it is down.
#[test]
#[allow(clippy::too_many_lines)] // One model for each of four cases.
fn the_open_side_of_a_flight_is_told_from_a_guarded_one() {
    // Seven risers of 0.17 m, goings of 0.28 m, climbing along x.
    let mut profile = vec![[0.0, 0.0], [1.96, 0.0]];
    for step in (1..=7).rev() {
        let (x, z) = (0.28 * f64::from(step), 0.17 * f64::from(step));
        profile.push([x, z]);
        profile.push([x - 0.28, z]);
    }
    let pitch = |x: f64| 0.17 + x * 0.17 / 0.28;
    let rail = |from: f64, to: f64| {
        [
            [from, pitch(from) + 0.1],
            [to, pitch(to) + 0.1],
            [to, pitch(to) + 0.9],
            [from, pitch(from) + 0.9],
        ]
    };
    let (whole, lower, upper) = (rail(0.0, 1.68), rail(0.0, 0.6), rail(1.1, 1.68));
    let wall: &[[f64; 2]] = &[[-0.5, 0.0], [2.5, 0.0], [2.5, 4.0], [-0.5, 4.0]];
    let floor: &[[f64; 2]] = &[[-1.0, -0.2], [3.0, -0.2], [3.0, 0.0], [-1.0, 0.0]];
    let sides = "flight_sides;barriers=IfcWall,IfcRailing;landings=IfcSlab;barrier_gap=0.12;\
                 platform_gap=0.1;landing_gap=0.3;landing_width=0.3";
    let metres = |value: f64| json!({"kind": "literal", "value": {"type": "quantity", "value": value, "unit": "m"}});
    let compare = |name: &str, none: f64, operator: &str, bound: f64| {
        json!({"kind": "compare", "operator": operator, "right": metres(bound),
               "left": {"kind": "coalesce", "operands": [field(name), metres(none)]}})
    };
    let guarded = json!({"kind": "aggregate", "function": "all",
        "over": {"kind": "measured", "name": sides},
        "value": {"kind": "or", "operands": [
            compare("landing_fall", 100.0, "lessThanOrEquals", 0.5),
            compare("guarded_height", 0.0, "greaterThanOrEquals", 0.9)]}});
    let share = |least: f64, most: f64| {
        json!({"kind": "aggregate", "function": "any",
            "over": {"kind": "measured", "name": sides},
            "value": {"kind": "and", "operands": [
                {"kind": "not", "operand": field("left")},
                {"kind": "between", "operand": field("barrier_share"),
                 "low": {"kind": "literal", "value": {"type": "number", "value": least}},
                 "high": {"kind": "literal", "value": {"type": "number", "value": most}},
                 "lowInclusive": true, "highInclusive": true}]}})
    };
    let left = ("IFCWALL", wall, [1.2, 1.4]);
    let right = |profile| ("IFCRAILING", profile, [-0.05, 0.0]);
    let cases = [
        (
            "walls",
            vec![left, ("IFCWALL", wall, [-0.2, 0.0])],
            true,
            1.0,
        ),
        ("railed", vec![left, right(&whole[..])], true, 1.0),
        ("open", vec![left], false, 0.0),
        (
            "gap",
            vec![left, right(&lower[..]), right(&upper[..])],
            false,
            0.86,
        ),
    ];
    for (name, beside, holds, along) in cases {
        for place in PLACES {
            let mut bodies: Vec<Drawn<'_>> = vec![
                ("IFCSTAIRFLIGHT", &profile, [0.0, 1.2]),
                ("IFCSLAB", floor, [-2.0, 3.4]),
            ];
            bodies.extend(beside.iter().copied());
            let model = from_the_side(&bodies, place);
            let kind = "IfcStairFlight";
            let test = format!("flight-sides-{name}");
            assert_eq!(
                of_kind(kind, &test, &model, &share(along - 0.06, along)),
                (0, 0),
                "{name} at {place:?}"
            );
            let report = report(kind, &test, &model, &guarded);
            assert!(
                report["not_evaluated"].as_array().is_none_or(Vec::is_empty),
                "{name}: {report:#}"
            );
            let findings = report["findings"].as_array().unwrap();
            assert_eq!(
                findings.is_empty(),
                holds,
                "{name} at {place:?}: {report:#}"
            );
            let Some(finding) = findings.first() else {
                continue;
            };
            let members = finding["explanation"]["entries"]
                .as_array()
                .unwrap()
                .iter()
                .find_map(|entry| entry.get("members"))
                .unwrap();
            let named = members["members"].as_array().unwrap();
            assert_eq!((named.len(), &members["of"]), (1, &json!(2)), "{members:#}");
            // The right side, from the first nosing to the last.
            for (end, x) in [("start", 0.0), ("end", 1.68)] {
                let [east, north] = moved([x, 0.0], place);
                let at = &named[0]["place"][end];
                let off = [(0, east), (1, north), (2, pitch(x))]
                    .map(|(axis, wanted)| (at[axis].as_f64().unwrap() - wanted).abs());
                assert!(off.iter().all(|off| *off < 1e-4), "{name}: {members:#}");
            }
            assert!(named[0]["key"].is_string(), "{members:#}");
        }
    }
}
