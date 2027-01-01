//! `axioval check` of an IFC model beside a `CityJSON` city model (#192) end
//! to end through the real binary: invented buildings, placed on the map by
//! the IFC model's map conversion and the city model's reference system.
#![allow(missing_docs)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use axioval::city::CITY_TYPE_SYSTEM;
use axioval::ifc::IFC4_TYPE_SYSTEM;
use serde_json::{Value, json};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/schema-v0.1.0"
);

struct Case {
    dir: PathBuf,
    /// The city model's file name.
    city: &'static str,
}

impl Case {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            dir,
            city: "city.city.json",
        }
    }

    fn write(&self, name: &str, contents: &str) {
        std::fs::write(self.dir.join(name), contents).unwrap();
    }

    /// `check --geometry` of one distance rule: every wall at least
    /// `minimum` metres from every city building.
    fn boundary_distance(&self, minimum: f64, projection: &str, extra: &[&str]) -> (Output, Value) {
        self.rule(
            &json!({"kind": "entityType", "objectType": "axioval:example.city.wall",
                    "includeSubtypes": true}),
            "axioval:capability.distance",
            &json!({
                "counterparts": {"type": "selector", "value":
                    {"kind": "entityType", "objectType": "axioval:example.city.building",
                     "includeSubtypes": true}},
                "minimum_metres": {"type": "number", "value": minimum},
                "projection": {"type": "string", "value": projection},
            }),
            extra,
        )
    }

    fn rule(
        &self,
        selector: &Value,
        capability: &str,
        parameters: &Value,
        extra: &[&str],
    ) -> (Output, Value) {
        let text = std::fs::read_to_string(format!("{FIXTURES}/definitions.json")).unwrap();
        let mut definitions: Value = serde_json::from_str(&text).unwrap();
        // A wall is no city object and a building of the city model no IFC
        // one, so each source binds one of the two and the other names a
        // class of its own with no object here.
        for (id, ifc, city) in [
            ("wall", "IfcWall", "TunnelFurniture"),
            ("building", "IfcFurniture", "AbstractBuilding"),
            ("land", "IfcFurniture", "LandUse"),
            ("room", "IfcSpace", "BuildingRoom"),
        ] {
            definitions["objectTypes"][format!("axioval:example.city.{id}")] = json!({
                "id": format!("axioval:example.city.{id}"),
                "name": {"default": id, "translations": {}},
                "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": ifc},
                                  {"typeSystem": CITY_TYPE_SYSTEM, "name": city}],
                "citations": [],
            });
        }
        definitions["objectTypes"]["axioval:example.city.ifc-only"] = json!({
            "id": "axioval:example.city.ifc-only",
            "name": {"default": "IfcWall", "translations": {}},
            "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": "IfcWall"}],
            "citations": [],
        });
        definitions["definitions"]["axioval:example.under-test"] = json!({
            "id": "axioval:example.under-test",
            "name": {"default": "Under test", "translations": {}},
            "description": {"default": "The capability under test.", "translations": {}},
            "capability": capability,
            "parameters": registry_signature(capability),
            "citations": [],
            "tags": [],
        });
        let text = std::fs::read_to_string(format!("{FIXTURES}/ruleset.json")).unwrap();
        let mut ruleset: Value = serde_json::from_str(&text).unwrap();
        ruleset["schemaVersion"] = json!("0.2.0");
        let rule = &mut ruleset["root"]["rules"][0];
        rule["id"] = json!("under-test");
        rule["definitionId"] = json!("axioval:example.under-test");
        rule["parameters"] = parameters.clone();
        rule["applicability"]["groups"]["walls"]["selector"] = selector.clone();
        self.write("definitions.json", &definitions.to_string());
        self.write("ruleset.json", &ruleset.to_string());
        let saved = self.dir.join("result.json");
        let _ = std::fs::remove_file(&saved);
        let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&self.dir)
            .arg("check")
            .args(["--model", "model.ifc", "--model", self.city])
            .args(["--definitions", "definitions.json"])
            .args(["--ruleset", "ruleset.json"])
            .args(["--geometry", "--report", saved.to_str().unwrap()])
            .args(extra)
            .output()
            .unwrap();
        let result = std::fs::read_to_string(&saved)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        (output, result)
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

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

/// The map the model stands on: its origin at (565,000, 5,930,000), 12 m
/// above the zero of heights, its x axis turned by the 3-4-5 angle.
const EAST: f64 = 565_000.0;
const NORTH: f64 = 5_930_000.0;
const ABOVE: f64 = 12.0;
const AXIS: [f64; 2] = [0.8, 0.6];

/// One wall, x 0 to 10, y 0 to 0.2, z 0 to 3, georeferenced by `crs` (the
/// `IfcProjectedCRS` arguments), or not at all.
fn wall(crs: Option<&str>) -> String {
    let mut data = String::from(
        "#1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCLOCALPLACEMENT($,#2);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCUNITASSIGNMENT((#6));\n\
         #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
         #10=IFCCARTESIANPOINT((5.,0.1));\n\
         #11=IFCAXIS2PLACEMENT2D(#10,$);\n\
         #12=IFCRECTANGLEPROFILEDEF(.AREA.,$,#11,10.,0.2);\n\
         #13=IFCEXTRUDEDAREASOLID(#12,#2,#4,3.);\n\
         #14=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#13));\n\
         #15=IFCPRODUCTDEFINITIONSHAPE($,$,(#14));\n\
         #16=IFCWALL('0000000000000000000A16',$,$,$,$,#3,#15,$,$);\n",
    );
    if let Some(crs) = crs {
        let [a, b] = AXIS;
        let _ = write!(
            data,
            "#90=IFCPROJECTEDCRS({crs});\n\
             #91=IFCMAPCONVERSION(#5,#90,{EAST:?},{NORTH:?},{ABOVE:?},{a:?},{b:?},1.);\n"
        );
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

/// DHHN2016 heights beside a plan system, as an `IfcProjectedCRS` states it.
const DHHN2016: Option<&str> = Some("'EPSG:25832',$,$,'DHHN2016',$,$,#6");
/// The same as a city model names it.
const COMPOUND: &str = "urn:ogc:def:crs,crs:EPSG::25832,crs:EPSG::7837";

/// A city model of `objects` in `crs`, its vertices the corners of `boxes`:
/// each `(x, y, z)` from and to in the IFC model's coordinates, eight
/// vertices in a row, on the map in millimetres.
fn city(crs: Option<&str>, boxes: &[[[f64; 3]; 2]], objects: &Value) -> String {
    let mut vertices = Vec::new();
    for [from, to] in boxes {
        for z in [from[2], to[2]] {
            for [x, y] in [
                [from[0], from[1]],
                [to[0], from[1]],
                [to[0], to[1]],
                [from[0], to[1]],
            ] {
                let [a, b] = AXIS;
                // Relative to the translation, so whole millimetres.
                #[allow(clippy::cast_possible_truncation)]
                let mm = |metres: f64| (metres * 1000.0).round() as i64;
                vertices.push(json!([mm(a * x - b * y), mm(b * x + a * y), mm(z)]));
            }
        }
    }
    let mut file = json!({
        "type": "CityJSON", "version": "2.0",
        "transform": {"scale": [0.001, 0.001, 0.001], "translate": [EAST, NORTH, ABOVE]},
        "metadata": {},
        "CityObjects": objects,
        "vertices": vertices,
    });
    if let Some(crs) = crs {
        file["metadata"]["referenceSystem"] = json!(crs);
    }
    file.to_string()
}

/// A box's faces over the vertices from `first`, wound outwards.
fn faces(first: u32) -> Value {
    json!([
        [[first, first + 3, first + 2, first + 1]],
        [[first + 4, first + 5, first + 6, first + 7]],
        [[first, first + 1, first + 5, first + 4]],
        [[first + 1, first + 2, first + 6, first + 5]],
        [[first + 2, first + 3, first + 7, first + 6]],
        [[first + 3, first, first + 4, first + 7]],
    ])
}

fn solid(lod: &str, first: u32) -> Value {
    json!({"type": "Solid", "lod": lod, "boundaries": [faces(first)]})
}

/// A neighbour 3 m behind the wall (y 3.2 on), standing 4 m higher than it
/// ends: 3 m away in plan, 5 m in space.
const NEIGHBOUR: [[f64; 3]; 2] = [[2.0, 3.2, 7.0], [8.0, 9.2, 15.0]];

fn neighbour(crs: Option<&str>) -> String {
    city(
        crs,
        &[NEIGHBOUR],
        &json!({"N1": {"type": "Building", "attributes": {"storeysAboveGround": 2},
                       "geometry": [solid("2.2", 0)]}}),
    )
}

fn findings(result: &Value) -> usize {
    result["report"]["findings"].as_array().map_or(0, Vec::len)
}

fn open(result: &Value) -> usize {
    result["report"]["not_evaluated"]
        .as_array()
        .map_or(0, Vec::len)
}

/// #192, done when: a building's distance to a neighbouring `CityJSON`
/// building is measured after georeferencing.
#[test]
fn a_distance_to_a_neighbour_of_the_city_model_is_measured_on_the_map() {
    let case = Case::new("city-distance");
    case.write("model.ifc", &wall(DHHN2016));
    case.write("city.city.json", &neighbour(Some(COMPOUND)));
    for (projection, distance) in [("horizontal", 3.0), ("minimum_3d", 5.0)] {
        // Clear of the rounding of the map's coordinates on both sides.
        let (output, result) = case.boundary_distance(distance - 1e-6, projection, &[]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{projection}: {}",
            stderr(&output)
        );
        assert_eq!((findings(&result), open(&result)), (0, 0), "{result:#}");
        let (output, result) = case.boundary_distance(distance + 1e-6, projection, &[]);
        assert_eq!(
            output.status.code(),
            Some(3),
            "{projection}: {}",
            stderr(&output)
        );
        let found = &result["report"]["findings"][0];
        assert_eq!(found["related"][0]["local_id"], "N1", "{result:#}");
        assert!(
            found["message"]
                .as_str()
                .unwrap()
                .contains(&format!("{distance:.4} m")),
            "{result:#}"
        );
        // Within the rounding it is neither passed nor found.
        let (output, result) = case.boundary_distance(distance, projection, &[]);
        assert_eq!(
            output.status.code(),
            Some(4),
            "{projection}: {}",
            stderr(&output)
        );
        assert_eq!((findings(&result), open(&result)), (0, 1), "{result:#}");
        let placed = &result["geometry"]["placed_sources"][0];
        assert_eq!(placed["reference"]["document"], "model.ifc", "{result:#}");
        assert_eq!(placed["plan_system"], 25832);
        assert_eq!(placed["height_system"], 7837);
        assert_eq!(placed.get("heights"), None);
    }
}

/// A distance to a tessellated building of the city model, which has no exact
/// boundary, is measured in one run though a beam no rule asks about was left
/// unmeshed, with the report a run meshing everything gives (#545).
#[test]
fn a_distance_to_a_city_building_runs_the_check_once() {
    let case = Case::new("city-distance-once");
    let beam = "#17=IFCBEAM('0000000000000000000A17',$,$,$,$,#3,#15,$,$);\n";
    let model = wall(DHHN2016).replace("#90=", &format!("{beam}#90="));
    assert!(model.contains(beam));
    case.write("model.ifc", &model);
    case.write("city.city.json", &neighbour(Some(COMPOUND)));
    for projection in ["horizontal", "minimum_3d"] {
        let runs = |extra: &[&str]| {
            let mut extra = extra.to_vec();
            extra.push("--timings");
            let (output, result) = case.boundary_distance(6.0, projection, &extra);
            assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
            let runs: Vec<String> = stderr(&output)
                .lines()
                .filter(|line| line.starts_with("runs:") || line.contains("checking again"))
                .map(str::to_owned)
                .collect();
            (runs, result)
        };
        let (once, left_out) = runs(&[]);
        assert_eq!(once, ["runs: 1"], "{projection}");
        assert_eq!(left_out["geometry"]["not_meshed"], 1, "{left_out:#}");
        let (once, every) = runs(&["--mesh-all"]);
        assert_eq!(once, ["runs: 1"], "{projection}");
        assert_eq!(left_out["report"], every["report"], "{projection}");
    }
}

/// #192, done when: a model without a georeference does not federate
/// geometrically. Neither does one in another system, or in one that cannot
/// be read, or one whose map conversion names none.
#[test]
fn without_one_map_no_distance_across_the_models_is_evaluated() {
    let case = Case::new("city-no-georeference");
    let cases = [
        (None, Some(COMPOUND), "states no map conversion"),
        (DHHN2016, None, "states no coordinate reference system"),
        (
            DHHN2016,
            Some("https://www.opengis.net/def/crs/EPSG/0/25833"),
            "in EPSG:25833, those of `ifc-step:model.ifc` in EPSG:25832",
        ),
        (
            DHHN2016,
            Some("UTM 32"),
            "names no EPSG code that can be read",
        ),
        // Northing before easting: the file's order cannot be told.
        (
            Some("'EPSG:31468',$,$,$,$,$,#6"),
            Some("EPSG:31468"),
            "none known to state easting before northing",
        ),
        (
            Some("$,$,$,'DHHN2016',$,$,#6"),
            Some(COMPOUND),
            "the coordinate system of `ifc-step:model.ifc` cannot be read",
        ),
    ];
    for (ifc, crs, reason) in cases {
        case.write("model.ifc", &wall(ifc));
        case.write("city.city.json", &neighbour(crs));
        // Even a rule any reading of the two would fail or pass.
        for minimum in [0.001, 1000.0] {
            let (output, result) = case.boundary_distance(minimum, "horizontal", &[]);
            assert_eq!(
                output.status.code(),
                Some(4),
                "{reason}: {}",
                stderr(&output)
            );
            assert_eq!(findings(&result), 0, "{reason}: {result:#}");
            assert!(open(&result) > 0, "{reason}: {result:#}");
            let unmeasured = &result["geometry"]["unmeasured"];
            assert_eq!(unmeasured[0]["object"]["local_id"], "N1", "{result:#}");
            let why = unmeasured[0]["reason"].as_str().unwrap();
            assert!(why.contains(reason), "{reason}: {why}");
        }
    }
}

/// The faces of a shell of a city file as `CityGML` writes them.
fn gml_faces(file: &Value, shell: &Value) -> String {
    let written = |index: &Value| {
        let vertex = &file["vertices"][usize::try_from(index.as_u64().unwrap()).unwrap()];
        [EAST, NORTH, ABOVE]
            .iter()
            .enumerate()
            .map(|(axis, base)| {
                #[allow(clippy::cast_possible_truncation)]
                let mm = vertex[axis].as_i64().unwrap() + (base * 1000.0) as i64;
                format!("{}.{:03}", mm / 1000, mm % 1000)
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut faces = String::new();
    for face in shell.as_array().unwrap() {
        let ring = face[0].as_array().unwrap();
        let positions: Vec<String> = ring.iter().chain(ring.first()).map(written).collect();
        let _ = write!(
            faces,
            "<gml:surfaceMember><gml:Polygon><gml:exterior><gml:LinearRing><gml:posList>{}\
             </gml:posList></gml:LinearRing></gml:exterior></gml:Polygon></gml:surfaceMember>",
            positions.join(" ")
        );
    }
    faces
}

/// [`neighbour`] as `CityGML`, and `attributes` within the building.
fn neighbour_gml(crs: &str, content: &str) -> String {
    let file: Value = serde_json::from_str(&neighbour(Some(crs))).unwrap();
    let faces = gml_faces(
        &file,
        &file["CityObjects"]["N1"]["geometry"][0]["boundaries"][0],
    );
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <CityModel xmlns=\"http://www.opengis.net/citygml/2.0\" \
         xmlns:bldg=\"http://www.opengis.net/citygml/building/2.0\" \
         xmlns:gml=\"http://www.opengis.net/gml\" xmlns:xlink=\"http://www.w3.org/1999/xlink\">\
         <cityObjectMember><bldg:Building gml:id=\"N1\">{content}\
         <bldg:storeysAboveGround>2</bldg:storeysAboveGround>\
         <bldg:lod2Solid><gml:Solid srsName=\"{crs}\"><gml:exterior><gml:CompositeSurface>{faces}\
         </gml:CompositeSurface></gml:exterior></gml:Solid></bldg:lod2Solid>\
         </bldg:Building></cityObjectMember></CityModel>"
    )
}

/// #543, done when: the same buildings as `CityGML` and `CityJSON` give the
/// same distances and findings.
#[test]
fn a_neighbour_is_one_finding_in_either_format() {
    let mut case = Case::new("city-formats");
    case.write("model.ifc", &wall(DHHN2016));
    case.write("city.city.json", &neighbour(Some(COMPOUND)));
    let two = neighbour_gml(COMPOUND, "");
    let three = two
        .replace("bldg:lod2Solid", "lod2Solid")
        .replace("/2.0\"", "/3.0\"")
        .replace("opengis.net/gml\"", "opengis.net/gml/3.2\"");
    case.write("city.gml", &two);
    case.write("city3.gml", &three);
    for projection in ["horizontal", "minimum_3d"] {
        for minimum in [2.999, 3.0, 3.001, 4.999, 5.0, 5.001] {
            let mut run = |city: &'static str, key: &str| {
                case.city = city;
                let (output, result) = case.boundary_distance(minimum, projection, &[]);
                // Alike but for the source's own name, and the finding's id,
                // which derives from it.
                let report = result["report"]
                    .to_string()
                    .replace(city, "city")
                    .replace(key, "format");
                let mut report: Value = serde_json::from_str(&report).unwrap();
                for finding in report["findings"].as_array_mut().unwrap() {
                    finding.as_object_mut().unwrap().remove("id");
                }
                let placed = result["geometry"]["placed_sources"][0].clone();
                (output.status.code(), report, placed)
            };
            let (json_code, json, json_placed) = run("city.city.json", "cityjson");
            for written in ["city.gml", "city3.gml"] {
                let (gml_code, gml, gml_placed) = run(written, "citygml");
                assert!(matches!(json_code, Some(0 | 3 | 4)), "{json:#}");
                assert_eq!(json_code, gml_code, "{minimum}: {gml:#}");
                assert_eq!(json, gml, "{projection} {minimum}");
                assert_eq!(json_placed["height_system"], gml_placed["height_system"]);
            }
        }
    }
}

/// #543, done when: an external entity, a reference cycle and mixed reference
/// systems are refused by name, before anything is checked.
#[test]
fn a_hostile_or_contradictory_gml_is_refused_by_name() {
    let mut case = Case::new("city-gml-refused");
    case.city = "city.gml";
    case.write("model.ifc", &wall(DHHN2016));
    let good = neighbour_gml(COMPOUND, "");
    let cycle = "<bldg:lod1MultiSurface><gml:MultiSurface gml:id=\"m\">\
                 <gml:surfaceMember xlink:href=\"#m\"/></gml:MultiSurface></bldg:lod1MultiSurface>";
    let other =
        "<bldg:lod1MultiSurface><gml:MultiSurface srsName=\"EPSG:25833\"/></bldg:lod1MultiSurface>";
    for (file, why) in [
        (
            good.replacen(
                "?>",
                "?><!DOCTYPE m [<!ENTITY e SYSTEM \"file:///etc/hostname\">]>",
                1,
            ),
            "declares a document type",
        ),
        (
            neighbour_gml(COMPOUND, cycle),
            "a reference leads from `m` back to itself",
        ),
        (neighbour_gml(COMPOUND, other), "mixes reference systems"),
        (
            good.replace("/2.0\"", "/1.0\""),
            "CityGML version 1.0 is not read",
        ),
    ] {
        case.write("city.gml", &file);
        let (output, result) = case.boundary_distance(1.0, "horizontal", &[]);
        assert_eq!(output.status.code(), Some(1), "{why}");
        assert_eq!(result, Value::Null);
        let message = stderr(&output);
        assert!(
            message.contains("city.gml") && message.contains(why),
            "{message}"
        );
    }
}

/// Heights are compared apart from the plan: where either side's reference
/// is unstated or another one, plan distances are measured and distances in
/// space are not.
#[test]
fn unlike_heights_leave_only_plan_distances() {
    let case = Case::new("city-heights");
    let plan_only = Some("'EPSG:25832',$,$,$,$,$,#6");
    let cases = [
        (DHHN2016, "EPSG:25832", "names no height system", true),
        (plan_only, COMPOUND, "names no height reference", true),
        (DHHN2016, "EPSG:5555", "in EPSG:5783, those of", false),
        (
            Some("'EPSG:25832',$,$,'about sea level',$,$,#6"),
            COMPOUND,
            "`about sea level`, which is no known height system",
            false,
        ),
    ];
    for (ifc, crs, reason, unstated) in cases {
        case.write("model.ifc", &wall(ifc));
        case.write("city.city.json", &neighbour(Some(crs)));
        let (output, _) = case.boundary_distance(2.9, "horizontal", &[]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{reason}: {}",
            stderr(&output)
        );
        let (output, _) = case.boundary_distance(3.1, "horizontal", &[]);
        assert_eq!(
            output.status.code(),
            Some(3),
            "{reason}: {}",
            stderr(&output)
        );
        for minimum in [0.001, 1000.0] {
            let (output, result) = case.boundary_distance(minimum, "minimum_3d", &[]);
            assert_eq!(
                output.status.code(),
                Some(4),
                "{reason}: {}",
                stderr(&output)
            );
            assert_eq!(findings(&result), 0, "{result:#}");
            let why = result["geometry"]["unmeasured"][0]["reason"]
                .as_str()
                .unwrap();
            assert!(
                why.contains(reason) && why.contains("height is unknown"),
                "{why}"
            );
        }
        // The host's declaration covers a missing statement, never two that
        // differ or one that cannot be read.
        let (output, result) =
            case.boundary_distance(4.9, "minimum_3d", &["--declare-shared-frame"]);
        let code = if unstated { 0 } else { 4 };
        assert_eq!(
            output.status.code(),
            Some(code),
            "{reason}: {}",
            stderr(&output)
        );
        let heights = result["geometry"]["placed_sources"][0]["heights"]
            .as_str()
            .unwrap();
        assert_eq!(heights.contains("as declared"), unstated, "{heights}");
    }
}

/// A building without a body of its own is its parts, and level 0 is a
/// footprint, never a body.
#[test]
fn a_building_is_measured_through_its_parts_at_the_level_chosen() {
    let case = Case::new("city-parts");
    case.write("model.ifc", &wall(DHHN2016));
    // The part stands 3 m away at level 2.2, and 6 m at level 1.2.
    let far = [[2.0, 6.2, 7.0], [8.0, 9.2, 15.0]];
    let file = city(
        Some(COMPOUND),
        &[NEIGHBOUR, far],
        &json!({
            "B": {"type": "Building", "children": ["P"], "geometry": [
                {"type": "MultiSurface", "lod": "0", "boundaries": [[[0, 1, 2, 3]]]}]},
            "P": {"type": "BuildingPart", "parents": ["B"],
                  "geometry": [solid("1.2", 8), solid("2.2", 0)]},
        }),
    );
    case.write("city.city.json", &file);
    let (output, result) = case.boundary_distance(3.1, "horizontal", &[]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    assert_eq!(result["geometry"]["composed"], 1, "{result:#}");
    let related = result["report"]["findings"][0]["related"]
        .as_array()
        .unwrap();
    assert_eq!(related[0]["local_id"], "B", "{result:#}");
    for (lod, code) in [
        ("2", 3),
        ("2.2", 3),
        ("1", 0),
        ("1.2", 0),
        ("1.3", 4),
        ("3", 4),
    ] {
        let (output, _) = case.boundary_distance(3.1, "horizontal", &["--city-lod", lod]);
        assert_eq!(
            output.status.code(),
            Some(code),
            "{lod}: {}",
            stderr(&output)
        );
    }
    let (output, _) = case.boundary_distance(3.1, "horizontal", &["--city-lod", "two"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
}

/// A building whose surfaces do not close is no solid: what is missing may
/// come nearer, so the distance is decided only clear of it.
#[test]
fn an_open_building_is_decided_only_clear_of_what_is_missing() {
    let case = Case::new("city-open");
    case.write("model.ifc", &wall(DHHN2016));
    let mut surfaces = faces(0);
    let open = |surfaces: &Value| {
        city(
            Some(COMPOUND),
            &[NEIGHBOUR],
            &json!({"N1": {"type": "Building", "geometry": [
                {"type": "MultiSurface", "lod": "2", "boundaries": surfaces}]}}),
        )
    };
    // Closed, loose surfaces are the solid they bound.
    case.write("city.city.json", &open(&surfaces));
    let (output, _) = case.boundary_distance(4.9, "minimum_3d", &[]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    // Without the wall facing the model: 6 m by 8 m missing.
    surfaces.as_array_mut().unwrap().remove(2);
    case.write("city.city.json", &open(&surfaces));
    let (output, result) = case.boundary_distance(4.9, "minimum_3d", &[]);
    assert_eq!(output.status.code(), Some(4), "{}", stderr(&output));
    let codes: Vec<&str> = result["integrity"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|record| record["code"].as_str())
        .collect();
    assert!(codes.contains(&"shape.open-surface"), "{result:#}");
    let (output, _) = case.boundary_distance(14.0, "minimum_3d", &[]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
}

/// A face whose corners leave its plane has no one surface: it is known
/// within the slab they span.
#[test]
fn a_warped_face_is_declared_within_its_slab() {
    let case = Case::new("city-warped");
    case.write("model.ifc", &wall(DHHN2016));
    let mut file: Value = serde_json::from_str(&neighbour(Some(COMPOUND))).unwrap();
    // The upper corner over (2, 3.2) moves 4 cm towards the model, along
    // its -y: (0.6, -0.8) on the map.
    file["vertices"][4][0] = json!(file["vertices"][4][0].as_i64().unwrap() + 24);
    file["vertices"][4][1] = json!(file["vertices"][4][1].as_i64().unwrap() - 32);
    case.write("city.city.json", &file.to_string());
    for (minimum, code) in [(2.90, 0), (2.95, 4), (3.05, 3)] {
        let (output, _) = case.boundary_distance(minimum, "horizontal", &[]);
        assert_eq!(
            output.status.code(),
            Some(code),
            "{minimum}: {}",
            stderr(&output)
        );
    }
}

/// A parcel occupies no material, but a rule that names it measures it; an
/// attribute of a city object is a property like any other.
#[test]
fn land_is_measured_by_name_and_attributes_are_properties() {
    let case = Case::new("city-land");
    case.write("model.ifc", &wall(DHHN2016));
    let parcel = [[-5.0, 2.2, 0.0], [20.0, 30.0, 1.0]];
    let file = city(
        Some(COMPOUND),
        &[parcel],
        &json!({"L": {"type": "LandUse", "attributes": {"function": "garden", "area": 695.5},
                      "geometry": [{"type": "MultiSurface", "lod": "1",
                                    "boundaries": [[[0, 1, 2, 3]]]}]}}),
    );
    case.write("city.city.json", &file);
    let wall = json!({"kind": "entityType", "objectType": "axioval:example.city.wall",
                      "includeSubtypes": true});
    let land = json!({"kind": "entityType", "objectType": "axioval:example.city.land",
                      "includeSubtypes": true});
    for (minimum, code) in [(1.999, 0), (2.001, 3)] {
        let (output, _) = case.rule(
            &wall,
            "axioval:capability.distance",
            &json!({"counterparts": {"type": "selector", "value": land},
                    "minimum_metres": {"type": "number", "value": minimum}}),
            &[],
        );
        assert_eq!(
            output.status.code(),
            Some(code),
            "{minimum}: {}",
            stderr(&output)
        );
    }
}

/// A room round the wall, 4 m by 6.5 m and 2.51 m high.
const ROOM: [[f64; 3]; 2] = [[-1.0, -3.0, 0.0], [3.0, 3.5, 2.51]];

/// [`ROOM`] in a building, `drop` faces of its solid left out.
fn room_model(drop: usize) -> String {
    let mut room = solid("3", 0);
    let shell = room["boundaries"][0].as_array_mut().unwrap();
    shell.truncate(shell.len() - drop);
    city(
        Some(COMPOUND),
        &[ROOM],
        &json!({"B": {"type": "Building", "children": ["R"]},
                "R": {"type": "BuildingRoom", "parents": ["B"], "geometry": [room]}}),
    )
}

/// The exit code and the result of every room holding `value` within a
/// millimetre (or its like in another unit) of `expected`.
fn room_measures(case: &Case, value: &str, expected: f64, unit: &str) -> (Option<i32>, Value) {
    let bound = |operator: &str, at: f64| {
        json!({"kind": "compare", "operator": operator,
               "left": {"kind": "property", "propertySet": "axioval:measured", "property": value},
               "right": {"kind": "literal",
                         "value": {"type": "quantity", "value": at, "unit": unit}}})
    };
    let (output, result) = case.rule(
        &json!({"kind": "entityType", "objectType": "axioval:example.city.room",
                "includeSubtypes": true}),
        "axioval:capability.expression",
        &json!({
            "requirement": {"type": "expression", "value": {"kind": "and", "operands": [
                bound("greaterThanOrEquals", expected - 0.001),
                bound("lessThanOrEquals", expected + 0.001)]}},
            "message": {"type": "string", "value": "not as drawn"},
        }),
        &[],
    );
    assert_ne!(output.status.code(), Some(1), "{}", stderr(&output));
    (output.status.code(), result)
}

/// #707: a room is no material, but a rule about the room itself measures it,
/// alike in either format.
#[test]
fn a_room_is_measured_as_the_space_it_is() {
    let values = [
        ("clear_height", 2.51, "m"),
        ("area", 26.0, "m2"),
        ("volume", 65.26, "m3"),
        ("perimeter", 21.0, "m"),
        ("floor_area_by_height;from=2.3", 26.0, "m2"),
    ];
    let mut case = Case::new("city-room");
    case.write("model.ifc", &wall(DHHN2016));
    case.write("city.city.json", &room_model(0));
    for (value, expected, unit) in values {
        let (code, result) = room_measures(&case, value, expected, unit);
        assert_eq!(code, Some(0), "{value}: {result:#}");
        // The bound would be missed by a room a centimetre off.
        let (code, _) = room_measures(&case, value, expected + 0.01, unit);
        assert_eq!(code, Some(3), "{value}");
    }
    case.city = "city.gml";
    for version in ["2.0", "3.0"] {
        case.write("city.gml", &room_gml(version));
        for (value, expected, unit) in values {
            let (code, result) = room_measures(&case, value, expected, unit);
            assert_eq!(code, Some(0), "{value} in CityGML {version}: {result:#}");
        }
    }
}

/// [`room_model`] as `CityGML` 2.0 or 3.0.
fn room_gml(version: &str) -> String {
    let file: Value = serde_json::from_str(&room_model(0)).unwrap();
    let faces = gml_faces(
        &file,
        &file["CityObjects"]["R"]["geometry"][0]["boundaries"][0],
    );
    let (gml, within, room, lod) = if version == "3.0" {
        ("/3.2", "buildingRoom", "BuildingRoom", "lod3Solid")
    } else {
        ("", "interiorRoom", "Room", "bldg:lod4Solid")
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <CityModel xmlns=\"http://www.opengis.net/citygml/{version}\" \
         xmlns:bldg=\"http://www.opengis.net/citygml/building/{version}\" \
         xmlns:gml=\"http://www.opengis.net/gml{gml}\">\
         <cityObjectMember><bldg:Building gml:id=\"B\"><bldg:{within}>\
         <bldg:{room} gml:id=\"R\"><{lod}><gml:Solid srsName=\"{COMPOUND}\">\
         <gml:exterior><gml:CompositeSurface>{faces}</gml:CompositeSurface></gml:exterior>\
         </gml:Solid></{lod}></bldg:{room}></bldg:{within}></bldg:Building>\
         </cityObjectMember></CityModel>"
    )
}

/// A room whose ceiling is missing has no height and no area stated by its
/// surfaces: open, and the reader is told why.
#[test]
fn a_room_that_does_not_close_is_left_open_with_the_reason() {
    let case = Case::new("city-room-open");
    case.write("model.ifc", &wall(DHHN2016));
    case.write("city.city.json", &room_model(1));
    for (value, expected, unit) in [
        ("clear_height", 2.51, "m"),
        ("area", 26.0, "m2"),
        ("volume", 65.26, "m3"),
    ] {
        let (code, result) = room_measures(&case, value, expected, unit);
        assert_eq!(code, Some(4), "{value}: {result:#}");
        let why = result["report"]["not_evaluated"][0]["message"]
            .as_str()
            .unwrap();
        assert!(why.contains("its surfaces do not close"), "{value}: {why}");
    }
}

/// The wall stands in the room and clashes with nothing.
#[test]
fn a_room_obstructs_nothing() {
    let case = Case::new("city-room-clash");
    case.write("model.ifc", &wall(DHHN2016));
    case.write("city.city.json", &room_model(0));
    let (output, result) = case.rule(
        &json!({"kind": "entityType", "objectType": "axioval:example.city.wall",
                "includeSubtypes": true}),
        "axioval:capability.clash",
        &json!({"counterparts": {"type": "selector", "value": {"kind": "all"}}}),
        &[],
    );
    assert_eq!(findings(&result), 0, "{}{result:#}", stderr(&output));
}

/// A rule for IFC alone names nothing in a city model, so it is scoped to its
/// discipline: then the city model is context and leaves nothing open.
#[test]
fn a_rule_scoped_to_a_discipline_leaves_the_city_model_out() {
    let case = Case::new("city-discipline");
    case.write("model.ifc", &wall(DHHN2016));
    case.write("city.city.json", &neighbour(Some(COMPOUND)));
    let walls = json!({"kind": "entityType", "objectType": "axioval:example.city.ifc-only",
                       "includeSubtypes": true});
    let scoped = json!({"kind": "allOf", "operands": [
        {"kind": "discipline", "value": "architecture"}, walls]});
    let parameters = json!({
        "requirement": {"type": "expression", "value": {
            "kind": "compare", "operator": "greaterThanOrEquals",
            "left": {"kind": "property", "propertySet": "axioval:measured",
                     "property": "extent_z"},
            "right": {"kind": "literal", "value": {"type": "quantity", "value": 2.5, "unit": "m"}}}},
        "message": {"type": "string", "value": "low"},
    });
    let models = |selector: &Value, extra: &[&str]| {
        case.rule(
            selector,
            "axioval:capability.expression",
            &parameters,
            extra,
        )
    };
    let map = [
        "--discipline-map",
        "schema:IFC4=architecture",
        "--discipline-map",
        "schema:CityJSON*=context",
    ];
    let (output, result) = models(&scoped, &map);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}{result:#}",
        stderr(&output)
    );
    // Unscoped, the city model is one outcome, never one for each object.
    let (output, result) = models(&walls, &map);
    assert_eq!(output.status.code(), Some(4), "{}", stderr(&output));
    assert_eq!(open(&result), 1, "{result:#}");
}

/// An ICDD container of the check holds the city model as what it is, and the
/// finding against it is read back.
#[test]
fn a_container_holds_the_city_model_beside_the_ifc_model() {
    let case = Case::new("city-container");
    case.write("model.ifc", &wall(DHHN2016));
    case.write("city.city.json", &neighbour(Some(COMPOUND)));
    let (output, _) = case.boundary_distance(3.1, "horizontal", &["--icdd", "r.icdd"]);
    assert_eq!(output.status.code(), Some(3), "{}", stderr(&output));
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&case.dir)
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
        String::from_utf8(output.stdout).unwrap()
    };
    let listed = run(&["icdd", "read", "r.icdd"]);
    assert!(
        listed.contains("city.city.json") && listed.contains("application/city+json"),
        "{listed}"
    );
    let report = run(&["report", "r.icdd", "--section", "findings"]);
    assert!(report.contains("N1"), "{report}");
}

/// A malformed file is refused by name before anything is checked.
#[test]
fn a_malformed_city_model_is_refused_by_name() {
    let case = Case::new("city-malformed");
    case.write("model.ifc", &wall(DHHN2016));
    let mut file: Value = serde_json::from_str(&neighbour(Some(COMPOUND))).unwrap();
    file["CityObjects"]["N1"]["geometry"][0]["boundaries"][0][0][0][0] = json!(8);
    case.write("city.city.json", &file.to_string());
    let (output, result) = case.boundary_distance(1.0, "minimum_3d", &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(result, Value::Null);
    let message = stderr(&output);
    assert!(
        message.contains("city.city.json") && message.contains("names the vertex 8"),
        "{message}"
    );
}
