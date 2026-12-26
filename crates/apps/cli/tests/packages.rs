//! What the command line does with rule packages themselves: their format
//! version, the versions they pin, the record a result keeps of them, the
//! tests they carry, and writing them as archives.
#![allow(missing_docs)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};

const CASES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/mcs/conformance/archives"
);
const PLAIN: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/schema-v0.1.0"
);
const DEFINITIONS: &str = "axioval:example.definitions";

struct Case(PathBuf);

impl Case {
    /// A folder with the example package, of which `change` may change the
    /// rule set.
    fn new(name: &str, change: impl FnOnce(&mut Value)) -> Self {
        let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("packages-{name}"));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("tests/models")).unwrap();
        let case = Self(folder);
        let read = |file: &str| -> Value {
            serde_json::from_slice(&std::fs::read(format!("{PLAIN}/{file}")).unwrap()).unwrap()
        };
        let mut ruleset = read("ruleset.json");
        ruleset["root"]["rules"][0]
            .as_object_mut()
            .unwrap()
            .remove("explanatoryImages");
        change(&mut ruleset);
        case.write("ruleset.json", &ruleset);
        case.write("definitions.json", &read("definitions.json"));
        case
    }

    fn write(&self, name: &str, value: &Value) {
        std::fs::write(self.0.join(name), value.to_string()).unwrap();
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&self.0)
            .args(arguments)
            .output()
            .unwrap()
    }
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr)
}

fn archive(name: &str) -> String {
    format!("{CASES}/{name}.mcs")
}

#[test]
fn a_package_of_a_later_format_is_refused_by_its_version() {
    let case = Case::new("later", |ruleset| {
        ruleset["schemaVersion"] = json!("9.1.0");
        ruleset["somethingNew"] = json!([]);
    });
    let output = case.run(&[
        "validate",
        "--definitions",
        "definitions.json",
        "--ruleset",
        "ruleset.json",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let said = said(&output);
    assert!(said.contains("9.1.0") && said.contains("0.2.0"), "{said}");
    assert!(!said.contains("somethingNew"), "{said}");
}

#[test]
fn a_library_is_validated_alone() {
    let case = Case::new("library", |_| {});
    let output = case.run(&["validate", "--definitions", "definitions.json"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(said(&output).contains("validated 1 rule definition(s)"));
    let output = case.run(&["validate", "--definitions", &archive("library")]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

#[test]
fn a_result_names_the_packages_by_what_they_say_and_a_pin_takes_that_digest() {
    let case = Case::new("record", |_| {});
    let model = std::fs::read(archive_model()).unwrap();
    std::fs::write(case.0.join("model.ifc"), model).unwrap();
    let check = || {
        let output = case.run(&[
            "check",
            "--definitions",
            "definitions.json",
            "--ruleset",
            "ruleset.json",
            "--model",
            "model.ifc",
        ]);
        serde_json::from_slice::<Value>(&output.stdout)
            .unwrap_or_else(|_| panic!("{}", said(&output)))
    };
    let used = check()["packages"][0]["definitions"][0].clone();
    assert_eq!(used["id"], DEFINITIONS);
    assert_eq!(used["pinned"], false);

    let ruleset = |digest: &Value| {
        let mut ruleset: Value =
            serde_json::from_slice(&std::fs::read(case.0.join("ruleset.json")).unwrap()).unwrap();
        ruleset["schemaVersion"] = json!("0.2.0");
        ruleset["definitionPackages"] =
            json!([{"id": DEFINITIONS, "version": used["version"], "digest": digest}]);
        case.write("ruleset.json", &ruleset);
    };
    ruleset(&used["digest"]);
    assert_eq!(check()["packages"][0]["definitions"][0]["pinned"], true);
    ruleset(&json!(format!("sha256:{}", "0".repeat(64))));
    let output = case.run(&[
        "validate",
        "--definitions",
        "definitions.json",
        "--ruleset",
        "ruleset.json",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        said(&output).contains(used["digest"].as_str().unwrap()),
        "{}",
        said(&output)
    );
}

#[test]
fn a_package_is_exported_as_an_archive_that_reads_back() {
    let case = Case::new("export", |_| {});
    let output = case.run(&[
        "export",
        "--profile",
        "mcs",
        "--definitions",
        "definitions.json",
        "--ruleset",
        "ruleset.json",
        "--out",
        "rules.mcs",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    let output = case.run(&["validate", "--ruleset", "rules.mcs"]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
}

/// A model with one wall that states a reference in its place, one that
/// states none, and one that states it elsewhere.
fn archive_model() -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("packages-model");
    std::fs::create_dir_all(&folder).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(archive("tests")).unwrap()).unwrap();
    let path = folder.join(format!("{:?}.ifc", std::thread::current().id()));
    let mut file = std::fs::File::create(&path).unwrap();
    std::io::copy(
        &mut zip.by_name("tests/models/walls.ifc").unwrap(),
        &mut file,
    )
    .unwrap();
    path
}

#[test]
fn an_archive_runs_the_tests_it_carries() {
    let case = Case::new("carried", |_| {});
    let output = case.run(&["test", &archive("tests")]);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert!(said(&output).contains("passed walls"));
    let output = case.run(&["test", &archive("ruleset")]);
    assert_eq!(output.status.code(), Some(4), "{}", said(&output));
    assert!(said(&output).contains("no tests"));
}

#[test]
fn a_test_expects_a_set_of_objects_exactly() {
    let case = Case::new("expected", |_| {});
    std::fs::copy(archive_model(), case.0.join("tests/models/walls.ifc")).unwrap();
    let mut definitions: Value =
        serde_json::from_slice(&std::fs::read(case.0.join("definitions.json")).unwrap()).unwrap();
    let ifc = "https://identifier.buildingsmart.org/uri/buildingsmart/ifc/4.3";
    for (section, id, name) in [
        ("objectTypes", "axioval:example.ifc.wall", "IfcWall"),
        ("properties", "axioval:example.ifc.reference", "Reference"),
        (
            "propertySets",
            "axioval:example.ifc.pset-wall-common",
            "Pset_WallCommon",
        ),
    ] {
        definitions[section][id]["externalNames"] = json!([{"typeSystem": ifc, "name": name}]);
    }
    case.write("definitions.json", &definitions);
    let run = |failed: Value| {
        let test = json!({
            "schemaVersion": "0.2.0", "id": "walls", "name": {"default": "Walls"},
            "models": [{"path": "models/walls.ifc"}],
            "expect": {"wall-reference-required": {"failed": failed}},
        });
        case.write("tests/walls.json", &test);
        case.run(&["test", "ruleset.json", "--definitions", "definitions.json"])
    };
    let (none, elsewhere) = ("27aALoog3H0iktoj3BTqQr", "1WB82dzjRfq6fJM_BqABSa");
    // In whatever order they are written.
    for failed in [json!([none, elsewhere]), json!([elsewhere, none])] {
        let output = run(failed);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    }
    let output = run(json!([none]));
    assert_eq!(output.status.code(), Some(3));
    let line = format!("wall-reference-required finds something about {elsewhere}");
    assert!(said(&output).contains(&line), "{}", said(&output));
    let output = run(json!([none, elsewhere, "0VdN$MZLTgyKa07G$Jko4m"]));
    assert_eq!(output.status.code(), Some(3));
    assert!(said(&output).contains("finds nothing about 0VdN$MZLTgyKa07G$Jko4m"));
}
