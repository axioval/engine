//! Built-in property capability tests against canonical schema fixtures.
#![allow(missing_docs)]

use std::{collections::BTreeMap, sync::Arc};

use axioval_engine::{
    CapabilityRegistry, CompiledRule, CompletePropertyAbsenceEvidence, EvidenceSession,
    PropertyRequest, PropertyResolution, PropertyResolutionError, PropertyResolutionService,
    PropertyResolutionServiceHandle, ResolvedProperty, RuleCapability, RuleContext, Runtime,
    ServiceRegistry, SourceSnapshot, compile,
};
use axioval_ir::contract::{
    ComparisonOperator, ParameterValue, RuleApplicability, Selector, Severity as RuleSeverity,
};
use axioval_ir::{
    DefinitionPackage, Evidence, Object, ObjectId, Project, Property, PropertyValue, RuleId,
    RuleSetPackage, SourceId,
};
use axioval_rules::{
    BooleanPropertyEquals, PropertyDataType, PropertyPredicate, PropertyRequired, register_builtins,
};

fn packages() -> (DefinitionPackage, RuleSetPackage) {
    (
        serde_json::from_str(include_str!(
            "../../../../fixtures/schema-v0.1.0/definitions.json"
        ))
        .unwrap(),
        serde_json::from_str(include_str!(
            "../../../../fixtures/schema-v0.1.0/ruleset.json"
        ))
        .unwrap(),
    )
}
fn source() -> SourceId {
    SourceId::new("cad", "native-model").unwrap()
}
fn object() -> Object {
    Object::new(
        ObjectId::new(source(), "wall-1").unwrap(),
        "axioval:example.ifc.wall",
    )
}
fn exact_property(set: &str, name: &str, value: PropertyValue) -> Property {
    Property::new(set, name, value)
        .unwrap()
        .with_evidence(Evidence::exact(source(), format!("native {set}.{name}")))
}

struct ExactProperties(Vec<Property>, Vec<SourceSnapshot>);
impl PropertyResolutionService for ExactProperties {
    fn source_snapshots(&self) -> &[SourceSnapshot] {
        &self.1
    }
    fn resolve(
        &self,
        request: &PropertyRequest,
    ) -> Result<PropertyResolution, PropertyResolutionError> {
        if request.object_id() != &object().id {
            return Err(PropertyResolutionError::Unavailable(
                "object is outside the exact fixture".into(),
            ));
        }
        if let Some(property) = self.0.iter().find(|property| {
            property.name == request.property()
                && request
                    .property_set()
                    .is_none_or(|set| property.property_set == set)
        }) {
            return Ok(PropertyResolution::Present(ResolvedProperty::try_new(
                request.clone(),
                property.clone(),
            )?));
        }
        Ok(PropertyResolution::Absent(
            CompletePropertyAbsenceEvidence::try_new(
                request.clone(),
                Evidence::exact(source(), "complete native property table"),
            )
            .unwrap(),
        ))
    }
}

/// The type system the canonical fixture's concepts are named in.
///
/// The fixture's wall concept is named in IFC4.3; its property and set use the
/// MCS examples namespace. A source binds concepts only when it declares the
/// type system, so the fixture objects use the examples names throughout and
/// this test source declares that namespace.
const EXAMPLES: &str = "https://github.com/axioval/mcs/tree/main/examples";
/// A second catalogued property, used as a property-selector trigger.
const TRIGGER: &str = "axioval:example.ifc.trigger";
const TRIGGER_SET: &str = "axioval:example.ifc.pset-trigger";

/// Adds the examples-namespace name for every fixture concept that lacks one,
/// so one declared type system binds the whole ruleset.
fn with_examples_names(mut definitions: DefinitionPackage) -> DefinitionPackage {
    let mut trigger = definitions.properties["axioval:example.ifc.reference"].clone();
    trigger.id = TRIGGER.into();
    trigger.value_kind = axioval_ir::contract::PropertyValueKind::Boolean;
    trigger.external_names.clear();
    definitions.properties.insert(TRIGGER.into(), trigger);
    let mut trigger_set = definitions.property_sets["axioval:example.ifc.pset-wall-common"].clone();
    trigger_set.id = TRIGGER_SET.into();
    trigger_set.external_names.clear();
    definitions
        .property_sets
        .insert(TRIGGER_SET.into(), trigger_set);
    let name = |id: &str| axioval_ir::contract::ExternalName {
        type_system: EXAMPLES.into(),
        name: id.into(),
    };
    for (id, concept) in &mut definitions.object_types {
        if !concept
            .external_names
            .iter()
            .any(|n| n.type_system == EXAMPLES)
        {
            concept.external_names.push(name(id));
        }
    }
    for (id, concept) in &mut definitions.properties {
        if !concept
            .external_names
            .iter()
            .any(|n| n.type_system == EXAMPLES)
        {
            concept.external_names.push(name(id));
        }
    }
    for (id, concept) in &mut definitions.property_sets {
        if !concept
            .external_names
            .iter()
            .any(|n| n.type_system == EXAMPLES)
        {
            concept.external_names.push(name(id));
        }
    }
    definitions
}

/// Flattens the MCS target-group applicability to its one selector.
///
/// The minimal example names a single `walls` group. This harness exercises
/// property capabilities, not group semantics, so it evaluates that group's
/// selector directly; group handling has its own tests.
fn flat(mut rules: RuleSetPackage) -> RuleSetPackage {
    let rule = &mut rules.root.rules[0];
    if let RuleApplicability::Groups(groups) = &rule.applicability {
        let selector = groups.groups["walls"].selector.clone();
        rule.applicability = RuleApplicability::Selector(selector);
    }
    rule.requirements.clear();
    rules
}

fn run(
    project: &Project,
    definitions: DefinitionPackage,
    rules: &RuleSetPackage,
    properties: Option<Vec<Property>>,
) -> axioval_ir::Report {
    let registry = register_builtins(CapabilityRegistry::new()).unwrap();
    let rules = flat(rules.clone());
    let plan = compile(&registry, &[with_examples_names(definitions)], &rules).unwrap();
    let snapshot = SourceSnapshot::try_new(source(), "r1", "sha256:fixture")
        .unwrap()
        .with_type_system(EXAMPLES)
        .unwrap();
    let mut session = EvidenceSession::try_new(project.clone(), [snapshot.clone()]).unwrap();
    if let Some(properties) = properties {
        session = session
            .with_service(PropertyResolutionServiceHandle::new(Arc::new(
                ExactProperties(properties, vec![snapshot]),
            )))
            .unwrap();
    }
    Runtime::new(registry).run_session(&session, plan).unwrap()
}

#[test]
fn missing_property_service_is_not_a_false_violation_or_pass() {
    let (definitions, rules) = packages();
    let report = run(
        &Project::new(vec![object()]).unwrap(),
        definitions,
        &rules,
        None,
    );
    assert!(report.findings().is_empty());
    assert_eq!(report.not_evaluated().len(), 1);
    assert_eq!(
        report.not_evaluated()[0].reason,
        axioval_ir::NotEvaluatedReason::MissingService
    );
}

#[test]
fn exact_property_absence_reports_a_violation_with_proof() {
    let (definitions, rules) = packages();
    let report = run(
        &Project::new(vec![object()]).unwrap(),
        definitions,
        &rules,
        Some(vec![]),
    );
    assert_eq!(report.findings().len(), 1);
    assert_eq!(
        report.findings()[0].evidence[0].locator,
        "complete native property table"
    );
    assert!(report.not_evaluated().is_empty());
}

#[test]
fn property_exists_accepts_exact_non_ifc_source_evidence() {
    let (definitions, rules) = packages();
    let property = exact_property(
        "axioval:example.ifc.pset-wall-common",
        "axioval:example.ifc.reference",
        PropertyValue::String("EI60".into()),
    );
    let project = Project::new(vec![object().with_property(property.clone())]).unwrap();
    let report = run(&project, definitions, &rules, Some(vec![property]));
    assert!(report.findings().is_empty());
    assert!(report.not_evaluated().is_empty());
}

fn required_property(value: Option<PropertyValue>) -> axioval_engine::CapabilityEvaluation {
    let property = value.map(|value| exact_property("Pset.Required", "Code", value));
    let project = Project::new(vec![match &property {
        Some(property) => object().with_property(property.clone()),
        None => object(),
    }])
    .unwrap();
    let mut services = ServiceRegistry::new();
    services
        .register(PropertyResolutionServiceHandle::new(Arc::new(
            ExactProperties(property.into_iter().collect(), vec![]),
        )))
        .unwrap();
    let rule = CompiledRule {
        id: RuleId::new("required").unwrap(),
        capability: "axioval:capability.property-required".into(),
        severity: RuleSeverity::Warning,
        selector: Selector::All,
        parameters: BTreeMap::from([(
            "property".into(),
            ParameterValue::PropertyReference {
                property_set: Some("Pset.Required".into()),
                property: "Code".into(),
            },
        )]),
    };
    PropertyRequired.evaluate(
        &RuleContext {
            project: &project,
            services: &services,
        },
        &rule,
    )
}

#[test]
fn required_property_rejects_exact_absence_null_and_blank_text() {
    for value in [
        None,
        Some(PropertyValue::Null),
        Some(PropertyValue::String("  \t".into())),
    ] {
        let evaluation = required_property(value);
        assert_eq!(evaluation.findings().len(), 1);
        assert!(evaluation.not_evaluated_outcomes().is_empty());
        assert!(
            evaluation.findings()[0]
                .message
                .contains("missing required property Pset.Required.Code")
        );
        assert!(!evaluation.findings()[0].evidence.is_empty());
    }
}

#[test]
fn required_property_accepts_nonblank_and_nontext_values() {
    for value in [
        PropertyValue::String(" A ".into()),
        PropertyValue::Boolean(false),
        PropertyValue::Integer(0),
    ] {
        let evaluation = required_property(Some(value));
        assert!(evaluation.findings().is_empty());
        assert!(evaluation.not_evaluated_outcomes().is_empty());
    }
}

#[test]
fn required_property_compiles_from_a_declarative_definition() {
    let (mut definitions, rules) = packages();
    let definition = definitions
        .definitions
        .get_mut("axioval:example.property-exists")
        .unwrap();
    definition.capability = "axioval:capability.property-required".into();
    let blank = exact_property(
        "axioval:example.ifc.pset-wall-common",
        "axioval:example.ifc.reference",
        PropertyValue::String(" ".into()),
    );
    let project = Project::new(vec![object().with_property(blank.clone())]).unwrap();
    let report = run(&project, definitions, &rules, Some(vec![blank]));
    assert_eq!(report.findings().len(), 1);
    assert!(report.not_evaluated().is_empty());
}

#[test]
fn property_applicability_uses_exact_resolution_without_silent_skip() {
    let (definitions, mut rules) = packages();
    rules.root.rules[0].applicability = RuleApplicability::Selector(Selector::Property {
        property_set: Some(TRIGGER_SET.into()),
        property: TRIGGER.into(),
        operator: ComparisonOperator::Exists,
        value: None,
        case_sensitive: true,
        trim: false,
        quantifier: None,
        precision: None,
    });
    let trigger = exact_property(TRIGGER_SET, TRIGGER, PropertyValue::Boolean(true));
    let project = Project::new(vec![object().with_property(trigger.clone())]).unwrap();
    let report = run(&project, definitions, &rules, Some(vec![trigger]));
    assert_eq!(report.findings().len(), 1);
    assert!(report.not_evaluated().is_empty());
}

#[test]
fn property_applicability_without_service_is_explicitly_not_evaluated() {
    let (definitions, mut rules) = packages();
    rules.root.rules[0].applicability = RuleApplicability::Selector(Selector::Property {
        property_set: Some(TRIGGER_SET.into()),
        property: TRIGGER.into(),
        operator: ComparisonOperator::Exists,
        value: None,
        case_sensitive: true,
        trim: false,
        quantifier: None,
        precision: None,
    });
    let report = run(
        &Project::new(vec![object()]).unwrap(),
        definitions,
        &rules,
        None,
    );
    assert!(report.findings().is_empty());
    assert_eq!(report.not_evaluated().len(), 1);
}

#[test]
fn a_comparison_that_can_never_be_decided_is_refused_with_its_package() {
    let (definitions, mut rules) = packages();
    let definitions = with_examples_names(definitions);
    let selector = |operator, value, case_sensitive| Selector::Property {
        property_set: Some(TRIGGER_SET.into()),
        property: TRIGGER.into(),
        operator,
        value,
        case_sensitive,
        trim: false,
        quantifier: None,
        precision: None,
    };
    let text = |value: &str| ParameterValue::String {
        value: value.into(),
    };
    for (selector, reason) in [
        (
            selector(
                ComparisonOperator::Exists,
                Some(ParameterValue::Boolean { value: true }),
                true,
            ),
            "the exists operator must not have a value",
        ),
        (
            selector(ComparisonOperator::Equals, None, true),
            "comparison has no expected value",
        ),
        (
            selector(ComparisonOperator::Like, Some(text("a*")), true),
            "`like` compares texts, and the property states none",
        ),
        (
            selector(ComparisonOperator::Equals, Some(text("yes")), true),
            "the property states a truth, not a text",
        ),
        (
            selector(
                ComparisonOperator::Equals,
                Some(ParameterValue::Boolean { value: true }),
                false,
            ),
            "`caseSensitive` and `trim` apply to text comparisons only",
        ),
    ] {
        rules.root.rules[0].applicability = RuleApplicability::Selector(selector);
        let registry = register_builtins(CapabilityRegistry::new()).unwrap();
        let refused = compile(&registry, std::slice::from_ref(&definitions), &rules)
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(refused.contains(reason), "{refused:?} lacks {reason:?}");
    }
}

#[test]
fn info_severity_is_preserved_in_exact_absence_finding() {
    let (definitions, mut rules) = packages();
    rules.root.rules[0].severity = RuleSeverity::Info;
    let report = run(
        &Project::new(vec![object()]).unwrap(),
        definitions,
        &rules,
        Some(vec![]),
    );
    assert_eq!(report.findings()[0].severity, axioval_ir::Severity::Info);
}

fn predicate(actual: i64, operator: &str, expected: i64) -> axioval_engine::CapabilityEvaluation {
    let property = exact_property("Pset.Counter", "Count", PropertyValue::Integer(actual));
    let project = Project::new(vec![object().with_property(property.clone())]).unwrap();
    let mut services = ServiceRegistry::new();
    services
        .register(PropertyResolutionServiceHandle::new(Arc::new(
            ExactProperties(vec![property], vec![]),
        )))
        .unwrap();
    let rule = CompiledRule {
        id: RuleId::new("predicate").unwrap(),
        capability: "axioval:capability.property-predicate".into(),
        severity: RuleSeverity::Error,
        selector: Selector::All,
        parameters: BTreeMap::from([
            (
                "property_set".into(),
                ParameterValue::String {
                    value: "Pset.Counter".into(),
                },
            ),
            (
                "property".into(),
                ParameterValue::String {
                    value: "Count".into(),
                },
            ),
            (
                "operator".into(),
                ParameterValue::String {
                    value: operator.into(),
                },
            ),
            ("value".into(), ParameterValue::Integer { value: expected }),
        ]),
    };
    let context = RuleContext {
        project: &project,
        services: &services,
    };
    let template = PropertyPredicate.evaluate(&context, &rule);
    let reference = axioval_rules::reference::PropertyPredicate.evaluate(&context, &rule);
    // `property-predicate` runs as a template: hold it to the
    // implementation it replaced under the whole outside contract.
    let parity = axioval_rules::parity::Parity::contract().compare(
        (
            "property-predicate",
            &axioval_rules::parity::Observations::of_evaluation(&reference),
        ),
        (
            "template",
            &axioval_rules::parity::Observations::of_evaluation(&template),
        ),
    );
    assert!(parity.holds(), "{}", parity.diff());
    template
}

#[test]
fn integer_predicate_uses_the_declared_operator() {
    let passing = predicate(5, "greater_or_equal", 5);
    assert!(passing.findings().is_empty());
    assert!(passing.not_evaluated_outcomes().is_empty());

    let failing = predicate(4, "greater_or_equal", 5);
    assert_eq!(failing.findings().len(), 1);
    assert!(failing.not_evaluated_outcomes().is_empty());
}

#[test]
fn integer_not_equal_retains_evidence_for_equal_value_violation() {
    let passing = predicate(4, "not_equal", 5);
    assert!(passing.findings().is_empty());
    assert!(passing.not_evaluated_outcomes().is_empty());

    let failing = predicate(5, "not_equal", 5);
    assert_eq!(failing.findings().len(), 1);
    assert!(!failing.findings()[0].evidence.is_empty());
    assert!(failing.not_evaluated_outcomes().is_empty());
}

#[test]
fn unsupported_integer_predicate_operator_is_not_evaluated() {
    let evaluation = predicate(5, "approximately", 5);
    assert!(evaluation.findings().is_empty());
    assert_eq!(evaluation.not_evaluated_outcomes().len(), 1);
    assert_eq!(
        evaluation.not_evaluated_outcomes()[0].reason(),
        &axioval_ir::NotEvaluatedReason::InvalidDeclaration
    );
}
fn boolean_equals(
    actual: Option<bool>,
    with_service: bool,
) -> axioval_engine::CapabilityEvaluation {
    let property = actual.map(|value| {
        exact_property(
            "Pset_DoorCommon",
            "HandicapAccessible",
            PropertyValue::Boolean(value),
        )
    });
    let project = Project::new(vec![
        property
            .as_ref()
            .map_or_else(object, |value| object().with_property(value.clone())),
    ])
    .unwrap();
    let mut services = ServiceRegistry::new();
    if with_service {
        services
            .register(PropertyResolutionServiceHandle::new(Arc::new(
                ExactProperties(property.into_iter().collect(), vec![]),
            )))
            .unwrap();
    }
    let rule = CompiledRule {
        id: RuleId::new("boolean-equals").unwrap(),
        capability: "axioval:capability.property-value-equals".into(),
        severity: RuleSeverity::Error,
        selector: Selector::All,
        parameters: BTreeMap::from([
            (
                "property".into(),
                ParameterValue::PropertyReference {
                    property: "HandicapAccessible".into(),
                    property_set: Some("Pset_DoorCommon".into()),
                },
            ),
            ("expected".into(), ParameterValue::Boolean { value: true }),
        ]),
    };
    BooleanPropertyEquals.evaluate(
        &RuleContext {
            project: &project,
            services: &services,
        },
        &rule,
    )
}

#[test]
fn boolean_property_equals_uses_exact_values_and_absence() {
    let passing = boolean_equals(Some(true), true);
    assert!(passing.findings().is_empty());
    assert!(passing.not_evaluated_outcomes().is_empty());
    let false_value = boolean_equals(Some(false), true);
    assert_eq!(false_value.findings().len(), 1);
    let absent = boolean_equals(None, true);
    assert_eq!(absent.findings().len(), 1);
    assert_eq!(
        absent.findings()[0].evidence[0].locator,
        "complete native property table"
    );
}

#[test]
fn boolean_property_equals_without_service_is_not_evaluated() {
    let outcome = boolean_equals(Some(true), false);
    assert!(outcome.findings().is_empty());
    assert_eq!(outcome.not_evaluated_outcomes().len(), 1);
    assert_eq!(
        outcome.not_evaluated_outcomes()[0].reason(),
        &axioval_ir::NotEvaluatedReason::MissingService
    );
}

fn typed_property(
    value: Option<PropertyValue>,
    declared: Option<&str>,
    expected: &str,
) -> axioval_engine::CapabilityEvaluation {
    let property = value.map(|value| {
        let property = exact_property("Pset.Typed", "Code", value);
        match declared {
            Some(data_type) => property.with_data_type(data_type).unwrap(),
            None => property,
        }
    });
    typed_evaluation(property, expected)
}

fn typed_evaluation(
    property: Option<axioval_ir::Property>,
    expected: &str,
) -> axioval_engine::CapabilityEvaluation {
    let project = Project::new(vec![object()]).unwrap();
    let mut services = ServiceRegistry::new();
    services
        .register(PropertyResolutionServiceHandle::new(Arc::new(
            ExactProperties(property.into_iter().collect(), vec![]),
        )))
        .unwrap();
    let rule = CompiledRule {
        id: RuleId::new("typed").unwrap(),
        capability: "axioval:capability.property-data-type".into(),
        severity: RuleSeverity::Error,
        selector: Selector::All,
        parameters: BTreeMap::from([
            (
                "property".into(),
                ParameterValue::PropertyReference {
                    property_set: Some("Pset.Typed".into()),
                    property: "Code".into(),
                },
            ),
            (
                "data_type".into(),
                ParameterValue::String {
                    value: expected.into(),
                },
            ),
        ]),
    };
    PropertyDataType.evaluate(
        &RuleContext {
            project: &project,
            services: &services,
        },
        &rule,
    )
}

#[test]
fn data_type_accepts_a_non_empty_value_of_the_declared_type() {
    for (value, declared) in [
        (PropertyValue::String("EI 90".into()), "IFCLABEL"),
        (PropertyValue::Boolean(false), "IFCBOOLEAN"),
        // STEP type names are case-insensitive.
        (PropertyValue::Integer(0), "IfcInteger"),
    ] {
        let expected = declared.to_ascii_uppercase();
        let evaluation = typed_property(Some(value), Some(declared), &expected);
        assert!(evaluation.findings().is_empty(), "{declared}");
        assert!(evaluation.not_evaluated_outcomes().is_empty(), "{declared}");
    }
}

#[test]
fn data_type_rejects_absence_emptiness_and_another_type() {
    for (value, declared, message) in [
        (None, None, "missing required property Pset.Typed.Code"),
        (
            Some(PropertyValue::Null),
            None,
            "missing required property Pset.Typed.Code",
        ),
        (
            Some(PropertyValue::String(" ".into())),
            Some("IFCLABEL"),
            "missing required property Pset.Typed.Code",
        ),
        (
            Some(PropertyValue::String("x".into())),
            Some("IFCTEXT"),
            "property Pset.Typed.Code is IFCTEXT, not IFCLABEL",
        ),
    ] {
        let evaluation = typed_property(value, declared, "IFCLABEL");
        assert_eq!(evaluation.findings().len(), 1, "{message}");
        assert_eq!(evaluation.findings()[0].message, message);
        assert!(!evaluation.findings()[0].evidence.is_empty(), "{message}");
        assert!(evaluation.not_evaluated_outcomes().is_empty(), "{message}");
    }
}

#[test]
fn an_unreported_data_type_is_not_evaluated_never_matched() {
    let evaluation = typed_property(Some(PropertyValue::String("x".into())), None, "IFCLABEL");
    assert!(evaluation.findings().is_empty());
    assert_eq!(evaluation.not_evaluated_outcomes().len(), 1);
}

#[test]
fn a_table_whose_columns_differ_has_the_type_of_either_column() {
    let table = exact_property(
        "Pset.Typed",
        "Code",
        PropertyValue::Table(vec![axioval_ir::PropertyTableRow {
            defining: PropertyValue::String("X".into()),
            defined: PropertyValue::Integer(1),
        }]),
    )
    .with_column_types("IFCLABEL", "IFCINTEGER")
    .unwrap();
    for expected in ["IFCLABEL", "IFCINTEGER"] {
        let evaluation = typed_evaluation(Some(table.clone()), expected);
        assert!(evaluation.findings().is_empty(), "{expected}");
        assert!(evaluation.not_evaluated_outcomes().is_empty(), "{expected}");
    }
    let evaluation = typed_evaluation(Some(table), "IFCREAL");
    assert_eq!(evaluation.findings().len(), 1);
    assert_eq!(
        evaluation.findings()[0].message,
        "property Pset.Typed.Code has no column of type IFCREAL"
    );
}

#[test]
fn a_blank_data_type_parameter_is_an_invalid_declaration() {
    let evaluation = typed_property(
        Some(PropertyValue::String("x".into())),
        Some("IFCLABEL"),
        " ",
    );
    assert!(evaluation.findings().is_empty());
    assert_eq!(evaluation.not_evaluated_outcomes().len(), 1);
}
