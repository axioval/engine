//! `check --keep`: what one process measured, reused by the next (#689, #699).

mod generated;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use generated::building;

/// A folder of a test's own, gone with it.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("kept-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
    /// Checks `model.ifc` with the rules of a public parity case.
    fn check(&self, case: &str, args: &[&str]) -> Output {
        self.check_models(&["model.ifc"], case, args)
    }
    fn check_models(&self, models: &[&str], case: &str, args: &[&str]) -> Output {
        let case = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../fixtures/parity/cases")
            .join(case);
        Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&self.0)
            .args(["check", "--geometry", "--timings", "--threads", "1"])
            .args(models.iter().flat_map(|model| ["--model", model]))
            .args(["--report", "report.json"])
            .arg("--definitions")
            .arg(case.join("definitions.json"))
            .arg("--ruleset")
            .arg(case.join("ruleset.json"))
            .args(args)
            .output()
            .unwrap()
    }
    /// The report of a check, and how many measurements it reused and took.
    fn report(&self, case: &str, args: &[&str]) -> (Vec<u8>, Option<(u64, u64)>) {
        self.report_models(&["model.ifc"], case, args)
    }
    fn report_models(
        &self,
        models: &[&str],
        case: &str,
        args: &[&str],
    ) -> (Vec<u8>, Option<(u64, u64)>) {
        let output = self.check_models(models, case, args);
        let said = String::from_utf8(output.stderr).unwrap();
        assert!(matches!(output.status.code(), Some(0 | 2 | 3)), "{said}");
        let counts = said.lines().find_map(|line| {
            let (reused, rest) = line
                .strip_prefix("kept: ")?
                .split_once(" measurements reused, ")?;
            let (taken, _) = rest.split_once(" taken")?;
            Some((reused.parse().ok()?, taken.parse().ok()?))
        });
        (fs::read(self.file("report.json")).unwrap(), counts)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const KEEP: [&str; 2] = ["--keep", "model.kept"];

/// A second process checks other rules and measures only what the first did
/// not, and a third an edited model.
#[test]
fn the_next_process_measures_only_what_no_other_did() {
    let folder = Folder::new("next");
    fs::write(folder.file("model.ifc"), building(1)).unwrap();
    let (full, none) = folder.report("routes", &[]);
    assert!(none.is_none(), "nothing is kept unasked");
    let (alone, counts) = folder.report("routes", &["--keep", "alone.kept"]);
    let (_, all_taken) = counts.unwrap();
    assert!(alone == full && all_taken > 0);

    folder.report("spans", &KEEP);
    let (after, counts) = folder.report("routes", &KEEP);
    let (_, taken) = counts.unwrap();
    assert!(after == full, "another report after other rules");
    assert!(taken > 0 && taken < all_taken, "{taken} of {all_taken}");
    let (again, counts) = folder.report("routes", &KEEP);
    assert_eq!(again, full);
    assert_eq!(counts.unwrap().1, 0);

    // A table moved, in a new process.
    let model = building(1);
    let edited = model.replacen("((2.60,1.40))", "((2.50,1.40))", 1);
    assert_ne!(edited, model);
    fs::write(folder.file("model.ifc"), edited).unwrap();
    let (full, _) = folder.report("routes", &[]);
    let (again, counts) = folder.report("routes", &KEEP);
    let (reused, taken) = counts.unwrap();
    assert!(again == full, "another report of the edited model");
    assert!(reused > 0 && taken > 0, "{reused} reused, {taken} taken");
}

/// What is no such file is refused before anything is checked, and left as it
/// is; a damaged one changes no report.
#[test]
fn a_foreign_file_is_refused_and_a_damaged_one_harmless() {
    let folder = Folder::new("foreign");
    fs::write(folder.file("model.ifc"), building(1)).unwrap();
    let output = folder.check("spans", &["--keep", "model.ifc"]);
    assert_eq!(output.status.code(), Some(1));
    let said = String::from_utf8(output.stderr).unwrap();
    assert!(said.contains("--keep model.ifc"), "{said}");
    assert_eq!(
        fs::read(folder.file("model.ifc")).unwrap(),
        building(1).into_bytes()
    );

    let (full, _) = folder.report("spans", &KEEP);
    let sound = fs::read(folder.file("model.kept")).unwrap();
    let mut altered = sound.clone();
    altered[sound.len() / 2] ^= 1;
    for damaged in [&sound[..sound.len() / 2], &altered[..], &sound[..5], b""] {
        fs::write(folder.file("model.kept"), damaged).unwrap();
        let (report, _) = folder.report("spans", &KEEP);
        assert!(report == full, "{} bytes", damaged.len());
    }
    let output = folder.check("spans", &["--keep", "model.kept", "--no-reuse"]);
    assert_eq!(output.status.code(), Some(2), "one or the other");
}

/// A model file that bears another name is known by its objects (#710).
#[test]
fn a_renamed_model_is_measured_as_what_it_was() {
    let folder = Folder::new("renamed");
    let model = building(1);
    fs::write(folder.file("house.ifc"), &model).unwrap();
    folder.report_models(&["house.ifc"], "routes", &KEEP);
    // The names hold one another, either way round.
    for name in ["house.ifc.ifc", "se.ifc", "house-2027.ifc"] {
        fs::write(folder.file(name), &model).unwrap();
        let (full, _) = folder.report_models(&[name], "routes", &[]);
        let (again, counts) = folder.report_models(&[name], "routes", &KEEP);
        assert!(again == full, "another report of {name}");
        assert_eq!(counts.unwrap().1, 0, "{name} was measured again");
    }

    // A revision under a name of its own.
    let edited = model.replacen("((2.60,1.40))", "((2.50,1.40))", 1);
    fs::write(folder.file("house-2028.ifc"), edited).unwrap();
    let (full, _) = folder.report_models(&["house-2028.ifc"], "routes", &[]);
    let (again, counts) = folder.report_models(&["house-2028.ifc"], "routes", &KEEP);
    let (reused, taken) = counts.unwrap();
    assert!(again == full, "another report of the revision");
    assert!(reused > 0 && taken > 0, "{reused} reused, {taken} taken");
}

/// Two models of one check keep apart, also where each has the other's file
/// name now, or where they hold objects of the same ids.
#[test]
fn two_models_are_never_taken_for_each_other() {
    let folder = Folder::new("swapped");
    let (one, other) = (building(1), building(2));
    let both = ["a.ifc", "b.ifc"];
    let put = |a: &str, b: &str| {
        fs::write(folder.file("a.ifc"), a).unwrap();
        fs::write(folder.file("b.ifc"), b).unwrap();
    };
    for (a, b) in [(&one, &other), (&other, &one), (&one, &one), (&one, &other)] {
        put(a, b);
        let (full, _) = folder.report_models(&both, "routes", &[]);
        let (again, _) = folder.report_models(&both, "routes", &KEEP);
        assert!(again == full, "another report");
    }
}

/// `--measured` tells what was asked and answered, the same whether it was
/// measured or kept (#711).
#[test]
fn what_was_measured_can_be_read() {
    let folder = Folder::new("measured");
    fs::write(folder.file("model.ifc"), building(1)).unwrap();
    let (full, _) = folder.report("routes", &[]);
    let read = |name: &str, args: &[&str]| {
        let (report, _) = folder.report("routes", &[&["--measured", name], args].concat());
        assert!(report == full, "another report");
        fs::read_to_string(folder.file(name)).unwrap()
    };
    let first = read("first.json", &KEEP);
    assert_eq!(read("again.json", &KEEP), first);
    assert_eq!(read("alone.json", &[]), first);

    let measured: serde_json::Value = serde_json::from_str(&first).unwrap();
    assert_eq!(measured["format"], "axioval.measured");
    let answers = measured["answers"].as_array().unwrap();
    assert!(!answers.is_empty());
    for answer in answers {
        let told = answer["quantities"].as_array().map_or(0, Vec::len);
        assert!(
            !(told > 0 && answer.get("not_measured").is_some()),
            "{answer:#}"
        );
        assert!(answer["evidence"].is_array() && answer["measured_from"].is_array());
    }
    let numbers = answers
        .iter()
        .filter_map(|one| one["quantities"].as_array());
    let numbers: Vec<_> = numbers.flatten().collect();
    assert!(!numbers.is_empty());
    for number in numbers {
        assert!(
            number["lower"].as_f64() <= number["upper"].as_f64(),
            "{number}"
        );
    }
    assert!(first.contains("\"global_id\""), "{first}");
}

/// The bodies go into the file as well: another process meshes what changed
/// (#709).
#[test]
fn the_next_process_reads_the_bodies_it_needs() {
    let folder = Folder::new("bodies");
    let model = building(1);
    fs::write(folder.file("model.ifc"), &model).unwrap();
    let bodies = |name: &str, args: &[&str]| {
        let output = folder.check_models(&[name], "routes", args);
        let said = String::from_utf8(output.stderr).unwrap();
        let line = said.lines().find_map(|line| {
            let (read, rest) = line.strip_prefix("kept: ")?.split_once(" bodies read, ")?;
            let meshed = rest.strip_suffix(" meshed")?;
            Some((read.parse::<u64>().ok()?, meshed.parse::<u64>().ok()?))
        });
        (fs::read(folder.file("report.json")).unwrap(), line)
    };
    let (full, none) = bodies("model.ifc", &[]);
    assert!(none.is_none());
    let (first, counts) = bodies("model.ifc", &KEEP);
    let (read, all) = counts.unwrap();
    assert!(first == full && read == 0 && all > 0);
    let (again, counts) = bodies("model.ifc", &KEEP);
    assert!(again == full, "another report with the bodies read");
    assert_eq!(counts, Some((all, 0)));

    // A table moved, under another name.
    let edited = model.replacen("((2.60,1.40))", "((2.50,1.40))", 1);
    fs::write(folder.file("moved.ifc"), edited).unwrap();
    let (full, _) = bodies("moved.ifc", &[]);
    let (again, counts) = bodies("moved.ifc", &KEEP);
    let (read, meshed) = counts.unwrap();
    assert!(again == full, "another report of the moved table");
    assert!(
        read > 0 && meshed > 0 && meshed < all / 2,
        "{read} read, {meshed} meshed"
    );

    // Other bodies where no exact boundaries are built.
    let args = [&KEEP[..], &["--no-exact-boundaries"]].concat();
    assert_eq!(bodies("model.ifc", &args).1, Some((0, all)));
}
