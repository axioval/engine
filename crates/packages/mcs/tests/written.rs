//! Archives of container format 0.2.0: written, read back, and each rule of
//! the format refused when it is broken.
#![allow(missing_docs)]

mod support;

use axioval_engine::{CapabilityRegistry, EngineError, compile, conforming_definitions};
use axioval_ir::contract::{
    DefinitionPackage, ExplanatoryImage, LocalizedText, PackageTest, PinnedDefinitions,
    RuleSetPackage, TestModel, UsedDefinitions,
};
use axioval_mcs::{McsError, Package, PackageKind, read};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use support::{Parts, fixture, hex, unpack};

const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><title>Wall</title></svg>";
const LIBRARY: &str = "axioval:example.template-library";

/// A rule set with the concepts and the library it uses, as the first
/// container format carried them.
fn packages() -> (RuleSetPackage, DefinitionPackage, DefinitionPackage) {
    let (ruleset, carried) = read(&fixture("library-rules.mcs"))
        .unwrap()
        .into_ruleset()
        .unwrap();
    let [concepts, library] = carried.try_into().unwrap();
    (ruleset, concepts, library)
}

fn pinned(library: &DefinitionPackage) -> UsedDefinitions {
    UsedDefinitions::Pinned(PinnedDefinitions {
        id: library.package.id.clone(),
        version: library.package.version.clone(),
        digest: conforming_definitions(library).unwrap().digest(),
    })
}

/// The rule set relying on the library without carrying it, with an image
/// and a test.
fn rulebook() -> Package {
    let (mut ruleset, concepts, library) = packages();
    ruleset.schema_version = "0.2.0".into();
    ruleset.definition_packages[1] = pinned(&library);
    let rule = &mut ruleset.root.rules[0];
    rule.explanatory_images = vec![ExplanatoryImage {
        id: "wall".into(),
        path: "images/wall.svg".into(),
        media_type: "image/svg+xml".into(),
        alternative_text: LocalizedText::plain("A wall."),
        caption: None,
    }];
    let test = PackageTest {
        schema_version: "0.2.0".into(),
        id: "one-wall".into(),
        name: LocalizedText::plain("One wall"),
        description: None,
        models: vec![TestModel {
            path: "models/wall.ifc".into(),
            discipline: None,
        }],
        terrain: Vec::new(),
        zones: Vec::new(),
        point_clouds: Vec::new(),
        mappings: Vec::new(),
        expect: [(
            rule.id.clone(),
            serde_json::from_value(json!({"failed": ["x"]})).unwrap(),
        )]
        .into(),
    };
    Package::of_ruleset(ruleset, vec![concepts])
        .with_file("images/wall.svg", SVG.to_vec())
        .with_about("README.md", b"# Walls\n".to_vec())
        .with_about("LICENSE", b"CC0-1.0\n".to_vec())
        .with_test(
            test,
            [("models/wall.ifc".to_owned(), b"ISO-10303-21;".to_vec())],
        )
}

fn refused(change: impl FnOnce(&mut Parts)) -> McsError {
    let mut parts = unpack(&rulebook().write().unwrap());
    change(&mut parts);
    read(&parts.pack()).unwrap_err()
}

fn package_detail(error: McsError) -> String {
    match error {
        McsError::Package { detail, .. } => detail,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_rulebook_reads_back_as_it_was_written() {
    let bytes = rulebook().write().unwrap();
    assert_eq!(
        rulebook().write().unwrap(),
        bytes,
        "one package, one archive"
    );
    let archive = read(&bytes).unwrap();
    assert_eq!(archive.kind(), PackageKind::RuleSet);
    assert_eq!(archive.format_version(), "0.2.0");
    assert_eq!(archive.pkl_version(), None);
    assert_eq!(archive.identity().schema_version, "0.2.0");
    assert_eq!(
        archive.about().keys().collect::<Vec<_>>(),
        ["LICENSE", "README.md"]
    );
    assert_eq!(archive.tests()[0].id, "one-wall");
    assert_eq!(archive.test_files()["models/wall.ifc"], b"ISO-10303-21;");
    let (_, concepts, library) = packages();
    assert_eq!(archive.definitions(), [concepts]);

    // The receiver installs the library the rule set pins, and no other.
    let registry = axioval_rules::register_builtins(CapabilityRegistry::new()).unwrap();
    let (ruleset, mut definitions) = archive.into_ruleset().unwrap();
    definitions.push(library.clone());
    let plan = compile(&registry, &definitions, &ruleset).unwrap();
    assert!(plan.packages()[0].definitions[1].pinned);
    definitions[1].definitions.values_mut().next().unwrap().tags = vec!["changed".into()];
    match compile(&registry, &definitions, &ruleset).unwrap_err() {
        EngineError::OtherDefinitionPackage {
            package, version, ..
        } => assert_eq!((package.as_str(), version.as_str()), (LIBRARY, "0.1.0")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_inventory_states_the_digest_a_package_is_pinned_by() {
    let (_, concepts, library) = packages();
    let bytes = Package::of_definitions(library.clone(), vec![concepts])
        .write()
        .unwrap();
    let archive = read(&bytes).unwrap();
    assert_eq!(archive.kind(), PackageKind::Definitions);
    assert_eq!(archive.identity().id, LIBRARY);
    let parts = unpack(&bytes);
    let member = format!(
        "normalized/definitions/{}.json",
        &hex(&Sha256::digest(LIBRARY.as_bytes()))[..16]
    );
    let entry = parts.metadata["inventory"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == *member)
        .unwrap();
    assert_eq!(
        format!("sha256:{}", entry["sha256"].as_str().unwrap()),
        conforming_definitions(&library).unwrap().digest()
    );
}

#[test]
fn a_rule_set_carries_or_pins_what_it_uses() {
    let (ruleset, concepts, library) = packages();
    let carrying = |ruleset: &RuleSetPackage, carried: &[&DefinitionPackage]| {
        Package::of_ruleset(ruleset.clone(), carried.iter().copied().cloned().collect()).write()
    };
    // Carried, a package needs no pin, and format 0.1.0 states all it uses.
    let archive = read(&carrying(&ruleset, &[&library, &concepts]).unwrap()).unwrap();
    assert_eq!(archive.identity().schema_version, "0.1.0");
    // In the order the rule set names them, whoever packed them.
    assert_eq!(archive.definitions(), [concepts.clone(), library.clone()]);
    assert_eq!(
        carrying(&ruleset, &[&concepts]).unwrap_err(),
        McsError::Unpinned(LIBRARY.into())
    );
    // A carried copy of a pinned package is the pinned one.
    let mut pins = ruleset;
    pins.schema_version = "0.2.0".into();
    pins.definition_packages[1] = pinned(&library);
    carrying(&pins, &[&concepts, &library]).unwrap();
    let mut other = library;
    other.package.version = "0.1.1".into();
    assert_eq!(
        carrying(&pins, &[&concepts, &other]).unwrap_err(),
        McsError::CarriedNotAsPinned(LIBRARY.into())
    );
}

#[test]
fn documents_are_stored_in_their_normal_form() {
    let other_order = refused(|parts| {
        let text = String::from_utf8(parts.files["normalized/ruleset.json"].clone()).unwrap();
        parts
            .files
            .insert("normalized/ruleset.json".into(), format!("{text}\n").into());
    });
    assert_eq!(
        package_detail(other_order),
        "it is not stored in its normal form"
    );
    let stated_default = refused(|parts| {
        let mut ruleset = parts.json("normalized/ruleset.json");
        ruleset["root"]["rules"][0]["enabled"] = json!(true);
        parts.set_json("normalized/ruleset.json", &ruleset);
    });
    assert_eq!(
        package_detail(stated_default),
        "it is not stored in its normal form"
    );
}

#[test]
fn a_later_format_is_named_before_anything_else_is_read() {
    let container = refused(|parts| {
        parts.metadata["formatVersion"] = json!("0.7.0");
        parts.metadata["newThing"] = json!([]);
    });
    assert_eq!(
        container,
        McsError::LaterFormat {
            version: "0.7.0".into()
        }
    );
    let document = refused(|parts| {
        let mut ruleset = parts.json("normalized/ruleset.json");
        ruleset["schemaVersion"] = json!("0.7.0");
        ruleset["newThing"] = json!([]);
        parts.set_json("normalized/ruleset.json", &ruleset);
    });
    assert!(package_detail(document).contains("needs MCS 0.7.0; this engine reads up to 0.4.0"));
}

#[test]
fn the_metadata_states_the_package_and_its_newest_version() {
    for (key, value) in [
        ("id", json!("axioval:example.other")),
        ("version", json!("9.9.9")),
    ] {
        let error = refused(|parts| parts.metadata["package"][key] = value);
        assert!(
            package_detail(error).contains("identity disagrees"),
            "{key}"
        );
    }
    let version = refused(|parts| parts.metadata["package"]["schemaVersion"] = json!("0.1.0"));
    assert!(matches!(version, McsError::Metadata(detail) if detail.contains("newest")));
    let kind = refused(|parts| parts.metadata["package"]["kind"] = json!("definitions"));
    assert_eq!(kind, McsError::DefinitionsCarryRuleSet);
    let gone = refused(|parts| {
        parts.files.remove("normalized/ruleset.json");
    });
    assert_eq!(gone, McsError::RuleSetMissing);
}

#[test]
fn every_file_is_named_and_every_named_file_is_there() {
    let missing = refused(|parts| {
        parts.files.remove("files/images/wall.svg");
    });
    assert!(matches!(missing, McsError::File(detail) if detail.contains("does not hold")));
    let stowaway = refused(|parts| {
        parts.files.insert("files/other.svg".into(), SVG.to_vec());
    });
    assert!(matches!(stowaway, McsError::File(detail) if detail.contains("no document")));
    let script = refused(|parts| {
        let active = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script/></svg>".to_vec();
        parts.files.insert("files/images/wall.svg".into(), active);
    });
    assert!(matches!(script, McsError::Image { path, .. } if path == "images/wall.svg"));
    for place in [
        "extra.txt",
        "about/CHANGELOG.md",
        "about/README/x",
        "tests/notes.txt",
    ] {
        let error = refused(|parts| {
            parts.files.insert(place.into(), b"x".to_vec());
        });
        assert!(matches!(error, McsError::Metadata(_)), "{place}: {error:?}");
    }
}

#[test]
fn a_test_names_rules_and_models_of_its_package() {
    let change = |change: fn(&mut Value)| {
        refused(|parts| {
            let mut test = parts.json("tests/one-wall.json");
            change(&mut test);
            parts.set_json("tests/one-wall.json", &test);
        })
    };
    let rule = change(|test| {
        test["expect"] = json!({"no-such-rule": {"failed": ["x"]}});
    });
    assert!(matches!(rule, McsError::Test { detail, .. } if detail.contains("no-such-rule")));
    let model = change(|test| test["models"][0]["path"] = json!("models/other.ifc"));
    assert!(matches!(model, McsError::Test { detail, .. } if detail.contains("other.ifc")));
    let unused = refused(|parts| {
        parts
            .files
            .insert("tests/models/unused.ifc".into(), b"x".to_vec());
    });
    assert!(matches!(unused, McsError::File(detail) if detail.contains("unused.ifc")));
    let renamed = refused(|parts| {
        let test = parts.files.remove("tests/one-wall.json").unwrap();
        parts.files.insert("tests/two-walls.json".into(), test);
    });
    assert!(package_detail(renamed).contains("not named by its test's id"));
}

#[test]
fn sources_come_along_with_what_they_evaluated_to() {
    let member = format!(
        "normalized/definitions/{}.json",
        &hex(&Sha256::digest(b"axioval:example.library-concepts"))[..16]
    );
    let with_sources = |parts: &mut Parts| {
        for (path, content) in [
            ("source/axioval.json", "{}"),
            ("source/rules.pkl", "amends \"x\""),
            ("source/concepts.pkl", "amends \"y\""),
            ("source/tests/one-wall.pkl", "amends \"z\""),
        ] {
            parts.files.insert(path.into(), content.into());
        }
        parts.metadata["source"] = json!({
            "language": "pkl", "languageVersion": "0.32.1", "packageRoot": "source",
            "modules": {
                "rules.pkl": "normalized/ruleset.json", "concepts.pkl": member,
                "tests/one-wall.pkl": "tests/one-wall.json",
            },
        });
    };
    let mut parts = unpack(&rulebook().write().unwrap());
    with_sources(&mut parts);
    let archive = read(&parts.pack()).unwrap();
    assert_eq!(archive.pkl_version(), Some("0.32.1"));

    let unstated = refused(|parts| {
        with_sources(parts);
        parts.metadata.as_object_mut().unwrap().remove("source");
    });
    let unmapped = refused(|parts| {
        with_sources(parts);
        parts.metadata["source"]["modules"]
            .as_object_mut()
            .unwrap()
            .remove("concepts.pkl");
    });
    let no_manifest = refused(|parts| {
        with_sources(parts);
        parts.files.remove("source/axioval.json");
    });
    for error in [unstated, unmapped, no_manifest] {
        assert!(matches!(error, McsError::Metadata(_)), "{error:?}");
    }
}
