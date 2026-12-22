//! A minimum distance in space between nested bodies (#542), end to end
//! through the real binary: a pipe run inside a wall keeps no distance from
//! it, a device in a room keeps the distance to the room's surface.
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

/// An IFC model of extruded bodies.
struct Model(String);

impl Model {
    fn new() -> Self {
        Self(String::from(
            "#1=IFCCARTESIANPOINT((0.,0.,0.));\n\
             #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #3=IFCLOCALPLACEMENT($,#2);\n\
             #4=IFCDIRECTION((0.,0.,1.));\n\
             #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
             #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #7=IFCUNITASSIGNMENT((#6));\n\
             #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
             #9=IFCDIRECTION((1.,0.,0.));\n",
        ))
    }

    /// `class` `#id`, extruded by `length` along x from the centre of
    /// `profile` at `at`, a profile's own x along z.
    fn along_x(mut self, id: usize, class: &str, at: [f64; 3], profile: &str, length: f64) -> Self {
        let [x, y, z] = at;
        let n = |k: usize| id + k;
        let _ = write!(
            self.0,
            "#{}=IFCCARTESIANPOINT(({x:?},{y:?},{z:?}));\n\
             #{}=IFCAXIS2PLACEMENT3D(#{},#9,#4);\n\
             #{}={profile};\n\
             #{}=IFCEXTRUDEDAREASOLID(#{},#{},#4,{length:?});\n\
             #{}=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#{}));\n\
             #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
             #{id}={class}('{id:0>22}',$,$,$,$,#3,#{},$",
            n(1),
            n(2),
            n(1),
            n(3),
            n(4),
            n(3),
            n(2),
            n(5),
            n(4),
            n(6),
            n(5),
            n(6),
        );
        // A space states three attributes more than its shape, an element
        // its tag and its predefined type.
        self.0.push_str(if class == "IFCSPACE" {
            ",$,$,$);\n"
        } else {
            ",$);\n"
        });
        self
    }

    fn line(mut self, line: &str) -> Self {
        self.0.push_str(line);
        self.0.push('\n');
        self
    }

    fn step(&self) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             {}ENDSEC;\nEND-ISO-10303-21;\n",
            self.0
        )
    }
}

fn rectangle(high: f64, wide: f64) -> String {
    format!("IFCRECTANGLEPROFILEDEF(.AREA.,$,$,{high:?},{wide:?})")
}

fn round(radius: f64) -> String {
    format!("IFCCIRCLEPROFILEDEF(.AREA.,$,$,{radius:?})")
}

/// A wall 0.5 m thick with a duct and a round pipe in the middle of it, one
/// of two layers 0.25 m thick with a pipe in the middle of the second, and a
/// room with a device 1 m and more from its walls.
fn model() -> Model {
    Model::new()
        .along_x(100, "IFCWALL", [0.0, 0.0, 1.5], &rectangle(3.0, 0.5), 4.0)
        .along_x(
            200,
            "IFCDUCTSEGMENT",
            [1.0, 0.0, 1.0],
            &rectangle(0.1, 0.1),
            2.0,
        )
        .along_x(300, "IFCPIPESEGMENT", [1.0, 0.0, 2.0], &round(0.05), 2.0)
        .along_x(
            400,
            "IFCBUILDINGELEMENTPART",
            [0.0, 10.0, 1.5],
            &rectangle(3.0, 0.25),
            4.0,
        )
        .along_x(
            500,
            "IFCBUILDINGELEMENTPART",
            [0.0, 10.25, 1.5],
            &rectangle(3.0, 0.25),
            4.0,
        )
        .line("#600=IFCWALL('0000000000000000000600',$,$,$,$,#3,$,$,$);")
        .line("#601=IFCRELAGGREGATES('0000000000000000000601',$,$,$,#600,(#400,#500));")
        .along_x(700, "IFCPIPESEGMENT", [1.0, 10.25, 2.0], &round(0.025), 2.0)
        .along_x(800, "IFCSPACE", [0.0, 20.0, 1.5], &rectangle(3.0, 4.0), 4.0)
        .along_x(
            900,
            "IFCFURNITURE",
            [1.75, 20.0, 1.5],
            &rectangle(0.5, 0.5),
            0.5,
        )
}

/// `check --geometry` that every `subject` stays `bounds` from the nearest
/// `counterpart`: each finding and open outcome by object, with its words.
fn check(
    name: &str,
    [subject, counterpart]: [&str; 2],
    bounds: &Value,
) -> [Vec<(String, String)>; 2] {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("distance-inside-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("model.ifc"), model().step()).unwrap();

    let read = |file: &str| -> Value {
        let text = std::fs::read_to_string(format!("{FIXTURES}/{file}")).unwrap();
        serde_json::from_str(&text).unwrap()
    };
    let mut definitions = read("definitions.json");
    for (id, class) in [("subject", subject), ("counterpart", counterpart)] {
        let id = format!("axioval:example.inside.{id}");
        definitions["objectTypes"][&id] = json!({
            "id": id,
            "name": {"default": class, "translations": {}},
            "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": class}],
            "citations": [],
        });
    }
    let registry = axioval::default_registry().unwrap();
    let capability = "axioval:capability.distance";
    let signature: serde_json::Map<String, Value> = registry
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
        .collect();
    definitions["definitions"]["axioval:example.under-test"] = json!({
        "id": "axioval:example.under-test",
        "name": {"default": "Under test", "translations": {}},
        "description": {"default": "The capability under test.", "translations": {}},
        "capability": capability,
        "parameters": signature,
        "citations": [],
        "tags": [],
    });
    let selector = |id: &str| {
        json!({"kind": "entityType", "objectType": format!("axioval:example.inside.{id}"),
               "includeSubtypes": true})
    };
    let mut parameters = bounds.clone();
    parameters["counterparts"] = json!({"type": "selector", "value": selector("counterpart")});
    let mut ruleset = read("ruleset.json");
    let rule = &mut ruleset["root"]["rules"][0];
    rule["id"] = json!("under-test");
    rule["definitionId"] = json!("axioval:example.under-test");
    rule["parameters"] = parameters;
    rule["applicability"]["groups"]["walls"]["selector"] = selector("subject");
    std::fs::write(dir.join("definitions.json"), definitions.to_string()).unwrap();
    std::fs::write(dir.join("ruleset.json"), ruleset.to_string()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .current_dir(&dir)
        .args(["check", "--model", "model.ifc", "--geometry"])
        .args([
            "--definitions",
            "definitions.json",
            "--ruleset",
            "ruleset.json",
        ])
        .args(["--report", "result.json"])
        .output()
        .unwrap();
    let result: Value = std::fs::read_to_string(dir.join("result.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| panic!("{}", String::from_utf8_lossy(&output.stderr)));
    ["findings", "not_evaluated"].map(|list| {
        result["report"][list]
            .as_array()
            .unwrap_or_else(|| panic!("no {list}: {result:#}"))
            .iter()
            .map(|outcome| {
                (
                    outcome["object_id"]["local_id"]
                        .as_str()
                        .unwrap_or("-")
                        .to_owned(),
                    outcome["message"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    })
}

fn least(metres: f64) -> Value {
    json!({"minimum_metres": {"type": "number", "value": metres}})
}

/// Done when: a pipe inside a wall is a finding for a minimum distance to
/// walls, for exact, tessellated and part-built bodies.
#[test]
fn a_pipe_inside_a_wall_is_too_close_to_it() {
    // The duct is exact, 0.2 m of wall on each side of it.
    let [findings, open] = check("duct", ["IfcDuctSegment", "IfcWall"], &least(0.1));
    assert_eq!(
        (findings.len(), open.len()),
        (1, 0),
        "{findings:?} {open:?}"
    );
    assert!(
        findings[0].1.contains(
            "is at distance 0.0000 m, closer than the required 0.1000 m; the object lies inside \
             it, their surfaces 0.2000 m apart"
        ),
        "{findings:?}"
    );
    // The pipes are round, one in the wall, one in a layer of the other.
    let [findings, open] = check("pipe", ["IfcPipeSegment", "IfcWall"], &least(0.05));
    assert_eq!(
        (findings.len(), open.len()),
        (2, 0),
        "{findings:?} {open:?}"
    );
    for (object, message) in &findings {
        assert!(
            message.contains("the object lies inside it"),
            "{object}: {message}"
        );
    }
    // The other way round, each wall against what runs in it.
    let [findings, open] = check("wall", ["IfcWall", "IfcPipeSegment"], &least(0.05));
    assert_eq!(
        (findings.len(), open.len()),
        (2, 0),
        "{findings:?} {open:?}"
    );
    for (object, message) in &findings {
        assert!(
            message.contains("it lies inside the object"),
            "{object}: {message}"
        );
    }
    // Nothing is nearer: a largest distance is kept.
    let most = json!({"maximum_metres": {"type": "number", "value": 0.01}});
    let [findings, open] = check("most", ["IfcPipeSegment", "IfcWall"], &most);
    assert!(
        findings.is_empty() && open.is_empty(),
        "{findings:?} {open:?}"
    );
}

/// Done when: a device inside a space keeps its distance to the space's
/// surface.
#[test]
fn a_device_in_a_room_keeps_its_distance_to_the_room_s_surface() {
    // 1.25 m to the floor and the ceiling.
    let [findings, open] = check("clear", ["IfcFurniture", "IfcSpace"], &least(1.2));
    assert!(
        findings.is_empty() && open.is_empty(),
        "{findings:?} {open:?}"
    );
    let [findings, open] = check("close", ["IfcFurniture", "IfcSpace"], &least(1.3));
    assert_eq!(
        (findings.len(), open.len()),
        (1, 0),
        "{findings:?} {open:?}"
    );
    assert!(
        findings[0].1.contains("is at distance 1.2500 m"),
        "{findings:?}"
    );
}
