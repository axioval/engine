//! Container format 0.2.0: the normalized documents are the package.
//!
//! Every document is stored in its normal form, so the SHA-256 the inventory
//! states of it is the digest a rule set pins it by. The files documents name
//! sit under `files/`, readme, licence and notices under `about/`, tests
//! under `tests/`. An author's sources may come along under `source/`; what
//! they evaluate to is for the MCS tools to compare, and nothing here reads
//! them.

use std::collections::{BTreeMap, BTreeSet};

use axioval_engine::{
    EngineError, NormalForm, conforming_definitions, conforming_ruleset, conforming_test,
    load_definition_table_files, load_table_files, readable,
};
use axioval_ir::contract::{
    DefinitionPackage, PackageTest, ParameterValue, RelationKey, RuleFolder, RuleSetPackage,
    UsedDefinitions,
};
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};

use crate::{
    Archive, ArchiveFiles, FORMAT, FORMAT_VERSION, MEDIA_TYPE, McsError, PackageIdentity,
    PackageKind, RULESET_MEMBER, Role, bind_definitions, container, hex, images, inventory,
    is_definition_member, metadata_error, package, role_of, string,
};

/// Where an archive keeps the files its documents name.
pub(crate) const FILES: &str = "files";
/// Where it keeps its readme, licence and notices.
pub(crate) const ABOUT: &str = "about";
/// Where it keeps its tests, and their models in folders below.
pub(crate) const TESTS: &str = "tests";
/// The names of the files under [`ABOUT`], each with any ending.
const ABOUT_NAMES: [&str; 3] = ["README", "LICENSE", "NOTICE"];

type Data = BTreeMap<String, Vec<u8>>;

/// The member a definition package is kept in: named by its id, so every
/// writer names it alike.
pub(crate) fn definition_member(id: &str) -> String {
    let hash = hex(&Sha256::digest(id.as_bytes()));
    format!("normalized/definitions/{}.json", &hash[..16])
}

/// The role of a member by its path.
fn role(name: &str) -> Option<Role> {
    if name == RULESET_MEMBER {
        return Some(Role::RuleSet);
    }
    if is_definition_member(name) {
        return Some(Role::Definition);
    }
    let (folder, rest) = name.split_once('/')?;
    match folder {
        "source" => Some(Role::Source),
        FILES => Some(Role::File),
        ABOUT => (!rest.contains('/') && ABOUT_NAMES.iter().any(|known| rest.starts_with(known)))
            .then_some(Role::About),
        TESTS if rest.contains('/') => Some(Role::TestFile),
        TESTS => rest.strip_suffix(".json").map(|_| Role::Test),
        _ => None,
    }
}

/// Reads an archive whose metadata is `metadata`.
pub(crate) fn read(metadata: &Map<String, Value>, data: &Data) -> Result<Archive, McsError> {
    let (kind, identity) = package_identity(metadata)?;
    let Some(Value::Array(entries)) = metadata.get("inventory") else {
        return Err(metadata_error("invalid metadata inventory"));
    };
    let declared = inventory(entries, data, role)?;
    let named = |wanted: Role| {
        declared
            .iter()
            .filter(move |(_, role)| *role == wanted)
            .map(|(name, _)| name.as_str())
    };
    let files = ArchiveFiles {
        root: FILES.to_owned(),
        members: named(Role::File)
            .map(|name| (name.to_owned(), data[name].clone()))
            .collect(),
    };
    let mut newest = String::new();
    let mut noted = |stated: &str| {
        let version = |text: &str| text.parse::<axioval_engine::FormatVersion>().ok();
        if version(stated) > version(&newest) {
            stated.clone_into(&mut newest);
        }
    };
    let mut carried: Vec<(DefinitionPackage, NormalForm)> = Vec::new();
    for member in named(Role::Definition) {
        let (package, normal) = document(member, &data[member], conforming_definitions)?;
        if member != definition_member(&package.package.id) {
            return Err(refused(member, "it is not named by its package's id"));
        }
        noted(&package.schema_version);
        carried.push((package, normal));
    }
    let ruleset = match (kind, data.get(RULESET_MEMBER)) {
        (PackageKind::RuleSet, None) => return Err(McsError::RuleSetMissing),
        (PackageKind::Definitions, Some(_)) => return Err(McsError::DefinitionsCarryRuleSet),
        (PackageKind::Definitions, None) => None,
        (PackageKind::RuleSet, Some(bytes)) => {
            let (ruleset, _) =
                document::<RuleSetPackage>(RULESET_MEMBER, bytes, conforming_ruleset)?;
            noted(&ruleset.schema_version);
            in_the_order_used(&ruleset, &mut carried)?;
            Some(ruleset)
        }
    };
    let mut definitions: Vec<DefinitionPackage> =
        carried.into_iter().map(|(package, _)| package).collect();
    bind_definitions(&definitions)?;
    identified(kind, &identity, ruleset.as_ref(), &definitions)?;
    let tests = named(Role::Test)
        .map(|member| test_document(member, &data[member]))
        .collect::<Result<Vec<_>, _>>()?;
    for test in &tests {
        noted(&test.schema_version);
    }
    if newest != identity.schema_version {
        return Err(metadata_error(
            "the package's schemaVersion is not the newest its documents state",
        ));
    }
    let test_files: Data = named(Role::TestFile)
        .filter_map(|name| {
            let path = name.strip_prefix(TESTS)?.strip_prefix('/')?;
            Some((path.to_owned(), data[name].clone()))
        })
        .collect();
    check_tests(ruleset.as_ref(), &tests, &test_files)?;
    let mut ruleset = ruleset;
    check_files(ruleset.as_ref(), &definitions, &files)?;
    load_tables(ruleset.as_mut(), &mut definitions, &files)?;
    let pkl_version = source(metadata, &declared)?;
    let about = named(Role::About)
        .filter_map(|name| {
            let file = name.strip_prefix(ABOUT)?.strip_prefix('/')?;
            Some((file.to_owned(), data[name].clone()))
        })
        .collect();
    Ok(Archive {
        kind,
        identity,
        format_version: FORMAT_VERSION,
        pkl_version,
        ruleset,
        definitions,
        files,
        about,
        tests,
        test_files,
    })
}

fn test_document(member: &str, bytes: &[u8]) -> Result<PackageTest, McsError> {
    let (test, _) = document::<PackageTest>(member, bytes, conforming_test)?;
    if member != format!("{TESTS}/{}.json", test.id) {
        return Err(refused(member, "it is not named by its test's id"));
    }
    Ok(test)
}

/// Reads the rows of every table file the documents name.
fn load_tables(
    ruleset: Option<&mut RuleSetPackage>,
    definitions: &mut [DefinitionPackage],
    files: &ArchiveFiles,
) -> Result<(), McsError> {
    if let Some(ruleset) = ruleset {
        load_table_files(ruleset, files)
            .map_err(|error| McsError::TableFile(format!("{RULESET_MEMBER}: {error}")))?;
    }
    for package in definitions {
        load_definition_table_files(package, files).map_err(|error| {
            McsError::TableFile(format!(
                "{}: {error}",
                definition_member(&package.package.id)
            ))
        })?;
    }
    Ok(())
}

fn refused(member: &str, detail: &str) -> McsError {
    McsError::Package {
        member: member.to_owned(),
        detail: detail.to_owned(),
    }
}

/// A document, which conforms to the format and is stored in its normal
/// form: its bytes are what its digest is taken of.
fn document<T: serde::de::DeserializeOwned>(
    member: &str,
    bytes: &[u8],
    conforming: fn(&T) -> Result<NormalForm, EngineError>,
) -> Result<(T, NormalForm), McsError> {
    let refuse = |error: EngineError| refused(member, &error.to_string());
    readable(bytes).map_err(refuse)?;
    let document: T = package(member, bytes)?;
    let normal = conforming(&document).map_err(refuse)?;
    if normal.to_bytes() != bytes {
        return Err(refused(member, "it is not stored in its normal form"));
    }
    Ok((document, normal))
}

/// The metadata's constants and the package it states.
fn package_identity(
    metadata: &Map<String, Value>,
) -> Result<(PackageKind, PackageIdentity), McsError> {
    let required = [
        "format",
        "formatVersion",
        "mediaType",
        "package",
        "inventory",
    ];
    let known = |key: &str| required.contains(&key) || key == "source";
    if required.iter().any(|key| !metadata.contains_key(*key))
        || metadata.keys().any(|key| !known(key))
    {
        return Err(metadata_error("metadata has missing or unknown keys"));
    }
    if string(metadata, "format") != Some(FORMAT)
        || string(metadata, "mediaType") != Some(MEDIA_TYPE)
    {
        return Err(metadata_error("invalid metadata constants"));
    }
    let stated = match metadata.get("package") {
        Some(Value::Object(package)) if package.len() == 4 => package,
        _ => return Err(metadata_error("invalid metadata package")),
    };
    let kind = match string(stated, "kind") {
        Some("ruleset") => PackageKind::RuleSet,
        Some("definitions") => PackageKind::Definitions,
        _ => return Err(metadata_error("invalid metadata package")),
    };
    let (Some(id), Some(version), Some(schema_version)) = (
        string(stated, "id"),
        string(stated, "version"),
        string(stated, "schemaVersion"),
    ) else {
        return Err(metadata_error("invalid metadata package"));
    };
    let identity = PackageIdentity {
        id: id.to_owned(),
        version: version.to_owned(),
        schema_version: schema_version.to_owned(),
    };
    Ok((kind, identity))
}

/// The package the metadata states is the rule set, or exactly one of the
/// definition packages.
fn identified(
    kind: PackageKind,
    identity: &PackageIdentity,
    ruleset: Option<&RuleSetPackage>,
    definitions: &[DefinitionPackage],
) -> Result<(), McsError> {
    let is = |package: &axioval_ir::contract::PackageMetadata| {
        package.id == identity.id && package.version == identity.version
    };
    if let Some(ruleset) = ruleset {
        return if is(&ruleset.package) {
            Ok(())
        } else {
            Err(refused(
                RULESET_MEMBER,
                "the rule set's package identity disagrees with metadata",
            ))
        };
    }
    debug_assert_eq!(kind, PackageKind::Definitions);
    let matches = definitions.iter().filter(|d| is(&d.package)).count();
    if matches == 1 {
        return Ok(());
    }
    Err(McsError::DefinitionsIdentity {
        id: identity.id.clone(),
        version: identity.version.clone(),
        matches,
    })
}

/// Orders the definition packages an archive carries as its rule set names
/// them. Every one it carries is named, as it is pinned where it is; every
/// one it does not carry is pinned.
fn in_the_order_used(
    ruleset: &RuleSetPackage,
    carried: &mut Vec<(DefinitionPackage, NormalForm)>,
) -> Result<(), McsError> {
    let mut ordered = Vec::with_capacity(carried.len());
    for used in &ruleset.definition_packages {
        let found = carried
            .iter()
            .position(|(package, _)| package.package.id == used.id());
        match (found, used) {
            (None, UsedDefinitions::Pinned(_)) => {}
            (None, UsedDefinitions::Carried(id)) => return Err(McsError::Unpinned(id.clone())),
            (Some(index), used) => {
                let (package, normal) = carried.swap_remove(index);
                if let Some(pin) = used.pin()
                    && (pin.version != package.package.version || pin.digest != normal.digest())
                {
                    return Err(McsError::CarriedNotAsPinned(pin.id.clone()));
                }
                ordered.push((package, normal));
            }
        }
    }
    if let Some((package, _)) = carried.first() {
        return Err(McsError::Binding(format!(
            "the archive carries definition package {:?}, which the rule set does not declare",
            package.package.id
        )));
    }
    *carried = ordered;
    Ok(())
}

/// Every file a document names is there and is what it says; every file
/// there is named.
fn check_files(
    ruleset: Option<&RuleSetPackage>,
    definitions: &[DefinitionPackage],
    files: &ArchiveFiles,
) -> Result<(), McsError> {
    let mut named = named_files(ruleset, definitions);
    for (member, bytes) in &files.members {
        let path = member
            .strip_prefix(FILES)
            .and_then(|rest| rest.strip_prefix('/'))
            .unwrap_or(member);
        match named.remove(path) {
            None => {
                return Err(McsError::File(format!(
                    "no document of the package names its file {path:?}"
                )));
            }
            Some(Some(media_type)) => {
                images::check(&media_type, bytes).map_err(|detail| McsError::Image {
                    path: path.to_owned(),
                    detail,
                })?;
            }
            Some(None) => {}
        }
    }
    match named.into_keys().next() {
        Some(path) => Err(McsError::File(format!(
            "the package names the file {path:?}, which the archive does not hold"
        ))),
        None => Ok(()),
    }
}

/// The files a package's documents name, by path: an image with its media
/// type, a table file without one.
pub(crate) fn named_files(
    ruleset: Option<&RuleSetPackage>,
    definitions: &[DefinitionPackage],
) -> BTreeMap<String, Option<String>> {
    fn value(value: &ParameterValue, out: &mut BTreeMap<String, Option<String>>) {
        if let ParameterValue::TableFile(file) = value {
            out.entry(file.path.clone()).or_insert(None);
        }
    }
    fn folder(folder_: &RuleFolder, out: &mut BTreeMap<String, Option<String>>) {
        for rule in &folder_.rules {
            for image in &rule.explanatory_images {
                out.insert(image.path.clone(), Some(image.media_type.clone()));
            }
            rule.parameters.values().for_each(|v| value(v, out));
        }
        folder_.folders.iter().for_each(|inner| folder(inner, out));
    }
    let mut out = BTreeMap::new();
    if let Some(ruleset) = ruleset {
        folder(&ruleset.root, &mut out);
        for relation in ruleset.relations.values() {
            if let RelationKey::Pairs { pairs, .. } = &relation.by {
                value(pairs, &mut out);
            }
        }
    }
    for parameter in definitions
        .iter()
        .flat_map(|package| package.definitions.values())
        .flat_map(|definition| definition.parameters.values())
    {
        parameter
            .default_value
            .iter()
            .for_each(|v| value(v, &mut out));
        parameter
            .allowed_values
            .iter()
            .for_each(|v| value(v, &mut out));
    }
    out
}

/// Every rule and model a test names is there, and every model is named.
fn check_tests(
    ruleset: Option<&RuleSetPackage>,
    tests: &[PackageTest],
    files: &Data,
) -> Result<(), McsError> {
    fn ids<'a>(folder: &'a RuleFolder, out: &mut BTreeSet<&'a str>) {
        out.extend(folder.rules.iter().map(|rule| rule.id.as_str()));
        folder.folders.iter().for_each(|inner| ids(inner, out));
    }
    let mut rules = BTreeSet::new();
    if let Some(ruleset) = ruleset {
        ids(&ruleset.root, &mut rules);
    }
    let mut models = BTreeSet::new();
    for test in tests {
        let refuse = |detail: String| McsError::Test {
            test: test.id.clone(),
            detail,
        };
        if ruleset.is_none() {
            return Err(refuse("a definitions package has no rules to test".into()));
        }
        if let Some(unknown) = test
            .expect
            .keys()
            .find(|rule| !rules.contains(rule.as_str()))
        {
            return Err(refuse(format!("the rule set has no rule {unknown:?}")));
        }
        for model in &test.models {
            if !files.contains_key(&model.path) {
                return Err(refuse(format!(
                    "the archive does not hold its model {:?}",
                    model.path
                )));
            }
            models.insert(model.path.as_str());
        }
    }
    match files.keys().find(|path| !models.contains(path.as_str())) {
        Some(path) => Err(McsError::File(format!(
            "no test of the package names its model {path:?}"
        ))),
        None => Ok(()),
    }
}

fn is_document(role: Role) -> bool {
    matches!(role, Role::RuleSet | Role::Definition | Role::Test)
}

/// The Pkl version of the sources an archive carries: stated with where the
/// package lies among them and which module each document came from, exactly
/// when there are any.
fn source(
    metadata: &Map<String, Value>,
    declared: &[(String, Role)],
) -> Result<Option<String>, McsError> {
    let invalid = || metadata_error("invalid metadata source");
    let sources = declared.iter().any(|(_, role)| *role == Role::Source);
    let stated = match (metadata.get("source"), sources) {
        (None, false) => return Ok(None),
        (Some(Value::Object(stated)), true) if stated.len() == 4 => stated,
        _ => return Err(invalid()),
    };
    let (Some("pkl"), Some(version), Some(root), Some(Value::Object(modules))) = (
        string(stated, "language"),
        string(stated, "languageVersion"),
        string(stated, "packageRoot"),
        stated.get("modules"),
    ) else {
        return Err(invalid());
    };
    if version.is_empty() || (root != "source" && !root.starts_with("source/")) {
        return Err(invalid());
    }
    container::safe_name(root)?;
    if role_of(declared, &format!("{root}/axioval.json")) != Some(&Role::Source) {
        return Err(metadata_error(
            "the sources hold no manifest of the package",
        ));
    }
    let mut mapped = BTreeSet::new();
    for (module, member) in modules {
        let member = member.as_str().ok_or_else(invalid)?;
        if role_of(declared, &format!("{root}/{module}")) != Some(&Role::Source)
            || !role_of(declared, member).is_some_and(|role| is_document(*role))
            || !mapped.insert(member)
        {
            return Err(invalid());
        }
    }
    let documents = declared
        .iter()
        .filter(|(_, role)| is_document(*role))
        .count();
    if mapped.len() != documents {
        return Err(metadata_error("the sources state no module of a document"));
    }
    Ok(Some(version.to_owned()))
}
