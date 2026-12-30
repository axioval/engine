//! Trusted property capabilities over exact host-provided resolutions.

use axioval_engine::{
    CapabilityEvaluation, CompiledRule, NotEvaluatedReason, ParameterDescriptor, ParameterType,
    PropertyResolution, PropertyResolutionError, PropertyResolutionServiceHandle, RuleCapability,
    RuleContext,
};
use axioval_ir::contract::ParameterValue;
use axioval_ir::{Evidence, Finding, Object, PropertyValue, Severity};

use crate::selection::{bound_property_request, property_error, select_objects};
use crate::support::property_subject;

fn property_reference<'a>(
    rule: &'a CompiledRule,
    name: &str,
) -> Option<(Option<&'a str>, &'a str)> {
    match rule.parameters.get(name)? {
        ParameterValue::PropertyReference {
            property,
            property_set,
        } => Some((property_set.as_deref(), property)),
        _ => None,
    }
}

fn string<'a>(rule: &'a CompiledRule, name: &str) -> Option<&'a str> {
    match rule.parameters.get(name)? {
        ParameterValue::String { value }
        | ParameterValue::Enum { value }
        | ParameterValue::Reference { value } => Some(value),
        _ => None,
    }
}

fn finding(
    rule: &CompiledRule,
    object: &Object,
    message: String,
    evidence: Vec<Evidence>,
) -> Finding {
    Finding {
        comparison: None,
        explanation: None,
        wording: None,
        id: None,
        decision: None,
        rule_id: rule.id.clone(),
        scope: axioval_ir::Scope::Object(object.id.clone()),
        related: Vec::new(),
        severity: match rule.severity {
            axioval_ir::contract::Severity::Error => Severity::Error,
            axioval_ir::contract::Severity::Warning => Severity::Warning,
            axioval_ir::contract::Severity::Info => Severity::Info,
        },
        message,
        evidence,
        location: None,
        categories: Vec::new(),
    }
}

fn unavailable_selected(
    selected: &[&Object],
    reason: &NotEvaluatedReason,
    message: &str,
    mut evaluation: CapabilityEvaluation,
) -> CapabilityEvaluation {
    for object in selected {
        evaluation.push_object_not_evaluated(object.id.clone(), reason.clone(), message);
    }
    evaluation
}

fn resolve_error(
    evaluation: &mut CapabilityEvaluation,
    object: &Object,
    error: axioval_engine::PropertyResolutionError,
) {
    let (reason, message) = property_error(error);
    evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
}

/// Requires an exactly resolved property to be present.
pub struct PropertyExists;
impl RuleCapability for PropertyExists {
    /// Reads the model's semantics only; a selector or parameter naming a
    /// measured value or a derived relationship makes the plan's demand
    /// everything regardless (#410).
    fn geometry_reach(&self, _rule: &CompiledRule) -> axioval_engine::GeometryReach {
        axioval_engine::GeometryReach::None
    }

    fn id(&self) -> &'static str {
        "axioval:capability.property-exists"
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        vec![ParameterDescriptor::required(
            "property",
            ParameterType::PropertyReference,
        )]
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        let Some((set, name)) = property_reference(rule, "property") else {
            return CapabilityEvaluation::not_evaluated(
                NotEvaluatedReason::InvalidDeclaration,
                "property-exists has no valid property reference",
            );
        };
        let (selected, mut evaluation) = select_objects(context, &rule.selector);
        let Some(service) = context.services.get::<PropertyResolutionServiceHandle>() else {
            return unavailable_selected(
                &selected,
                &NotEvaluatedReason::MissingService,
                "property-resolution service is not registered",
                evaluation,
            );
        };
        for object in selected {
            let request = match bound_property_request(context, object, set, name) {
                Ok(request) => request,
                Err((reason, message)) => {
                    evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                    continue;
                }
            };
            let subject = property_subject(request.property_set(), request.property());
            match service.resolve(&request) {
                // An unreadable value is still a present property.
                Ok(PropertyResolution::Present(_))
                | Err(PropertyResolutionError::UnreadableValue(_)) => {}
                Ok(PropertyResolution::Absent(proof)) => evaluation.push_finding(finding(
                    rule,
                    object,
                    message!("missing exact {subject}", subject),
                    vec![proof.evidence().clone()],
                )),
                Err(error) => resolve_error(&mut evaluation, object, error),
            }
        }
        evaluation
    }
}

/// Requires an exactly resolved property to contain a non-empty semantic value.
///
/// Exact absence, `null`, and blank text are violations. Other exact typed
/// values satisfy the requirement, and so does a stated value the source
/// cannot read (`PropertyResolutionError::UnreadableValue`); adapter
/// failures remain not-evaluated.
pub struct PropertyRequired;
impl RuleCapability for PropertyRequired {
    /// Reads the model's semantics only; a selector or parameter naming a
    /// measured value or a derived relationship makes the plan's demand
    /// everything regardless (#410).
    fn geometry_reach(&self, _rule: &CompiledRule) -> axioval_engine::GeometryReach {
        axioval_engine::GeometryReach::None
    }

    fn id(&self) -> &'static str {
        "axioval:capability.property-required"
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        vec![ParameterDescriptor::required(
            "property",
            ParameterType::PropertyReference,
        )]
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        let Some((set, name)) = property_reference(rule, "property") else {
            return CapabilityEvaluation::not_evaluated(
                NotEvaluatedReason::InvalidDeclaration,
                "property-required has no valid property reference",
            );
        };
        let (selected, mut evaluation) = select_objects(context, &rule.selector);
        let Some(service) = context.services.get::<PropertyResolutionServiceHandle>() else {
            return unavailable_selected(
                &selected,
                &NotEvaluatedReason::MissingService,
                "property-resolution service is not registered",
                evaluation,
            );
        };
        for object in selected {
            let request = match bound_property_request(context, object, set, name) {
                Ok(request) => request,
                Err((reason, message)) => {
                    evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                    continue;
                }
            };
            let subject = property_subject(request.property_set(), request.property());
            match service.resolve(&request) {
                Ok(PropertyResolution::Present(resolved)) => {
                    if is_empty_value(&resolved.property().value) {
                        evaluation.push_finding(finding(
                            rule,
                            object,
                            message!("missing required {subject}", subject),
                            resolved.property().evidence.clone().into_iter().collect(),
                        ));
                    }
                }
                Ok(PropertyResolution::Absent(proof)) => evaluation.push_finding(finding(
                    rule,
                    object,
                    message!("missing required {subject}", subject),
                    vec![proof.evidence().clone()],
                )),
                // The source states a value it cannot read: one is there.
                Err(PropertyResolutionError::UnreadableValue(_)) => {}
                Err(error) => resolve_error(&mut evaluation, object, error),
            }
        }
        evaluation
    }
}

/// Whether a resolved value counts as empty for a required property.
fn is_empty_value(value: &PropertyValue) -> bool {
    matches!(value, PropertyValue::Null)
        || matches!(value, PropertyValue::String(text) if text.trim().is_empty())
}

/// Requires a non-empty property whose source-declared type is `data_type`.
///
/// Absence, `null` and blank text are violations as for `property-required`.
/// A present value of another declared type is a violation. A present value
/// whose type the source did not report is not evaluated: an unknown type is
/// never taken to match. A stated value the source cannot read but whose
/// declared type it states (`PropertyResolutionError::UnreadableValue`) is
/// judged by that type alone. Type names compare ASCII case-insensitively, since
/// STEP-based sources do not distinguish case.
pub struct PropertyDataType;
impl RuleCapability for PropertyDataType {
    /// Reads the model's semantics only; a selector or parameter naming a
    /// measured value or a derived relationship makes the plan's demand
    /// everything regardless (#410).
    fn geometry_reach(&self, _rule: &CompiledRule) -> axioval_engine::GeometryReach {
        axioval_engine::GeometryReach::None
    }

    fn id(&self) -> &'static str {
        "axioval:capability.property-data-type"
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        vec![
            ParameterDescriptor::required("property", ParameterType::PropertyReference),
            ParameterDescriptor::required("data_type", ParameterType::String),
        ]
    }

    #[allow(clippy::too_many_lines)]
    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        let (Some((set, name)), Some(expected)) = (
            property_reference(rule, "property"),
            string(rule, "data_type").filter(|value| !value.trim().is_empty()),
        ) else {
            return CapabilityEvaluation::not_evaluated(
                NotEvaluatedReason::InvalidDeclaration,
                "property-data-type parameters are invalid",
            );
        };
        let (selected, mut evaluation) = select_objects(context, &rule.selector);
        let Some(service) = context.services.get::<PropertyResolutionServiceHandle>() else {
            return unavailable_selected(
                &selected,
                &NotEvaluatedReason::MissingService,
                "property-resolution service is not registered",
                evaluation,
            );
        };
        for object in selected {
            let request = match bound_property_request(context, object, set, name) {
                Ok(request) => request,
                Err((reason, message)) => {
                    evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                    continue;
                }
            };
            let subject = property_subject(request.property_set(), request.property());
            match service.resolve(&request) {
                Ok(PropertyResolution::Present(resolved)) => {
                    let property = resolved.property();
                    let evidence = property.evidence.clone().into_iter().collect();
                    if is_empty_value(&property.value) {
                        evaluation.push_finding(finding(
                            rule,
                            object,
                            message!("missing required {subject}", subject),
                            evidence,
                        ));
                    } else if matches!(property.value, PropertyValue::Complex) {
                        // Present, but no value of any type.
                        evaluation.push_finding(finding(
                            rule,
                            object,
                            message!(
                                "{subject} is a complex property, not {expected}",
                                subject,
                                expected
                            ),
                            evidence,
                        ));
                    } else {
                        let cells = crate::property_value::typed_cells(property, expected);
                        match (property.data_type(), cells) {
                            (Some(actual), _) if actual.eq_ignore_ascii_case(expected) => {}
                            (Some(actual), _) => evaluation.push_finding(finding(
                                rule,
                                object,
                                message!(
                                    "{subject} is {actual}, not {expected}",
                                    subject,
                                    actual,
                                    expected
                                ),
                                evidence,
                            )),
                            // A table whose columns differ has the type of
                            // either column.
                            (None, Some(cells)) if !cells.is_empty() => {}
                            (None, Some(_)) => evaluation.push_finding(finding(
                                rule,
                                object,
                                message!(
                                    "{subject} has no column of type {expected}",
                                    subject,
                                    expected
                                ),
                                evidence,
                            )),
                            (None, None) => evaluation.push_object_not_evaluated(
                                object.id.clone(),
                                NotEvaluatedReason::IncompleteEvidence,
                                message!(
                                    "the source does not report the type of {subject}",
                                    subject
                                ),
                            ),
                        }
                    }
                }
                Ok(PropertyResolution::Absent(proof)) => evaluation.push_finding(finding(
                    rule,
                    object,
                    message!("missing required {subject}", subject),
                    vec![proof.evidence().clone()],
                )),
                // A stated value of an exactly declared type: the type
                // decides, whatever the value.
                Err(PropertyResolutionError::UnreadableValue(unreadable)) => {
                    let actual = unreadable.data_type();
                    if !actual.eq_ignore_ascii_case(expected) {
                        evaluation.push_finding(finding(
                            rule,
                            object,
                            message!(
                                "{subject} is {actual}, not {expected}",
                                subject,
                                actual,
                                expected
                            ),
                            vec![unreadable.evidence().clone()],
                        ));
                    }
                }
                Err(error) => resolve_error(&mut evaluation, object, error),
            }
        }
        evaluation
    }
}

fn boolean(rule: &CompiledRule, name: &str) -> Option<bool> {
    match rule.parameters.get(name)? {
        ParameterValue::Boolean { value } => Some(*value),
        _ => None,
    }
}

/// Compares an exactly resolved boolean property with a declarative value.
pub struct BooleanPropertyEquals;
impl RuleCapability for BooleanPropertyEquals {
    /// Reads the model's semantics only; a selector or parameter naming a
    /// measured value or a derived relationship makes the plan's demand
    /// everything regardless (#410).
    fn geometry_reach(&self, _rule: &CompiledRule) -> axioval_engine::GeometryReach {
        axioval_engine::GeometryReach::None
    }

    fn id(&self) -> &'static str {
        "axioval:capability.property-value-equals"
    }

    fn parameters(&self) -> Vec<ParameterDescriptor> {
        vec![
            ParameterDescriptor::required("property", ParameterType::PropertyReference),
            ParameterDescriptor::required("expected", ParameterType::Boolean),
        ]
    }

    fn evaluate(&self, context: &RuleContext<'_>, rule: &CompiledRule) -> CapabilityEvaluation {
        let (Some((set, name)), Some(expected)) = (
            property_reference(rule, "property"),
            boolean(rule, "expected"),
        ) else {
            return CapabilityEvaluation::not_evaluated(
                NotEvaluatedReason::InvalidDeclaration,
                "property-value-equals parameters are invalid",
            );
        };
        let (selected, mut evaluation) = select_objects(context, &rule.selector);
        let Some(service) = context.services.get::<PropertyResolutionServiceHandle>() else {
            return unavailable_selected(
                &selected,
                &NotEvaluatedReason::MissingService,
                "property-resolution service is not registered",
                evaluation,
            );
        };
        for object in selected {
            let request = match bound_property_request(context, object, set, name) {
                Ok(request) => request,
                Err((reason, message)) => {
                    evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                    continue;
                }
            };
            let subject = property_subject(request.property_set(), request.property());
            match service.resolve(&request) {
                Ok(PropertyResolution::Present(resolved)) => {
                    let property = resolved.property();
                    match &property.value {
                        PropertyValue::Boolean(actual) if *actual == expected => {}
                        // A complex property holds no value, so no boolean.
                        PropertyValue::Boolean(_) | PropertyValue::Complex => evaluation
                            .push_finding(finding(
                                rule,
                                object,
                                message!("{subject} does not equal {expected}", subject, expected),
                                property.evidence.clone().into_iter().collect(),
                            )),
                        _ => evaluation.push_object_not_evaluated(
                            object.id.clone(),
                            NotEvaluatedReason::InvalidEvidence,
                            message!("{subject} is not boolean", subject),
                        ),
                    }
                }
                Ok(PropertyResolution::Absent(proof)) => evaluation.push_finding(finding(
                    rule,
                    object,
                    message!("{subject} does not equal {expected}", subject, expected),
                    vec![proof.evidence().clone()],
                )),
                Err(error) => resolve_error(&mut evaluation, object, error),
            }
        }
        evaluation
    }
}
