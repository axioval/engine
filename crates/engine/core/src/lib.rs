//! Trusted capability compilation and deterministic runtime.
#![forbid(unsafe_code)]
#![allow(missing_docs, clippy::missing_errors_doc)]

// `message!`, the wording of every message, in scope throughout.
#[macro_use(message)]
extern crate axioval_ir;

/// This crate's message catalogue, for a host to compile
/// ([`axioval_ir::wording::Catalogue`]).
pub const MESSAGES: axioval_ir::wording::CatalogueFiles = axioval_ir::wording::CatalogueFiles {
    owner: "axioval-engine",
    en: include_str!("../messages/en.json"),
    de: include_str!("../messages/de.json"),
};

use axioval_ir::wording::Listed as _;
use std::{
    any::TypeId,
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
};

pub use axioval_ir::NotEvaluatedReason;
use axioval_ir::contract as schema;
use axioval_ir::{
    Finding, Location, NotEvaluated, ObjectId, Project, Report, ReportTable, RuleId, RuleSummary,
    Scope, SourceId,
};
use thiserror::Error;

mod member_axis;
pub mod rounding;
mod session;

pub mod comparison;

pub mod decimal;

/// Expressions: units, intervals, evaluation and type checking.
pub mod expression;

/// Writes names as the MCS binder lists them: `['a', 'b']`.
fn quoted_list(names: &[String]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("'{name}'")).collect();
    format!("[{}]", quoted.listed(", "))
}

/// Errors while compiling untrusted declarations into a trusted execution plan.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EngineError {
    /// A package states a format version this engine does not read, usually
    /// a later one.
    #[error("{}", message!("{package_kind} `{package_id}` needs MCS {version}; this engine reads up to {supported}", package_kind, package_id, version, supported))]
    UnsupportedSchemaVersion {
        package_kind: &'static str,
        package_id: String,
        version: String,
        supported: FormatVersion,
    },
    /// A package states a lower format version than it needs, so an engine
    /// reading only that version would be given one it cannot read.
    #[error("{}", message!("{package_kind} `{package_id}` states `schemaVersion` {version}, but `{part}` needs {needs}", package_kind, package_id, version, part, needs))]
    UnderstatedSchemaVersion {
        package_kind: &'static str,
        package_id: String,
        version: String,
        /// The part of the package that needs it.
        part: String,
        needs: FormatVersion,
    },
    /// A package does not conform to the format, at `path`.
    #[error("{}", message!("{package_kind} `{package_id}` at `{path}`: {detail}", package_kind, package_id, path, detail))]
    InvalidPackage {
        package_kind: &'static str,
        package_id: String,
        path: String,
        detail: String,
    },
    /// A selector states something no object could ever be decided by, such
    /// as a text pattern over a number.
    #[error("{}", message!("a selector of `{rule}`: {detail}", rule, detail))]
    InvalidSelector {
        /// The rule, or the derived definition, holding the selector.
        rule: String,
        detail: String,
    },
    /// A ruleset pins a definition package, and what was supplied under its
    /// id has another version or content.
    #[error("{}", message!("ruleset `{ruleset}` pins the definition package `{package}` to {version} with {digest}, but was given {supplied}", ruleset, package, version, digest, supplied))]
    OtherDefinitionPackage {
        ruleset: String,
        package: String,
        version: String,
        digest: Box<str>,
        /// The version and digest of each package supplied under the id.
        supplied: Box<str>,
    },
    /// Two rulesets of one run use different versions of a definition
    /// package.
    #[error("{}", message!("rulesets `{first}` and `{second}` use different definition packages `{package}` ({first_version} and {second_version}); check them in separate runs", first, second, package, first_version, second_version))]
    DefinitionPackageVersions {
        package: String,
        first: String,
        first_version: Box<str>,
        second: String,
        second_version: Box<str>,
    },
    /// Multiple supplied definition packages declared the same package identity.
    #[error("{}", message!("duplicate definition package `{value}`", value = _0))]
    DuplicateDefinitionPackage(String),
    /// Several packages of one id were supplied, and the ruleset pins none of
    /// them.
    #[error("{}", message!("several definition packages `{package}` were given ({supplied}), and the ruleset pins none of them", package, supplied))]
    AmbiguousDefinitionPackage {
        package: String,
        /// The version and digest of each.
        supplied: String,
    },
    /// A capability was not registered by the host.
    #[error("{}", message!("unknown capability `{value}`", value = _0))]
    UnknownCapability(String),
    /// Two trusted implementations claimed an ID.
    #[error("{}", message!("duplicate capability `{value}`", value = _0))]
    DuplicateCapability(String),
    /// A measured-value provider claimed a name that is not registered,
    /// that the engine measures itself, or that another provider measures.
    #[error("{}", message!("measured value `{value}` cannot be provided: {value_2}", value = _0, value_2 = _1))]
    InvalidProvider(String, String),
    /// A package supplied a non-declared parameter.
    #[error("{}", message!("capability `{capability}` does not declare parameter `{parameter}`", capability, parameter))]
    UnknownParameter {
        capability: String,
        parameter: String,
    },
    /// A required parameter was absent.
    #[error("{}", message!("capability `{capability}` requires parameter `{parameter}`", capability, parameter))]
    MissingParameter {
        capability: String,
        parameter: String,
    },
    /// A rule instance states parameters its definition fixes. A fixed
    /// parameter takes the definition's default; changing it means forking
    /// the definition. `parameters` is sorted.
    #[error("{}", message!("rule `{rule}`: parameters {parameters} are fixed by definition '{definition}'; instances may not state them, and changing them means forking the definition", rule, parameters = quoted_list(parameters), definition))]
    FixedParameter {
        rule: String,
        definition: String,
        parameters: Vec<String>,
    },
    /// A definition fixes a parameter without giving it a default.
    #[error("{}", message!("definition `{definition}` parameter `{parameter}`: a fixed parameter requires a defaultValue", definition, parameter))]
    FixedWithoutDefault {
        definition: String,
        parameter: String,
    },
    /// A binding type did not conform to its descriptor.
    #[error("{}", message!("capability `{capability}` parameter `{parameter}` has invalid type", capability, parameter))]
    InvalidParameterType {
        capability: String,
        parameter: String,
    },
    /// A row of a table-valued binding does not fit the declared columns.
    #[error("{}", message!("capability `{capability}` parameter `{parameter}` row {row}: {detail}", capability, parameter, row, detail))]
    InvalidTableRow {
        capability: String,
        parameter: String,
        /// Zero-based row index.
        row: usize,
        detail: String,
    },
    /// A table-valued binding names a data file that was not loaded, or
    /// whose declared columns do not fit the parameter's table.
    #[error("{}", message!("capability `{capability}` parameter `{parameter}` table file `{path}`: {detail}", capability, parameter, path, detail))]
    InvalidTableFile {
        capability: String,
        parameter: String,
        path: String,
        detail: String,
    },
    /// A rule binds a parameter more than once.
    #[error("{}", message!("rule has duplicate parameter binding `{value}`", value = _0))]
    DuplicateBinding(String),
    /// A rule ID violates the engine identity contract.
    #[error("{}", message!("invalid rule id `{value}`", value = _0))]
    InvalidRuleId(String),
    /// A rule references no loaded definition.
    #[error("{}", message!("unknown rule definition `{value}`", value = _0))]
    UnknownDefinition(String),
    /// A ruleset references a definition package that was not supplied.
    #[error("{}", message!("missing definition package `{value}`", value = _0))]
    MissingDefinitionPackage(String),
    /// A trusted capability descriptor conflicts with its portable definition.
    #[error("{}", message!("definition `{definition}` conflicts with capability `{capability}`: {detail}", definition, capability, detail))]
    CapabilityContract {
        definition: String,
        capability: String,
        detail: String,
    },
    /// Rule IDs must be unique throughout the recursive folder tree.
    #[error("{}", message!("duplicate rule id `{value}`", value = _0))]
    DuplicateRule(String),
    /// Two rulesets compiled together share a package ID.
    #[error("{}", message!("duplicate ruleset package `{value}`", value = _0))]
    DuplicateRuleSet(String),
    /// No ruleset was given to compile.
    #[error("no ruleset to compile")]
    NoRuleSet,
    /// Two loaded definition packages declare the same concept identity.
    #[error("{}", message!("duplicate concept `{value}` across definition packages", value = _0))]
    DuplicateConcept(String),
    /// A rule names a concept no loaded definition package declares.
    #[error("{}", message!("rule `{rule}` references unknown {kind} concept `{concept}`", rule, kind, concept))]
    UnknownConcept {
        rule: String,
        kind: String,
        concept: String,
    },
    /// A rule reads an `axioval:measured` name the registry
    /// (`axioval_ir::measured`) refuses: unknown, or with a wrong parameter.
    #[error("{}", message!("rule `{rule}` reads measured value `{property}`: {detail}", rule, property, detail))]
    InvalidMeasured {
        rule: String,
        property: String,
        detail: String,
    },
    /// A derived value of the ruleset is malformed, ill-typed, reads an
    /// undeclared value, or takes part in a cycle of values.
    #[error("{}", message!("value `{value}`: {detail}", value, detail))]
    InvalidValue { value: String, detail: String },
    /// A rule's expression parameter is malformed or ill-typed.
    #[error("{}", message!("rule `{rule}` parameter `{parameter}`: {detail}", rule, parameter, detail))]
    InvalidExpression {
        rule: String,
        parameter: String,
        /// The path into the expression, such as `requirement.and[2]`.
        path: String,
        detail: String,
    },
    /// One rule reported two tables of one name.
    #[error("{}", message!("rule `{rule}` reported table `{table}` twice", rule, table))]
    DuplicateReportTable { rule: String, table: String },
    /// A rule refines its outcomes in a way the package or the capability
    /// cannot support, such as severity bands on a capability that reports
    /// no deviation.
    #[error("{}", message!("rule `{rule}`: {detail}", rule, detail))]
    InvalidRefinement { rule: String, detail: String },
    /// The host asked the runtime to refine every outcome (locate it) and
    /// registered no outcome refiner to do so.
    #[error("{}", message!("{value} needs an outcome refiner, and the host registered none", value = _0))]
    MissingRefiner(&'static str),
    /// A rule's gate or `ruleOutcome` selector names no rule of its
    /// ruleset, a cycle of rules depends on itself, or the host registered
    /// no outcome refiner to read another rule's selection.
    #[error("{}", message!("rule `{rule}`: {detail}", rule, detail))]
    InvalidDependency { rule: String, detail: String },
    /// A classification the ruleset derives is malformed, reads a rule's
    /// outcome, depends on itself through other classifications, is declared
    /// twice with different rows, or the host registered no outcome refiner
    /// to evaluate its rows.
    #[error("{}", message!("classification `{classification}`: {detail}", classification, detail))]
    InvalidClassification {
        classification: String,
        detail: String,
    },
    /// A grouping the ruleset derives is malformed, reads a rule's outcome
    /// or another grouping's groups, is declared twice with different
    /// definitions, or the host registered no outcome refiner to select its
    /// members.
    #[error("{}", message!("grouping `{grouping}`: {detail}", grouping, detail))]
    InvalidGrouping { grouping: String, detail: String },
    /// A relation the ruleset declares is malformed, reads a rule's
    /// outcome or a declared relation, lists pairs that are not text,
    /// is declared twice with different definitions, is supplied pairs it
    /// does not take or rows that are not text pairs, or the host
    /// registered no outcome refiner to select its objects.
    #[error("{}", message!("relation `{relation}`: {detail}", relation, detail))]
    InvalidRelation { relation: String, detail: String },
    /// A catalogue the ruleset declares is malformed (its id, its key or
    /// its columns), is declared twice with different definitions, or the
    /// host supplied entries for one no ruleset declares, twice, or whose
    /// rows its declaration refuses.
    #[error("{}", message!("catalogue `{catalogue}`: {detail}", catalogue, detail))]
    InvalidCatalogue { catalogue: String, detail: String },
    /// A definition package declares a measurement the engine cannot read
    /// results of, or the host supplied results of one no package declares,
    /// in a unit of another dimension or twice for one model.
    #[error("{}", message!("measurement `{measurement}`: {detail}", measurement, detail))]
    InvalidMeasurement { measurement: String, detail: String },
    /// A definition package declares a role as a kind of itself or of one no
    /// package declares.
    #[error("{}", message!("role `{role}`: {detail}", role, detail))]
    InvalidRole { role: String, detail: String },
    /// The host supplied a package of mappings that has none, is supplied
    /// already or states something that cannot be read, or a ruleset uses
    /// one.
    #[error("{}", message!("mappings `{mapping}`: {detail}", mapping, detail))]
    InvalidMapping { mapping: String, detail: String },
    /// The host supplied context zones whose id another supplied file
    /// already states.
    #[error("{}", message!("context zones `{origin}`: {detail}", origin, detail))]
    InvalidContextZones { origin: String, detail: String },
    /// The host stated the revision of a checked model twice (#323).
    #[error("{}", message!("model revision of {source_id}: {detail}", source_id, detail))]
    InvalidModelRevision { source_id: String, detail: String },
}

pub use alignment_body::{AlignmentBody, AlignmentBodyRequest, AlongExtremes, BodyStretch};
pub use alignment_pair::{AlignmentCrossing, AlignmentGap, AlignmentPair, AlignmentPairRequest};
pub use basin::{Basin, basins};
pub use body_quality::BodyQuality;
pub use driving::{
    Drive, DrivenSide, DrivingError, DrivingOutcome, DrivingRequest, DrivingService,
    DrivingServiceHandle,
};
pub use facing::{FacingPart, facing};
pub use farthest_place::{FarthestPlace, FarthestPlaceRequest};
pub use junction::{bodies_apart, body_between, junction_line, length_beside, reach_along};
pub use ladder::{Ladder, Rung};
pub use member_axis::{
    AxisBend, AxisStretch, Beside, MemberAxes, MemberAxis, MemberAxisError, MemberAxisService,
    MemberAxisServiceHandle,
};
pub use member_end::{EndGaps, MemberEnd, farthest_from_line, pointing, rise_angle};
pub use narrow_way::{NarrowPlace, NarrowWayRequest, NarrowWays};
pub use overhang::{Overhang, overhangs};
pub use plan_figure::PlanFigure;
pub use room_view::{NoWindow, RoomFloor, RoomWindow};
pub use schema::ColumnKind;
pub use sight_field::{SightField, SightFieldBody, SightFieldRequest, SightFieldView};
pub use strike::{StrikeRule, Struck, StruckKind, strike};

/// One trusted column of a table parameter.
///
/// A definition's columns must match the descriptor's by ID, kind and
/// requirement, in any order; their names and descriptions are presentation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TableColumn {
    pub id: &'static str,
    pub kind: ColumnKind,
    pub required: bool,
}
impl TableColumn {
    /// A column every row must fill.
    #[must_use]
    pub const fn required(id: &'static str, kind: ColumnKind) -> Self {
        Self {
            id,
            kind,
            required: true,
        }
    }
    /// A column a row may leave empty.
    #[must_use]
    pub const fn optional(id: &'static str, kind: ColumnKind) -> Self {
        Self {
            id,
            kind,
            required: false,
        }
    }
}

/// Supported declarative parameter types.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParameterType {
    Boolean,
    Integer,
    Number,
    String,
    Quantity,
    Enum,
    /// An ISO 8601 calendar date, validated when the package is read.
    Date,
    /// An ISO 8601 date-time with a UTC offset, validated when the package
    /// is read.
    DateTime,
    Reference,
    ObjectTypeReference,
    PropertyReference,
    Selector,
    /// An expression whose value must be a truth, type checked when the
    /// ruleset is compiled.
    Expression,
    /// An expression whose value must be a plain number, which the
    /// capability evaluates per object itself (a finding's graded
    /// deviation); written with the package kind `expression`.
    NumberExpression,
    StringList,
    ReferenceList,
    /// Rows of typed cells in the given columns.
    Table(&'static [TableColumn]),
}
impl ParameterType {
    /// The kind's spelling in a definition package.
    #[must_use]
    pub fn package_kind(self) -> &'static str {
        match self {
            Self::Boolean => "boolean",
            Self::Integer => "integer",
            Self::Number => "number",
            Self::String => "string",
            Self::Quantity => "quantity",
            Self::Enum => "enum",
            Self::Date => "date",
            Self::DateTime => "dateTime",
            Self::Reference => "reference",
            Self::ObjectTypeReference => "objectTypeReference",
            Self::PropertyReference => "propertyReference",
            Self::Selector => "selector",
            Self::Expression | Self::NumberExpression => "expression",
            Self::StringList => "stringList",
            Self::ReferenceList => "referenceList",
            Self::Table(_) => "table",
        }
    }
    fn accepts(self, value: &schema::ParameterValue) -> bool {
        matches!(
            (self, value),
            (Self::Boolean, schema::ParameterValue::Boolean { .. })
                | (Self::Integer, schema::ParameterValue::Integer { .. })
                | (Self::Number, schema::ParameterValue::Number { .. })
                | (Self::String, schema::ParameterValue::String { .. })
                | (Self::Quantity, schema::ParameterValue::Quantity { .. })
                | (Self::Enum, schema::ParameterValue::Enum { .. })
                | (Self::Date, schema::ParameterValue::Date { .. })
                | (Self::DateTime, schema::ParameterValue::DateTime { .. })
                | (Self::Reference, schema::ParameterValue::Reference { .. })
                | (
                    Self::ObjectTypeReference,
                    schema::ParameterValue::ObjectTypeReference { .. }
                )
                | (
                    Self::PropertyReference,
                    schema::ParameterValue::PropertyReference { .. }
                )
                | (Self::Selector, schema::ParameterValue::Selector { .. })
                | (
                    Self::Expression | Self::NumberExpression,
                    schema::ParameterValue::Expression { .. }
                )
                | (Self::StringList, schema::ParameterValue::StringList { .. })
                | (
                    Self::ReferenceList,
                    schema::ParameterValue::ReferenceList { .. }
                )
                | (Self::Table(_), schema::ParameterValue::Table { .. })
        )
    }
}
/// Trusted capability parameter descriptor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParameterDescriptor {
    pub name: String,
    pub parameter_type: ParameterType,
    pub required: bool,
    /// Whether a rule may give the parameter as an expression evaluated per
    /// checked object, or, for a table, any scalar cell. Every other
    /// parameter is constant for the whole rule and refuses one.
    pub per_object: bool,
    /// Whether a `string` parameter holds an expression's text form, which
    /// a rule may also give as the expression itself; the capability parses
    /// and checks it.
    pub expression_text: bool,
}
impl ParameterDescriptor {
    /// Required parameter descriptor.
    pub fn required(name: impl Into<String>, parameter_type: ParameterType) -> Self {
        Self {
            name: name.into(),
            parameter_type,
            required: true,
            per_object: false,
            expression_text: false,
        }
    }
    /// Optional parameter descriptor.
    pub fn optional(name: impl Into<String>, parameter_type: ParameterType) -> Self {
        Self {
            name: name.into(),
            parameter_type,
            required: false,
            per_object: false,
            expression_text: false,
        }
    }
    /// The `string` parameter holds an expression's text form, and a rule
    /// may give the expression itself instead.
    #[must_use]
    pub fn expression_text(mut self) -> Self {
        self.expression_text = true;
        self
    }
    /// The parameter may be computed per checked object: given as an
    /// expression of its kind or, for a table, with expression cells.
    #[must_use]
    pub fn per_object(mut self) -> Self {
        self.per_object = true;
        self
    }
}

/// One validated portable rule bound to trusted executable capability code.
#[derive(Clone, Debug, PartialEq)]
pub struct CompiledRule {
    /// Package-local stable rule ID.
    pub id: RuleId,
    /// Registered capability ID.
    pub capability: String,
    /// Rule severity.
    pub severity: schema::Severity,
    /// Source-neutral applicability selector.
    pub selector: schema::Selector,
    /// Strictly validated parameter bindings.
    pub parameters: BTreeMap<String, schema::ParameterValue>,
}

/// Source-neutral data and typed host services visible during one rule evaluation.
pub struct RuleContext<'a> {
    /// Immutable composed project view.
    pub project: &'a Project,
    /// Adapter-provided semantic and computational capabilities.
    pub services: &'a ServiceRegistry,
}

/// Fail-closed output from one trusted capability evaluation.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CapabilityEvaluation {
    findings: Vec<Finding>,
    not_evaluated: Vec<CapabilityNotEvaluated>,
    tables: Vec<ReportTable>,
    /// The deviation of each graded finding, by its index in `findings`.
    graded: Vec<(usize, Deviation)>,
}
/// A not-evaluated outcome before the runtime binds its compiled rule ID.
#[derive(Clone, Debug, PartialEq)]
pub struct CapabilityNotEvaluated {
    scope: Scope,
    reason: NotEvaluatedReason,
    message: String,
    location: Option<Location>,
    explanation: Option<axioval_ir::Explanation>,
}
impl CapabilityNotEvaluated {
    /// The object that could not be evaluated, if the outcome is about one.
    #[must_use]
    pub fn object_id(&self) -> Option<&ObjectId> {
        self.scope.object()
    }
    /// What could not be evaluated: an object, a source, or the whole rule.
    #[must_use]
    pub fn scope(&self) -> &Scope {
        &self.scope
    }
    #[must_use]
    pub fn reason(&self) -> &NotEvaluatedReason {
        &self.reason
    }
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
    /// Where the outcome's object lies, once an [`OutcomeRefiner`] located
    /// it.
    #[must_use]
    pub fn location(&self) -> Option<&Location> {
        self.location.as_ref()
    }
    /// Locates the outcome; for an [`OutcomeRefiner`].
    pub fn set_location(&mut self, location: Location) {
        self.location = Some(location);
    }
}

impl CapabilityEvaluation {
    /// Adds every outcome of `other`: its findings with their deviations,
    /// its not-evaluated outcomes and its tables.
    pub fn absorb(&mut self, other: Self) {
        let offset = self.findings.len();
        self.findings.reserve(other.findings.len());
        for finding in other.findings {
            self.hold(finding);
        }
        self.graded.extend(
            other
                .graded
                .into_iter()
                .map(|(index, deviation)| (index + offset, deviation)),
        );
        self.not_evaluated.extend(other.not_evaluated);
        self.tables.extend(other.tables);
    }
    /// Conclusive findings emitted by this capability.
    #[must_use]
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }
    /// Explicit fail-closed outcomes emitted by this capability.
    #[must_use]
    pub fn not_evaluated_outcomes(&self) -> &[CapabilityNotEvaluated] {
        &self.not_evaluated
    }
    /// Tables of measured values emitted by this capability.
    #[must_use]
    pub fn tables(&self) -> &[ReportTable] {
        &self.tables
    }
    /// Creates a conclusive evaluation from zero or more findings.
    #[must_use]
    pub fn evaluated(findings: Vec<Finding>) -> Self {
        Self {
            findings,
            ..Self::default()
        }
    }
    /// Adds a table of measured values, reported beside the findings.
    ///
    /// A table without rows is dropped: it measured nothing, and the
    /// not-evaluated outcomes already say why. Tables are informative only;
    /// they never stand in for a finding or a not-evaluated outcome.
    pub fn push_table(&mut self, table: ReportTable) {
        if !table.is_empty() {
            self.tables.push(table);
        }
    }
    /// Creates a rule-level not-evaluated outcome.
    #[must_use]
    pub fn not_evaluated(reason: NotEvaluatedReason, message: impl Into<String>) -> Self {
        let mut outcome = Self::default();
        outcome.push_not_evaluated(reason, message);
        outcome
    }
    /// Adds a conclusive finding, about an object, a source or the project
    /// as its [`Scope`] says.
    pub fn push_finding(&mut self, finding: Finding) {
        self.hold(finding);
    }
    /// Holds `finding`, what it compared shared with the finding before it
    /// where that is the same: the findings of a rule mostly hold one thing
    /// to one limit.
    fn hold(&mut self, mut finding: Finding) {
        if let Some(made) = &mut finding.comparison
            && let Some(last) = self.findings.last()
            && let Some(last) = &last.comparison
        {
            made.share(last);
        }
        self.findings.push(finding);
    }
    /// Adds a finding of a value missing its bound by `deviation`, so a rule
    /// declaring severity bands grades it. The finding keeps its own
    /// severity otherwise; the deviation is never reported.
    pub fn push_graded_finding(&mut self, finding: Finding, deviation: Deviation) {
        self.graded.push((self.findings.len(), deviation));
        self.hold(finding);
    }
    /// Adds a finding, graded when `deviation` is known.
    pub fn push_finding_deviating(&mut self, finding: Finding, deviation: Option<Deviation>) {
        match deviation {
            Some(deviation) => self.push_graded_finding(finding, deviation),
            None => self.push_finding(finding),
        }
    }
    /// The deviation a graded finding was pushed with, by its index in
    /// [`Self::findings`]; `None` for an ungraded one.
    #[must_use]
    pub fn deviation(&self, finding: usize) -> Option<Deviation> {
        self.graded
            .iter()
            .find(|(index, _)| *index == finding)
            .map(|(_, deviation)| *deviation)
    }
    /// Grades every graded finding's severity by `bands`, the finding's own
    /// severity standing beyond the last band.
    fn grade(&mut self, bands: &[schema::SeverityBand]) {
        for (index, deviation) in std::mem::take(&mut self.graded) {
            let finding = &mut self.findings[index];
            let (severity, mixed) = refinement::grade(bands, &finding.severity, deviation);
            if mixed {
                axioval_ir::wording::append(
                    &mut finding.message,
                    &message!(
                        "; deviation between {deviation} and {deviation_2}, graded {severity} by its most severe band",
                        deviation = percent(deviation.lower()),
                        deviation_2 = percent(deviation.upper()),
                        severity = refinement::label(&severity)
                    ),
                );
            }
            finding.severity = severity;
        }
    }
    /// Findings, for an [`OutcomeRefiner`] to refine in place.
    pub fn findings_mut(&mut self) -> &mut [Finding] {
        &mut self.findings
    }
    /// Not-evaluated outcomes, for an [`OutcomeRefiner`] to locate.
    pub fn not_evaluated_outcomes_mut(&mut self) -> &mut [CapabilityNotEvaluated] {
        &mut self.not_evaluated
    }
    /// Removes and returns every finding, for an [`OutcomeRefiner`] to put
    /// back refined; deviations are dropped with them.
    pub fn take_findings(&mut self) -> Vec<Finding> {
        self.graded.clear();
        std::mem::take(&mut self.findings)
    }
    /// Adds a not-evaluated outcome about `scope`: an object, a source, or
    /// the rule as a whole.
    pub fn push_not_evaluated_about(
        &mut self,
        scope: Scope,
        reason: NotEvaluatedReason,
        message: impl Into<String>,
    ) {
        self.push_unavailable(scope, reason, message);
    }
    /// Adds a rule-level not-evaluated outcome.
    pub fn push_not_evaluated(&mut self, reason: NotEvaluatedReason, message: impl Into<String>) {
        self.push_unavailable(Scope::Project, reason, message);
    }
    /// Adds a not-evaluated outcome about one source as a whole, such as a
    /// count over that source that undecided objects could still change.
    pub fn push_source_not_evaluated(
        &mut self,
        source: SourceId,
        reason: NotEvaluatedReason,
        message: impl Into<String>,
    ) {
        self.push_unavailable(Scope::Source(source), reason, message);
    }
    /// Adds an object-specific not-evaluated outcome.
    pub fn push_object_not_evaluated(
        &mut self,
        object_id: ObjectId,
        reason: NotEvaluatedReason,
        message: impl Into<String>,
    ) {
        self.push_unavailable(Scope::Object(object_id), reason, message);
    }
    /// An object left not evaluated, with how an expression left it open.
    pub fn push_object_not_evaluated_explained(
        &mut self,
        object_id: ObjectId,
        reason: NotEvaluatedReason,
        message: impl Into<String>,
        explanation: axioval_ir::Explanation,
    ) {
        self.push_unavailable(Scope::Object(object_id), reason, message);
        if let Some(outcome) = self.not_evaluated.last_mut() {
            outcome.explanation = Some(explanation);
        }
    }
    fn push_unavailable(
        &mut self,
        scope: Scope,
        reason: NotEvaluatedReason,
        message: impl Into<String>,
    ) {
        self.not_evaluated.push(CapabilityNotEvaluated {
            scope,
            reason,
            message: message.into(),
            location: None,
            explanation: None,
        });
    }
}

/// A relative deviation as a reviewer reads it, `12.5 %`.
fn percent(value: f64) -> String {
    if value.is_finite() {
        message!("{e2} %", e2 = (value * 1e4).round() / 1e2)
    } else {
        "unbounded".to_owned()
    }
}

/// Trusted code selected by a package capability ID; packages never supply executable code.
pub trait RuleCapability: Send + Sync {
    /// Stable trusted capability ID.
    fn id(&self) -> &'static str;
    /// Strict accepted parameters.
    fn parameters(&self) -> Vec<ParameterDescriptor>;
    /// Whether findings report how far a value misses its bound
    /// ([`CapabilityEvaluation::push_graded_finding`]), so a rule may grade
    /// them with severity bands. A rule declaring bands on a capability that
    /// answers `false` fails compilation.
    fn grades_deviation(&self) -> bool {
        false
    }
    /// Whether a finding states the value it compared and the limit it was
    /// held to as data ([`axioval_ir::Finding::comparison`]), wherever one
    /// comparison decided it. A capability answering `false` compares
    /// nothing, or says it in its message alone.
    fn states_comparison(&self) -> bool {
        self.template()
            .is_some_and(template::Template::states_comparison)
    }
    /// Whether a rule definition may declare parameters beyond
    /// [`RuleCapability::parameters`]: scalar values, string lists and
    /// tables with the columns the definition declares, which the rule's
    /// expressions read. The compiler checks each against its declared kind
    /// and columns; the capability's own parameters stay strict.
    fn takes_authored_parameters(&self) -> bool {
        false
    }
    /// What `rule` may ask of a host's geometry ([`GeometryReach`]), so a
    /// host meshes only what the plan's rules can measure (#410).
    /// [`GeometryReach::Unbounded`] unless the capability states less: a
    /// capability stating less than it asks would be measured on missing
    /// bodies, so state [`GeometryReach::None`] only for code that asks no
    /// geometry service, and [`GeometryReach::Selected`] only for code that
    /// measures the bodies of those selections alone.
    fn geometry_reach(&self, rule: &CompiledRule) -> GeometryReach {
        let _ = rule;
        GeometryReach::Unbounded
    }
    /// Evaluates an already-validated rule request.
    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation;
    /// The composition the capability is built as, when it is a
    /// [`template::Template`]: what the catalogue shows and a rule bound to
    /// it may be forked from. `None` for a capability implemented in code.
    fn template(&self) -> Option<&template::Template> {
        None
    }
}

/// Host-controlled registry of trusted capabilities.
#[derive(Clone, Default)]
pub struct CapabilityRegistry {
    capabilities: BTreeMap<String, Arc<dyn RuleCapability>>,
    refiner: Option<Arc<dyn OutcomeRefiner>>,
    measured: Vec<Arc<dyn MeasuredProvider>>,
    /// Each measured name's provider, by its position in `measured`: a run
    /// finds a value's provider at every read.
    measured_index: measured::provider::ProviderIndex,
}
impl CapabilityRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }
    /// Registers a capability; duplicate IDs are rejected.
    pub fn register<C: RuleCapability + 'static>(
        mut self,
        capability: C,
    ) -> Result<Self, EngineError> {
        let id = capability.id().to_owned();
        if self
            .capabilities
            .insert(id.clone(), Arc::new(capability))
            .is_some()
        {
            return Err(EngineError::DuplicateCapability(id));
        }
        Ok(self)
    }
    /// The registered capabilities built as templates, by ID, each with its
    /// template.
    pub fn templates(&self) -> impl Iterator<Item = (&str, &template::Template)> {
        self.capabilities
            .iter()
            .filter_map(|(id, capability)| Some((id.as_str(), capability.template()?)))
    }
    /// Replaces the capability registered under `capability`'s ID with
    /// `capability`: a host running a rebuilt capability's replaced
    /// implementation in its place, as the template benchmark does, with
    /// everything else registered unchanged.
    ///
    /// # Errors
    ///
    /// [`EngineError::UnknownCapability`] when nothing is registered under
    /// the ID: a replacement never registers a capability of its own.
    pub fn replace<C: RuleCapability + 'static>(
        mut self,
        capability: C,
    ) -> Result<Self, EngineError> {
        let id = capability.id().to_owned();
        match self.capabilities.get_mut(&id) {
            Some(registered) => *registered = Arc::new(capability),
            None => return Err(EngineError::UnknownCapability(id)),
        }
        Ok(self)
    }
    /// Registers trusted code measuring registered values
    /// ([`MeasuredProvider`]). Each name must be in the registry of measured
    /// values and measured by neither the engine nor another provider.
    ///
    /// # Errors
    ///
    /// [`EngineError::InvalidProvider`] naming the first name refused.
    pub fn register_measured<P: MeasuredProvider>(
        mut self,
        provider: P,
    ) -> Result<Self, EngineError> {
        for name in provider.names() {
            let refused = |why: &str| Err(EngineError::InvalidProvider((*name).into(), why.into()));
            if axioval_ir::measured::descriptor(name).is_none_or(|known| known.name != *name) {
                return refused("it is not in the registry of measured values");
            }
            if measured::measured_by_core(name) {
                return refused("the engine measures it");
            }
            if self
                .measured
                .iter()
                .any(|other| other.names().contains(name))
            {
                return refused("another provider measures it");
            }
        }
        for name in provider.member_lists() {
            let refused = |why: &str| Err(EngineError::InvalidProvider((*name).into(), why.into()));
            if axioval_ir::measured::member_descriptor(name)
                .is_none_or(|known| known.list.name != *name)
            {
                return refused("it is not in the registry of measured member lists");
            }
            if self
                .measured
                .iter()
                .any(|other| other.member_lists().contains(name))
            {
                return refused("another provider measures it");
            }
        }
        let position = self.measured.len();
        let index = Arc::make_mut(&mut self.measured_index);
        for name in provider.names() {
            index.insert(name, position);
        }
        self.measured.push(Arc::new(provider));
        Ok(self)
    }
    /// What each registered provider measures, in registration order: its
    /// names and its member lists. Tests hold every provider to a contract
    /// through it, so a new one is never left out.
    pub fn measured_providers(
        &self,
    ) -> impl Iterator<Item = (&'static [&'static str], &'static [&'static str])> + '_ {
        self.measured
            .iter()
            .map(|provider| (provider.names(), provider.member_lists()))
    }
    /// Whether a registered provider measures the member list `name`.
    #[must_use]
    pub fn measures_members(&self, name: &str) -> bool {
        self.measured
            .iter()
            .any(|provider| provider.member_lists().contains(&name))
    }
    /// Whether a registered provider or the engine measures `name`.
    #[must_use]
    pub fn measures(&self, name: &str) -> bool {
        measured::measured_by_core(name)
            || self
                .measured
                .iter()
                .any(|provider| provider.names().contains(&name))
    }
    /// Installs the registered measured-value providers into `services`
    /// for `project`, as a run does, so [`measured_value`] reads what a run
    /// would. Outside a run, the measurement memo keeps its tables in a
    /// store of its own, installed too; a run keeps them in the run's
    /// store (#451).
    pub fn install_measured(&self, services: &mut ServiceRegistry, project: &Project) {
        measured::provider::install(services, &self.measured, &self.measured_index, project);
    }
    /// Every registered capability ID, sorted.
    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.capabilities.keys().map(String::as_str)
    }
    /// Gets trusted code by exact ID.
    pub fn get(&self, id: &str) -> Option<&Arc<dyn RuleCapability>> {
        self.capabilities.get(id)
    }
    /// Installs the trusted code that applies rule refinements reading the
    /// model, replacing any installed before.
    #[must_use]
    pub fn with_refiner<R: OutcomeRefiner + 'static>(mut self, refiner: R) -> Self {
        self.refiner = Some(Arc::new(refiner));
        self
    }
    /// The installed outcome refiner, if any.
    pub fn refiner(&self) -> Option<&Arc<dyn OutcomeRefiner>> {
        self.refiner.as_ref()
    }
}

/// A compiled rule the engine cannot execute as authored.
///
/// Carried in the plan so every run reports it as not evaluated; dropping it
/// would make an unexecuted requirement indistinguishable from a satisfied one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeferredRule {
    /// Package-local stable rule ID.
    pub id: RuleId,
    /// Registered capability ID.
    pub capability: String,
    /// Why the rule cannot run as authored.
    pub reason: String,
}

/// Validated, deterministic request plan.
#[derive(Clone, Debug)]
pub struct ExecutionPlan {
    /// The rulesets, with the definition packages each uses.
    packages: Vec<axioval_ir::CheckedRuleSet>,
    rules: Vec<CompiledRule>,
    /// The rules in the plan's own order where [`Self::evaluate_in`] evaluates
    /// them in another: the order the evaluation budget's backstop refuses
    /// them in (#447).
    planned: Option<Arc<[RuleId]>>,
    deferred: Vec<DeferredRule>,
    concepts: Arc<ConceptCatalog>,
    refinements: BTreeMap<RuleId, RuleRefinement>,
    /// Whole-rule gates: each gated rule's parents and conditions.
    gates: BTreeMap<RuleId, Vec<(RuleId, schema::GateCondition)>>,
    /// Rules whose selection a dependent reads per object.
    recorded: BTreeSet<RuleId>,
    /// Rules reported only through the rules that read them.
    auxiliary: BTreeSet<RuleId>,
    /// Classifications to derive before any rule runs, each after those
    /// its rows read.
    classifications: Vec<schema::ClassificationDefinition>,
    /// Groupings to derive after the classifications, before any rule runs.
    groupings: Vec<schema::GroupingDefinition>,
    /// Relations to derive after the groupings, before any rule runs, their
    /// listed pairs inline.
    relations: Vec<schema::RelationDefinition>,
    /// The pairs the host supplied for its supplied relations, by id.
    supplied: BTreeMap<String, SuppliedPairs>,
    /// The catalogues the rulesets declare, with the entries the host
    /// supplied for them.
    catalogues: Catalogues,
    /// The measurements the definition packages declare, with the results the
    /// host supplied for them.
    measurements: SuppliedMeasurements,
    /// The context zones the host supplied beside the model.
    zones: SuppliedZones,
    /// The values the ruleset derives, by name.
    values: Arc<BTreeMap<String, schema::Expression>>,
    /// The roles the definition packages declare and the mappings the host
    /// supplied for them.
    mappings: Arc<roles::Mappings>,
    /// Whether every declared role is derived, named by a rule or not
    /// ([`recognition_plan`]).
    every_role: bool,
    /// Where the objects of every role go, for a host that asked for them
    /// ([`Runtime::recognise_session`]).
    recognised: Option<Arc<OnceLock<Recognised>>>,
    /// The types the ruleset declares for its expressions' reads.
    types: Arc<expression::DeclaredTypes>,
    /// The rules each rule reads the outcomes of, through gates,
    /// `ruleOutcome` selectors and severity overrides: what any order of
    /// evaluation must keep ([`Self::evaluate_in`]).
    dependencies: BTreeMap<RuleId, BTreeSet<RuleId>>,
}

/// The order a plan's rules are evaluated in, as far as their
/// dependencies leave it free ([`ExecutionPlan::evaluate_in`]).
///
/// A report never depends on it: every rule is a function of the model,
/// its parameters and the outcomes it reads, and whatever one rule builds
/// for another is a pure function of its key, charged as if built
/// (ADR 0006). The determinism gate (#441) evaluates a check in several
/// orders and requires the same bytes, under an expression evaluation
/// budget that runs out too (#447): each rule spends a share of its own,
/// and the run-wide backstop refuses rules in the plan's order whatever
/// the order they ran in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RuleOrder {
    /// The plan's own: by rule id, after the rules each reads.
    #[default]
    Plan,
    /// The plan's reversed: the last rule first, unless it reads another.
    Reversed,
    /// A shuffle of the plan's, the same for the same seed.
    Shuffled(u64),
}

impl ExecutionPlan {
    /// The rulesets the plan was compiled from, in the order given, each
    /// with the definition packages it uses: what a result must name to say
    /// what decided it.
    #[must_use]
    pub fn packages(&self) -> &[axioval_ir::CheckedRuleSet] {
        &self.packages
    }
    /// Rules in execution order: every rule after the rules its gates and
    /// `ruleOutcome` selectors read, and otherwise by stable rule ID.
    pub fn rules(&self) -> &[CompiledRule] {
        &self.rules
    }
    /// The same plan evaluating its rules in `order` wherever their
    /// dependencies leave it free: each rule still after every rule whose
    /// outcomes it reads. Only to show that the order changes nothing
    /// (#441); the plan's own order is the one a check uses.
    #[must_use]
    pub fn evaluate_in(mut self, order: RuleOrder) -> Self {
        if self.planned.is_none() {
            self.planned = Some(self.rules.iter().map(|rule| rule.id.clone()).collect());
        }
        let mut preferred = std::mem::take(&mut self.rules);
        match order {
            RuleOrder::Plan => {}
            RuleOrder::Reversed => preferred.reverse(),
            RuleOrder::Shuffled(seed) => rule_outcomes::shuffle(&mut preferred, seed),
        }
        self.rules = rule_outcomes::preferred_order(preferred, &self.dependencies);
        self
    }
    /// Rules compiled but not executable as authored, ordered by rule ID.
    pub fn deferred(&self) -> &[DeferredRule] {
        &self.deferred
    }
    /// Canonical concepts declared by the ruleset's definition packages.
    pub fn concepts(&self) -> &ConceptCatalog {
        &self.concepts
    }
    /// How `rule` refines its outcomes; `None` when it declares nothing.
    pub fn refinement(&self, rule: &RuleId) -> Option<&RuleRefinement> {
        self.refinements.get(rule)
    }
    /// The classifications the plan derives, in the order they are derived.
    pub fn classifications(&self) -> &[schema::ClassificationDefinition] {
        &self.classifications
    }
    /// The groupings the plan derives, by id.
    pub fn groupings(&self) -> &[schema::GroupingDefinition] {
        &self.groupings
    }
    /// The relations the plan derives, by id, their listed pairs inline.
    pub fn relations(&self) -> &[schema::RelationDefinition] {
        &self.relations
    }
    /// The pairs the host supplied for the supplied relation `id`, if any.
    pub fn supplied_pairs(&self, id: &str) -> Option<&SuppliedPairs> {
        self.supplied.get(id)
    }
    /// The catalogues the plan's expressions may read, by id.
    pub fn catalogues(&self) -> Vec<&schema::CatalogueDefinition> {
        self.catalogues.definitions().collect()
    }
    /// The entries the host supplied for the catalogue `id`, if any.
    pub fn supplied_catalogue(&self, id: &str) -> Option<&SuppliedCatalogue> {
        self.catalogues.supplied(id)
    }
    /// Supplies the entries of the catalogue `id` for this run. A catalogue
    /// the host supplies no entries for answers no key: every object whose
    /// expression reads it is not evaluated.
    ///
    /// # Errors
    ///
    /// [`EngineError::InvalidCatalogue`] when no ruleset declares `id`, its
    /// entries were already supplied, its version is blank, or an entry
    /// fills an undeclared column, holds a cell not of its column's kind,
    /// names no key or a key another entry names.
    pub fn supply_catalogue(
        &mut self,
        id: &str,
        catalogue: SuppliedCatalogue,
    ) -> Result<(), EngineError> {
        self.catalogues
            .supply(id, catalogue)
            .map_err(|detail| EngineError::InvalidCatalogue {
                catalogue: id.to_owned(),
                detail,
            })
    }
    /// The measurements the definition packages declare for whoever checks to
    /// supply, by id.
    pub fn measurements(&self) -> Vec<&schema::MeasurementDefinition> {
        self.measurements.definitions().collect()
    }
    /// The declared measurements a rule names and no file supplies: every
    /// object it reads one of is not evaluated.
    pub fn unsupplied_measurements(&self) -> Vec<&schema::MeasurementDefinition> {
        self.measurements
            .definitions()
            .filter(|definition| self.measurements.read().contains(&definition.id))
            .filter(|definition| self.measurements.supplied(&definition.id).is_empty())
            .collect()
    }
    /// The results the host supplied for the measurement `id`, one entry per
    /// file.
    pub fn supplied_measurements(&self, id: &str) -> &[MeasurementResults] {
        self.measurements.supplied(id)
    }
    /// Supplies the results of one measurement for this run. An object no
    /// supplied file answers for is not evaluated where a rule reads the
    /// measurement of it.
    ///
    /// # Errors
    ///
    /// [`EngineError::InvalidMeasurement`] when no definition package
    /// declares the measurement, the results are stated in a unit of another
    /// dimension, or an earlier file states results on one of their models.
    pub fn supply_measurements(&mut self, results: MeasurementResults) -> Result<(), EngineError> {
        let measurement = results.measurement().to_owned();
        self.measurements
            .supply(results)
            .map_err(|detail| EngineError::InvalidMeasurement {
                measurement,
                detail,
            })
    }
    /// The roles the definition packages declare, and the mappings supplied
    /// for them.
    #[must_use]
    pub fn mappings(&self) -> &Mappings {
        &self.mappings
    }
    /// Whether a selector of the plan asks for a neutral kind of object, which
    /// a role may tell.
    fn selects_by_kind(&self) -> bool {
        roles::asks_for_kind(&(
            &self.classifications,
            &self.groupings,
            &self.relations,
            self.values.as_ref(),
            self.measurements.definitions().collect::<Vec<_>>(),
        )) || self
            .rules
            .iter()
            .any(|rule| roles::asks_for_kind(&(&rule.selector, &rule.parameters)))
            || self
                .refinements
                .values()
                .any(|one| roles::asks_for_kind(&(&one.severity_overrides, &one.categories)))
    }
    /// The roles the plan's rules name, themselves or through the plan's
    /// classifications, groupings, relations, values and measurements.
    #[must_use]
    pub fn roles_named(&self) -> BTreeSet<String> {
        if self.every_role {
            return self.mappings.roles().keys().cloned().collect();
        }
        let mut named = roles::named(&(
            &self.classifications,
            &self.groupings,
            &self.relations,
            self.values.as_ref(),
            self.measurements.definitions().collect::<Vec<_>>(),
        ));
        for rule in &self.rules {
            let refinement = self
                .refinements
                .get(&rule.id)
                .map(|refinement| (&refinement.severity_overrides, &refinement.categories));
            named.extend(roles::named(&(
                &rule.selector,
                &rule.parameters,
                refinement,
            )));
        }
        named
    }
    /// Supplies the package of mappings `used` names among `definitions`, as
    /// a package test names one: by its id, or pinned by version and
    /// digest.
    ///
    /// # Errors
    ///
    /// As [`Self::supply_mapping`], and as for a definition package a
    /// ruleset names: not given, given in several versions, or another than
    /// pinned.
    pub fn supply_mapping_named(
        &mut self,
        used: &schema::UsedDefinitions,
        definitions: &[schema::DefinitionPackage],
    ) -> Result<(), EngineError> {
        let package = compiler::named_package(used, definitions)?;
        self.supply_mapping(package)
    }
    /// Supplies a package of mappings for this run, after those supplied
    /// before it: what it says of a role replaces what they say, or adds to
    /// it where it states so.
    ///
    /// # Errors
    ///
    /// [`EngineError::InvalidMapping`] for a package without mappings, one
    /// supplied already, one that names a concept or role nothing declares,
    /// reads a rule's outcome, states a property that has names of its own
    /// or by an expression of another type, or recognises roles by one
    /// another; and what refuses any definition package.
    pub fn supply_mapping(
        &mut self,
        package: &schema::DefinitionPackage,
    ) -> Result<(), EngineError> {
        let mut concepts = self.concepts.as_ref().clone();
        let mut types = self.types.as_ref().clone();
        let mut mappings = self.mappings.as_ref().clone();
        mappings.supply(package, &mut concepts, &mut types)?;
        self.concepts = Arc::new(concepts);
        self.types = Arc::new(types);
        self.mappings = Arc::new(mappings);
        Ok(())
    }
    /// The supplied files of results no checked object can read, with why:
    /// computed with other arguments than declared, or on no checked model.
    /// Ask once the models' revisions are supplied; a host reports them as
    /// integrity warnings.
    pub fn unread_measurements(&self) -> Vec<UnreadResults> {
        let revisions: Vec<&ModelRevision> = self.catalogues.revisions().collect();
        self.measurements.unread(&revisions)
    }
    /// Whether a catalogue the rulesets declare holds the results of an
    /// external calculation, or a definition package declares a measurement
    /// to be supplied, whose reads need the checked models'
    /// revisions ([`Self::supply_model_revision`]).
    pub fn reads_calculation_results(&self) -> bool {
        self.catalogues.has_results() || !self.measurements.read().is_empty()
    }
    /// States the revision of the checked model `source` (#323): a result
    /// of an external calculation is read for its objects only where it
    /// was computed on this revision. A model whose revision is not stated
    /// matches no result.
    ///
    /// # Errors
    ///
    /// [`EngineError::InvalidModelRevision`] when the revision of `source`
    /// was already stated.
    pub fn supply_model_revision(
        &mut self,
        source: SourceId,
        revision: ModelRevision,
    ) -> Result<(), EngineError> {
        let source_id = source.to_string();
        self.catalogues
            .supply_revision(source, revision)
            .map_err(|detail| EngineError::InvalidModelRevision { source_id, detail })
    }
    /// The revision stated for the checked model `source`, if any.
    pub fn model_revision(&self, source: &SourceId) -> Option<&ModelRevision> {
        self.catalogues.revision(source)
    }
    /// Every supplied result of an external calculation the run will not
    /// read: computed on a revision no checked model has (stale), or
    /// stating no method, report, date or revision (untraceable), by
    /// catalogue and then the file's order. Reading any of them is not
    /// evaluated; a host reports them as integrity warnings.
    pub fn stale_results(&self) -> Vec<StaleResult> {
        self.catalogues.stale_results()
    }
    /// Supplies the pairs of the relation `id`, declared `by: supplied`,
    /// for this run. A supplied relation the host supplies no pairs for
    /// relates nothing surely: every rule walking it is not evaluated.
    ///
    /// # Errors
    ///
    /// [`EngineError::InvalidRelation`] when no ruleset declares `id`, its
    /// ruleset states its pairs itself, its pairs were already supplied, or
    /// a row is not exactly a non-blank text `from` and `to`.
    pub fn supply_relation(&mut self, id: &str, pairs: SuppliedPairs) -> Result<(), EngineError> {
        let invalid = |detail: String| EngineError::InvalidRelation {
            relation: id.to_owned(),
            detail,
        };
        let Some(definition) = self.relations.iter().find(|known| known.id == id) else {
            return Err(invalid(
                "no ruleset declares it, so its pairs cannot be supplied".into(),
            ));
        };
        if !matches!(definition.by, schema::RelationKey::Supplied { .. }) {
            return Err(invalid(
                "its ruleset states its pairs itself, so they cannot be supplied".into(),
            ));
        }
        if self.supplied.contains_key(id) {
            return Err(invalid("its pairs are supplied twice".into()));
        }
        compiler::check_pair_rows(pairs.rows()).map_err(|detail| {
            invalid(message!(
                "the pairs of `{origin}`: {detail}",
                origin = pairs.origin(),
                detail
            ))
        })?;
        self.supplied.insert(id.to_owned(), pairs);
        Ok(())
    }
    /// The whole-rule gates of `rule`: each parent rule and the condition
    /// on its outcome. Empty for an ungated rule.
    pub fn gates(&self, rule: &RuleId) -> &[(RuleId, schema::GateCondition)] {
        self.gates.get(rule).map_or(&[], Vec::as_slice)
    }
    /// Whether `rule` is auxiliary: run for the rules that read its
    /// outcome, and never reported itself.
    pub fn is_auxiliary(&self, rule: &RuleId) -> bool {
        self.auxiliary.contains(rule)
    }
    /// Supplies the zones of one file for this run (#327). Zones are
    /// context beside the model, never part of a rule package: every
    /// measured value naming a zone no file supplies is not evaluated.
    ///
    /// # Errors
    ///
    /// [`EngineError::InvalidContextZones`] when a zone's id is already
    /// supplied by an earlier file.
    pub fn supply_context_zones(&mut self, zones: ContextZones) -> Result<(), EngineError> {
        let origin = zones.origin().to_owned();
        self.zones
            .supply(zones)
            .map_err(|detail| EngineError::InvalidContextZones { origin, detail })
    }
    /// The context zones supplied for this run.
    pub fn context_zones(&self) -> &SuppliedZones {
        &self.zones
    }
    /// The context zones the plan's rules and values read through
    /// measured names: each `zone` stated or bound from a rule's text
    /// parameter, and whether any measured value reads a zone at all.
    pub fn context_zone_reads(&self) -> ZoneReads {
        let mut reads = ZoneReads::default();
        for rule in &self.rules {
            let parameters = |name: &str| match rule.parameters.get(name) {
                Some(schema::ParameterValue::String { value }) => Some(value.clone()),
                _ => None,
            };
            if let Ok(value) = serde_json::to_value((&rule.parameters, &rule.selector)) {
                context_zones::zone_reads(&value, &parameters, &mut reads);
            }
        }
        if let Ok(value) = serde_json::to_value(self.values.as_ref()) {
            context_zones::zone_reads(&value, &|_| None, &mut reads);
        }
        reads
    }
}

mod alignment;
mod alignment_body;
mod alignment_element;
mod alignment_pair;
mod alignment_span;
mod barrier;
mod basin;
mod body_quality;
mod boundary_coverage;
pub mod catalogue;
mod catalogues;
mod circulation;
mod classifications;
mod compartments;
mod compiler;
mod concepts;
mod contact;
mod context_zones;
mod coordinate_system;
mod corridor_end;
mod coverage;
pub mod derivation;
mod derived;
mod derived_relationships;
mod discipline_map;
mod documents;
mod door_leaves;
pub mod draft;
mod driving;
pub mod edge_curves;
mod envelope_membership;
mod expression_binding;
mod facade_area;
mod facing;
mod farthest_place;
mod federation;
mod format;
mod free_space;
mod geometry_demand;
mod groupings;
mod guard;
mod integrity;
mod junction;
mod ladder;
mod leaf_glazing;
mod linear_quantity;
mod local_height;
mod local_origin;
mod material_layers;
mod measured;
mod member_end;
pub mod memory;
mod metric_routing;
mod narrow_way;
mod network;
pub mod neutrality;
mod object_comparisons;
mod object_frame;
mod overhang;
mod pairwise;
pub mod parallel;
mod parameter_references;
mod path;
mod plan_area;
mod plan_figure;
mod plan_region;
mod plan_span;
mod point_cloud;
pub mod progress;
mod properties;
mod provenance;
mod proximity;
mod rail_ends;
pub mod reference_system;
mod refinement;
mod region_cover;
mod relations;
mod relationships;
mod release_gaps;
mod renamed;
mod resources;
pub mod revision;
mod roles;
mod room_view;
mod route_legs;
mod rule_outcomes;
mod section;
mod selector_check;
mod services;
mod setback;
mod side_distance;
mod sight;
mod sight_distance;
mod sight_field;
mod source_metadata;
mod space;
mod station_profile;
mod strike;
mod structural_grid;
mod supplied;
mod table_files;
pub mod template;
mod terrain;
mod timing;
mod topology;
mod triangle_count;
mod values;
pub mod vehicle_path;
mod vertical_extent;
mod walkability;
mod walking_surface;
mod written;
pub mod xsd_pattern;
mod zone_area;
pub use alignment::{
    AlignmentError, AlignmentInterval, AlignmentParameter, AlignmentParameterRequest,
    AlignmentParameterValue, AlignmentPosition, AlignmentRequest, AlignmentService,
    AlignmentServiceHandle,
};
pub use alignment_element::{
    AlignmentElement, AlignmentElementKind, AlignmentElements, AlignmentElementsRequest,
    AlignmentLayout, ElementEnd,
};
pub use alignment_span::AlignmentSpan;
pub use barrier::{
    BarrierError, BarrierEvidence, BarrierFindings, BarrierGap, BarrierOpening, BarrierQuestion,
    BarrierRequest, BarrierRun, BarrierUnderside, Foothold,
};
pub use boundary_coverage::{
    BoundaryCoverage, BoundaryCoverageError, BoundaryCoverageRequest, BoundaryCoverageService,
    BoundaryCoverageServiceHandle, BoundaryOverlap, BoundaryPlacement, CoverageAreas,
    MeasuredBoundary, ShareInterval, SurfaceAreaInterval,
};
pub use catalogues::{
    CATALOGUE_LOCATOR_PREFIX, Catalogues, ModelRevision, StaleResult, SuppliedCatalogue,
};
pub use circulation::{
    CirculationContact, CirculationMap, CirculationNode, CirculationNodeKind, CirculationRequest,
};
pub use classifications::{
    ClassificationAssignment, ClassificationError, ClassificationService,
    ClassificationServiceHandle,
};
pub use compiler::{
    QUALIFIED_RULE_SEPARATOR, check_definitions, compile, compile_rulesets, recognition_plan,
};
pub use concepts::{
    BindingError, ConceptBindings, ConceptCatalog, ConceptKind, ObjectNature, TypeHierarchyError,
    TypeHierarchyService, TypeHierarchyServiceHandle, binding_reason, bound_property_request,
};
pub use contact::{
    ContactError, ContactEvidence, ContactRequest, ContactService, ContactServiceHandle,
    ContactSide, ContactTolerance,
};
pub use context_zones::{
    ContextZone, ContextZones, MODEL_REFERENCE, PlacedZone, SuppliedZones, ZONE_LOCATOR_PREFIX,
    ZoneReads, ZoneReference, ZoneShape, ZoneValue, reads_zone,
};
pub use coordinate_system::{
    CoordinateFrame, CoordinateSystemError, CoordinateSystemService, CoordinateSystemServiceHandle,
    HeightsUnknown, MAP_SCALE_TOLERANCE, MapConversion, MapPlacement, MapPlacementRefusal,
    SitePlacement, SourceCoordinateSystem, same_reference_system,
};
pub use corridor_end::{CorridorEnd, CorridorEndRequest, CorridorEnds, EndWall, WallContact};
pub use coverage::{
    CoverageEvidence, CoverageRequest, EffectField, EffectMeets, EffectReach, Participant,
};
pub use derivation::{
    DerivationError, DerivationKind, DerivationStatistics, DerivationStore, DerivationVersion,
    FastBudget, Inputs, Kernel, KeyCompleteness, Precision,
};
pub use derived::{ClassOutcome, Classifications};
pub use derived_relationships::{
    AdjacentSide, BOUNDING_REACH_METRES, DERIVATIONS, DERIVED_RELATIONSHIP_PREFIX, Derivation,
    DerivationEntry, DerivationParameter, DerivedEdge, DerivedEdges, DerivedRelationshipService,
    DerivedRelationshipServiceHandle, LevelFacts, LevelMatch, across_face, across_side,
    across_stated, adjacent_side, kept_edges, kept_intersection,
};
pub use discipline_map::{
    DisciplineMap, DisciplineMapError, DisciplineOrigin, DisciplineRule, UnmappedReason,
    wildcard_regex,
};
pub use documents::{
    DocumentError, DocumentService, DocumentServiceHandle, Documents, StatedApproval, StatedDate,
    StatedDocument,
};
pub use door_leaves::{
    DoorLeaf, DoorLeaves, DoorLeavesError, HingeSide, LeafMotion, LeafPosition, PlanRing,
    SWEPT_FLOOR_REACH_METRES, SweptDoor, SwingSector, UnplacedLeaf,
};
pub use envelope_membership::{
    EnvelopeDerivation, EnvelopeMembershipError, EnvelopeMembershipEvidence,
    EnvelopeMembershipRequest, EnvelopeMembershipService, EnvelopeMembershipServiceHandle,
    EnvelopeUndecidedCause, UndecidedMembership,
};
pub use facade_area::{
    EnclosedVolume, FacadeArea, FacadeAreaError, FacadeAreaService, FacadeAreaServiceHandle,
    FacadeFace, FacadeFaceSide, FacadeFaces,
};
pub use format::{
    FormatError, FormatVersion, NoFormatVersion, NormalForm, conforming_definitions,
    conforming_ruleset, conforming_test, readable,
};
pub use free_space::{
    AreaInterval, BoxClearance, ClearanceOutcome, ClearancePlacementEvidence, ClearanceRequest,
    ClearanceShape, CompleteClearanceEvidence, CompletePlacementEvidence, CompleteSupportEvidence,
    ContainmentEvidence, ContainmentOutcome, ContainmentRequest, CylinderClearance, ElevationBand,
    EntranceReach, FrameOffsetPlacement, FreeAreaEvidence, FreeAreaRequest, FreeFloorEvidence,
    FreeSpaceError, FreeSpaceService, FreeSpaceServiceHandle, LargestDiscEstimate, MetricDirection,
    MetricFrame, ObstructionEvidence, PlacementDomain, PlacementOrientation, PlacementOutcome,
    PlacementRequest, PlacementShape, SignedDistanceInterval, SupportCoverageEvidence,
    SupportCoverageOutcome, SupportCoverageRequest, SupportedPlacement, UnmeasuredObstacles,
};
pub use geometry_demand::{
    GeometryDemand, GeometryReach, geometry_demand, rule_selectors, services_asked,
};
pub use groupings::{
    DerivedGroups, GROUP_RELATIONSHIP_PREFIX, Group, Grouping, Membership, PropertyRead, group_id,
};
pub use guard::{
    ClimbableCandidate, Climbables, GuardCandidate, GuardEdge, GuardError, GuardEvidence,
    GuardPlace, GuardPossible, GuardRefusal, GuardSearch, GuardService, GuardServiceHandle,
    GuardSide, Sifted, UnmeasuredBodies,
};
pub use integrity::{
    IntegrityError, IntegrityIssue, IntegritySeverity, SourceIntegrityService,
    SourceIntegrityServiceHandle,
};
pub use leaf_glazing::{
    DoorGlazing, LeafGlazing, LeafGlazingError, LeafGlazingService, LeafGlazingServiceHandle,
};
pub use linear_quantity::{
    LinearInterval, LinearQuantityError, LinearQuantityEvidence, LinearQuantityKind,
    LinearQuantityRequest, LinearQuantityService, LinearQuantityServiceHandle, ShelfGeometry,
};
pub use local_height::{LocalHeightRequest, LocalHeights};
pub use local_origin::{LocalOrigin, LocalOrigins};
pub use material_layers::{
    LayerAxis, LayerDirection, LayerSense, MaterialLayer, MaterialLayerError, MaterialLayerService,
    MaterialLayerServiceHandle, MaterialLayers,
};
pub use measured::documents::DocumentMeasures;
pub use measured::domain::is_of_kind;
pub use measured::elements::AlignmentElementMeasures;
pub use measured::faces::FacePieceMeasures;
pub use measured::layers::MaterialLayerMeasures;
pub use measured::provider::{
    ArgumentsKey, Citation, MeasuredMember, MeasuredMemo, MeasuredProvider, Measurement,
    MemberFields, MemberValue, measured_members, measured_members_bound, measured_members_cited,
    measured_members_without,
};
pub use measured::terrain_gap::TerrainDistanceMeasures;
pub use measured::terrain_volume::TerrainVolumeMeasures;
pub use measured::{BoundRead, MeasuredRead, MeasuredValues, PreparedRead, measured_value};
pub use memory::MemoryBudget;
pub use metric_routing::{
    BlockedMetricRouteEvidence, ClimbLength, CompleteMetricEvidence, ConnectorRouting,
    FarthestPointEvidence, FarthestPointOutcome, FarthestPointRequest, ForcedWalkEvidence,
    ForcedWalkOutcome, ForcedWalkRequest, LengthInterval, MetricPoint, MetricRouteEvidence,
    MetricRouteOutcome, MetricRouteRequest, MetricRoutingError, MetricRoutingService,
    MetricRoutingServiceHandle, MobilityProfile, NearestTargetEvidence, NearestTargetOutcome,
    NearestTargetRequest, NeverEnteredEvidence, PathTrace, PathTraceRequest, StairLength,
    ThresholdVerdict, TravelCost, UnreachableRegionEvidence, UnreachableTargetsEvidence,
};
pub use network::{
    DistributionNetworkService, DistributionNetworkServiceHandle, EndRoute, FLOW_RELATIONSHIP,
    FlowGraph, FlowGraphs, NetworkServiceError, ROUTE_BOUND, RouteQuery, RouteRefusal, Routes,
};
pub use object_comparisons::{JudgedAs, ObjectComparison, ObjectComparisons};
pub use object_frame::{
    ObjectFrame, ObjectFrameError, ObjectFrameService, ObjectFrameServiceHandle, ObjectFront,
};
pub use pairwise::{
    CandidatePair, CandidateSearchError, candidate_pairs, projected_candidate_pairs,
};
pub use parallel::Parallelism;
pub use path::{PathSegment, WALK_BUDGET};
pub use plan_area::{
    ElevationCover, ElevationRequest, FootprintOutline, FootprintPerimeter, PlanArea,
    PlanAreaError, PlanAreaService, PlanAreaServiceHandle, PlanBand,
};
pub use plan_region::ConvexPlanRegion;
pub use plan_span::{
    CentrePlacement, PlanCentre, PlanLength, PlanOutline, PlanRecess, PlanRecesses, PlanRectangle,
    PlanSection, PlanSpan, PlanSpanError, PlanSpanService, PlanSpanServiceHandle,
    RectangleOrientation,
};
pub use point_cloud::{
    POINT_CLOUD_LOCATOR_PREFIX, POINT_CLOUD_VALUES, PointCloudError, PointCloudService,
    PointCloudServiceHandle, ScanDistanceEvidence, ScanDistanceRequest, ScanShapeEvidence,
    ScanSideEvidence, ScanSideRequest, reads_point_clouds,
};
pub use properties::{
    CompletePropertyAbsenceEvidence, NameMatch, NamePattern, PropertyEnumeration,
    PropertyEnumerationRequest, PropertyRequest, PropertyResolution, PropertyResolutionError,
    PropertyResolutionService, PropertyResolutionServiceHandle, ResolvedProperty, UnreadableValue,
};
pub use proximity::{
    BodyCentre, BodyContainment, BodySurface, BodyVolume, Bounds3, CounterpartSurface,
    DirectedDistance, DrainageEvidence, DrainagePath, DrainageRequest, Enclosure,
    ExactBoundaryHandle, FaceClass, FaceDistanceError, FaceDistanceEvidence, FaceDistanceRequest,
    GeometryFidelity, HeightAbove, HeightAboveEvidence, HeightAboveRequest, IntersectionVolume,
    LineDistanceEvidence, LineDistanceRequest, LineProjection, ObjectBounds, OverlapAlongEvidence,
    OverlapAlongRequest, OverlapExtents, ProjectedDistanceEvidence, ProximityError,
    ProximityEvidence, ProximityProjection, ProximityRequest, ProximityService,
    ProximityServiceHandle, RegionDistanceEvidence, RegionDistanceRequest, SubjectSurface,
    SurfaceBasis, SurfaceDirection, SurfaceDistanceEvidence, SurfaceDistanceRequest,
    VerticalDirection, VerticalSurfaces, VolumeInterval, WITNESS_ROUNDING_METRES,
};
pub use rail_ends::{RailEnd, RailEndsEvidence, RailEndsRequest, RailGap, RailTarget, RailTargets};
pub use reference_system::ReferenceSystem;
pub use refinement::{
    Deviation, LocationMethod, LocationPolicy, OutcomeRefiner, Refining, RuleRefinement,
    report_severity,
};
pub use region_cover::{RegionCover, RegionCoverRequest, RegionMeeting};
pub use relations::{
    DeclaredRelations, RELATION_RELATIONSHIP_PREFIX, Relation, SuppliedPairs,
    UnknownRelationObject, unknown_relation_objects,
};
pub use relationships::{
    AbsentEndPolicy, CandidateUniverse, CompleteRelationshipEdges, CompleteRelationshipSelection,
    EdgeEnd, IncompleteEdge, RELATIONSHIP_KIND_PREFIX, RelationshipEdge, RelationshipEdgesRequest,
    RelationshipKind, RelationshipQuery, RelationshipSelectionError, RelationshipSelectionRequest,
    RelationshipSelectionService, RelationshipSelectionServiceHandle, SemanticRelationship,
    TraversalDirection,
};
pub use resources::{
    Reached, ResourceError, ResourceObjects, ResourceRequest, ResourceService,
    ResourceServiceHandle,
};
pub use revision::{
    Apart, Asked, Boxed, ContentDigest, ContentHasher, DEFAULT_KEPT, KeptAnswer, KeptExport,
    KeptMark, KeptMeasurements, KeptQuantity, KeptStatistics, KeptUnit, MeasuredContent, Nameless,
    kept_computation,
};
pub use roles::{
    Mappings, ROLE_LOCATOR_PREFIX, Recognised, RecognisedObject, RecognisedRole, Roles,
    SilentObject, UndecidedObject, UnrecognisedKind,
};
pub use route_legs::{LegEntrance, RouteLeg, RouteLegs, RouteLegsRequest};
pub use rule_outcomes::{ObjectVerdict, RuleOutcomes, RuleRecord, RuleVerdict, SelectorVerdict};
pub use section::{
    BodySection, EnvelopeFollowing, EnvelopeRequest, EnvelopeSweep, EnvelopeWidening, Intrusion,
    Section, SectionAxis, SectionPolygon, SectionRequest,
};
pub use services::{ServiceRegistry, ServiceRegistryError, ServiceWatch};
pub use session::{
    EvidenceSession, EvidenceSessionError, SessionSources, SnapshotBoundService, SourceDisciplines,
    SourceSnapshot,
};
pub use setback::{
    SetbackArea, SetbackDirection, SetbackOther, SetbackPolygons, SetbackRequest, SetbackStrip,
};
pub use side_distance::{
    RectangleSide, SideDistance, SideDistanceRequest, SideDistances, SidePresence,
};
pub use sight::{
    SightError, SightEvidence, SightOutcome, SightRange, SightRequest, SightService,
    SightServiceHandle, SightSurvey, SightView, SightViews, SkyObstruction, SkyObstructionRequest,
};
pub use sight_distance::{SightDistance, SightDistanceRequest, SightObstruction};
pub use source_metadata::{SourceMetadata, SourceMetadataIndex, source_field_value};
pub use space::{
    BoundaryGap, BoundaryRequest, Cap, CapCoverage, CapRequest, ClearHeightEvidence, Containment,
    FloorAreaByHeight, HeightBand, OVERLAP_AREA_EPSILON_M2, OverlapReading, OverlapRequest,
    PlanDepth, SpaceAspect, SpaceError, SpaceOverlap, SpaceService, SpaceServiceHandle,
    SupportCounts, UNDECIDED_OVERLAP, UnallocatedRegion, UnallocatedShare, UnmeasuredObjects,
};
pub use station_profile::{
    AlignmentProfile, AlignmentProfileRequest, ProfileExtreme, ProfileExtremeValue, ProfilePiece,
};
pub use structural_grid::{
    AgainstAxis, Crossing, GridAxis, GridCurve, GridError, StructuralGrid, StructuralGridService,
    StructuralGridServiceHandle,
};
pub use supplied::{
    ComputedBy, MEASUREMENTS_FORMAT, MEASUREMENTS_FORMAT_VERSION, MEASUREMENTS_LIMIT_BYTES,
    MEASUREMENTS_LIMIT_ENTRIES, MeasurementResults, SUPPLIED_LOCATOR_PREFIX, SuppliedMeasurements,
    UnreadResults,
};
pub use table_files::{
    PackageDirectory, PackageFiles, TABLE_FILE_LIMIT_BYTES, TableFileError,
    load_definition_table_files, load_table_files, read_table_file,
};
pub use terrain::{
    BodySide, TERRAIN_FILE_LIMIT_BYTES, TERRAIN_LOCATOR_PREFIX, TerrainElevation, TerrainError,
    TerrainFrame, TerrainGap, TerrainGapRequest, TerrainKind, TerrainOutlineRequest,
    TerrainPointRequest, TerrainService, TerrainServiceHandle, TerrainSurface,
    TerrainSurfaceStatement, TerrainVolume, TerrainVolumeRequest, TinTerrain, terrain_kinds_read,
};
pub use topology::{
    CompleteTopologyEvidence, ConnectivityGraph, RouteOutcome, TopologyError, VerifiedConnection,
};
pub use triangle_count::{
    TriangleCount, TriangleCountError, TriangleCountService, TriangleCountServiceHandle,
};
pub use vertical_extent::{
    DirectionalExtent, EdgeSide, ElevationInterval, FaceEdge, FaceEdges, FaceNormal, FaceNormals,
    FacePiece, FacePieceSet, FacePieces, PointBox, SurfaceFace, Thickness, VerticalExtent,
    VerticalExtentError, VerticalExtentService, VerticalExtentServiceHandle,
};
pub use walkability::{
    PassageAdmission, StretchLimit, VerifiedWalkablePassage, VerticalConnector,
    VerticalConnectorKind, WalkabilityError, WalkabilityRegion, WalkabilityRegionId,
    WalkabilityRequest, WalkabilityRouteOutcome, WalkabilityService, WalkabilityServiceHandle,
    WalkabilitySnapshot, WalkableRise, WalkableStretch,
};
pub use walking_surface::{
    Arrival, ClearWidthEvidence, ClearWidthRequest, ClearanceBelow, ClearanceBelowRequest,
    HIGHEST_RISER, HandrailEvidence, HandrailRequest, Headroom, HeadroomRequest, Landing,
    LandingClearWidth, LandingClearWidthEvidence, LandingClearWidthRequest, LandingEvidence,
    LandingExtent, LandingRequest, MeasuredInterval, NarrowestPlace, PlanSegment, RailMeasurement,
    RailSide, RiserClosure, SlopedRun, SlopedSurface, StretchPart, Tread, TreadFlight,
    TreadFlightRequest, WalkingEnd, WalkingLine, WalkingLinePlacement, WalkingStretch,
    WalkingSurfaceError, WalkingSurfaceService, WalkingSurfaceServiceHandle, across,
};
pub use zone_area::{PlanPolygon, ZoneArea, ZoneAreaRequest};

/// Binds a rule's outcomes to it, reporting each source-wide cause once.
///
/// An unbound concept depends on the package and the source, an unrecorded
/// fact on the source alone, and a missing service on the run, never on the
/// object, so every object of that source fails identically. Listing each
/// one buries the single cause under thousands of copies. Object-level
/// outcomes with any of these reasons
/// are merged per source, reason and message into one rule-level outcome
/// scoped to that source, naming the count and a few examples. Every other
/// outcome keeps its scope.
fn collapse_source_wide(
    rule_id: &RuleId,
    outcomes: Vec<CapabilityNotEvaluated>,
) -> Vec<NotEvaluated> {
    const EXAMPLES: usize = 3;
    let mut merged: BTreeMap<(axioval_ir::SourceId, NotEvaluatedReason, String), Vec<ObjectId>> =
        BTreeMap::new();
    let mut kept = Vec::new();
    for outcome in outcomes {
        match (outcome.reason, outcome.scope) {
            (
                reason @ (NotEvaluatedReason::UnboundConcept
                | NotEvaluatedReason::NotRecorded
                | NotEvaluatedReason::MissingService),
                Scope::Object(object),
            ) => merged
                .entry((object.source.clone(), reason, outcome.message))
                .or_default()
                .push(object),
            (reason, scope) => kept.push(NotEvaluated {
                explanation: outcome.explanation,
                wording: None,
                rule_id: rule_id.clone(),
                scope,
                reason,
                message: outcome.message,
                location: outcome.location,
            }),
        }
    }
    kept.extend(merged.into_iter().map(|((source, reason, message), mut objects)| {
        objects.sort();
        let examples: Vec<&str> = objects
            .iter()
            .take(EXAMPLES)
            .map(|object| object.local_id.as_str())
            .collect();
        let more = objects.len().saturating_sub(EXAMPLES);
        let tail = if more > 0 {
            message!(", +{more} more", more)
        } else {
            String::new()
        };
        NotEvaluated {
            explanation: None,
            wording: None,
            rule_id: rule_id.clone(),
            scope: Scope::Source(source.clone()),
            reason,
            message: message!("{message}; {objects} object(s) of source `{source}` not evaluated (e.g. {examples}{tail})", message, objects = objects.len(), source, examples = examples.listed(", "), tail),
            location: None,
        }
    }));
    kept
}

/// One rule's counts from its refined outcomes.
fn summarize(rule: &RuleId, checked: usize, evaluation: &CapabilityEvaluation) -> RuleSummary {
    let objects = |scopes: &mut dyn Iterator<Item = &Scope>| {
        scopes
            .filter_map(Scope::object)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
    };
    let failed = objects(&mut evaluation.findings.iter().map(|finding| &finding.scope));
    let open = objects(
        &mut evaluation
            .not_evaluated
            .iter()
            .map(|outcome| &outcome.scope),
    );
    RuleSummary::new(
        rule.clone(),
        checked,
        (failed, !evaluation.findings.is_empty()),
        (open, !evaluation.not_evaluated.is_empty()),
    )
}

/// Where a run is with one rule, told to a host's [`RuleObserver`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleProgress {
    /// The rule is about to run (its gate read, its capability evaluated).
    Started,
    /// The rule has run and its outcomes are refined.
    Finished,
}

/// A host's observer of each rule's progress ([`Runtime::with_rule_observer`]),
/// such as a timer. It sees rule ids only, never outcomes, and cannot change
/// a report.
pub type RuleObserver = Arc<dyn Fn(&RuleId, RuleProgress) + Send + Sync>;

/// A host's observer of how a run reused its derivations
/// ([`Runtime::with_derivation_observer`]): each kind's builds, hits,
/// waits, releases and bytes held at the end of the run. It never changes
/// a report.
pub type DerivationObserver = Arc<dyn Fn(&[DerivationStatistics]) + Send + Sync>;

/// How a runtime evaluates a plan's independent rules
/// ([`Runtime::with_rules_at_once`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rules {
    OneAfterAnother,
    AtOnce,
}

/// Deterministic runtime that invokes only registered trusted capabilities.
pub struct Runtime {
    registry: CapabilityRegistry,
    services: ServiceRegistry,
    locations: Option<LocationPolicy>,
    summaries: bool,
    timings: bool,
    evaluation_budget: u64,
    parallelism: Parallelism,
    rules: Rules,
    memory_budget: Option<Arc<MemoryBudget>>,
    observer: Option<RuleObserver>,
    subject_observer: Option<progress::SubjectObserver>,
    derivations: Option<DerivationObserver>,
    terrain: Option<TerrainServiceHandle>,
    reuse: bool,
    keep: Option<u64>,
    kept: Option<KeptMeasurements>,
}
impl Runtime {
    /// Creates a runtime from a host-controlled registry.
    pub fn new(registry: CapabilityRegistry) -> Self {
        Self {
            registry,
            services: ServiceRegistry::new(),
            locations: None,
            summaries: false,
            timings: false,
            evaluation_budget: expression::DEFAULT_EVALUATION_BUDGET,
            parallelism: Parallelism::SERIAL,
            rules: Rules::OneAfterAnother,
            memory_budget: None,
            observer: None,
            subject_observer: None,
            derivations: None,
            terrain: None,
            reuse: true,
            keep: None,
            kept: None,
        }
    }
    /// Installs what a run's expressions need: the plan's derived values
    /// and their types.
    /// Room for the roles `plan` names, and, where it measures, for every
    /// role that states the kind of its objects.
    fn roles_for(plan: &ExecutionPlan) -> Roles {
        let mut named = plan.roles_named();
        if !plan.mappings.is_empty()
            && (geometry_demand::plan_reads_geometry(plan) || plan.selects_by_kind())
        {
            named.extend(
                plan.mappings
                    .roles()
                    .values()
                    .filter(|role| role.object_kind.is_some())
                    .map(|role| role.id.clone()),
            );
        }
        Roles::of(plan.mappings.clone(), named)
    }
    fn install_expressions(
        services: &mut ServiceRegistry,
        derived: &Arc<BTreeMap<String, schema::Expression>>,
        types: &Arc<expression::DeclaredTypes>,
        refiner: Option<&Arc<dyn OutcomeRefiner>>,
    ) {
        services.replace(values::ValueExpressions {
            expressions: derived.clone(),
            refiner: refiner.cloned(),
        });
        services.replace(types.clone());
    }
    /// How many expression nodes each rule may evaluate, its values and
    /// aggregate members included ([`expression::DEFAULT_EVALUATION_BUDGET`]
    /// unless set). Once its share is spent, every further expression of
    /// the rule leaves its object not evaluated (`resource_limit`), never
    /// passed.
    ///
    /// A share is the rule's own (#447): a value built once and read by
    /// several rules or subjects (a ruleset value, a measured value, a
    /// shared selection) is charged to every reader as if built for it
    /// ([`expression::budget`]), so what a rule is refused depends on its
    /// own request alone, never on the rules before it, the order they run
    /// in ([`ExecutionPlan::evaluate_in`]), the threads or what was reused
    /// ([`Self::without_reuse`]).
    ///
    /// The same number bounds the run: once the rules before a rule in
    /// plan order (and the classifications, groupings and relations
    /// evaluated before any rule) spent more than it, the rule is refused
    /// whole (`resource_limit`, one project-wide outcome) where it would
    /// spend any node or reads a rule refused so. A rule spending none is
    /// judged as ever.
    #[must_use]
    pub fn with_evaluation_budget(mut self, nodes: u64) -> Self {
        self.evaluation_budget = nodes;
        self
    }
    /// Evaluates each rule's subjects on up to `parallelism` threads
    /// ([`Parallelism`]); serial unless set. The report is the serial
    /// run's, byte for byte: a capability merges its subjects' outcomes in
    /// their order, never in the order threads finish them, and a panic is
    /// raised as the serial loop raises it.
    ///
    /// A rule's subjects spend one evaluation budget share whatever the
    /// threads ([`Self::with_evaluation_budget`]). Which subject a spent
    /// share refuses depends on the order they spend it in, so a rule whose
    /// share ran out on several threads is judged again on one, its report
    /// that serial judgement's; no other rule is judged again (#447). Each
    /// thread evaluates one subject at a time,
    /// with what that subject's measurement holds; the heavy steps of
    /// those measurements are bounded together by the memory budget
    /// ([`Self::with_memory_budget`]), not by the threads.
    #[must_use]
    pub fn with_parallelism(mut self, parallelism: Parallelism) -> Self {
        self.parallelism = parallelism;
        self
    }
    /// Evaluates the plan's independent rules at once, as many as the
    /// runtime's parallelism ([`Self::with_parallelism`]), when `at_once`
    /// (#406); one after another otherwise, the default.
    ///
    /// The rules and the subjects each judges share the run's threads, one
    /// pool: a rule holds one while it runs, and its subjects are judged on
    /// those no rule holds, so no more threads are busy than the
    /// parallelism. A rule starts once every rule it reads (its gates,
    /// `ruleOutcome` selectors and severity overrides) finished, the first
    /// in the plan's order among those ready, and what each rule reports is
    /// merged in the plan's order. The report, rule summaries and the
    /// records of [`Self::run_recorded`] are the serial run's, byte for
    /// byte: every rule is a function of the model, its parameters and
    /// the outcomes it reads, each spends an evaluation budget share of
    /// its own, and the backstop refuses rules in the plan's order whatever
    /// order they finish in ([`Self::with_evaluation_budget`]). A
    /// derivation is released once no rule still to finish may read it,
    /// and what a rule keeps for itself alone is its own
    /// ([`MeasuredMemo::of_rule`]). A panic is raised as the serial run
    /// raises it: the first rule's in the plan's order.
    ///
    /// Rule timings stay each rule's own; the rule observer
    /// ([`Self::with_rule_observer`]) is told of rules on the threads
    /// running them, so starts and finishes of several rules interleave.
    /// The memory budget bounds the heavy steps of every rule running at
    /// once together; what each rule holds outside them grows with the
    /// rules at once.
    #[must_use]
    pub fn with_rules_at_once(mut self, at_once: bool) -> Self {
        self.rules = if at_once {
            Rules::AtOnce
        } else {
            Rules::OneAfterAnother
        };
        self
    }
    /// Admits the heavy steps of each run against `budget` ([`memory`]):
    /// a step that would pass it beside the steps admitted already waits
    /// for one of them to finish, so the memory they take together does
    /// not grow with the threads. Several runtimes, or several runs at
    /// once, may share one budget. Without one, steps are admitted at
    /// once.
    ///
    /// The report is the one without a budget, byte for byte, but where
    /// a step's own estimate is more than the whole budget: that step is
    /// refused by name, whatever else is running, and what needed it is
    /// not evaluated.
    #[must_use]
    pub fn with_memory_budget(mut self, budget: Arc<MemoryBudget>) -> Self {
        self.memory_budget = Some(budget);
        self
    }

    /// The store measurements are kept in ([`Self::with_kept_measurements`]).
    #[must_use]
    pub fn kept_measurements(&self) -> Option<&KeptMeasurements> {
        self.kept.as_ref()
    }

    /// The memory budget its runs admit heavy steps against, if it has one
    /// ([`Self::with_memory_budget`]).
    #[must_use]
    pub fn memory_budget(&self) -> Option<&Arc<MemoryBudget>> {
        self.memory_budget.as_ref()
    }
    /// Reports per-rule counts and status ([`Report::rules`]): how many
    /// objects each rule surely selected, how many it found or left not
    /// evaluated, and whether it passed, failed, was not evaluated or
    /// selected nothing. Off by default, and then reports are unchanged.
    /// Needs the registry's outcome refiner to count selections.
    #[must_use]
    pub fn with_rule_summaries(mut self) -> Self {
        self.summaries = true;
        self
    }
    /// Reports how long each rule took: every rule summary that ran carries
    /// a [`RuleTiming`](axioval_ir::RuleTiming), the wall time spent
    /// evaluating the rule and the part of it spent in the host services it
    /// called (geometry measurement, proximity, routes and the like), per
    /// service. The object count is the summary's `checked`. Implies
    /// [`Self::with_rule_summaries`]; a rule its gate skipped is timed too,
    /// one the plan deferred is not.
    ///
    /// Timings are diagnostics: they vary between machines and runs, never
    /// change a finding, and summaries compare equal with or without them.
    /// Off by default, and then the engine reads no clock.
    #[must_use]
    pub fn with_rule_timings(mut self) -> Self {
        self.summaries = true;
        self.timings = true;
        self
    }
    /// Locates every finding and not-evaluated outcome by storey and space
    /// as `policy` says. Off by default, and then reports carry no
    /// location. Needs the registry's outcome refiner.
    #[must_use]
    pub fn with_locations(mut self, policy: LocationPolicy) -> Self {
        self.locations = Some(policy);
        self
    }
    /// Tells `observer` when each rule of the plan starts and finishes, so
    /// a host can time rules: in the order rules run, on the thread running
    /// each, which with [`Self::with_rules_at_once`] interleaves several
    /// rules' starts and finishes. The engine reads no clock; the observer
    /// never changes the report.
    #[must_use]
    pub fn with_rule_observer(mut self, observer: RuleObserver) -> Self {
        self.observer = Some(observer);
        self
    }
    /// Tells `observer` which object each rule is on, as it starts and
    /// finishes judging or measuring it, so a host can name the subject a
    /// long rule spends its time on. A rule judged over the whole project (a
    /// list of clashing pairs) is on none. The engine reads no clock; the
    /// observer never changes the report.
    #[must_use]
    pub fn with_subject_observer(mut self, observer: progress::SubjectObserver) -> Self {
        self.subject_observer = Some(observer);
        self
    }
    /// Serves `terrain` to every run as context beside the model: the
    /// ground surfaces heights above the terrain are measured against. It
    /// takes the place of a surface of the same kind a host registered among
    /// a session's services (the ground a model states as a body), so a run
    /// measures against the one the runtime was given. A value reading a
    /// ground neither serves is not evaluated.
    #[must_use]
    pub fn with_terrain(mut self, terrain: TerrainServiceHandle) -> Self {
        self.terrain = Some(terrain);
        self
    }
    /// Keeps nothing a run builds for reuse: every run's derivation store
    /// is forgetful ([`DerivationStore::forgetful`]), so each derivation,
    /// measurement and shared selection is built every time it is read.
    /// The report is the same byte for byte, only slower: every value is a
    /// pure function of its key, and a budget charges a reused value as if
    /// built (ADR 0006). Only to show that (the determinism gate, #441);
    /// services a host built keep their own caches unless it turns them
    /// off too.
    #[must_use]
    pub fn without_reuse(mut self) -> Self {
        self.reuse = false;
        self
    }
    /// Keeps at most `bytes` of what a run's derivation store builds, all
    /// kinds together ([`DerivationStore::keeping`]): past it, the values
    /// read least recently are released and built again when read again.
    /// The report is the same byte for byte, only slower, however small
    /// the bound (#440): every value is a pure function of its key, and a
    /// budget charges a reused value as if built. Without it, a store is
    /// bounded by its kinds' own bounds and the check's memory budget, and
    /// releases each value after the last rule that may read it.
    #[must_use]
    pub fn with_kept_derivations(mut self, bytes: u64) -> Self {
        self.keep = Some(bytes);
        self
    }
    /// Reuses the measurements `kept` holds from earlier runs where
    /// everything they were measured from is unchanged, and keeps this
    /// run's for later ones (#409): a host checking a revised model hands
    /// every run the same store. Selections, property reads and judgement
    /// run as ever, and the report is the one without a store, byte for
    /// byte. What is kept depends on what the host's services state about
    /// themselves ([`MeasuredContent`]); a service stating nothing is asked
    /// again in every run.
    #[must_use]
    pub fn with_kept_measurements(mut self, kept: KeptMeasurements) -> Self {
        self.kept = Some(kept);
        self
    }
    /// Tells `observer`, at the end of each run, how its derivation store
    /// was reused ([`DerivationStore::statistics`]), such as for a host's
    /// timings.
    #[must_use]
    pub fn with_derivation_observer(mut self, observer: DerivationObserver) -> Self {
        self.derivations = Some(observer);
        self
    }
    /// Adds adapter-provided host services to subsequent evaluations.
    #[must_use]
    pub fn with_services(mut self, services: ServiceRegistry) -> Self {
        self.services = services;
        self
    }
    /// Executes a plan and returns deterministically sorted findings.
    ///
    /// Execution fails closed if the host registry no longer contains any capability
    /// that was present when the plan was compiled.
    ///
    /// A bare project carries no source type-system declarations, so package
    /// concepts bind to nothing and concept-based selection is reported as not
    /// evaluated. Hosts that want concept binding run an [`EvidenceSession`].
    pub fn run(&self, project: &Project, plan: ExecutionPlan) -> Result<Report, EngineError> {
        self.run_project(project, plan).map(|(report, _)| report)
    }

    /// Executes a plan as [`Self::run`] does, and returns beside the report
    /// every rule's [`RuleRecord`], each with its applicability selection
    /// recorded: how the rule judged every object, passed and not selected
    /// told apart. The selection is recorded through the registry's
    /// [`OutcomeRefiner`], so a registry without one is refused.
    ///
    /// The report is the one [`Self::run`] returns; recording costs one more
    /// selector evaluation per rule and object. The differential parity
    /// harness reads it.
    ///
    /// # Errors
    ///
    /// As [`Self::run`], and [`EngineError::MissingRefiner`] without an
    /// outcome refiner.
    pub fn run_recorded(
        &self,
        project: &Project,
        plan: ExecutionPlan,
    ) -> Result<(Report, RuleOutcomes), EngineError> {
        self.run_project(project, self.recording(plan)?)
    }

    /// Executes a plan against one session as [`Self::run_session`] does,
    /// and returns every rule's record as [`Self::run_recorded`] does.
    ///
    /// # Errors
    ///
    /// As [`Self::run_session`], and [`EngineError::MissingRefiner`] without
    /// an outcome refiner.
    pub fn run_session_recorded(
        &self,
        session: &EvidenceSession,
        plan: ExecutionPlan,
    ) -> Result<(Report, RuleOutcomes), EngineError> {
        self.run_in_session(session, self.recording(plan)?)
    }

    /// `plan` with every rule's selection recorded.
    fn recording(&self, mut plan: ExecutionPlan) -> Result<ExecutionPlan, EngineError> {
        if self.registry.refiner().is_none() {
            return Err(EngineError::MissingRefiner(
                "recording each rule's selection",
            ));
        }
        let every: Vec<RuleId> = plan.rules.iter().map(|rule| rule.id.clone()).collect();
        plan.recorded.extend(every);
        Ok(plan)
    }

    fn run_project(
        &self,
        project: &Project,
        plan: ExecutionPlan,
    ) -> Result<(Report, RuleOutcomes), EngineError> {
        self.run_with_services(
            project,
            &self.services,
            BTreeMap::new(),
            (
                SessionSources::new(project.objects().map(|object| object.id.source.clone())),
                SourceDisciplines::default(),
                SourceMetadataIndex::default(),
            ),
            plan,
        )
    }

    /// Executes a plan against one immutable source/evidence snapshot.
    pub fn run_session(
        &self,
        session: &EvidenceSession,
        plan: ExecutionPlan,
    ) -> Result<Report, EngineError> {
        self.run_in_session(session, plan).map(|(report, _)| report)
    }

    /// Which objects of `session` the mappings supplied to `plan` recognise,
    /// for every role its packages declare, whether or not a rule names it.
    /// No rule runs. A host shows them in the model, or leads from the count of
    /// undecided objects in a [`Report`] to the objects.
    ///
    /// `plan` is one a check runs, or one of the packages alone
    /// ([`recognition_plan`]).
    ///
    /// # Errors
    ///
    /// As [`Self::run_session`].
    pub fn recognise_session(
        &self,
        session: &EvidenceSession,
        mut plan: ExecutionPlan,
    ) -> Result<Recognised, EngineError> {
        let recognised = Arc::new(OnceLock::new());
        plan.rules.clear();
        plan.deferred.clear();
        plan.dependencies.clear();
        plan.refinements.clear();
        plan.every_role = true;
        plan.recognised = Some(Arc::clone(&recognised));
        self.run_session(session, plan)?;
        Ok(recognised.get().cloned().unwrap_or_default())
    }

    fn run_in_session(
        &self,
        session: &EvidenceSession,
        plan: ExecutionPlan,
    ) -> Result<(Report, RuleOutcomes), EngineError> {
        let type_systems = session
            .snapshots()
            .map(|snapshot| (snapshot.source().clone(), snapshot.type_systems().to_vec()))
            .collect();
        // A superseded object is evaluated only through the object
        // superseding it: the rules see a project without it (#390).
        let evaluated = evaluated_project(session);
        let (mut report, outcomes) = self.run_with_services(
            evaluated.as_ref().unwrap_or_else(|| session.project()),
            session.services(),
            type_systems,
            (
                SessionSources::new(
                    session
                        .snapshots()
                        .map(|snapshot| snapshot.source().clone()),
                ),
                session.source_disciplines(),
                session.metadata_index(),
            ),
            plan,
        )?;
        if evaluated.is_some() {
            report.superseded = session.superseded().cloned().collect();
            redirect_superseded(&mut report);
        }
        Ok((report, outcomes))
    }

    /// The registry's outcome refiner, refused missing when the plan or
    /// the host's options need one.
    fn refiner_for(
        &self,
        plan: &ExecutionPlan,
    ) -> Result<Option<&Arc<dyn OutcomeRefiner>>, EngineError> {
        let refiner = self.registry.refiner();
        if refiner.is_some() {
            return Ok(refiner);
        }
        if !plan.recorded.is_empty() {
            return Err(EngineError::MissingRefiner(
                "reading another rule's outcomes per object",
            ));
        }
        if !plan.classifications.is_empty() {
            return Err(EngineError::MissingRefiner("deriving classifications"));
        }
        if !plan.groupings.is_empty() {
            return Err(EngineError::MissingRefiner("deriving groups"));
        }
        if !plan.relations.is_empty() {
            return Err(EngineError::MissingRefiner("deriving relations"));
        }
        if self.locations.is_some() {
            return Err(EngineError::MissingRefiner("locating outcomes"));
        }
        if self.summaries {
            return Err(EngineError::MissingRefiner(
                "counting each rule's selection",
            ));
        }
        Ok(None)
    }

    /// Evaluates `rule`, then grades and refines its outcomes.
    fn evaluate(
        &self,
        context: &RuleContext<'_>,
        capability: &dyn RuleCapability,
        rule: &CompiledRule,
        refinement: Option<&RuleRefinement>,
    ) -> CapabilityEvaluation {
        let mut evaluation = capability.evaluate(context, rule);
        // What only this rule read is dropped with it.
        if let Some(memo) = context.services.get::<MeasuredMemo>() {
            memo.end_rule();
        }
        if let Some(refinement) = refinement {
            evaluation.grade(&refinement.severity_bands);
        }
        if let Some(refiner) = self.registry.refiner()
            && (refinement.is_some() || self.locations.is_some())
        {
            let unrefined = RuleRefinement::default();
            let refining = Refining {
                refinement: refinement.unwrap_or(&unrefined),
                locations: self.locations.as_ref(),
            };
            refiner.refine(context, rule, &refining, &mut evaluation);
        }
        evaluation
    }

    /// The deferred rules' project-scoped outcomes, and their summaries
    /// when the host asked for them.
    fn deferred(
        &self,
        deferred: Vec<DeferredRule>,
        summaries: &mut Vec<RuleSummary>,
    ) -> Vec<NotEvaluated> {
        deferred
            .into_iter()
            .inspect(|rule| {
                if self.summaries {
                    summaries.push(RuleSummary::new(rule.id.clone(), 0, (0, false), (0, true)));
                }
            })
            .map(|rule| NotEvaluated {
                explanation: None,
                wording: None,
                rule_id: rule.id,
                scope: Scope::Project,
                reason: NotEvaluatedReason::InvalidDeclaration,
                message: rule.reason,
                location: None,
            })
            .collect()
    }

    /// Runs `plan` at the runtime's parallelism.
    fn run_with_services(
        &self,
        project: &Project,
        services: &ServiceRegistry,
        type_systems: BTreeMap<axioval_ir::SourceId, Vec<Arc<str>>>,
        session: (SessionSources, SourceDisciplines, SourceMetadataIndex),
        plan: ExecutionPlan,
    ) -> Result<(Report, RuleOutcomes), EngineError> {
        // The run's steps are admitted against its budget, on this thread
        // and on every worker it fans out to; without one, against any
        // budget the host entered on this thread.
        let _budget = self.memory_budget.as_ref().map(MemoryBudget::enter);
        // So are its measurements kept in, and reused from, its store.
        let _kept = self.kept.as_ref().map(KeptMeasurements::enter);
        self.run_at(
            project,
            services,
            (type_systems, session),
            plan,
            self.parallelism,
        )
    }

    /// Runs `plan` with each rule's subjects evaluated on `parallelism`
    /// threads.
    #[allow(clippy::type_complexity, clippy::too_many_lines)]
    fn run_at(
        &self,
        project: &Project,
        services: &ServiceRegistry,
        (type_systems, (sources, disciplines, metadata)): (
            BTreeMap<axioval_ir::SourceId, Vec<Arc<str>>>,
            (SessionSources, SourceDisciplines, SourceMetadataIndex),
        ),
        mut plan: ExecutionPlan,
        parallelism: Parallelism,
    ) -> Result<(Report, RuleOutcomes), EngineError> {
        // Bindings are per run: they join this plan's package concepts to this
        // project's declared type systems, so they cannot be registered once by
        // a host. A host-registered `ConceptBindings` is overridden rather than
        // trusted, because it could bind concepts the packages never declared.
        let mut services = services.clone();
        services.replace(
            ConceptBindings::new(plan.concepts.clone(), type_systems.clone())
                .mapped_by(plan.mappings.clone()),
        );
        services.replace(Arc::new(Self::roles_for(&plan)));
        // Disciplines are the session's declarations; a host-registered copy
        // could claim roles the session never declared.
        services.replace(disciplines);
        // So is what the session knows about each source as a whole.
        services.replace(metadata);
        // So are the sources: a host copy could hide an empty source.
        services.replace(sources);
        // So is the number of threads: the runtime's, whatever a host
        // registered.
        services.replace(parallelism);
        // The terrain is context the host gave the runtime.
        if let Some(terrain) = &self.terrain {
            let terrain = match services.peek::<TerrainServiceHandle>() {
                Some(own) => terrain.clone().over(own.clone()),
                None => terrain.clone(),
            };
            services.replace(terrain);
        }
        // And the resource objects the rules name: a host copy could claim
        // resource objects the session never listed.
        resources::install(&mut services, project, &plan.rules);
        // The flow through the sources' distribution networks, a derived
        // relationship every path reads like a stated one.
        network::install(&mut services);
        let refiner = self.refiner_for(&plan)?;
        // Each derivation is released after the last rule that may read
        // it (#440).
        let readers = Readers::of(geometry_demand::services_asked(&plan, &self.registry));
        let mut summaries: Vec<RuleSummary> = Vec::new();
        let mut findings = Vec::new();
        let mut tables: Vec<ReportTable> = Vec::new();
        let mut not_evaluated = self.deferred(std::mem::take(&mut plan.deferred), &mut summaries);
        let expressions = if plan.mappings.is_empty() {
            plan.values.clone()
        } else {
            let mut all = plan.values.as_ref().clone();
            all.extend(
                plan.mappings
                    .expressions()
                    .map(|(name, expression)| (name, expression.clone())),
            );
            Arc::new(all)
        };
        Self::install_expressions(
            &mut services,
            &expressions,
            &plan.types,
            self.registry.refiner(),
        );
        // The catalogues are the plan's: a host copy could state entries it
        // never supplied through the plan.
        services.replace(Arc::new(plan.catalogues.clone()));
        // So are the supplied measurements.
        services.replace(supplied::SuppliedReads {
            measurements: Arc::new(plan.measurements.clone()),
            refiner: self.registry.refiner().cloned(),
        });
        // The context zones are the plan's: a host copy could state zones
        // it never supplied through the plan.
        services.replace(plan.zones.clone());
        // One derivation store per check: nothing built in one run answers
        // another, whatever a host registered.
        let store = match (self.reuse, self.keep) {
            (false, _) => DerivationStore::forgetful(),
            (true, Some(bytes)) => DerivationStore::keeping(bytes),
            (true, None) => DerivationStore::new(),
        };
        services.replace(store.clone());
        // What the store keeps gives way to a step needing the room under
        // the check's memory budget (#440).
        if let Some(budget) = memory::current() {
            budget.reclaim_from(store.reclaimer());
        }
        // A geometry adapter's service methods read no registry, so they
        // reach the store as the check's current one, on this thread and on
        // every worker it fans out to (`derivation::current`).
        let _store = store.enter();
        // Expressions evaluated before any rule (classifications, groupings
        // and relations reading values) spend a budget of the run's size,
        // counted first by the backstop (#447).
        let before_rules = Arc::new(expression::EvaluationBudget::new(self.evaluation_budget));
        let _before_rules = before_rules.enter();
        // The measurement memo keeps its tables in the run's store, bounded,
        // budgeted and reported with every other kind (#451).
        measured::provider::install_on(
            &mut services,
            &self.registry.measured,
            &self.registry.measured_index,
            project,
            store.clone(),
        );
        // Measured values are answered through the host's resolver in
        // every run; classifications are derived first when the plan has
        // any.
        derive_before_rules(
            refiner.map(AsRef::as_ref),
            project,
            &mut services,
            (
                &plan.classifications,
                &plan.groupings,
                (&plan.relations, &plan.supplied),
            ),
            &type_systems,
        );
        // Every rule's capability, before any rule runs.
        let capabilities = plan
            .rules
            .iter()
            .map(|rule| {
                self.registry
                    .get(&rule.capability)
                    .ok_or_else(|| EngineError::UnknownCapability(rule.capability.clone()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        // What no rule may read is released before any runs.
        store.release_unread(|service| readers.unread(service));
        let schedule = Schedule::new(
            &plan,
            readers,
            Backstop::new(
                self.evaluation_budget,
                plan.planned.as_deref(),
                &plan.rules,
                before_rules.spent(),
            ),
        );
        let gaps = release_gaps::of_rules(&plan, project, &services);
        let judging = Judging {
            gaps: &gaps,
            runtime: self,
            project,
            services: &services,
            plan: &plan,
            refiner,
            parallelism,
        };
        // The run's threads are one pool, for the rules evaluated at once
        // and the subjects each judges (#406).
        let pool = parallel::Pool::new(parallelism.threads());
        let _pool = parallel::enter_pool(Some(pool.clone()));
        let at_once = if self.rules == Rules::AtOnce {
            parallelism.threads().min(plan.rules.len())
        } else {
            1
        };
        let work = || {
            while let Some(start) = schedule.claim() {
                let index = start.index;
                let thread = pool.take();
                let finished = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    judging.rule(capabilities[index].as_ref(), &plan.rules[index], start)
                }));
                drop(thread);
                schedule.finish(index, finished, &store);
            }
        };
        if at_once <= 1 {
            work();
        } else {
            // Each rule thread admits its steps against the run's budget
            // and derives through its store, as this one does.
            let budget = memory::current();
            let recording = revision::current();
            std::thread::scope(|scope| {
                for _ in 1..at_once {
                    // A thread that cannot be started leaves its rules to
                    // the others.
                    let _ = std::thread::Builder::new()
                        .name("axioval-rule".into())
                        .stack_size(parallel::WORKER_STACK)
                        .spawn_scoped(scope, || {
                            let _pool = parallel::enter_pool(Some(pool.clone()));
                            let _budget = memory::enter(budget.clone());
                            let _store = store.enter();
                            let _recording = revision::enter(recording.clone());
                            work();
                        });
                }
                work();
            });
        }
        // A rule that panicked is raised as the plan's order raises it.
        let (mut outcomes, backstop, mut ran) = schedule.finished();
        // A rule run before the backstop knew of it is refused now where
        // the backstop refuses it in plan order.
        for output in &mut ran {
            if output.speculative && backstop.refuses(&output.rule) {
                let refusal = backstop.refusal();
                outcomes.insert(output.rule.clone(), RuleRecord::of(&refusal, None));
                *output = RuleOutput::refused(
                    output.rule.clone(),
                    output.reported,
                    refusal,
                    self.summaries,
                );
            }
        }
        for output in ran {
            if !output.reported {
                continue;
            }
            summaries.extend(output.summary);
            findings.extend(output.findings);
            tables.extend(output.tables);
            not_evaluated.extend(output.not_evaluated);
        }
        store.release_unread(|_| true);
        if let Some(observer) = &self.derivations {
            observer(&store.statistics());
        }
        let mut report = assemble(findings, not_evaluated, tables, summaries, &services)?;
        if let Some(roles) = services.peek::<Arc<Roles>>() {
            let hierarchy = services.peek::<TypeHierarchyServiceHandle>();
            report.roles = roles.counts(plan.roles_named(), (project, &type_systems), hierarchy);
            if plan.every_role {
                report.without_role = roles.without(project, hierarchy);
            }
            if let Some(recognised) = &plan.recognised {
                // One run, so nothing was set before.
                let _ = recognised.set(roles.recognised(project, hierarchy));
            }
        }
        Ok((report, outcomes))
    }
}

/// The rules still to finish that may ask each host service, so the run
/// releases the derivations read through a service no rule still to
/// finish asks (#440), however many rules run at once (#406).
struct Readers {
    /// The services each rule may ask, by its index in the plan; `None`:
    /// any.
    asked: Vec<Option<BTreeSet<TypeId>>>,
    /// How many rules still to finish may ask each service they name.
    named: BTreeMap<TypeId, usize>,
    /// How many rules still to finish may ask any service.
    any: usize,
}

impl Readers {
    fn of(asked: Vec<Option<BTreeSet<TypeId>>>) -> Self {
        let mut named = BTreeMap::new();
        let mut any = 0;
        for services in &asked {
            match services {
                Some(services) => {
                    for service in services {
                        *named.entry(*service).or_insert(0) += 1;
                    }
                }
                None => any += 1,
            }
        }
        Self { asked, named, any }
    }

    /// Notes that the `index`th rule finished.
    fn finish(&mut self, index: usize) {
        match self.asked.get(index) {
            Some(Some(services)) => {
                for service in services {
                    if let Some(count) = self.named.get_mut(service) {
                        *count = count.saturating_sub(1);
                    }
                }
            }
            Some(None) => self.any = self.any.saturating_sub(1),
            None => {}
        }
    }

    /// Whether no rule still to finish asks `service`.
    fn unread(&self, service: TypeId) -> bool {
        self.any == 0 && self.named.get(&service).is_none_or(|count| *count == 0)
    }
}

/// Where a rule starts from ([`Schedule::claim`]): what the backstop knew
/// of it and the outcomes of the rules finished before it was claimed.
struct RuleStart {
    index: usize,
    /// Whether the rule is past the backstop ([`Backstop::past`]).
    past: Option<bool>,
    /// Past it, whether it reads a rule the backstop refused.
    reads_refused: bool,
    /// The records of the rules finished so far, every rule it reads
    /// among them.
    outcomes: RuleOutcomes,
}

/// What one rule left: its record, what it spent and its reported
/// outcomes.
struct Finished {
    record: RuleRecord,
    spent: u64,
    tried: bool,
    output: RuleOutput,
}

/// The order the runtime evaluates a plan's rules in on one or several
/// threads (#406): a rule is claimed once every rule it reads finished
/// (gates, `ruleOutcome` selectors and severity overrides), the first in
/// the plan's order among those ready, and what it left is merged by its
/// place in the plan, never by when it finished.
///
/// The backstop learns of rules as they finish, in any order, and refuses
/// in the plan's order whatever that order (#447). Each derivation kind is
/// released once no rule still to finish may ask a service it is read
/// through (#440).
struct Schedule<'a> {
    rules: &'a [CompiledRule],
    /// The rules each rule reads, by index.
    reads: Vec<Option<&'a BTreeSet<RuleId>>>,
    /// The rules reading each rule, by index.
    readers: Vec<Vec<usize>>,
    state: std::sync::Mutex<ScheduleState>,
    changed: std::sync::Condvar,
}

struct ScheduleState {
    /// How many rules each rule reads that have not finished.
    waiting: Vec<usize>,
    /// The rules every rule they read finished, not yet claimed.
    ready: BTreeSet<usize>,
    /// How many rules are claimed and not finished.
    running: usize,
    outcomes: RuleOutcomes,
    backstop: Backstop,
    services: Readers,
    ran: Vec<Option<RuleOutput>>,
    /// The first rule in the plan that panicked, and its panic: no rule
    /// after it is claimed.
    panicked: Option<(usize, Box<dyn std::any::Any + Send>)>,
}

impl<'a> Schedule<'a> {
    fn new(plan: &'a ExecutionPlan, services: Readers, backstop: Backstop) -> Self {
        let rules = plan.rules.as_slice();
        let index: BTreeMap<&RuleId, usize> = rules
            .iter()
            .enumerate()
            .map(|(index, rule)| (&rule.id, index))
            .collect();
        let reads: Vec<Option<&BTreeSet<RuleId>>> = rules
            .iter()
            .map(|rule| plan.dependencies.get(&rule.id))
            .collect();
        let mut readers = vec![Vec::new(); rules.len()];
        let mut waiting = vec![0; rules.len()];
        for (reader, read) in reads.iter().enumerate() {
            // A rule read that is not in the plan never runs: it holds
            // nothing up.
            for read in read
                .iter()
                .copied()
                .flatten()
                .filter_map(|read| index.get(read))
            {
                readers[*read].push(reader);
                waiting[reader] += 1;
            }
        }
        let startable = waiting
            .iter()
            .enumerate()
            .filter(|(_, waiting)| **waiting == 0)
            .map(|(index, _)| index)
            .collect();
        Self {
            rules,
            reads,
            readers,
            state: std::sync::Mutex::new(ScheduleState {
                waiting,
                ready: startable,
                running: 0,
                outcomes: RuleOutcomes::default(),
                backstop,
                services,
                ran: std::iter::repeat_with(|| None).take(rules.len()).collect(),
                panicked: None,
            }),
            changed: std::sync::Condvar::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, ScheduleState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The next rule to evaluate, waiting while none is ready and some
    /// still run; `None` once none is left (or none before a rule that
    /// panicked).
    fn claim(&self) -> Option<RuleStart> {
        let mut state = self.lock();
        loop {
            let bound = state
                .panicked
                .as_ref()
                .map_or(usize::MAX, |(index, _)| *index);
            if let Some(index) = state.ready.first().copied().filter(|index| *index < bound) {
                state.ready.remove(&index);
                state.running += 1;
                let rule = &self.rules[index].id;
                let past = state.backstop.past(rule);
                let reads_refused =
                    past == Some(true) && state.backstop.reads_refused(self.reads[index]);
                return Some(RuleStart {
                    index,
                    past,
                    reads_refused,
                    outcomes: state.outcomes.clone(),
                });
            }
            if state.running == 0 {
                return None;
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    /// Records what the `index`th rule left, or its panic, and releases
    /// what no rule still to finish may read from `store`.
    fn finish(
        &self,
        index: usize,
        finished: std::thread::Result<Finished>,
        store: &DerivationStore,
    ) {
        let mut state = self.lock();
        state.running -= 1;
        let rule = &self.rules[index].id;
        match finished {
            Ok(finished) => {
                state
                    .backstop
                    .done(rule, finished.spent, finished.tried, self.reads[index]);
                state.outcomes.insert(rule.clone(), finished.record);
                state.ran[index] = Some(finished.output);
                for reader in &self.readers[index] {
                    state.waiting[*reader] -= 1;
                    if state.waiting[*reader] == 0 {
                        state.ready.insert(*reader);
                    }
                }
            }
            Err(payload) => {
                if state
                    .panicked
                    .as_ref()
                    .is_none_or(|(first, _)| index < *first)
                {
                    state.panicked = Some((index, payload));
                }
            }
        }
        state.services.finish(index);
        store.release_unread(|service| state.services.unread(service));
        drop(state);
        self.changed.notify_all();
    }

    /// The outcomes, the backstop and every rule's output in the plan's
    /// order, once every rule finished; the panic of the first rule in
    /// the plan's order that panicked is raised again.
    fn finished(self) -> (RuleOutcomes, Backstop, Vec<RuleOutput>) {
        let state = self
            .state
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, payload)) = state.panicked {
            std::panic::resume_unwind(payload);
        }
        let ran = state
            .ran
            .into_iter()
            .map(|output| output.expect("every rule of the plan ran"))
            .collect();
        (state.outcomes, state.backstop, ran)
    }
}

/// What judging one rule reads: the run's project, services and plan.
struct Judging<'a> {
    /// What each rule's object types select nothing for, by source
    /// ([`release_gaps`]).
    gaps: &'a BTreeMap<RuleId, Vec<(axioval_ir::SourceId, String)>>,
    runtime: &'a Runtime,
    project: &'a Project,
    services: &'a ServiceRegistry,
    plan: &'a ExecutionPlan,
    refiner: Option<&'a Arc<dyn OutcomeRefiner>>,
    parallelism: Parallelism,
}

impl Judging<'_> {
    /// Evaluates `rule` from `start`, on this thread and the workers its
    /// subjects are judged on.
    #[allow(clippy::too_many_lines)]
    fn rule(
        &self,
        capability: &dyn RuleCapability,
        rule: &CompiledRule,
        start: RuleStart,
    ) -> Finished {
        let runtime = self.runtime;
        let plan = self.plan;
        let refiner = self.refiner;
        let limit = runtime.evaluation_budget;
        let rule_id = rule.id.clone();
        let _progress = runtime
            .observer
            .as_ref()
            .map(|observer| Observed::start(observer, &rule_id));
        let _subjects = progress::rule(runtime.subject_observer.as_ref(), &rule_id);
        // An auxiliary rule's outcome is recorded for the rules that
        // read it, and reported only through them.
        let reported = !plan.auxiliary.contains(&rule_id);
        let past = start.past;
        // Past the backstop, a rule reading a refused one is refused
        // unrun, and any other is given nothing to spend.
        if start.reads_refused {
            let refusal = refusal(limit);
            return Finished {
                record: RuleRecord::of(&refusal, None),
                spent: 0,
                tried: true,
                output: RuleOutput::refused(rule_id, reported, refusal, runtime.summaries),
            };
        }
        let share = if past == Some(true) { 0 } else { limit };
        let mut budget = Arc::new(expression::EvaluationBudget::within(share, limit));
        let mut entered = budget.enter();
        // What only this rule reads is kept for it alone, whatever else
        // runs at once (#406).
        let _table = measured::provider::RuleTable::enter();
        // A rule reads the outcomes of the rules it reads, finished before
        // it started.
        let mut services = self.services.clone();
        let gates = plan.gates.get(&rule_id).map_or(&[][..], Vec::as_slice);
        let gate = start.outcomes.gate(gates);
        services.replace(start.outcomes);
        let clock = runtime.timings.then(timing::RuleClock::start);
        let context = RuleContext {
            project: self.project,
            services: &services,
        };
        let (evaluation, record) = match gate {
            rule_outcomes::Gate::Closed => {
                let summary = (runtime.summaries && reported)
                    .then(|| timed(RuleSummary::skipped(rule_id.clone()), clock));
                return Finished {
                    record: RuleRecord::skipped(),
                    spent: 0,
                    tried: false,
                    output: RuleOutput::of(
                        rule_id,
                        reported,
                        past.is_none(),
                        CapabilityEvaluation::default(),
                        summary,
                    ),
                };
            }
            rule_outcomes::Gate::Undecided(why) => {
                let record = RuleRecord::undecided(&why);
                (
                    CapabilityEvaluation::not_evaluated(
                        NotEvaluatedReason::IncompleteEvidence,
                        why,
                    ),
                    record,
                )
            }
            rule_outcomes::Gate::Open => {
                let judge = |context: &RuleContext<'_>| {
                    let evaluation =
                        runtime.evaluate(context, capability, rule, plan.refinements.get(&rule_id));
                    let selection = refiner
                        .filter(|_| plan.recorded.contains(&rule_id))
                        .map(|refiner| rule_outcomes::selection(refiner.as_ref(), context, rule));
                    (evaluation, selection)
                };
                let (mut evaluation, mut selection) = judge(&context);
                // Which subject a spent share refuses depends on the
                // order the threads spend it in: the rule is judged
                // again on one thread, its subjects in their order. A
                // rule refused by the backstop is not judged again.
                if budget.refused() && !self.parallelism.is_serial() && past != Some(true) {
                    drop((evaluation, selection));
                    drop(entered);
                    budget = Arc::new(expression::EvaluationBudget::within(share, limit));
                    entered = budget.enter();
                    let mut serial = services.clone();
                    serial.replace(Parallelism::SERIAL);
                    (evaluation, selection) = judge(&RuleContext {
                        project: self.project,
                        services: &serial,
                    });
                }
                let mut record = RuleRecord::of(&evaluation, selection);
                // A rule on a role nothing has, where the source may only
                // not say so, would read as a pass (#708). What it costs to
                // tell is the run's and not the rule's.
                let roles = context.services.get::<Arc<Roles>>();
                let refiner_of_roles = refiner.filter(|_| roles.is_some_and(|all| !all.is_empty()));
                let silences = refiner_of_roles.map_or_else(Vec::new, |refiner| {
                    let _own = Arc::new(expression::EvaluationBudget::within(limit, limit)).enter();
                    roles::silences(refiner.as_ref(), &context, rule, &evaluation)
                });
                for (source, why) in silences {
                    record.leave_open();
                    evaluation.push_source_not_evaluated(
                        source,
                        NotEvaluatedReason::IncompleteEvidence,
                        why,
                    );
                }
                // A class the source's release lacks selected nothing, said
                // once per source: the rule as a whole never passes, while
                // what it decided about each object stands (#512).
                for (source, why) in self.gaps.get(&rule_id).into_iter().flatten() {
                    record.leave_open();
                    evaluation.push_source_not_evaluated(
                        source.clone(),
                        NotEvaluatedReason::UnboundConcept,
                        why.clone(),
                    );
                }
                (evaluation, record)
            }
        };
        // What the rule spent, recording its selection for the rules
        // reading it included; its summary's count below is not.
        let spent = budget.spent();
        let tried = spent > 0 || budget.refused();
        if past == Some(true) && tried {
            let refusal = refusal(limit);
            return Finished {
                record: RuleRecord::of(&refusal, None),
                spent,
                tried,
                output: RuleOutput::refused(rule_id, reported, refusal, runtime.summaries),
            };
        }
        // The time is the rule's own: counting its selection for the
        // summary below is the host's diagnostic, not the rule's work.
        let timing = clock.map(timing::RuleClock::finish);
        if !reported {
            return Finished {
                record,
                spent,
                tried,
                output: RuleOutput::of(
                    rule_id,
                    reported,
                    past.is_none(),
                    CapabilityEvaluation::default(),
                    None,
                ),
            };
        }
        let summary = refiner.filter(|_| runtime.summaries).map(|refiner| {
            let summary = summarize(&rule_id, refiner.selected(&context, rule), &evaluation);
            match timing {
                Some(timing) => summary.with_timing(timing),
                None => summary,
            }
        });
        drop(entered);
        Finished {
            record,
            spent,
            tried,
            output: RuleOutput::of(rule_id, reported, past.is_none(), evaluation, summary),
        }
    }
}

/// One rule's reported outcomes, kept until the backstop has decided
/// whether it refuses the rule.
struct RuleOutput {
    rule: RuleId,
    reported: bool,
    /// Whether it ran before every rule ahead of it in plan order had.
    speculative: bool,
    findings: Vec<Finding>,
    tables: Vec<ReportTable>,
    not_evaluated: Vec<NotEvaluated>,
    summary: Option<RuleSummary>,
}

impl RuleOutput {
    /// What `rule` reported in `evaluation`.
    fn of(
        rule: RuleId,
        reported: bool,
        speculative: bool,
        mut evaluation: CapabilityEvaluation,
        summary: Option<RuleSummary>,
    ) -> Self {
        Self {
            findings: std::mem::take(&mut evaluation.findings),
            // The compiled rule is the table's identity, whatever the
            // capability named.
            tables: std::mem::take(&mut evaluation.tables)
                .into_iter()
                .map(|table| table.with_rule_id(rule.clone()))
                .collect(),
            not_evaluated: collapse_source_wide(&rule, evaluation.not_evaluated),
            rule,
            reported,
            speculative,
            summary,
        }
    }

    /// A rule the backstop refused, as `refusal` reports it, summarized
    /// where `summaries`.
    fn refused(
        rule: RuleId,
        reported: bool,
        refusal: CapabilityEvaluation,
        summaries: bool,
    ) -> Self {
        let summary = summaries.then(|| RuleSummary::new(rule.clone(), 0, (0, false), (0, true)));
        Self::of(rule, reported, false, refusal, summary)
    }
}

/// The run-wide backstop of the expression evaluation budget (#447): once
/// the rules before a rule in plan order (and what was evaluated before any
/// rule) spent more than the run's size, the rule is refused whole where
/// it would spend anything, or reads a rule refused so. Each rule's
/// spending is its own (its share, charged as if built), so which rules
/// the backstop refuses depends on the plan alone, never on the order the
/// rules ran in: a rule that ran before the rules ahead of it is refused
/// once they have.
struct Backstop {
    limit: u64,
    /// Each rule's place in plan order.
    ranks: BTreeMap<RuleId, usize>,
    /// What each rule in plan order spent and whether it tried to spend
    /// anything, once it ran.
    spent: Vec<Option<(u64, bool, Vec<RuleId>)>>,
    /// The rules in plan order that ran, from the first.
    known: usize,
    /// What was spent before the rules, and by the first `known` rules.
    total: u64,
    /// The rules refused, in plan order up to `known`.
    refused: BTreeSet<RuleId>,
    planned: Vec<RuleId>,
}

impl Backstop {
    fn new(
        limit: u64,
        planned: Option<&[RuleId]>,
        rules: &[CompiledRule],
        before_rules: u64,
    ) -> Self {
        let planned: Vec<RuleId> = planned.map_or_else(
            || rules.iter().map(|rule| rule.id.clone()).collect(),
            <[RuleId]>::to_vec,
        );
        Self {
            limit,
            ranks: planned
                .iter()
                .enumerate()
                .map(|(rank, rule)| (rule.clone(), rank))
                .collect(),
            spent: std::iter::repeat_with(|| None)
                .take(planned.len())
                .collect(),
            known: 0,
            total: before_rules,
            refused: BTreeSet::new(),
            planned,
        }
    }

    /// Whether `rule` is past the backstop: `None` while a rule before it
    /// in plan order is still to run.
    fn past(&self, rule: &RuleId) -> Option<bool> {
        let rank = *self.ranks.get(rule)?;
        (self.known >= rank).then_some(self.total > self.limit)
    }

    /// Whether any of `reads` was refused.
    fn reads_refused(&self, reads: Option<&BTreeSet<RuleId>>) -> bool {
        reads.is_some_and(|reads| reads.iter().any(|read| self.refused.contains(read)))
    }

    /// Records that `rule` spent `spent` (`tried`: anything at all) and
    /// reads `reads`.
    fn done(&mut self, rule: &RuleId, spent: u64, tried: bool, reads: Option<&BTreeSet<RuleId>>) {
        let Some(&rank) = self.ranks.get(rule) else {
            return;
        };
        let reads = reads.map_or_else(Vec::new, |reads| reads.iter().cloned().collect());
        self.spent[rank] = Some((spent, tried, reads));
        // Every rule a rule reads is before it in plan order, so whether
        // it reads a refused one is known once the rules before it ran.
        while let Some(Some((spent, tried, reads))) = self.spent.get(self.known) {
            let refused = self.total > self.limit
                && (*tried || reads.iter().any(|read| self.refused.contains(read)));
            if refused {
                self.refused.insert(self.planned[self.known].clone());
            } else {
                self.total = self.total.saturating_add(*spent);
            }
            self.known += 1;
        }
    }

    /// Whether the backstop refuses `rule`, once every rule ran.
    fn refuses(&self, rule: &RuleId) -> bool {
        self.refused.contains(rule)
    }

    /// What a refused rule reports: one project-wide outcome.
    fn refusal(&self) -> CapabilityEvaluation {
        refusal(self.limit)
    }
}

/// What a rule the backstop refuses reports under an expression evaluation
/// budget of `limit` nodes: one project-wide outcome.
fn refusal(limit: u64) -> CapabilityEvaluation {
    CapabilityEvaluation::not_evaluated(
        NotEvaluatedReason::ResourceLimit,
        message!(
            "the rules before it spent the run's expression evaluation budget of {limit} nodes",
            limit
        ),
    )
}

/// The session's project less its superseded objects, `None` when it
/// declares none (#390).
fn evaluated_project(session: &EvidenceSession) -> Option<Project> {
    if session.superseded().len() == 0 {
        return None;
    }
    let superseded: BTreeSet<&ObjectId> = session.superseded().map(|entry| &entry.object).collect();
    Some(session.project().without(&superseded))
}

/// Names the superseding object wherever an outcome still names a
/// superseded one (#390).
///
/// Rules select subjects and counterparts from the evaluated project, so
/// none names a superseded object; a host service searching every body it
/// holds (a guard's barriers, a space's bounding elements when a rule
/// names none) may still find one. It is the same body as the object
/// superseding it, which is named instead, once.
fn redirect_superseded(report: &mut Report) {
    let by: BTreeMap<&ObjectId, &ObjectId> = report
        .superseded
        .iter()
        .map(|entry| (&entry.object, &entry.by))
        .collect();
    let redirect = |scope: &mut Scope| {
        if let Scope::Object(object) = scope
            && let Some(superseding) = by.get(object)
        {
            *object = (*superseding).clone();
        }
    };
    for finding in &mut report.findings {
        redirect(&mut finding.scope);
        if finding.related.iter().any(|object| by.contains_key(object)) {
            let mut related = Vec::with_capacity(finding.related.len());
            for object in &finding.related {
                let object = by.get(object).map_or(object, |superseding| *superseding);
                if !related.contains(object) && finding.scope.object() != Some(object) {
                    related.push(object.clone());
                }
            }
            finding.related = related;
        }
    }
    for outcome in &mut report.not_evaluated {
        redirect(&mut outcome.scope);
    }
}

/// `summary` with the time its clock measured, if one ran.
fn timed(summary: RuleSummary, clock: Option<timing::RuleClock>) -> RuleSummary {
    match clock {
        Some(clock) => summary.with_timing(clock.finish()),
        None => summary,
    }
}

/// A rule a [`RuleObserver`] was told started; it is told the rule
/// finished when this is dropped, on every path out of the rule.
struct Observed<'a> {
    observer: &'a RuleObserver,
    rule: RuleId,
}

impl<'a> Observed<'a> {
    fn start(observer: &'a RuleObserver, rule: &RuleId) -> Self {
        observer(rule, RuleProgress::Started);
        Self {
            observer,
            rule: rule.clone(),
        }
    }
}

impl Drop for Observed<'_> {
    fn drop(&mut self) {
        (self.observer)(&self.rule, RuleProgress::Finished);
    }
}

/// The resource objects the outcomes name, sorted by identity.
fn named_resources(
    findings: &[Finding],
    not_evaluated: &[NotEvaluated],
    tables: &[ReportTable],
    services: &ServiceRegistry,
) -> Vec<axioval_ir::Object> {
    let Some(resources) = services
        .get::<ResourceObjects>()
        .filter(|resources| !resources.is_empty())
    else {
        return Vec::new();
    };
    let mut named: BTreeSet<&ObjectId> = BTreeSet::new();
    for finding in findings {
        named.extend(finding.object_id());
        named.extend(&finding.related);
    }
    named.extend(not_evaluated.iter().filter_map(NotEvaluated::object_id));
    named.extend(
        tables
            .iter()
            .flat_map(|table| table.rows().iter().filter_map(|row| row.scope().object())),
    );
    named
        .into_iter()
        .filter_map(|id| resources.object(id).cloned())
        .collect()
}

/// The plan's relations and the pairs the host supplied, by relation id.
type RelationInputs<'a> = (
    &'a [schema::RelationDefinition],
    &'a BTreeMap<String, SuppliedPairs>,
);

/// Installs the run's derived properties over the host's resolver: the
/// classes of the plan's classifications, then its groups, derived after
/// the classes their members and keys may read and installed beside the
/// host's services.
fn derive_before_rules(
    refiner: Option<&dyn OutcomeRefiner>,
    project: &Project,
    services: &mut ServiceRegistry,
    (classifications, groupings, relations): (
        &[schema::ClassificationDefinition],
        &[schema::GroupingDefinition],
        RelationInputs<'_>,
    ),
    type_systems: &roles::TypeSystems,
) {
    let host = services.get::<PropertyResolutionServiceHandle>().cloned();
    let mut classes = Arc::<Classifications>::default();
    let roles = services
        .get::<Arc<Roles>>()
        .filter(|roles| !roles.is_empty())
        .cloned();
    if (classifications.is_empty() || roles.is_some())
        && let Some(host) = &host
    {
        derived::install(
            services,
            Some(host),
            Arc::default(),
            Arc::default(),
            project,
        );
    }
    if let Some(roles) = roles {
        roles.derive(refiner, project, services, type_systems);
    }
    if let Some(refiner) = refiner.filter(|_| !classifications.is_empty()) {
        classes =
            derive_classifications(refiner, project, (services, host.as_ref()), classifications);
    }
    if let Some(refiner) = refiner.filter(|_| !groupings.is_empty()) {
        let groups = Arc::new(groupings::derive_all(refiner, project, services, groupings));
        groupings::install(services, &groups);
        derived::install(services, host.as_ref(), classes, groups, project);
    }
    // Relations read classes and groups, never one another.
    if let Some(refiner) = refiner.filter(|_| !relations.0.is_empty()) {
        let relations = Arc::new(relations::derive_all(refiner, project, services, relations));
        relations::install(services, &relations);
    }
}

/// Classifies every object by each of `definitions`, in order, and installs
/// the run's property resolver answering the classification set: each
/// classification's rows read the ones derived before it.
fn derive_classifications(
    refiner: &dyn OutcomeRefiner,
    project: &Project,
    (services, host): (
        &mut ServiceRegistry,
        Option<&PropertyResolutionServiceHandle>,
    ),
    definitions: &[schema::ClassificationDefinition],
) -> Arc<Classifications> {
    let mut derived = Classifications::default();
    for definition in definitions {
        derived::install(
            services,
            host,
            Arc::new(derived.clone()),
            Arc::default(),
            project,
        );
        let context = RuleContext { project, services };
        derived.classify(refiner, &context, definition);
    }
    let derived = Arc::new(derived);
    derived::install(services, host, derived.clone(), Arc::default(), project);
    derived
}

/// The report of every rule's outcomes, each part in its deterministic
/// order, with the resource objects of `services` they name; a rule
/// reporting one table name twice fails the run.
fn assemble(
    mut findings: Vec<Finding>,
    mut not_evaluated: Vec<NotEvaluated>,
    mut tables: Vec<ReportTable>,
    mut summaries: Vec<RuleSummary>,
    services: &ServiceRegistry,
) -> Result<Report, EngineError> {
    findings.sort_by(|a, b| {
        a.rule_id
            .cmp(&b.rule_id)
            // Project, then sources, then objects, each by identity.
            .then_with(|| a.scope.cmp(&b.scope))
            .then_with(|| a.message.cmp(&b.message))
    });
    not_evaluated.sort();
    tables.sort_by(|a, b| (a.rule_id(), a.name()).cmp(&(b.rule_id(), b.name())));
    if let Some(pair) = tables
        .windows(2)
        .find(|pair| (pair[0].rule_id(), pair[0].name()) == (pair[1].rule_id(), pair[1].name()))
    {
        return Err(EngineError::DuplicateReportTable {
            rule: pair[0].rule_id().to_string(),
            table: pair[0].name().to_owned(),
        });
    }
    summaries.sort();
    Ok(Report {
        resources: named_resources(&findings, &not_evaluated, &tables, services),
        stale_decisions: Vec::new(),
        roles: Vec::new(),
        without_role: Vec::new(),
        superseded: Vec::new(),
        findings,
        not_evaluated,
        tables,
        rules: summaries,
    })
}
