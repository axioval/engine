//! The rule packages a run used: a result that names them, by version and
//! content, says exactly what decided it.

use serde::{Deserialize, Serialize};

/// A ruleset a run checked, with the definition packages it used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckedRuleSet {
    /// The package's id.
    pub id: String,
    /// The package's version.
    pub version: String,
    /// The version of the package format it states.
    pub schema_version: String,
    /// `sha256:` and the SHA-256 of its normal form: the same for every copy
    /// that says the same, however it was written.
    pub digest: String,
    /// The definition packages it uses, in the order it names them.
    pub definitions: Vec<CheckedDefinitions>,
}

/// A definition package a run used for a [`CheckedRuleSet`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckedDefinitions {
    /// The package's id.
    pub id: String,
    /// The package's version.
    pub version: String,
    /// The version of the package format it states.
    pub schema_version: String,
    /// As a ruleset's.
    pub digest: String,
    /// Whether the ruleset pins this version and content, or only names the
    /// package and took the one it was given.
    pub pinned: bool,
}
