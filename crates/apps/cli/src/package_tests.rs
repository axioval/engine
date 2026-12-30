//! `axioval test`: runs the tests a rule package carries, so whoever
//! receives one sees that this engine decides it as its author's did.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use axioval::engine::{EvidenceSession, Runtime, compile};
use axioval::ir::contract::{PackageTest, RuleFolder, TestExpectation};
use axioval::ir::{DefinitionPackage, ObjectId, Report, RuleSetPackage, Scope};
use clap::Args;

use crate::terrain::{TerrainArg, TerrainIn};
use crate::zones::ZoneArg;
use crate::{ModelArg, Outcome, PackageFile, geometry, load_definitions, load_ruleset};

/// How a test names an outcome about every model together.
const PROJECT: &str = "project";

#[derive(Args)]
pub(crate) struct TestArgs {
    /// A ruleset package: an MCS archive, or a JSON ruleset with its tests
    /// in a `tests` folder beside it. Repeat for several.
    #[arg(required = true, value_name = "PACKAGE")]
    packages: Vec<PathBuf>,
    /// A definition package a ruleset uses and does not carry, or a package
    /// of mappings its tests name: JSON, or an MCS `definitions` archive.
    /// Repeat for several.
    #[arg(long, value_name = "FILE")]
    definitions: Vec<PathBuf>,
}

/// The tests of one package, with where their models lie.
struct Tests {
    carried: Vec<PackageTest>,
    models: PathBuf,
    /// Holds the models of an archive while its tests run.
    _unpacked: Option<Unpacked>,
}

/// A folder removed when it is dropped.
struct Unpacked(PathBuf);

impl Drop for Unpacked {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Unpacked {
    fn new() -> Result<Self, Box<dyn Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "axioval-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(Self(path))
    }
}

impl Tests {
    fn of(path: &Path) -> Result<Self, Box<dyn Error>> {
        match crate::read_package(path)? {
            PackageFile::Archive(archive) => {
                let unpacked = Unpacked::new()?;
                for (name, content) in archive.test_files() {
                    // The reader admits no name that leaves the folder.
                    let file = unpacked.0.join(name);
                    if let Some(folder) = file.parent() {
                        std::fs::create_dir_all(folder)?;
                    }
                    std::fs::write(&file, content)
                        .map_err(|error| format!("{}: {error}", file.display()))?;
                }
                Ok(Self {
                    carried: archive.tests().to_vec(),
                    models: unpacked.0.clone(),
                    _unpacked: Some(unpacked),
                })
            }
            PackageFile::Json(_) => {
                let folder = path.parent().unwrap_or(Path::new("")).join("tests");
                let mut tests = Vec::new();
                if folder.is_dir() {
                    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)?
                        .map(|entry| entry.map(|entry| entry.path()))
                        .collect::<Result<_, _>>()?;
                    files.sort();
                    for file in files {
                        if file
                            .extension()
                            .is_some_and(|extension| extension == "json")
                        {
                            let bytes = std::fs::read(&file)?;
                            let test: PackageTest = crate::parse_package(&file, &bytes)?;
                            axioval::engine::conforming_test(&test)
                                .map_err(|error| format!("{}: {error}", file.display()))?;
                            tests.push(test);
                        }
                    }
                }
                Ok(Self {
                    carried: tests,
                    models: folder,
                    _unpacked: None,
                })
            }
        }
    }
}

/// What each rule found and left open, by how a test names the objects.
type Outcomes = BTreeMap<String, TestExpectation>;

struct Names<'a> {
    session: &'a EvidenceSession,
    /// The path a test names each model by, by its source's document.
    models: BTreeMap<String, &'a str>,
}

impl Names<'_> {
    fn of(&self, scope: &Scope, report: &Report) -> String {
        match scope {
            Scope::Project => PROJECT.to_owned(),
            Scope::Source(source) => self
                .models
                .get(&source.document)
                .map_or_else(|| source.to_string(), |path| (*path).to_owned()),
            Scope::Object(object) => self.object(object, report),
        }
    }

    fn object(&self, id: &ObjectId, report: &Report) -> String {
        report
            .object(self.session.project(), id)
            .and_then(|object| object.external_id(axioval::bcf::IFC_GLOBAL_ID_SCHEME))
            .map_or_else(|| id.to_string(), ToOwned::to_owned)
    }
}

fn rule_ids<'a>(folder: &'a RuleFolder, ids: &mut BTreeSet<&'a str>) {
    ids.extend(folder.rules.iter().map(|rule| rule.id.as_str()));
    folder.folders.iter().for_each(|inner| rule_ids(inner, ids));
}

fn outcomes(report: &Report, names: &Names<'_>) -> Outcomes {
    let mut found: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
    for finding in report.findings() {
        let (failed, _) = found.entry(finding.rule_id.to_string()).or_default();
        failed.insert(names.of(&finding.scope, report));
    }
    for outcome in report.not_evaluated() {
        let (_, open) = found.entry(outcome.rule_id.to_string()).or_default();
        open.insert(names.of(&outcome.scope, report));
    }
    found
        .into_iter()
        .map(|(rule, (failed, open))| {
            let expectation = TestExpectation {
                failed: failed.into_iter().collect(),
                not_evaluated: open.into_iter().collect(),
            };
            (rule, expectation)
        })
        .collect()
}

/// Where the outcomes differ from what the test expects, one line each.
fn differences(expected: &Outcomes, actual: &Outcomes, report: &Report) -> Vec<String> {
    let none = TestExpectation::default();
    let rules: BTreeSet<&String> = expected.keys().chain(actual.keys()).collect();
    let mut lines = Vec::new();
    for rule in rules {
        let expected = expected.get(rule).unwrap_or(&none);
        let actual = actual.get(rule).unwrap_or(&none);
        let before = lines.len();
        for (did, not, expected, actual) in [
            (
                "finds something about",
                "finds nothing about",
                &expected.failed,
                &actual.failed,
            ),
            (
                "cannot decide",
                "decides",
                &expected.not_evaluated,
                &actual.not_evaluated,
            ),
        ] {
            for object in actual.iter().filter(|object| !expected.contains(object)) {
                lines.push(format!(
                    "{rule} {did} {object}, which the test does not expect"
                ));
            }
            for object in expected.iter().filter(|object| !actual.contains(object)) {
                lines.push(format!(
                    "{rule} {not} {object}, against what the test expects"
                ));
            }
        }
        // What an outcome says helps to see why it is there.
        if lines.len() > before {
            let said = report
                .findings()
                .iter()
                .filter(|finding| finding.rule_id.to_string() == *rule)
                .map(|finding| finding.message.as_str())
                .chain(
                    report
                        .not_evaluated()
                        .iter()
                        .filter(|outcome| outcome.rule_id.to_string() == *rule)
                        .map(|outcome| outcome.message.as_str()),
                );
            lines.extend(said.take(3).map(|message| format!("  {message}")));
        }
    }
    lines
}

fn run_test(
    test: &PackageTest,
    models: &Path,
    ruleset: &RuleSetPackage,
    definitions: &[DefinitionPackage],
) -> Result<Vec<String>, Box<dyn Error>> {
    let mut rules = BTreeSet::new();
    rule_ids(&ruleset.root, &mut rules);
    if let Some(unknown) = test
        .expect
        .keys()
        .find(|rule| !rules.contains(rule.as_str()))
    {
        return Err(format!("the ruleset has no rule `{unknown}`").into());
    }
    let registry = axioval::default_registry()?;
    let mut plan = compile(&registry, definitions, ruleset)?;
    for mapping in &test.mappings {
        plan.supply_mapping_named(mapping, definitions)?;
    }
    let zones: Vec<ZoneArg> = test
        .zones
        .iter()
        .map(|zones| ZoneArg::of_test(zones, models))
        .collect();
    crate::zones::supply(&mut plan, &zones)?;
    let terrain: Vec<TerrainArg> = test
        .terrain
        .iter()
        .map(|terrain| TerrainArg::of_test(terrain, models))
        .collect();
    let terrain = crate::terrain::read_terrains(&terrain, Some(TerrainIn::Model), &plan)?.service;
    let given: Vec<ModelArg> = test
        .models
        .iter()
        .map(|model| ModelArg {
            path: models.join(&model.path),
            discipline: model.discipline.clone(),
        })
        .collect();
    let (session, bytes) = crate::sources(&given)?;
    let options =
        crate::cloud::of_test(geometry::Options::meshes(false), &test.point_clouds, models);
    let (session, _) =
        geometry::attach(session, &bytes, options).map_err(|error| format!("geometry: {error}"))?;
    let mut runtime = Runtime::new(registry);
    if let Some(terrain) = terrain {
        runtime = runtime.with_terrain(terrain);
    }
    let report = runtime.run_session(&session, plan)?;
    let names = Names {
        session: &session,
        models: test
            .models
            .iter()
            .map(|model| {
                let file = model.path.rsplit('/').next().unwrap_or(&model.path);
                (file.to_owned(), model.path.as_str())
            })
            .collect(),
    };
    Ok(differences(
        &test.expect,
        &outcomes(&report, &names),
        &report,
    ))
}

pub(crate) fn run(args: &TestArgs) -> Result<Outcome, Box<dyn Error>> {
    let mut supplied = Vec::new();
    for path in &args.definitions {
        supplied.extend(load_definitions(path)?);
    }
    let (mut ran, mut passed, mut without) = (0_usize, 0_usize, false);
    for path in &args.packages {
        let (ruleset, carried) = load_ruleset(path)?;
        let definitions = axioval_mcs::resolve_definitions(supplied.clone(), carried);
        let tests = Tests::of(path)?;
        println!(
            "{} {} ({})",
            ruleset.package.id,
            ruleset.package.version,
            path.display()
        );
        if tests.carried.is_empty() {
            println!("  no tests");
            without = true;
        }
        for test in &tests.carried {
            let lines = run_test(test, &tests.models, &ruleset, &definitions)
                .map_err(|error| format!("{}: test `{}`: {error}", path.display(), test.id))?;
            ran += 1;
            if lines.is_empty() {
                passed += 1;
                println!("  passed {}", test.id);
            } else {
                println!("  FAILED {}", test.id);
                for line in lines {
                    println!("    {line}");
                }
            }
        }
    }
    println!("{passed} of {ran} test(s) passed");
    Ok(if passed < ran {
        Outcome::Findings
    } else if without {
        Outcome::Incomplete
    } else {
        Outcome::Passed
    })
}
