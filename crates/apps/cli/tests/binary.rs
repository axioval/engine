//! `--binary`, `axioval binary` and the `axioval-binary` export profile end
//! to end: the real binary over real packages and IFC.
#![allow(missing_docs)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use axioval::binary::{Contents, Exactness, UnknownSection};
use axioval::ifc::IFC4_TYPE_SYSTEM;
use serde_json::{Value, json};

const FIXTURES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/schema-v0.1.0"
);

/// Two walls without a `Reference`, the second a box 4 m by 0.2 m by 3 m
/// from `(10, 0, z)`.
fn ifc(z: f64) -> String {
    let id = |n: u8| format!("000000000000000000000{n}");
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('n','t',(''),(''),'p','o','a');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
         #3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#2,$);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n\
         #5=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
         #6=IFCUNITASSIGNMENT((#5));\n\
         #7=IFCPROJECT('{}',$,'P',$,$,$,$,(#3),#6);\n\
         #10=IFCCARTESIANPOINT((10.,0.,{z:.3}));\n\
         #11=IFCAXIS2PLACEMENT3D(#10,$,$);\n\
         #12=IFCLOCALPLACEMENT($,#11);\n\
         #13=IFCCARTESIANPOINT((2.,0.1));\n\
         #14=IFCAXIS2PLACEMENT2D(#13,$);\n\
         #15=IFCRECTANGLEPROFILEDEF(.AREA.,$,#14,4.,0.2);\n\
         #16=IFCEXTRUDEDAREASOLID(#15,#2,#4,3.);\n\
         #17=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#16));\n\
         #18=IFCPRODUCTDEFINITIONSHAPE($,$,(#17));\n\
         #20=IFCWALL('{}',$,'plain',$,$,$,$,$,$);\n\
         #21=IFCWALL('{}',$,'box',$,$,#12,#18,$,$);\n\
         ENDSEC;\nEND-ISO-10303-21;\n",
        id(1),
        id(2),
        id(3)
    )
}

struct Case(PathBuf);

impl Case {
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("binary-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = std::fs::read_to_string(format!("{FIXTURES}/definitions.json")).unwrap();
        let mut definitions: Value = serde_json::from_str(&text).unwrap();
        for (section, id, name) in [
            ("objectTypes", "axioval:example.ifc.wall", "IfcWall"),
            ("properties", "axioval:example.ifc.reference", "Reference"),
            (
                "propertySets",
                "axioval:example.ifc.pset-wall-common",
                "Pset_WallCommon",
            ),
        ] {
            definitions[section][id]["externalNames"]
                .as_array_mut()
                .unwrap()
                .push(json!({"typeSystem": IFC4_TYPE_SYSTEM, "name": name}));
        }
        let case = Self(dir);
        case.write("definitions.json", definitions.to_string().as_bytes());
        case.write("model.ifc", ifc(0.0).as_bytes());
        case
    }

    fn write(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.0.join(name), bytes).unwrap();
    }

    fn read(&self, name: &str) -> Vec<u8> {
        std::fs::read(self.0.join(name)).unwrap()
    }

    fn has(&self, name: &str) -> bool {
        self.0.join(name).exists()
    }

    fn contents(&self, name: &str) -> Contents {
        Contents::from_bytes(&self.read(name)).unwrap()
    }

    /// Runs the binary in the case's directory; asserts its exit status.
    fn run(&self, status: i32, args: &[&str]) -> Output {
        let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&self.0)
            .env("SOURCE_DATE_EPOCH", "1790416800")
            .args(args)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(status), "{args:?}: {stderr}");
        output
    }

    fn check(&self, extra: &[&str]) -> Output {
        let ruleset = format!("{FIXTURES}/ruleset.json");
        let mut args = vec!["check", "--model", "model.ifc"];
        args.extend(["--definitions", "definitions.json", "--ruleset", &ruleset]);
        args.extend(extra);
        self.run(3, &args)
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn a_result_goes_to_binary_and_back_byte_for_byte() {
    let case = Case::new("result");
    case.check(&["--rule-status", "--report", "r.json", "--binary", "r.axb"]);
    let written = case.run(0, &["binary", "to-json", "r.axb", "--out", "json"]);
    assert!(text(&written.stdout).contains("result.json"));
    assert_eq!(case.read("json/result.json"), case.read("r.json"));
    // From the JSON the same file again, and from the file itself.
    for from in ["r.json", "r.axb"] {
        case.run(
            0,
            &[
                "binary",
                "from-json",
                "--result",
                from,
                "--out",
                "again.axb",
            ],
        );
        assert_eq!(case.read("again.axb"), case.read("r.axb"), "{from}");
    }

    // Every command reading a result reads it.
    let of = |file: &str| {
        let output = case.run(0, &["report", file, "--json"]);
        text(&output.stdout).replace(file, "RESULT")
    };
    assert_eq!(of("r.axb"), of("r.json"));
    let result: Value = serde_json::from_slice(&case.read("r.json")).unwrap();
    let finding = result["report"]["findings"][0]["id"].as_str().unwrap();
    case.run(
        0,
        &[
            "decide",
            "r.axb",
            "--decisions",
            "d.json",
            "--finding",
            finding,
            "--status",
            "accepted",
            "--author",
            "me",
        ],
    );

    let listed = text(&case.run(0, &["binary", "read", "r.axb"]).stdout);
    assert!(listed.contains("format version 1.0"), "{listed}");
    assert!(listed.contains("report: 2 finding(s)"), "{listed}");
}

#[test]
fn the_same_check_writes_the_same_file() {
    let case = Case::new("deterministic");
    for name in ["a.axb", "b.axb"] {
        case.check(&["--geometry", "--binary-meshes", "--binary", name]);
    }
    assert_eq!(case.read("a.axb"), case.read("b.axb"));
}

#[test]
fn meshes_travel_with_a_result_when_asked_for() {
    let case = Case::new("meshes");
    case.check(&["--geometry", "--binary", "plain.axb"]);
    assert!(case.contents("plain.axb").meshes.is_empty());

    case.check(&[
        "--geometry",
        "--binary",
        "m.axb",
        "--binary-meshes",
        "--report",
        "m.json",
    ]);
    let contents = case.contents("m.axb");
    let [mesh] = contents.meshes.as_slice() else {
        panic!("{:?}", contents.meshes)
    };
    assert_eq!(mesh.object.local_id, "#21");
    // The bridge does not say how far its meshes are from their bodies.
    assert_eq!(mesh.exactness, Exactness::Unstated);
    let extent = |axis: usize| {
        let place = |vertex: &[f64; 3]| mesh.origin[axis] + vertex[axis];
        let values = mesh.positions.iter().map(place);
        let low = values.clone().fold(f64::INFINITY, f64::min);
        (low, values.fold(f64::NEG_INFINITY, f64::max))
    };
    assert_eq!(
        [0, 1, 2].map(extent),
        [(10.0, 14.0), (0.0, 0.2), (0.0, 3.0)]
    );
    assert_eq!(mesh.triangles.len(), 12);

    // JSON has no meshes, and says so.
    let output = case.run(4, &["binary", "to-json", "m.axb", "--out", "json"]);
    assert!(text(&output.stderr).contains("1 mesh(es) are not written"));
    assert_eq!(case.read("json/result.json"), case.read("m.json"));
    let listed = text(&case.run(0, &["binary", "read", "m.axb"]).stdout);
    assert!(listed.contains("meshes: 1, "), "{listed}");

    // Snapshots drawn from the same meshes are what they were.
    let bcf = |name: &str, extra: &[&str]| {
        let mut args = vec!["--geometry", "--bcf", name, "--bcf-snapshots"];
        args.extend(extra);
        case.check(&args);
        case.read(name)
    };
    let both = bcf("both.bcfzip", &["--binary", "b.axb", "--binary-meshes"]);
    assert_eq!(both, bcf("alone.bcfzip", &[]));
    assert_eq!(case.contents("b.axb").meshes, contents.meshes);
}

#[test]
fn meshes_need_geometry_and_a_file() {
    let case = Case::new("usage");
    for args in [
        &["--binary", "m.axb", "--binary-meshes"][..],
        &["--geometry", "--binary-meshes"],
    ] {
        let ruleset = format!("{FIXTURES}/ruleset.json");
        let mut all = vec!["check", "--model", "model.ifc"];
        all.extend(["--definitions", "definitions.json", "--ruleset", &ruleset]);
        all.extend(args);
        case.run(2, &all);
    }
    assert!(!case.has("m.axb"));
}

#[test]
fn a_comparison_is_a_result_too() {
    let case = Case::new("compare");
    std::fs::create_dir_all(case.0.join("old")).unwrap();
    case.write("old/model.ifc", ifc(1.0).as_bytes());
    let args = [
        "compare",
        "--base",
        "old/model.ifc",
        "--revised",
        "model.ifc",
        "--geometry",
        "--report",
        "c.json",
        "--binary",
        "c.axb",
        "--binary-meshes",
    ];
    case.run(3, &args);
    let documents: Vec<_> = case
        .contents("c.axb")
        .meshes
        .into_iter()
        .map(|mesh| mesh.object.source.document)
        .collect();
    assert_eq!(documents, ["model.ifc@base", "model.ifc@revised"]);
    case.run(4, &["binary", "to-json", "c.axb", "--out", "json"]);
    assert_eq!(case.read("json/result.json"), case.read("c.json"));
}

#[test]
fn packages_are_exported_whole_and_check_the_same() {
    let case = Case::new("packages");
    let ruleset = format!("{FIXTURES}/ruleset.json");
    let packages = ["--definitions", "definitions.json", "--ruleset", &ruleset];
    let mut export = vec!["export", "--profile", "axioval-binary"];
    export.extend(packages);
    export.extend(["--out", "rules.axb"]);
    let output = case.run(0, &export);
    assert_eq!(text(&output.stderr), "");
    let mut convert = vec!["binary", "from-json"];
    convert.extend(packages);
    convert.extend(["--out", "same.axb"]);
    case.run(0, &convert);
    assert_eq!(case.read("same.axb"), case.read("rules.axb"));

    case.run(0, &["binary", "to-json", "rules.axb", "--out", "json"]);
    let name = |suffix: &str| {
        std::fs::read_dir(case.0.join("json"))
            .unwrap()
            .map(|entry| entry.unwrap().path().to_str().unwrap().to_owned())
            .find(|path| path.ends_with(suffix))
            .unwrap()
    };
    let exported = case.run(
        3,
        &[
            "check",
            "--model",
            "model.ifc",
            "--definitions",
            &name(".definitions.json"),
            "--ruleset",
            &name(".ruleset.json"),
        ],
    );
    assert_eq!(exported.stdout, case.check(&[]).stdout);
    // It holds no result.
    let output = case.run(1, &["report", "rules.axb"]);
    assert!(text(&output.stderr).contains("holds no check result"));
}

#[test]
fn damage_and_what_is_not_known_are_never_passed_over() {
    let case = Case::new("damage");
    case.check(&["--report", "r.json", "--binary", "r.axb"]);
    let mut bytes = case.read("r.axb");
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    case.write("damaged.axb", &bytes);
    for args in [
        &["report", "damaged.axb"][..],
        &["binary", "read", "damaged.axb"],
        &["binary", "to-json", "damaged.axb", "--out", "json"],
    ] {
        let output = case.run(1, args);
        assert!(text(&output.stderr).contains("damaged"), "{args:?}");
    }
    assert!(!case.has("json"));

    // A section of a newer version is listed.
    let mut contents = case.contents("r.axb");
    contents.unknown.push(UnknownSection {
        kind: 99,
        bytes: b"later".to_vec(),
    });
    case.write("newer.axb", &contents.to_bytes().unwrap());
    let output = case.run(4, &["binary", "read", "newer.axb"]);
    assert!(text(&output.stdout).contains("unknown kind 99"));
    let output = case.run(4, &["binary", "to-json", "newer.axb", "--out", "json"]);
    assert!(text(&output.stderr).contains("1 section(s) this version does not know"));

    // A JSON member no contract has is not dropped on the way.
    let mut result: Value = serde_json::from_slice(&case.read("r.json")).unwrap();
    result["later"] = json!(1);
    case.write("later.json", result.to_string().as_bytes());
    let args = [
        "binary",
        "from-json",
        "--result",
        "later.json",
        "--out",
        "l.axb",
    ];
    let output = case.run(1, &args);
    assert!(text(&output.stderr).contains("$.later"));
    assert!(!case.has("l.axb"));
    case.run(2, &["binary", "from-json", "--out", "l.axb"]);
}
