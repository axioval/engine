//! `axioval check` of an IFC model beside a scan of what was built (#191)
//! end to end through the real binary: an invented wall, and LAS, LAZ and
//! E57 files of the surface it was built with.
#![allow(missing_docs)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use axioval::ifc::IFC4_TYPE_SYSTEM;
use serde_json::{Value, json};

#[path = "../../../sources/geometry/pointcloud/tests/common/mod.rs"]
mod clouds;
use clouds::{Las, Stored, e57};

/// The wall: 2 m long, 0.24 m thick, 1 m high, its front at y 0 looking
/// against y.
const LONG: f64 = 2.0;
const THICK: f64 = 0.24;
const HIGH: f64 = 1.0;

/// The map the model stands on, its x axis turned by the 3-4-5 angle.
const EAST: f64 = 565_000.0;
const NORTH: f64 = 5_930_000.0;
const ABOVE: f64 = 12.0;
const AXIS: [f64; 2] = [0.8, 0.6];

const UTM: &str = r#"PROJCS["ETRS89 / UTM zone 32N",UNIT["metre",1],AUTHORITY["EPSG","25832"]]"#;

fn compound(plan: &str) -> String {
    format!(
        r#"COMPD_CS["both",{plan},VERT_CS["DHHN2016 height",UNIT["metre",1],
           AUTHORITY["EPSG","7837"]]]"#
    )
}

/// The wall's model, georeferenced by the `IfcProjectedCRS` arguments `crs`
/// or not at all, and a table 0.3 m before it, 0.5 m high.
fn model(crs: Option<&str>) -> String {
    model_at([0.0; 2], crs)
}

/// The same, everything placed at `[x, y]` in the model's own coordinates.
fn model_at([x, y]: [f64; 2], crs: Option<&str>) -> String {
    let mut data = format!(
        "#1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #30=IFCCARTESIANPOINT(({x:?},{y:?},0.));\n\
         #31=IFCAXIS2PLACEMENT3D(#30,$,$);\n\
         #3=IFCLOCALPLACEMENT($,#31);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#2,$);\n\
         #6=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #7=IFCUNITASSIGNMENT((#6));\n\
         #8=IFCPROJECT('0000000000000000000008',$,'P',$,$,$,$,(#5),#7);\n\
         #10=IFCCARTESIANPOINT(({:?},{:?}));\n\
         #11=IFCAXIS2PLACEMENT2D(#10,$);\n\
         #12=IFCRECTANGLEPROFILEDEF(.AREA.,$,#11,{LONG:?},{THICK:?});\n\
         #13=IFCEXTRUDEDAREASOLID(#12,#2,#4,{HIGH:?});\n\
         #14=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#13));\n\
         #15=IFCPRODUCTDEFINITIONSHAPE($,$,(#14));\n\
         #16=IFCWALL('0000000000000000000A16',$,$,$,$,#3,#15,$,$);\n\
         #20=IFCCARTESIANPOINT((1.,-0.5));\n\
         #21=IFCAXIS2PLACEMENT2D(#20,$);\n\
         #22=IFCRECTANGLEPROFILEDEF(.AREA.,$,#21,1.,0.4);\n\
         #23=IFCEXTRUDEDAREASOLID(#22,#2,#4,0.5);\n\
         #24=IFCSHAPEREPRESENTATION(#5,'Body','SweptSolid',(#23));\n\
         #25=IFCPRODUCTDEFINITIONSHAPE($,$,(#24));\n\
         #26=IFCFURNITURE('0000000000000000000A26',$,$,$,$,#3,#25,$,$);\n",
        LONG / 2.0,
        THICK / 2.0,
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

const DHHN2016: &str = "'EPSG:25832',$,$,'DHHN2016',$,$,#6";

fn on_map([x, y, z]: [f64; 3]) -> [f64; 3] {
    let [cos, sin] = AXIS;
    [
        cos * x - sin * y + EAST,
        sin * x + cos * y + NORTH,
        z + ABOVE,
    ]
}

/// The wall's front as scanned every 5 mm, standing `off` before its
/// modelled place, each point up to 1 mm off; without the points `left_out`
/// picks by their place on the wall.
fn front(off: f64, left_out: impl Fn(f64, f64) -> bool) -> Vec<[f64; 3]> {
    let mut points = Vec::new();
    for row in 0..200_u32 {
        for column in 0..400_u32 {
            let (x, z) = (
                f64::from(column).mul_add(0.005, 0.0025),
                f64::from(row).mul_add(0.005, 0.0025),
            );
            if !left_out(x, z) {
                // An error that follows no pattern of the grid.
                let noise = f64::from((column * 7919 + row * 104_729) % 201) / 100.0 - 1.0;
                points.push([x, noise.mul_add(0.001, -off), z]);
            }
        }
    }
    points
}

fn whole(off: f64) -> Vec<[f64; 3]> {
    front(off, |_, _| false)
}

struct Case {
    dir: PathBuf,
}

impl Case {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let case = Self { dir };
        case.write("model.ifc", model(None).as_bytes());
        case
    }

    fn write(&self, name: &str, contents: &[u8]) {
        std::fs::write(self.dir.join(name), contents).unwrap();
    }

    /// Checks that `value` of every object of `class` holds `operator`
    /// against `limit` metres.
    fn check(
        &self,
        (class, value): (&str, &str),
        (operator, limit): (&str, f64),
        extra: &[&str],
    ) -> Checked {
        let name = |text: &str| json!({"default": text, "translations": {}});
        let package = |id: &str| {
            json!({"id": id, "name": name(id), "version": "0.1.0", "description": name(id),
                   "authors": []})
        };
        let parameter = json!({"id": "requirement", "name": name("requirement"),
                               "kind": "expression", "required": true});
        let definitions = json!({
            "schemaVersion": "0.1.0", "package": package("ex:definitions"),
            "objectTypes": {"ex:subject": {"id": "ex:subject", "name": name(class),
                "externalNames": [{"typeSystem": IFC4_TYPE_SYSTEM, "name": class}]}},
            "propertySets": {}, "properties": {},
            "definitions": {"ex:requirement": {"id": "ex:requirement",
                "name": name("Requirement"), "description": name("Requirement"),
                "capability": "axioval:capability.expression",
                "parameters": {"requirement": parameter}}},
        });
        let requirement = json!({
            "kind": "compare", "operator": operator,
            "left": {"kind": "property", "propertySet": "axioval:measured", "property": value},
            "right": {"kind": "literal",
                      "value": {"type": "quantity", "value": limit, "unit": "m"}},
        });
        let ruleset = json!({
            "schemaVersion": "0.1.0", "package": package("ex:rules"),
            "definitionPackages": ["ex:definitions"],
            "root": {"id": "root", "name": name("root"), "folders": [], "rules": [{
                "id": "under-test", "definitionId": "ex:requirement",
                "name": name("Under test"), "severity": "error",
                "applicability": {"kind": "entityType", "objectType": "ex:subject",
                                  "includeSubtypes": true},
                "parameters": {"requirement": {"type": "expression", "value": requirement}},
            }]},
        });
        self.write("definitions.json", definitions.to_string().as_bytes());
        self.write("ruleset.json", ruleset.to_string().as_bytes());
        let saved = self.dir.join("result.json");
        let _ = std::fs::remove_file(&saved);
        let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&self.dir)
            .args(["check", "--model", "model.ifc", "--geometry"])
            .args([
                "--definitions",
                "definitions.json",
                "--ruleset",
                "ruleset.json",
            ])
            .args(["--report", saved.to_str().unwrap()])
            .args(extra)
            .output()
            .unwrap();
        let result = std::fs::read_to_string(&saved)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        Checked { output, result }
    }
}

struct Checked {
    output: Output,
    result: Value,
}

impl Checked {
    fn stderr(&self) -> String {
        String::from_utf8_lossy(&self.output.stderr).into_owned()
    }

    fn list(&self, key: &str) -> &[Value] {
        self.result["report"][key]
            .as_array()
            .map_or(&[], Vec::as_slice)
    }

    /// `passed`, `failed` or `not evaluated`, and what is said of it.
    fn outcome(&self) -> (&'static str, String) {
        assert!(!self.result.is_null(), "{}", self.stderr());
        let (findings, open) = (self.list("findings"), self.list("not_evaluated"));
        match (findings, open) {
            ([], []) => ("passed", String::new()),
            ([finding], []) => ("failed", finding.to_string()),
            ([], [open]) => ("not evaluated", open.to_string()),
            _ => panic!("{}", self.result["report"]),
        }
    }

    fn is(&self, expected: &str) -> String {
        let (outcome, why) = self.outcome();
        assert_eq!(outcome, expected, "{why}\n{}", self.stderr());
        why
    }

    fn cloud(&self) -> &Value {
        &self.result["geometry"]["point_clouds"][0]
    }

    fn warned(&self, code: &str) -> bool {
        self.result["integrity"]
            .as_array()
            .unwrap()
            .iter()
            .any(|record| record["code"] == code)
    }
}

const DEVIATION: &str = "scan_deviation;direction=own_y;side=back;reach=0.1;spacing=0.015";
const AT_MOST: &str = "lessThanOrEquals";
const AT_LEAST: &str = "greaterThanOrEquals";

/// The interval a finding reads, in metres: `… = 0.02..0.03 m`.
fn interval(why: &str) -> (f64, f64) {
    let read = why
        .split_once("axioval:measured.scan_")
        .and_then(|(_, rest)| rest.split_once(" = "))
        .and_then(|(_, rest)| rest.split_once(" m"))
        .and_then(|(bounds, _)| bounds.split_once(".."))
        .unwrap_or_else(|| panic!("no interval in {why}"));
    (read.0.parse().unwrap(), read.1.parse().unwrap())
}

/// Done when: `distance` from a modelled wall to a scanned one reports the
/// deviation interval, in every format.
#[test]
fn a_walls_deviation_from_its_scan_is_an_interval_in_every_format() {
    let points = whole(0.03);
    let laz = Las {
        compressed: true,
        ..Las::of(&points)
    };
    for (name, bytes, format) in [
        ("scan.las", Las::of(&points).write(), "LAS"),
        ("scan.laz", laz.write(), "LAZ"),
        (
            "scan.e57",
            e57(&[(&points, None)], Stored::Double, None),
            "E57",
        ),
    ] {
        let case = Case::new(&format!("cloud-deviation-{format}"));
        case.write(name, &bytes);
        let cloud = format!("0.0015={name}");
        let extra = ["--point-cloud", &cloud, "--point-cloud-in", "model"];
        let judge = |limit| case.check(("IfcWall", DEVIATION), (AT_MOST, limit), &extra);
        // Built 3 cm before its place: surely over 5 mm, surely within 5 cm.
        let failed = judge(0.005);
        let (lower, upper) = interval(&failed.is("failed"));
        assert!(
            lower > 0.01 && lower <= 0.03 && (0.03..0.036).contains(&upper),
            "{lower} {upper}"
        );
        judge(0.05).is("passed");
        // The true deviation itself is within the interval: undecided.
        judge(0.03).is("not evaluated");
        let record = failed.cloud();
        assert_eq!(
            (&record["format"], &record["file"]),
            (&json!(format), &json!(name))
        );
        assert_eq!(
            (&record["points"], &record["kept"]),
            (&json!(80_000), &json!(80_000))
        );
        // Evidence, never objects: the wall is all the rule saw, and the
        // model all the sources.
        assert_eq!(failed.result["sources"].as_array().unwrap().len(), 1);
    }
}

/// Done when: a region without points is not evaluated.
#[test]
fn a_place_without_points_is_not_evaluated() {
    let case = Case::new("cloud-hole");
    let hole = |x: f64, z: f64| (x - 1.2).hypot(z - 0.4) < 0.1;
    case.write("hole.las", &Las::of(&front(0.0, hole)).write());
    case.write("whole.las", &Las::of(&whole(0.0)).write());
    let away: Vec<_> = whole(0.0)
        .iter()
        .map(|[x, y, z]| [x + 9.0, *y, *z])
        .collect();
    case.write("away.las", &Las::of(&away).write());
    let with = |file: &str, value: &str| {
        let cloud = format!("0.0015={file}");
        case.check(
            ("IfcWall", value),
            (AT_MOST, 0.05),
            &["--point-cloud", &cloud, "--point-cloud-in", "model"],
        )
    };
    with("whole.las", DEVIATION).is("passed");
    let why = with("hole.las", DEVIATION).is("not evaluated");
    assert!(
        why.contains("a place without points shows nothing"),
        "{why}"
    );
    assert!(why.contains("sample between 98"), "{why}");
    // The rule may settle for most of the side.
    with("hole.las", &format!("{DEVIATION};coverage=0.95")).is("passed");
    with("hole.las", &format!("{DEVIATION};coverage=0.99")).is("not evaluated");
    let why = with("away.las", DEVIATION).is("not evaluated");
    assert!(why.contains("between 0.0 % and 0.0 %"), "{why}");

    // One room sees one side.
    with("whole.las", &DEVIATION.replace("side=back", "side=seen")).is("passed");
    for side in ["front", "both"] {
        let other = DEVIATION.replace("side=back", &format!("side={side}"));
        with("whole.las", &other).is("not evaluated");
    }
    // Half the wall's thickness and more tells no side from the other.
    let why = with("whole.las", &DEVIATION.replace("reach=0.1", "reach=0.13")).is("not evaluated");
    assert!(why.contains("0.2400 m away"), "{why}");
    let why = with("whole.las", &DEVIATION.replace("reach=0.1", "reach=0.7")).is("not evaluated");
    assert!(why.contains("held within 0.5 m"), "{why}");
}

#[test]
fn a_cloud_on_the_map_is_placed_where_both_name_one_system() {
    let case = Case::new("cloud-map");
    let points: Vec<_> = whole(0.03).into_iter().map(on_map).collect();
    let las = |text: Option<&str>, keys: &[(u16, u16)]| {
        Las {
            offset: [EAST, NORTH, 0.0],
            text,
            keys,
            ..Las::of(&points)
        }
        .write()
    };
    let compound_text = compound(UTM);
    let judge = |file: &str, bytes: &[u8], crs: Option<&str>, extra: &[&str]| {
        case.write("model.ifc", model(crs).as_bytes());
        case.write(file, bytes);
        let cloud = format!("0.0015={file}");
        let mut arguments = vec!["--point-cloud", &cloud, "--point-cloud-in", "map"];
        arguments.extend(extra);
        case.check(("IfcWall", DEVIATION), (AT_MOST, 0.005), &arguments)
    };
    let keys = [(3072, 25832), (3076, 9001), (4096, 7837)];
    let by_e57 = e57(&[(&points, None)], Stored::Double, Some(&compound_text));
    for (file, bytes) in [
        ("text.las", las(Some(&compound_text), &[])),
        ("keys.las", las(None, &keys)),
        ("text.e57", by_e57),
    ] {
        let checked = judge(file, &bytes, Some(DHHN2016), &[]);
        let (lower, upper) = interval(&checked.is("failed"));
        assert!(
            lower > 0.01 && lower <= 0.03 && (0.03..0.036).contains(&upper),
            "{file}"
        );
        let record = checked.cloud();
        assert_eq!(
            (&record["plan_system"], &record["height_system"]),
            (&json!(25832), &json!(7837))
        );
    }
    let zone_33 = compound(&UTM.replace("25832", "25833"));
    let feet = compound(&UTM.replace(r#"["metre",1]"#, r#"["foot",0.3048]"#));
    for (bytes, crs, expected) in [
        (
            las(None, &[]),
            Some(DHHN2016),
            "no coordinate reference system",
        ),
        (
            las(Some(&zone_33), &[]),
            Some(DHHN2016),
            "none are converted",
        ),
        (las(Some(&feet), &[]), Some(DHHN2016), "another unit"),
        (
            las(Some(UTM), &[]),
            Some(DHHN2016),
            "names no height system",
        ),
        (las(Some(&compound_text), &[]), None, "no map conversion"),
        (
            las(Some(&compound_text), &[]),
            Some("'EPSG:25832',$,$,'NN2000',$,$,#6"),
            "heights are in EPSG:7837",
        ),
    ] {
        let checked = judge("off.las", &bytes, crs, &[]);
        let why = checked.is("not evaluated");
        assert!(why.contains(expected), "{expected}: {why}");
        assert!(checked.warned("point-cloud-not-compared"));
        assert!(
            checked.cloud()["refused"]
                .as_str()
                .unwrap()
                .contains(expected)
        );
    }
    // A height system merely unstated may be declared one; a different one
    // never.
    let declared = judge(
        "off.las",
        &las(Some(UTM), &[]),
        Some(DHHN2016),
        &["--declare-shared-frame"],
    );
    declared.is("failed");
    assert!(
        declared.cloud()["heights"]
            .as_str()
            .unwrap()
            .contains("as declared")
    );
}

/// A model far from its origin is measured about a local one; a cloud in its
/// coordinates goes with it, and so does one on the map.
#[test]
fn a_cloud_far_out_stands_where_the_model_does() {
    let case = Case::new("cloud-far");
    let at = [691_034.25, 5_334_876.5];
    let moved: Vec<_> = whole(0.03)
        .iter()
        .map(|[x, y, z]| [x + at[0], y + at[1], *z])
        .collect();
    let stated = compound(UTM);
    let on_the_map: Vec<_> = moved.iter().copied().map(on_map).collect();
    let crs = Some(DHHN2016);
    case.write("model.ifc", model_at(at, crs).as_bytes());
    for (name, points, text, within) in [
        ("own.las", &moved, None, "model"),
        ("map.las", &on_the_map, Some(stated.as_str()), "map"),
    ] {
        let las = Las {
            offset: points[0],
            text,
            ..Las::of(points)
        };
        case.write(name, &las.write());
        let cloud = format!("0.0015={name}");
        let checked = case.check(
            ("IfcWall", DEVIATION),
            (AT_MOST, 0.005),
            &["--point-cloud", &cloud, "--point-cloud-in", within],
        );
        let (lower, upper) = interval(&checked.is("failed"));
        assert!(
            lower > 0.01 && lower <= 0.03 && (0.03..0.036).contains(&upper),
            "{name}"
        );
        assert_eq!(checked.cloud()["kept"], 80_000);
        assert!(checked.result["geometry"]["local_origin"].is_array());
    }
}

#[test]
fn a_clearance_to_what_was_scanned_is_kept_only_on_the_rules_claim() {
    let case = Case::new("cloud-distance");
    // The table stands 0.3 m before the wall.
    case.write("scan.las", &Las::of(&whole(0.0)).write());
    let judge = |value: &str, limit| {
        case.check(
            ("IfcFurniture", value),
            (AT_LEAST, limit),
            &[
                "--point-cloud",
                "0.0015=scan.las",
                "--point-cloud-in",
                "model",
            ],
        )
    };
    let claimed = "scan_distance;reach=0.5;surroundings_spacing=0.01";
    let (lower, upper) = interval(&judge(claimed, 0.35).is("failed"));
    assert!(
        (0.28..0.3).contains(&lower) && (0.3..0.303).contains(&upper),
        "{lower} {upper}"
    );
    judge(claimed, 0.28).is("passed");
    judge(claimed, 0.3).is("not evaluated");
    // Points alone show what is too near, never that nothing is.
    judge("scan_distance;reach=0.5", 0.35).is("failed");
    judge("scan_distance;reach=0.5", 0.28).is("not evaluated");
    let why = judge("scan_distance;reach=0.2", 0.1).is("not evaluated");
    assert!(why.contains("no point within 0.2 m"), "{why}");
}

#[test]
fn an_accuracy_is_never_assumed_and_a_scan_never_forgotten() {
    let case = Case::new("cloud-arguments");
    case.write("scan.las", &Las::of(&whole(0.0)).write());
    let judge =
        |value: &str, extra: &[&str]| case.check(("IfcWall", value), (AT_MOST, 0.05), extra);
    for extra in [
        vec!["--point-cloud", "scan.las", "--point-cloud-in", "model"],
        vec!["--point-cloud", "0=scan.las", "--point-cloud-in", "model"],
        vec!["--point-cloud", "0.002=scan.las"],
        vec![
            "--point-cloud",
            "0.002=none.las",
            "--point-cloud-in",
            "model",
        ],
        vec![
            "--point-cloud",
            "0.002=model.ifc",
            "--point-cloud-in",
            "model",
        ],
    ] {
        let checked = judge(DEVIATION, &extra);
        assert!(
            checked.result.is_null() && !checked.output.status.success(),
            "{extra:?}"
        );
    }
    let without = judge(DEVIATION, &[]);
    let why = without.is("not evaluated");
    assert!(why.contains("no point-cloud service"), "{why}");
    assert!(without.warned("point-cloud-not-supplied"));
    let cloud = [
        "--point-cloud",
        "0.002=scan.las",
        "--point-cloud-in",
        "model",
    ];
    let unread = judge("extent_z", &cloud);
    assert!(unread.warned("point-cloud-not-read"));

    // Past the budget the scan is refused by name.
    let mut small = cloud.to_vec();
    small.extend(["--memory-budget", "256K"]);
    let refused = judge(DEVIATION, &small);
    let why = refused.is("not evaluated");
    assert!(
        why.contains("memory budget of 256.0 KiB") || why.contains("0.2 MiB"),
        "{why}"
    );
    assert!(refused.warned("point-cloud-not-compared"));
}

/// The report is the same whatever the threads and the order of the points.
#[test]
fn a_report_does_not_depend_on_threads_or_the_order_of_points() {
    let case = Case::new("cloud-determinism");
    let points = front(0.01, |x, z| (x - 0.7).hypot(z - 0.3) < 0.05);
    let mut turned = points.clone();
    turned.reverse();
    turned.rotate_left(12_345);
    let mut reports = Vec::new();
    for (index, points) in [&points, &turned].into_iter().enumerate() {
        case.write("scan.las", &Las::of(points).write());
        for threads in ["1", "4"] {
            let checked = case.check(
                ("IfcWall", &format!("{DEVIATION};coverage=0.9")),
                (AT_MOST, 0.002),
                &[
                    "--point-cloud",
                    "0.0015=scan.las",
                    "--point-cloud-in",
                    "model",
                    "--threads",
                    threads,
                ],
            );
            checked.is("failed");
            let sha256 = checked.cloud()["sha256"].as_str().unwrap().to_owned();
            assert_eq!(reports.len() / 2, index);
            reports.push(checked.result.to_string().replace(&sha256, "the file"));
        }
    }
    assert!(reports.iter().all(|report| *report == reports[0]));
}

/// The wall's front scanned as a surface standing `shape` before its place, the
/// points' errors as [`front`]'s.
fn shaped(shape: impl Fn(f64, f64) -> f64) -> Vec<[f64; 3]> {
    whole(0.0)
        .into_iter()
        .map(|[x, y, z]| [x, y - shape(x, z), z])
        .collect()
}

const SIDE: &str = "direction=own_y;side=back;reach=0.1;spacing=0.05";

/// Flat, hollow, bulging and leaning walls, whatever the model says of them
/// (#658). A place's points average to within 0.2 mm; each may be 1.5 mm
/// off, which turns the plane through them by up to thrice that over the height.
#[test]
fn a_walls_flatness_and_plumb_are_read_from_its_scan() {
    let arch = |z: f64| 0.02 * (1.0 - (2.0 * z - 1.0).powi(2));
    let cases = [
        ("flat", shaped(|_, _| 0.03), 0.0, 0.0),
        // 20 mm deep over the wall's height, whichever way.
        ("hollow", shaped(|_, z| -arch(z)), 0.02, 0.0),
        ("bulging", shaped(|_, z| arch(z)), 0.02, 0.0),
        ("leaning", shaped(|_, z| 0.03 * z), 0.0, 0.03),
    ];
    for (name, points, gap, lean) in cases {
        let case = Case::new(&format!("cloud-shape-{name}"));
        case.write("scan.las", &Las::of(&points).write());
        let extra = [
            "--point-cloud",
            "0.0015=scan.las",
            "--point-cloud-in",
            "model",
        ];
        let judge = |value: &str, limit| case.check(("IfcWall", value), (AT_MOST, limit), &extra);
        let flatness = format!("scan_flatness;{SIDE};edge=1");
        // The ends of the edge lie in the middle of the outermost squares.
        judge(&flatness, gap + 0.0035).is("passed");
        judge(&format!("scan_lean;{SIDE}"), lean + 0.005).is("passed");
        if gap > 0.0 {
            let (low, high) = interval(&judge(&flatness, 0.005).is("failed"));
            assert!(
                low > 0.013 && low < 0.02 && high < 0.0235,
                "{name}: {low} {high}"
            );
        }
        if lean > 0.0 {
            let found = judge(&format!("scan_lean;{SIDE}"), 0.005).is("failed");
            let (low, high) = interval(&found);
            assert!(low > 0.025 && high < 0.035, "{name}: {low} {high}");
        }
    }
}

/// A side partly scanned is measured where it is, where the rule takes that.
#[test]
fn a_side_scanned_in_part_says_how_much() {
    let case = Case::new("cloud-shape-part");
    let half = front(0.0, |x, _| x > 1.0);
    case.write("scan.las", &Las::of(&half).write());
    let extra = [
        "--point-cloud",
        "0.0015=scan.las",
        "--point-cloud-in",
        "model",
    ];
    let judge = |value: &str| case.check(("IfcWall", value), (AT_MOST, 0.004), &extra);
    let flatness = format!("scan_flatness;{SIDE};edge=1");
    let why = judge(&flatness).is("not evaluated");
    assert!(why.contains("100 % is asked"), "{why}");
    judge(&format!("{flatness};coverage=0.45")).is("passed");
}
