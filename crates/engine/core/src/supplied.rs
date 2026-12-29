//! Measurements the user supplies (#627, ADR 0009).
//!
//! A definition package declares a measurement the engine lacks
//! ([`MeasurementDefinition`]): what it is, its dimension, the objects it is
//! defined for and the arguments it is computed with. Whoever checks supplies
//! its results as a file ([`MeasurementResults`],
//! [`crate::ExecutionPlan::supply_measurements`]), which an external program
//! computed on the checked model. The engine starts no program; it reads the
//! file, and rules read the results as properties of [`SUPPLIED_SET`].
//!
//! An object has one of three answers: a value, an interval, or that the
//! program could not measure it, with why. Everything else leaves it not
//! evaluated and says which: no file, a file for other arguments or another
//! revision of the model, no entry for the object, an object the measurement
//! is not defined for. Nothing is ever defaulted.
//!
//! The engine vouches for the file it read, by its digest, and not for the
//! program: a supplied value is never exact, a point included, and its
//! evidence names the measurement, the program and the file.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use axioval_ir::contract::{MeasurementDefinition, ScalarValue};
use axioval_ir::wording::Listed as _;
use axioval_ir::{
    Date, Evidence, NotEvaluatedReason, Object, Property, PropertyValue, SUPPLIED_SET,
};
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::expression::{Unit, parse_whole_unit};
use crate::{
    Catalogues, ModelRevision, OutcomeRefiner, PropertyRequest, PropertyResolution,
    PropertyResolutionError, ResolvedProperty, RuleContext, SelectorVerdict,
};

/// The locator prefix of a supplied value's evidence:
/// `axioval:supplied;id=<id>;program=<name> <version>;sha256=<digest>#object=<key>`.
pub const SUPPLIED_LOCATOR_PREFIX: &str = "axioval:supplied";

/// What a results file says it is.
pub const MEASUREMENTS_FORMAT: &str = "axioval.measurements";

/// The one version of the results file there is.
pub const MEASUREMENTS_FORMAT_VERSION: &str = "0.1.0";

/// The largest results file read, in bytes.
pub const MEASUREMENTS_LIMIT_BYTES: u64 = 50_000_000;

/// The most objects one file states a result for.
pub const MEASUREMENTS_LIMIT_ENTRIES: usize = 1_000_000;

/// The program a results file says computed it, as it names itself.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComputedBy {
    pub name: String,
    pub version: String,
    /// The SHA-256 of the program, where the file states one. The engine
    /// records it and cannot check it.
    #[serde(default)]
    pub sha256: Option<String>,
}

impl fmt::Display for ComputedBy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.name, self.version)
    }
}

/// What a results file states for one object.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Bounds {
    Value { value: f64 },
    Interval { lower: f64, upper: f64 },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum Stated {
    Measured(Bounds),
    Not(NotMeasured),
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct NotMeasured {
    not_measured: String,
}

/// The results by object, an object stated twice refused.
#[derive(Clone, Debug, Default)]
struct Results(BTreeMap<String, Stated>);

impl<'de> Deserialize<'de> for Results {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ByObject;
        impl<'de> Visitor<'de> for ByObject {
            type Value = Results;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a result for each object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Results, A::Error> {
                let mut found = BTreeMap::new();
                while let Some(object) = map.next_key::<String>()? {
                    let stated: Stated = map.next_value().map_err(|_| {
                        de::Error::custom(message!(
                            "`{object}` states neither a `value`, nor a `lower` and an `upper`, nor why it is `notMeasured`",
                            object
                        ))
                    })?;
                    if found.len() == MEASUREMENTS_LIMIT_ENTRIES {
                        return Err(de::Error::custom(message!(
                            "it states results for more than {MEASUREMENTS_LIMIT_ENTRIES} objects",
                            MEASUREMENTS_LIMIT_ENTRIES
                        )));
                    }
                    if found.insert(object.clone(), stated).is_some() {
                        return Err(de::Error::custom(message!(
                            "it states `{object}` twice",
                            object
                        )));
                    }
                }
                Ok(Results(found))
            }
        }
        deserializer.deserialize_map(ByObject)
    }
}

/// A results file as written.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Written {
    format: String,
    format_version: String,
    measurement: String,
    #[serde(default)]
    arguments: BTreeMap<String, ScalarValue>,
    computed_by: ComputedBy,
    date: Date,
    models: Vec<String>,
    #[serde(default)]
    unit: Option<String>,
    results: Results,
}

/// The result of one object: bounds in the coherent unit, or why it was not
/// measured.
#[derive(Clone, Debug, PartialEq)]
enum Answer {
    Bounds(f64, f64),
    NotMeasured(String),
}

/// The results of one measurement, as a host read them from a file.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementResults {
    origin: String,
    sha256: String,
    measurement: String,
    arguments: BTreeMap<String, ScalarValue>,
    computed_by: ComputedBy,
    date: Date,
    models: Vec<String>,
    unit: Unit,
    unit_text: Option<String>,
    results: BTreeMap<String, Answer>,
}

fn blank(text: &str) -> bool {
    text.trim().is_empty()
}

impl MeasurementResults {
    /// Reads the results file `bytes`, named `origin`.
    ///
    /// # Errors
    ///
    /// Why the file is refused: no JSON of the format, an unknown field, a
    /// blank name, no model, a unit the engine does not read, a result that is
    /// no finite value or no interval, a reason left blank, an object stated
    /// twice, or more than the engine reads.
    pub fn read(bytes: &[u8], origin: impl Into<String>) -> Result<Self, String> {
        if bytes.len() as u64 > MEASUREMENTS_LIMIT_BYTES {
            return Err(message!(
                "the file is larger than {MEASUREMENTS_LIMIT_BYTES} bytes",
                MEASUREMENTS_LIMIT_BYTES
            ));
        }
        let written: Written = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        if written.format != MEASUREMENTS_FORMAT {
            return Err(message!(
                "its format is `{format}`, not `{MEASUREMENTS_FORMAT}`",
                format = written.format,
                MEASUREMENTS_FORMAT
            ));
        }
        if written.format_version != MEASUREMENTS_FORMAT_VERSION {
            return Err(message!(
                "its format version is {version}, and this engine reads {MEASUREMENTS_FORMAT_VERSION}",
                version = written.format_version,
                MEASUREMENTS_FORMAT_VERSION
            ));
        }
        for (what, text) in [
            ("measurement", &written.measurement),
            ("computedBy.name", &written.computed_by.name),
            ("computedBy.version", &written.computed_by.version),
        ] {
            if blank(text) {
                return Err(message!("its `{what}` is blank", what));
            }
        }
        if let Some(digest) = &written.computed_by.sha256 {
            ModelRevision::new(digest.clone(), None)?;
        }
        if written.models.is_empty() || written.models.iter().any(|model| blank(model)) {
            return Err("it names no model it was computed on".into());
        }
        let unit = written
            .unit
            .as_deref()
            .map(parse_whole_unit)
            .transpose()
            .map_err(|why| message!("its unit: {why}", why))?;
        let coherent =
            |value: f64| -> f64 { unit.as_ref().map_or(value, |unit| unit.coherent(value)) };
        let mut results = BTreeMap::new();
        for (object, stated) in written.results.0 {
            let answer = match stated {
                Stated::Measured(bounds) => {
                    let (lower, upper) = match bounds {
                        Bounds::Value { value } => (value, value),
                        Bounds::Interval { lower, upper } => (lower, upper),
                    };
                    let (lower, upper) = (coherent(lower), coherent(upper));
                    if !lower.is_finite() || !upper.is_finite() || lower > upper {
                        return Err(message!(
                            "`{object}` states an interval that holds no value",
                            object
                        ));
                    }
                    Answer::Bounds(lower, upper)
                }
                Stated::Not(NotMeasured { not_measured: why }) if blank(&why) => {
                    return Err(message!(
                        "`{object}` is not measured, without a reason",
                        object
                    ));
                }
                Stated::Not(NotMeasured { not_measured: why }) => Answer::NotMeasured(why),
            };
            results.insert(object, answer);
        }
        Ok(Self {
            origin: origin.into(),
            sha256: crate::table_files::sha256_hex(bytes),
            measurement: written.measurement,
            arguments: written.arguments,
            computed_by: written.computed_by,
            date: written.date,
            models: written.models,
            unit: unit.map_or(Unit::NONE, |unit| unit.unit().clone()),
            unit_text: written.unit,
            results,
        })
    }

    /// Where the results came from, such as a file name.
    #[must_use]
    pub fn origin(&self) -> &str {
        &self.origin
    }

    /// The SHA-256 of the file.
    #[must_use]
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// The id of the measurement they are of.
    #[must_use]
    pub fn measurement(&self) -> &str {
        &self.measurement
    }

    /// The program the file says computed them.
    #[must_use]
    pub fn computed_by(&self) -> &ComputedBy {
        &self.computed_by
    }

    /// The day the file says they were computed.
    #[must_use]
    pub fn date(&self) -> Date {
        self.date
    }

    /// The revisions of the models the file says they were computed on.
    #[must_use]
    pub fn models(&self) -> &[String] {
        &self.models
    }

    /// How many objects they state an answer for.
    #[must_use]
    pub fn entries(&self) -> usize {
        self.results.len()
    }

    /// What the file may name `object` by: its identity in an external
    /// scheme, a `GlobalId`, or its own where the source states none.
    fn key_of<'o>(&self, object: &'o Object) -> &'o str {
        let mut aliases = object.external_ids.iter().map(|id| id.value.as_str());
        let first = aliases.clone().next().unwrap_or(&object.id.local_id);
        aliases
            .find(|id| self.results.contains_key(*id))
            .unwrap_or(first)
    }

    fn computed_on(&self, revision: &ModelRevision) -> bool {
        self.models.iter().any(|model| revision.identifies(model))
    }
}

/// Supplied results no object can read, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadResults {
    pub measurement: String,
    pub origin: String,
    pub why: String,
}

/// The measurements a plan declares, with the results supplied for them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SuppliedMeasurements {
    declared: BTreeMap<String, MeasurementDefinition>,
    /// Those of them a ruleset names.
    read: BTreeSet<String>,
    /// The files of each, one per model or group of models.
    supplied: BTreeMap<String, Vec<MeasurementResults>>,
}

impl SuppliedMeasurements {
    /// The measurements declared, `read` of them named by a ruleset.
    pub(crate) fn declared(
        declared: impl IntoIterator<Item = (String, MeasurementDefinition)>,
        read: BTreeSet<String>,
    ) -> Self {
        Self {
            declared: declared.into_iter().collect(),
            read,
            supplied: BTreeMap::new(),
        }
    }

    pub(crate) fn definitions(&self) -> impl Iterator<Item = &MeasurementDefinition> {
        self.declared.values()
    }

    /// The ids of those a ruleset names.
    pub(crate) fn read(&self) -> &BTreeSet<String> {
        &self.read
    }

    pub(crate) fn supplied(&self, id: &str) -> &[MeasurementResults] {
        self.supplied.get(id).map_or(&[], Vec::as_slice)
    }

    /// Supplies the results of one file.
    pub(crate) fn supply(&mut self, results: MeasurementResults) -> Result<(), String> {
        let id = &results.measurement;
        let definition = self.declared.get(id).ok_or_else(|| {
            "no definition package the ruleset uses declares it, so its results cannot be supplied"
                .to_owned()
        })?;
        let (declared, stated) = (unit_of(definition)?, &results.unit);
        if declared != *stated {
            let named = |unit: Option<&str>| {
                unit.map_or_else(|| "a plain number".to_owned(), |unit| format!("`{unit}`"))
            };
            return Err(message!(
                "`{origin}` states its results in {unit}, which is no unit of {dimension}",
                origin = results.origin,
                unit = named(results.unit_text.as_deref()),
                dimension = named(definition.dimension.as_deref())
            ));
        }
        let earlier = self.supplied.entry(id.clone()).or_default();
        if let Some(model) = results
            .models
            .iter()
            .find(|model| earlier.iter().any(|other| other.models.contains(model)))
        {
            return Err(message!(
                "its results on the model `{model}` are supplied twice",
                model
            ));
        }
        earlier.push(results);
        Ok(())
    }

    /// The supplied files no checked object reads, by measurement: computed
    /// with other arguments than declared, or on none of the `revisions`
    /// checked.
    pub(crate) fn unread(&self, revisions: &[&ModelRevision]) -> Vec<UnreadResults> {
        let mut unread = Vec::new();
        for (id, files) in &self.supplied {
            for file in files {
                let why = if self.declared[id].arguments == file.arguments {
                    if revisions.iter().any(|revision| file.computed_on(revision)) {
                        continue;
                    }
                    message!(
                        "computed on {models}, and no checked model is one of these",
                        models = file.models.listed(", ")
                    )
                } else {
                    other_arguments(&self.declared[id], file)
                };
                unread.push(UnreadResults {
                    measurement: id.clone(),
                    origin: file.origin.clone(),
                    why,
                });
            }
        }
        unread
    }
}

/// The unit a measurement's declared dimension names; a plain number's
/// without one.
pub(crate) fn unit_of(definition: &MeasurementDefinition) -> Result<Unit, String> {
    let Some(dimension) = definition.dimension.as_deref() else {
        return Ok(Unit::NONE);
    };
    crate::expression_binding::dimension_unit(Some(dimension)).ok_or_else(|| {
        message!(
            "its dimension `{dimension}` names no dimension and no unit",
            dimension
        )
    })
}

fn other_arguments(definition: &MeasurementDefinition, file: &MeasurementResults) -> String {
    let shown = |arguments: &BTreeMap<String, ScalarValue>| {
        if arguments.is_empty() {
            return "no arguments".to_owned();
        }
        arguments
            .iter()
            .map(|(name, value)| {
                let value = crate::expression::Value::from_literal(value)
                    .map_or_else(|why| why, |value| value.to_string());
                format!("{name} = {value}")
            })
            .collect::<Vec<_>>()
            .listed(", ")
    };
    message!(
        "computed with {stated}, and the measurement is declared with {declared}",
        stated = shown(&file.arguments),
        declared = shown(&definition.arguments)
    )
}

/// Refuses `object` where the measurement is not defined for it, or nothing
/// tells.
fn defined_for(
    refiner: &dyn OutcomeRefiner,
    context: &RuleContext<'_>,
    definition: &MeasurementDefinition,
    object: &Object,
    refuse: &dyn Fn(String) -> String,
) -> Result<(), PropertyResolutionError> {
    match refiner.evaluate_selector(context, &definition.defined_for, object) {
        SelectorVerdict::Match(_) => {}
        SelectorVerdict::NoMatch(_) => {
            return Err(PropertyResolutionError::InvalidArgument(refuse(
                "the measurement is not defined for the object".into(),
            )));
        }
        SelectorVerdict::Undecided(NotEvaluatedReason::MissingService, why) => {
            return Err(PropertyResolutionError::MissingService(why));
        }
        SelectorVerdict::Undecided(_, why) => {
            return Err(PropertyResolutionError::Incomplete(refuse(message!(
                "whether the measurement is defined for the object is undecided: {why}",
                why
            ))));
        }
    }
    Ok(())
}

/// The supplied measurements of a run, and what decides which objects one is
/// defined for.
#[derive(Clone, Default)]
pub(crate) struct SuppliedReads {
    pub(crate) measurements: Arc<SuppliedMeasurements>,
    pub(crate) refiner: Option<Arc<dyn OutcomeRefiner>>,
}

impl SuppliedReads {
    /// Answers a request in [`SUPPLIED_SET`].
    pub(crate) fn resolve(
        &self,
        request: &PropertyRequest,
        catalogues: Option<&Catalogues>,
        context: Option<&RuleContext<'_>>,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        let object = request.object_id();
        let name = request.property();
        let refuse = |why: String| {
            message!(
                "`{SUPPLIED_SET}` measurement `{name}` of {object}: {why}",
                SUPPLIED_SET,
                name,
                object,
                why
            )
        };
        let open = |why: String| PropertyResolutionError::Incomplete(refuse(why));
        let definition = self
            .measurements
            .declared
            .get(name)
            .ok_or(PropertyResolutionError::InvalidRequest)?;
        let (Some(context), Some(refiner)) = (context, &self.refiner) else {
            return Err(PropertyResolutionError::MissingService(
                "supplied measurements are read only within a run".into(),
            ));
        };
        let held = context
            .project
            .object(object)
            .ok_or(PropertyResolutionError::InvalidRequest)?;
        defined_for(refiner.as_ref(), context, definition, held, &refuse)?;
        let files = self.measurements.supplied(name);
        if files.is_empty() {
            return Err(open(
                "its results are supplied at check time, and none were".into(),
            ));
        }
        let revision = catalogues
            .and_then(|catalogues| catalogues.revision(&object.source))
            .ok_or_else(|| {
                open("the revision of the checked model is not stated, so no result can be matched to it".into())
            })?;
        let Some(file) = files.iter().find(|file| file.computed_on(revision)) else {
            return Err(open(message!(
                "its results were computed on {models}, and the checked model is {revision}",
                models = files
                    .iter()
                    .flat_map(|file| file.models.iter().cloned())
                    .collect::<Vec<_>>()
                    .listed(", "),
                revision
            )));
        };
        if file.arguments != definition.arguments {
            return Err(open(message!(
                "its results were {computed}",
                computed = other_arguments(definition, file)
            )));
        }
        let key = file.key_of(held);
        let (lower, upper) = match file.results.get(key) {
            None => {
                return Err(open(message!(
                    "`{origin}` states no result for `{key}`",
                    origin = file.origin,
                    key
                )));
            }
            Some(Answer::NotMeasured(why)) => {
                return Err(open(message!(
                    "{program} did not measure it: {why}",
                    program = file.computed_by,
                    why
                )));
            }
            Some(Answer::Bounds(lower, upper)) => (*lower, *upper),
        };
        let dimension = file.unit.dimension().map_err(open)?;
        let mut evidence = Evidence::exact(
            object.source.clone(),
            format!(
                "{SUPPLIED_LOCATOR_PREFIX};id={name};program={};sha256={}#object={}",
                crate::catalogues::locator_text(&file.computed_by.to_string()),
                file.sha256,
                crate::catalogues::locator_text(key)
            ),
        );
        evidence.exact = false;
        let property = Property::new(
            SUPPLIED_SET,
            name,
            PropertyValue::Measured {
                lower,
                upper,
                dimension,
            },
        )
        .map_err(|_| PropertyResolutionError::InvalidRequest)?
        .with_evidence(evidence);
        Ok(PropertyResolution::Present(ResolvedProperty::try_new(
            request.clone(),
            property,
        )?))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value as Json, json};

    use super::*;

    fn file() -> Json {
        json!({
            "format": "axioval.measurements", "formatVersion": "0.1.0",
            "measurement": "ex:noise",
            "arguments": {"period": {"type": "string", "value": "night"}},
            "computedBy": {"name": "acoustics", "version": "4.1"},
            "date": "2027-01-04", "models": ["rev-7"], "unit": "h",
            "results": {"a": {"value": 0.5}, "b": {"lower": 1.0, "upper": 2.0},
                        "c": {"notMeasured": "it has no wall"}},
        })
    }

    fn read(file: &Json) -> Result<MeasurementResults, String> {
        MeasurementResults::read(file.to_string().as_bytes(), "noise.json")
    }

    #[test]
    fn a_file_states_values_intervals_and_reasons_in_one_unit() {
        let results = read(&file()).unwrap();
        assert_eq!(results.results["a"], Answer::Bounds(1800.0, 1800.0));
        assert_eq!(results.results["b"], Answer::Bounds(3600.0, 7200.0));
        assert_eq!(
            results.results["c"],
            Answer::NotMeasured("it has no wall".into())
        );
        assert_eq!(results.computed_by().to_string(), "acoustics 4.1");
        assert_eq!((results.entries(), results.sha256().len()), (3, 64));
    }

    #[test]
    fn a_file_saying_anything_else_is_refused() {
        for (path, value, expected) in [
            ("/format", json!("csv"), "its format is `csv`"),
            ("/formatVersion", json!("9.0.0"), "version is 9.0.0"),
            ("/measurement", json!(" "), "is blank"),
            ("/computedBy/version", json!(""), "is blank"),
            ("/computedBy/sha256", json!("12"), "is not a SHA-256"),
            ("/models", json!([]), "names no model"),
            ("/unit", json!("furlong"), "its unit"),
            ("/date", json!("yesterday"), "yesterday"),
            ("/program", json!("rm -rf"), "unknown field"),
            (
                "/results/a",
                json!({"value": 1.0, "notMeasured": "x"}),
                "`a` states neither",
            ),
            ("/results/a", json!({"lower": 1.0}), "`a` states neither"),
            ("/results/a", json!({"value": null}), "`a` states neither"),
            (
                "/results/a",
                json!({"lower": 2.0, "upper": 1.0}),
                "holds no value",
            ),
            (
                "/results/a",
                json!({"notMeasured": " "}),
                "without a reason",
            ),
        ] {
            let mut changed = file();
            let (parent, name) = path.rsplit_once('/').unwrap();
            changed.pointer_mut(parent).unwrap()[name] = value;
            let error = read(&changed).unwrap_err();
            assert!(error.contains(expected), "{path}: {error}");
        }
        // JSON keeps the last of two members of one name; a result may not
        // be lost so.
        let twice = file()
            .to_string()
            .replace("\"b\":", "\"a\":{\"value\":9},\"b\":");
        let error = MeasurementResults::read(twice.as_bytes(), "noise.json").unwrap_err();
        assert!(error.contains("states `a` twice"), "{error}");
    }

    fn declared(dimension: Option<&str>) -> SuppliedMeasurements {
        let definition: MeasurementDefinition = serde_json::from_value(json!({
            "id": "ex:noise", "name": {"default": "Noise"}, "dimension": dimension,
            "definedFor": {"kind": "all"},
            "arguments": {"period": {"type": "string", "value": "night"}},
        }))
        .unwrap();
        SuppliedMeasurements::declared([("ex:noise".into(), definition)], BTreeSet::new())
    }

    #[test]
    fn results_are_of_a_declared_measurement_in_its_dimension_once_for_a_model() {
        let mut measurements = declared(Some("time"));
        measurements.supply(read(&file()).unwrap()).unwrap();
        let error = measurements.supply(read(&file()).unwrap()).unwrap_err();
        assert!(error.contains("supplied twice"), "{error}");
        // Another model has a file of its own.
        let mut other = file();
        other["models"] = json!(["rev-8"]);
        measurements.supply(read(&other).unwrap()).unwrap();

        for dimension in [Some("length"), None] {
            let error = declared(dimension)
                .supply(read(&file()).unwrap())
                .unwrap_err();
            assert!(error.contains("no unit of"), "{error}");
        }
        let mut other = file();
        other["measurement"] = json!("ex:other");
        let error = declared(Some("time"))
            .supply(read(&other).unwrap())
            .unwrap_err();
        assert!(error.contains("no definition package"), "{error}");
    }

    #[test]
    fn a_file_no_checked_object_reads_is_told_with_why() {
        let revision =
            |stated: &str| ModelRevision::of_bytes(b"model", Some(stated.into())).unwrap();
        let mut measurements = declared(Some("time"));
        measurements.supply(read(&file()).unwrap()).unwrap();
        assert!(measurements.unread(&[&revision("rev-7")]).is_empty());
        let unread = measurements.unread(&[&revision("rev-8")]);
        assert!(unread[0].why.contains("computed on rev-7"), "{unread:?}");

        let mut other = file();
        other["arguments"] = json!({});
        let mut measurements = declared(Some("time"));
        measurements.supply(read(&other).unwrap()).unwrap();
        let unread = measurements.unread(&[&revision("rev-7")]);
        assert!(unread[0].why.contains("no arguments"), "{unread:?}");
    }
}
