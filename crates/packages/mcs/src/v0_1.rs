//! Container format 0.1.0: an archive of Pkl sources with the normalized
//! JSON they evaluate to. It is read as the MCS release that wrote it read
//! it, and no longer written.

use std::collections::{BTreeMap, BTreeSet};

use axioval_engine::{load_definition_table_files, load_table_files};
use axioval_ir::contract::{DefinitionPackage, RuleSetPackage};
use serde_json::{Map, Value};

use crate::{
    Archive, ArchiveFiles, FIRST_FORMAT_VERSION, FORMAT, MEDIA_TYPE, METADATA, McsError,
    PackageIdentity, PackageKind, RULESET_MEMBER, Role, bind_definitions, container, inventory,
    is_definition_member, is_qualified_id, is_semver, json, metadata_error, package, role_of,
    string,
};

const MANIFEST_VERSION: &str = "0.1.0";
const SCHEMA_VERSION: &str = "0.1.0";

/// Reads an archive of the first container format, whose metadata is
/// `object`.
pub(crate) fn read(
    object: &Map<String, Value>,
    data: &BTreeMap<String, Vec<u8>>,
) -> Result<Archive, McsError> {
    let metadata = Metadata::read(object, &data[METADATA])?;
    let declared = inventory(&metadata.inventory, data, role)?;
    let manifest = source_topology(&metadata, &declared, data)?;
    let identity = PackageIdentity {
        id: manifest.id.clone(),
        version: manifest.version.clone(),
        schema_version: manifest.schema_version.clone(),
    };
    if metadata.package != identity {
        return Err(McsError::IdentityMismatch {
            metadata: Box::new(metadata.package),
            manifest: Box::new(identity),
        });
    }
    normalized_mapping(&metadata, &declared, manifest.kind)?;
    static_checks(&metadata, &manifest, &declared, data)?;
    let files = ArchiveFiles {
        root: metadata.package_root.clone(),
        members: declared
            .iter()
            .filter(|(name, role)| name.starts_with("source/") && *role == Role::Source)
            .map(|(name, _)| (name.clone(), data[name].clone()))
            .collect(),
    };
    let mut definitions = Vec::with_capacity(manifest.definition_entrypoints.len());
    for module in &manifest.definition_entrypoints {
        let member = &metadata.normalized[module];
        let mut package: DefinitionPackage = package(member, &data[member])?;
        if package.schema_version != identity.schema_version {
            return Err(McsError::Package {
                member: member.clone(),
                detail: "definition schema version disagrees with metadata".into(),
            });
        }
        load_definition_table_files(&mut package, &files)
            .map_err(|error| McsError::TableFile(format!("{member}: {error}")))?;
        definitions.push(package);
    }
    bind_definitions(&definitions)?;
    let ruleset = match &manifest.entrypoint {
        None => {
            let matches = definitions
                .iter()
                .filter(|package| {
                    package.package.id == identity.id && package.package.version == identity.version
                })
                .count();
            if matches != 1 {
                return Err(McsError::DefinitionsIdentity {
                    id: identity.id,
                    version: identity.version,
                    matches,
                });
            }
            None
        }
        Some(entrypoint) => Some(normalized_ruleset(
            &metadata,
            entrypoint,
            &identity,
            &definitions,
            data,
            &files,
        )?),
    };
    Ok(Archive {
        kind: manifest.kind,
        identity,
        format_version: FIRST_FORMAT_VERSION,
        pkl_version: Some(metadata.pkl_version),
        ruleset,
        definitions,
        files,
        about: BTreeMap::new(),
        tests: Vec::new(),
        test_files: BTreeMap::new(),
    })
}

/// The role of a member by its path.
fn role(name: &str) -> Option<Role> {
    if name.starts_with("source/") {
        Some(Role::Source)
    } else if name == RULESET_MEMBER {
        Some(Role::RuleSet)
    } else if is_definition_member(name) {
        Some(Role::Definition)
    } else {
        None
    }
}

/// What the MCS verifier checks by evaluating the sources, checked as far
/// as the archive shows it without evaluating them.
fn static_checks(
    metadata: &Metadata,
    manifest: &Manifest,
    declared: &[(String, Role)],
    data: &BTreeMap<String, Vec<u8>>,
) -> Result<(), McsError> {
    let pkl_version = std::str::from_utf8(&data["source/.pkl-version"])
        .map(str::trim)
        .unwrap_or_default();
    if pkl_version != metadata.pkl_version {
        return Err(McsError::Metadata(
            "source .pkl-version disagrees with metadata".into(),
        ));
    }
    let mut modules: BTreeSet<&str> = manifest
        .definition_entrypoints
        .iter()
        .map(String::as_str)
        .collect();
    modules.extend(manifest.entrypoint.as_deref());
    if metadata
        .normalized
        .keys()
        .map(String::as_str)
        .collect::<BTreeSet<_>>()
        != modules
    {
        return Err(McsError::Metadata(
            "normalized mapping disagrees with manifest entrypoints".into(),
        ));
    }
    schema_member(metadata, manifest, declared)
}

/// The normalized rule set of a `ruleset` archive, with its table files.
fn normalized_ruleset(
    metadata: &Metadata,
    entrypoint: &str,
    identity: &PackageIdentity,
    definitions: &[DefinitionPackage],
    data: &BTreeMap<String, Vec<u8>>,
    files: &ArchiveFiles,
) -> Result<RuleSetPackage, McsError> {
    if metadata.normalized[entrypoint] != RULESET_MEMBER {
        return Err(McsError::Metadata(
            "invalid normalized ruleset mapping".into(),
        ));
    }
    let mut ruleset: RuleSetPackage = package(RULESET_MEMBER, &data[RULESET_MEMBER])?;
    if ruleset.package.id != identity.id
        || ruleset.package.version != identity.version
        || ruleset.schema_version != identity.schema_version
    {
        return Err(McsError::Package {
            member: RULESET_MEMBER.into(),
            detail: "the rule set's package identity disagrees with metadata".into(),
        });
    }
    for package in definitions {
        if !ruleset
            .definition_packages
            .iter()
            .any(|used| used.id() == package.package.id)
        {
            return Err(McsError::Binding(format!(
                "the archive carries definition package {:?}, which the rule set does \
                 not declare",
                package.package.id
            )));
        }
    }
    load_table_files(&mut ruleset, files)
        .map_err(|error| McsError::TableFile(format!("{RULESET_MEMBER}: {error}")))?;
    Ok(ruleset)
}

/// The validated metadata member.
struct Metadata {
    package_root: String,
    manifest: String,
    pkl_version: String,
    package: PackageIdentity,
    normalized: BTreeMap<String, String>,
    /// The mapping's keys in the order written, which must be sorted.
    normalized_order: Vec<String>,
    inventory: Vec<Value>,
}

impl Metadata {
    fn read(object: &Map<String, Value>, data: &[u8]) -> Result<Self, McsError> {
        let required = [
            "format",
            "formatVersion",
            "mediaType",
            "sourceRoot",
            "packageRoot",
            "manifest",
            "pklVersion",
            "package",
            "normalized",
            "inventory",
        ];
        if object.len() != required.len() || required.iter().any(|key| !object.contains_key(*key)) {
            return Err(metadata_error("metadata has missing or unknown keys"));
        }
        if string(object, "format") != Some(FORMAT)
            || string(object, "formatVersion") != Some(FIRST_FORMAT_VERSION)
            || string(object, "mediaType") != Some(MEDIA_TYPE)
            || string(object, "sourceRoot") != Some("source")
        {
            return Err(metadata_error("invalid metadata constants"));
        }
        let package_root = match string(object, "packageRoot") {
            Some(root)
                if root != "source" && root.starts_with("source/") && !root.ends_with('/') =>
            {
                root.to_owned()
            }
            _ => return Err(metadata_error("invalid metadata packageRoot")),
        };
        container::safe_name(&package_root)?;
        let manifest = match string(object, "manifest") {
            Some(manifest) if manifest == format!("{package_root}/axioval.json") => {
                manifest.to_owned()
            }
            _ => return Err(metadata_error("invalid metadata manifest")),
        };
        container::safe_name(&manifest)?;
        let pkl_version = match string(object, "pklVersion") {
            Some(version) if is_pkl_version(version) => version.to_owned(),
            _ => return Err(metadata_error("invalid metadata pklVersion")),
        };
        let package = match object.get("package") {
            Some(Value::Object(package))
                if package.len() == 3
                    && package.values().all(Value::is_string)
                    && string(package, "id").is_some_and(is_qualified_id)
                    && string(package, "version").is_some_and(is_semver)
                    && string(package, "schemaVersion").is_some_and(is_semver) =>
            {
                PackageIdentity {
                    id: string(package, "id").unwrap_or_default().to_owned(),
                    version: string(package, "version").unwrap_or_default().to_owned(),
                    schema_version: string(package, "schemaVersion")
                        .unwrap_or_default()
                        .to_owned(),
                }
            }
            _ => return Err(metadata_error("invalid metadata package")),
        };
        let (Some(Value::Object(mapping)), Some(Value::Array(inventory))) =
            (object.get("normalized"), object.get("inventory"))
        else {
            return Err(metadata_error("invalid metadata normalized/inventory"));
        };
        let mut normalized = BTreeMap::new();
        for (module, member) in mapping {
            let Some(member) = member.as_str() else {
                return Err(metadata_error("invalid normalized mapping"));
            };
            normalized.insert(module.clone(), member.to_owned());
        }
        let normalized_order =
            json::key_order(data, "normalized").map_err(|error| metadata_error(&error))?;
        Ok(Self {
            package_root,
            manifest,
            pkl_version,
            package,
            normalized,
            normalized_order,
            inventory: inventory.clone(),
        })
    }
}

/// The validated archived manifest.
struct Manifest {
    kind: PackageKind,
    id: String,
    version: String,
    schema_version: String,
    entrypoint: Option<String>,
    definition_entrypoints: Vec<String>,
    schema: Option<String>,
}

/// The sources every archive carries (the manifest, `.pkl-version`,
/// `PklProject`, a licence at the source root), and the manifest read.
fn source_topology(
    metadata: &Metadata,
    declared: &[(String, Role)],
    data: &BTreeMap<String, Vec<u8>>,
) -> Result<Manifest, McsError> {
    let source = |name: &str| role_of(declared, name) == Some(&Role::Source);
    let licence = declared.iter().any(|(name, role)| {
        *role == Role::Source
            && name
                .strip_prefix("source/")
                .is_some_and(|rest| rest.starts_with("LICENSE") && !rest.contains('/'))
    });
    if !source(&metadata.manifest)
        || !source("source/.pkl-version")
        || !source("source/PklProject")
        || !licence
    {
        return Err(metadata_error("invalid source package topology"));
    }
    manifest(&data[&metadata.manifest])
}

fn manifest_error(detail: &str) -> McsError {
    McsError::Manifest(detail.to_owned())
}

/// The archived manifest, validated as `scripts/validate.py` validates a
/// package's `axioval.json`.
#[allow(clippy::too_many_lines)] // One pass, in the order `validate.py` checks.
fn manifest(data: &[u8]) -> Result<Manifest, McsError> {
    let value = json::strict_value(data).map_err(|error| manifest_error(&error))?;
    let Value::Object(object) = value else {
        return Err(manifest_error("manifest must be an object"));
    };
    // Anything but a definitions package is held to the rule-set contract,
    // so a missing or unknown kind still reports the rule-set fields.
    let definitions_only = string(&object, "kind") == Some("definitions");
    let mut required = vec![
        "manifestVersion",
        "kind",
        "id",
        "version",
        "schemaVersion",
        "definitionEntrypoints",
    ];
    if !definitions_only {
        required.push("entrypoint");
    }
    let mut allowed = required.clone();
    allowed.extend(["$schema", "description", "license"]);
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|key| !object.contains_key(*key))
        .collect();
    let unknown: Vec<&str> = object
        .keys()
        .map(String::as_str)
        .filter(|key| !allowed.contains(key))
        .collect();
    if !missing.is_empty() || !unknown.is_empty() {
        return Err(McsError::Manifest(format!(
            "missing={missing:?}, unknown={unknown:?}"
        )));
    }
    if required
        .iter()
        .filter(|key| **key != "definitionEntrypoints")
        .any(|key| !object[*key].is_string())
    {
        return Err(manifest_error("manifest scalar fields must be strings"));
    }
    let entries: Vec<String> = match &object["definitionEntrypoints"] {
        Value::Array(entries) if !entries.is_empty() && entries.iter().all(Value::is_string) => {
            entries
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        }
        _ => {
            return Err(manifest_error(
                "definitionEntrypoints must be non-empty unique strings",
            ));
        }
    };
    if entries.iter().collect::<BTreeSet<_>>().len() != entries.len() {
        return Err(manifest_error(
            "definitionEntrypoints must be non-empty unique strings",
        ));
    }
    let entrypoint = (!definitions_only).then(|| string(&object, "entrypoint").unwrap_or_default());
    if entrypoint.is_some_and(|entry| !is_pkl_entrypoint(entry))
        || entries.iter().any(|entry| !is_pkl_entrypoint(entry))
    {
        return Err(manifest_error(
            "entrypoints must be safe repository-relative .pkl paths",
        ));
    }
    let kind = match string(&object, "kind") {
        Some("ruleset") => Some(PackageKind::RuleSet),
        Some("definitions") => Some(PackageKind::Definitions),
        _ => None,
    };
    let id = string(&object, "id").unwrap_or_default();
    let version = string(&object, "version").unwrap_or_default();
    let (Some(kind), true) = (
        kind,
        string(&object, "manifestVersion") == Some(MANIFEST_VERSION)
            && string(&object, "schemaVersion") == Some(SCHEMA_VERSION)
            && is_qualified_id(id)
            && is_semver(version),
    ) else {
        return Err(manifest_error(
            "invalid manifest constants, package identity, or version",
        ));
    };
    if object
        .get("$schema")
        .is_some_and(|schema| !schema.is_string())
    {
        return Err(manifest_error("$schema must be a string"));
    }
    for field in ["description", "license"] {
        if object
            .get(field)
            .is_some_and(|value| value.as_str().is_none_or(str::is_empty))
        {
            return Err(McsError::Manifest(format!(
                "{field} must be a non-empty string"
            )));
        }
    }
    Ok(Manifest {
        kind,
        id: id.to_owned(),
        version: version.to_owned(),
        schema_version: SCHEMA_VERSION.to_owned(),
        entrypoint: entrypoint.map(str::to_owned),
        definition_entrypoints: entries,
        schema: string(&object, "$schema").map(str::to_owned),
    })
}

/// The normalized mapping: each declared module of the package root maps to
/// one distinct normalized member, every normalized member is mapped, and a
/// `ruleset` package maps exactly one rule set while a `definitions` package
/// maps none.
fn normalized_mapping(
    metadata: &Metadata,
    declared: &[(String, Role)],
    kind: PackageKind,
) -> Result<(), McsError> {
    let mut mapped = BTreeSet::new();
    let mut rulesets = 0;
    for module in &metadata.normalized_order {
        let member = &metadata.normalized[module];
        // MCS compares the extension case-sensitively.
        #[allow(clippy::case_sensitive_file_extension_comparisons)]
        if !module.ends_with(".pkl") {
            return Err(metadata_error("invalid normalized mapping"));
        }
        container::safe_name(module)?;
        let source_module = format!("{}/{module}", metadata.package_root);
        if role_of(declared, &source_module) != Some(&Role::Source)
            || role_of(declared, member).is_none()
            || !mapped.insert(member.as_str())
        {
            return Err(metadata_error("missing or duplicate normalized mapping"));
        }
        match role_of(declared, member) {
            Some(Role::RuleSet) => {
                if member != RULESET_MEMBER {
                    return Err(metadata_error("invalid normalized ruleset path"));
                }
                rulesets += 1;
            }
            Some(Role::Definition) => {}
            _ => {
                return Err(metadata_error(
                    "normalized mapping points to a non-normalized role",
                ));
            }
        }
    }
    if metadata
        .normalized_order
        .windows(2)
        .any(|pair| pair[0] > pair[1])
    {
        return Err(metadata_error(
            "normalized mapping must be sorted by source module",
        ));
    }
    let normalized: BTreeSet<&str> = declared
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("normalized/"))
        .collect();
    if mapped != normalized {
        return Err(metadata_error("incomplete normalized mapping"));
    }
    match (kind, rulesets) {
        (PackageKind::RuleSet, 1) | (PackageKind::Definitions, 0) => Ok(()),
        (PackageKind::RuleSet, _) => Err(McsError::RuleSetMissing),
        (PackageKind::Definitions, _) => Err(McsError::DefinitionsCarryRuleSet),
    }
}

/// The manifest's `$schema` names a source member relative to the manifest.
fn schema_member(
    metadata: &Metadata,
    manifest: &Manifest,
    declared: &[(String, Role)],
) -> Result<(), McsError> {
    let invalid = || manifest_error("manifest schema must be a relative archive member");
    let reference = manifest.schema.as_deref().ok_or_else(invalid)?;
    if reference.contains(':') || reference.starts_with(['/', '\\']) {
        return Err(invalid());
    }
    // `source/<package root>/` joined with the reference, `..` resolved
    // lexically; it must stay inside `source/`.
    let mut path: Vec<&str> = metadata.package_root.split('/').collect();
    for segment in reference.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                path.pop();
                if path.is_empty() {
                    return Err(invalid());
                }
            }
            segment => path.push(segment),
        }
    }
    let member = path.join("/");
    if path.len() < 2 || role_of(declared, &member) != Some(&Role::Source) {
        return Err(invalid());
    }
    Ok(())
}

/// `[0-9]+\.[0-9]+\.[0-9]+`.
fn is_pkl_version(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// `^(?!/)(?!.*(?:^|/)\.\.(?:/|$)).+\.pkl$`: a relative `.pkl` path with no
/// `..` segment.
fn is_pkl_entrypoint(value: &str) -> bool {
    !value.contains('\n')
        && !value.starts_with('/')
        && !value.split('/').any(|segment| segment == "..")
        && value
            .strip_suffix(".pkl")
            .is_some_and(|stem| !stem.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entrypoints_and_pkl_versions_follow_the_mcs_patterns() {
        assert!(is_pkl_entrypoint("rules/ruleset.pkl"));
        for bad in [
            "/ruleset.pkl",
            "../ruleset.pkl",
            "a/../b.pkl",
            ".pkl",
            "a.json",
        ] {
            assert!(!is_pkl_entrypoint(bad), "{bad}");
        }
        assert!(is_pkl_version("0.32.1"));
        assert!(!is_pkl_version("0.32"));
    }
}
