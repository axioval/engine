//! The facet judge ([`axioval_engine::template::Decision::Facets`]): a
//! property's value against lexical constraints written as XML Schema
//! facets, cast to the kind of the value the source resolved.
//!
//! - text compares exactly and case-sensitively, and alone takes `patterns`
//!   and lengths;
//! - a boolean accepts `true`/`1` and `false`/`0`;
//! - an integer takes integer literals, and bounds in any numeric form;
//! - a decimal takes `xs:double` literals and equals within the tolerance
//!   `|x - v| <= |v|·1e-6 + 1e-6`; bounds compare without tolerance;
//! - a date takes `xs:date` literals (`2026-09-27`) and a date-time
//!   `xs:dateTime` literals with a UTC offset, compared chronologically.
//!   With `precision` `day` both read as the calendar day they state, so a
//!   date-time value takes date literals and the reverse.
//!
//! A literal that cannot be cast to the value's kind, or a constraint the
//! kind does not take, leaves the object not evaluated
//! (`InvalidDeclaration`). A quantity is compared only when `si_units`
//! states that the literals are in the coherent SI unit of its dimension. A
//! list, bounded value or table is judged by its stated values under the
//! declared `quantifier`, a range also by its open ends. Every order is
//! decided by the one comparison every rule uses.

use axioval_engine::template::FacetParameters;
use axioval_engine::{
    CapabilityEvaluation, CompiledRule, JudgedAs, NamePattern, NotEvaluatedReason,
    PropertyResolution, PropertyResolutionError, PropertyResolutionServiceHandle, RuleContext,
    UnreadableValue,
};
use axioval_ir::contract::{ParameterValue, Quantifier};
use axioval_ir::{
    Date, DateTime, Evidence, Finding, Object, Property, PropertyValue, Severity, TemporalPrecision,
};

use crate::support::{
    Tolerance, Unavailable, bound_subject, invalid as refused, property_subject, temporal_order,
};
use axioval_engine::comparison::{self as shared, Order};

use crate::selection::{
    NameSpec, bound_property_request, enumerate, property_error, select_shared, sets_without_match,
    xsd_name_pattern,
};
use crate::xsd_pattern;

/// Checks a rule's facet declaration as the capability checked it: the
/// property it names, then the constraints, each refusal worded in full.
pub(super) fn check(rule: &CompiledRule, names: &FacetParameters) -> Result<(), Unavailable> {
    Target::read(rule, names).map_err(|message| {
        refused(axioval_ir::wording::concat(&[
            names.target_refusal,
            &message,
        ]))
    })?;
    Constraints::read(rule, names).map_err(|message| {
        refused(axioval_ir::wording::concat(&[
            names.constraint_refusal,
            &message,
        ]))
    })?;
    Ok(())
}

/// Runs a form judging each selected object's property by its facets.
pub(super) fn run(
    names: &FacetParameters,
    context: &RuleContext<'_>,
    rule: &CompiledRule,
) -> CapabilityEvaluation {
    // Checked by the declaration (`Check::Facets`).
    let (Ok(target), Ok(constraints)) = (Target::read(rule, names), Constraints::read(rule, names))
    else {
        return CapabilityEvaluation::default();
    };
    let (selected, mut evaluation) = select_shared(context, &rule.selector);
    let Some(service) = context.services.get::<PropertyResolutionServiceHandle>() else {
        for object in selected {
            evaluation.push_object_not_evaluated(
                object.id.clone(),
                NotEvaluatedReason::MissingService,
                "property-resolution service is not registered",
            );
        }
        return evaluation;
    };
    for object in selected {
        let _on = axioval_engine::progress::subject(&object.id);
        match &target {
            Target::Exact { set, name } => {
                check_exact(
                    context,
                    rule,
                    service,
                    object,
                    (*set, name),
                    &constraints,
                    &mut evaluation,
                );
            }
            Target::Matched { set, name, shown } => {
                check_matched(
                    context,
                    rule,
                    object,
                    (set.as_ref(), name, shown),
                    &constraints,
                    &mut evaluation,
                );
            }
        }
    }
    evaluation
}

/// IDS equality tolerance for doubles, relative and absolute.
pub(crate) const EPSILON: f64 = 1.0e-6;

/// The declared constraints of one rule.
#[derive(Default)]
struct Constraints<'r> {
    data_type: Option<&'r str>,
    values: &'r [String],
    patterns: &'r [String],
    min_inclusive: Option<&'r str>,
    max_inclusive: Option<&'r str>,
    min_exclusive: Option<&'r str>,
    max_exclusive: Option<&'r str>,
    length: Option<i64>,
    min_length: Option<i64>,
    max_length: Option<i64>,
    total_digits: Option<i64>,
    fraction_digits: Option<i64>,
    optional: bool,
    precision: Option<TemporalPrecision>,
    /// How the stated values of a list, bounded value or table are judged.
    quantifier: Option<Quantifier>,
    /// Whether numeric literals compared with a quantity are in the
    /// coherent SI unit of its dimension.
    si_units: bool,
    /// The parameters stating them.
    names: Option<&'r FacetParameters>,
}

impl<'r> Constraints<'r> {
    fn read(rule: &'r CompiledRule, names: &'r FacetParameters) -> Result<Self, String> {
        let text = |name: &str| match rule.parameters.get(name) {
            Some(ParameterValue::String { value }) => Some(value.as_str()),
            _ => None,
        };
        let list = |name: &str| match rule.parameters.get(name) {
            Some(ParameterValue::StringList { value }) => value.as_slice(),
            _ => &[],
        };
        let count = |name: &str| match rule.parameters.get(name) {
            Some(ParameterValue::Integer { value }) => Some(*value),
            _ => None,
        };
        let constraints = Self {
            names: Some(names),
            data_type: text(names.data_type),
            values: list(names.values),
            patterns: list(names.patterns),
            min_inclusive: text(names.min_inclusive),
            max_inclusive: text(names.max_inclusive),
            min_exclusive: text(names.min_exclusive),
            max_exclusive: text(names.max_exclusive),
            length: count(names.length),
            min_length: count(names.min_length),
            max_length: count(names.max_length),
            total_digits: count(names.total_digits),
            fraction_digits: count(names.fraction_digits),
            optional: matches!(
                rule.parameters.get(names.optional),
                Some(ParameterValue::Boolean { value: true })
            ),
            quantifier: match text(names.quantifier) {
                None => None,
                Some("any") => Some(Quantifier::Any),
                Some("all") => Some(Quantifier::All),
                Some(other) => {
                    return Err(message!(
                        "quantifier `{other}` is not `any` or `all`",
                        other
                    ));
                }
            },
            si_units: matches!(
                rule.parameters.get(names.si_units),
                Some(ParameterValue::Boolean { value: true })
            ),
            precision: match text(names.precision) {
                None => None,
                Some("day") => Some(TemporalPrecision::Day),
                Some(other) => {
                    return Err(message!(
                        "precision `{other}` is unsupported; the only precision is `day`",
                        other
                    ));
                }
            },
        };
        if constraints
            .data_type
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err("data_type is blank".into());
        }
        if [
            constraints.length,
            constraints.min_length,
            constraints.max_length,
        ]
        .into_iter()
        .flatten()
        .any(|count| count < 0)
        {
            return Err("a length is negative".into());
        }
        // XML Schema: `totalDigits` is a positive integer, `fractionDigits`
        // a non-negative one.
        if constraints.total_digits.is_some_and(|digits| digits < 1) {
            return Err("total_digits is not positive".into());
        }
        if constraints.fraction_digits.is_some_and(|digits| digits < 0) {
            return Err("fraction_digits is negative".into());
        }
        if constraints.data_type.is_none() && !constraints.constrains_value() {
            return Err("no data type and no value constraint".into());
        }
        Ok(constraints)
    }

    fn constrains_value(&self) -> bool {
        !self.values.is_empty()
            || !self.patterns.is_empty()
            || self.has_bounds()
            || self.has_lengths()
            || self.has_digits()
    }

    fn has_digits(&self) -> bool {
        self.total_digits.is_some() || self.fraction_digits.is_some()
    }

    fn has_bounds(&self) -> bool {
        self.min_inclusive.is_some()
            || self.max_inclusive.is_some()
            || self.min_exclusive.is_some()
            || self.max_exclusive.is_some()
    }

    fn has_lengths(&self) -> bool {
        self.length.is_some() || self.min_length.is_some() || self.max_length.is_some()
    }
}

/// Whether a present value meets the constraints.
enum Verdict {
    Meets,
    Fails(String),
    /// The constraints cannot be applied to this value.
    Inapplicable(NotEvaluatedReason, String),
}

/// The property a rule judges: one named exactly, or every one whose name
/// (and set) match XML Schema patterns.
enum Target<'r> {
    Exact {
        set: Option<&'r str>,
        name: &'r str,
    },
    Matched {
        set: Option<NamePattern>,
        name: NamePattern,
        shown: String,
    },
}

impl<'r> Target<'r> {
    fn read(rule: &'r CompiledRule, names: &FacetParameters) -> Result<Self, String> {
        let text = |name: &str| match rule.parameters.get(name) {
            Some(ParameterValue::String { value }) => Ok(Some(value.as_str())),
            None => Ok(None),
            Some(_) => Err(message!("`{name}` is not a string", name)),
        };
        let reference = match rule.parameters.get(names.property) {
            Some(ParameterValue::PropertyReference {
                property,
                property_set,
            }) => Some((property_set.as_deref(), property.as_str())),
            None => None,
            Some(_) => return Err("`property` is not a property reference".into()),
        };
        let set_pattern = text(names.property_set_pattern)?;
        let name_pattern = text(names.property_pattern)?;
        let compile = |pattern: &str| {
            xsd_name_pattern(pattern).map_err(|why| {
                message!(
                    "name pattern {pattern}: {why}",
                    pattern = format!("{:?}", pattern),
                    why
                )
            })
        };
        match (reference, set_pattern, name_pattern) {
            (Some((set, name)), None, None) => Ok(Self::Exact { set, name }),
            (None, set, Some(name)) => Ok(Self::Matched {
                shown: format!(
                    "{}/{name}/",
                    set.map_or_else(String::new, |set| format!("/{set}/."))
                ),
                set: set.map(compile).transpose()?,
                name: compile(name)?,
            }),
            (Some(_), _, Some(_)) => {
                Err("declare `property` or `property_pattern`, not both".into())
            }
            (_, Some(_), None) => Err("`property_set_pattern` needs `property_pattern`".into()),
            (None, None, None) => Err("declare `property` or `property_pattern`".into()),
        }
    }
}

fn check_exact(
    context: &RuleContext<'_>,
    rule: &CompiledRule,
    service: &PropertyResolutionServiceHandle,
    object: &Object,
    (set, name): (Option<&str>, &str),
    constraints: &Constraints<'_>,
    evaluation: &mut CapabilityEvaluation,
) {
    let request = match bound_property_request(context, object, set, name) {
        Ok(request) => request,
        Err((reason, message)) => {
            evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
            return;
        }
    };
    let subject = bound_subject(context, object, set, name);
    match service.resolve(&request) {
        Ok(PropertyResolution::Present(resolved)) => {
            let property = resolved.property();
            let verdict = judge(property, &subject, constraints);
            record(
                (context, rule, object),
                &verdict,
                &property.value,
                (set, name),
                constraints,
            );
            match verdict {
                Verdict::Meets => {}
                Verdict::Fails(message) => {
                    let mut found = finding(
                        rule,
                        object,
                        message,
                        property.evidence.clone().into_iter().collect(),
                    );
                    found.comparison =
                        out_of_bounds(&property.value, compared(set, name), constraints);
                    evaluation.push_finding(found);
                }
                Verdict::Inapplicable(reason, message) => {
                    evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                }
            }
        }
        Ok(PropertyResolution::Absent(proof)) => {
            if !constraints.optional {
                evaluation.push_finding(finding(
                    rule,
                    object,
                    message!("missing required {subject}", subject),
                    vec![proof.evidence().clone()],
                ));
            }
        }
        Err(PropertyResolutionError::UnreadableValue(unreadable)) => {
            match judge_unreadable(&unreadable, &subject, constraints) {
                Verdict::Meets => {}
                Verdict::Fails(message) => evaluation.push_finding(finding(
                    rule,
                    object,
                    message,
                    vec![unreadable.evidence().clone()],
                )),
                Verdict::Inapplicable(reason, message) => {
                    evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
                }
            }
        }
        Err(error) => {
            let (reason, message) = property_error(error);
            evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
        }
    }
}

/// The verdict on a present property whose stated value cannot be read but
/// whose declared type is exact: another type than `data_type` fails, and
/// any constraint on the value is not evaluated. Presence and a matching
/// type alone are met, since a value is stated.
fn judge_unreadable(
    unreadable: &UnreadableValue,
    subject: &str,
    constraints: &Constraints<'_>,
) -> Verdict {
    let actual = unreadable.data_type();
    if let Some(expected) = constraints.data_type
        && !actual.eq_ignore_ascii_case(expected)
    {
        return Verdict::Fails(message!(
            "{subject} is {actual}, not {expected}",
            subject,
            actual,
            expected
        ));
    }
    if constraints.constrains_value() {
        return Verdict::Inapplicable(
            NotEvaluatedReason::IncompleteEvidence,
            message!("{subject}: {reason}", subject, reason = unreadable.reason()),
        );
    }
    Verdict::Meets
}

/// Every matched property must meet the constraints, and one must match
/// unless the rule is optional. Each failing property is a finding; one
/// that cannot be judged leaves the object not evaluated as well.
fn check_matched(
    context: &RuleContext<'_>,
    rule: &CompiledRule,
    object: &Object,
    (set, name, shown): (Option<&NamePattern>, &NamePattern, &str),
    constraints: &Constraints<'_>,
    evaluation: &mut CapabilityEvaluation,
) {
    let set = set.map_or(NameSpec::Any, NameSpec::Pattern);
    let enumeration = match enumerate(context, object, set, NameSpec::Pattern(name)) {
        Ok(enumeration) => enumeration,
        Err((reason, message)) => {
            evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
            return;
        }
    };
    if enumeration.properties().is_empty() {
        if !constraints.optional {
            evaluation.push_finding(finding(
                rule,
                object,
                message!(
                    "missing required property {shown}: no property matches",
                    shown
                ),
                vec![enumeration.evidence().clone()],
            ));
        }
        return;
    }
    if !constraints.optional && !matches!(set, NameSpec::Any) {
        match sets_without_match(context, object, set, &enumeration) {
            Ok((missing, evidence)) => {
                for set in missing {
                    evaluation.push_finding(finding(
                        rule,
                        object,
                        message!("missing required property {shown} in set {set}", shown, set),
                        vec![evidence.clone()],
                    ));
                }
            }
            Err((reason, message)) => {
                evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
            }
        }
    }
    for property in enumeration.properties() {
        let label = property_subject(Some(&property.property_set), &property.name);
        let verdict = judge(property, &label, constraints);
        record(
            (context, rule, object),
            &verdict,
            &property.value,
            (Some(&property.property_set), &property.name),
            constraints,
        );
        match verdict {
            Verdict::Meets => {}
            Verdict::Fails(message) => {
                let mut evidence = vec![enumeration.evidence().clone()];
                evidence.extend(property.evidence.iter().cloned());
                let mut found = finding(rule, object, message, evidence);
                found.comparison = out_of_bounds(
                    &property.value,
                    compared(Some(&property.property_set), &property.name),
                    constraints,
                );
                evaluation.push_finding(found);
            }
            Verdict::Inapplicable(reason, message) => {
                evaluation.push_object_not_evaluated(object.id.clone(), reason, message);
            }
        }
    }
}

/// The verdict on a present property: emptiness, declared type, then value.
fn judge(property: &Property, subject: &str, constraints: &Constraints<'_>) -> Verdict {
    let value = &property.value;
    if constraints.optional && matches!(value, PropertyValue::Null) {
        return Verdict::Meets;
    }
    if !constraints.optional && is_empty(value) {
        return Verdict::Fails(message!("missing required {subject}", subject));
    }
    // A complex property is present but holds no value of any type: its
    // presence meets the rule, any type or value it must have fails it.
    if matches!(value, PropertyValue::Complex) {
        if let Some(expected) = constraints.data_type {
            return Verdict::Fails(message!(
                "{subject} is a complex property, not {expected}",
                subject,
                expected
            ));
        }
        if constraints.constrains_value() {
            return Verdict::Fails(message!(
                "{subject} is a complex property, which holds no value",
                subject
            ));
        }
        return Verdict::Meets;
    }
    let typed;
    let mut value = value;
    if let Some(expected) = constraints.data_type {
        match (
            property.data_type(),
            crate::property_value::typed_cells(property, expected),
        ) {
            (Some(actual), _) if actual.eq_ignore_ascii_case(expected) => {}
            (Some(actual), _) => {
                return Verdict::Fails(message!(
                    "{subject} is {actual}, not {expected}",
                    subject,
                    actual,
                    expected
                ));
            }
            // A table whose columns differ: the cells of the expected type
            // are its values.
            (None, Some(cells)) if cells.is_empty() => {
                return Verdict::Fails(message!(
                    "{subject} has no column of type {expected}",
                    subject,
                    expected
                ));
            }
            (None, Some(cells)) => {
                typed = PropertyValue::List(cells.into_iter().cloned().collect());
                value = &typed;
            }
            (None, None) => {
                return Verdict::Inapplicable(
                    NotEvaluatedReason::IncompleteEvidence,
                    message!("the source does not report the type of {subject}", subject),
                );
            }
        }
    }
    match verdict(value, constraints) {
        Verdict::Fails(why) => Verdict::Fails(message!("{subject} {why}", subject, why)),
        Verdict::Inapplicable(reason, message) => {
            Verdict::Inapplicable(reason, message!("{subject}: {message}", subject, message))
        }
        Verdict::Meets => Verdict::Meets,
    }
}

fn is_empty(value: &PropertyValue) -> bool {
    match value {
        PropertyValue::Null => true,
        PropertyValue::String(text) => text.trim().is_empty(),
        PropertyValue::List(elements) => elements.is_empty(),
        _ => false,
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

fn invalid(message: impl Into<String>) -> Verdict {
    Verdict::Inapplicable(NotEvaluatedReason::InvalidDeclaration, message.into())
}

/// The verdict on a value: a scalar directly, the stated values of a list,
/// bounded value or table under the declared quantifier.
fn verdict(value: &PropertyValue, constraints: &Constraints<'_>) -> Verdict {
    let Some(stated) = value.stated_values() else {
        return scalar_verdict(value, constraints);
    };
    let shown = crate::support::display(Some(value));
    let Some(quantifier) = constraints.quantifier else {
        return Verdict::Inapplicable(
            NotEvaluatedReason::InvalidEvidence,
            message!(
                "the value is {shown}; declare `quantifier` `any` or `all` to judge its values",
                shown
            ),
        );
    };
    let mut open = None;
    match quantifier {
        Quantifier::Any => {
            for part in stated {
                match scalar_verdict(part, constraints) {
                    Verdict::Meets => return Verdict::Meets,
                    Verdict::Fails(_) => {}
                    inapplicable @ Verdict::Inapplicable(..) => {
                        open.get_or_insert(inapplicable);
                    }
                }
            }
            open.unwrap_or_else(|| {
                Verdict::Fails(message!(
                    "is {shown}, and none of its values meets the constraints",
                    shown
                ))
            })
        }
        Quantifier::All => {
            if stated.is_empty() {
                return Verdict::Fails(message!("is {shown}, which holds no value", shown));
            }
            // A range holds every value between its bounds: an open end
            // passes every bound on that side.
            if let PropertyValue::Bounded { lower, upper, .. } = value {
                let below =
                    constraints.min_inclusive.is_some() || constraints.min_exclusive.is_some();
                let above =
                    constraints.max_inclusive.is_some() || constraints.max_exclusive.is_some();
                if below && lower.is_none() {
                    return Verdict::Fails(message!(
                        "is {shown}, open below, so not all its values meet the lower bound",
                        shown
                    ));
                }
                if above && upper.is_none() {
                    return Verdict::Fails(message!(
                        "is {shown}, open above, so not all its values meet the upper bound",
                        shown
                    ));
                }
            }
            for part in stated {
                match scalar_verdict(part, constraints) {
                    Verdict::Meets => {}
                    Verdict::Fails(why) => {
                        return Verdict::Fails(message!(
                            "is {shown}: one of its values {why}",
                            shown,
                            why
                        ));
                    }
                    inapplicable @ Verdict::Inapplicable(..) => {
                        open.get_or_insert(inapplicable);
                    }
                }
            }
            open.unwrap_or(Verdict::Meets)
        }
    }
}

#[allow(clippy::too_many_lines)]
fn scalar_verdict(value: &PropertyValue, constraints: &Constraints<'_>) -> Verdict {
    if let (PropertyValue::Quantity { value, .. }, true) = (value, constraints.si_units) {
        // In SI the quantity's number is the literal's number.
        return scalar_verdict(&PropertyValue::Decimal(*value), constraints);
    }
    if constraints.precision.is_some()
        && !matches!(value, PropertyValue::Date(_) | PropertyValue::DateTime(_))
    {
        return invalid("precision applies to a date or date-time value only");
    }
    if constraints.has_digits()
        && matches!(
            value,
            PropertyValue::String(_)
                | PropertyValue::Boolean(_)
                | PropertyValue::Date(_)
                | PropertyValue::DateTime(_)
        )
    {
        return invalid("total_digits and fraction_digits apply to a number only");
    }
    match value {
        PropertyValue::Date(_) | PropertyValue::DateTime(_) => temporal_verdict(value, constraints),
        PropertyValue::String(text) => text_verdict(text, constraints),
        PropertyValue::Boolean(actual) => {
            if !constraints.patterns.is_empty()
                || constraints.has_bounds()
                || constraints.has_lengths()
            {
                return invalid("a boolean takes only values");
            }
            one_of(
                constraints.values,
                |literal| match literal {
                    "true" | "1" => Ok(*actual),
                    "false" | "0" => Ok(!*actual),
                    other => Err(message!(
                        "{other} is not a boolean literal",
                        other = format!("{:?}", other)
                    )),
                },
                &actual.to_string(),
            )
        }
        PropertyValue::Integer(actual) => {
            if !constraints.patterns.is_empty() || constraints.has_lengths() {
                return invalid("a number takes no patterns or lengths");
            }
            let equal = one_of(
                constraints.values,
                |literal| {
                    parse_integer(literal)
                        .map(|expected| expected == *actual)
                        .ok_or_else(|| {
                            message!(
                                "{literal} is not an integer literal",
                                literal = format!("{:?}", literal)
                            )
                        })
                },
                &actual.to_string(),
            );
            if !matches!(equal, Verdict::Meets) {
                return equal;
            }
            #[allow(clippy::cast_precision_loss)]
            let bounded = bounds(Number::Integer(*actual), *actual as f64, constraints);
            if !matches!(bounded, Verdict::Meets) {
                return bounded;
            }
            digits(&actual.unsigned_abs().to_string(), constraints)
        }
        PropertyValue::Decimal(actual) => {
            if !constraints.patterns.is_empty() || constraints.has_lengths() {
                return invalid("a number takes no patterns or lengths");
            }
            let equal = one_of(
                constraints.values,
                |literal| {
                    parse_double(literal)
                        .map(|expected| within_tolerance(*actual, expected))
                        .ok_or_else(|| {
                            message!(
                                "{literal} is not a number literal",
                                literal = format!("{:?}", literal)
                            )
                        })
                },
                &actual.to_string(),
            );
            if !matches!(equal, Verdict::Meets) {
                return equal;
            }
            let bounded = bounds(Number::Decimal, *actual, constraints);
            if !matches!(bounded, Verdict::Meets) || !constraints.has_digits() {
                return bounded;
            }
            if !actual.is_finite() {
                return invalid("a value that is not finite has no digits");
            }
            // Rust prints the shortest decimal that reads back as the same
            // double, never in exponent notation.
            digits(&actual.abs().to_string(), constraints)
        }
        PropertyValue::Quantity { .. } => Verdict::Inapplicable(
            NotEvaluatedReason::IncompleteEvidence,
            "comparing a quantity needs its unit; declare `si_units` to read literals in SI".into(),
        ),
        PropertyValue::Measured { .. } => Verdict::Inapplicable(
            NotEvaluatedReason::IncompleteEvidence,
            "a measured interval has no one value to check against literals".into(),
        ),
        PropertyValue::Null => invalid("null has no value to compare"),
        PropertyValue::Complex => {
            Verdict::Fails("is a complex property, which holds no value to compare".into())
        }
        PropertyValue::Reference(_) => Verdict::Inapplicable(
            NotEvaluatedReason::InvalidEvidence,
            "a reference to another instance has no value to check against literals".into(),
        ),
        PropertyValue::List(_) | PropertyValue::Bounded { .. } | PropertyValue::Table(_) => {
            Verdict::Inapplicable(
                NotEvaluatedReason::InvalidEvidence,
                "a composite value nested in a value cannot be compared".into(),
            )
        }
    }
}

/// `totalDigits` and `fractionDigits` of an unsigned decimal numeral.
///
/// As XML Schema counts them: the value is `i / 10^n` with `n` the
/// fraction digits and `|i|` below `10^totalDigits`, so leading zeros of the
/// whole part and trailing zeros of the fraction do not count.
fn digits(numeral: &str, constraints: &Constraints<'_>) -> Verdict {
    let (whole, fraction) = numeral.split_once('.').unwrap_or((numeral, ""));
    let whole = whole.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let count = |text: &str| i64::try_from(text.len()).unwrap_or(i64::MAX);
    let (fraction_digits, total_digits) = (count(fraction), count(whole) + count(fraction));
    if let Some(limit) = constraints.total_digits
        && total_digits > limit
    {
        return Verdict::Fails(message!(
            "is {numeral}, with {total_digits} digits, more than {limit}",
            numeral,
            total_digits,
            limit
        ));
    }
    if let Some(limit) = constraints.fraction_digits
        && fraction_digits > limit
    {
        return Verdict::Fails(message!(
            "is {numeral}, with {fraction_digits} fraction digits, more than {limit}",
            numeral,
            fraction_digits,
            limit
        ));
    }
    Verdict::Meets
}

/// A date or date-time against lexical date and date-time literals.
fn temporal_verdict(value: &PropertyValue, constraints: &Constraints<'_>) -> Verdict {
    if !constraints.patterns.is_empty() || constraints.has_lengths() {
        return invalid("a date takes no patterns or lengths");
    }
    let order = |literal: &str| {
        let literal_value = literal
            .parse::<Date>()
            .map(PropertyValue::Date)
            .or_else(|_| literal.parse::<DateTime>().map(PropertyValue::DateTime))
            .map_err(|_| {
                message!(
                    "{literal} is not a date or date-time literal",
                    literal = format!("{:?}", literal)
                )
            })?;
        temporal_order(value, &literal_value, constraints.precision)
            .unwrap_or_else(|| Err("not a date".into()))
            .map_err(|message| {
                message!(
                    "{literal}: {message}",
                    literal = format!("{:?}", literal),
                    message
                )
            })
    };
    let shown = crate::support::display(Some(value));
    // A zoned and an unzoned date XML Schema cannot order are unequal.
    let equal = one_of(
        constraints.values,
        |literal| order(literal).map(|ordering| ordering.is_some_and(std::cmp::Ordering::is_eq)),
        &shown,
    );
    if !matches!(equal, Verdict::Meets) {
        return equal;
    }
    let checks: [Bound<'_>; 4] = [
        (constraints.min_inclusive, Order::GreaterOrEqual, ">="),
        (constraints.max_inclusive, Order::LessOrEqual, "<="),
        (constraints.min_exclusive, Order::Greater, ">"),
        (constraints.max_exclusive, Order::Less, "<"),
    ];
    for (bound, required, symbol) in checks {
        let Some(bound) = bound else { continue };
        match order(bound) {
            Ok(Some(ordering)) if required.holds(ordering) => {}
            Ok(Some(_)) => {
                return Verdict::Fails(message!(
                    "is {shown}, not {symbol} {bound}",
                    shown,
                    symbol,
                    bound
                ));
            }
            Ok(None) => {
                return Verdict::Inapplicable(
                    NotEvaluatedReason::IncompleteEvidence,
                    message!(
                        "{bound}: {support}",
                        bound = format!("{:?}", bound),
                        support = crate::support::INCOMPARABLE_DATES
                    ),
                );
            }
            Err(message) => return invalid(message),
        }
    }
    Verdict::Meets
}

fn text_verdict(text: &str, constraints: &Constraints<'_>) -> Verdict {
    if constraints.has_bounds() {
        return invalid("text takes no numeric bounds");
    }
    if !constraints.values.is_empty() && !constraints.values.iter().any(|value| value == text) {
        return Verdict::Fails(message!(
            "is {text}, not one of the required values",
            text = format!("{:?}", text)
        ));
    }
    if !constraints.patterns.is_empty() {
        let mut any = false;
        for pattern in constraints.patterns {
            match xsd_pattern::compile(pattern) {
                Ok(regex) => any |= regex.is_match(text),
                Err(error) => {
                    return invalid(message!(
                        "pattern {pattern}: {error}",
                        pattern = format!("{:?}", pattern),
                        error
                    ));
                }
            }
        }
        if !any {
            return Verdict::Fails(message!(
                "is {text}, which matches no required pattern",
                text = format!("{:?}", text)
            ));
        }
    }
    let length = i64::try_from(text.chars().count()).unwrap_or(i64::MAX);
    let fails_length = constraints
        .length
        .is_some_and(|expected| length != expected)
        || constraints.min_length.is_some_and(|min| length < min)
        || constraints.max_length.is_some_and(|max| length > max);
    if fails_length {
        return Verdict::Fails(message!(
            "is {length} characters long, outside the required length",
            length
        ));
    }
    Verdict::Meets
}

/// Whether the value equals any literal; no literals constrain nothing.
fn one_of(
    literals: &[String],
    equals: impl Fn(&str) -> Result<bool, String>,
    shown: &str,
) -> Verdict {
    if literals.is_empty() {
        return Verdict::Meets;
    }
    let mut any = false;
    for literal in literals {
        match equals(literal) {
            Ok(equal) => any |= equal,
            Err(message) => return invalid(message),
        }
    }
    if any {
        Verdict::Meets
    } else {
        Verdict::Fails(message!(
            "is {shown}, not one of the required values",
            shown
        ))
    }
}

#[derive(Clone, Copy)]
enum Number {
    Integer(i64),
    Decimal,
}

/// A range facet: its literal, the order it requires, and its symbol.
type Bound<'r> = (Option<&'r str>, Order, &'static str);

/// Range facets, compared exactly through the one comparison every rule
/// uses: IDS applies no tolerance to ranges.
fn bounds(number: Number, actual: f64, constraints: &Constraints<'_>) -> Verdict {
    let checks: [Bound<'_>; 4] = [
        (constraints.min_inclusive, Order::GreaterOrEqual, ">="),
        (constraints.max_inclusive, Order::LessOrEqual, "<="),
        (constraints.min_exclusive, Order::Greater, ">"),
        (constraints.max_exclusive, Order::Less, "<"),
    ];
    for (bound, order, symbol) in checks {
        let Some(bound) = bound else { continue };
        let holds = match (number, parse_integer(bound)) {
            // Integer against integer compares exactly, beyond 2^53 too.
            (Number::Integer(actual), Some(bound)) => Some(shared::integers(order, actual, bound)),
            _ => parse_double(bound).map(|bound| {
                // An unordered pair (NaN) meets no bound.
                shared::numbers(order, (actual, actual), (bound, bound), &Tolerance::EXACT)
                    == Ok(true)
            }),
        };
        match holds {
            None => {
                return invalid(message!(
                    "{bound} is not a number literal",
                    bound = format!("{:?}", bound)
                ));
            }
            Some(false) => {
                return Verdict::Fails(message!(
                    "is {actual}, not {symbol} {bound}",
                    actual,
                    symbol,
                    bound
                ));
            }
            Some(true) => {}
        }
    }
    Verdict::Meets
}

/// Records how the property `name` of `object` was judged, for a host that
/// asked.
fn record(
    (context, rule, object): (&RuleContext<'_>, &CompiledRule, &Object),
    verdict: &Verdict,
    value: &PropertyValue,
    (set, name): (Option<&str>, &str),
    constraints: &Constraints<'_>,
) {
    let judged = match verdict {
        Verdict::Meets => JudgedAs::Passed,
        Verdict::Fails(_) => JudgedAs::Failed,
        Verdict::Inapplicable(..) => JudgedAs::NotEvaluated,
    };
    super::record_stated(context, rule, &object.id, judged, || match verdict {
        Verdict::Fails(_) => out_of_bounds(value, compared(set, name), constraints),
        _ => bounded(value, compared(set, name), constraints),
    });
}

/// The bounds a number fails, as data; `None` where it fails anything else.
fn out_of_bounds(
    value: &PropertyValue,
    compared: axioval_ir::Compared,
    constraints: &Constraints<'_>,
) -> Option<Box<axioval_ir::Comparison>> {
    #[allow(clippy::cast_precision_loss)]
    let (number, actual) = match value {
        PropertyValue::Integer(actual) => (Number::Integer(*actual), *actual as f64),
        PropertyValue::Decimal(actual) => (Number::Decimal, *actual),
        PropertyValue::Quantity { value, .. } if constraints.si_units => (Number::Decimal, *value),
        _ => return None,
    };
    if !constraints.values.is_empty()
        || !matches!(bounds(number, actual, constraints), Verdict::Fails(_))
    {
        return None;
    }
    bounded(value, compared, constraints)
}

/// The bounds a number is held to, as data; `None` for any other value.
fn bounded(
    value: &PropertyValue,
    compared: axioval_ir::Compared,
    constraints: &Constraints<'_>,
) -> Option<Box<axioval_ir::Comparison>> {
    let names = constraints.names?;
    let stated = |inclusive: Option<&str>, exclusive: Option<&str>, names: [&'static str; 2]| {
        let (literal, open, name) = match (inclusive, exclusive) {
            (Some(literal), None) => (literal, false, names[0]),
            (None, Some(literal)) => (literal, true, names[1]),
            (None, None) => return Some(None),
            // Two bounds on one side: which one failed is not told apart.
            (Some(_), Some(_)) => return None,
        };
        let bound = parse_double(literal)?;
        Some(Some(((bound, bound), open, Some(name))))
    };
    crate::support::held_to(
        compared,
        value,
        stated(
            constraints.min_inclusive,
            constraints.min_exclusive,
            [names.min_inclusive, names.min_exclusive],
        )?,
        stated(
            constraints.max_inclusive,
            constraints.max_exclusive,
            [names.max_inclusive, names.max_exclusive],
        )?,
    )
}

/// A property as a finding names what it compared.
fn compared(set: Option<&str>, name: &str) -> axioval_ir::Compared {
    axioval_ir::Compared::Property {
        property_set: set.map(Into::into),
        property: name.into(),
    }
}

/// `x == v` in IDS: `v - |v|ε - ε <= x <= v + |v|ε + ε`.
///
/// The IDS tolerance note writes strict inequalities, but the buildingSMART
/// test cases pass a value exactly on either boundary and fail one just past
/// it, so the boundaries are included. A boundary written in decimal is
/// rarely a binary double, so the comparison also allows a few ulps of
/// rounding (`1e-15` relative), far below the `1e-7` steps those cases test.
fn within_tolerance(actual: f64, expected: f64) -> bool {
    let margin = expected.abs() * EPSILON + EPSILON;
    let rounding = (expected.abs() + margin) * 1.0e-15;
    expected - margin - rounding <= actual && actual <= expected + margin + rounding
}

/// The `xs:integer` lexical form: an optional sign and digits.
fn parse_integer(literal: &str) -> Option<i64> {
    let digits = literal.strip_prefix(['+', '-']).unwrap_or(literal);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    literal.strip_prefix('+').unwrap_or(literal).parse().ok()
}

/// The `xs:double` lexical form, including `INF`, `-INF` and `NaN`.
fn parse_double(literal: &str) -> Option<f64> {
    match literal {
        "INF" | "+INF" => return Some(f64::INFINITY),
        "-INF" => return Some(f64::NEG_INFINITY),
        "NaN" => return Some(f64::NAN),
        _ => {}
    }
    let unsigned = literal.strip_prefix(['+', '-']).unwrap_or(literal);
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(at) => (&unsigned[..at], Some(&unsigned[at + 1..])),
        None => (unsigned, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let mantissa_ok =
        digits(whole) && digits(fraction) && !(whole.is_empty() && fraction.is_empty());
    let exponent_ok = exponent.is_none_or(|exponent| {
        let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        !exponent.is_empty() && digits(exponent)
    });
    if mantissa_ok && exponent_ok {
        literal.parse().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{Constraints, Verdict, digits, parse_double, parse_integer, within_tolerance};

    #[test]
    fn digits_are_counted_as_xml_schema_counts_them() {
        let limits = |total, fraction| Constraints {
            total_digits: total,
            fraction_digits: fraction,
            ..Constraints::default()
        };
        let meets = |numeral: &str, constraints: &Constraints<'_>| {
            matches!(digits(numeral, constraints), Verdict::Meets)
        };
        assert!(meets("123", &limits(Some(3), None)));
        assert!(!meets("1234", &limits(Some(3), None)));
        assert!(meets("120", &limits(Some(3), Some(0))));
        assert!(meets("0.0012", &limits(Some(4), Some(4))));
        assert!(!meets("0.0012", &limits(Some(3), None)));
        assert!(!meets("1.25", &limits(None, Some(1))));
        assert!(meets("1.25", &limits(Some(3), Some(2))));
        assert!(meets("0", &limits(Some(1), Some(0))));
    }

    #[test]
    fn number_literals_follow_xml_schema() {
        assert_eq!(parse_integer("+42"), Some(42));
        assert_eq!(parse_integer("-7"), Some(-7));
        for bad in ["42.0", "4 2", "", "+", "0x1"] {
            assert_eq!(parse_integer(bad), None, "{bad}");
        }
        assert_eq!(parse_double("1.2345e3"), Some(1234.5));
        assert_eq!(parse_double("1.2345E3"), Some(1234.5));
        assert_eq!(parse_double(".5"), Some(0.5));
        assert_eq!(parse_double("5."), Some(5.0));
        assert_eq!(parse_double("-INF"), Some(f64::NEG_INFINITY));
        for bad in ["42,3", "123,4.5", "inf", "nan", "e3", ".", "1e", "1.2.3"] {
            assert_eq!(parse_double(bad), None, "{bad}");
        }
    }

    #[test]
    fn equality_uses_the_ids_tolerance() {
        assert!(within_tolerance(100_000.1, 100_000.0));
        assert!(!within_tolerance(100_000.2, 100_000.0));
        assert!(within_tolerance(0.000_000_5, 0.0));
        assert!(!within_tolerance(0.000_001_1, 0.0));
        // The boundary itself is equal, as the buildingSMART cases require.
        assert!(within_tolerance(0.000_001, 0.0));
        assert!(within_tolerance(99_999.899_999, 100_000.0));
        assert!(!within_tolerance(99_999.899_998_9, 100_000.0));
        assert!(within_tolerance(0.000_000_900_000_1, -0.000_000_1));
        assert!(!within_tolerance(0.000_000_900_000_11, -0.000_000_1));
        assert!(!within_tolerance(-1_000_001.000_001_1, -1_000_000.0));
        assert!(within_tolerance(-1.000_001, -1.0));
        assert!(!within_tolerance(f64::NAN, f64::NAN));
    }
}
