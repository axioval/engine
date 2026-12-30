//! `axioval check` of rules over railings (#628, #623) and a trench end to end
//! through the real binary: tessellated bodies of an IFC file, turned and far
//! from the origin.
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

/// Every object of `kind` in `model` checked against `requirement`: the saved
/// result.
fn check(name: &str, model: &str, kind: &str, requirement: &Value) -> Value {
    check_with(name, model, kind, requirement, &[])
}

/// [`check`] with more arguments.
fn check_with(name: &str, model: &str, kind: &str, requirement: &Value, more: &[&str]) -> Value {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |file: &str| -> Value {
        serde_json::from_str(&std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap())
            .unwrap()
    };
    let mut definitions = read("definitions.json");
    definitions["objectTypes"]["axioval:example.ifc.under-test"] = json!({
        "id": "axioval:example.ifc.under-test",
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
        "kind": "entityType", "objectType": "axioval:example.ifc.under-test", "includeSubtypes": true});
    std::fs::write(dir.join("definitions.json"), definitions.to_string()).unwrap();
    std::fs::write(dir.join("ruleset.json"), ruleset.to_string()).unwrap();
    std::fs::write(dir.join("model.ifc"), model).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(&dir)
        .args(["check", "--model", "model.ifc", "--geometry"])
        .args(["--definitions", "definitions.json"])
        .args(["--ruleset", "ruleset.json", "--report", "result.json"])
        .args(more)
        .output()
        .unwrap();
    let text = std::fs::read_to_string(dir.join("result.json"))
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    serde_json::from_str(&text).unwrap()
}

/// A body of blocks, each its extents along x, y and z, turned about the
/// origin of its leg; its lower and upper side rise by `rise` along x.
#[derive(Clone)]
struct Block {
    x: [f64; 2],
    y: [f64; 2],
    z: [f64; 2],
    rise: [f64; 2],
    /// Where its leg begins, and by how much it is turned.
    leg: ([f64; 2], f64),
}

const fn block(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Block {
    Block {
        x,
        y,
        z,
        rise: [0.0; 2],
        leg: ([0.0; 2], 0.0),
    }
}

struct Body {
    kind: &'static str,
    /// Whether its blocks are one tessellation or an item each.
    one: bool,
    blocks: Vec<Block>,
}

fn slab(x: [f64; 2], y: [f64; 2]) -> Body {
    Body {
        kind: "IFCSLAB",
        one: true,
        blocks: vec![block(x, y, [-0.2, 0.0])],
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
        let id = 1000 * (index + 1);
        let groups: Vec<&[Block]> = if body.one {
            vec![&body.blocks[..]]
        } else {
            body.blocks.chunks(1).collect()
        };
        let mut items = Vec::new();
        for (group, blocks) in groups.into_iter().enumerate() {
            let (mut points, mut faces) = (Vec::new(), Vec::new());
            for block in blocks {
                let base = points.len();
                let (origin, turn) = block.leg;
                for side in 0..2 {
                    for (x, y) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                        let (x, y) = (block.x[x], block.y[y]);
                        points.push(format!(
                            "({:?},{:?},{:?})",
                            origin[0] + x * turn.cos() - y * turn.sin(),
                            origin[1] + x * turn.sin() + y * turn.cos(),
                            block.z[side] + block.rise[side] * x
                        ));
                    }
                }
                for face in [
                    [1, 4, 3],
                    [1, 3, 2],
                    [5, 6, 7],
                    [5, 7, 8],
                    [1, 2, 6],
                    [1, 6, 5],
                    [2, 3, 7],
                    [2, 7, 6],
                    [3, 4, 8],
                    [3, 8, 7],
                    [4, 1, 5],
                    [4, 5, 8],
                ] {
                    let [a, b, c] = face.map(|corner| corner + base);
                    faces.push(format!("({a},{b},{c})"));
                }
            }
            let item = id + 10 + 2 * group;
            writeln!(
                text,
                "#{}=IFCCARTESIANPOINTLIST3D(({}),$);\n\
                 #{item}=IFCTRIANGULATEDFACESET(#{},$,.T.,({}),$);",
                item + 1,
                points.join(","),
                item + 1,
                faces.join(","),
            )
            .unwrap();
            items.push(format!("#{item}"));
        }
        writeln!(
            text,
            "#{}=IFCSHAPEREPRESENTATION(#5,'Body','Tessellation',({}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{id}={}('{id:022}',$,$,$,$,#13,#{},$,$);",
            id + 1,
            items.join(","),
            id + 2,
            id + 1,
            body.kind,
            id + 2,
        )
        .unwrap();
    }
    text + "ENDSEC;\nEND-ISO-10303-21;\n"
}

/// No member of `list` has a `field` greater than `metres`.
fn at_most(list: &str, field: &str, metres: f64) -> Value {
    json!({"kind": "aggregate", "function": "none",
           "over": {"kind": "measured", "name": list},
           "value": {"kind": "compare", "operator": "greaterThan",
                     "left": {"kind": "property", "propertySet": "axioval:member",
                              "property": field},
                     "right": {"kind": "literal",
                               "value": {"type": "quantity", "value": metres, "unit": "m"}}}})
}

/// `held`, `broken`, or why it is open.
fn outcome(name: &str, model: &str, kind: &str, requirement: &Value) -> String {
    let result = check(name, model, kind, requirement);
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

const PLACES: [([f64; 3], f64); 3] = [
    ([0.0; 3], 0.0),
    ([30.0, -12.0, 4.0], 0.7),
    ([412_000.0, 5_653_000.0, 240.0], 2.1),
];

/// Bars 2 cm wide on a bottom rail 8 cm above the floor and between two
/// posts, all 11 cm apart but the sixth and seventh; and its length.
fn railing(sixth: f64) -> (Vec<Block>, f64) {
    let mut blocks = vec![block([0.0, 0.04], [-0.02, 0.02], [0.0, 1.0])];
    let mut x = 0.04;
    for index in 0..12 {
        x += if index == 6 { sixth } else { 0.11 };
        if index < 11 {
            blocks.push(block([x, x + 0.02], [-0.01, 0.01], [0.11, 1.0]));
            x += 0.02;
        }
    }
    blocks.push(block([x, x + 0.04], [-0.02, 0.02], [0.0, 1.0]));
    let end = x + 0.04;
    blocks.push(block([0.0, end], [-0.015, 0.015], [0.08, 0.11]));
    blocks.push(block([0.0, end], [-0.025, 0.025], [1.0, 1.04]));
    (blocks, end)
}

fn rail(one: bool, blocks: Vec<Block>) -> Body {
    Body {
        kind: "IFCRAILING",
        one,
        blocks,
    }
}

const OPENINGS: &str = "barrier_openings;over=IfcSlab;to=0.9";

#[test]
fn no_sphere_passes_a_railing_of_one_body_or_of_many() {
    for (at, turn) in PLACES {
        for one in [true, false] {
            let ask = |sixth: f64| {
                let (blocks, _) = railing(sixth);
                let model = model(
                    &[slab([-1.0, 4.0], [-2.0, 0.3]), rail(one, blocks)],
                    at,
                    turn,
                );
                outcome(
                    "barrier-openings",
                    &model,
                    "IfcRailing",
                    &at_most(OPENINGS, "sphere", 0.12),
                )
            };
            assert_eq!(ask(0.11), "held");
            assert_eq!(ask(0.13), "broken");
        }
    }
}

#[test]
fn a_railing_around_a_corner_is_checked_on_both_legs() {
    for (at, turn) in PLACES {
        let ask = |second: f64| {
            let (mut blocks, end) = railing(0.11);
            // The next leg begins on the corner post, square to the first.
            let (more, _) = railing(second);
            blocks.extend(more.into_iter().map(|block| Block {
                leg: ([end - 0.02, -0.02], std::f64::consts::FRAC_PI_2),
                ..block
            }));
            let model = model(
                &[slab([-1.0, 4.0], [-2.0, 4.0]), rail(true, blocks)],
                at,
                turn,
            );
            outcome(
                "barrier-corner",
                &model,
                "IfcRailing",
                &at_most(OPENINGS, "sphere", 0.12),
            )
        };
        assert_eq!(ask(0.11), "held");
        assert_eq!(ask(0.14), "broken");
    }
}

#[test]
fn a_railing_with_no_floor_beneath_part_of_it_is_left_open() {
    let (blocks, _) = railing(0.11);
    let model = model(
        &[slab([-1.0, 0.8], [-2.0, 0.3]), rail(true, blocks)],
        PLACES[1].0,
        PLACES[1].1,
    );
    for list in [
        OPENINGS,
        "footholds;over=IfcSlab;from=0.2;to=0.6",
        "underside_gaps;over=IfcSlab;support_width=0.05;bridge=0.12",
    ] {
        let field = match list {
            OPENINGS => "sphere",
            _ if list.starts_with("footholds") => "depth",
            _ => "greatest",
        };
        let open = outcome(
            "barrier-open",
            &model,
            "IfcRailing",
            &at_most(list, field, 0.12),
        );
        assert!(open.contains("no selected surface lies beneath"), "{open}");
    }
}

#[test]
fn a_ledge_to_climb_on_is_found_by_height_and_depth() {
    for (at, turn) in PLACES {
        let ask = |ledge: Option<f64>| {
            let (mut blocks, end) = railing(0.11);
            // A rail 4 cm deep beside the bars.
            blocks.extend(ledge.map(|z| block([0.0, end], [0.01, 0.05], [z, z + 0.03])));
            let model = model(
                &[slab([-1.0, 4.0], [-2.0, 0.3]), rail(true, blocks)],
                at,
                turn,
            );
            outcome(
                "barrier-foothold",
                &model,
                "IfcRailing",
                &at_most("footholds;over=IfcSlab;from=0.15;to=0.6", "depth", 0.02),
            )
        };
        assert_eq!(ask(None), "held");
        assert_eq!(ask(Some(0.4)), "broken");
        assert_eq!(ask(Some(0.7)), "held");
    }
}

/// #623: posts on the floor and the infill 0.25 m above it.
#[test]
fn the_gap_beneath_a_raised_infill_is_found_beside_its_posts() {
    for (at, turn) in PLACES {
        let ask = |above: f64| {
            let mut blocks: Vec<Block> = [0.0, 1.0, 2.0]
                .map(|x| block([x, x + 0.05], [-0.025, 0.025], [0.0, 1.0]))
                .to_vec();
            blocks.push(block([0.0, 2.05], [-0.01, 0.01], [above, 0.9]));
            let model = model(
                &[slab([-1.0, 4.0], [-2.0, 0.3]), rail(true, blocks)],
                at,
                turn,
            );
            outcome(
                "barrier-underside",
                &model,
                "IfcRailing",
                &at_most(
                    "underside_gaps;over=IfcSlab;support_width=0.06",
                    "greatest",
                    0.12,
                ),
            )
        };
        assert_eq!(ask(0.25), "broken");
        assert_eq!(ask(0.1), "held");
    }
}

#[test]
fn a_trench_under_falling_ground_is_measured_where_it_is_deepest() {
    for (at, turn) in PLACES {
        // The excavation as one body: ground and floor both fall, the depth
        // growing from 1 m to 2 m.
        let pit = Body {
            kind: "IFCBUILDINGELEMENTPROXY",
            one: true,
            blocks: vec![Block {
                rise: [0.05, 0.15],
                ..block([0.0, 10.0], [0.0, 0.8], [9.0, 10.0])
            }],
        };
        let model = model(&[pit], at, turn);
        for (metres, expected) in [(1.75, "broken"), (2.01, "held")] {
            assert_eq!(
                outcome(
                    "barrier-trench",
                    &model,
                    "IfcBuildingElementProxy",
                    &at_most("surface_distances", "greatest", metres),
                ),
                expected
            );
        }
        let open = outcome(
            "barrier-trench",
            &model,
            "IfcBuildingElementProxy",
            &at_most("surface_distances;surface=IfcSlab", "greatest", 9.0),
        );
        assert!(open != "held" && open != "broken", "{open}");
    }
}

/// #621: the run of a railing keeps its key, and says where it lies, when the
/// next delivery writes its bars in another order or as one body.
#[test]
fn a_railing_delivered_again_keeps_the_key_of_its_run() {
    let member =
        |name: &str| json!({"kind": "property", "propertySet": "axioval:member", "property": name});
    let (blocks, end) = railing(0.11);
    for (at, turn) in PLACES {
        let placed = |x: f64| {
            [x * turn.cos() + at[0], x * turn.sin() + at[1]]
                .map(|metres| (metres * 1000.0 + 0.63).floor() + 0.0)
        };
        let mut ends = [placed(0.0), placed(end)];
        ends.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let [a, b] = ends.map(|[x, y]| format!("{x:.0},{y:.0}"));
        let kept = json!({"kind": "aggregate", "function": "all",
            "over": {"kind": "measured", "name": OPENINGS},
            "value": {"kind": "and", "operands": [
                {"kind": "compare", "operator": "equals", "left": member("key"),
                 "right": {"kind": "literal",
                           "value": {"type": "string", "value": format!("run:{a}/{b}")}}},
                {"kind": "compare", "operator": "greaterThan", "left": member("z"),
                 "right": {"kind": "literal",
                           "value": {"type": "quantity", "value": at[2] + 0.1, "unit": "m"}}}]}});
        let mut reversed = blocks.clone();
        reversed.reverse();
        for (one, blocks) in [(false, blocks.clone()), (true, reversed)] {
            let text = model(
                &[rail(one, blocks), slab([-1.0, 3.0], [-1.0, 1.0])],
                at,
                turn,
            );
            assert_eq!(
                outcome("barrier-keys", &text, "IfcRailing", &kept),
                "held",
                "{a}/{b}"
            );
        }
    }
}

/// #672: a finding calls a block by its name in the language asked for, and
/// so does its explanation.
#[test]
fn a_finding_calls_a_block_by_its_name_in_the_language_asked_for() {
    let text = model(&[slab([0.0, 4.0], [0.0, 4.0])], [0.0; 3], 0.0);
    let requirement = json!({
        "kind": "compare", "operator": "lessThanOrEquals",
        "label": {"default": "thin enough", "translations": {"de": "dünn genug"}},
        "left": {"kind": "property", "propertySet": "axioval:measured", "property": "extent_z",
                 "label": {"default": "thickness", "translations": {"de": "Dicke"}}},
        "right": {"kind": "literal", "value": {"type": "quantity", "value": 0.1, "unit": "m"}},
    });
    let result = check_with(
        "label-in-german",
        &text,
        "IfcSlab",
        &requirement,
        &["--locale", "de"],
    );
    let finding = &result["report"]["findings"][0];
    let english = finding["message"].as_str().unwrap();
    assert!(english.contains("`thin enough`"), "{english}");
    let german = finding["wording"]["translation"]["message"]
        .as_str()
        .unwrap();
    assert!(
        german.contains("`dünn genug`") && !german.contains("thin"),
        "{german}"
    );
    let entries = finding["explanation"]["entries"].as_array().unwrap();
    let left = entries
        .iter()
        .find(|entry| entry["path"] == "requirement.compare.left")
        .unwrap();
    assert_eq!(left["label"]["translations"]["de"], "Dicke");
    let step = left["wording"]["translation"]["message"].as_str().unwrap();
    assert!(step.starts_with("Dicke ("), "{step}");
}
