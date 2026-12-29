//! Measurements another program computes (#627, ADR 0009), end to end through
//! the real binary: the example under `docs/examples/supplied-measurements`.
#![allow(missing_docs)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};

const EXAMPLE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../docs/examples/supplied-measurements"
);

fn read(file: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(format!("{EXAMPLE}/{file}")).unwrap()).unwrap()
}

/// A folder of the test's own.
fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("supplied-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The example checked with the results `supplied`, and more arguments.
fn run(name: &str, supplied: Option<&Value>, more: &[&str]) -> (Output, Option<Value>) {
    let dir = folder(name);
    let example = |file: &str| format!("{EXAMPLE}/{file}");
    let mut command = Command::new(env!("CARGO_BIN_EXE_axioval"));
    command
        .current_dir(&dir)
        .args(["check", "--model", &example("model.ifc")])
        .args(["--definitions", &example("definitions.json")])
        .args(["--ruleset", &example("ruleset.json")])
        .args(["--report", "result.json"])
        .args(more);
    if let Some(supplied) = supplied {
        std::fs::write(dir.join("sunlight.json"), supplied.to_string()).unwrap();
        command.args(["--measurements", "sunlight.json"]);
    }
    let output = command.output().unwrap();
    let result = std::fs::read_to_string(dir.join("result.json"))
        .ok()
        .map(|text| serde_json::from_str(&text).unwrap());
    (output, result)
}

/// The messages of what was not evaluated.
fn open(result: &Value) -> Vec<String> {
    result["report"]["not_evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["message"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_window_passes_fails_or_stays_open_on_what_the_program_found() {
    let (output, result) = run("example", Some(&read("sunlight.json")), &[]);
    let result = result.unwrap_or_else(|| panic!("{output:?}"));
    let findings = result["report"]["findings"].as_array().unwrap();
    // The north window; the south one passes and is told of nowhere.
    assert_eq!(findings.len(), 1, "{result:#}");
    let evidence = &findings[0]["evidence"][0];
    assert_eq!(evidence["exact"], false);
    let locator = evidence["locator"].as_str().unwrap();
    assert!(
        locator.contains("program=sunlight.py 1.0.0") && locator.contains(";sha256="),
        "{locator}"
    );
    let open = open(&result);
    assert_eq!(open.len(), 2, "{open:?}");
    assert!(
        open.iter()
            .any(|why| why.contains("did not measure it: the window fills no opening"))
    );
    assert!(open.iter().any(|why| why.contains("allow both answers")));
    let record = &result["measurement_files"][0];
    assert_eq!(record["measurement"], "axioval:example.sunlight-hours");
    assert_eq!(record["program"], "sunlight.py");
    assert_eq!(record["entries"], 4);
}

#[test]
fn the_program_computes_the_results_the_example_has() {
    let output = Command::new("python3")
        .args(["-B", "sunlight.py", "model.ifc"])
        .current_dir(EXAMPLE)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let mut computed: Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut kept = read("sunlight.json");
    computed["date"] = Value::Null;
    kept["date"] = Value::Null;
    assert_eq!(
        computed, kept,
        "run sunlight.py again and commit its output"
    );
}

#[test]
fn results_that_do_not_fit_the_check_leave_every_window_open_and_say_so() {
    let mut of_another_model = read("sunlight.json");
    of_another_model["models"] = json!([format!("sha256:{}", "0".repeat(64))]);
    let mut of_another_day = read("sunlight.json");
    of_another_day["arguments"]["day"]["value"] = json!("06-21");
    let mut without_one = read("sunlight.json");
    without_one["results"] = json!({"elsewhere": {"value": 9.0}});
    for (name, supplied, code, why) in [
        (
            "none",
            None,
            "measurement-not-supplied",
            "supplied at check time",
        ),
        (
            "model",
            Some(of_another_model),
            "measurement-not-read",
            "and the checked model is",
        ),
        (
            "day",
            Some(of_another_day),
            "measurement-not-read",
            "computed with day = `06-21`",
        ),
        ("entry", Some(without_one), "", "states no result for"),
    ] {
        let (_, result) = run(name, supplied.as_ref(), &[]);
        let result = result.unwrap();
        assert!(result["report"]["findings"].as_array().unwrap().is_empty());
        let open = open(&result);
        assert_eq!(open.len(), 4, "{name}: {open:?}");
        assert!(
            open.iter().all(|message| message.contains(why)),
            "{name}: {open:?}"
        );
        let warned = result["integrity"].to_string();
        assert!(warned.contains(code), "{name}: {warned}");
    }
    // A revision the host states for the model names it as well.
    let mut revision = read("sunlight.json");
    revision["models"] = json!(["issue C"]);
    let (_, result) = run(
        "revision",
        Some(&revision),
        &["--model-revision", "issue C"],
    );
    assert_eq!(open(&result.unwrap()).len(), 2);
}

#[test]
fn a_file_that_cannot_be_right_stops_the_check() {
    for (name, change, expected) in [
        ("unit", json!({"unit": "m"}), "no unit of `time`"),
        (
            "undeclared",
            json!({"measurement": "axioval:example.noise"}),
            "no definition package",
        ),
        (
            "format",
            json!({"formatVersion": "7.0.0"}),
            "format version is 7.0.0",
        ),
    ] {
        let mut supplied = read("sunlight.json");
        for (key, value) in change.as_object().unwrap() {
            supplied[key] = value.clone();
        }
        let (output, result) = run(name, Some(&supplied), &[]);
        let error = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{error}");
        assert!(result.is_none() && error.contains(expected), "{error}");
    }
}

#[test]
fn the_catalogue_lists_the_measurement_as_supplied() {
    let output = Command::new(env!("CARGO_BIN_EXE_axioval"))
        .args(["catalogue", "--definitions"])
        .arg(format!("{EXAMPLE}/definitions.json"))
        .output()
        .unwrap();
    let catalogue: Value = serde_json::from_slice(&output.stdout).unwrap();
    let listed = &catalogue["concepts"][0]["measurements"]["axioval:example.sunlight-hours"];
    assert_eq!(listed["origin"], "supplied");
    assert_eq!(listed["dimension"], "time");
}
