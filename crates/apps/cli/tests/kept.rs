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
        let case = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../fixtures/parity/cases")
            .join(case);
        Command::new(env!("CARGO_BIN_EXE_axioval"))
            .current_dir(&self.0)
            .args(["check", "--geometry", "--timings", "--threads", "1"])
            .args(["--model", "model.ifc", "--report", "report.json"])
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
        let output = self.check(case, args);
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
