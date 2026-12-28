//! How a ruleset finds the definition packages it uses, and what a package
//! must state about itself.
#![allow(missing_docs)]

use axioval_engine::{
    CapabilityEvaluation, CapabilityRegistry, CompiledRule, EngineError, FormatVersion, NormalForm,
    ParameterDescriptor, ParameterType, RuleCapability, RuleContext, check_definitions, compile,
    compile_rulesets, conforming_definitions, conforming_ruleset,
};
use axioval_ir::contract::{PinnedDefinitions, UsedDefinitions};
use axioval_ir::{DefinitionPackage, RuleSetPackage};
use serde_json::{Value, json};

struct Stub;
impl RuleCapability for Stub {
    fn id(&self) -> &'static str {
        "axioval:capability.property-exists"
    }
    fn parameters(&self) -> Vec<ParameterDescriptor> {
        vec![ParameterDescriptor::required(
            "property",
            ParameterType::PropertyReference,
        )]
    }
    fn evaluate(&self, _: &RuleContext<'_>, _: &CompiledRule) -> CapabilityEvaluation {
        CapabilityEvaluation::evaluated(vec![])
    }
}

fn registry() -> CapabilityRegistry {
    CapabilityRegistry::new().register(Stub).unwrap()
}

fn definitions_json() -> Value {
    serde_json::from_str(include_str!(
        "../../../../fixtures/schema-v0.1.0/definitions.json"
    ))
    .unwrap()
}

fn ruleset_json() -> Value {
    serde_json::from_str(include_str!(
        "../../../../fixtures/schema-v0.1.0/ruleset.json"
    ))
    .unwrap()
}

fn definitions(version: &str) -> DefinitionPackage {
    let mut package: DefinitionPackage = serde_json::from_value(definitions_json()).unwrap();
    package.package.version = version.into();
    package
}

fn pin(package: &DefinitionPackage) -> UsedDefinitions {
    UsedDefinitions::Pinned(PinnedDefinitions {
        id: package.package.id.clone(),
        version: package.package.version.clone(),
        digest: conforming_definitions(package).unwrap().digest(),
    })
}

/// The example ruleset as `id`, using `used`.
fn ruleset(id: &str, used: UsedDefinitions) -> RuleSetPackage {
    let mut ruleset: RuleSetPackage = serde_json::from_value(ruleset_json()).unwrap();
    ruleset.schema_version = "0.2.0".into();
    ruleset.package.id = id.into();
    ruleset.definition_packages = vec![used];
    ruleset
}

#[test]
fn a_pin_picks_its_version_and_refuses_every_other() {
    let (first, second) = (definitions("1.0.0"), definitions("2.0.0"));
    let pinned = ruleset("t:rules", pin(&first));
    let supplied = [second.clone(), first.clone()];
    let plan = compile(&registry(), &supplied, &pinned).unwrap();
    let [checked] = plan.packages() else {
        panic!("{:?}", plan.packages());
    };
    assert_eq!(checked.id, "t:rules");
    assert_eq!(
        checked.digest,
        conforming_ruleset(&pinned).unwrap().digest()
    );
    assert_eq!(checked.definitions[0].version, "1.0.0");
    assert!(checked.definitions[0].pinned);

    let error = compile(&registry(), &[second], &pinned).unwrap_err();
    assert!(
        matches!(&error, EngineError::OtherDefinitionPackage { version, supplied, .. }
            if version == "1.0.0" && supplied.starts_with("2.0.0 with sha256:")),
        "{error}"
    );
    // The version alone does not make it the package that was pinned.
    let mut edited = first;
    edited.definitions.values_mut().next().unwrap().tags = vec!["edited".into()];
    assert!(matches!(
        compile(&registry(), &[edited], &pinned),
        Err(EngineError::OtherDefinitionPackage { .. })
    ));
    assert!(matches!(
        compile(&registry(), &[], &pinned),
        Err(EngineError::MissingDefinitionPackage(_))
    ));
}

#[test]
fn rulesets_of_one_run_share_one_version_of_a_package() {
    let (first, second) = (definitions("1.0.0"), definitions("2.0.0"));
    let supplied = [first.clone(), second.clone()];
    let rulesets = [ruleset("t:a", pin(&first)), ruleset("t:b", pin(&second))];
    assert!(matches!(
        compile_rulesets(&registry(), &supplied, &rulesets),
        Err(EngineError::DefinitionPackageVersions { first, second, .. })
            if first == "t:a" && second == "t:b"
    ));
    let rulesets = [ruleset("t:a", pin(&first)), ruleset("t:b", pin(&first))];
    let plan = compile_rulesets(&registry(), &supplied, &rulesets).unwrap();
    let ids: Vec<&str> = plan.packages().iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["t:a", "t:b"]);
}

/// However a package is written down, it has one digest; what it says
/// changes it.
#[test]
fn a_digest_is_of_what_a_package_says() {
    let digest = |value: Value| {
        let package: DefinitionPackage = serde_json::from_value(value).unwrap();
        conforming_definitions(&package).unwrap().digest()
    };
    let plain = digest(definitions_json());
    let mut spelled_out = definitions_json();
    let parameter = &mut spelled_out["definitions"]["axioval:example.property-exists"]["parameters"]
        ["property"];
    parameter["fixed"] = json!(false);
    parameter["columns"] = json!([]);
    parameter["defaultValue"] = Value::Null;
    assert_eq!(digest(spelled_out), plain);
    let mut changed = definitions_json();
    changed["package"]["name"]["default"] = json!("Other definitions");
    assert_ne!(digest(changed), plain);
}

#[test]
fn a_package_states_the_version_it_needs() {
    let refused = |version: &str, used: UsedDefinitions| {
        let mut ruleset = ruleset("t:rules", used);
        ruleset.schema_version = version.into();
        conforming_ruleset(&ruleset).unwrap_err()
    };
    let package = definitions("1.0.0");
    match refused("0.1.0", pin(&package)) {
        EngineError::UnderstatedSchemaVersion { part, needs, .. } => {
            assert!(part.starts_with("definitionPackages["), "{part}");
            assert_eq!(needs, "0.2.0".parse::<FormatVersion>().unwrap());
        }
        other => panic!("{other:?}"),
    }
    for version in ["0.4.0", "1.0.0", "0.2", "latest"] {
        assert!(
            matches!(
                refused(version, package.package.id.as_str().into()),
                EngineError::UnsupportedSchemaVersion { .. }
            ),
            "{version}"
        );
    }
    let plain: RuleSetPackage = serde_json::from_value(ruleset_json()).unwrap();
    assert_eq!(
        NormalForm::of_ruleset(&plain).unwrap().needs(),
        FormatVersion::FIRST
    );
}

/// What a package says about itself decides nothing, so only the compiler
/// can say that it is wrong.
#[test]
fn what_a_package_says_about_itself_names_things_it_has() {
    let at = |change: fn(&mut Value)| {
        let mut value = ruleset_json();
        change(&mut value);
        let ruleset: RuleSetPackage = serde_json::from_value(value).unwrap();
        match compile(&registry(), &[definitions("0.1.0")], &ruleset).unwrap_err() {
            EngineError::InvalidPackage { path, detail, .. } => format!("{path}: {detail}"),
            other => panic!("{other:?}"),
        }
    };
    let rule = "root.rules[wall-reference-required]";
    for (change, expected) in [
        (
            (|v| v["root"]["rules"][0]["requirements"][0]["targetGroups"] = json!(["roofs"]))
                as fn(&mut Value),
            format!(
                "{rule}.requirements[reference-required].targetGroups: the rule has no target group `roofs`"
            ),
        ),
        (
            |v| {
                v["root"]["rules"][0]["citations"] =
                    json!([{"id": "a", "sourceId": "axioval:unknown", "locators": []}]);
            },
            format!(
                "{rule}.citations[a].sourceId: the package declares no source `axioval:unknown`"
            ),
        ),
        (
            |v| v["root"]["rules"][0]["explanatoryImages"][0]["mediaType"] = json!("image/png"),
            format!(
                "{rule}.explanatoryImages[wall-reference].mediaType: `assets/wall-reference.svg` is \
                 no file name of the media type `image/png`"
            ),
        ),
    ] {
        assert_eq!(at(change), expected);
    }
}

#[test]
fn a_library_is_checked_without_a_ruleset() {
    let library = definitions("1.0.0");
    assert_eq!(
        check_definitions(&registry(), std::slice::from_ref(&library)),
        Ok(1)
    );
    let mut unknown = library.clone();
    unknown.definitions.values_mut().next().unwrap().capability = "axioval:capability.other".into();
    assert!(matches!(
        check_definitions(&registry(), &[unknown]),
        Err(EngineError::UnknownCapability(_))
    ));
    assert!(matches!(
        check_definitions(&registry(), &[library.clone(), library]),
        Err(EngineError::DuplicateDefinitionPackage(_))
    ));
}
