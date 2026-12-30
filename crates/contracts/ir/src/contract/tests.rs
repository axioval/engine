//! The tests a rule package carries: small models with the outcome its
//! author expects of each rule, so whoever receives the package can see that
//! their engine decides it as the author's did.
#![allow(missing_docs)]
use super::{LocalizedText, UsedDefinitions};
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
    /// The ground beside the models, each kind at most once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terrain: Vec<TestTerrain>,
    /// The context zones beside the models: plots, zoning areas, lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<TestZones>,
    /// The scans of what was built, in the models' own coordinates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub point_clouds: Vec<TestPointCloud>,
    /// The mappings the models are read with, in the order they apply. A
    /// ruleset recommends them by this, and never applies them itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mappings: Vec<UsedDefinitions>,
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

/// A terrain surface of a [`PackageTest`], in the models' own coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestTerrain {
    /// Its `LandXML` file, relative to the package's `tests` folder.
    pub path: String,
    /// Which ground it is.
    pub kind: TestTerrainKind,
    /// How far its heights may be off, in metres.
    #[cfg_attr(feature = "schema", schemars(range(min = 0.0)))]
    pub accuracy_metres: f64,
    /// The name of the surface, where the file has several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<String>,
}

/// Which ground a [`TestTerrain`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum TestTerrainKind {
    /// The ground before construction.
    Original,
    /// The ground after construction.
    Finished,
}

/// A file of context zones of a [`PackageTest`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestZones {
    /// The file, relative to the package's `tests` folder.
    pub path: String,
    /// How far its boundaries may be off, in metres, where the file does not
    /// say so itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(range(min = 0.0)))]
    pub accuracy_metres: Option<f64>,
}

/// A scan of a [`PackageTest`], in the models' own coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestPointCloud {
    /// Its LAS, LAZ or E57 file, relative to the package's `tests` folder.
    pub path: String,
    /// How far any point may lie from the surface it was scanned on, in
    /// metres: more than zero.
    #[cfg_attr(feature = "schema", schemars(extend("exclusiveMinimum" = 0)))]
    pub accuracy_metres: f64,
}

impl PackageTest {
    /// The path of every file the test names: its models, terrain, zones and
    /// point clouds.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        let models = self.models.iter().map(|model| model.path.as_str());
        let terrain = self.terrain.iter().map(|terrain| terrain.path.as_str());
        let zones = self.zones.iter().map(|zones| zones.path.as_str());
        let clouds = self.point_clouds.iter().map(|cloud| cloud.path.as_str());
        models.chain(terrain).chain(zones).chain(clouds)
    }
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
