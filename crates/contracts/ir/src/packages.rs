//! The rule packages a run used: a result that names them, by version and
//! content, says exactly what decided it.

use serde::{Deserialize, Serialize};

use crate::{ObjectId, SourceId};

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

/// A package of mappings a run read its models with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckedMapping {
    /// The package's id.
    pub id: String,
    /// The package's version.
    pub version: String,
    /// The version of the package format it states.
    pub schema_version: String,
    /// `sha256:` and the SHA-256 of its normal form.
    pub digest: String,
}

/// What a role found in one source: how the mappings supplied with the models
/// recognised it there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleCount {
    /// The role's id.
    pub role: String,
    /// The source.
    pub source: SourceId,
    /// Whether a mapping states the role for the source. Without one, rules
    /// naming the role are not evaluated there.
    pub stated: bool,
    /// How many objects have it.
    pub objects: usize,
    /// How many objects cannot be told.
    pub undecided: usize,
    /// Why, for the first reasons met.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub why: Vec<String>,
    /// How many objects do not have it only because the source does not
    /// state something: the mapping takes silence as no. Where `objects` is
    /// 0 and this is not, the source may state the role nowhere.
    #[serde(default, skip_serializing_if = "crate::comparison::is_zero")]
    pub silent: usize,
    /// What is not stated, for the first of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_stated: Vec<String>,
    /// The first objects that have it although the source says they are of
    /// another kind than the role: the source's word stands for measured
    /// values, and the mapping is worth a look.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_kind: Vec<ObjectId>,
}

/// The physical objects of one kind in a source that have none of the roles
/// asked about.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WithoutRole {
    /// The source.
    pub source: SourceId,
    /// What the source calls them, such as `IfcBuildingElementProxy`.
    pub kind: String,
    /// How many there are.
    pub objects: usize,
    /// The first of them.
    pub examples: Vec<ObjectId>,
}
