//! `from_bytes(to_bytes(x)) == x` and the same bytes again: over one of
//! everything, every package fixture and every recorded parity report.
#![allow(missing_docs)]

mod support;

use std::path::{Path, PathBuf};

use axioval_binary::{
    BinaryProfile, Container, Contents, Kind, Mesh, OutcomeCounts, PROFILE_ID, Summary,
    UnknownSection,
};
use axioval_export::ExportProfile;
use axioval_ir::{DefinitionPackage, Report, RuleSetPackage};
use serde::Serialize;
use serde_json::Value;
use support::{everything, fixtures, mesh, result};

/// Writes `contents`, reads them back equal and writes the same bytes.
fn round_trip(contents: &Contents) -> Vec<u8> {
    let bytes = contents.to_bytes().unwrap();
    let back = Contents::from_bytes(&bytes).unwrap();
    assert_eq!(&back, contents);
    assert_eq!(back.to_bytes().unwrap(), bytes);
    bytes
}

/// The JSON of both is the same text, member order and number forms alike:
/// equality could be blind to a field (a rule's timing is).
fn same_json(a: &impl Serialize, b: &impl Serialize) {
    assert_eq!(
        serde_json::to_string(a).unwrap(),
        serde_json::to_string(b).unwrap()
    );
}

#[test]
fn one_of_everything_reads_back_equal() {
    let contents = everything();
    let bytes = round_trip(&contents);
    let back = Contents::from_bytes(&bytes).unwrap();
    same_json(&back.report, &contents.report);
    same_json(&back.definitions, &contents.definitions);
    same_json(&back.rulesets, &contents.rulesets);
    let container = Container::read(&bytes).unwrap();
    assert_eq!(container.result::<Value>().unwrap(), Some(result()));
    // `==` takes 0.0 for -0.0.
    let zero = back.meshes[0].positions[1][1];
    assert!(zero == 0.0 && zero.is_sign_negative());
}

#[test]
fn nothing_is_a_file_too() {
    assert_eq!(round_trip(&Contents::default()).len(), 32);
}

fn json_files(directory: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        // The pinned specification: the facade checks its cases.
        if path.ends_with("fixtures/mcs") {
            continue;
        }
        if path.is_dir() {
            json_files(&path, found);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            found.push(path);
        }
    }
}

#[test]
fn every_package_fixture_and_every_parity_report_reads_back_equal() {
    let mut files = Vec::new();
    json_files(&fixtures(), &mut files);
    files.sort();
    let (mut packages, mut rulesets, mut reports) = (0, 0, 0);
    let (mut binary, mut compact) = (0, 0);
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let recorded = path.parent().unwrap().ends_with("recorded");
        let name = path.file_name().unwrap().to_str().unwrap();
        if recorded {
            let report: Report = serde_json::from_str(&text).unwrap();
            let bytes = round_trip(&Contents {
                report: Some(report.clone()),
                ..Contents::default()
            });
            let container = Container::read(&bytes).unwrap();
            same_json(&container.report().unwrap().unwrap(), &report);
            assert_eq!(container.summary().unwrap(), Some(Summary::of(&report)));
            reports += 1;
            binary += bytes.len();
            compact += serde_json::to_vec(&report).unwrap().len();
        } else if name.ends_with("definitions.json") {
            let package: DefinitionPackage = serde_json::from_str(&text).unwrap();
            let bytes = round_trip(&Contents {
                definitions: vec![package.clone()],
                ..Contents::default()
            });
            let container = Container::read(&bytes).unwrap();
            same_json(&container.definitions().unwrap(), &[package]);
            packages += 1;
        } else if name.ends_with("ruleset.json") {
            let ruleset: RuleSetPackage = serde_json::from_str(&text).unwrap();
            let bytes = round_trip(&Contents {
                rulesets: vec![ruleset.clone()],
                ..Contents::default()
            });
            let container = Container::read(&bytes).unwrap();
            same_json(&container.rulesets().unwrap(), &[ruleset]);
            rulesets += 1;
        } else {
            // Neither: the list of models, and what each case compares.
            assert!(["models.json", "parity.json"].contains(&name), "{name}");
        }
    }
    println!(
        "{packages} definition packages, {rulesets} rulesets, {reports} reports: \
         {binary} bytes, {compact} as compact JSON"
    );
    assert!(packages >= 19 && rulesets >= 18 && reports >= 100);
}

#[test]
fn the_profile_loses_nothing() {
    let contents = everything();
    let profile = BinaryProfile;
    assert_eq!(profile.id(), PROFILE_ID);
    assert_eq!(PROFILE_ID, "axioval-binary");

    let packages = profile.export(&contents.definitions, &contents.rulesets[0]);
    assert!(packages.is_complete());
    let mut ids = Vec::new();
    let mut folders = vec![&contents.rulesets[0].root];
    while let Some(folder) = folders.pop() {
        ids.extend(folder.rules.iter().map(|rule| rule.id.clone()));
        folders.extend(folder.folders.iter().rev());
    }
    assert!(!ids.is_empty());
    assert_eq!(packages.exported, ids);
    let back = Contents::from_bytes(&packages.artifact.unwrap()).unwrap();
    assert_eq!(back.definitions, contents.definitions);
    assert_eq!(back.rulesets, contents.rulesets);

    let report = contents.report.unwrap();
    let written = profile.export_report(&report);
    assert!(written.is_complete());
    let back = Contents::from_bytes(&written.artifact.unwrap()).unwrap();
    assert_eq!(back.report, Some(report));

    let tables = contents.tables.unwrap();
    let written = profile.export_takeoff(&tables);
    assert!(written.is_complete());
    let back = Contents::from_bytes(&written.artifact.unwrap()).unwrap();
    assert_eq!(back.tables, Some(tables));
}

/// Counts the bytes read through it.
struct Counted<'a>(std::io::Cursor<Vec<u8>>, &'a std::cell::Cell<usize>);

impl std::io::Read for Counted<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let read = self.0.read(buffer)?;
        self.1.set(self.1.get() + read);
        Ok(read)
    }
}

impl std::io::Seek for Counted<'_> {
    fn seek(&mut self, to: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(to)
    }
}

#[test]
fn a_summary_or_one_mesh_is_read_without_the_rest() {
    let mut contents = everything();
    contents.meshes = (100..200)
        .map(|n| Mesh {
            positions: vec![[f64::from(n); 3]; 1000],
            ..mesh(&format!("#{n}"))
        })
        .collect();
    let bytes = contents.to_bytes().unwrap();
    let total = bytes.len();
    let read = std::cell::Cell::new(0);
    let container = Container::open(Counted(std::io::Cursor::new(bytes), &read)).unwrap();
    let summary = container.summary().unwrap().unwrap();
    assert_eq!(summary, Summary::of(contents.report.as_ref().unwrap()));
    assert_eq!(summary.outcomes.findings, 1);
    assert_eq!(summary.rules["stairs"], OutcomeCounts::default());
    let infos = container.meshes().unwrap();
    let ordinal = infos
        .binary_search_by(|info| info.object.cmp(&contents.meshes[42].object))
        .unwrap();
    let found = container
        .mesh(u32::try_from(ordinal).unwrap(), &infos[ordinal])
        .unwrap();
    assert_eq!(found, contents.meshes[42]);
    assert!(read.get() * 20 < total, "{} of {total}", read.get());

    // In place: the arrays start at multiples of 8, as they are.
    let bytes = contents.to_bytes().unwrap();
    let container = Container::read(&bytes).unwrap();
    let section = container.section(Kind::Positions, 42).unwrap();
    let positions = container.bytes(section).unwrap();
    assert!(matches!(positions, std::borrow::Cow::Borrowed(_)));
    assert_eq!(section.offset % 8, 0);
    assert_eq!(positions[..8], 142.0f64.to_le_bytes());
}

#[test]
fn a_section_of_a_newer_version_is_kept_or_refuses_the_file() {
    let contents = Contents {
        unknown: vec![
            UnknownSection {
                kind: 77,
                bytes: b"first".to_vec(),
            },
            UnknownSection {
                kind: 77,
                bytes: vec![],
            },
        ],
        ..everything()
    };
    let bytes = round_trip(&contents);
    // The same without the flag that lets a reader go on.
    let container = Container::read(&bytes).unwrap();
    let mut strict = bytes.clone();
    let entries = container.sections().len();
    for entry in entries - 2..entries {
        strict[32 + entry * 32 + 28] = 0;
    }
    assert!(matches!(
        Contents::from_bytes(&support::sealed(strict)),
        Err(axioval_binary::Error::UnknownSection(77))
    ));
    // A newer minor version is read, a newer major one is not.
    let mut newer = bytes.clone();
    newer[10] = 9;
    let newer = support::sealed(newer);
    assert_eq!(Container::read(&newer).unwrap().minor(), 9);
    assert_eq!(Contents::from_bytes(&newer).unwrap(), contents);
    let mut newer = bytes;
    newer[8] = 2;
    assert!(matches!(
        Contents::from_bytes(&newer),
        Err(axioval_binary::Error::Version { major: 2, minor: 0 })
    ));
}

#[test]
fn contents_that_contradict_themselves_are_not_written() {
    let refused = |contents: Contents| contents.to_bytes().unwrap_err().to_string();
    let of = |meshes: Vec<Mesh>| Contents {
        meshes,
        ..Contents::default()
    };
    assert!(refused(of(vec![mesh("b"), mesh("a")])).contains("out of order"));
    assert!(refused(of(vec![mesh("a"), mesh("a")])).contains("twice"));
    let mut wrong = mesh("a");
    wrong.triangles[0][2] = 3;
    assert!(refused(of(vec![wrong])).contains("vertex"));
    let mut wrong = mesh("a");
    wrong.positions[0][0] = f64::INFINITY;
    assert!(refused(of(vec![wrong])).contains("finite"));
    let mut wrong = mesh("a");
    wrong.origin[0] = f64::NAN;
    assert!(refused(of(vec![wrong])).contains("finite"));
    let mut alone = everything();
    alone.report = None;
    assert!(refused(alone).contains("needs its report"));
    let known = Contents {
        unknown: vec![UnknownSection {
            kind: 2,
            bytes: vec![],
        }],
        ..Contents::default()
    };
    assert!(refused(known).contains("known"));
}
