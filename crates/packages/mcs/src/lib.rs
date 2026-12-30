//! Axioval MCS package archives (`.mcs`), read fail closed.
//!
//! An MCS archive is the transport of an [Axioval MCS] package: a
//! deterministic ZIP container holding the reviewed Pkl sources under
//! `source/`, the normalized JSON the engine binds under `normalized/`, and
//! `META-INF/mcs.json`, which inventories every member by size and SHA-256.
//! [`read`] checks the container exactly as the MCS reader
//! (`scripts/mcs_archive.py`) does and returns the normalized packages as
//! the IR's [`RuleSetPackage`] and [`DefinitionPackage`], with the table
//! files their parameters name loaded from the archive.
//!
//! The Pkl sources are never evaluated: the engine binds the normalized
//! JSON, as it binds a package written as JSON, and runs no package code.
//!
//! # Two kinds
//!
//! The archived manifest (`axioval.json`) states the kind:
//!
//! - **`ruleset`**: one normalized rule set (`normalized/ruleset.json`) and
//!   the definition documents it carries (`normalized/definitions/*.json`).
//! - **`definitions`**: a library of definitions, such as rule templates,
//!   with no rule set. Its manifest's identity is the package identity of
//!   exactly one of its definition documents.
//!
//! A rule set names the definition packages it binds by ID
//! (`definitionPackages`). [`resolve_definitions`] joins the ones a host
//! supplies (definitions archives, or JSON) with the ones rule-set archives
//! carry; the compiler refuses an ID neither gives.
//!
//! # Fail closed
//!
//! Refused, each as its own [`McsError`]: a non-canonical container
//! (preamble, gap, trailing data, extra fields, comments, a timestamp or
//! attributes other than the fixed ones), an unsafe member name (absolute,
//! `..`, backslash, control character, not NFC), a duplicate or case-folded
//! duplicate member, a member over 10 MB, compressed more than 100 to 1, a
//! total over 64 MiB, an inventory that disagrees with the members, metadata
//! whose package identity differs from the archived manifest's, a
//! definitions archive carrying a rule set, and a rule-set archive without
//! one.
//!
//! [Axioval MCS]: https://github.com/axioval/mcs

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use axioval_engine::{FormatVersion, PackageFiles};
use axioval_ir::contract::{DefinitionPackage, PackageTest, RuleSetPackage};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use thiserror::Error;

mod container;
mod images;
mod json;
mod profile;
mod v0_1;
mod v0_2;
mod write;

pub use profile::McsProfile;
pub use write::Package;

/// The media type, stored uncompressed as the first member, `mimetype`.
pub const MEDIA_TYPE: &str = "application/vnd.axioval.mcs+zip";
/// The metadata's `format`.
pub const FORMAT: &str = "axioval.mcs";
/// The container format version this crate writes, and the newest it reads.
pub const FORMAT_VERSION: &str = "0.2.0";
/// The first container format version, still read.
pub const FIRST_FORMAT_VERSION: &str = "0.1.0";
/// The metadata member, second in the archive.
pub const METADATA: &str = "META-INF/mcs.json";
/// The normalized rule set of a `ruleset` package.
pub const RULESET_MEMBER: &str = "normalized/ruleset.json";
/// The most members an archive holds.
pub const MAX_ENTRIES: usize = 512;
/// The largest member, compressed or not, in bytes.
pub const MAX_FILE: usize = 10_000_000;
/// The largest total of the members' sizes, in bytes.
pub const MAX_TOTAL: usize = 64 * 1024 * 1024;
/// The largest archive, and total of compressed sizes, in bytes.
pub const MAX_COMPRESSED: usize = 64 * 1024 * 1024;
/// The highest ratio of a member's size to its compressed size.
pub const MAX_RATIO: u32 = 100;
/// The largest metadata member, in bytes.
pub const MAX_METADATA: usize = 256 * 1024;
/// The longest member name, in characters.
pub const NAME_MAX: usize = 240;

/// What a package is, as its archived manifest states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PackageKind {
    /// A rule set with the definition documents it carries.
    RuleSet,
    /// A library of definitions without a rule set.
    Definitions,
}

impl fmt::Display for PackageKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::RuleSet => "ruleset",
            Self::Definitions => "definitions",
        })
    }
}

/// A package's identity, as the metadata and the manifest state it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageIdentity {
    /// The qualified package ID.
    pub id: String,
    /// The package's semantic version.
    pub version: String,
    /// The MCS schema version the package is written in.
    pub schema_version: String,
}

impl fmt::Display for PackageIdentity {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}@{} (schema {})",
            self.id, self.version, self.schema_version
        )
    }
}

/// Why an archive, or the packages read from several, were refused.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum McsError {
    /// The file could not be read.
    #[error("{0}")]
    Read(String),
    /// The ZIP container is not the canonical MCS layout.
    #[error("not a canonical MCS container: {0}")]
    Container(String),
    /// A size, ratio or total limit is exceeded.
    #[error("archive limit exceeded: {0}")]
    Limit(String),
    /// A member name could escape the archive or is not canonical.
    #[error("unsafe member name {0:?}")]
    UnsafeName(String),
    /// Two members share a name, or names equal once case folded.
    #[error("duplicate or casefold-colliding member {0:?}")]
    DuplicateMember(String),
    /// The metadata, its inventory or its normalized mapping is invalid.
    #[error("invalid metadata: {0}")]
    Metadata(String),
    /// The archived manifest is invalid.
    #[error("invalid archived manifest: {0}")]
    Manifest(String),
    /// The metadata's package identity differs from the archived manifest's.
    #[error(
        "metadata package identity {metadata} disagrees with the archived manifest's {manifest}"
    )]
    IdentityMismatch {
        /// The identity `META-INF/mcs.json` states.
        metadata: Box<PackageIdentity>,
        /// The identity the archived `axioval.json` states.
        manifest: Box<PackageIdentity>,
    },
    /// A `definitions` archive carries a normalized rule set.
    #[error("a definitions package must not carry a normalized rule set")]
    DefinitionsCarryRuleSet,
    /// A `ruleset` archive carries no normalized rule set.
    #[error("a ruleset package must carry exactly one normalized rule set")]
    RuleSetMissing,
    /// A `definitions` manifest's identity is the package identity of no
    /// definition document, or of several.
    #[error(
        "manifest identity {id}@{version} is not the package identity of one definition \
         document ({matches} match)"
    )]
    DefinitionsIdentity {
        /// The manifest's package ID.
        id: String,
        /// The manifest's package version.
        version: String,
        /// How many definition documents have that identity.
        matches: usize,
    },
    /// A normalized package disagrees with the archive, or does not read as
    /// the package contract.
    #[error("{member}: {detail}")]
    Package {
        /// The normalized member.
        member: String,
        /// What is wrong with it.
        detail: String,
    },
    /// The definition documents do not bind together.
    #[error("definition documents do not bind: {0}")]
    Binding(String),
    /// A table file a parameter names was refused.
    #[error("{0}")]
    TableFile(String),
    /// The archive is of the other kind than the one asked for.
    #[error("a {found} archive was given where a {expected} archive is expected")]
    WrongKind {
        /// The kind asked for.
        expected: PackageKind,
        /// The kind the archive's manifest states.
        found: PackageKind,
    },
    /// The archive is of a later container format than this reader reads.
    #[error(
        "the archive has the container format {version}; this engine reads up to {FORMAT_VERSION}"
    )]
    LaterFormat {
        /// The version the archive states.
        version: String,
    },
    /// The rule set relies on a definition package the archive neither
    /// carries nor pins, so what it checks would depend on where it runs.
    #[error(
        "the rule set uses the definition package {0:?}, which the archive neither carries nor \
         pins by version and digest"
    )]
    Unpinned(String),
    /// The archive carries another definition package than its rule set
    /// pins.
    #[error("the archive carries another definition package {0:?} than its rule set pins")]
    CarriedNotAsPinned(String),
    /// An image or table file is missing, or one is there no document
    /// names.
    #[error("{0}")]
    File(String),
    /// An image is not what it is declared to be, or could do more than
    /// show something.
    #[error("image {path:?}: {detail}")]
    Image {
        /// Its path in the package.
        path: String,
        /// What is wrong with it.
        detail: String,
    },
    /// A test names a rule or a model the package does not have.
    #[error("test {test:?}: {detail}")]
    Test {
        /// The test's id.
        test: String,
        /// What is wrong with it.
        detail: String,
    },
}

/// The files a package's documents name, by their path in the package.
#[derive(Clone, Debug)]
pub struct ArchiveFiles {
    /// Where the archive keeps them, without a trailing `/`.
    root: String,
    /// The members that may be named, by archive path.
    members: BTreeMap<String, Vec<u8>>,
}

impl PackageFiles for ArchiveFiles {
    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.members
            .get(&format!("{}/{path}", self.root))
            .cloned()
            .ok_or_else(|| "the file is not in the archive".to_owned())
    }
}

/// A read archive: its kind, identity and normalized packages.
#[derive(Clone, Debug)]
pub struct Archive {
    kind: PackageKind,
    identity: PackageIdentity,
    format_version: &'static str,
    pkl_version: Option<String>,
    ruleset: Option<RuleSetPackage>,
    definitions: Vec<DefinitionPackage>,
    files: ArchiveFiles,
    about: BTreeMap<String, Vec<u8>>,
    tests: Vec<PackageTest>,
    test_files: BTreeMap<String, Vec<u8>>,
}

impl Archive {
    /// The kind the archived manifest states.
    pub fn kind(&self) -> PackageKind {
        self.kind
    }

    /// The package identity, equal in the metadata and the manifest.
    pub fn identity(&self) -> &PackageIdentity {
        &self.identity
    }

    /// The container format version it is written in.
    pub fn format_version(&self) -> &'static str {
        self.format_version
    }

    /// The Pkl version its sources were evaluated with, if it carries any.
    pub fn pkl_version(&self) -> Option<&str> {
        self.pkl_version.as_deref()
    }

    /// Its readme, licence and notice files, by name. An archive of the
    /// first container format keeps them among its sources.
    pub fn about(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.about
    }

    /// The tests it carries, by id.
    pub fn tests(&self) -> &[PackageTest] {
        &self.tests
    }

    /// The files of its tests (models, terrain, zones), by the path a test
    /// names each by.
    pub fn test_files(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.test_files
    }

    /// The rule set of a `ruleset` archive.
    pub fn ruleset(&self) -> Option<&RuleSetPackage> {
        self.ruleset.as_ref()
    }

    /// The definition documents, in the order the rule set uses them; in an
    /// archive of the first container format, in the manifest's.
    pub fn definitions(&self) -> &[DefinitionPackage] {
        &self.definitions
    }

    /// The files its documents name.
    pub fn files(&self) -> &ArchiveFiles {
        &self.files
    }

    /// The rule set and the definition documents it carries.
    ///
    /// # Errors
    ///
    /// [`McsError::WrongKind`] for a `definitions` archive.
    pub fn into_ruleset(self) -> Result<(RuleSetPackage, Vec<DefinitionPackage>), McsError> {
        match self.ruleset {
            Some(ruleset) => Ok((ruleset, self.definitions)),
            None => Err(McsError::WrongKind {
                expected: PackageKind::RuleSet,
                found: self.kind,
            }),
        }
    }

    /// The definition documents of a `definitions` archive.
    ///
    /// # Errors
    ///
    /// [`McsError::WrongKind`] for a `ruleset` archive: its definitions are
    /// taken with its rule set ([`Archive::into_ruleset`]).
    pub fn into_definitions(self) -> Result<Vec<DefinitionPackage>, McsError> {
        match self.kind {
            PackageKind::Definitions => Ok(self.definitions),
            PackageKind::RuleSet => Err(McsError::WrongKind {
                expected: PackageKind::Definitions,
                found: self.kind,
            }),
        }
    }
}

/// Whether `bytes` open as an MCS archive does: a ZIP local header naming
/// `mimetype`, stored with the MCS media type.
pub fn is_archive(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK\x03\x04")
        && bytes.get(26..30) == Some(&[8, 0, 0, 0])
        && bytes.get(30..38) == Some(b"mimetype".as_slice())
        && bytes.get(38..38 + MEDIA_TYPE.len()) == Some(MEDIA_TYPE.as_bytes())
}

/// Reads the archive file at `path`.
///
/// # Errors
///
/// [`McsError::Read`] when the path is a symbolic link, not a regular file
/// or unreadable, [`McsError::Limit`] when it is larger than
/// [`MAX_COMPRESSED`], and every error of [`read`].
pub fn read_file(path: &Path) -> Result<Archive, McsError> {
    let shown = path.display();
    let metadata = std::fs::symlink_metadata(path)
        .map_err(|error| McsError::Read(format!("{shown}: {error}")))?;
    if !metadata.file_type().is_file() {
        return Err(McsError::Read(format!(
            "{shown}: an archive must be a regular file, not a link or directory"
        )));
    }
    if metadata.len() > MAX_COMPRESSED as u64 {
        return Err(McsError::Limit(format!(
            "the archive is larger than {MAX_COMPRESSED} bytes"
        )));
    }
    let bytes = std::fs::read(path).map_err(|error| McsError::Read(format!("{shown}: {error}")))?;
    read(&bytes)
}

/// Reads an archive, of container format 0.1.0 or 0.2.0.
///
/// # Errors
///
/// The first refusal, as listed in the [crate documentation](crate).
pub fn read(bytes: &[u8]) -> Result<Archive, McsError> {
    let members = container::members(bytes)?;
    let mut data: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for member in members {
        data.insert(member.name, member.data);
    }
    if data.get("mimetype").map(Vec::as_slice) != Some(MEDIA_TYPE.as_bytes()) {
        return Err(McsError::Container("invalid mimetype payload".into()));
    }
    let value = json::strict_value(&data[METADATA]).map_err(|error| metadata_error(&error))?;
    let Value::Object(metadata) = value else {
        return Err(metadata_error("metadata must be an object"));
    };
    // The version first: a later one may have changed everything else.
    match string(&metadata, "formatVersion") {
        Some(FIRST_FORMAT_VERSION) => v0_1::read(&metadata, &data),
        Some(FORMAT_VERSION) => v0_2::read(&metadata, &data),
        Some(version) if version.parse::<FormatVersion>().is_ok() => Err(McsError::LaterFormat {
            version: version.to_owned(),
        }),
        _ => Err(metadata_error("invalid metadata constants")),
    }
}

/// The definition packages rule sets are compiled against: every package
/// `supplied` (definitions archives, or JSON), then every one a rule-set
/// archive `carried`. Copies that say the same are kept once.
///
/// Packages of one id that differ are all kept: the compiler takes the one a
/// rule set pins, and refuses an id it does not pin and several packages
/// have.
#[must_use]
pub fn resolve_definitions(
    supplied: Vec<DefinitionPackage>,
    carried: impl IntoIterator<Item = DefinitionPackage>,
) -> Vec<DefinitionPackage> {
    let mut packages = supplied;
    for package in carried {
        if !packages.contains(&package) {
            packages.push(package);
        }
    }
    packages
}

fn package<T: serde::de::DeserializeOwned>(member: &str, data: &[u8]) -> Result<T, McsError> {
    json::strict(data).map_err(|detail| McsError::Package {
        member: member.to_owned(),
        detail,
    })
}

/// The definition documents bind as one component space: package IDs,
/// rule-definition IDs and concept IDs are unique across them, and no ID
/// names components of two kinds.
fn bind_definitions(definitions: &[DefinitionPackage]) -> Result<(), McsError> {
    let mut packages = BTreeSet::new();
    let mut kinds: BTreeMap<&str, &str> = BTreeMap::new();
    for package in definitions {
        if !packages.insert(package.package.id.as_str()) {
            return Err(McsError::Binding(format!(
                "duplicate definition package {:?}",
                package.package.id
            )));
        }
    }
    for (kind, ids) in [
        (
            "rule definition",
            definitions
                .iter()
                .flat_map(|package| package.definitions.keys())
                .collect::<Vec<_>>(),
        ),
        (
            "object type",
            definitions
                .iter()
                .flat_map(|package| package.object_types.keys())
                .collect(),
        ),
        (
            "property",
            definitions
                .iter()
                .flat_map(|package| package.properties.keys())
                .collect(),
        ),
        (
            "property set",
            definitions
                .iter()
                .flat_map(|package| package.property_sets.keys())
                .collect(),
        ),
        (
            "measurement",
            definitions
                .iter()
                .flat_map(|package| package.measurements.keys())
                .collect(),
        ),
    ] {
        for id in ids {
            if let Some(known) = kinds.insert(id, kind) {
                return Err(McsError::Binding(if known == kind {
                    format!("duplicate {kind} {id:?}")
                } else {
                    format!("component id {id:?} is both {known} and {kind}")
                }));
            }
        }
    }
    Ok(())
}

/// A member's role in the inventory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    /// An author's source.
    Source,
    RuleSet,
    Definition,
    /// An image or table file a document names.
    File,
    /// A readme, licence or notice.
    About,
    /// A test document.
    Test,
    /// A model, terrain or zone file of a test.
    TestFile,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::RuleSet => "ruleset",
            Self::Definition => "definition",
            Self::File => "file",
            Self::About => "about",
            Self::Test => "test",
            Self::TestFile => "testFile",
        }
    }
}

fn metadata_error(detail: &str) -> McsError {
    McsError::Metadata(detail.to_owned())
}

fn string<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str)
}

/// The inventory, checked entry by entry against the members: every
/// member but `mimetype` and the metadata is declared once, with its
/// role (the one `role` gives its path), size and SHA-256, in path order.
fn inventory(
    entries: &[Value],
    data: &BTreeMap<String, Vec<u8>>,
    role: fn(&str) -> Option<Role>,
) -> Result<Vec<(String, Role)>, McsError> {
    let mut declared: Vec<(String, Role)> = Vec::with_capacity(entries.len());
    let mut names = BTreeSet::new();
    for entry in entries {
        let Value::Object(entry) = entry else {
            return Err(metadata_error("invalid inventory entry"));
        };
        if entry.len() != 4
            || ["path", "role", "size", "sha256"]
                .iter()
                .any(|key| !entry.contains_key(*key))
        {
            return Err(metadata_error("invalid inventory entry"));
        }
        let (Some(name), Some(stated), Some(size), Some(sha256)) = (
            string(entry, "path"),
            string(entry, "role"),
            entry.get("size").and_then(Value::as_u64),
            string(entry, "sha256"),
        ) else {
            return Err(metadata_error("invalid inventory types"));
        };
        if size > MAX_FILE as u64 || !is_sha256(sha256) {
            return Err(metadata_error("invalid inventory types"));
        }
        container::safe_name(name)?;
        let Some(role) = role(name).filter(|role| role.name() == stated) else {
            return Err(metadata_error("invalid inventory member topology or role"));
        };
        if !names.insert(name.to_owned())
            || !data.contains_key(name)
            || name == "mimetype"
            || name == METADATA
        {
            return Err(metadata_error(
                "missing, duplicate, or reserved inventory member",
            ));
        }
        let bytes = &data[name];
        if bytes.len() as u64 != size || hex(&Sha256::digest(bytes)) != sha256 {
            return Err(metadata_error("inventory size/hash mismatch"));
        }
        declared.push((name.to_owned(), role));
    }
    if declared.windows(2).any(|pair| pair[0].0 > pair[1].0) {
        return Err(metadata_error("inventory must be sorted by path"));
    }
    if data.len() != declared.len() + 2 {
        return Err(metadata_error(
            "archive contains undeclared or missing payload",
        ));
    }
    Ok(declared)
}

fn role_of<'a>(declared: &'a [(String, Role)], name: &str) -> Option<&'a Role> {
    declared
        .binary_search_by(|(known, _)| known.as_str().cmp(name))
        .ok()
        .map(|index| &declared[index].1)
}

fn is_definition_member(name: &str) -> bool {
    name.strip_prefix("normalized/definitions/")
        .and_then(|rest| rest.strip_suffix(".json"))
        .is_some_and(|stem| {
            stem.len() == 16
                && stem
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// `^[a-z][a-z0-9+.-]*:.+$`.
fn is_qualified_id(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once(':') else {
        return false;
    };
    let mut scheme = scheme.bytes();
    scheme.next().is_some_and(|b| b.is_ascii_lowercase())
        && scheme.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+.-".contains(&b))
        && !rest.is_empty()
        && !rest.contains('\n')
}

/// The semantic version `SEMVER` of the MCS scripts: three numbers without
/// leading zeros, an optional pre-release and build of `[0-9A-Za-z.-]`.
fn is_semver(value: &str) -> bool {
    let identifiers = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
    };
    let (rest, build) = match value.split_once('+') {
        Some((rest, build)) => (rest, Some(build)),
        None => (value, None),
    };
    let (core, pre) = match rest.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (rest, None),
    };
    let numbers: Vec<&str> = core.split('.').collect();
    numbers.len() == 3
        && numbers.iter().all(|number| {
            !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit())
                && (*number == "0" || !number.starts_with('0'))
        })
        && pre.is_none_or(identifiers)
        && build.is_none_or(identifiers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_ids_follow_the_mcs_patterns() {
        for good in ["0.1.0", "1.2.3-rc.1", "1.2.3+build.5", "10.0.0-a-b+c"] {
            assert!(is_semver(good), "{good}");
        }
        for bad in ["01.0.0", "1.0", "1.0.0-", "1.0.0+", "1.0.0-a_b", "v1.0.0"] {
            assert!(!is_semver(bad), "{bad}");
        }
        assert!(is_qualified_id("axioval:example.ruleset"));
        for bad in [
            "Axioval:x",
            "axioval:",
            "ax_ioval:x",
            "axioval",
            "axioval:a\nb",
        ] {
            assert!(!is_qualified_id(bad), "{bad:?}");
        }
    }
}
