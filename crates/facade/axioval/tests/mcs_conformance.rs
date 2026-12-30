//! The conformance cases of the Model Checking Specification, pinned in
//! `fixtures/mcs`: every package and archive the format allows is accepted,
//! with the digests the case states, and every other one is refused.
#![cfg(feature = "mcs")]
#![allow(missing_docs)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use axioval::engine::{
    CapabilityRegistry, FormatVersion, NormalForm, PackageFiles, check_definitions, compile,
    conforming_definitions, conforming_ruleset, load_definition_table_files, load_table_files,
    readable,
};
use axioval::ir::{DefinitionPackage, RuleSetPackage};
use axioval::mcs;
use serde::Deserialize;
use serde_json::Value;

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/mcs/conformance")
}

fn read<T: serde::de::DeserializeOwned>(name: &str) -> T {
    let path = folder().join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[derive(Deserialize)]
struct Bases {
    bases: BTreeMap<String, Base>,
}

#[derive(Clone, Deserialize)]
struct Base {
    #[serde(default)]
    ruleset: Value,
    definitions: Value,
    #[serde(default)]
    files: Files,
}

/// The files a case's documents name, in Base64.
#[derive(Clone, Default, Deserialize)]
struct Files(BTreeMap<String, String>);

impl Files {
    fn decoded(&self) -> BTreeMap<String, Vec<u8>> {
        self.0
            .iter()
            .map(|(path, text)| (path.clone(), base64(text)))
            .collect()
    }
}

struct Decoded(BTreeMap<String, Vec<u8>>);

impl PackageFiles for Decoded {
    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| "no such file".to_owned())
    }
}

fn base64(text: &str) -> Vec<u8> {
    let digit = |byte: u8| match byte {
        b'A'..=b'Z' => byte - b'A',
        b'a'..=b'z' => byte - b'a' + 26,
        b'0'..=b'9' => byte - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        other => panic!("{other} in Base64"),
    };
    let digits: Vec<u8> = text.bytes().filter(|b| *b != b'=').map(digit).collect();
    digits
        .chunks(4)
        .flat_map(|chunk| {
            let bits = chunk
                .iter()
                .fold(0_u32, |bits, digit| (bits << 6) | u32::from(*digit))
                << (6 * (4 - chunk.len()));
            bits.to_be_bytes()[1..chunk.len()].to_vec()
        })
        .collect()
}

#[derive(Deserialize)]
struct Cases {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Case {
    id: String,
    title: String,
    base: String,
    change: Vec<Change>,
    files: Option<Files>,
    valid: bool,
    needs: Option<String>,
    #[serde(default)]
    digests: Vec<String>,
    refused_by: Option<String>,
}

/// One operation of a JSON Patch (RFC 6902).
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Change {
    Add { path: String, value: Value },
    Replace { path: String, value: Value },
    Remove { path: String },
}

fn change(document: &mut Value, change: &Change) {
    let (Change::Add { path, .. } | Change::Replace { path, .. } | Change::Remove { path }) =
        change;
    let (parent, name) = path.rsplit_once('/').unwrap();
    let name = name.replace("~1", "/").replace("~0", "~");
    match document.pointer_mut(parent).unwrap() {
        Value::Object(members) => match change {
            Change::Add { value, .. } | Change::Replace { value, .. } => {
                members.insert(name, value.clone());
            }
            Change::Remove { .. } => {
                members.remove(&name).unwrap();
            }
        },
        Value::Array(items) => {
            let at = if name == "-" {
                items.len()
            } else {
                name.parse().unwrap()
            };
            match change {
                Change::Add { value, .. } => items.insert(at, value.clone()),
                Change::Replace { value, .. } => items[at] = value.clone(),
                Change::Remove { .. } => {
                    items.remove(at);
                }
            }
        }
        other => panic!("{path} lies in {other}"),
    }
}

struct Accepted {
    needs: FormatVersion,
    digests: Vec<String>,
}

/// Why a package is refused, and whether reading it already found that.
struct Refused {
    on_reading: bool,
    why: String,
}

#[allow(clippy::needless_pass_by_value)] // What `map_err` hands over.
fn said(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn document<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, String> {
    let text = value.to_string();
    readable(text.as_bytes()).map_err(said)?;
    serde_json::from_str(&text).map_err(said)
}

struct Documents {
    ruleset: Option<RuleSetPackage>,
    definitions: Vec<DefinitionPackage>,
    normals: Vec<NormalForm>,
}

/// The documents of a package, once each conforms to the format.
fn documents(package: &Base) -> Result<Documents, String> {
    let definitions: Vec<DefinitionPackage> = match &package.definitions {
        Value::Array(items) => items.iter().map(document).collect::<Result<_, _>>()?,
        other => return Err(format!("{other} is no list of documents")),
    };
    let ruleset: Option<RuleSetPackage> = match &package.ruleset {
        Value::Null => None,
        value => Some(document(value)?),
    };
    let normals = ruleset
        .iter()
        .map(conforming_ruleset)
        .chain(definitions.iter().map(conforming_definitions))
        .collect::<Result<_, _>>()
        .map_err(said)?;
    Ok(Documents {
        ruleset,
        definitions,
        normals,
    })
}

/// Compiles a package as a host does, and writes it as an archive where it
/// names files that must come along.
fn means_something(documents: &mut Documents, files: Decoded) -> Result<(), String> {
    let registry: CapabilityRegistry = axioval::default_registry().map_err(said)?;
    for package in &mut documents.definitions {
        load_definition_table_files(package, &files).map_err(said)?;
    }
    let definitions = &documents.definitions;
    match &mut documents.ruleset {
        None => check_definitions(&registry, definitions)
            .map(drop)
            .map_err(said),
        Some(ruleset) => {
            load_table_files(ruleset, &files).map_err(said)?;
            let mut plan = compile(&registry, definitions, ruleset).map_err(said)?;
            // Mappings are supplied with the models, in the order given.
            for package in definitions.iter().filter(|p| !p.mappings.is_empty()) {
                plan.supply_mapping(package).map_err(said)?;
            }
            as_archive(ruleset, definitions, files.0)
        }
    }
}

fn accept(package: &Base) -> Result<Accepted, Refused> {
    let refused = |on_reading: bool| move |why: String| Refused { on_reading, why };
    let mut documents = documents(package).map_err(refused(true))?;
    means_something(&mut documents, Decoded(package.files.decoded())).map_err(refused(false))?;
    let normals = &documents.normals;
    Ok(Accepted {
        needs: normals.iter().map(NormalForm::needs).max().unwrap(),
        digests: normals.iter().map(NormalForm::digest).collect(),
    })
}

/// What a package's images hold is only read where they come along.
fn as_archive(
    ruleset: &RuleSetPackage,
    definitions: &[DefinitionPackage],
    files: BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    let carried = definitions
        .iter()
        .filter(|package| {
            ruleset
                .definition_packages
                .iter()
                .any(|used| used.id() == package.package.id && used.pin().is_none())
        })
        .fold(Vec::<DefinitionPackage>::new(), |mut carried, package| {
            if !carried.contains(package) {
                carried.push(package.clone());
            }
            carried
        });
    let mut package = mcs::Package::of_ruleset(ruleset.clone(), carried);
    for (path, content) in files {
        if package.named_files().contains(&path) {
            package = package.with_file(path, content);
        }
    }
    package.write().map(drop).map_err(said)
}

#[test]
fn every_case_is_decided_as_the_specification_states() {
    let bases: Bases = read("bases.json");
    let mut files: Vec<String> = std::fs::read_dir(folder())
        .unwrap()
        .filter_map(|entry| entry.unwrap().file_name().into_string().ok())
        .filter(|name| !matches!(name.as_str(), "bases.json" | "archives.json" | "archives"))
        .collect();
    files.sort();
    let (mut count, mut wrong) = (0, Vec::new());
    for name in files {
        for case in read::<Cases>(&name).cases {
            count += 1;
            let mut package = bases.bases[&case.base].clone();
            let mut document = serde_json::json!({
                "ruleset": package.ruleset, "definitions": package.definitions,
            });
            for step in &case.change {
                change(&mut document, step);
            }
            package.ruleset = document["ruleset"].take();
            package.definitions = document["definitions"].take();
            if let Some(files) = case.files {
                package.files = files;
            }
            let say = |what: &str| format!("{} ({}): {what}", case.id, case.title);
            match (accept(&package), case.valid) {
                (Err(refused), true) => wrong.push(say(&format!("refused: {}", refused.why))),
                (Ok(_), false) => wrong.push(say(&format!(
                    "accepted, to be refused by the {}",
                    case.refused_by.as_deref().unwrap_or("reader")
                ))),
                (Ok(accepted), true) => {
                    if accepted.digests != case.digests {
                        wrong.push(say(&format!("has the digests {:?}", accepted.digests)));
                    }
                    if Some(accepted.needs.to_string()) != case.needs {
                        wrong.push(say(&format!("needs {}", accepted.needs)));
                    }
                }
                // What the schema refuses needs no check to be known.
                (Err(refused), false) => {
                    if case.refused_by.as_deref() == Some("structure") && !refused.on_reading {
                        wrong.push(say(&format!(
                            "read without complaint, then: {}",
                            refused.why
                        )));
                    }
                }
            }
        }
    }
    assert!(count > 700, "only {count} cases were read");
    assert!(
        wrong.is_empty(),
        "{} of {count} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[derive(Deserialize)]
struct Archives {
    cases: Vec<ArchiveCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ArchiveCase {
    id: String,
    title: String,
    file: String,
    valid: bool,
    #[serde(rename = "sha256")]
    _sha256: String,
    #[serde(rename = "refusedBy")]
    _refused_by: Option<String>,
}

#[test]
fn every_archive_is_read_as_the_specification_states() {
    let archives: Archives = read("archives.json");
    let mut wrong = Vec::new();
    for case in &archives.cases {
        let bytes = std::fs::read(folder().join(&case.file)).unwrap();
        let say = |what: &str| format!("{} ({}): {what}", case.id, case.title);
        match (mcs::read(&bytes), case.valid) {
            (Err(error), true) => wrong.push(say(&format!("refused: {error}"))),
            (Ok(_), false) => wrong.push(say("read, to be refused")),
            (Ok(archive), true) => {
                // Written again, it is the same package in the current format.
                let written = mcs::Package::from(archive.clone()).write().unwrap();
                let again = mcs::read(&written).unwrap();
                assert_eq!(again.format_version(), mcs::FORMAT_VERSION);
                if (again.identity(), again.ruleset(), again.tests())
                    != (archive.identity(), archive.ruleset(), archive.tests())
                    || again.definitions().len() != archive.definitions().len()
                {
                    wrong.push(say("is another package once written again"));
                }
            }
            (Err(_), false) => {}
        }
    }
    assert!(archives.cases.len() > 60, "{}", archives.cases.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
