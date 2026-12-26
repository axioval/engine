//! The tests a rule package carries: small models with the outcome its
//! author expects of each rule, so whoever receives the package can see that
//! their engine decides it as the author's did.
#![allow(missing_docs)]
use super::LocalizedText;
use crate::Discipline;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// One test of a ruleset package.
///
/// The ruleset is checked against `models`, together as one project, and
/// every rule must have exactly the outcome `expect` states. A rule `expect`
/// does not name must find nothing and leave nothing open, so a test also
/// catches a finding that should not be there.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageTest {
    pub schema_version: String,
    pub id: String,
    pub name: LocalizedText,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<LocalizedText>,
    /// The models checked, together as one project.
    pub models: Vec<TestModel>,
    /// The outcome expected of each rule, by its id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub expect: BTreeMap<String, TestExpectation>,
}

/// A model of a [`PackageTest`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TestModel {
    /// Its file, relative to the package's `tests` folder.
    pub path: String,
    /// The discipline it plays, for rules that select by one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discipline: Option<Discipline>,
}

/// What a [`PackageTest`] expects of one rule.
///
/// An object is named by the id it has outside the model file, such as an
/// IFC `GlobalId`. An outcome about a whole model is named by the model's
/// `path`, and one about all of them together by `project`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestExpectation {
    /// Exactly the objects the rule finds something about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<String>,
    /// Exactly the objects it cannot decide.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_evaluated: Vec<String>,
}
