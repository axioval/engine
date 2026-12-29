//! Seven requirements of freely available building and safety rules the
//! second sample (#622) found no composition for, each composed as a rule and
//! run through the real binary on a model that keeps it and on ones that do
//! not. The eighth, a vehicle ahead of a work area, is in `body_stations.rs`.
//!
//! The figures are examples, as in `docs/src/requirement-coverage.md`.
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

const KINDS: [&str; 10] = [
    "IfcRailing",
    "IfcSlab",
    "IfcWall",
    "IfcPlate",
    "IfcFooting",
    "IfcCovering",
    "IfcStairFlight",
    "IfcPipeSegment",
    "IfcBuildingElementProxy",
    "IfcBeam",
];

fn kind(name: &str) -> String {
    format!("axioval:example.ifc.{}", name.to_lowercase())
}

fn of_kind(name: &str) -> Value {
    json!({"kind": "entityType", "objectType": kind(name), "includeSubtypes": true})
}

/// A rule: what it selects, what it requires, and the selector `@others` its
/// requirement may name.
struct Rule {
    selects: Value,
    requires: Value,
    others: Value,
}

/// `held`, `broken`, or why it is open.
fn check(name: &str, model: &str, rule: &Rule) -> String {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("requirement-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let bound = |id: &str, name: &str| {
        json!({"id": id, "name": {"default": name, "translations": {}},
               "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": name}],
               "citations": []})
    };
    let mut definitions = read("definitions.json");
    for name in KINDS {
        definitions["objectTypes"][kind(name)] = bound(&kind(name), name);
    }
    definitions["propertySets"]["t:Stated"] = bound("t:Stated", "Stated");
    for (name, values) in [("Yes", "boolean"), ("Run", "quantity")] {
        let id = format!("t:{name}");
        definitions["properties"][&id] = bound(&id, name);
        definitions["properties"][&id]["valueKind"] = json!(values);
    }
    definitions["properties"]["t:Run"]["unitDimension"] = json!("length");
    let capability = "axioval:capability.expression";
    let mut parameters = registry_signature(capability);
    parameters["others"] = json!({"id": "others", "name": {"default": "others", "translations": {}},
        "kind": "selector", "required": true, "allowedValues": [], "citations": []});
    definitions["definitions"]["axioval:example.under-test"] = json!({
        "id": "axioval:example.under-test",
        "name": {"default": "Under test", "translations": {}},
        "description": {"default": "The requirement under test.", "translations": {}},
        "capability": capability,
        "parameters": parameters,
        "citations": [],
        "tags": [],
    });
    let mut ruleset = read("ruleset.json");
    ruleset["schemaVersion"] = json!("0.3.0");
    let stated = &mut ruleset["root"]["rules"][0];
    stated["id"] = json!("under-test");
    stated["definitionId"] = json!("axioval:example.under-test");
    stated["parameters"] = json!({
        "requirement": {"type": "expression", "value": rule.requires},
        "others": {"type": "selector", "value": rule.others}});
    stated["applicability"]["groups"]["walls"]["selector"] = rule.selects.clone();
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
    let of = |key: &str| result["report"][key].as_array().unwrap().clone();
    if !of("findings").is_empty() {
        return "broken".to_owned();
    }
    of("not_evaluated").first().map_or_else(
        || "held".to_owned(),
        |open| open["message"].as_str().unwrap().to_owned(),
    )
}

/// A part of a body: its outline in x and z, and the values of y it lies
/// between.
type Part = (Vec<[f64; 2]>, [f64; 2]);

fn block(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Part {
    let outline = vec![[x[0], z[0]], [x[1], z[0]], [x[1], z[1]], [x[0], z[1]]];
    (outline, y)
}

/// An object of a class, with what it states of itself.
struct Thing {
    class: &'static str,
    parts: Vec<Part>,
    yes: Option<bool>,
    run: Option<f64>,
}

fn thing(class: &'static str, parts: Vec<Part>) -> Thing {
    Thing {
        class,
        parts,
        yes: None,
        run: None,
    }
}

impl Thing {
    fn stating(mut self, yes: bool) -> Self {
        self.yes = Some(yes);
        self
    }
}

const PLACES: [([f64; 2], f64); 3] = [
    ([0.0; 2], 0.0),
    ([31.25, -12.5], 0.3),
    ([4_120.0, 5_653.0], 2.1),
];

/// The model of `things`, turned about the origin and moved; each pair of
/// `joined`, by their number, connected at ports.
#[allow(clippy::too_many_lines)]
fn model(things: &[Thing], joined: &[(usize, usize)], (at, turn): ([f64; 2], f64)) -> String {
    let (sin, cos) = turn.sin_cos();
    let mut text = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');\n\
         FILE_NAME('m.ifc','2026-12-29T00:00:00',(''),(''),'','','');\n\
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
    for (index, thing) in things.iter().enumerate() {
        let id = 1000 * (index + 1);
        let mut solids = Vec::new();
        for (number, (outline, y)) in thing.parts.iter().enumerate() {
            let n = id + 10 * (number + 1);
            let mut points: Vec<String> = Vec::new();
            for (corner, [x, z]) in outline.iter().enumerate() {
                points.push(format!("#{}{corner:02}", n + 100_000));
                writeln!(
                    text,
                    "#{}{corner:02}=IFCCARTESIANPOINT(({x:?},{z:?}));",
                    n + 100_000
                )
                .unwrap();
            }
            points.push(points[0].clone());
            writeln!(
                text,
                "#{}=IFCPOLYLINE(({}));\n\
                 #{}=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{});\n\
                 #{}=IFCCARTESIANPOINT((0.,{:?},0.));\n\
                 #{}=IFCAXIS2PLACEMENT3D(#{},#3,#14);\n\
                 #{}=IFCEXTRUDEDAREASOLID(#{},#{},#4,{:?});",
                n + 1,
                points.join(","),
                n + 2,
                n + 1,
                n + 3,
                y[1],
                n + 4,
                n + 3,
                n + 5,
                n + 2,
                n + 4,
                y[1] - y[0],
            )
            .unwrap();
            solids.push(format!("#{}", n + 5));
        }
        let tail = match thing.class {
            "IFCSTAIRFLIGHT" => "$,$,$,$,$,$",
            _ => "$,$",
        };
        writeln!(
            text,
            "#{}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',({}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{id}={}('{id:022}',$,$,$,$,#13,#{},{tail});",
            id + 1,
            solids.join(","),
            id + 2,
            id + 1,
            thing.class,
            id + 2,
        )
        .unwrap();
        let yes = thing
            .yes
            .map(|yes| format!("'Yes',$,IFCBOOLEAN(.{}.)", if yes { "T" } else { "F" }));
        let run = thing
            .run
            .map(|run| format!("'Run',$,IFCPOSITIVELENGTHMEASURE({run:?})"));
        let mut stated = Vec::new();
        for (number, value) in [yes, run].into_iter().flatten().enumerate() {
            writeln!(
                text,
                "#{}=IFCPROPERTYSINGLEVALUE({value},$);",
                id + 3 + number
            )
            .unwrap();
            stated.push(format!("#{}", id + 3 + number));
        }
        if !stated.is_empty() {
            writeln!(
                text,
                "#{}=IFCPROPERTYSET('{:022}',$,'Stated',$,({}));\n\
                 #{}=IFCRELDEFINESBYPROPERTIES('{:022}',$,$,$,(#{id}),#{});",
                id + 5,
                id + 5,
                stated.join(","),
                id + 6,
                id + 6,
                id + 5,
            )
            .unwrap();
        }
    }
    for (index, (from, to)) in joined.iter().enumerate() {
        let port = 900_000 + 10 * index;
        for (port, thing) in [(port, from), (port + 1, to)] {
            writeln!(
                text,
                "#{port}=IFCDISTRIBUTIONPORT('{port:022}',$,$,$,$,$,$,.SOURCEANDSINK.,.PIPE.,$);\n\
                 #{nest}=IFCRELNESTS('{nest:022}',$,$,$,#{thing},(#{port}));",
                nest = port + 2,
                thing = 1000 * (thing + 1),
            )
            .unwrap();
        }
        writeln!(
            text,
            "#{id}=IFCRELCONNECTSPORTS('{id:022}',$,$,$,#{port},#{next},$);",
            id = port + 4,
            next = port + 1,
        )
        .unwrap();
    }
    text + "ENDSEC;\nEND-ISO-10303-21;\n"
}

fn read(set: &str, name: &str) -> Value {
    json!({"kind": "property", "propertySet": set, "property": name})
}

fn measured(name: &str) -> Value {
    read("axioval:measured", name)
}

fn member(name: &str) -> Value {
    read("axioval:member", name)
}

fn compare(left: &Value, operator: &str, value: &Value) -> Value {
    json!({"kind": "compare", "operator": operator, "left": left,
           "right": {"kind": "literal", "value": value}})
}

fn metres(value: f64) -> Value {
    json!({"type": "quantity", "value": value, "unit": "m"})
}

fn stated(yes: bool) -> Value {
    compare(
        &read("t:Stated", "t:Yes"),
        "equals",
        &json!({"type": "boolean", "value": yes}),
    )
}

fn all_of(operands: &[Value]) -> Value {
    json!({"kind": "and", "operands": operands})
}

fn any_of(operands: &[Value]) -> Value {
    json!({"kind": "or", "operands": operands})
}

/// `value` holds of every member of `list`.
fn every(list: &str, value: &Value) -> Value {
    json!({"kind": "aggregate", "function": "all",
           "over": {"kind": "measured", "name": list}, "value": value})
}

/// Workplaces: the gap between a guard and the floor is at most 0.18 m. The
/// railing is one object, its posts on the floor.
#[test]
fn a_guard_leaves_little_room_above_the_floor() {
    let rule = Rule {
        selects: of_kind("IfcRailing"),
        requires: every(
            "underside_gaps;over=@others;support_width=0.06",
            &compare(&member("greatest"), "lessThanOrEquals", &metres(0.18)),
        ),
        others: of_kind("IfcSlab"),
    };
    for place in PLACES {
        // The infill keeps its distance, or rises along the run.
        for (low, high, expected) in [
            (0.17, 0.17, "held"),
            (0.19, 0.19, "broken"),
            (0.1, 0.2, "broken"),
        ] {
            let mut parts: Vec<Part> = [0.0, 1.0, 2.0]
                .map(|x| block([x, x + 0.05], [-0.025, 0.025], [0.0, 1.0]))
                .to_vec();
            parts.push((
                vec![[0.0, low], [2.05, high], [2.05, 0.9], [0.0, 0.9]],
                [-0.01, 0.01],
            ));
            let text = model(
                &[
                    thing("IFCRAILING", parts),
                    thing(
                        "IFCSLAB",
                        vec![block([-1.0, 4.0], [-2.0, 0.3], [-0.2, 0.0])],
                    ),
                ],
                &[],
                place,
            );
            assert_eq!(check("guard", &text, &rule), expected, "{low} to {high}");
        }
    }
}

/// Construction work, in two documents: an excavation with upright walls
/// left unsecured is at most 1.25 m deep, and somebody stated that nothing
/// impairs their stability. Ground and floor both fall.
#[test]
fn an_unsecured_trench_is_shallow_everywhere_and_stated_stable() {
    let rule = Rule {
        selects: of_kind("IfcBuildingElementProxy"),
        requires: all_of(&[
            every(
                "surface_distances",
                &compare(&member("greatest"), "lessThanOrEquals", &metres(1.25)),
            ),
            stated(true),
        ]),
        others: of_kind("IfcSlab"),
    };
    for place in PLACES {
        let pit = |deepest: f64| {
            // 1 m deep at one end.
            thing(
                "IFCBUILDINGELEMENTPROXY",
                vec![(
                    vec![[0.0, 9.0], [10.0, 9.4 - deepest], [10.0, 9.4], [0.0, 10.0]],
                    [0.0, 0.8],
                )],
            )
        };
        let ask = |pit: Thing| check("trench", &model(&[pit], &[], place), &rule);
        assert_eq!(ask(pit(1.2).stating(true)), "held");
        assert_eq!(ask(pit(1.3).stating(true)), "broken");
        assert_eq!(ask(pit(1.2).stating(false)), "broken");
        // Nobody said, which is a finding of its own: it never passes.
        assert_eq!(ask(pit(1.2)), "broken");
    }
}

/// Construction work: where a workplace lies over another and both are in use
/// at once, as the schedule states, a net or canopy covers all of the overlap.
#[test]
fn a_workplace_below_another_is_covered_where_they_overlap() {
    let covered = |name: &str| {
        measured(&format!(
            "{name};by=@others;shared_with=IfcSlab;horizontal=0;between=true"
        ))
    };
    let rule = Rule {
        selects: of_kind("IfcFooting"),
        requires: any_of(&[
            stated(false),
            compare(
                &covered("counterpart_whole"),
                "equals",
                &json!({"type": "quantity", "value": 0.0, "unit": "m2"}),
            ),
            compare(
                &covered("counterpart_uncovered_share"),
                "lessThanOrEquals",
                &json!({"type": "number", "value": 0.001}),
            ),
        ]),
        others: of_kind("IfcPlate"),
    };
    for place in PLACES {
        let ask = |at_once: bool, above: f64, net: Option<f64>| {
            let mut things = vec![
                thing(
                    "IFCFOOTING",
                    vec![block([0.0, 10.0], [0.0, 2.0], [0.0, 0.2])],
                )
                .stating(at_once),
                thing(
                    "IFCSLAB",
                    vec![block([above, 17.0], [0.0, 2.0], [5.0, 5.2])],
                ),
            ];
            things.extend(net.map(|from| {
                thing(
                    "IFCPLATE",
                    vec![block([from, 17.0], [0.0, 2.0], [3.0, 3.02])],
                )
            }));
            check("workplaces", &model(&things, &[], place), &rule)
        };
        assert_eq!(ask(true, 7.0, Some(7.0)), "held");
        assert_eq!(ask(true, 7.0, Some(8.5)), "broken");
        assert_eq!(ask(true, 7.0, None), "broken");
        assert_eq!(ask(false, 7.0, None), "held");
        // Beside one another they need none.
        assert_eq!(ask(true, 11.0, None), "held");
    }
}

/// Timber construction: where a wall of lower resistance joins one of higher,
/// the cladding of the latter runs on between them.
#[test]
fn cladding_runs_on_behind_a_joining_wall() {
    let of = |name: &str| {
        measured(&format!(
            "{name};by=@others;shared_with=IfcWall;horizontal=0;meeting=face;gap=0.0125;between=true"
        ))
    };
    let rule = Rule {
        selects: of_kind("IfcBeam"),
        requires: all_of(&[
            compare(
                &of("counterpart_whole"),
                "greaterThan",
                &json!({"type": "quantity", "value": 0.1, "unit": "m2"}),
            ),
            compare(
                &of("counterpart_uncovered_share"),
                "lessThanOrEquals",
                &json!({"type": "number", "value": 0.001}),
            ),
        ]),
        others: of_kind("IfcCovering"),
    };
    for place in PLACES {
        let ask = |boards: &[[f64; 2]]| {
            let mut things = vec![
                thing(
                    "IFCBEAM",
                    vec![block([-0.1, 0.1], [0.0125, 4.0], [0.0, 3.0])],
                ),
                thing("IFCWALL", vec![block([-3.0, 3.0], [-0.3, 0.0], [0.0, 3.0])]),
            ];
            things.extend(
                boards
                    .iter()
                    .map(|x| thing("IFCCOVERING", vec![block(*x, [0.0, 0.0125], [0.0, 3.0])])),
            );
            check("cladding", &model(&things, &[], place), &rule)
        };
        assert_eq!(ask(&[[-3.0, 3.0]]), "held");
        assert_eq!(ask(&[[-3.0, 0.03], [0.05, 3.0]]), "broken");
        assert_eq!(ask(&[[-3.0, -0.1], [0.1, 3.0]]), "broken");
    }
}

/// Sales premises: a stair has a handrail on both sides, none with a loose
/// end. Two rules, one of the flight and one of its rails.
#[test]
fn a_stair_has_handrails_on_both_sides_without_loose_ends() {
    let both_sides = Rule {
        selects: of_kind("IfcStairFlight"),
        requires: every(
            "handrail_stretches;rails=@others;reach_across=0.2;reach_above=1.2",
            &compare(
                &member("sides"),
                "equals",
                &json!({"type": "number", "value": 2.0}),
            ),
        ),
        others: of_kind("IfcRailing"),
    };
    let ahead = member("ahead");
    let no_loose_end = Rule {
        selects: of_kind("IfcRailing"),
        requires: every(
            "handrail_ends;walls=@others;floors=IfcSlab,IfcStairFlight",
            &all_of(&[
                json!({"kind": "isDefined", "operand": ahead}),
                compare(&ahead, "lessThanOrEquals", &metres(0.02)),
            ]),
        ),
        others: of_kind("IfcWall"),
    };
    // Led down to the floor before the flight, along its pitch, and level to
    // the wall behind it.
    let under = |x: f64| 1.03 + 0.17 / 0.28 * x;
    let rail = |foot: f64, y: f64| {
        let outline = vec![
            [-0.3, foot],
            [-0.26, foot],
            [-0.26, under(-0.26)],
            [0.84, under(0.84)],
            [1.2, under(0.84)],
            [1.2, under(0.84) + 0.04],
            [0.84, under(0.84) + 0.04],
            [-0.3, under(-0.3) + 0.04],
        ];
        thing("IFCRAILING", vec![(outline, [y, y + 0.04])])
    };
    let site = |rails: Vec<Thing>| {
        let mut things = vec![
            thing(
                "IFCSTAIRFLIGHT",
                vec![(
                    vec![
                        [0.0, 0.0],
                        [0.84, 0.0],
                        [0.84, 0.51],
                        [0.56, 0.51],
                        [0.56, 0.34],
                        [0.28, 0.34],
                        [0.28, 0.17],
                        [0.0, 0.17],
                    ],
                    [0.5, 1.7],
                )],
            ),
            thing("IFCWALL", vec![block([1.2, 1.4], [-1.0, 3.0], [0.0, 3.0])]),
            thing(
                "IFCSLAB",
                vec![block([-2.0, 1.2], [-1.0, 3.0], [-0.2, 0.0])],
            ),
        ];
        things.extend(rails);
        things
    };
    for place in PLACES {
        let ask = |rails: Vec<Thing>| {
            let text = model(&site(rails), &[], place);
            [&both_sides, &no_loose_end].map(|rule| check("handrails", &text, rule))
        };
        assert_eq!(
            ask(vec![rail(0.0, 0.44), rail(0.0, 1.72)]),
            ["held", "held"]
        );
        assert_eq!(ask(vec![rail(0.0, 0.44)]), ["broken", "held"]);
        assert_eq!(
            ask(vec![rail(0.0, 0.44), rail(0.5, 1.72)]),
            ["held", "broken"]
        );
    }
}

/// Services: combustible insulation (`Yes`) of a pipe begins no less than
/// 500 mm along the pipe from the piece passing through a wall, which has none.
/// Two rules, one of the pieces beside it and one of that piece.
#[test]
fn combustible_insulation_keeps_away_from_a_penetration() {
    let length = measured(
        "network_length;to=@others;direction=either;measure=least;elements=IfcPipeSegment;\
         value=t:Stated/t:Run",
    );
    let combustible = json!({"kind": "property", "propertySet": "t:Stated", "property": "t:Yes",
                             "operator": "equals", "value": {"type": "boolean", "value": true}});
    let through_a_wall = json!({"kind": "related", "path": ["axioval:derived.intersects"],
                                "selector": of_kind("IfcWall")});
    let penetrating = json!({"kind": "allOf",
                             "operands": [of_kind("IfcPipeSegment"), through_a_wall]});
    let beside = Rule {
        selects: json!({"kind": "allOf", "operands": [of_kind("IfcPipeSegment"), combustible]}),
        requires: any_of(&[
            json!({"kind": "isUndefined", "operand": length}),
            compare(&length, "greaterThanOrEquals", &metres(0.5)),
        ]),
        others: penetrating.clone(),
    };
    let within = Rule {
        selects: penetrating.clone(),
        requires: stated(false),
        others: penetrating,
    };
    for place in PLACES {
        // Through the wall, then a bend up, then on with other insulation.
        let laid = |first: f64, up: f64, wall: bool, through: bool| {
            let pipe = |x: [f64; 2], z: [f64; 2], run: f64, combustible: bool| {
                let mut pipe = thing("IFCPIPESEGMENT", vec![block(x, [0.0, 0.05], z)]);
                (pipe.yes, pipe.run) = (Some(combustible), Some(run));
                pipe
            };
            let bend = 0.1 + first;
            let mut things = vec![
                pipe([-0.1, 0.1], [1.0, 1.05], 0.2, through),
                pipe([0.1, bend], [1.0, 1.05], first, false),
                pipe([bend, bend + 0.05], [1.0, 1.0 + up], up, false),
                pipe([bend, bend + 0.05], [1.0 + up, 3.0], 2.0 - up, true),
            ];
            if wall {
                things.push(thing(
                    "IFCWALL",
                    vec![block([-0.1, 0.1], [-1.0, 1.0], [0.0, 3.0])],
                ));
            }
            let joined = [(0, 1), (1, 2), (2, 3)];
            let text = model(&things, &joined, place);
            [&beside, &within].map(|rule| check("insulation", &text, rule))
        };
        let ask = |first, up, wall| laid(first, up, wall, false);
        assert_eq!(ask(0.3, 0.25, true), ["held", "held"]);
        assert_eq!(ask(0.3, 0.15, true), ["broken", "held"]);
        // Without a penetration nothing is required.
        assert_eq!(ask(0.3, 0.15, false), ["held", "held"]);
        // Insulated so through the wall itself.
        assert_eq!(laid(0.3, 0.25, true, true), ["held", "broken"]);
    }
}
