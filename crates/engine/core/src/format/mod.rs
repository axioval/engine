//! The package format, as the Model Checking Specification (MCS) states it.
//!
//! MCS owns the format of rule packages. Its contract is one JSON Schema of
//! the normalized documents, with registries of the checks and measured
//! values they may name. The engine embeds that contract without its texts
//! (`contract.json`, written by `scripts/mcs_contract.py pin` from the MCS
//! revision `fixtures/mcs` holds), so what it limits is enforced from the
//! contract itself and never stated here a second time.
//!
//! [`NormalForm`] walks a document along the contract once. It says whether
//! the document conforms, which format version it needs, and what the
//! document is without the members that say nothing: those that are null or
//! equal their default. Two documents that mean the same have one normal
//! form, so its digest is what a ruleset pins a definition package by.

mod canonical;
mod walk;

use std::fmt;
use std::str::FromStr;

use axioval_ir::contract::{DefinitionPackage, PackageTest, RuleSetPackage};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::{EngineError, provenance};

/// What messages call a ruleset, a definition package and a package's test.
pub(crate) const RULESET: &str = "ruleset package";
pub(crate) const DEFINITIONS: &str = "definition package";
const TEST: &str = "package test";

/// Refuses the JSON text of a package of a later format than this engine
/// reads, before anything else in it is looked at: whatever that format
/// added would otherwise be answered with a parser's message, not with the
/// version it needs. A text stating no version says what is wrong with it
/// when it is read.
///
/// # Errors
///
/// [`EngineError::UnsupportedSchemaVersion`].
pub fn readable(json: &[u8]) -> Result<(), EngineError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Stated {
        schema_version: String,
        #[serde(default)]
        package: Named,
        root: Option<serde::de::IgnoredAny>,
    }
    #[derive(Default, Deserialize)]
    struct Named {
        #[serde(default)]
        id: String,
    }
    match serde_json::from_slice::<Stated>(json) {
        Ok(stated) => {
            let kind = if stated.root.is_some() {
                RULESET
            } else {
                DEFINITIONS
            };
            stated_version(kind, &stated.package.id, &stated.schema_version)
        }
        Err(_) => Ok(()),
    }
}

/// `ruleset` in its normal form, once it conforms to the format: it states a
/// version this engine reads and that has all it uses, it has the format's
/// structure, and what it says about itself (requirements, citations,
/// images) names things it has.
///
/// Whether it means something, for what its rules read and check, is decided
/// when it is compiled.
///
/// # Errors
///
/// [`EngineError::UnsupportedSchemaVersion`],
/// [`EngineError::UnderstatedSchemaVersion`] or
/// [`EngineError::InvalidPackage`].
pub fn conforming_ruleset(ruleset: &RuleSetPackage) -> Result<NormalForm, EngineError> {
    let id = &ruleset.package.id;
    stated_version(RULESET, id, &ruleset.schema_version)?;
    let normal = NormalForm::of_ruleset(ruleset).map_err(|error| error.in_package(RULESET, id))?;
    enough_stated(RULESET, id, &ruleset.schema_version, &normal)?;
    provenance::check_ruleset(ruleset).map_err(|error| error.in_package(RULESET, id))?;
    Ok(normal)
}

/// As [`conforming_ruleset`], for a definition package.
///
/// # Errors
///
/// As [`conforming_ruleset`].
pub fn conforming_definitions(definitions: &DefinitionPackage) -> Result<NormalForm, EngineError> {
    let id = &definitions.package.id;
    stated_version(DEFINITIONS, id, &definitions.schema_version)?;
    let normal = NormalForm::of_definitions(definitions)
        .map_err(|error| error.in_package(DEFINITIONS, id))?;
    enough_stated(DEFINITIONS, id, &definitions.schema_version, &normal)?;
    provenance::check_definitions(definitions)
        .map_err(|error| error.in_package(DEFINITIONS, id))?;
    Ok(normal)
}

/// As [`conforming_ruleset`], for a test a package carries.
///
/// # Errors
///
/// As [`conforming_ruleset`].
pub fn conforming_test(test: &PackageTest) -> Result<NormalForm, EngineError> {
    let id = &test.id;
    stated_version(TEST, id, &test.schema_version)?;
    let normal = NormalForm::of(test, "PackageTest").map_err(|error| error.in_package(TEST, id))?;
    enough_stated(TEST, id, &test.schema_version, &normal)?;
    Ok(normal)
}

/// Refuses a package of a later format than this engine reads.
pub(crate) fn stated_version(
    package_kind: &'static str,
    package_id: &str,
    stated: &str,
) -> Result<(), EngineError> {
    let known = stated
        .parse::<FormatVersion>()
        .is_ok_and(|version| (FormatVersion::FIRST..=FormatVersion::SUPPORTED).contains(&version));
    if known {
        return Ok(());
    }
    Err(EngineError::UnsupportedSchemaVersion {
        package_kind,
        package_id: package_id.into(),
        version: stated.into(),
        supported: FormatVersion::SUPPORTED,
    })
}

/// Refuses a package that states a lower format version than it needs: an
/// engine of that version could not read it.
fn enough_stated(
    package_kind: &'static str,
    package_id: &str,
    stated: &str,
    normal: &NormalForm,
) -> Result<(), EngineError> {
    match normal.needed_by() {
        Some(part)
            if stated
                .parse::<FormatVersion>()
                .is_ok_and(|v| v < normal.needs()) =>
        {
            Err(EngineError::UnderstatedSchemaVersion {
                package_kind,
                package_id: package_id.into(),
                version: stated.into(),
                part: part.into(),
                needs: normal.needs(),
            })
        }
        _ => Ok(()),
    }
}

/// A version of the package format, such as `0.2.0`.
///
/// Each version only adds to the one before, so an engine reads every
/// version up to the one it supports, and a document states the lowest one
/// that has all it uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FormatVersion {
    major: u32,
    minor: u32,
    patch: u32,
}

impl FormatVersion {
    /// The first version: what every engine up to 0.11 reads.
    pub const FIRST: Self = Self::new(0, 1, 0);
    /// The newest version this engine reads.
    pub const SUPPORTED: Self = Self::new(0, 2, 0);

    const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }
}

impl fmt::Display for FormatVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// A text that is no format version.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("{}", message!("`{value}` is no format version, such as `0.2.0`", value = _0))]
pub struct NoFormatVersion(String);

impl FromStr for FormatVersion {
    type Err = NoFormatVersion;
    fn from_str(text: &str) -> Result<Self, NoFormatVersion> {
        let number = |part: &str| -> Option<u32> {
            let plain = !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && (part.len() == 1 || !part.starts_with('0'));
            plain.then(|| part.parse().ok()).flatten()
        };
        let mut parts = text.split('.').map(number);
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(Some(major)), Some(Some(minor)), Some(Some(patch)), None) => {
                Ok(Self::new(major, minor, patch))
            }
            _ => Err(NoFormatVersion(text.to_owned())),
        }
    }
}

impl<'de> serde::Deserialize<'de> for FormatVersion {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
        text.parse().map_err(serde::de::Error::custom)
    }
}

/// Where a document does not conform to the format, and why.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("{}", message!("`{path}`: {detail}", path, detail))]
pub struct FormatError {
    /// The member, such as `root.rules[doors].citations[0].sourceId`.
    pub path: String,
    /// What is wrong with it.
    pub detail: String,
}

/// A document of a package in its normal form.
#[derive(Clone, Debug, PartialEq)]
pub struct NormalForm {
    document: Value,
    needs: FormatVersion,
    needed_by: Option<String>,
}

impl NormalForm {
    /// The normal form of a ruleset.
    ///
    /// # Errors
    ///
    /// [`FormatError`] for the first member that does not conform.
    pub fn of_ruleset(ruleset: &RuleSetPackage) -> Result<Self, FormatError> {
        Self::of(ruleset, "RuleSetPackage")
    }

    /// The normal form of a definition package.
    ///
    /// # Errors
    ///
    /// [`FormatError`] for the first member that does not conform.
    pub fn of_definitions(definitions: &DefinitionPackage) -> Result<Self, FormatError> {
        Self::of(definitions, "DefinitionPackage")
    }

    fn of(document: &impl Serialize, kind: &str) -> Result<Self, FormatError> {
        let document = serde_json::to_value(document).map_err(|error| FormatError {
            path: String::new(),
            detail: error.to_string(),
        })?;
        walk::normalize(document, kind)
    }

    /// The document.
    #[must_use]
    pub fn document(&self) -> &Value {
        &self.document
    }

    /// The document itself.
    #[must_use]
    pub fn into_document(self) -> Value {
        self.document
    }

    /// The lowest format version that has all the document uses.
    #[must_use]
    pub fn needs(&self) -> FormatVersion {
        self.needs
    }

    /// The part of the document that needs that version, for one above the
    /// first.
    #[must_use]
    pub fn needed_by(&self) -> Option<&str> {
        self.needed_by.as_deref()
    }

    /// The document as RFC 8785 (JSON Canonicalization Scheme) writes it:
    /// the bytes its digest is taken of, and an archive holds.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        canonical::text(&self.document).into_bytes()
    }

    /// What a ruleset pins the document by: `sha256:` and the SHA-256 of
    /// [`Self::to_bytes`].
    #[must_use]
    pub fn digest(&self) -> String {
        let hash = Sha256::digest(self.to_bytes());
        hash.iter().fold("sha256:".to_owned(), |text, byte| {
            format!("{text}{byte:02x}")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_strictly_and_ordered() {
        let version = |text: &str| text.parse::<FormatVersion>();
        assert_eq!(version("0.2.0"), Ok(FormatVersion::SUPPORTED));
        assert!(version("0.10.0").unwrap() > version("0.9.9").unwrap());
        assert_eq!(FormatVersion::FIRST.to_string(), "0.1.0");
        for text in [
            "",
            "0.2",
            "0.2.0.1",
            "0.02.0",
            "v0.2.0",
            "0.2.x",
            "0.2.0-rc1",
            " 0.2.0",
        ] {
            assert!(version(text).is_err(), "{text:?} was read");
        }
    }

    #[test]
    fn a_later_format_is_told_before_the_package_is_read() {
        let later = br#"{"schemaVersion": "0.9.0", "package": {"id": "t:rules"},
            "root": {"rules": [{"anything": "new"}]}, "something": []}"#;
        assert_eq!(
            readable(later).unwrap_err().to_string(),
            "ruleset package `t:rules` needs MCS 0.9.0; this engine reads up to 0.2.0"
        );
        for text in [
            r#"{"schemaVersion": "0.2.0", "package": {"id": "t:rules"}}"#,
            r#"{"package": {}}"#,
            "no JSON",
        ] {
            assert_eq!(readable(text.as_bytes()), Ok(()), "{text}");
        }
    }

    #[test]
    fn the_embedded_contract_is_the_supported_version() {
        assert_eq!(walk::contract_version(), FormatVersion::SUPPORTED);
    }
}
